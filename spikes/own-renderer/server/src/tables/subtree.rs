//! Trusted integration host. Only the test harness can install
//! an approval. The ordinary server has no route to this command.
use super::*;
use crate::tables_pg::subtree::artifacts;
use pw_table_postgres::{SubtreeApproval, SubtreeArtifacts, SubtreeDeployment};
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) struct MemoryHost {
    pub(crate) server: Server,
    _dist: tempfile::TempDir,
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
        let declared = (files.uploads != "[]").then_some(files.uploads.as_str());
        let tables = MemoryTables::new_for_lifetime_tables(deployment.manifest()?, declared)
            .map_err(|e| format!("{e:?}"))?;
        let uploads = declared.map(|_| MemoryUploads::fresh()).transpose()?;
        let layer = Arc::new(TablesLayer {
            tables,
            grants: grants.to_vec(),
            uploads,
        });
        // Never let the renderer pick up unapproved side files from the release.
        let dist = tempfile::tempdir().map_err(|e| e.to_string())?;
        let server = read_server(dist.path(), files, layer.clone(), &deployment)?;
        Ok(Self {
            server,
            _dist: dist,
            layer,
            deployment,
        })
    }

    pub(crate) fn tables(&self) -> &MemoryTables {
        &self.layer.tables
    }

    pub(crate) fn uploads(
        &self,
    ) -> Option<(&crate::blob::MemoryBlobs, &pw_host::assets::Namespace)> {
        self.layer.uploads_for_test()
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
                reload_all(server);
                return Err("commit outcome unknown".into());
            }
            Err(_) => return Err("subtree request refused".into()),
        };
        let pending = server.materializer.pending();
        let [record] = pending.as_slice() else {
            self.tables().fail_closed();
            reload_all(server);
            return Err("commit outcome unknown".into());
        };
        if record.event.args != [selected.to_string()]
            || record.event.name != self.deployment.event()
        {
            self.tables().fail_closed();
            reload_all(server);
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
    deployment: &SubtreeDeployment,
) -> Result<Server, String> {
    // The queries and derived values run the exact reviewed bytes,
    // even if the deployment directory changes after approval.
    let mut components = BTreeMap::new();
    for (id, bytes) in &files.components {
        let prepared = pw_host::engine::Prepared::compile(bytes)?;
        let imports = prepared.imports();
        components.insert(id.clone(), Loaded { prepared, imports });
    }
    let mut plans = BTreeMap::new();
    for (name, text) in files.pages {
        let plan: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if plan["page"] != name {
            return Err(format!("wrong plan for {name}"));
        }
        plans.insert(name, plan);
    }
    let mut server = Server::with_layer(
        build.to_owned(),
        topology_for(&layer.grants()),
        Built {
            artifacts: build.to_owned(),
            build_id: files.build,
            templates: serde_json::from_str(&files.templates).map_err(|e| e.to_string())?,
            contracts: ComponentContract::from_json(&files.contracts).map_err(|e| e.to_string())?,
            components,
            graph: pw_materialize::Graph::from_json(&files.graph).map_err(|e| format!("{e:?}"))?,
            plan: serde_json::Value::Null,
            plans,
        },
        Arc::new(store::StoreData::new()),
        layer,
    );
    if files.uploads != "[]" {
        server.uploads = crate::uploads::Uploads::committed_images(&files.uploads, &server.data)?;
    }
    for path in deployment.invalidations(None) {
        server.last_deletion.entry(path.clone()).or_default();
    }
    for page in server.plans.keys() {
        if !server.binds_a_query(page) && server.reads_any(page, deployment.invalidations(None)) {
            return Err(format!("{page} requires a live subscription"));
        }
    }
    Ok(server)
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
        server.last_deletion[reader]
            .fetch_max(server.queries.epoch(), std::sync::atomic::Ordering::SeqCst);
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
    if !missed {
        server.regenerate_reached(events);
    }
    // A failed rebuild must supersede earlier queued patches. Skip
    // only a key known to have stayed current with the same value.
    let mut changes = BTreeMap::new();
    for key in keys {
        let change = match server.materializer.entry(&key) {
            Some(after) if !after.stale => {
                if prior
                    .get(&key)
                    .is_some_and(|before| !before.stale && before.body == after.body)
                {
                    Update::Unchanged
                } else {
                    Update::Render
                }
            }
            _ => Update::Reload,
        };
        changes.insert(key, change);
    }
    deliver(server, readers, &changes, missed);
}

// Combine all bindings in a document. A reload takes precedence over
// any successful read on the same page.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Update {
    Unchanged,
    Render,
    Reload,
}

fn deliver(
    server: &Server,
    readers: &[String],
    changes: &BTreeMap<EntryKey, Update>,
    missed: bool,
) {
    let open: Vec<_> = server
        .pending
        .lock()
        .expect("pending")
        .iter()
        .map(|(doc, waiting)| (doc.clone(), waiting.reader.clone()))
        .collect();
    let mut sessions = BTreeMap::<String, BTreeSet<u64>>::new();
    for (doc, reader) in open {
        let page = server.page_of(&doc);
        if !server.reads_any(&page, readers) {
            continue;
        }
        let plan = server.plan_of(&page);
        // A settled region has no live patch (ADR-0148). A first
        // render has no installed value to derive a patch against.
        let region = plan["streams"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|binding| {
                binding["resource"]
                    .as_str()
                    .is_some_and(|r| readers.iter().any(|path| path == r))
            });
        if missed
            || region
            || !server.delivery_allowed(&doc, reader.as_ref())
            || !server.shown.lock().expect("shown").contains_key(&doc)
        {
            reload(server, &doc);
            continue;
        }
        let mut update = Update::Unchanged;
        for binding in plan["bindings"].as_array().into_iter().flatten() {
            let Some(path) = binding["resource"].as_str() else {
                continue;
            };
            if !readers.iter().any(|r| r == path) {
                continue;
            }
            let change = if server.derives(path) {
                match server.args_of(plan, &doc.0, Some(doc.1), binding, &Keys::Shown) {
                    Ok(args) => changes
                        .get(&Server::kept_key(path, &args))
                        .copied()
                        .unwrap_or(Update::Render),
                    Err(_) => Update::Reload,
                }
            } else {
                Update::Render
            };
            update = update.max(change);
        }
        match update {
            Update::Reload => reload(server, &doc),
            Update::Render => {
                sessions.entry(doc.0).or_default().insert(doc.1);
            }
            Update::Unchanged => {}
        }
    }
    for (session, documents) in sessions {
        let lock = server.one_at_a_time(&session);
        let _one = lock.lock().expect("one change of a session at a time");
        server.clock.advance(1);
        server.send_documents_where(
            &session,
            |doc| documents.contains(&doc.1),
            &session_documents(&session),
            Version(server.clock.now()),
            false,
        );
    }
}

// A queue preceding a gap cannot be replayed. Keep the subscriber so
// a held poll wakes and an initial render in progress sees the push.
fn reload(server: &Server, doc: &Doc) {
    let mut queue = server.pending.lock().expect("pending");
    if let Some(waiting) = queue.get_mut(doc) {
        server.shown.lock().expect("shown").remove(doc);
        waiting.require_reload();
        server.pending.wake();
    }
}

fn reload_all(server: &Server) {
    let open: Vec<_> = server
        .pending
        .lock()
        .expect("pending")
        .keys()
        .cloned()
        .collect();
    for doc in open {
        reload(server, &doc);
    }
}
