//! **The platform's tables beside a program's, and what a command does in
//! them** (ADR-0338 1.3 and 5.2; track `durable-tables`): the runs commands
//! schedule (ADR-0334), and the sessions and sign-ins a deployment keeps
//! where its hosts share them (ADR-0369), in the adapter's schema, made by
//! its platform migration `0002_runs_and_sessions` (`migrate.rs`).
//!
//! - **A command's runs are statements of its transaction**:
//!   [`Command::consume`] takes the run the command completes (first: a run
//!   that schedules itself again is taken before its next generation is
//!   written), and [`Command::schedule`] writes each scheduling (the run
//!   pending for its key replaced, or cancelled). Both commit with the
//!   command's rows, its interaction's record and its outbox
//!   ([`crate::Prepared::publish_with`]), or not at all: a host never keeps
//!   a run whose scheduling command rolled back, or a scheduling whose run it
//!   lost. A run no longer the one selected is told apart from one whose
//!   deletion another hand suppressed: the first is not current, the second
//!   a refusal.
//! - **A command acts for a session it holds to its end**
//!   ([`PgTables::begin_fenced`], the PostgreSQL layers' fence of ADR-0369):
//!   the session's lock taken on the command's own connection before the
//!   command takes the host's turn, so a command waiting for its session
//!   holds no other session's command up; its transaction begun after the
//!   wait; the session's row locked in it; and the session as the command
//!   was admitted, still, at its start and again just before its `COMMIT`.
//!   The lock is given back once the command ends. A command is fenced from
//!   its first statement or never: there is no fencing a command that ran.
//! - **Sessions and sign-ins**, on connections of their own (at most
//!   [`SESSION_CONNECTIONS`]): an admission (its use recorded, one past its
//!   lifetimes forgotten), an opening and a closing, each a read-committed
//!   transaction under the session's lock, its connection closed rather than
//!   kept wherever it does not commit; an inspection, which reads and locks
//!   nothing; and sweeps, a bounded batch at a time, of the sessions past
//!   their lifetimes and the sign-ins past theirs (a sign-in's nonce and PKCE
//!   verifier are kept no longer than it lives).
//! - **The outbox's rows trimmed**: every host retains what it delivers, for
//!   the hosts sharing its database to read, until the shared retention age;
//!   older rows are removed a bounded batch at a time, oldest first, the
//!   highest removed id kept as the trim watermark
//!   ([`PgTables::trim_outbox`]).

use std::time::{Duration, Instant};

use crate::pool::{Conn, Lease};
use crate::sql::ident;
use crate::{Command, Error, Inner, PgTables, database};

/// **How long a fenced command, or a session's change, waits for the
/// session's lock or a row**, as the other PostgreSQL layers wait
/// (ADR-0369's five seconds), set in each transaction that may wait.
const LOCK_TIMEOUT: &str = "SET LOCAL lock_timeout = '5s'";

/// [`LOCK_TIMEOUT`], ending at `until` where that is sooner. Never none: a
/// timeout of zero is no timeout.
fn lock_timeout(until: Option<Instant>) -> String {
    let most = Duration::from_secs(5);
    let wait = until.map_or(most, |at| {
        at.saturating_duration_since(Instant::now())
            .clamp(Duration::from_millis(1), most)
    });
    format!("SET LOCAL lock_timeout = '{}ms'", wait.as_millis())
}

/// What a wait for a session's lock, or its row, failed as.
fn lock_waited(e: postgres::Error) -> Error {
    match e.code() {
        Some(&postgres::error::SqlState::LOCK_NOT_AVAILABLE) => Error::Locked(crate::pg(&e)),
        _ => database(e),
    }
}

/// **How long any statement on a session connection waits for a lock**, set
/// once on each (ADR-0389, amended 2026-11-02, as the other PostgreSQL
/// layers' session connections): an admission's read waits on no session
/// lock, but a lock on the table itself (a migration's) would hold it; past
/// the bound it fails, and its request is refused.
pub(crate) const SESSION_CONNECTION_LOCK_TIMEOUT: &str = "SET lock_timeout = '5s'";

/// **How many connections the sessions are read and written on at once**:
/// the PostgreSQL layers' bound (ADR-0369's `SESSION_CONNECTIONS`), apart
/// from the connections commands and reads take, so that a reader's
/// admission never waits for a place a command holds.
pub const SESSION_CONNECTIONS: usize = 8;

/// **A run a command scheduled**, as the platform keeps it (ADR-0334): its
/// command and arguments, the user it runs for, when it is due on the host's
/// clock, how many times it failed, and why it was kept failed for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: i64,
    pub command: String,
    pub args: String,
    pub user: String,
    pub due_ms: i64,
    pub attempts: i64,
    pub failed: Option<String>,
}

/// **A scheduling, as a command's commit writes it**: the run pending for
/// `key` replaced by one due at `due_ms`, or cancelled where it is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduling {
    pub key: String,
    pub command: String,
    pub args: String,
    pub user: String,
    pub due_ms: Option<i64>,
}

/// **A session as it is kept** (ADR-0369): the principal it is, and the
/// generation it was opened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub user: String,
    pub handle: String,
    pub name: String,
    pub issuer: String,
    pub epoch: [u8; 16],
}

/// **How long a session lives**, idle and in all, on the database's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lifetimes {
    pub idle: Duration,
    pub absolute: Duration,
}

/// **What a command is fenced on**: the session it acts for (its id's
/// SHA-256), the lifetimes it is held to, and the session the command was
/// admitted as, none where it was admitted as no one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    pub hash: Vec<u8>,
    pub lifetimes: Lifetimes,
    pub expected: Option<Session>,
    /// When its waits for the session's lock and row end, where that is
    /// sooner than the five seconds each may take.
    pub until: Option<Instant>,
}

/// A command's fence, and the key of the session's lock its connection
/// holds from before its turn to its end.
#[derive(Debug)]
pub(crate) struct Fenced {
    pub(crate) fence: Fence,
    pub(crate) key: i64,
}

/// **The platform's statements for runs and sessions**, in the adapter's
/// schema, each prepared once on each connection that runs it.
pub(crate) struct Statements {
    due: String,
    next: String,
    left: String,
    one: String,
    held_run: String,
    retry: String,
    consume: String,
    unschedule: String,
    schedule: String,
    keep_payment: String,
    payer: String,
    held_payer: String,
    held_payments: String,
    follow: [String; 3],
    every: String,
    forget: String,
    set: String,
    live: String,
    row: String,
    admission: String,
    admit: String,
    open: String,
    close: String,
    begin_sign_in: String,
    take_sign_in: String,
    sweep_sessions: String,
    sweep_sign_ins: String,
    trim_outbox: String,
    forget_interactions: String,
    look_through_interactions: String,
}

const RUN: &str = "id, command, args, user_id, due_ms, attempts, failed";
const SESSION: &str = "user_id, handle, name, issuer, epoch";

impl Statements {
    pub(crate) fn of(schema: &str) -> Statements {
        let s = ident(schema);
        let runs = format!("{s}.pw_runs");
        let payments = format!("{s}.pw_payments");
        let sessions = format!("{s}.pw_sessions");
        let sign_ins = format!("{s}.pw_sign_ins");
        let outbox = format!("{s}.pw_outbox");
        let watermark = format!("{s}.pw_outbox_trimmed");
        let records = format!("{s}.pw_interactions");
        // A session alive by both lifetimes on the database's clock; and its
        // use due to be recorded, last recorded more than `$4` seconds ago.
        let lifetimes = "opened > clock_timestamp() - make_interval(secs => $2) \
             AND seen > clock_timestamp() - make_interval(secs => $3)";
        let alive = format!("hash = $1 AND {lifetimes}");
        let stale = "seen < clock_timestamp() - make_interval(secs => $4)";
        Statements {
            due: format!(
                "SELECT {RUN} FROM {runs} WHERE failed IS NULL AND due_ms <= $1 \
                 AND command = ANY($3) ORDER BY due_ms, id LIMIT $2"
            ),
            next: format!(
                "SELECT min(due_ms) FROM {runs} WHERE failed IS NULL AND command = ANY($1)"
            ),
            left: format!(
                "SELECT command, count(*) FROM {runs} \
                 WHERE failed IS NULL AND due_ms <= $2 AND command <> ALL($1) \
                 GROUP BY command ORDER BY command"
            ),
            one: format!("SELECT {RUN} FROM {runs} WHERE id = $1"),
            held_run: format!("SELECT {RUN} FROM {runs} WHERE id = $1 FOR UPDATE"),
            retry: format!(
                "UPDATE {runs} SET attempts = $7, due_ms = $8, failed = $9 \
                 WHERE id = $1 AND command = $2 AND args = $3 AND user_id = $4 \
                 AND due_ms = $5 AND attempts = $6 AND failed IS NOT DISTINCT FROM $10 \
                 RETURNING id"
            ),
            consume: format!(
                "DELETE FROM {runs} WHERE id = $1 AND command = $2 AND args = $3 \
                 AND user_id = $4 AND due_ms = $5 AND attempts = $6 AND failed IS NULL \
                 AND due_ms <= $7 RETURNING id"
            ),
            unschedule: format!("DELETE FROM {runs} WHERE key = $1"),
            schedule: format!(
                "INSERT INTO {runs} (key, command, args, user_id, due_ms) \
                 VALUES ($1, $2, $3, $4, $5)"
            ),
            keep_payment: format!(
                "INSERT INTO {payments} (payment, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING"
            ),
            payer: format!("SELECT user_id FROM {payments} WHERE payment = $1"),
            held_payer: format!("SELECT user_id FROM {payments} WHERE payment = $1 FOR UPDATE"),
            held_payments: format!(
                "SELECT payment FROM {payments} WHERE user_id = $1 ORDER BY payment FOR UPDATE"
            ),
            // A guest's (`$1`), their account's (`$2`) from now on: of two
            // runs that would be one, the later scheduled stays, and one
            // still to run before one that failed for good; a run's key
            // begins with its user.
            follow: [
                format!(
                    "DELETE FROM {runs} o USING {runs} n \
                     WHERE o.command = n.command AND o.args = n.args \
                     AND (o.failed IS NULL, o.id) < (n.failed IS NULL, n.id) \
                     AND ((o.user_id = $1 AND n.user_id = $2) \
                         OR (o.user_id = $2 AND n.user_id = $1))"
                ),
                format!(
                    "UPDATE {runs} SET user_id = $2, \
                     key = $2::text || substr(key, length($1::text) + 1) WHERE user_id = $1"
                ),
                format!("UPDATE {payments} SET user_id = $2 WHERE user_id = $1"),
            ],
            every: format!("SELECT {RUN} FROM {runs} ORDER BY due_ms, id"),
            forget: format!("DELETE FROM {runs} WHERE id = $1"),
            set: format!("UPDATE {runs} SET attempts = $2, due_ms = $3, failed = $4 WHERE id = $1"),
            live: format!("SELECT {SESSION} FROM {sessions} WHERE {alive}"),
            row: format!("SELECT 1 FROM {sessions} WHERE hash = $1 FOR UPDATE"),
            // An admission's read: the session's row, whether it lives, and
            // whether its use is due to be recorded. One statement, in no
            // transaction of its own, taking no lock of a session's.
            admission: format!(
                "SELECT {SESSION}, ({lifetimes}) AS live, ({stale}) AS stale \
                 FROM {sessions} WHERE hash = $1"
            ),
            // An admission's write, made only under the session's lock: its
            // use recorded where that is due, and one past either lifetime
            // forgotten. Its answer is the live row.
            admit: format!(
                "WITH live AS (SELECT {SESSION}, seen FROM {sessions} WHERE {alive}), \
                 touched AS (UPDATE {sessions} SET seen = clock_timestamp() WHERE hash = $1 \
                     AND EXISTS (SELECT 1 FROM live WHERE {stale})), \
                 gone AS (DELETE FROM {sessions} WHERE hash = $1 \
                     AND NOT EXISTS (SELECT 1 FROM live)) \
                 SELECT {SESSION} FROM live"
            ),
            open: format!(
                "INSERT INTO {sessions} (hash, user_id, handle, name, issuer, epoch) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (hash) DO UPDATE SET user_id = EXCLUDED.user_id, \
                 handle = EXCLUDED.handle, name = EXCLUDED.name, issuer = EXCLUDED.issuer, \
                 epoch = EXCLUDED.epoch, opened = clock_timestamp(), seen = clock_timestamp()"
            ),
            close: format!("DELETE FROM {sessions} WHERE hash = $1"),
            begin_sign_in: format!(
                "WITH gone AS (DELETE FROM {sign_ins} \
                     WHERE started < clock_timestamp() - interval '10 minutes') \
                 INSERT INTO {sign_ins} (hash, nonce, verifier) VALUES ($1, $2, $3)"
            ),
            take_sign_in: format!(
                "DELETE FROM {sign_ins} WHERE hash = $1 RETURNING nonce, verifier, \
                 (extract(epoch FROM clock_timestamp() - started) * 1000)::bigint"
            ),
            // A bounded batch, never waiting: a row a command or a session's
            // change holds is the next sweep's.
            sweep_sessions: format!(
                "DELETE FROM {sessions} WHERE hash IN (SELECT hash FROM {sessions} \
                 WHERE opened <= clock_timestamp() - make_interval(secs => $1) \
                 OR seen <= clock_timestamp() - make_interval(secs => $2) \
                 LIMIT $3 FOR UPDATE SKIP LOCKED) RETURNING 1"
            ),
            sweep_sign_ins: format!(
                "DELETE FROM {sign_ins} WHERE hash IN (SELECT hash FROM {sign_ins} \
                 WHERE started < clock_timestamp() - make_interval(secs => $1) \
                 LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING 1"
            ),
            trim_outbox: format!(
                "WITH gone AS (DELETE FROM {outbox} WHERE id IN (SELECT id FROM {outbox} \
                 WHERE created < clock_timestamp() - make_interval(secs => $1) \
                 ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING id), \
                 marked AS (UPDATE {watermark} SET through = greatest(through, \
                     coalesce((SELECT max(id) FROM gone), 0))) SELECT 1 FROM gone"
            ),
            // Each by the rows' places, never by a join on their keys, for which
            // the database may read the whole table.
            forget_interactions: format!(
                "DELETE FROM {records} WHERE ctid = ANY(ARRAY(SELECT ctid FROM {records} \
                 WHERE at_ms < $1 ORDER BY at_ms LIMIT $2 FOR UPDATE SKIP LOCKED)) RETURNING 1"
            ),
            // The digest is as the host makes it of the same text (its
            // `records::sent_digest`).
            look_through_interactions: format!(
                "WITH part AS MATERIALIZED (SELECT ctid AS place, key, \
                     sent NOT LIKE 'sha256:%' AS is_text \
                     FROM {records} WHERE key > $1 ORDER BY key LIMIT $2), \
                 held AS MATERIALIZED (SELECT ctid AS place FROM {records} \
                     WHERE ctid = ANY(ARRAY(SELECT place FROM part WHERE is_text)) \
                     AND sent NOT LIKE 'sha256:%' FOR UPDATE SKIP LOCKED), \
                 digested AS (UPDATE {records} SET sent = 'sha256:' || encode(sha256(convert_to(\
                     'pw-sent-v1:' || key || chr(31) || sent, 'UTF8')), 'hex') \
                     WHERE ctid = ANY(ARRAY(SELECT place FROM held))) \
                 SELECT count(*), coalesce(max(key), '') FROM part"
            ),
        }
    }
}

/// **The key a session's lock is taken by**: its schema's and its hash's,
/// so that two schemas in one database (two programs, two tests) never wait
/// on each other, and a command and a session's change on one session
/// always do. FNV-1a, as the adapter's other locks.
pub(crate) fn session_key(schema: &str, hash: &[u8]) -> i64 {
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    crate::migrate::lock_key(&format!("pw_session:{schema}:{hex}"))
}

fn run_of(row: &postgres::Row) -> Result<Run, Error> {
    let read = |e: postgres::Error| Error::Database(format!("a run as kept: {e}"));
    Ok(Run {
        id: row.try_get(0).map_err(read)?,
        command: row.try_get(1).map_err(read)?,
        args: row.try_get(2).map_err(read)?,
        user: row.try_get(3).map_err(read)?,
        due_ms: row.try_get(4).map_err(read)?,
        attempts: row.try_get(5).map_err(read)?,
        failed: row.try_get(6).map_err(read)?,
    })
}

fn session_of(row: &postgres::Row) -> Result<Session, Error> {
    let read = |e: postgres::Error| Error::Database(format!("a session as kept: {e}"));
    let epoch: Vec<u8> = row.try_get(4).map_err(read)?;
    Ok(Session {
        user: row.try_get(0).map_err(read)?,
        handle: row.try_get(1).map_err(read)?,
        name: row.try_get(2).map_err(read)?,
        issuer: row.try_get(3).map_err(read)?,
        epoch: epoch
            .try_into()
            .map_err(|_| Error::Database("a session's generation is not 16 bytes".into()))?,
    })
}

/// **The session a fenced command acts for, still as it was admitted**: one
/// statement, in the command's transaction. Another (signed out, signed in
/// as another, past its lifetimes) refuses the command.
fn still(inner: &Inner, conn: &mut Conn, fence: &Fence) -> Result<(), Error> {
    let rows = conn
        .query(
            &inner.counters,
            &inner.places.live,
            &[
                Box::new(fence.hash.clone()),
                Box::new(fence.lifetimes.absolute.as_secs_f64()),
                Box::new(fence.lifetimes.idle.as_secs_f64()),
            ],
        )
        .map_err(database)?;
    let now = rows.first().map(session_of).transpose()?;
    if now == fence.expected {
        Ok(())
    } else {
        Err(Error::Refused(
            "the session the command acts for changed before it committed".into(),
        ))
    }
}

/// **A connection that is kept only where its transaction ended as it
/// meant to** (committed, or rolled back on purpose): a session's change or
/// write marks its connection so before it begins (as the other PostgreSQL
/// layers' session changes do), and closes it on every other way out, a
/// panic's unwinding among them: whether such a connection's transaction or
/// lock is still held is not known.
struct KeptIfEnded<'a> {
    lease: &'a mut Lease,
    ended: bool,
}

impl Drop for KeptIfEnded<'_> {
    fn drop(&mut self) {
        if !self.ended {
            self.lease.discard();
        }
    }
}

impl Inner {
    /// **The session's lock, taken on a connection of the pool's** in a
    /// transaction of its own that ends at once (a session lock outlives
    /// it), outside any command's turn. Failed, the connection is closed,
    /// which gives back whatever lock it holds.
    fn lock_session(&self, key: i64, until: Option<Instant>) -> Result<Lease, Error> {
        let mut lease = self.pool.take()?;
        let locked = (|| {
            let conn = lease.conn()?;
            conn.batch(&self.counters, "BEGIN").map_err(database)?;
            conn.batch(&self.counters, &lock_timeout(until))
                .map_err(database)?;
            conn.query(
                &self.counters,
                "SELECT pg_advisory_lock($1)",
                &[Box::new(key)],
            )
            .map_err(lock_waited)?;
            conn.batch(&self.counters, "COMMIT").map_err(database)
        })();
        match locked {
            Ok(()) => Ok(lease),
            Err(error) => {
                lease.discard();
                Err(error)
            }
        }
    }

    /// **The session's lock given back**, on the connection that holds it,
    /// once its command has ended. An answer that is not "given back" (an
    /// error, or `false`: the lock was not held) closes the connection,
    /// which gives back whatever it holds.
    pub(crate) fn unfence(&self, lease: &mut Lease, key: i64) {
        let given = lease.conn().and_then(|conn| {
            conn.query(
                &self.counters,
                "SELECT pg_advisory_unlock($1)",
                &[Box::new(key)],
            )
            .map_err(database)
        });
        let released = matches!(
            given
                .as_ref()
                .map(|rows| rows.first().map(|r| r.try_get::<_, bool>(0))),
            Ok(Some(Ok(true)))
        );
        if !released {
            lease.discard();
        }
    }

    /// **A session's change**: one transaction at read committed (whatever
    /// the connection's default, so that a change that waited reads what
    /// the command it waited for committed), under the session's lock. Its
    /// connection is kept only where the transaction committed.
    fn session_change<T>(
        &self,
        hash: &[u8],
        change: impl FnOnce(&Inner, &mut Conn) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut lease = self.sessions.take()?;
        let key = session_key(&self.names.schema, hash);
        let mut kept = KeptIfEnded {
            lease: &mut lease,
            ended: false,
        };
        let done = (|| {
            let conn = kept.lease.conn()?;
            conn.batch(&self.counters, "BEGIN ISOLATION LEVEL READ COMMITTED")
                .map_err(database)?;
            conn.batch(&self.counters, LOCK_TIMEOUT).map_err(database)?;
            conn.query(
                &self.counters,
                "SELECT pg_advisory_xact_lock($1)",
                &[Box::new(key)],
            )
            .map_err(database)?;
            let out = change(self, conn)?;
            conn.batch(&self.counters, "COMMIT").map_err(database)?;
            Ok(out)
        })();
        match &done {
            Ok(_) => kept.ended = true,
            // Rolled back where it can be; closed either way.
            Err(_) => {
                if kept.lease.connected()
                    && let Ok(conn) = kept.lease.conn()
                {
                    let _ = conn.batch(&self.counters, "ROLLBACK");
                }
            }
        }
        done
    }

    /// **A due write, made where nobody holds the session's lock** (ADR-0389,
    /// amended 2026-11-02, as the other PostgreSQL layers' admissions make
    /// theirs), on `lease`: a transaction at read committed of its own that
    /// tries the session's lock and never waits for it. Taken, `write` runs
    /// under it, its snapshot after the lock, so no change or command of the
    /// session, which take the same lock, changes the row under it; and its
    /// answer is the write's. Held by another, nothing is written, and the
    /// answer is none. A failed statement closes the connection.
    fn written_if_free<T>(
        &self,
        lease: &mut Lease,
        hash: &[u8],
        write: impl FnOnce(&Inner, &mut Conn) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        let key = session_key(&self.names.schema, hash);
        let mut kept = KeptIfEnded {
            lease,
            ended: false,
        };
        let done = (|| {
            let conn = kept.lease.conn()?;
            conn.batch(&self.counters, "BEGIN ISOLATION LEVEL READ COMMITTED")
                .map_err(database)?;
            let free = conn
                .query(
                    &self.counters,
                    "SELECT pg_try_advisory_xact_lock($1)",
                    &[Box::new(key)],
                )
                .map_err(database)?
                .first()
                .map(|row| row.try_get::<_, bool>(0))
                .transpose()
                .map_err(|e| Error::Database(format!("the session's lock, tried: {e}")))?;
            if free != Some(true) {
                conn.batch(&self.counters, "ROLLBACK").map_err(database)?;
                return Ok(None);
            }
            let out = write(self, conn)?;
            conn.batch(&self.counters, "COMMIT").map_err(database)?;
            Ok(Some(out))
        })();
        match &done {
            Ok(_) => kept.ended = true,
            Err(_) => {
                if kept.lease.connected()
                    && let Ok(conn) = kept.lease.conn()
                {
                    let _ = conn.batch(&self.counters, "ROLLBACK");
                }
            }
        }
        done
    }

    /// One statement on a connection of the sessions' own.
    fn session_read(
        &self,
        sql: &str,
        params: &[crate::values::Param],
    ) -> Result<Vec<postgres::Row>, Error> {
        let mut lease = self.sessions.take()?;
        lease
            .conn()?
            .query(&self.counters, sql, params)
            .map_err(database)
    }

    /// One statement on a connection of the pool's, outside any command.
    fn run_read(
        &self,
        sql: &str,
        params: &[crate::values::Param],
    ) -> Result<Vec<postgres::Row>, Error> {
        let mut lease = self.pool.take()?;
        lease
            .conn()?
            .query(&self.counters, sql, params)
            .map_err(database)
    }
}

impl Command {
    /// **The session a fenced command acts for, held to its fence again**,
    /// in its transaction: what a command that writes nothing, or answers a
    /// declared error, is answered by. A command not fenced holds nothing.
    pub fn revalidate(&self) -> Result<(), Error> {
        let mut open = self.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let open = &mut *open;
        let Some(fence) = open.fence.as_ref().map(|f| f.fence.clone()) else {
            return Ok(());
        };
        let inner = &self.inner;
        let held = (|| {
            let conn = inner.command_conn(open)?;
            still(inner, conn, &fence)
        })();
        if let Err(error) = &held {
            open.failed = Some(error.clone());
        }
        held
    }

    /// **The runs this command schedules, or cancels**, written in its
    /// transaction (ADR-0334): for each, the run pending for its key
    /// removed, and, where it is due, one made in its place, under a new id.
    /// A command that completes a run takes it first ([`Command::consume`]),
    /// so a run that schedules itself again is taken before its next
    /// generation replaces it.
    pub fn schedule(&mut self, runs: &[Scheduling]) -> Result<(), Error> {
        if runs.is_empty() {
            return Ok(());
        }
        let mut open = self.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let open = &mut *open;
        if open.ended || open.prepared {
            return Err(Error::Ended);
        }
        let inner = &self.inner;
        let written = (|| -> Result<(), Error> {
            let conn = inner.command_conn(open)?;
            for run in runs {
                conn.query(
                    &inner.counters,
                    &inner.places.unschedule,
                    &[Box::new(run.key.clone())],
                )
                .map_err(database)?;
                if let Some(due) = run.due_ms {
                    conn.query(
                        &inner.counters,
                        &inner.places.schedule,
                        &[
                            Box::new(run.key.clone()),
                            Box::new(run.command.clone()),
                            Box::new(run.args.clone()),
                            Box::new(run.user.clone()),
                            Box::new(due),
                        ],
                    )
                    .map_err(database)?;
                }
            }
            Ok(())
        })();
        if let Err(error) = &written {
            open.failed = Some(error.clone());
        }
        written
    }

    /// **A payment this command began, kept as `user`'s** (ADR-0453), in its
    /// transaction. One kept already stays whose it is: begun again by the
    /// interaction that began it, it is the same payment.
    pub fn keep_payment(&mut self, payment: &str, user: &str) -> Result<(), Error> {
        let sql = &self.inner.places.keep_payment;
        self.stated(
            sql,
            &[Box::new(payment.to_string()), Box::new(user.to_string())],
        )
        .map(|_| ())
    }

    /// **What `guest` set going is `user`'s from now on** (ADR-0453), in
    /// this command's transaction: their payments, and their runs, each under
    /// its key as `user`'s. Of two runs that would be one, the later
    /// scheduled stays, as scheduling one again replaces it; and one still to
    /// run stays over one that failed for good.
    pub fn follow(&mut self, guest: &str, user: &str) -> Result<(), Error> {
        for sql in &self.inner.places.follow {
            let params: [crate::values::Param; 2] =
                [Box::new(guest.to_string()), Box::new(user.to_string())];
            stated(&self.inner, &self.state, sql, &params, waited)?;
        }
        Ok(())
    }

    /// **`user`'s payments held for this command**, before it writes
    /// anything else: a settlement holds its payment and then writes, and so
    /// does what signs a guest in, so neither waits for the other in turn.
    /// One that waited too long is a conflict: run again, it may not.
    pub fn hold_payments(&mut self, user: &str) -> Result<(), Error> {
        let sql = &self.inner.places.held_payments;
        let params: [crate::values::Param; 1] = [Box::new(user.to_string())];
        stated(&self.inner, &self.state, sql, &params, waited).map(|_| ())
    }

    /// **Whose `payment` is, held for this command**: its row locked until
    /// the command ends, so that no other gives it to another meanwhile.
    /// None where no command's commit kept it. It waits for another that
    /// holds it no longer than a session's commands do for theirs; what the
    /// command waits for after is as it was.
    pub fn hold_payer(&mut self, payment: &str) -> Result<Option<String>, Error> {
        self.stated(LOCK_TIMEOUT, &[])?;
        let sql = &self.inner.places.held_payer;
        let held = payer_in(self.stated(sql, &[Box::new(payment.to_string())])?)?;
        self.stated("SET LOCAL lock_timeout TO DEFAULT", &[])?;
        Ok(held)
    }

    /// **Whose a payment is, as this command's transaction reads it**, for
    /// an operation the command's component calls. It holds nothing, so what
    /// the provider says of the payment meanwhile does not wait on it.
    pub fn payers(&self) -> impl Fn(&str) -> Result<Option<String>, Error> + Send + Sync + 'static {
        let (inner, state) = (
            std::sync::Arc::clone(&self.inner),
            std::sync::Arc::clone(&self.state),
        );
        move |payment| {
            payer_in(stated(
                &inner,
                &state,
                &inner.places.payer,
                &[Box::new(payment.to_string())],
                database,
            )?)
        }
    }

    fn stated(
        &self,
        sql: &str,
        params: &[crate::values::Param],
    ) -> Result<Vec<postgres::Row>, Error> {
        stated(&self.inner, &self.state, sql, params, database)
    }

    /// **The run this command completes, taken in its transaction**: its
    /// row locked and held to the run selected (the same generation,
    /// unfailed, due at `now_ms`), then removed, for good once the command
    /// commits. `Ok(false)` where it is not the run selected any more, and
    /// nothing of the command should commit; a refusal where it is, and its
    /// deletion removed nothing (another hand's trigger or rule suppressed
    /// it), which must not be taken for a run already done.
    pub fn consume(&mut self, run: &Run, now_ms: i64) -> Result<bool, Error> {
        if run.failed.is_some() || run.due_ms > now_ms {
            return Ok(false);
        }
        let mut open = self.state.lock().map_err(|_| Error::StoragePoisoned)?;
        let open = &mut *open;
        if open.ended || open.prepared {
            return Err(Error::Ended);
        }
        let inner = &self.inner;
        let taken = (|| {
            let conn = inner.command_conn(open)?;
            let held = conn
                .query(&inner.counters, &inner.places.held_run, &[Box::new(run.id)])
                .map_err(database)?;
            if held.first().map(run_of).transpose()?.as_ref() != Some(run) {
                return Ok(false);
            }
            let removed = conn
                .query(
                    &inner.counters,
                    &inner.places.consume,
                    &[
                        Box::new(run.id),
                        Box::new(run.command.clone()),
                        Box::new(run.args.clone()),
                        Box::new(run.user.clone()),
                        Box::new(run.due_ms),
                        Box::new(run.attempts),
                        Box::new(now_ms),
                    ],
                )
                .map_err(database)?;
            if removed.len() == 1 {
                Ok(true)
            } else {
                Err(Error::Refused(format!(
                    "run {} is the run selected, and its deletion removed nothing",
                    run.id
                )))
            }
        })();
        if let Err(error) = &taken {
            open.failed = Some(error.clone());
        }
        taken
    }
}

/// One of the platform's statements in a command's transaction. Failed, the
/// command has failed.
fn stated(
    inner: &Inner,
    state: &std::sync::Mutex<crate::Open>,
    sql: &str,
    params: &[crate::values::Param],
    refused: fn(postgres::Error) -> Error,
) -> Result<Vec<postgres::Row>, Error> {
    let mut open = state.lock().map_err(|_| Error::StoragePoisoned)?;
    let open = &mut *open;
    if open.ended || open.prepared {
        return Err(Error::Ended);
    }
    let rows = inner
        .command_conn(open)
        .and_then(|conn| conn.query(&inner.counters, sql, params).map_err(refused));
    if let Err(error) = &rows {
        open.failed = Some(error.clone());
    }
    rows
}

/// A statement's refusal where a lock it waited for was not given in time:
/// what another command held, and this one may have when it is run again.
fn waited(e: postgres::Error) -> Error {
    match e.code() {
        Some(code) if *code == postgres::error::SqlState::LOCK_NOT_AVAILABLE => {
            Error::Serialization(crate::pg(&e))
        }
        _ => database(e),
    }
}

/// The payer a statement answered, where it answered one.
fn payer_in(rows: Vec<postgres::Row>) -> Result<Option<String>, Error> {
    rows.first()
        .map(|row| row.try_get(0).map_err(database))
        .transpose()
}

/// The fence's check before a command's `COMMIT`, on its connection
/// (`publish_with`): nothing where the command is not fenced.
pub(crate) fn still_fenced(
    inner: &Inner,
    conn: &mut Conn,
    fence: Option<&Fence>,
) -> Result<(), Error> {
    match fence {
        Some(fence) => still(inner, conn, fence),
        None => Ok(()),
    }
}

impl PgTables {
    /// **A command fenced on the session it acts for** (ADR-0369): the
    /// session's lock taken first, on a connection of the pool's, outside
    /// the host's turn (a command waiting for its session holds no other
    /// session's command up; a session's commands are one at a time on a
    /// host already, so no two wait on each other); then the turn, as
    /// [`PgTables::begin`] takes it; then, on that connection, the command's
    /// transaction begun, the session's row locked in it, and the session
    /// held to `fence`'s `expected`, now and again just before the command
    /// commits ([`crate::Prepared::publish_with`]). The lock is held until
    /// the command ends. Refused, nothing of it ran and nothing is kept. It
    /// works on the program's uploads ([`crate::Work::Uploads`]): a command
    /// that does not is begun by [`PgTables::begin_fenced_for`].
    pub fn begin_fenced(&self, fence: Fence) -> Result<Command, Error> {
        self.begin_fenced_for(fence, crate::Work::Uploads)
    }

    /// **A command fenced on its session, for what it works on** (L7's
    /// G10): as [`PgTables::begin_fenced`], holding the uploads' namespace
    /// only where `work` is theirs, after the session's lock and before the
    /// turn.
    pub fn begin_fenced_for(&self, fence: Fence, work: crate::Work) -> Result<Command, Error> {
        let key = session_key(&self.inner.names.schema, &fence.hash);
        let place = self.inner.lock_session(key, fence.until)?;
        // The lock is the command's from here, given back as it ends, by
        // its commit, its refusal or its drop.
        let command = self.turn(
            place,
            Some(Fenced {
                fence: fence.clone(),
                key,
            }),
            work,
        )?;
        {
            let mut open = command.state.lock().map_err(|_| Error::StoragePoisoned)?;
            let open = &mut *open;
            let inner = &self.inner;
            let held = (|| {
                let conn = inner.command_conn(open)?;
                conn.batch(&inner.counters, &lock_timeout(fence.until))
                    .map_err(database)?;
                conn.query(
                    &inner.counters,
                    &inner.places.row,
                    &[Box::new(fence.hash.clone())],
                )
                .map_err(lock_waited)?;
                still(inner, conn, &fence)
            })();
            if let Err(error) = held {
                open.failed = Some(error.clone());
                return Err(error);
            }
        }
        Ok(command)
    }

    /// **The runs of `commands` due at `now_ms`**, at most `limit`, earliest
    /// first; those failed for good aside. One statement. A run of any other
    /// command is another program's, or another version's, to take.
    pub fn due_runs(
        &self,
        commands: &[String],
        now_ms: i64,
        limit: usize,
    ) -> Result<Vec<Run>, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.inner
            .run_read(
                &self.inner.places.due,
                &[
                    Box::new(now_ms),
                    Box::new(limit),
                    Box::new(commands.to_vec()),
                ],
            )?
            .iter()
            .map(run_of)
            .collect()
    }

    /// **Each command but `commands` that has runs pending due at `due_by`**,
    /// by name, and how many.
    pub fn left_runs(&self, commands: &[String], due_by: i64) -> Result<Vec<(String, i64)>, Error> {
        let read = |row: &postgres::Row| Ok((row.try_get(0)?, row.try_get(1)?));
        self.inner
            .run_read(
                &self.inner.places.left,
                &[Box::new(commands.to_vec()), Box::new(due_by)],
            )?
            .iter()
            .map(|row| {
                read(row)
                    .map_err(|e: postgres::Error| Error::Database(format!("the runs left: {e}")))
            })
            .collect()
    }

    /// When the next run of `commands` not failed for good is due, where one
    /// is.
    pub fn next_run(&self, commands: &[String]) -> Result<Option<i64>, Error> {
        let rows = self
            .inner
            .run_read(&self.inner.places.next, &[Box::new(commands.to_vec())])?;
        match rows.first() {
            Some(row) => row
                .try_get(0)
                .map_err(|e| Error::Database(format!("the next run: {e}"))),
            None => Ok(None),
        }
    }

    /// **Whether `expected` is still the run kept**: the same generation,
    /// unfailed, and due at `now_ms`.
    pub fn run_current(&self, expected: &Run, now_ms: i64) -> Result<bool, Error> {
        let rows = self
            .inner
            .run_read(&self.inner.places.one, &[Box::new(expected.id)])?;
        let found = rows.first().map(run_of).transpose()?;
        Ok(found.as_ref() == Some(expected)
            && expected.failed.is_none()
            && expected.due_ms <= now_ms)
    }

    /// **A run that failed, to run again at `due_ms`** after `attempts`, or
    /// kept failed for good where `failed` says why: true where `expected`
    /// was still the run kept, and is changed; false where it was not.
    pub fn retry_run(
        &self,
        expected: &Run,
        attempts: i64,
        due_ms: i64,
        failed: Option<&str>,
    ) -> Result<bool, Error> {
        let rows = self.inner.run_read(
            &self.inner.places.retry,
            &[
                Box::new(expected.id),
                Box::new(expected.command.clone()),
                Box::new(expected.args.clone()),
                Box::new(expected.user.clone()),
                Box::new(expected.due_ms),
                Box::new(expected.attempts),
                Box::new(attempts),
                Box::new(due_ms),
                Box::new(failed.map(str::to_string)),
                Box::new(expected.failed.clone()),
            ],
        )?;
        Ok(rows.len() == 1)
    }

    /// Every run kept, pending or failed for good, earliest first.
    pub fn runs(&self) -> Result<Vec<Run>, Error> {
        self.inner
            .run_read(&self.inner.places.every, &[])?
            .iter()
            .map(run_of)
            .collect()
    }

    /// **Whose `payment` is** (ADR-0453), as the database has it now. None
    /// where no command's commit kept it.
    pub fn payer(&self, payment: &str) -> Result<Option<String>, Error> {
        payer_in(
            self.inner
                .run_read(&self.inner.places.payer, &[Box::new(payment.to_string())])?,
        )
    }

    /// A run removed, whatever it is now (a test's step: a run answered).
    pub fn forget_run(&self, id: i64) -> Result<(), Error> {
        self.inner
            .run_read(&self.inner.places.forget, &[Box::new(id)])
            .map(|_| ())
    }

    /// A run's attempts, its time and why it failed for good, set whatever
    /// it is now (a test's step: a run retried).
    pub fn set_run(
        &self,
        id: i64,
        attempts: i64,
        due_ms: i64,
        failed: Option<&str>,
    ) -> Result<(), Error> {
        self.inner
            .run_read(
                &self.inner.places.set,
                &[
                    Box::new(id),
                    Box::new(attempts),
                    Box::new(due_ms),
                    Box::new(failed.map(str::to_string)),
                ],
            )
            .map(|_| ())
    }

    /// **A session admitted for a request** (ADR-0369; ADR-0389, amended
    /// 2026-11-02, as the other PostgreSQL layers admit theirs): the one
    /// alive by both `lifetimes` whose id hashes to `hash`, read by one
    /// statement that takes no session lock, so that no admission waits for
    /// a command holding its session. A live session whose use was recorded
    /// within `touch_after` is answered from the read. Otherwise a write is
    /// due (its use recorded, or, past either lifetime, its row forgotten),
    /// and it is made only where nobody holds the session's lock, under it;
    /// where a command, an opening or a closing holds it, nothing is written
    /// and the read answers: a session past its lifetimes is no one all the
    /// same, forgotten by a later admission or the host's sweep.
    pub fn admit_session(
        &self,
        hash: &[u8],
        lifetimes: Lifetimes,
        touch_after: Duration,
    ) -> Result<Option<Session>, Error> {
        let inner = &self.inner;
        let params = || -> Vec<crate::values::Param> {
            vec![
                Box::new(hash.to_vec()),
                Box::new(lifetimes.absolute.as_secs_f64()),
                Box::new(lifetimes.idle.as_secs_f64()),
                Box::new(touch_after.as_secs_f64()),
            ]
        };
        let mut lease = inner.sessions.take()?;
        let read = lease
            .conn()?
            .query(&inner.counters, &inner.places.admission, &params())
            .map_err(database)?;
        let Some(row) = read.first() else {
            return Ok(None);
        };
        let flag = |at: usize| {
            row.try_get::<_, bool>(at)
                .map_err(|e| Error::Database(format!("a session as kept: {e}")))
        };
        let (live, stale) = (flag(5)?, flag(6)?);
        let answer = if live { Some(session_of(row)?) } else { None };
        if live && !stale {
            return Ok(answer);
        }
        let written = inner.written_if_free(&mut lease, hash, |inner, conn| {
            conn.query(&inner.counters, &inner.places.admit, &params())
                .map_err(database)?
                .first()
                .map(session_of)
                .transpose()
        })?;
        Ok(written.unwrap_or(answer))
    }

    /// **A session as it is now**, alive by both `lifetimes`: read, and
    /// nothing recorded, locked or forgotten.
    pub fn inspect_session(
        &self,
        hash: &[u8],
        lifetimes: Lifetimes,
    ) -> Result<Option<Session>, Error> {
        self.inner
            .session_read(
                &self.inner.places.live,
                &[
                    Box::new(hash.to_vec()),
                    Box::new(lifetimes.absolute.as_secs_f64()),
                    Box::new(lifetimes.idle.as_secs_f64()),
                ],
            )?
            .first()
            .map(session_of)
            .transpose()
    }

    /// **A session opened as `session`**, its lifetimes from now; one kept
    /// under the same hash replaced.
    pub fn open_session(&self, hash: &[u8], session: &Session) -> Result<(), Error> {
        let hash = hash.to_vec();
        self.inner.session_change(&hash, |inner, conn| {
            conn.query(
                &inner.counters,
                &inner.places.open,
                &[
                    Box::new(hash.clone()),
                    Box::new(session.user.clone()),
                    Box::new(session.handle.clone()),
                    Box::new(session.name.clone()),
                    Box::new(session.issuer.clone()),
                    Box::new(session.epoch.to_vec()),
                ],
            )
            .map(|_| ())
            .map_err(database)
        })
    }

    /// **A session closed**: no one from now on, on every host.
    pub fn close_session(&self, hash: &[u8]) -> Result<(), Error> {
        let hash = hash.to_vec();
        self.inner.session_change(&hash, |inner, conn| {
            conn.query(
                &inner.counters,
                &inner.places.close,
                &[Box::new(hash.clone())],
            )
            .map(|_| ())
            .map_err(database)
        })
    }

    /// **A sign-in begun**: its nonce and its PKCE verifier, kept by its
    /// state's hash; those begun more than ten minutes ago forgotten.
    pub fn begin_sign_in(&self, hash: &[u8], nonce: &str, verifier: &str) -> Result<(), Error> {
        self.inner
            .session_read(
                &self.inner.places.begin_sign_in,
                &[
                    Box::new(hash.to_vec()),
                    Box::new(nonce.to_string()),
                    Box::new(verifier.to_string()),
                ],
            )
            .map(|_| ())
    }

    /// **A sign-in taken, once**: its nonce, its verifier and how long ago
    /// it began, forgotten as they are taken; none where it was never begun
    /// or was taken already.
    pub fn take_sign_in(&self, hash: &[u8]) -> Result<Option<(String, String, Duration)>, Error> {
        let rows = self
            .inner
            .session_read(&self.inner.places.take_sign_in, &[Box::new(hash.to_vec())])?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let read = |e: postgres::Error| Error::Database(format!("a sign-in as kept: {e}"));
        let ms: i64 = row.try_get(2).map_err(read)?;
        Ok(Some((
            row.try_get(0).map_err(read)?,
            row.try_get(1).map_err(read)?,
            Duration::from_millis(u64::try_from(ms).unwrap_or(0)),
        )))
    }

    /// **The sessions past either of `lifetimes`, forgotten**, `limit` at
    /// most, those a command or a session's change holds aside (the next
    /// sweep's): how many. One statement, which waits for nothing.
    pub fn sweep_sessions(&self, lifetimes: Lifetimes, limit: usize) -> Result<u64, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.inner
            .session_read(
                &self.inner.places.sweep_sessions,
                &[
                    Box::new(lifetimes.absolute.as_secs_f64()),
                    Box::new(lifetimes.idle.as_secs_f64()),
                    Box::new(limit),
                ],
            )
            .map(|rows| rows.len() as u64)
    }

    /// **The sign-ins begun more than `lifetime` ago, forgotten**, their
    /// nonces and verifiers with them, `limit` at most: how many.
    pub fn sweep_sign_ins(&self, lifetime: Duration, limit: usize) -> Result<u64, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.inner
            .session_read(
                &self.inner.places.sweep_sign_ins,
                &[Box::new(lifetime.as_secs_f64()), Box::new(limit)],
            )
            .map(|rows| rows.len() as u64)
    }

    /// Outbox rows older than `age`, removed in a batch of at most `limit`,
    /// with their highest ID recorded in the same statement's watermark.
    /// Returns how many rows were removed.
    pub fn trim_outbox(&self, age: Duration, limit: usize) -> Result<u64, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.inner
            .run_read(
                &self.inner.places.trim_outbox,
                &[Box::new(age.as_secs_f64()), Box::new(limit)],
            )
            .map(|rows| rows.len() as u64)
    }

    /// **The interactions recorded before `before_ms`, forgotten**, `limit` at
    /// most and the oldest first: how many. A commit forgets none: a row that
    /// went while it ran would refuse it.
    pub fn forget_interactions(&self, before_ms: u64, limit: usize) -> Result<u64, Error> {
        let before = i64::try_from(before_ms).unwrap_or(i64::MAX);
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.inner
            .run_read(
                &self.inner.places.forget_interactions,
                &[Box::new(before), Box::new(limit)],
            )
            .map(|rows| rows.len() as u64)
    }

    /// **At most `limit` of the interactions' records looked through**, those
    /// after the key `after` in the order of their keys: how many, and the last
    /// one's key. Of those that hold what was sent as text, each that no
    /// transaction holds is given its digest instead.
    pub fn look_through_interactions(
        &self,
        after: &str,
        limit: usize,
    ) -> Result<(u64, String), Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = self.inner.run_read(
            &self.inner.places.look_through_interactions,
            &[Box::new(after.to_string()), Box::new(limit)],
        )?;
        let Some(row) = rows.first() else {
            return Ok((0, String::new()));
        };
        let some = u64::try_from(row.get::<_, i64>(0)).unwrap_or_default();
        Ok((some, row.get(1)))
    }
}

#[cfg(test)]
mod record_plans {
    use super::*;

    const ROWS: usize = 100_000;

    /// What `statement` read of a table of [`ROWS`] records: its plan, and how
    /// many pages it touched.
    fn planned(client: &mut postgres::Client, statement: &str, given: &str) -> (String, u64) {
        client.batch_execute("DEALLOCATE ALL").unwrap();
        client
            .batch_execute(&format!("PREPARE looked AS {statement}"))
            .unwrap();
        let asked = format!("EXPLAIN (ANALYZE, BUFFERS) EXECUTE looked({given})");
        let lines: Vec<String> = (client.simple_query(&asked).unwrap().iter())
            .filter_map(|line| match line {
                postgres::SimpleQueryMessage::Row(row) => row.get(0).map(String::from),
                _ => None,
            })
            .collect();
        // The first line of buffers is the whole statement's.
        let whole = (lines.iter())
            .find(|line| line.trim_start().starts_with("Buffers: shared"))
            .cloned()
            .unwrap_or_default();
        let pages = whole
            .split([' ', ','])
            .filter_map(|word| {
                (word.strip_prefix("hit=").or(word.strip_prefix("read=")))?
                    .parse::<u64>()
                    .ok()
            })
            .sum();
        (lines.join("\n"), pages)
    }

    /// **A pass that has nothing to do reads a few pages of the records, and a
    /// part of a lap its own rows alone**, however many there are; as the
    /// database plans them for the values given, and for any.
    #[test]
    fn a_pass_over_many_records_reads_few() {
        let Some(url) = [
            "PW_TABLES_DATABASE_URL",
            "PW_STORE_DATABASE_URL",
            "PW_FEED_DATABASE_URL",
        ]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty())) else {
            return;
        };
        let schema = format!("pw_plans_{}", std::process::id());
        let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
        // Its own, and gone with the connection's transaction, whatever fails.
        client.batch_execute("BEGIN").unwrap();
        client
            .batch_execute(&format!(
                "CREATE SCHEMA {0}; CREATE TABLE {0}.pw_interactions \
                 (key text PRIMARY KEY, sent text NOT NULL, answer text NOT NULL, at_ms bigint NOT NULL); \
                 CREATE INDEX pw_interactions_at ON {0}.pw_interactions (at_ms); \
                 INSERT INTO {0}.pw_interactions SELECT md5(n::text), 'sha256:' || repeat('a', 64), \
                 repeat('b', 200), n FROM generate_series(1, {ROWS}) n; \
                 ANALYZE {0}.pw_interactions",
                ident(&schema)
            ))
            .unwrap();
        let statements = Statements::of(&schema);
        for mode in ["force_custom_plan", "force_generic_plan"] {
            client
                .batch_execute(&format!("SET LOCAL plan_cache_mode = {mode}"))
                .unwrap();
            // None is from before 1.
            let (plan, pages) = planned(&mut client, &statements.forget_interactions, "1, 1000");
            println!("forgetting none of {ROWS}, {mode}: {pages} pages\n{plan}\n");
            assert!(pages > 0 && pages < 20, "{pages} pages: {plan}");
            assert!(!plan.contains("Seq Scan on pw_interactions"), "{plan}");
            let looked = &statements.look_through_interactions;
            let (plan, pages) = planned(&mut client, looked, "'8', 1000");
            println!("looking through 1,000 of {ROWS}, {mode}: {pages} pages\n{plan}\n");
            assert!(pages > 0 && pages < 1_100, "{pages} pages: {plan}");
            assert!(!plan.contains("Seq Scan on pw_interactions"), "{plan}");
        }
        client.batch_execute("ROLLBACK").unwrap();
    }
}
