//! ADR-0441's trusted server entry point. The ordinary loader stays
//! closed while rendering and memory delivery remain unproven.
use super::*;
use pw_table_postgres::{SubtreeApproval, SubtreeArtifacts, SubtreeDeployment, SubtreeInvocation};
use std::path::Path;

pub(crate) fn artifacts(build: &Path) -> Result<SubtreeArtifacts, String> {
    let files = std::fs::read_dir(build.join("components")).map_err(|e| e.to_string())?;
    let mut components = BTreeMap::new();
    for entry in files {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(id) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(".wasm"))
        else {
            continue;
        };
        components.insert(
            id.to_string(),
            std::fs::read(path).map_err(|e| e.to_string())?,
        );
    }
    let read = |name: &str| std::fs::read_to_string(build.join(name)).map_err(|e| e.to_string());
    Ok(SubtreeArtifacts {
        build: read("build-id")?,
        tables: read("tables.json")?,
        contracts: read("contracts.json")?,
        graph: read("graph.json")?,
        uploads: tables::declared_uploads(build)?.unwrap_or_else(|| "[]".into()),
        components,
    })
}

pub(crate) struct SubtreeHost {
    pub(crate) tables: Arc<PgTables>,
    pub(crate) identity: identity::Identity,
    pub(crate) tail: hosts::Tail,
    pub(crate) queries: pw_resource::Resources<Arc<Val>>,
    kept: Arc<dyn identity::Kept>,
    deployment: SubtreeDeployment,
}

impl SubtreeHost {
    pub(crate) fn open(
        build: &Path,
        approval: &SubtreeApproval,
        database: &Database,
    ) -> Result<Self, String> {
        let files = artifacts(build)?;
        let uploads = files.uploads.clone();
        let deployment = files.bind(approval)?;
        crate::tests::pg_places::hold(&database.url);
        let options = pw_table_postgres::Options {
            host: hosts::new_host(),
            ..Default::default()
        };
        let uploads = if uploads == "[]" {
            None
        } else {
            Some(pw_table_postgres::Uploads {
                metadata: uploads,
                fresh_namespace: pw_host::assets::Namespace::from_bytes(
                    identity::random_bytes::<16>(),
                ),
                store: Arc::new(
                    crate::blob::LocalBlobs::new(&database.blobs).map_err(|e| e.to_string())?,
                ),
            })
        };
        let tables = Arc::new(
            PgTables::open_for_lifetime_tables(
                &database.url,
                database.schema.as_deref(),
                deployment.manifest()?,
                options,
                uploads,
            )
            .map_err(|e| format!("{e:?}"))?,
        );
        if tables.host_tables().uploads().is_some() {
            tables
                .check_upload_storage()
                .map_err(|e| format!("{e:?}"))?;
        }
        // This host has no eager delivery. Its cursor must also receive
        // the local writer's events if its commit response was lost.
        let outbox = hosts::Outbox::for_tables(
            tables.schema(),
            tables.outbox_channel(),
            tables.outbox_lock_key(),
        );
        let tail = hosts::Tail::open(&database.url, outbox, &hosts::new_host())?;
        let identity = identity::Identity::default();
        let kept: Arc<dyn identity::Kept> = Arc::new(KeptSessions(Arc::clone(&tables)));
        identity.principals().keep_in(Arc::clone(&kept));
        Ok(Self {
            tables,
            identity,
            tail,
            queries: pw_resource::Resources::caching(pw_resource::Clock::new()),
            kept,
            deployment,
        })
    }

    /// Consume the same committed log on the writer and its peers.
    /// Invalidate even if a fetch started but has not filled the cache yet.
    pub(crate) fn hear(&self) -> Result<hosts::Heard, String> {
        let heard = self.tail.heard()?;
        let drop_readers = |event| {
            for reader in self.deployment.invalidations(event) {
                self.queries.invalidate(reader);
            }
        };
        if heard.missed {
            drop_readers(None);
        }
        for (_, (events, _)) in &heard.commits {
            for (event, _) in events {
                drop_readers(Some(event));
            }
        }
        self.tail.passed(heard.through);
        Ok(heard)
    }

    pub(crate) fn invoke(
        &self,
        topology: &Topology,
        actor: &CommandActor,
        interaction: &str,
        id: i64,
    ) -> Result<i64, String> {
        self.invoke_before_delivery(topology, actor, interaction, id, || {})
    }

    pub(crate) fn invoke_before_delivery(
        &self,
        topology: &Topology,
        actor: &CommandActor,
        interaction: &str,
        id: i64,
        before_delivery: impl FnOnce(),
    ) -> Result<i64, String> {
        Server::command_interaction("subtree", "interaction", Some(interaction))
            .map_err(|_| "invalid interaction".to_string())?;
        let fence = session_fence(actor, &self.kept)?;
        let answer = self.deployment.execute(
            &self.tables,
            SubtreeInvocation {
                topology,
                node: "dev-origin",
                limits: &Server::invocation_limits(),
                fence,
                interaction,
                id,
                retention_ms: INTERACTIONS_KEPT_MS,
                now_ms: &|| u64::try_from(wall_millis()).unwrap_or_default(),
            },
        );
        before_delivery();
        actor.ensure_current()?;
        match answer {
            Ok(id) => Ok(id),
            Err(pw_table_postgres::Error::OutcomeUnknown(_)) => {
                Err("commit outcome unknown".into())
            }
            Err(_) => Err("subtree request refused".into()),
        }
    }
}
