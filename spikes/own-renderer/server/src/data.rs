//! **A program's data, as a deployment supplies it to the host** (ADR-0218).
//!
//! The host serves any built program: its pages from their plans, its
//! queries and commands from their components and contracts, its events and
//! invalidations from the outbox. What the program's contracts import of a
//! data layer (`store:data/carts#add`, `feed:data/posts#publish`) is the
//! deployment's, and this is what the host asks of it.

use super::*;
use std::collections::BTreeSet;

/// Operations by their key, `store:data/carts#add`.
pub(crate) type Ops = BTreeMap<String, HostFn>;

/// **The request a layer's operations answer for** (track `data-path`, the
/// integrator's ruling of 2026-11-02): its session, and the handle a program
/// holds that session by ([`crate::identity::session_handle`]), never the
/// cookie. An operation a program passes its session to is passed the
/// handle, and reads the reader of the request's session, of no other.
#[derive(Clone)]
pub(crate) struct Requested {
    session: String,
    handle: String,
}

impl Requested {
    /// The request of `session`.
    pub(crate) fn by(session: &str) -> Requested {
        Requested {
            session: session.to_string(),
            handle: crate::identity::session_handle(session),
        }
    }

    /// **The request's session, where `handle` is its handle**; refused
    /// where it is not, as the component would act for someone else.
    pub(crate) fn session(&self, op: &str, handle: &str) -> Result<&str, String> {
        if handle == self.handle {
            Ok(&self.session)
        } else {
            Err(format!("{op} was passed another session"))
        }
    }
}

/// **One render's snapshot of a layer** (NEXT 4c, track `render-merge`):
/// the layer's own value, which the host holds for the render and hands back
/// with each query's reads ([`DataLayer::reads_in`]), and drops when the
/// render ends. What it holds is the layer's to say: the store as one moment
/// left it, or a read transaction.
pub(crate) type Snapshot = Box<dyn std::any::Any + Send + Sync>;

pub(crate) trait DataLayer: Send + Sync {
    /// **The operations a query reads through, for one session.** Nothing a
    /// query does commits.
    fn reads(&self, session: &str, stopped: Option<Stopped>) -> Ops;

    /// Whether the program has any operation of its own data to call. Where
    /// it has none, what its staging can do is not handed out.
    fn supplies(&self) -> bool {
        true
    }

    /// **What it works out before it answers** (ADR-0447), done before a
    /// production host listens: the first reader does not wait for it, and one
    /// that cannot do it does not start. By default nothing.
    fn prepare(&self) -> Result<(), String> {
        Ok(())
    }

    /// Whether reads may still be answered, including from a query cache or
    /// materialization. A layer that fails closed must refuse those answers
    /// too. The host checks before reading and before delivering a value.
    /// Ordinary source failures remain subject to the query's fallback.
    fn check_read(&self) -> Result<(), String> {
        Ok(())
    }

    /// **One render's snapshot** (NEXT 4c, track `render-merge`): what every
    /// read of one render reads, asked for where the render begins and given
    /// up where it ends, so the render sees one state of the data whatever
    /// commits meanwhile: in memory, the data as it is when asked; on
    /// PostgreSQL, a seat among a bounded few, waited for while every one is
    /// taken, whose read transaction's snapshot is its first statement's
    /// (PostgreSQL 18, 13.2.2). By default none, and each query of a render
    /// reads as [`DataLayer::reads`] does: a layer whose data never changes
    /// (kiokun's files) needs none.
    fn snapshot(&self) -> Option<Snapshot> {
        None
    }

    /// **The operations one query of a render reads through**, as
    /// [`DataLayer::reads`] makes them for one session, every one reading
    /// `snapshot`, which this layer's [`DataLayer::snapshot`] took (NEXT 4c).
    /// By default [`DataLayer::reads`].
    fn reads_in(&self, _snapshot: &Snapshot, session: &str, stopped: Option<Stopped>) -> Ops {
        self.reads(session, stopped)
    }

    /// **A command's writes, staged until its transaction commits.** The
    /// staging holds whatever the layer needs held from the call to the
    /// commit, and gives it up when dropped: a command that fails, or traps,
    /// commits nothing.
    fn begin<'a>(&'a self, session: &str) -> Box<dyn Staged + 'a>;

    /// **A command's writes, for what the command works on** (L7's G10,
    /// ADR-0440 amended 2026-11-17): as [`DataLayer::begin`], told whether
    /// the command works on the program's uploads, as its artifact's imports
    /// say (`pw_host::tables::Manifest::work`). A program's declared tables
    /// hold the uploads' namespace only for a command that does, and refuse
    /// any other asset work. By default [`DataLayer::begin`]: a hand-written
    /// layer declares no upload.
    fn begin_for<'a>(&'a self, session: &str, work: pw_host::tables::Work) -> Box<dyn Staged + 'a> {
        let _ = work;
        self.begin(session)
    }

    /// **The program's declared tables, as the engine's gate reads them**
    /// (track `data-path`, ADR-0338 D2), where this layer serves them: every
    /// call of the program is then made through the gate with them
    /// (`call_authorized_with_tables`), and no table function links any other
    /// way. None for a hand-written layer, whose calls link no table import.
    fn tables(&self) -> Option<&pw_host::tables::Manifest> {
        None
    }

    /// **The table reads one query links** (track `data-path`): exactly the
    /// reads the gate admits for its contract and grant, reading `snapshot`
    /// where a render took one ([`DataLayer::snapshot`]), the tables as last
    /// committed otherwise. A layer that serves no tables links none.
    fn table_reads(
        &self,
        _contract: &ComponentContract,
        _granted: &Granted,
        _snapshot: Option<&Snapshot>,
    ) -> Result<Ops, String> {
        Ok(Ops::new())
    }

    /// **What a node grants it**, beyond the platform's session and outbox.
    fn grants(&self) -> Vec<&'static str>;

    /// **The page a document with none recorded is**, where it has one.
    fn default_page(&self) -> Option<&'static str>;

    /// **The style its pages carry in their head** (ADR-0220), where it has
    /// one: the store's menu's containment (ADR-0187).
    fn style(&self) -> &'static str {
        ""
    }

    /// **Whether a session's documents are versioned by an entry of its
    /// own** (the store's cart), which a commit regenerates; otherwise a
    /// commit moves the session's documents on the host's clock.
    fn session_entry(&self) -> bool {
        false
    }

    /// **What the database it opened provides** (ADR-0246), which the host
    /// compares with what the program's sources state before it serves. By
    /// default what the host's own database gives a resource no source holds
    /// (ADR-0207): serializable transactions, reads of the latest commit, and
    /// no feed of its changes. An in-memory layer gives that under its lock.
    /// **The statements its reads and commands have run** (NEXT 4b): a
    /// layer that counts none (memory) says nothing.
    #[cfg(test)]
    // Operation costs leave a transaction's boundaries out (`BEGIN`,
    // `COMMIT`, `ROLLBACK`): PostgreSQL's layer answers
    // `PgTables::operation_statements`, and the adapter keeps its total,
    // boundaries included, in `PgTables::statements`, which no layer
    // answers here (ADR-0395, amended 2026-11-16).
    fn statements(&self) -> Option<u64> {
        None
    }

    /// **Each operation's calls and statements so far**, by its name, on a
    /// layer that counts them (NEXT 4c's baseline).
    #[cfg(test)]
    fn statements_by_op(&self) -> BTreeMap<String, (u64, u64)> {
        BTreeMap::new()
    }

    /// **Each command's transaction's statements**, in the order the
    /// commands began, on a layer that counts them (NEXT 4b).
    #[cfg(test)]
    fn statements_by_transaction(&self) -> Vec<u64> {
        Vec::new()
    }

    /// **SQL a test runs on the layer's database**, where it has one: fifty
    /// stores more (NEXT 4b).
    #[cfg(test)]
    fn execute_for_test(&self, sql: &str) -> Result<(), String> {
        Err(format!("this layer runs no SQL: {sql}"))
    }

    /// **The connections this layer's renders read in** (NEXT 4c's tests):
    /// a database's layer's, and none in memory.
    #[cfg(test)]
    fn renders_for_test(&self) -> Option<Arc<crate::feed_pg::Renders>> {
        None
    }

    /// **Each call of a table function its commands linked, so far** (track
    /// `durable-tables`'s tests: a guarded command calls none until its
    /// predicates answer), on a layer that counts them.
    #[cfg(test)]
    fn table_calls_for_test(&self) -> Option<u64> {
        None
    }

    fn provides(&self) -> Result<Provided, String> {
        Ok(Provided::host_database())
    }

    /// **Each session's principal, as the identity keeps it** (track
    /// `identity`, ADR-0258): handed to the layer once, when the server is
    /// built, so that it maps a session to the user it acts as. A layer that
    /// knows no users ignores it.
    fn identified_by(&self, _principals: crate::identity::Principals) {}

    /// **The uploads it commits with what it writes** (track `uploads`):
    /// handed once, before anything is served, to a layer whose program
    /// declares an upload. By default a layer keeps no upload.
    fn uploaded_by(&self, _leases: crate::uploads::Leases) {}

    /// **Whether a committed row names the blob `key`** (ADR-0261): the
    /// uploads serve a blob only while one does, so a deleted post's image
    /// is not served. By default a layer names none, and a layer that keeps
    /// no upload has none to serve.
    fn names_blob(&self, _key: &str) -> Result<bool, String> {
        Ok(false)
    }

    /// Current same-declaration generic authority and verified physical bytes.
    /// A bound generic layer must implement this before it serves images.
    fn read_asset(
        &self,
        _declaration: &str,
        _key: &str,
        _kind: &str,
    ) -> Result<Option<(pw_host::assets::Descriptor, Vec<u8>)>, String> {
        Err("this data layer supplies no generic upload generation reader".into())
    }

    /// **An interaction's raw upload receipt** (ADR-0440, L5b): its record as
    /// the database keeps it, undecoded, read under the layer's reacquired
    /// lifetime, so that an attempt whose outcome is unknown is settled only
    /// by its own nonce. A layer that keeps no uploads beside its records has
    /// none to read.
    fn upload_receipt(
        &self,
        _key: &str,
    ) -> Result<Option<crate::uploads::generic::Receipt>, String> {
        Err("this data layer keeps no upload receipts".into())
    }

    /// **Whether it keeps a command's interactions in its own transactions**
    /// (ADR-0325): a layer whose writes outlive the host, which a restarted
    /// host or a second one reads, keeps their records beside them. By
    /// default the host's materializer keeps them, with the rows it commits.
    fn keeps_interactions(&self) -> bool {
        false
    }

    /// **An interaction's committed record** (ADR-0325), recorded at
    /// `since_ms` or later: the arguments it was sent with, and what it
    /// answered. A layer that keeps none has none.
    fn recalled(&self, _key: &str, _since_ms: u64) -> Result<Option<(String, String)>, String> {
        Ok(None)
    }

    /// **At most `most` of the records from before `before_ms`, forgotten**
    /// (ADR-0460): how many. A layer whose commits forget them all, or that
    /// keeps none, has none left to forget here.
    fn forget_interactions(&self, _before_ms: u64, _most: usize) -> Result<u64, String> {
        Ok(0)
    }

    /// **At most `most` of its records looked through, those after the key
    /// `after`**, in the order of their keys: how many, and the last one's key.
    /// Of those that hold what was sent as text, which hosts of before ADR-0460
    /// wrote, each is given its digest ([`crate::records::sent_digest`]).
    fn look_through_interactions(
        &self,
        _after: &str,
        _most: usize,
    ) -> Result<(u64, String), String> {
        Ok((0, String::new()))
    }

    /// **The runs its commands schedule, where it keeps them** (the
    /// scheduled-commands track): written in its own transactions with the
    /// commands' writes ([`Staged::commit`]), by a layer whose writes outlive
    /// the host, as its interactions are. By default the host's materializer
    /// keeps them, with the rows it commits.
    fn runs(&self) -> Option<&dyn crate::schedules::Runs> {
        None
    }

    /// **Whose `payment` is** (ADR-0453), where the layer keeps that with its
    /// commands' writes ([`Staged::follow`]). None where the host's
    /// materializer does, beside the runs.
    fn payer(&self, _payment: &str) -> Option<Kept> {
        None
    }

    /// **This host's reader of the other hosts' commits** (ADR-0369, track
    /// `second-host`), where the layer's database is shared: the outbox read
    /// from the host's cursor. A layer in memory is one host by definition,
    /// its data the process's, and has none.
    fn tail(&self) -> Option<&crate::hosts::Tail> {
        None
    }

    /// **This host's instance on the database it shares** (track
    /// `second-host`, the integrator's ruling 1 of 2026-10-20), which every
    /// page number it gives carries, so that hosts number their pages apart.
    /// A layer in memory is one host by definition, and has none.
    fn instance(&self) -> Option<u64> {
        None
    }

    /// **Where its sessions and sign-ins are kept beyond the host's memory**
    /// (ADR-0369, track `second-host`): its database, where the hosts share
    /// one, so a restarted host or another keeps a reader signed in. A layer
    /// in memory keeps them in the host's, as long as it runs.
    fn sessions(&self) -> Option<Arc<dyn crate::identity::Kept>> {
        None
    }

    /// **What the layer keeps, kept bounded** (track `durable-tables`): the
    /// host's scheduler calls it on each of its passes, at `now_ms` on the
    /// host's clock, with the lifetimes of its sessions; a layer whose
    /// records outlive the host forgets those past their time there, a
    /// bounded batch at a time. A layer in memory keeps nothing past the
    /// host, and does nothing.
    fn housekeeping(&self, _now_ms: i64, _sessions: &crate::identity::SessionLifetimes) {}

    /// **Every operation it supplies**, read from the functions it builds,
    /// not from a list kept beside them.
    fn operations(&self) -> BTreeSet<String> {
        let mut ops: BTreeSet<String> = self.reads("", None).into_keys().collect();
        ops.extend(self.begin("").ops().into_keys());
        ops
    }
}

/// **One command's writes, staged** (ADR-0218).
/// The authoritative commit location/outcome; NotCurrent never means fallback.
pub(crate) enum Commit {
    Materializer,
    Applied(Outboxed),
    NotCurrent,
}

/// Scope of the materializer projection, distinct from authoritative business rows.
pub(crate) enum ProjectionScope {
    Application,
    Session,
}

/// **The layer of a program that imports none** (ADR-0220): it supplies no
/// operation, grants nothing beyond the platform's, and keeps nothing for a
/// session of the program's own. What the platform keeps for it (sessions,
/// runs, interactions, the outbox other hosts read) is in the database's
/// layer, where the deployment names one, and the host's memory otherwise.
pub(crate) struct NoData(pub(crate) Option<Arc<dyn DataLayer>>);

struct NothingStaged;

impl Staged for NothingStaged {
    fn ops(&self) -> Ops {
        Ops::new()
    }
    fn rows(&self) -> Option<Vec<(String, String)>> {
        None
    }
    fn publish(&mut self) {}
}

impl DataLayer for NoData {
    fn reads(&self, _session: &str, _stopped: Option<Stopped>) -> Ops {
        Ops::new()
    }

    fn supplies(&self) -> bool {
        false
    }

    /// The database's staging commits the platform's records. Of what else it
    /// can do nothing is handed out ([`DataLayer::supplies`]).
    fn begin<'a>(&'a self, session: &str) -> Box<dyn Staged + 'a> {
        match &self.0 {
            Some(kept) => kept.begin(session),
            None => Box::new(NothingStaged),
        }
    }

    fn grants(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn default_page(&self) -> Option<&'static str> {
        None
    }

    fn operations(&self) -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn check_read(&self) -> Result<(), String> {
        self.0.as_ref().map_or(Ok(()), |kept| kept.check_read())
    }

    fn provides(&self) -> Result<Provided, String> {
        match &self.0 {
            Some(kept) => kept.provides(),
            None => Ok(Provided::host_database()),
        }
    }

    fn identified_by(&self, principals: crate::identity::Principals) {
        if let Some(kept) = &self.0 {
            kept.identified_by(principals);
        }
    }

    fn keeps_interactions(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|kept| kept.keeps_interactions())
    }

    fn recalled(&self, key: &str, since_ms: u64) -> Result<Option<(String, String)>, String> {
        match &self.0 {
            Some(kept) => kept.recalled(key, since_ms),
            None => Ok(None),
        }
    }

    fn forget_interactions(&self, before_ms: u64, most: usize) -> Result<u64, String> {
        match &self.0 {
            Some(kept) => kept.forget_interactions(before_ms, most),
            None => Ok(0),
        }
    }

    fn look_through_interactions(&self, after: &str, most: usize) -> Result<(u64, String), String> {
        match &self.0 {
            Some(kept) => kept.look_through_interactions(after, most),
            None => Ok((0, String::new())),
        }
    }

    fn runs(&self) -> Option<&dyn crate::schedules::Runs> {
        self.0.as_ref()?.runs()
    }

    fn payer(&self, payment: &str) -> Option<Kept> {
        self.0.as_ref()?.payer(payment)
    }

    fn tail(&self) -> Option<&crate::hosts::Tail> {
        self.0.as_ref()?.tail()
    }

    fn instance(&self) -> Option<u64> {
        self.0.as_ref()?.instance()
    }

    fn sessions(&self) -> Option<Arc<dyn crate::identity::Kept>> {
        self.0.as_ref()?.sessions()
    }

    fn housekeeping(&self, now_ms: i64, sessions: &crate::identity::SessionLifetimes) {
        if let Some(kept) = &self.0 {
            kept.housekeeping(now_ms, sessions);
        }
    }
}

pub(crate) trait Staged {
    /// Admit a fixed browser actor before executing any host operation.
    /// A persistent authority needs its adapter's same-transaction fence.
    fn authorize(&mut self, actor: &crate::identity::CommandActor) -> Result<(), String> {
        if actor.is_local() {
            actor.ensure_local_current().map_err(String::from)
        } else {
            Err("this data adapter cannot fence the session authority".into())
        }
    }
    /// No-write and declared-error results still require current authority.
    fn revalidate(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// The command's operations: the layer's reads, and its writes, which
    /// stage.
    fn ops(&self) -> Ops;

    /// **The table reads and writes one command links** (track `data-path`):
    /// exactly the functions the gate admits for its contract and grant, each
    /// acting on this staging alone: a read sees its writes, a write stages.
    /// A layer that serves no tables links none.
    fn table_ops(&self, _contract: &ComponentContract, _granted: &Granted) -> Result<Ops, String> {
        Ok(Ops::new())
    }

    /// A compiled predicate's reads on this same staged state. Adapters
    /// must opt in; a command's write callbacks are never reused as reads.
    fn table_predicate_reads(
        &self,
        _contract: &ComponentContract,
        _granted: &Granted,
    ) -> Result<Ops, String> {
        Err("this data adapter supplies no predicate reads in a command".into())
    }

    /// **What it staged, made part of the materializer's transaction**
    /// (track `data-path`): called as that transaction's last step, after
    /// the command's state rows, its interaction's record, its runs and its
    /// outbox are written in it, immediately before its COMMIT
    /// (`Materializer::command_then`); an error rolls all of them back. A
    /// layer whose writes are published here keeps no record of a write no
    /// reader sees, and no write without its records. By default nothing: a
    /// hand-written memory layer publishes in [`Staged::publish`], which
    /// cannot fail.
    fn publish_within(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// **The materializer's COMMIT failed after [`Staged::publish_within`]
    /// published** (track `data-path`): the records of what it published
    /// are lost, and a reader may have read it already. A layer that
    /// published there fails closed, so no reader goes on reading a write
    /// without its records; by default nothing, as nothing was published.
    fn unpublished(&mut self, _why: &str) {}
    /// What the commit writes in the materializer's transaction, by key, or
    /// none where nothing was written.
    fn rows(&self) -> Option<Vec<(String, String)>>;
    /// Session presentation has no retained target for a Clock-origin invocation.
    fn projection_scope(&self) -> ProjectionScope {
        ProjectionScope::Application
    }

    /// After the commit: what was staged is the layer's.
    fn publish(&mut self);

    /// **The command's writes and what it handed the outbox, committed in
    /// the layer's own transaction** (ADR-0208, ADR-0246), where the layer
    /// keeps its own outbox: events and invalidated entries, each by its
    /// declaration's path with the values the command computed.
    ///
    /// Returns what its outbox committed, read back once the transaction
    /// committed, which the host delivers. `None` where the layer keeps no
    /// outbox: the host's materializer commits the events with [`rows`].
    /// An error may be refusal or an unknown COMMIT acknowledgement. Reconcile
    /// from authoritative receipt/queue state; never infer rollback from Err alone.
    ///
    /// [`rows`]: Staged::rows
    ///
    /// **An interaction's record** (ADR-0325), where the command has one, is
    /// committed in the same transaction by a layer that keeps its own
    /// ([`DataLayer::keeps_interactions`]), and by the host's materializer
    /// with [`rows`] otherwise; and so are **the runs it scheduled, or
    /// cancelled** (the scheduled-commands track), by a layer that keeps its
    /// own ([`DataLayer::runs`]).
    fn commit(
        &mut self,
        _events: &[Handed],
        _invalidated: &[Dropped],
        _interaction: Option<&Recorded<'_>>,
        _scheduled: &[crate::schedules::Scheduled],
        _completing: Option<crate::schedules::Completing<'_>>,
    ) -> Result<Commit, String> {
        Ok(Commit::Materializer)
    }

    /// **What the command's commit says of whose what it set going is**
    /// (ADR-0453), handed over just before [`Staged::commit`], which writes
    /// it in the command's transaction where the layer keeps its own runs.
    /// The host's materializer writes it otherwise, and by default.
    fn follow(&mut self, _follows: &Follows) {}

    /// **Whose `payment` is, held for this command** until it ends, so that
    /// no sign-in gives it to another meanwhile. None where the host's
    /// materializer keeps that: its commands run one at a time.
    fn hold_payer(&mut self, _payment: &str) -> Option<Kept> {
        None
    }

    /// **`user`'s payments held for this command** until it ends: the
    /// guest's, for the one that signs them in, before it writes anything.
    /// Nothing to hold where the host's commands run one at a time.
    fn hold_payments(&mut self, _user: &str) -> Result<(), String> {
        Ok(())
    }

    /// **Whose a payment is, as the command's transaction reads it**, for
    /// the operation that cancels one. None where the host's materializer
    /// keeps that.
    fn payers(&mut self) -> Option<Result<Payers, String>> {
        None
    }

    /// Idempotent blob preparation only, inside the materializer transaction
    /// after its job fence. This is never a fallible business publication seam.
    fn prepare_materialized(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// **Whether the commit that failed is known to have kept nothing**
    /// (track `durable-tables`): the database answered its rollback (a
    /// serialization failure, a deadlock, a refusal), or the commit never
    /// reached its `COMMIT`. The host answers such a command refused, at
    /// once, with nothing to reconcile; any other failure of a commit may
    /// have committed, and is reconciled from what the layer keeps. By
    /// default, never known.
    fn definitely_refused(&self) -> bool {
        false
    }

    /// **Whether the command failed as the database could not serialize it
    /// against another** (a serialization failure or a deadlock, SQLSTATE
    /// 40001 or 40P01; NEXT after L3, item 3): a statement of it or its
    /// commit met it, its transaction kept nothing, and run again from its
    /// beginning it may commit. The host runs such a command again: each a
    /// reader pressed, under its interaction, whatever it declares
    /// (`Server::command_serialized`), and an identity's lifecycle
    /// (`Server::identity_answer`). The browser never does: a command that
    /// did not commit is an answer, and an answer is not sent again. Only a
    /// layer whose commands run beside each other's has one; by default,
    /// never.
    fn conflicted(&self) -> bool {
        false
    }

    /// **Whether a failed commit kept nothing of its upload claims' attempt**
    /// (ADR-0440, L5b): [`Self::definitely_refused`], or another attempt's
    /// record answered the interaction before this one's `COMMIT`. Its
    /// claims are then given back; any other failure leaves them pending.
    fn claims_kept_nothing(&self) -> bool {
        self.definitely_refused()
    }

    /// **What publishes an upload in this command's own transaction**
    /// (ADR-0440, L5b), taken after the command's authority and before it
    /// runs: none where the layer keeps no uploads.
    fn upload_publisher(&mut self) -> Result<Option<UploadPublisher>, String> {
        Ok(None)
    }
}

/// **Whose a payment is**, as a layer keeps it (ADR-0453): none where no
/// command's commit kept it, and the provider's word is all there is.
pub(crate) type Kept = Result<Option<String>, String>;

/// Whose a payment is, asked by its name at the provider.
pub(crate) type Payers = Arc<dyn Fn(&str) -> Kept + Send + Sync>;

/// **Whose what a command set going is** (ADR-0453), kept by its commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Follows {
    /// Each payment it began, by the provider's name for it, and whose it is.
    pub(crate) begun: Vec<(String, String)>,
    /// The guest whose payments and runs are an account's from now on, and
    /// the account's user: an identity's lifecycle's (`invoked_by Identity`).
    pub(crate) joined: Option<(String, String)>,
}

impl Follows {
    pub(crate) fn is_empty(&self) -> bool {
        self.begun.is_empty() && self.joined.is_none()
    }
}

/// **A command's own upload publication** (ADR-0440, L5b): `publish`
/// proposes a canonical descriptor and its bytes to the layer, in the
/// command's transaction, and answers the reference the layer keeps;
/// `require_receipt` says the commit must carry its interaction's record.
#[derive(Clone)]
pub(crate) struct UploadPublisher {
    pub(crate) publish: PublishUpload,
    pub(crate) require_receipt: Arc<dyn Fn() -> Result<(), String> + Send + Sync>,
}

/// The layer's proposal of a canonical descriptor and its bytes, in the
/// command's transaction, answered with the reference it keeps.
pub(crate) type PublishUpload = Arc<
    dyn Fn(
            &str,
            pw_host::assets::Descriptor,
            Arc<[u8]>,
        ) -> Result<pw_host::assets::Reference, String>
        + Send
        + Sync,
>;

thread_local! {
    /// The component of the last command this thread ran that failed in a
    /// conflict, as [`Staged::conflicted`] said of it: its error is a
    /// `String` from there on, as it is answered, and the callers that run
    /// such a command again (`Server::command_serialized`,
    /// `Server::identity_answer`) read it here, as the refusal's predicate is
    /// read (`identity::take_refusal`). Kept by component, so that another command run on the thread meanwhile (a
    /// second host's, nested in a test's hook) is never taken for the
    /// lifecycle's own (the review of 2026-11-16).
    static CONFLICTED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// When the waits for a session's lock end, of the command this thread
    /// runs, where its caller bounds them ([`with_locks_until`]).
    static LOCKS_END: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

/// **`run`, its waits for its session's lock ending at `until`** at the
/// latest, where one is given.
pub(crate) fn with_locks_until<T>(until: Option<std::time::Instant>, run: impl FnOnce() -> T) -> T {
    /// What the thread's was before, given back however `run` ends.
    struct Before(Option<std::time::Instant>);
    impl Drop for Before {
        fn drop(&mut self) {
            LOCKS_END.set(self.0);
        }
    }
    let _before = Before(LOCKS_END.replace(until));
    run()
}

/// When this thread's command's waits for its session's lock end, where its
/// caller bounds them.
pub(crate) fn locks_end() -> Option<std::time::Instant> {
    LOCKS_END.get()
}

/// Note what the failed command of `component` said of a conflict: one that
/// conflicted is noted, one that did not forgets any noted before it.
pub(crate) fn note_conflicted(component: &str, conflicted: bool) {
    CONFLICTED.with(|noted| *noted.borrow_mut() = conflicted.then(|| component.to_string()));
}

/// **Whether the last command this thread ran failed in a conflict, and was
/// `component`'s**; either way, forget it.
pub(crate) fn take_conflicted(component: &str) -> bool {
    CONFLICTED.with(|noted| noted.borrow_mut().take().as_deref() == Some(component))
}

/// **The guard of a layer's writes** (ADR-0218, ADR-0352): one command of
/// this host at a time, from its `begin` to its staging's drop, and each
/// scheduler write (`Runs::ran`, `Runs::retry`) between two commands, never
/// inside one. The std mutex, as `lock` returns it.
///
/// In a test's build a taker that finds the guard held tells the test first,
/// if the test asked ([`Writes::tell_on_wait`]), and then waits. A guard's
/// test waits for that report: "held at the guard" is a fact the guard can
/// state, where "has not returned yet" is a silence that a slow write makes
/// too.
pub(crate) struct Writes(Mutex<()>);

impl Writes {
    pub(crate) fn new() -> Writes {
        Writes(Mutex::new(()))
    }

    /// The guard, once whoever holds it lets go.
    pub(crate) fn lock(&self) -> std::sync::LockResult<std::sync::MutexGuard<'_, ()>> {
        #[cfg(test)]
        match self.0.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => return Err(poisoned),
            // Held: a test that asked is told, and this thread then waits.
            Err(std::sync::TryLockError::WouldBlock) => WAITING.with(|tell| {
                if let Some(tell) = &*tell.borrow() {
                    tell();
                }
            }),
        }
        self.0.lock()
    }
}

#[cfg(test)]
thread_local! {
    /// What this thread's test asked to be told when it finds a write guard
    /// held ([`Writes::tell_on_wait`]).
    static WAITING: std::cell::RefCell<Option<Box<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
impl Writes {
    /// **A test's: `tell` is called on this thread each time it finds a
    /// layer's write guard held**, just before it waits for the guard, until
    /// the returned [`Telling`] is dropped. Only this thread's own waits are
    /// told, so a test that spawns the write it watches hears that write and
    /// no other.
    pub(crate) fn tell_on_wait(tell: impl Fn() + 'static) -> Telling {
        WAITING.with(|waiting| *waiting.borrow_mut() = Some(Box::new(tell)));
        Telling
    }
}

/// A test's request to be told of a wait for a write guard, until it is
/// dropped ([`Writes::tell_on_wait`]).
#[cfg(test)]
pub(crate) struct Telling;

#[cfg(test)]
impl Drop for Telling {
    fn drop(&mut self) {
        WAITING.with(|waiting| *waiting.borrow_mut() = None);
    }
}

/// **An interaction's record, committed with its command's writes**
/// (ADR-0325, PW0348): its key (the session, the command and the
/// interaction), the arguments it was sent with, and what it answered as
/// ADR-0121 keeps it, at `at_ms` on the host's clock. Those recorded before
/// `forget_before_ms` are forgotten in the same transaction.
pub(crate) struct Recorded<'a> {
    pub key: &'a str,
    pub sent: &'a str,
    pub answer: &'a str,
    pub at_ms: u64,
    pub forget_before_ms: u64,
}

/// One thing a command handed the outbox: its declaration's path, and the
/// values the command computed.
pub(crate) type Handed = (String, Vec<Val>);

/// **An entry a command drops** (ADR-0209, ADR-0256): its query's path, and
/// the value at each of its parameters, `None` where the command wrote `_`,
/// every value there.
pub(crate) type Dropped = (String, Vec<Option<Val>>);

/// **What a layer's outbox committed** (ADR-0246): the events, then the
/// invalidated entries, each in the order the command handed them.
pub(crate) type Outboxed = (Vec<Handed>, Vec<Dropped>);

/// **What a database provides** (ADR-0207's vocabulary, ADR-0246): the
/// isolation a command's transaction gets, what a read may promise, and
/// whether it tells what changed once committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Provided {
    /// `serializable`, `snapshot`, `read_committed` or `none`.
    pub transactions: String,
    pub reads: BTreeSet<String>,
    pub feed: bool,
}

impl Provided {
    /// What the host's own database gives (ADR-0005, ADR-0207).
    pub(crate) fn host_database() -> Provided {
        Provided {
            transactions: "serializable".to_string(),
            reads: BTreeSet::from(["strong".to_string()]),
            feed: false,
        }
    }
}

/// **A source's clauses, as `pw build` wrote them** (`sources.json`).
#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct Declared {
    pub name: String,
    pub holds: Vec<String>,
    pub transactions: String,
    pub reads: Vec<String>,
    pub changes: String,
}

/// How much an isolation prevents (Berenson et al., SIGMOD 1995), in the
/// checker's order: serializable, snapshot, read committed, none.
fn isolation(word: &str) -> u8 {
    match word {
        "serializable" => 3,
        "snapshot" => 2,
        "read_committed" => 1,
        _ => 0,
    }
}

/// **Does what a database provides give what a source states?**
/// (ADR-0246): its transactions at least as isolated, each promise its reads
/// make (`strong` gives every one, and every database gives `eventual`), and
/// a feed of its changes where it states one. Each shortfall, one line.
pub(crate) fn shortfalls(declared: &Declared, provided: &Provided) -> Vec<String> {
    let mut out = Vec::new();
    if isolation(&declared.transactions) > isolation(&provided.transactions) {
        out.push(format!(
            "`{}` states `transactions {}`, and the database's are {}",
            declared.name, declared.transactions, provided.transactions
        ));
    }
    for read in &declared.reads {
        let given = read == "eventual"
            || provided.reads.contains("strong")
            || provided.reads.contains(read);
        if !given {
            out.push(format!(
                "`{}` states `reads {read}`, and the database's reads give {}",
                declared.name,
                provided
                    .reads
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if declared.changes == "feed" && !provided.feed {
        out.push(format!(
            "`{}` states `changes feed`, and its data layer delivers no feed of its changes",
            declared.name
        ));
    }
    out
}

/// **What a layer's database must give, and each way it falls short**
/// (ADR-0246): each declared source holding a resource the layer's grants
/// name (`database.read<Post>` names `Post`), and, for a resource no source
/// holds, the host's own database's guarantees (ADR-0207).
pub(crate) fn held_to(sources: &[Declared], grants: &[&str], provided: &Provided) -> Vec<String> {
    let resources: BTreeSet<&str> = grants
        .iter()
        .filter_map(|g| {
            g.strip_prefix("database.read<")
                .or_else(|| g.strip_prefix("database.write<"))
                .or_else(|| g.strip_prefix("database.allocate<"))
                .and_then(|r| r.strip_suffix('>'))
        })
        .collect();
    let mut out = Vec::new();
    for source in sources
        .iter()
        .filter(|s| s.holds.iter().any(|h| resources.contains(h.as_str())))
    {
        out.extend(shortfalls(source, provided));
    }
    let unheld: Vec<&str> = resources
        .iter()
        .copied()
        .filter(|r| !sources.iter().any(|s| s.holds.iter().any(|h| h == r)))
        .collect();
    if !unheld.is_empty() {
        let host = Provided::host_database();
        let implied = Declared {
            name: format!("the host's database, holding {}", unheld.join(", ")),
            holds: unheld.iter().map(|r| r.to_string()).collect(),
            transactions: host.transactions,
            reads: host.reads.into_iter().collect(),
            changes: "none".to_string(),
        };
        out.extend(shortfalls(&implied, provided));
    }
    out
}
