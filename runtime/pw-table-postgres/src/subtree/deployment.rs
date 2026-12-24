//! A trusted deployment approves a command before opening its adapter.
//! Neither the release nor any grants are supplied by a browser.
use super::*;
use pw_host::{
    ComponentContract, Granted, Limits, Topology,
    engine::{Predicate, Predicates, Prepared as Code},
    tables::Caller,
};
use sha2::{Digest, Sha256};

/// One immutable snapshot of the release files. Compiling from these
/// buffers avoids a second read between approval and execution.
#[derive(Clone)]
pub struct SubtreeArtifacts {
    pub build: String,
    pub tables: String,
    pub uploads: String,
    pub contracts: String,
    pub graph: String,
    pub templates: String,
    pub pages: BTreeMap<String, String>,
    pub components: BTreeMap<String, Vec<u8>>,
}

/// Created from the independently reviewed release, never the candidate.
pub struct SubtreeApproval {
    command: String,
    event: String,
    fingerprint: [u8; 32],
}

struct Component {
    code: Code,
    contract: ComponentContract,
}

pub struct SubtreeDeployment {
    pub(super) identity: String,
    tables: String,
    uploads: String,
    command: Component,
    predicate: Component,
    readers: Vec<String>,
    event: String,
}

impl SubtreeArtifacts {
    fn fingerprint(&self, command: &str, event: &str) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"pw-subtree-deployment-v3");
        let mut field = |bytes: &[u8]| {
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        };
        for text in [
            command,
            event,
            &self.build,
            &self.tables,
            &self.uploads,
            &self.contracts,
            &self.graph,
            &self.templates,
        ] {
            field(text.as_bytes());
        }
        field(&(self.pages.len() as u64).to_be_bytes());
        for (name, plan) in &self.pages {
            field(name.as_bytes());
            field(plan.as_bytes());
        }
        for (id, bytes) in &self.components {
            field(id.as_bytes());
            field(bytes);
        }
        hash.finalize().into()
    }

    pub fn approve(&self, command: &str, event: &str) -> SubtreeApproval {
        SubtreeApproval {
            command: command.into(),
            event: event.into(),
            fingerprint: self.fingerprint(command, event),
        }
    }

    // Recheck the approved graph against the compiler's recorded readers
    // and the actual imports. A component with an unlisted read must never
    // be able to opt out of deletion invalidation.
    fn readers(&self, command: &str) -> Result<Vec<String>, String> {
        use pw_core::{contract, tables::lifetime::CascadePlan};
        let graph = serde_json::from_str(&self.graph).map_err(|e| format!("cascade graph: {e}"))?;
        let contracts: Vec<contract::ComponentContract> =
            serde_json::from_str(&self.contracts).map_err(|e| e.to_string())?;
        let by_id = contracts
            .iter()
            .map(|c| (&c.component_id, c))
            .collect::<BTreeMap<_, _>>();
        if by_id.len() != contracts.len() {
            return Err("duplicate cascade contract".into());
        }
        for (id, bytes) in &self.components {
            let contract = by_id.get(id).ok_or("missing cascade contract")?;
            if contract::audit(contract, &pw_host::engine::imports_of(bytes)?)
                != contract::Audit::Satisfied
            {
                return Err(format!("unlisted cascade import in {id}"));
            }
        }
        let mut artifact: Value = serde_json::from_str(&self.tables).map_err(|e| e.to_string())?;
        let plans: Vec<CascadePlan> =
            serde_json::from_value(artifact["commands"].take()).map_err(|e| e.to_string())?;
        let mut matches = plans.into_iter().filter(|p| p.component == command);
        let plan = matches.next().ok_or("missing cascade command")?;
        if matches.next().is_some() {
            return Err("duplicate cascade command".into());
        }
        plan.check_invalidation(&graph, &contracts)?;
        Ok(plan.readers)
    }

    pub fn bind(self, approval: &SubtreeApproval) -> Result<SubtreeDeployment, String> {
        let pin = self.fingerprint(&approval.command, &approval.event);
        if pin != approval.fingerprint || self.build.trim().is_empty() || approval.event.is_empty()
        {
            return Err("unapproved subtree deployment".into());
        }
        let contracts = ComponentContract::from_json(&self.contracts).map_err(|e| e.to_string())?;
        let load = |id: &str| -> Result<Component, String> {
            let mut matches = contracts.iter().filter(|c| c.component_id == id);
            let contract = matches.next().ok_or("missing subtree contract")?.clone();
            if matches.next().is_some() || contract.exports.len() != 1 {
                return Err("ambiguous subtree component".into());
            }
            let bytes = self
                .components
                .get(id)
                .ok_or("missing subtree executable")?;
            Ok(Component {
                code: Code::compile(bytes)?,
                contract,
            })
        };
        let command = load(&approval.command)?;
        let export = command.contract.exports[0]
            .component
            .as_ref()
            .ok_or("missing subtree export")?;
        let mut ids = export
            .authorization
            .iter()
            .filter_map(|a| a.component.as_deref());
        let predicate = load(ids.next().ok_or("missing subtree predicate")?)?;
        if ids.next().is_some()
            || command.contract.exports[0].kind != "command"
            || predicate.contract.exports[0].kind != "predicate"
            || !command
                .contract
                .imports
                .iter()
                .filter_map(|i| i.event.as_ref())
                .eq([&approval.event])
        {
            return Err("unexpected subtree command, predicate or event".into());
        }
        pw_host::tables::cascade::validate_deployment(
            &self.tables,
            &self.uploads,
            &command.contract,
            &command.code.imports(),
        )?;
        let readers = self.readers(&approval.command)?;
        Ok(SubtreeDeployment {
            readers,
            identity: pin.iter().map(|b| format!("{b:02x}")).collect(),
            command,
            predicate,
            tables: self.tables,
            uploads: self.uploads,
            event: approval.event.clone(),
        })
    }
}

/// The host fixes the session, grants and budget for the invocation.
/// It samples the receipt clock anew if an acknowledgement is lost.
pub struct SubtreeInvocation<'a> {
    pub fence: Fence,
    pub topology: &'a Topology,
    pub node: &'a str,
    pub limits: &'a Limits,
    pub interaction: &'a str,
    pub id: i64,
    pub retention_ms: u64,
    pub now_ms: &'a dyn Fn() -> u64,
}

impl SubtreeDeployment {
    /// Join only peers of this approved snapshot. An unbound fixture has
    /// no authority to start serving an existing deployment's schema.
    pub fn open_postgres(
        &self,
        url: &str,
        schema: Option<&str>,
        options: Options,
        uploads: Option<Uploads>,
    ) -> Result<PgTables, Error> {
        if uploads.as_ref().map_or("[]", |u| u.metadata.as_str()) != self.uploads {
            return Err(Error::Schema("unapproved subtree uploads".into()));
        }
        PgTables::make(
            url,
            schema,
            self.manifest().map_err(Error::Schema)?,
            options,
            uploads,
            Admission::Approved(&self.identity),
        )
    }

    pub fn event(&self) -> &str {
        &self.event
    }

    /// All keys of these resources must be dropped. A gap in the retained
    /// history (None) may have contained the approved event.
    pub fn invalidations(&self, event: Option<&str>) -> &[String] {
        if event.is_none_or(|name| name == self.event) {
            &self.readers
        } else {
            &[]
        }
    }

    pub fn manifest(&self) -> Result<TablesJson, String> {
        let mut plan: Value = serde_json::from_str(&self.tables).map_err(|e| e.to_string())?;
        if plan["format"] != 2 {
            return Err("requires a lifetime deployment".into());
        }
        serde_json::from_value(plan["manifest"].take()).map_err(|e| e.to_string())
    }

    /// Use the approved bytes and the node's current grants for either
    /// adapter. The trusted host must supply its fenced account and keep
    /// that authority through publication.
    pub fn with_request<T>(
        &self,
        user: &str,
        topology: &Topology,
        node: &str,
        limits: &Limits,
        id: i64,
        run: impl FnOnce(&Subtree<'_>) -> T,
    ) -> Result<T, Error> {
        let caller = Caller::User(user.to_owned());
        let grant = |c: &Component| {
            let admission = pw_host::admit(&c.contract, topology, node, &c.code.imports());
            Granted::from(&admission, &BTreeMap::new())
                .ok_or_else(|| Error::Refused("subtree capability unavailable".into()))
        };
        let predicate = Predicate::new(
            self.predicate.code.clone(),
            self.predicate.contract.clone(),
            grant(&self.predicate)?,
        )
        .map_err(Error::Input)?;
        let predicates = Predicates::new([predicate]).map_err(Error::Input)?;
        let granted = grant(&self.command)?;
        let request = Subtree {
            approved: &self.tables,
            candidate: &self.tables,
            uploads: &self.uploads,
            contract: &self.command.contract,
            command: &self.command.code,
            event: Some(&self.event),
            granted: &granted,
            predicates: &predicates,
            limits,
            caller: &caller,
            signed_in: true,
            id,
        };
        Ok(run(&request))
    }

    /// Answer only the selected ID. Delivery must recheck the original
    /// browser actor even on a successful commit or a logical retry.
    pub fn execute(&self, db: &PgTables, call: SubtreeInvocation<'_>) -> Result<i64, Error> {
        let account = call
            .fence
            .expected
            .as_ref()
            .ok_or_else(|| Error::Refused("account required".into()))?;
        self.with_request(
            &account.user,
            call.topology,
            call.node,
            call.limits,
            call.id,
            |request| self.execute_bound(db, &call, request),
        )?
    }

    fn execute_bound(
        &self,
        db: &PgTables,
        call: &SubtreeInvocation<'_>,
        request: &Subtree<'_>,
    ) -> Result<i64, Error> {
        let delivery = || {
            let now_ms = (call.now_ms)();
            SubtreeDelivery {
                fence: call.fence.clone(),
                deployment: &self.identity,
                interaction: call.interaction,
                now_ms,
                since_ms: now_ms.saturating_sub(call.retention_ms),
            }
        };
        let prepared = match db.prepare_for(request, delivery(), Some(self))? {
            SubtreePreparation::Replayed(id) => return Ok(id),
            SubtreePreparation::Prepared(change) => change,
        };
        let attempt = prepared.attempt();
        match prepared.publish() {
            Ok(_) => Ok(call.id),
            Err(unknown @ Error::OutcomeUnknown(_)) => {
                // publish consumed the old transaction. Never run a new
                // command to resolve a lost acknowledgement.
                match db.confirm_for(request, delivery(), &attempt, Some(self)) {
                    Ok(Some(id)) => Ok(id),
                    Ok(None) | Err(_) => Err(unknown),
                }
            }
            Err(e) => Err(e),
        }
    }
}
