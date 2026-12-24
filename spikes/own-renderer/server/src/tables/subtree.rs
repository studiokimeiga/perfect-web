//! Trusted, page-free integration host. Only the test harness can install
//! an approval. The ordinary server has no route to this command.
use super::*;
use crate::tables_pg::subtree::artifacts;
use pw_table_postgres::{SubtreeApproval, SubtreeArtifacts, SubtreeDeployment};
use std::path::Path;

pub(crate) struct MemoryHost {
    pub(crate) server: Server,
    layer: Arc<TablesLayer>,
    deployment: SubtreeDeployment,
}

impl MemoryHost {
    pub(crate) fn open(
        build: &Path,
        approval: &SubtreeApproval,
        grants: &[&'static str],
    ) -> Result<Self, String> {
        let files = artifacts(build)?;
        let deployment = files.clone().bind(approval)?;
        if files.uploads != "[]" {
            return Err("the test host has no upload storage".into());
        }
        let tables = MemoryTables::new_for_lifetime_tables(deployment.manifest()?, None)
            .map_err(|e| format!("{e:?}"))?;
        let layer = Arc::new(TablesLayer {
            tables,
            grants: grants.to_vec(),
            uploads: None,
        });
        let server = read_server(build, files, layer.clone())?;
        Ok(Self {
            server,
            layer,
            deployment,
        })
    }

    pub(crate) fn tables(&self) -> &MemoryTables {
        &self.layer.tables
    }

    /// One local writer and one consumer. The session is always resolved
    /// by this server, including the final check before publishing.
    pub(crate) fn invoke(
        &mut self,
        session: &str,
        id: i64,
        before_delivery: impl FnOnce(&Server),
    ) -> Result<i64, String> {
        let server = &self.server;
        let principals = server.identity.principals();
        let actor = principals.command_actor(session)?;
        let identity::ReaderIdentity::Account(account) = &actor.reader else {
            return Err("account required".into());
        };
        let gate = principals.command_gate(session);
        let hold = gate.read().map_err(|_| "session authority unavailable")?;
        actor.ensure_local_current()?;
        let answer = self
            .deployment
            .with_request(
                &account.principal.user,
                &server.topology,
                "dev-origin",
                &Server::invocation_limits(),
                id,
                |request| {
                    self.tables()
                        .publish_subtree(request, &server.materializer, || {
                            actor.ensure_local_current().map_err(Into::into)
                        })
                },
            )
            .map_err(|_| "subtree request refused")?;
        drop(hold);
        let selected = match answer {
            Ok(selected) => selected,
            Err(pw_table_memory::SubtreeFailure::OutcomeUnknown(_)) => {
                return Err("commit outcome unknown".into());
            }
            Err(_) => return Err("subtree request refused".into()),
        };
        let pending = server.materializer.pending();
        let [record] = pending.as_slice() else {
            self.tables().fail_closed();
            return Err("commit outcome unknown".into());
        };
        if record.event.args != [selected.to_string()]
            || record.event.name != self.deployment.event()
        {
            self.tables().fail_closed();
            return Err("commit outcome unknown".into());
        }
        refresh(
            server,
            &self.deployment,
            &[(record.event.name.clone(), vec![Val::S64(selected)])],
            false,
        );
        server.materializer.delivered(&[record.id]);
        before_delivery(server);
        actor.ensure_current()?;
        Ok(selected)
    }
}

pub(crate) fn read_server(
    build: &Path,
    files: SubtreeArtifacts,
    layer: Arc<dyn DataLayer>,
) -> Result<Server, String> {
    // The queries and derived values run the exact reviewed bytes,
    // even if the deployment directory changes after approval.
    let mut components = BTreeMap::new();
    for (id, bytes) in &files.components {
        let prepared = pw_host::engine::Prepared::compile(bytes)?;
        let imports = prepared.imports();
        components.insert(id.clone(), Loaded { prepared, imports });
    }
    Ok(Server::with_layer(
        build.to_owned(),
        topology_for(&layer.grants()),
        Built {
            artifacts: build.to_owned(),
            build_id: files.build,
            templates: vec![],
            contracts: ComponentContract::from_json(&files.contracts).map_err(|e| e.to_string())?,
            components,
            graph: pw_materialize::Graph::from_json(&files.graph).map_err(|e| format!("{e:?}"))?,
            plan: serde_json::Value::Null,
            plans: BTreeMap::new(),
        },
        Arc::new(store::StoreData::new()),
        layer,
    ))
}

// All the readers are broad. On a gap there is no event to replay.
// Drop both levels before regenerating so a failed producer cannot
// expose a deleted reply through a last-known-good fallback.
pub(crate) fn refresh(
    server: &Server,
    deployment: &SubtreeDeployment,
    events: &[(String, Vec<Val>)],
    missed: bool,
) {
    if !missed && !events.iter().any(|(name, _)| name == deployment.event()) {
        return;
    }
    let readers = deployment.invalidations(None);
    for reader in readers {
        server.queries.invalidate(reader);
    }
    // Snapshot and evict before allowing a first read to register
    // another entry that could still pick up a pre-delete dependency.
    let kept = server.kept.lock().expect("kept");
    let keys = kept
        .iter()
        .filter(|((path, _), _)| readers.contains(path))
        .map(|((path, _), args)| Server::kept_key(path, args))
        .collect::<Vec<_>>();
    let prior = server.materializer.evict_many(&keys);
    drop(kept);
    if missed {
        return;
    }
    let mut made = server.regenerate_reached(events);
    made.retain(|(path, args)| {
        let key = Server::kept_key(path, args);
        let before = prior.get(&key).map(|e| &e.body);
        let after = server.materializer.entry(&key);
        after
            .as_ref()
            .is_some_and(|e| !e.stale && Some(&e.body) != before)
    });
    server.made.lock().expect("made").extend(made);
}
