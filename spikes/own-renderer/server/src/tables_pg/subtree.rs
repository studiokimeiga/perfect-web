//! ADR-0441's trusted server entry point. The ordinary loader stays
//! closed while document delivery remains unproven.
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
    pub(crate) server: Server,
    layer: Arc<TablesPg>,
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
        let deployment = files.clone().bind(approval)?;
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
        let layer = Arc::new(TablesPg::from_opened(
            database,
            tables.clone(),
            &hosts::new_host(),
        )?);
        let server = tables::subtree::read_server(build, files, layer.clone())?;
        Ok(Self {
            tables,
            server,
            layer,
            deployment,
        })
    }

    pub(crate) fn tail(&self) -> &hosts::Tail {
        &self.layer.tail
    }

    /// Both the writer and its peers consume the committed event.
    pub(crate) fn hear(&self) -> Result<hosts::Heard, String> {
        let heard = self.tail().heard()?;
        let events: Vec<_> = heard
            .commits
            .iter()
            .flat_map(|(_, (events, _))| {
                events
                    .iter()
                    .filter(|(name, _)| name == self.deployment.event())
                    .cloned()
            })
            .collect();
        tables::subtree::refresh(&self.server, &self.deployment, &events, heard.missed);
        self.tail().passed(heard.through);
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
        let fence = session_fence(actor, &self.layer.kept)?;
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
