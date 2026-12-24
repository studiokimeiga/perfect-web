//! One trusted ADR-0441 invocation. A request records only the authorized
//! root. No adapter write happens inside Wasm, including on a second call,
//! a trap after the first call, or a command that never calls the import.
use super::{CallTables, HostFn, Predicates, Prepared, Val, program_predicates, table_write_host};
use crate::tables::{Access, Caller, Manifest, Work, cascade};
use crate::{ComponentContract, Granted, Limits};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// The trusted deployment supplies the authenticated principal, loads the
/// command, predicates and grants together from its approved build, and
/// provides the independent approval. The plan checks the interface and
/// argument bindings. It does not authenticate executable bytes.
/// The ordinary server loader does not yet admit these programs.
pub struct Subtree<'a> {
    pub approved: &'a str,
    pub candidate: &'a str,
    /// The single event authorized by the deployment, if any.
    pub event: Option<&'a str>,
    pub uploads: &'a str,
    pub command: &'a Prepared,
    pub contract: &'a ComponentContract,
    pub granted: &'a Granted,
    pub predicates: &'a Predicates,
    pub limits: &'a Limits,
    pub caller: &'a Caller,
    pub signed_in: bool,
    pub id: i64,
}

pub struct AdmittedSubtree<'a> {
    request: &'a Subtree<'a>,
    actual: &'a Manifest,
    body: Manifest,
    user: &'a str,
    import: String,
    outbox: Option<String>,
    root: cascade::Root,
    work: Work,
}

/// Only the compiled call supplies the event value. The adapters keep
/// it private until they can commit it with the corresponding rows.
pub struct SubtreeInvocation {
    pub root: cascade::Root,
    pub owner: String,
    pub id: i64,
    pub answer: Vec<Val>,
    pub event: Option<(String, i64)>,
}

const PRINCIPAL: &str = "pw:host/principal#read";

impl Subtree<'_> {
    /// Check the deployed schema, actual command imports, selected argument,
    /// grants and caller before an adapter takes its writer turn.
    pub fn admit<'a>(&'a self, actual: &'a Manifest) -> Result<AdmittedSubtree<'a>, String> {
        let user = match self.caller {
            Caller::User(user) if self.signed_in && !user.is_empty() => user,
            _ => return Err("subtree deletion requires a signed-in user".into()),
        };
        let (work, body, import, root) = cascade::binding(self, actual)?;
        let export = self.contract.exports[0]
            .component
            .as_ref()
            .ok_or("no command")?;
        let mut events = self.contract.imports.iter().filter(|i| i.event.is_some());
        let outbox = match (self.event, events.next(), events.next()) {
            (None, None, None) => None,
            (Some(name), Some(i), None)
                if !name.is_empty()
                    && i.event.as_deref() == Some(name)
                    && i.interface == "pw:host/outbox"
                    && i.kind == crate::ImportKind::HostCapability
                    && i.capability == "outbox.write"
                    && i.invalidates.is_none()
                    && i.reads.is_none()
                    && i.schedules.is_none()
                    && i.every.is_empty()
                    && self.granted.handle("outbox.write").is_some()
                    && self.command.imports().contains(&i.key()) =>
            {
                Some(i.key())
            }
            _ => return Err("unapproved subtree event".into()),
        };
        if export.idempotent_by.is_some()
            || export.authorization.len() != 2
            || !export
                .authorization
                .iter()
                .any(|a| a.component.is_some() && a.arguments == [0])
            || self
                .command
                .imports()
                .iter()
                .any(|key| key != PRINCIPAL && *key != import && Some(key) != outbox.as_ref())
        {
            return Err("requires a single guarded root argument and no other effects".into());
        }
        self.command
            .admit_with_tables_as(
                self.contract,
                self.granted,
                &body,
                self.caller,
                &[&export.interface, &export.function],
                &[Val::S64(self.id)],
            )
            .map_err(|e| e.to_string())?;
        Ok(AdmittedSubtree {
            request: self,
            actual,
            body,
            user,
            import,
            outbox,
            root,
            work,
        })
    }
}

impl AdmittedSubtree<'_> {
    pub fn work(&self) -> Work {
        self.work
    }

    /// Run the predicate against the adapter's staged view. Only the command
    /// body sees the private request callback. Both spend one fuel budget.
    pub fn invoke(self, tables: &dyn CallTables) -> Result<SubtreeInvocation, String> {
        if !std::ptr::eq(tables.manifest(), self.actual) {
            return Err("subtree command changed adapters".into());
        }
        let call = self.request;
        let export = call.contract.exports[0]
            .component
            .as_ref()
            .ok_or("no command")?;
        let path = [&*export.interface, &*export.function];
        let args = [Val::S64(call.id)];
        let user = self.user.to_owned();
        let principal: HostFn = Arc::new(move |_| Ok(vec![Val::String(user.clone())]));
        let mut host = BTreeMap::from([(PRINCIPAL.into(), principal)]);
        let left = program_predicates::authorize(
            call.contract,
            &path,
            &args,
            call.limits,
            &host,
            tables,
            call.predicates,
            call.caller,
            |name, args| Ok(name == "SignedIn" && args.is_empty() && call.signed_in),
        )
        .map_err(|e| e.to_string())?;
        let Some(Access::Write(write)) = self
            .body
            .admit_command(call.contract, call.granted)?
            .remove(&self.import)
        else {
            return Err("missing subtree request".into());
        };
        let requested = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&requested);
        let user = self.user.to_owned();
        let id = call.id;
        let record = table_write_host::host_fn(
            write,
            Arc::new(move |args| {
                if seen.swap(true, Ordering::Relaxed) {
                    return Err("expected exactly one subtree request".into());
                }
                if !matches!(args, [owner, selected] if owner.as_str() == Some(&user) && selected.as_i64() == Some(id))
                {
                    return Err("subtree request differs from the authorized root".into());
                }
                Ok(None)
            }),
        );
        host.insert(self.import, record);
        let emitted = Arc::new(std::sync::Mutex::new(None));
        if let Some(key) = self.outbox {
            let slot = Arc::clone(&emitted);
            host.insert(
                key,
                Arc::new(move |args| {
                    let [Val::S64(value)] = args else {
                        return Err("subtree event must carry the selected ID".into());
                    };
                    if *value != id {
                        return Err("subtree event must carry the selected ID".into());
                    }
                    if slot
                        .lock()
                        .map_err(|_| "subtree event unavailable")?
                        .replace(*value)
                        .is_some()
                    {
                        return Err("expected exactly one subtree event".into());
                    }
                    Ok(Vec::new())
                }),
            );
        }
        let answer = super::run(
            &call.command.engine,
            &call.command.component,
            call.contract,
            call.granted,
            &left,
            &host,
            Some(&self.body),
            call.caller,
            &path,
            &args,
        )?;
        if !requested.load(Ordering::Relaxed) {
            return Err("expected exactly one subtree request".into());
        }
        if !matches!(answer.as_slice(), [Val::S64(result)] if *result == id) {
            return Err("subtree answer must be the selected ID".into());
        }
        let value = emitted
            .lock()
            .map_err(|_| "subtree event unavailable")?
            .take();
        let event = match (call.event, value) {
            (Some(name), Some(value)) => Some((name.to_owned(), value)),
            (None, None) => None,
            _ => return Err("expected exactly one subtree event".into()),
        };
        Ok(SubtreeInvocation {
            root: self.root,
            owner: self.user.into(),
            id,
            answer,
            event,
        })
    }
}
