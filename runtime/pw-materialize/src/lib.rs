//! E6 — the materializer (charter §14 M6 tasks 2, 4, 5, 6, 8).
//!
//! ISR regenerates a route when a timer expires. This regenerates a fragment
//! when something it depends on changed, and the difference is not efficiency —
//! it is that the second one can be **wrong in a way you can see**. A timer that
//! is too long serves stale content and a timer that is too short serves the
//! same content again; neither is an error, so neither is ever fixed.
//!
//! # The three things that are actually hard
//!
//! **Losing an event.** An event published after a commit can be lost between
//! the two, and then nothing regenerates — this milestone's failure, arriving
//! through the door labelled "reliable messaging". Published before the commit,
//! it can describe a change that then rolls back. So the event and the state
//! change are ONE transaction, in one store (ADR-0019).
//!
//! **Delivering it twice.** Avoided rather than prevented. An event here is *a
//! reason to look at the graph*, never *an instruction to regenerate*, so
//! processing one twice reaches the same conclusion twice and the second
//! regeneration is skipped because the first already produced an entry at that
//! version. Exactly-once delivery is the expensive thing, and an idempotent
//! consumer does not need it.
//!
//! **Everyone regenerating at once.** A popular entry expiring is N concurrent
//! readers finding a miss and N concurrent regenerations of the same thing,
//! which is how a cache turns a traffic spike into an origin outage.
//! [`Materializer::regenerate`] admits one per key and the rest wait for its
//! answer.
//!
//! # What is measured here and what is not
//!
//! Like `pw-tasks` (ADR-0016) this is **behaviour**. A passing test here does
//! not make misuse a compile error — the compiler half of E6 is `pw-core`'s
//! graph and its three rules. What this proves is that the policy those rules
//! check can be honoured, and, where it is violated, what breaks.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use rusqlite::{Connection, OptionalExtension, params};

pub mod graph;
pub use graph::{Dimension, EdgeKind, Graph};

/// Milliseconds since the runtime started. A test owns it, as in `pw-resource`:
/// freshness and duration are both time, and a test that sleeps is a test that
/// gets muted.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicU64>);

impl Clock {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    pub fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

/// One typed event, as a command emitted it.
///
/// `name` is the declaration's path in the graph — `Events.MenuChanged` — so a
/// consumer joins against the graph rather than against a naming convention.
/// `args` are its parameters in declaration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub name: String,
    pub args: Vec<String>,
}

impl Event {
    pub fn new(name: &str, args: &[&str]) -> Event {
        Event {
            name: name.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }
}

/// A row in the outbox, once committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Committed {
    pub id: i64,
    pub event: Event,
}

/// **A run a command scheduled** (the scheduled-commands track): the
/// command's component, its arguments as a press sends them (a JSON array),
/// the user on whose behalf it runs, when it is due on the host's clock, and
/// how many times it has run and failed. Its `id` is this scheduling's: one
/// scheduled again is another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledRun {
    /// Versioned scheduler completion protocol; legacy0 requires reconciliation.
    pub protocol: i64,
    pub id: i64,
    pub command: String,
    pub args: String,
    pub user: String,
    pub due_ms: i64,
    pub attempts: i64,
    /// Why it failed for good, where it did: kept, and never run again.
    pub failed: Option<String>,
}

/// What one entry of a materialized fragment is keyed by.
///
/// The fragment, the argument that identifies the instance, and every dimension
/// the declaration says the key separates. Dimensions are part of the key
/// rather than part of the value because two readers who should see different
/// content must not share an entry — and a cache serving the wrong reader does
/// so with a HIT, which no invalidation test finds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryKey {
    pub fragment: String,
    pub key: Vec<String>,
    /// `(dimension, value)`, sorted, so two spellings of one key are one key.
    pub dimensions: Vec<(String, String)>,
}

impl EntryKey {
    /// The storage key for a semantic entry identity.
    ///
    /// Architect ruling, 2026-08-06: `EntryIdentity` is the one answer to
    /// "which logical resource entry", and this crate derives its own
    /// representation from it rather than being that answer.
    ///
    /// Readable on purpose — it never leaves the process, and a storage key a
    /// person can read is a storage key a person can debug. That readability is
    /// also exactly why it must not go on the wire: it publishes the session
    /// and the resource name, and it is free to acquire a shard or a namespace
    /// without any of that being a protocol change.
    pub fn from_identity(identity: &pw_resource::EntryIdentity) -> EntryKey {
        let key: Vec<&str> = identity.logical_key.iter().map(String::as_str).collect();
        let mut out =
            EntryKey::new(&identity.resource, &key).with("partition", &identity.partition_text());
        if let Some(generation) = &identity.compatibility {
            out = out.with("generation", generation);
        }
        out
    }

    pub fn new(fragment: &str, key: &[&str]) -> EntryKey {
        EntryKey {
            fragment: fragment.to_string(),
            key: key.iter().map(|k| k.to_string()).collect(),
            dimensions: Vec::new(),
        }
    }

    pub fn with(mut self, dimension: &str, value: &str) -> EntryKey {
        self.dimensions
            .push((dimension.to_string(), value.to_string()));
        self.dimensions.sort();
        self.dimensions.dedup_by(|a, b| a.0 == b.0);
        self
    }

    /// The **logical** key: what the application decided.
    ///
    /// Not a storage identity. `Materializer::physical` adds the compatibility
    /// generation, which is the platform's, and this type deliberately cannot
    /// produce one on its own — see the note there.
    fn logical(&self) -> String {
        let dims: Vec<String> = self
            .dimensions
            .iter()
            .map(|(d, v)| format!("{d}={v}"))
            .collect();
        format!(
            "{}({})[{}]",
            self.fragment,
            self.key.join(","),
            dims.join(",")
        )
    }
}

/// A materialized entry, with what produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub body: String,
    /// The outbox id that caused this regeneration, or `None` for the first
    /// materialization. Charter §14 M6 task 5 — "records causality".
    pub because: Option<i64>,
    pub generated_at: u64,
    pub duration_ms: u64,
    /// Set when the entry is known to be out of date and has not been replaced.
    pub stale: bool,
}

/// What a read got, and how.
///
/// A four-way answer rather than `Option<String>`, because the difference
/// between "fresh", "known stale but policy allows it" and "there is nothing"
/// is what charter §14 M6 gate item 3 is about, and a caller that cannot see
/// the difference cannot follow the policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Fresh(String),
    /// Serving an entry that is known out of date, because `fallback
    /// last_known_good` says that is better than an error.
    LastKnownGood(String),
    /// The entry is stale and the policy does not allow serving it.
    Stale,
    Missing,
}

/// What a regeneration attempt did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regenerated {
    /// This call did the work.
    Fresh,
    /// Another call was already doing it; this one waited and took its answer.
    /// Charter §14 M6 gate item 5 — bounded regeneration concurrency.
    Coalesced,
    /// Nothing to do: an entry at this version already exists. The duplicate
    /// event's answer, and the reason duplicates are harmless.
    AlreadyCurrent,
    /// The producer failed. The previous entry, if any, is left in place.
    Failed,
}

/// How stale an entry may be served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// `fallback last_known_good`: serve it and say so.
    LastKnownGood,
    /// Serve nothing rather than something out of date.
    None,
}

/// The declared policy for one fragment, from its `materialize` block.
#[derive(Debug, Clone)]
pub struct FragmentPolicy {
    pub fallback: Fallback,
    /// `stampede single_flight`. False admits every caller, which exists so a
    /// test can show the difference rather than assert it.
    pub single_flight: bool,
}

impl Default for FragmentPolicy {
    fn default() -> Self {
        FragmentPolicy {
            fallback: Fallback::LastKnownGood,
            single_flight: true,
        }
    }
}

/// Something the materializer did, for the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trace {
    Emitted {
        id: i64,
        event: String,
    },
    Consumed {
        id: i64,
        event: String,
    },
    /// An event arrived and matched no edge. Recorded rather than dropped: an
    /// event nothing listens for is either a graph that is missing an edge or
    /// a command emitting something nobody wants, and both are worth seeing.
    NoSubscriber {
        id: i64,
        event: String,
    },
    /// Listened for, but not by anything this caller named. Left pending.
    ///
    /// Distinct from `NoSubscriber` on purpose: one says "nobody wants this",
    /// the other says "somebody wants this and they were not here". Merging
    /// them would hide the difference between a graph gap and a scheduling gap.
    Deferred {
        id: i64,
        event: String,
    },
    Invalidated {
        entry: String,
        because: i64,
    },
    Regenerated {
        entry: String,
        duration_ms: u64,
    },
    Coalesced {
        entry: String,
    },
    AlreadyCurrent {
        entry: String,
    },
    Failed {
        entry: String,
        error: String,
    },
    ServedLastKnownGood {
        entry: String,
    },
}

/// The store: application state, the outbox, and the materialized entries.
pub struct Materializer {
    queue_authority: QueueAuthority,
    db: Mutex<Connection>,
    clock: Clock,
    /// The compatibility generation every entry is namespaced by.
    compatibility: String,
    entries: Mutex<BTreeMap<String, Entry>>,
    /// One token per producer, including concurrent producers allowed by
    /// policy. Always lock flights before entries when both are needed.
    in_flight: Mutex<Vec<Arc<str>>>,
    done: Condvar,
    trace: Mutex<Vec<Trace>>,
    policies: Mutex<BTreeMap<String, FragmentPolicy>>,
}

impl Materializer {
    /// An in-memory store, for one compatibility generation.
    ///
    /// The generation is a **constructor parameter**, so a materializer cannot
    /// exist without one. It used to be a cache-key dimension the author wrote
    /// as `code_version included_in_key`, with `PW5102` making the omission an
    /// error.
    ///
    /// Architect ruling, 2026-08-06:
    ///
    /// > If every shared materialization must be separated across incompatible
    /// > code generations, that is platform mechanism, not application policy.
    ///
    /// The same reasoning as `Authorised` in E7V: the way to guarantee
    /// something is not to check that a caller did it, it is to leave no way to
    /// skip it. A rule saying "remember to write this" is a rule that measures
    /// whether people remember.
    ///
    /// The schema is created here so a test never has a half-built database.
    pub fn new(clock: Clock, compatibility: &str) -> Materializer {
        let db = Connection::open_in_memory().expect("open in-memory sqlite");
        db.execute_batch(
            "CREATE TABLE state (
                 name  TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE outbox (
                 id    INTEGER PRIMARY KEY AUTOINCREMENT,
                 event TEXT NOT NULL,
                 args  TEXT NOT NULL
             );
             CREATE TABLE interactions (
                 key    TEXT PRIMARY KEY,
                 sent   TEXT NOT NULL,
                 answer TEXT NOT NULL,
                 at_ms  INTEGER NOT NULL
             );
             CREATE INDEX interactions_at ON interactions (at_ms);
             CREATE TABLE schedules (
                 id       INTEGER PRIMARY KEY AUTOINCREMENT,
                 key      TEXT NOT NULL UNIQUE,
                 command  TEXT NOT NULL,
                 args     TEXT NOT NULL,
                 user_id  TEXT NOT NULL,
                 due_ms   INTEGER NOT NULL,
                 attempts INTEGER NOT NULL DEFAULT 0,
                 failed   TEXT,
                 protocol INTEGER NOT NULL DEFAULT 1 CHECK (protocol IN (0, 1))
             );
             CREATE INDEX schedules_due ON schedules (due_ms);",
        )
        .expect("schema");
        Materializer {
            queue_authority: QueueAuthority::new(),
            db: Mutex::new(db),
            clock,
            compatibility: compatibility.to_string(),
            entries: Mutex::new(BTreeMap::new()),
            in_flight: Mutex::new(Vec::new()),
            done: Condvar::new(),
            trace: Mutex::new(Vec::new()),
            policies: Mutex::new(BTreeMap::new()),
        }
    }

    /// The connection, recovering a poisoned lock.
    ///
    /// Deliberately not the same treatment as the in-memory maps. What this
    /// mutex protects is a SQLite connection, and what keeps its contents
    /// consistent across a panic is the TRANSACTION: an unwind drops the
    /// `Transaction` and rolls it back, so the database on the other side of
    /// the panic is exactly the database from before it.
    ///
    /// Poisoning would be right if a panic could leave the data half-written.
    /// It cannot, and treating the store as destroyed would mean a command
    /// that panicked took the materializer down with it — which is the
    /// availability failure charter §14 M6 task 8 asks about, caused by the
    /// mechanism meant to detect it.
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The storage identity: the application's logical key inside this
    /// build's compatibility namespace.
    ///
    /// Every read and write goes through here, which is what makes the
    /// namespace unforgettable rather than merely required. Two generations of
    /// the same program address different entries even for an identical logical
    /// key — the property `PW5102` used to ask the author to guarantee.
    fn physical(&self, key: &EntryKey) -> String {
        format!("{}|{}", self.compatibility, key.logical())
    }

    /// The generation this materializer serves.
    pub fn compatibility(&self) -> &str {
        &self.compatibility
    }

    pub fn declare(&self, fragment: &str, policy: FragmentPolicy) {
        self.policies
            .lock()
            .expect("policies")
            .insert(fragment.to_string(), policy);
    }

    fn policy(&self, fragment: &str) -> FragmentPolicy {
        self.policies
            .lock()
            .expect("policies")
            .get(fragment)
            .cloned()
            .unwrap_or_default()
    }

    pub fn trace(&self) -> Vec<Trace> {
        self.trace.lock().expect("trace").clone()
    }

    fn record(&self, t: Trace) {
        self.trace.lock().expect("trace").push(t);
    }

    /// Charter §14 M6 task 4: the state change and the event, atomically.
    ///
    /// `apply` runs inside the transaction and returns the events its change
    /// implies. If it panics or returns `Err`, the transaction rolls back and
    /// **neither** the state nor the event survives — which is the property
    /// this whole design exists for, and the one the crash-injection test
    /// attacks directly.
    pub fn command<E>(
        &self,
        apply: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<Vec<Event>, E>,
    ) -> Result<Vec<i64>, E> {
        let mut db = self.db();
        let tx = db.transaction().expect("begin");
        let events = match apply(&tx) {
            Ok(e) => e,
            Err(e) => {
                // Explicit, though the `Drop` would also roll back. A reader
                // should not have to know that to know what happens here.
                tx.rollback().expect("rollback");
                return Err(e);
            }
        };
        let mut ids = Vec::new();
        for ev in &events {
            // As a JSON array (ADR-0208): joined by a separator, one empty
            // value was read back as none, and an event carrying `""`
            // reached every entry.
            let args = serde_json::to_string(&ev.args).expect("strings encode");
            tx.execute(
                "INSERT INTO outbox (event, args) VALUES (?1, ?2)",
                params![ev.name, args],
            )
            .expect("insert outbox");
            ids.push(tx.last_insert_rowid());
        }
        tx.commit().expect("commit");
        for (id, ev) in ids.iter().zip(&events) {
            self.record(Trace::Emitted {
                id: *id,
                event: ev.name.clone(),
            });
        }
        Ok(ids)
    }

    /// **A command whose last step before its COMMIT is another store's**
    /// (track `data-path`, the integrator's ruling on S1 of 2026-11-02):
    /// [`Materializer::command`]'s transaction, `apply`'s change and its
    /// events written to the outbox, then `last` (a data layer publishing
    /// the command's rows, which readers may read at once), immediately
    /// before the COMMIT.
    ///
    /// - **Every refusal comes before `last`**: `apply`'s, and the outbox's,
    ///   an insert it refuses answered and rolled back, never a panic.
    ///   Refused, nothing is kept, and `last` never runs: no reader reads a
    ///   write whose records were not written.
    /// - **`last` refusing** rolls everything back.
    /// - **After `last`, only the COMMIT can fail.** It is rolled back, and
    ///   `uncommitted` is told why before the command is answered refused:
    ///   what `last` published has lost its records, and it is the caller's
    ///   to take back, or to stop serving.
    ///
    /// Until 2026-11-02 the data-path track's layer published inside
    /// `apply`, before the outbox: an outbox insert refused (an injected
    /// trigger) then panicked with the rows already read by others, and the
    /// interaction's record and the event lost.
    pub fn command_then<E: From<String>>(
        &self,
        apply: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<Vec<Event>, E>,
        last: impl FnOnce() -> Result<(), E>,
        uncommitted: impl FnOnce(&str),
    ) -> Result<Vec<i64>, E> {
        self.transaction_then(apply, last, uncommitted, false)
    }

    /// Publish a deletion whose only SQLite write is the outbox insert.
    /// Suppressed inserts and extra trigger writes must be caught before
    /// the caller publishes rows that it cannot take back.
    pub fn event_then(
        &self,
        event: Event,
        last: impl FnOnce() -> Result<(), String>,
        uncommitted: impl FnOnce(&str),
    ) -> Result<Vec<i64>, String> {
        self.transaction_then(|_| Ok(vec![event]), last, uncommitted, true)
    }

    fn transaction_then<E: From<String>>(
        &self,
        apply: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<Vec<Event>, E>,
        last: impl FnOnce() -> Result<(), E>,
        uncommitted: impl FnOnce(&str),
        single_insert: bool,
    ) -> Result<Vec<i64>, E> {
        let mut db = self.db();
        let tx = db
            .transaction()
            .map_err(|e| E::from(format!("the transaction did not begin: {e}")))?;
        // Each refusal before `last` rolls the transaction back; a rollback
        // that fails is made again by the transaction's drop.
        let events = match apply(&tx) {
            Ok(events) => events,
            Err(e) => {
                let _ = tx.rollback();
                return Err(e);
            }
        };
        let before = single_insert.then(|| tx.total_changes());
        let last = || {
            // changes counts the direct insert. total_changes also counts
            // trigger writes, including a replacement of the event payload.
            if let Some(before) = before
                && (tx.changes() != 1 || tx.total_changes().checked_sub(before) != Some(1))
            {
                return Err(E::from("expected one unchanged outbox insert".into()));
            }
            last()
        };
        let mut ids = Vec::new();
        for ev in &events {
            let written = serde_json::to_string(&ev.args)
                .map_err(|e| e.to_string())
                .and_then(|args| {
                    tx.execute(
                        "INSERT INTO outbox (event, args) VALUES (?1, ?2)",
                        params![ev.name, args],
                    )
                    .map_err(|e| e.to_string())
                });
            if let Err(why) = written {
                let _ = tx.rollback();
                return Err(E::from(format!(
                    "the outbox refused the event `{}`: {why}",
                    ev.name
                )));
            }
            ids.push(tx.last_insert_rowid());
        }
        if let Err(e) = last() {
            let _ = tx.rollback();
            return Err(e);
        }
        if let Err(e) = tx.commit() {
            let why = format!("the transaction did not commit after its last step: {e}");
            uncommitted(&why);
            return Err(E::from(why));
        }
        for (id, ev) in ids.iter().zip(&events) {
            self.record(Trace::Emitted {
                id: *id,
                event: ev.name.clone(),
            });
        }
        Ok(ids)
    }

    /// Set a state value inside a command's transaction.
    ///
    /// Exposed so a caller writes state without composing SQL. The transaction
    /// is the caller's — this is the write, not the boundary — and a caller
    /// that reached for `rusqlite` directly would be taking a dependency on
    /// the store this crate exists to own.
    pub fn set_state(tx: &rusqlite::Transaction<'_>, name: &str, value: &str) {
        tx.execute(
            "INSERT OR REPLACE INTO state (name, value) VALUES (?1, ?2)",
            params![name, value],
        )
        .expect("state write");
    }

    /// **An interaction's answer, recorded in a command's transaction**
    /// (ADR-0325): its key, the arguments it was sent with, and what it
    /// answered, at `at_ms` on the host's clock. Committed with the command's
    /// state and events, or with none of them. A key recorded already is an
    /// error, and the transaction is the caller's to roll back.
    pub fn record_interaction(
        tx: &rusqlite::Transaction<'_>,
        key: &str,
        sent: &str,
        answer: &str,
        at_ms: u64,
    ) -> Result<(), String> {
        tx.execute(
            "INSERT INTO interactions (key, sent, answer, at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![key, sent, answer, i64::try_from(at_ms).unwrap_or(i64::MAX)],
        )
        .map(|_| ())
        .map_err(|e| format!("interaction `{key}` not recorded: {e}"))
    }

    /// **The interactions recorded before `before_ms` forgotten**, in a
    /// command's transaction (ADR-0325): a retry of one is a new request.
    pub fn prune_interactions(tx: &rusqlite::Transaction<'_>, before_ms: u64) {
        tx.execute(
            "DELETE FROM interactions WHERE at_ms < ?1",
            params![i64::try_from(before_ms).unwrap_or(i64::MAX)],
        )
        .expect("interactions pruned");
    }

    /// **An interaction's committed record** (ADR-0325), recorded at
    /// `since_ms` or later: the arguments it was sent with, and what it
    /// answered. One older is forgotten, pruned or not.
    pub fn recalled(&self, key: &str, since_ms: u64) -> Result<Option<(String, String)>, String> {
        let db = self.db();
        db.query_row(
            "SELECT sent, answer FROM interactions WHERE key = ?1 AND at_ms >= ?2",
            params![key, i64::try_from(since_ms).unwrap_or(i64::MAX)],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|_| "interaction receipt could not be read".to_string())
    }

    /// **A run scheduled in a command's transaction** (the
    /// scheduled-commands track): the one pending for `key`, a command and
    /// its arguments, replaced by a new scheduling, so one scheduled again
    /// moves. Committed with the command's state and events, or with none of
    /// them.
    pub fn schedule(
        tx: &rusqlite::Transaction<'_>,
        key: &str,
        command: &str,
        args: &str,
        user: &str,
        due_ms: i64,
    ) -> Result<(), String> {
        Materializer::unschedule(tx, key)?;
        tx.execute(
            "INSERT INTO schedules (key, command, args, user_id, due_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![key, command, args, user, due_ms],
        )
        .map(|_| ())
        .map_err(|e| format!("a run of `{command}` not scheduled: {e}"))
    }

    /// **The run pending for `key` cancelled**, in a command's transaction:
    /// nothing where none is.
    pub fn unschedule(tx: &rusqlite::Transaction<'_>, key: &str) -> Result<(), String> {
        tx.execute("DELETE FROM schedules WHERE key = ?1", params![key])
            .map(|_| ())
            .map_err(|e| format!("a run not cancelled: {e}"))
    }

    /// **The runs due at `now_ms`**, at most `limit`, earliest first; those
    /// failed for good aside.
    pub fn due_runs(&self, now_ms: i64, limit: usize) -> Vec<ScheduledRun> {
        self.runs(
            "WHERE failed IS NULL AND due_ms <= ?1 ORDER BY due_ms, id LIMIT ?2",
            params![now_ms, limit as i64],
        )
    }

    /// **Every run scheduled**, pending or failed for good, earliest first.
    pub fn scheduled_runs(&self) -> Vec<ScheduledRun> {
        self.runs("ORDER BY due_ms, id", params![])
    }

    fn runs(&self, filter: &str, values: &[&dyn rusqlite::ToSql]) -> Vec<ScheduledRun> {
        let db = self.db();
        let mut stmt = db
            .prepare(&format!(
                "SELECT id, command, args, user_id, due_ms, attempts, failed, protocol FROM schedules {filter}"
            ))
            .expect("prepare");
        let rows = stmt
            .query_map(values, |r| {
                Ok(ScheduledRun {
                    id: r.get(0)?,
                    command: r.get(1)?,
                    args: r.get(2)?,
                    user: r.get(3)?,
                    due_ms: r.get(4)?,
                    attempts: r.get(5)?,
                    failed: r.get(6)?,
                    protocol: r.get(7)?,
                })
            })
            .expect("query");
        rows.map(|r| r.expect("row")).collect()
    }

    /// **When the next pending run is due**, where one is.
    pub fn next_run(&self) -> Option<i64> {
        let db = self.db();
        db.query_row(
            "SELECT MIN(due_ms) FROM schedules WHERE failed IS NULL",
            [],
            |r| r.get::<_, Option<i64>>(0),
        )
        .expect("next run")
    }

    /// **A run answered**: its scheduling removed. One scheduled again since
    /// is another scheduling, and stays.
    pub fn ran(&self, id: i64) {
        let db = self.db();
        db.execute("DELETE FROM schedules WHERE id = ?1", params![id])
            .expect("a run removed");
    }

    /// **A run that failed**: to run again at `due_ms`, its `attempts` so
    /// far; or, `failed` with why, kept and never run again.
    pub fn retry(&self, id: i64, attempts: i64, due_ms: i64, failed: Option<&str>) {
        let db = self.db();
        db.execute(
            "UPDATE schedules SET attempts = ?2, due_ms = ?3, failed = ?4 WHERE id = ?1",
            params![id, attempts, due_ms, failed],
        )
        .expect("a run kept");
    }

    /// Read a state value, for tests that check the state and the outbox agree.
    pub fn state(&self, name: &str) -> Option<String> {
        let db = self.db();
        db.query_row(
            "SELECT value FROM state WHERE name = ?1",
            params![name],
            |r| r.get::<_, String>(0),
        )
        .ok()
    }

    /// Drop an entry. The next reader finds it `Missing` and regenerates it
    /// from state, so this frees memory and loses nothing: what a host does
    /// for a reader it has forgotten.
    pub fn evict(&self, key: &EntryKey) -> bool {
        !self.evict_many(std::slice::from_ref(key)).is_empty()
    }

    /// Retire a dependency chain together, even on a first read that has
    /// no entry yet. Removing a token prevents publication of the old body.
    /// A new producer for the same key gets a distinct token.
    pub fn evict_many(&self, keys: &[EntryKey]) -> BTreeMap<EntryKey, Entry> {
        let keys: BTreeMap<_, _> = keys.iter().map(|k| (self.physical(k), k)).collect();
        let mut flight = self.in_flight.lock().expect("in_flight");
        let mut entries = self.entries.lock().expect("entries");
        let before = flight.len();
        flight.retain(|id| !keys.contains_key(id.as_ref()));
        if before != flight.len() {
            self.done.notify_all();
        }
        keys.into_iter()
            .filter_map(|(id, key)| entries.remove(&id).map(|e| (key.clone(), e)))
            .collect()
    }

    /// How many materialized entries are held: what a sustained load
    /// measures beside the outbox.
    pub fn entry_count(&self) -> usize {
        self.entries.lock().expect("entries").len()
    }

    /// How many events the outbox holds: committed and not yet consumed. What
    /// a sustained load measures, because an event kept after it was consumed
    /// is memory nothing reads again.
    pub fn retained_events(&self) -> usize {
        let db = self.db();
        db.query_row("SELECT COUNT(*) FROM outbox", [], |r| r.get::<_, i64>(0))
            .expect("count") as usize
    }

    /// Events committed and not yet consumed, oldest first.
    pub fn pending(&self) -> Vec<Committed> {
        let db = self.db();
        let mut stmt = db
            .prepare("SELECT id, event, args FROM outbox ORDER BY id")
            .expect("prepare");
        let rows = stmt
            .query_map([], |r| {
                let args: String = r.get(2)?;
                Ok(Committed {
                    id: r.get(0)?,
                    event: Event {
                        name: r.get(1)?,
                        // Written by `command` above, as a JSON array.
                        args: serde_json::from_str(&args).map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                2,
                                rusqlite::types::Type::Text,
                                Box::new(e),
                            )
                        })?,
                    },
                })
            })
            .expect("query");
        rows.map(|r| r.expect("row")).collect()
    }

    /// A consumed event is deleted. Until 2026-09-25 it was marked with a
    /// `consumed_at` nothing ever read, and the outbox kept every event ever
    /// committed: 3,000 rows after 3,000 commands, all consumed (E10 gate item
    /// 3, `docs/evidence/E10/load.txt`). `AUTOINCREMENT` keeps a deleted id
    /// from being reused, so the order `pending` reads is still commit order.
    fn consume(&self, id: i64) {
        let db = self.db();
        db.execute("DELETE FROM outbox WHERE id = ?1", params![id])
            .expect("consume");
    }

    /// **Events their host has delivered, consumed** (track `store-pg`):
    /// those `command` committed as `ids`, once the host that committed them
    /// has regenerated what they reach and told each reader itself. A
    /// [`Materializer::drain`] consumes an event only where it reaches an
    /// instance its caller names, and keeps one it reaches none of for
    /// another caller; one whose readers the host tells without naming an
    /// instance here (a session's order, a cached query) was kept for good:
    /// a row for every order placed. One already consumed is left as it is.
    pub fn delivered(&self, ids: &[i64]) {
        for &id in ids {
            let event: Option<String> = {
                let db = self.db();
                let event = db
                    .query_row("SELECT event FROM outbox WHERE id = ?1", params![id], |r| {
                        r.get(0)
                    })
                    .ok();
                if event.is_some() {
                    db.execute("DELETE FROM outbox WHERE id = ?1", params![id])
                        .expect("consume");
                }
                event
            };
            if let Some(event) = event {
                self.record(Trace::Consumed { id, event });
            }
        }
    }

    /// Read an entry, following the fragment's declared fallback policy.
    pub fn read(&self, key: &EntryKey) -> Read {
        let entries = self.entries.lock().expect("entries");
        match entries.get(&self.physical(key)) {
            None => Read::Missing,
            Some(e) if !e.stale => Read::Fresh(e.body.clone()),
            Some(e) => match self.policy(&key.fragment).fallback {
                Fallback::LastKnownGood => {
                    let body = e.body.clone();
                    drop(entries);
                    self.record(Trace::ServedLastKnownGood {
                        entry: self.physical(key),
                    });
                    Read::LastKnownGood(body)
                }
                Fallback::None => Read::Stale,
            },
        }
    }

    pub fn entry(&self, key: &EntryKey) -> Option<Entry> {
        self.entries
            .lock()
            .expect("entries")
            .get(&self.physical(key))
            .cloned()
    }

    /// Every entry that currently exists, by its key string.
    ///
    /// The regeneration test's instrument: "everything that does NOT recompute"
    /// is only checkable against the full set.
    pub fn all_entries(&self) -> BTreeMap<String, Entry> {
        self.entries.lock().expect("entries").clone()
    }

    /// Mark an entry out of date. Idempotent — marking twice is one mark, which
    /// is what makes a duplicate event harmless.
    pub fn invalidate(&self, key: &EntryKey, because: i64) {
        let id = self.physical(key);
        let mut entries = self.entries.lock().expect("entries");
        if let Some(e) = entries.get_mut(&id)
            && !e.stale
        {
            e.stale = true;
            drop(entries);
            self.record(Trace::Invalidated { entry: id, because });
        }
    }

    /// Produce an entry, admitting one caller per key.
    ///
    /// `produce` returns the body, or an error the materializer records without
    /// destroying what is already there — charter §14 M6 task 8's "regeneration
    /// failure". A failed regeneration must not turn a stale entry into no
    /// entry, because the stale one is what `last_known_good` serves.
    pub fn regenerate(
        &self,
        key: &EntryKey,
        because: Option<i64>,
        produce: impl FnOnce() -> Result<String, String>,
    ) -> Regenerated {
        let id = self.physical(key);

        let single_flight = self.policy(&key.fragment).single_flight;
        let mut flight = self.in_flight.lock().expect("in_flight");
        if let Some(e) = self.entries.lock().expect("entries").get(&id)
            && !e.stale
        {
            self.record(Trace::AlreadyCurrent { entry: id.clone() });
            return Regenerated::AlreadyCurrent;
        }
        if single_flight
            && let Some(active) = flight.iter().find(|token| token.as_ref() == id).cloned()
        {
            // Only wait for the producer we joined. It may be evicted
            // while a new generation for the same key is already running.
            while flight.iter().any(|token| Arc::ptr_eq(token, &active)) {
                flight = self.done.wait(flight).expect("wait");
            }
            self.record(Trace::Coalesced { entry: id.clone() });
            return Regenerated::Coalesced;
        }
        let token = Arc::<str>::from(id.as_str());
        flight.push(token.clone());
        drop(flight);
        // On unwind clear only this producer and wake its waiters.
        let guard = FlightGuard { owner: self, token };

        let started = self.clock.now();
        let produced = produce();
        let finished = self.clock.now();

        match produced {
            Ok(body) => {
                let flight = self.in_flight.lock().expect("in_flight");
                if !flight.iter().any(|token| Arc::ptr_eq(token, &guard.token)) {
                    self.record(Trace::Failed {
                        entry: id,
                        error: "evicted during regeneration".into(),
                    });
                    return Regenerated::Failed;
                }
                self.entries.lock().expect("entries").insert(
                    id.clone(),
                    Entry {
                        body,
                        because,
                        generated_at: finished,
                        duration_ms: finished.saturating_sub(started),
                        stale: false,
                    },
                );
                self.record(Trace::Regenerated {
                    entry: id.clone(),
                    duration_ms: finished.saturating_sub(started),
                });
                Regenerated::Fresh
            }
            Err(error) => {
                self.record(Trace::Failed {
                    entry: id.clone(),
                    error,
                });
                Regenerated::Failed
            }
        }
    }

    /// Consume every committed event, invalidating what the graph says it
    /// affects. Charter §14 M6 task 5, first three lines.
    ///
    /// Invalidation and regeneration are separate on purpose: `regenerate
    /// on_invalidation` is one declared policy and `regenerate on_read` is
    /// another, and a materializer that always did both could only implement
    /// the first.
    ///
    /// Coalescing happens here, not at the reader: N events naming one entry
    /// mark it once, so a burst of `InventoryChanged` for one store is one
    /// regeneration rather than N.
    pub fn drain(&self, g: &Graph, instances: &[EntryKey]) -> Vec<(EntryKey, i64)> {
        let mut invalidated: Vec<(EntryKey, i64)> = Vec::new();
        for c in self.pending() {
            // Every listener, not only the materializations: an `EntryKey`
            // names a cached node, and a cached query is one.
            let fragments = g.listeners_for(&c.event.name);
            if fragments.is_empty() {
                self.record(Trace::NoSubscriber {
                    id: c.id,
                    event: c.event.name.clone(),
                });
                self.consume(c.id);
                continue;
            }
            let mut matched = false;
            for key in instances {
                // The narrowing the whole milestone is about. An event's
                // arguments are matched against the entry's key, position by
                // position as its listener binds them (ADR-0091), so
                // `MenuChanged(store_47)` reaches store 47's fragment and no
                // other store's, and `InventoryChanged(store_47, item)` does
                // too. An event with NO arguments matches every instance,
                // which is the honest reading of "the menu changed" with
                // nothing said about which.
                //
                // And an entry that reads what the event reaches, at the key
                // its read supplies (ADR-0102): a fragment built from a store
                // is stale when the store is.
                if !g.reaches(&key.fragment, &c.event.name, &c.event.args, &key.key) {
                    continue;
                }
                matched = true;
                let already = self.entry(key).map(|e| e.stale).unwrap_or(true);
                self.invalidate(key, c.id);
                if !already {
                    invalidated.push((key.clone(), c.id));
                }
            }

            // An event with listeners that matched NONE of the instances this
            // caller supplied stays pending.
            //
            // `instances` is what the caller happens to know about, not the
            // set of everything that exists. Consuming here would destroy an
            // event on behalf of an instance the caller never named: two
            // sessions draining concurrently, and whichever ran first would
            // silently swallow the other's invalidation. The failure is
            // beautifully deniable — an occasional un-updated page, no error
            // anywhere, and a `Consumed` trace claiming the work was done.
            //
            // The `NoSubscriber` branch above still consumes, and correctly:
            // an event with no listeners at all cannot match a set the caller
            // has not thought of, because there is no set it could match.
            if !matched {
                self.record(Trace::Deferred {
                    id: c.id,
                    event: c.event.name.clone(),
                });
                continue;
            }
            self.record(Trace::Consumed {
                id: c.id,
                event: c.event.name.clone(),
            });
            self.consume(c.id);
        }
        invalidated
    }
}

/// Clears a key from the in-flight set on the way out, panic or not.
struct FlightGuard<'a> {
    owner: &'a Materializer,
    token: Arc<str>,
}

impl Drop for FlightGuard<'_> {
    fn drop(&mut self) {
        let mut flight = self
            .owner
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        flight.retain(|token| !Arc::ptr_eq(token, &self.token));
        self.owner.done.notify_all();
    }
}

mod scheduled;
pub use scheduled::QueueAuthority;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_rejects_a_running_producer_without_disturbing_a_neighbor() {
        for single_flight in [true, false] {
            let m = Materializer::new(Clock::new(), "test");
            m.declare(
                "reply",
                FragmentPolicy {
                    single_flight,
                    ..Default::default()
                },
            );
            let target = EntryKey::new("reply", &["1"]);
            let neighbor = EntryKey::new("reply", &["2"]);
            let made = m.regenerate(&neighbor, None, || {
                let late = m.regenerate(&target, None, || {
                    assert!(!m.evict(&target), "first read has no stored body");
                    Ok("deleted".into())
                });
                assert_ne!(late, Regenerated::Fresh);
                assert_eq!(m.read(&target), Read::Missing);
                Ok("kept".into())
            });
            assert_eq!(made, Regenerated::Fresh);
            assert_eq!(m.read(&neighbor), Read::Fresh("kept".into()));
            assert_eq!(
                m.regenerate(&target, None, || Ok("current".into())),
                Regenerated::Fresh
            );
            assert_eq!(m.read(&target), Read::Fresh("current".into()));
        }
    }

    #[test]
    fn an_evicted_producer_cannot_replace_a_newer_body_at_the_same_key() {
        let m = Materializer::new(Clock::new(), "test");
        let key = EntryKey::new("reply", &["1"]);
        let late = m.regenerate(&key, None, || {
            m.evict(&key);
            let replacement = m.regenerate(&key, Some(7), || Ok("new".into()));
            assert_eq!(replacement, Regenerated::Fresh);
            Ok("deleted".into())
        });
        assert_eq!(late, Regenerated::Failed);
        assert_eq!(m.read(&key), Read::Fresh("new".into()));
    }

    #[test]
    fn a_receipt_decode_error_is_not_a_missing_committed_interaction() {
        let m = Materializer::new(Clock::new(), "receipt-read-fault");
        m.command::<String>(|tx| {
            Materializer::set_state(tx, "receipt-business", "committed");
            Materializer::record_interaction(tx, "receipt-key", "sent", "answer", 10)?;
            Ok(Vec::new())
        })
        .expect("the state and receipt actually committed");
        assert_eq!(
            m.recalled("receipt-key", 0),
            Ok(Some(("sent".to_string(), "answer".to_string()))),
            "healthy committed receipt neighbor"
        );
        assert!(
            m.recalled("absent-key", 0) == Ok(None),
            "genuine missing neighbor"
        );
        {
            let db = m.db();
            db.execute(
                "UPDATE interactions SET answer = ?1 WHERE key = 'receipt-key'",
                params![vec![0xff_u8]],
            )
            .expect("only the stored answer is faulted");
            let physical: (String, String) = db
                .query_row(
                    "SELECT sent, typeof(answer) FROM interactions WHERE key = 'receipt-key'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .expect("the actual row remains");
            assert_eq!(physical, ("sent".to_string(), "blob".to_string()));
            let decoded = db.query_row(
                "SELECT answer FROM interactions WHERE key = 'receipt-key'",
                [],
                |row| row.get::<_, String>(0),
            );
            decoded.expect_err("the owned read fault is an actual decode error");
        }
        // A physically committed but unreadable receipt is an error, never
        // an absence that permits the host to evaluate the command again.
        assert!(
            m.recalled("receipt-key", 0).is_err(),
            "a committed receipt decode failure was silently reported as a miss"
        );
    }

    /// What [`Materializer::command_then`] did, step by step: whether its
    /// last step ran, and whether it was told the COMMIT failed after it.
    #[derive(Debug, Default, PartialEq)]
    struct Steps {
        last: bool,
        uncommitted: Option<String>,
    }

    /// `command_then` writing a state row and one event, with `last` given.
    fn then(
        m: &Materializer,
        value: &str,
        last: Result<(), String>,
    ) -> (Result<Vec<i64>, String>, Steps) {
        let steps = std::cell::RefCell::new(Steps::default());
        let answer = m.command_then::<String>(
            |tx| {
                Materializer::set_state(tx, "row", value);
                Ok(vec![Event::new("Events.Changed", &[value])])
            },
            || {
                steps.borrow_mut().last = true;
                last
            },
            |why| steps.borrow_mut().uncommitted = Some(why.to_string()),
        );
        (answer, steps.into_inner())
    }

    /// **A command's last step comes after its every record, immediately
    /// before its COMMIT** (track `data-path`, the integrator's ruling on S1
    /// of 2026-11-02): an outbox that refuses the event is answered, rolled
    /// back, and its last step never runs (no panic, nothing published); a
    /// last step that refuses rolls it all back; and a COMMIT that fails
    /// after the last step is rolled back and told, so its caller takes back
    /// or closes what the last step published. The neighbour commits all.
    #[test]
    fn a_commands_last_step_runs_after_its_records_and_a_commit_failing_after_it_is_told() {
        // The neighbour: committed, the last step run once, nothing told.
        let m = Materializer::new(Clock::new(), "then");
        let (answer, steps) = then(&m, "first", Ok(()));
        assert!(
            answer.as_ref().is_ok_and(|ids| ids.len() == 1),
            "{answer:?}"
        );
        assert_eq!(
            steps,
            Steps {
                last: true,
                uncommitted: None
            }
        );
        assert_eq!(m.state("row").as_deref(), Some("first"));
        assert_eq!(m.retained_events(), 1);
        // The outbox refuses: answered, rolled back, the last step not run.
        m.db()
            .execute_batch(
                "CREATE TRIGGER refuse_outbox BEFORE INSERT ON outbox \
                 BEGIN SELECT RAISE(ABORT, 'outbox refused'); END;",
            )
            .expect("the outbox's fault");
        let (answer, steps) = then(&m, "second", Ok(()));
        assert!(
            answer
                .as_ref()
                .is_err_and(|why| why.contains("outbox refused")),
            "{answer:?}"
        );
        assert_eq!(
            steps,
            Steps::default(),
            "no last step after a refused record"
        );
        assert_eq!(m.state("row").as_deref(), Some("first"));
        m.db()
            .execute_batch("DROP TRIGGER refuse_outbox")
            .expect("the fault removed");
        // The last step refuses: everything rolls back.
        let (answer, steps) = then(&m, "third", Err("the layer refused".into()));
        assert_eq!(answer, Err("the layer refused".to_string()));
        assert_eq!(
            steps,
            Steps {
                last: true,
                uncommitted: None
            }
        );
        assert_eq!(m.state("row").as_deref(), Some("first"));
        assert_eq!(m.retained_events(), 1, "no event of a refused command");
        // The COMMIT fails after the last step (a deferred foreign key the
        // outbox's trigger breaks, which SQLite holds at COMMIT): rolled
        // back, and told.
        m.db()
            .execute_batch(
                "PRAGMA foreign_keys = ON; \
                 CREATE TABLE fault_parent (id TEXT PRIMARY KEY); \
                 CREATE TABLE fault_child (parent TEXT REFERENCES fault_parent (id) \
                     DEFERRABLE INITIALLY DEFERRED); \
                 CREATE TRIGGER break_commit AFTER INSERT ON outbox \
                 BEGIN INSERT INTO fault_child VALUES ('missing'); END;",
            )
            .expect("the commit's fault");
        let (answer, steps) = then(&m, "fourth", Ok(()));
        assert!(
            answer
                .as_ref()
                .is_err_and(|why| why.contains("did not commit")),
            "{answer:?}"
        );
        assert!(steps.last, "the last step ran, before the COMMIT");
        assert!(
            steps
                .uncommitted
                .as_deref()
                .is_some_and(|why| why.contains("FOREIGN KEY")),
            "{steps:?}"
        );
        assert_eq!(m.state("row").as_deref(), Some("first"), "rolled back");
        assert_eq!(m.retained_events(), 1);
        // The fault taken away, the next command commits.
        m.db()
            .execute_batch("DROP TRIGGER break_commit")
            .expect("the fault removed");
        let (answer, steps) = then(&m, "fifth", Ok(()));
        assert!(answer.is_ok(), "{answer:?}");
        assert_eq!(
            steps,
            Steps {
                last: true,
                uncommitted: None
            }
        );
        assert_eq!(m.state("row").as_deref(), Some("fifth"));
    }

    #[test]
    fn an_entry_key_is_its_dimensions_too() {
        let a = EntryKey::new("F", &["47"]).with("locale", "en");
        let b = EntryKey::new("F", &["47"]).with("locale", "fr");
        assert_ne!(a.logical(), b.logical(), "two locales are two entries");

        // Order of declaration must not make two spellings of one key differ.
        let c = EntryKey::new("F", &["47"])
            .with("locale", "en")
            .with("tenant", "acme");
        let d = EntryKey::new("F", &["47"])
            .with("tenant", "acme")
            .with("locale", "en");
        assert_eq!(c.logical(), d.logical());
    }

    /// **What a host delivered is consumed** (track `store-pg`): an event
    /// no instance a drain names reaches stays pending, and is consumed once
    /// its host says it delivered it; another commit's is not.
    #[test]
    fn an_event_its_host_delivered_is_consumed() {
        let m = Materializer::new(Clock::new(), "build");
        let ids = m
            .command::<String>(|_| Ok(vec![Event::new("Events.OrderChanged", &["a"])]))
            .expect("committed");
        let other = m
            .command::<String>(|_| Ok(vec![Event::new("Events.OrderChanged", &["b"])]))
            .expect("committed");
        assert_eq!(m.retained_events(), 2);
        m.delivered(&ids);
        assert_eq!(m.retained_events(), 1, "the other commit's is kept");
        m.delivered(&ids);
        assert_eq!(m.retained_events(), 1, "once");
        m.delivered(&other);
        assert_eq!(m.retained_events(), 0);
    }

    /// The property that replaced `PW5102`.
    ///
    /// Two generations of the same program, the same logical key, and no shared
    /// storage — guaranteed by there being no way to build a `Materializer`
    /// without a generation, rather than by a rule asking the author to write
    /// one.
    #[test]
    fn two_generations_of_one_program_never_share_an_entry() {
        let key = EntryKey::new("F", &["47"]).with("locale", "en");
        let a = Materializer::new(Clock::new(), "build-a");
        let b = Materializer::new(Clock::new(), "build-b");

        a.regenerate(&key, None, || Ok("markup from build a".to_string()));
        assert_eq!(
            b.read(&key),
            Read::Missing,
            "build B is not served A's entry"
        );

        b.regenerate(&key, None, || Ok("markup from build b".to_string()));
        assert_eq!(a.read(&key), Read::Fresh("markup from build a".to_string()));
        assert_eq!(b.read(&key), Read::Fresh("markup from build b".to_string()));

        // The control: the same generation DOES share, or the test above holds
        // for a store that never returns anything.
        let a2 = Materializer::new(Clock::new(), "build-a");
        assert_eq!(
            a2.physical(&key),
            a.physical(&key),
            "one generation, one storage identity"
        );
    }
}
