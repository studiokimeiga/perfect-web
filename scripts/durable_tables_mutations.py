#!/usr/bin/env python3
"""Mutation controls for track `durable-tables`: a program's declared tables
served durably from PostgreSQL by the development server, through the same
gate as in memory (`spikes/own-renderer/server/src/tables_pg.rs`, over
ADR-0393's adapter), with the platform's runs, sessions and fence the
adapter keeps (`runtime/pw-table-postgres/src/platform.rs`).

Each mutant undoes one guarantee and must be killed by a test that fails at
its assertion (the strict producer of `d3_postgres_mutations.py` and
`data_path_mutations.py`: `cargo_assertion_results`, each binary's
inventory frozen at the baseline; a build failure, a crash, or a failure
anywhere but an assertion is no kill):

1. the routing: a database named for the tables, not read, or not used;
2. one transaction: the interaction's record, the runs, or the recall left
   to the host's materializer; a command's runs not written, a completed
   run not taken, a run no longer current completed anyway, a run's next
   generation written before the run is taken; a refused commit answered
   committed;
3. one state a render: each query of a render in a seat of its own; a
   render with no seat reading the latest commit; a render reading again
   after a read that failed;
4. the authority: a command not fenced on its session, a fence admitting
   the reader as no one, a guest's command refused, a fence's last check
   not made, a fence holding a command to any session, the session's lock
   not held to the command's end or never given back, a session's change
   taking no lock, a session living past its lifetimes, an admission
   forgetting nothing, a sign-in taken twice, sessions kept in the host's
   memory, a test's schema honoured outside a development deployment, a
   command left usable after its authority came too late, a failed
   session's change keeping its connection, an admission waiting for a
   command holding its session or making its due write under that
   command's lock (ADR-0389, amended by PR #67);
5. the runs the adapter keeps: a run scheduled again keeping its old
   generation, a cancelled run kept, a run taken or retried whatever the
   generation it was selected as, a taking another hand suppressed answered
   taken or not current;
6. the review of 3ccd083a (2026-11-02): a command waiting for its session
   while it holds its host's turn, a command holding the turn waiting for a
   connection; the shared outbox consumed too soon, its old rows never
   trimmed, or trimmed in another order than their ids' (the review of
   2026-11-16); the host never sweeping, or sweeping at every pass, sessions or
   sign-ins never swept, a sweep unbounded or waiting for a row a command
   holds; a rolled-back commit answered as unknown, by the layer or by the
   host, and an unanswered one answered refused;
7. the landing on master (L1, ADR-0397): a run's key leaving out the user
   whose command scheduled it, as it did before ADR-0334's amendment of
   2026-11-07, which master landed after this layer was written;
8. one count of a transaction's boundaries (ADR-0395, amended 2026-11-16):
   the layer's count charging them to the operation that begins the
   transaction, which the conformance suite, with no read of its own to
   begin it first, sees as a write of two statements;
9. a press run again (ADR-0397, amended 2026-12-27; ADR-0460): only one whose
   command says `idempotent_by`; one that kept nothing here held for good
   where its record could not be read, and one that may have committed let go
   of; an answer from a record waiting for another press of its session, or
   that session's pages never read again.

The tests: the adapter's (`runtime/pw-table-postgres/tests/platform.rs`),
the server's on PostgreSQL (`tests::tables_pg::`, the conformance suite over
this layer among them) and the server as a process, killed and stopped
(`spikes/own-renderer/server/tests/durable_tables.rs`).

They need a database: `PW_TABLES_DATABASE_URL` (or `PW_STORE_DATABASE_URL`,
`PW_FEED_DATABASE_URL`), a throwaway one, which each test uses in a schema of
its own. Without it every test passes doing nothing, and no mutant could be
killed, so this refuses to run.

Run whole from the repository root (`just e14-durable-tables`). Every source
is restored in finally; the unmutated baseline must pass before any mutant
means anything. Words given as arguments run only the mutants whose
description holds one of them, for a quick look while working; the record is
a whole run.
"""
import os
import pathlib
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = pathlib.Path(__file__).resolve().parent.parent
ADAPTER = ROOT / "runtime/pw-table-postgres"
PLATFORM = ADAPTER / "src/platform.rs"
LIB = ADAPTER / "src/lib.rs"
SERVER = ROOT / "spikes/own-renderer/server"
LAYER = SERVER / "src/tables_pg.rs"
MAIN = SERVER / "src/main.rs"
DATA = SERVER / "src/data.rs"
HOSTS = SERVER / "src/hosts.rs"

MUTANTS = [
    # 1. the routing
    ("a database named for the tables is not read", MAIN,
     '    let tables = match std::env::var("PW_TABLES_DATABASE_URL") {\n',
     '    let tables = match std::env::var("PW_TABLES_DATABASE_URL_NOT_NAMED") {\n'),
    ("a database named for the tables is not used", MAIN,
     "                tables.as_ref(),\n                first.as_ref(),\n",
     "                None::<&tables_pg::Database>,\n                first.as_ref(),\n"),
    # 2. one transaction
    ("an interaction's record is left to the host's materializer", LAYER,
     "    fn keeps_interactions(&self) -> bool {\n        true\n    }\n",
     "    fn keeps_interactions(&self) -> bool {\n        false\n    }\n"),
    ("an interaction's committed record is never recalled", LAYER,
     "            .recalled(key, since_ms)\n"
     "            .map_err(|e| format!(\"the interaction's record: {e:?}\"))\n",
     "            .recalled(key, since_ms)\n"
     "            .map(|_| None)\n"
     "            .map_err(|e| format!(\"the interaction's record: {e:?}\"))\n"),
    ("the runs are left to the host's materializer", LAYER,
     "    fn runs(&self) -> Option<&dyn schedules::Runs> {\n        Some(self)\n    }\n",
     "    fn runs(&self) -> Option<&dyn schedules::Runs> {\n        None\n    }\n"),
    ("a command's scheduled runs are not written", LAYER,
     "        if let Err(e) = command.schedule(&schedulings) {\n",
     "        if let Err(e) = command.schedule(&schedulings[..0]) {\n"),
    ("a completed run is not taken in its command's transaction", LAYER,
     "            match command.consume(&run, completion.now_ms) {\n",
     "            match Ok::<bool, pw_table_postgres::Error>(!run.command.is_empty()) {\n"),
    ("a run's next generation is written before the run is taken", LAYER,
     "            match command.consume(&run, completion.now_ms) {\n",
     "            let _ = command.schedule(&schedulings);\n"
     "            match command.consume(&run, completion.now_ms) {\n"),
    ("a run no longer current completes anyway", LAYER,
     "                Ok(false) => return Ok(Commit::NotCurrent),\n",
     "                Ok(false) => {}\n"),
    ("a commit the database refused is answered committed", LAYER,
     "            Err(e) => return self.refused_by(&e, format!(\"the tables did not commit: {e:?}\")),\n",
     "            Err(_) => pw_table_postgres::Committed {\n"
     "                written: Default::default(),\n"
     "                outbox: Vec::new(),\n"
     "            },\n"),
    # 3. one state a render
    ("each query of a render reads in a seat of its own", LAYER,
     "                Some(PgSnapshot(Ok(taken))) => taken.read_host_fns(contract, granted),\n",
     "                Some(PgSnapshot(Ok(_))) => match self.tables.snapshot() {\n"
     "                    Ok(own) => own.read_host_fns(contract, granted),\n"
     "                    Err(e) => Err(e),\n"
     "                },\n"),
    ("a render with no seat reads the latest commit", LAYER,
     "                Some(PgSnapshot(Err(why))) => return Err(why.clone()),\n",
     "                Some(PgSnapshot(Err(_))) => self.tables.read_host_fns(contract, granted),\n"),
    ("a render reads again after a read that failed", LIB,
     "            *self.ended.lock().map_err(|_| Error::StoragePoisoned)? = Some(error.clone());\n",
     "            let _ = error;\n"),
    # 4. the authority
    ("a command is not fenced on its reader's session", LAYER,
     "            .begin_fenced_for(fence, self.work)\n",
     "            .begin_for(self.work)\n"
     "            .map_err(|e| (e, &fence).0)\n"),
    ("a command whose authority came too late is left usable", LAYER,
     "                *self.turn.get_mut() = Turn::Failed(why.clone());\n",
     "                let _ = why;\n"),
    ("a failed session's change keeps its connection", PLATFORM,
     "        if !self.ended {\n",
     "        if !self.ended && false {\n"),
    ("a fence admits a signed-in reader as no one", LAYER,
     "        ReaderIdentity::Account(identity) => Some(session_of(identity)),\n",
     "        ReaderIdentity::Account(_) => None,\n"),
    ("a guest's command is refused as another adapter's", LAYER,
     "        if actor.has_no_session() {\n"
     "            actor.ensure_local_current()?;\n",
     "        if false {\n"
     "            actor.ensure_local_current()?;\n"),
    ("sessions are kept in the host's memory", LAYER,
     "        Some(Arc::clone(&self.kept))\n",
     "        None::<Arc<dyn identity::Kept>>.filter(|_| Arc::strong_count(&self.kept) == 0)\n"),
    ("a test's schema is honoured outside a development deployment", LAYER,
     "        Some(s) if deployment.development && deployment.loopback() => Ok(Some(s.to_string())),\n",
     "        Some(s) => Ok(Some(s.to_string())),\n"),
    ("a fenced command's last check is not made", LIB,
     "            if let Err(error) = platform::still_fenced(&inner, conn, fence.as_ref()) {\n",
     "            if let Err(error) = platform::still_fenced(&inner, conn, fence.as_ref().filter(|_| false)) {\n"),
    ("a fence holds a command to any session", PLATFORM,
     "    if now == fence.expected {\n",
     "    if now == fence.expected || now != fence.expected {\n"),
    ("a fenced command's session lock is not held to its end", PLATFORM,
     '                "SELECT pg_advisory_lock($1)",\n',
     '                "SELECT pg_advisory_xact_lock($1)",\n'),
    ("a fenced command's session lock is never given back", LIB,
     "                self.unfence(&mut lease, fenced.key);\n",
     "                let _ = (&mut lease, fenced.key);\n"),
    ("a session's change takes no lock", PLATFORM,
     '                "SELECT pg_advisory_xact_lock($1)",\n',
     '                "SELECT $1::bigint",\n'),
    ("a session lives past its lifetimes", PLATFORM,
     "        let lifetimes = \"opened > clock_timestamp() - make_interval(secs => $2) \\\n"
     "             AND seen > clock_timestamp() - make_interval(secs => $3)\";\n",
     "        let lifetimes = \"$2::float8 IS NOT NULL \\\n"
     "             AND $3::float8 IS NOT NULL\";\n"),
    ("an admission waits for a command holding its session", PLATFORM,
     "                    \"SELECT pg_try_advisory_xact_lock($1)\",\n",
     "                    \"SELECT (pg_advisory_xact_lock($1) IS NULL) OR true\",\n"),
    ("an admission's due write is made under a command's lock", PLATFORM,
     "            if free != Some(true) {\n",
     "            if free != Some(true) && false {\n"),
    ("an admission forgets no session past its lifetime", PLATFORM,
     "                 gone AS (DELETE FROM {sessions} WHERE hash = $1 \\\n",
     "                 gone AS (DELETE FROM {sessions} WHERE false AND hash = $1 \\\n"),
    ("a sign-in is taken twice", PLATFORM,
     "                \"DELETE FROM {sign_ins} WHERE hash = $1 RETURNING nonce, verifier, \\\n"
     "                 (extract(epoch FROM clock_timestamp() - started) * 1000)::bigint\"\n",
     "                \"SELECT nonce, verifier, \\\n"
     "                 (extract(epoch FROM clock_timestamp() - started) * 1000)::bigint \\\n"
     "                 FROM {sign_ins} WHERE hash = $1\"\n"),
    # 5. the runs the adapter keeps
    ("a run scheduled again keeps its old generation", PLATFORM,
     '            unschedule: format!("DELETE FROM {runs} WHERE key = $1"),\n',
     '            unschedule: format!("SELECT 1 FROM {runs} WHERE key = $1"),\n'),
    ("a cancelled run is kept", PLATFORM,
     "                if let Some(due) = run.due_ms {\n",
     "                if let Some(due) = run.due_ms.or(Some(0)) {\n"),
    ("a run is taken whatever the generation it was selected as", PLATFORM,
     "            if held.first().map(run_of).transpose()?.as_ref() != Some(run) {\n",
     "            if held.first().map(run_of).transpose()?.map(|h| h.id) != Some(run.id) {\n"),
    ("a taking another hand suppressed is answered taken", PLATFORM,
     "            if removed.len() == 1 {\n",
     "            if removed.len() <= 1 {\n"),
    ("a taking another hand suppressed is answered not current", PLATFORM,
     "                Err(Error::Refused(format!(\n"
     "                    \"run {} is the run selected, and its deletion removed nothing\",\n"
     "                    run.id\n"
     "                )))\n",
     "                Ok::<bool, Error>(false)\n"),
    ("a failed run is retried whatever its generation", PLATFORM,
     "                 AND due_ms = $5 AND attempts = $6 AND failed IS NOT DISTINCT FROM $10 \\\n",
     "                 AND $5::bigint IS NOT NULL AND $6::bigint IS NOT NULL \\\n"
     "                 AND failed IS NOT DISTINCT FROM $10 \\\n"),
    # 6. the review of 3ccd083a
    ("a command waits for its session holding its host's turn", PLATFORM,
     "        let place = self.inner.lock_session(key, fence.until)?;\n",
     "        let holding = self.begin()?;\n"
     "        let place = self.inner.lock_session(key, fence.until)?;\n"
     "        drop(holding);\n"),
    ("a command holding the turn waits for a connection", LIB,
     "        let lease = open.lease.as_mut().ok_or(Error::Ended)?;\n",
     "        drop(self.pool.take()?);\n"
     "        let lease = open.lease.as_mut().ok_or(Error::Ended)?;\n"),
    ('a delivered outbox is deleted before another host can read it', LAYER,
     '        // Every host has a cursor. Local delivery leaves the retained log\n',
     (
            '        let _ = self.layer.tables.trim_outbox(std::time::Duration::ZERO, usize::MAX);\n'
            '        // Every host has a cursor. Local delivery leaves the retained log\n'
        )),
    ("the outbox rows a host left behind are never trimmed", LAYER,
     "                self.tables.trim_outbox(OUTBOX_LEFT, SWEPT),\n",
     "                self.tables.trim_outbox(OUTBOX_LEFT, 0),\n"),
    # The watermark is an id: a trim takes the first ids first, not the rows
    # as they lie nor the oldest by their time (the review of 2026-11-16).
    ("an outbox trim takes its rows as they lie", PLATFORM,
     "ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING id)",
     "LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING id)"),
    ("an outbox trim takes the oldest rows by their time first", PLATFORM,
     "ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING id)",
     "ORDER BY created LIMIT $2 FOR UPDATE SKIP LOCKED) RETURNING id)"),
    ("the host never sweeps", MAIN,
     "        self.data\n"
     "            .housekeeping(now, &self.identity.principals().lifetimes());\n",
     "        let _ = &self.data;\n"),
    ("the host sweeps at every pass of its scheduler", LAYER,
     "        if now_ms < *next {\n",
     "        if now_ms < *next && false {\n"),
    ("sessions past their lifetimes are never swept", LAYER,
     "                self.tables.sweep_sessions(lifetimes_of(sessions), SWEPT),\n",
     "                self.tables.sweep_sessions(lifetimes_of(sessions), 0),\n"),
    ("sign-ins past their lifetime are never swept", LAYER,
     "                    .sweep_sign_ins(identity::SIGN_IN_LIFETIME, SWEPT),\n",
     "                    .sweep_sign_ins(identity::SIGN_IN_LIFETIME, 0),\n"),
    ("a sweep of sessions is unbounded", PLATFORM,
     "                 LIMIT $3 FOR UPDATE SKIP LOCKED) RETURNING 1\"\n",
     "                 LIMIT $3::bigint * 0 + 1000000 FOR UPDATE SKIP LOCKED) RETURNING 1\"\n"),
    ("a sweep waits for a session a command holds", PLATFORM,
     "                 LIMIT $3 FOR UPDATE SKIP LOCKED) RETURNING 1\"\n",
     "                 LIMIT $3 FOR UPDATE NOWAIT) RETURNING 1\"\n"),
    ("a commit the database rolled back is answered as unknown", LAYER,
     "    fn definitely_refused(&self) -> bool {\n        self.refused\n    }\n",
     "    fn definitely_refused(&self) -> bool {\n        self.refused && false\n    }\n"),
    ("the host answers a refused commit as unknown", MAIN,
     "                    if refused && !recorded {\n                        data::note_conflicted(component_id, conflicted);\n                        return Err(why);\n                    }\n",
     "                    if refused && !recorded && false {\n                        data::note_conflicted(component_id, conflicted);\n                        return Err(why);\n                    }\n"),
    ("a commit never answered is answered refused", LAYER,
     "            ) => return Err(format!(\"the tables did not commit: {e:?}\")),\n",
     "            ) => return self.refuse(format!(\"the tables did not commit: {e:?}\")),\n"),
    # 7. the landing on master: ADR-0334's amendment held on this layer
    ("a run's key leaves out the user whose command scheduled it", LAYER,
     "                key: s.key.clone(),\n",
     "                key: format!(\"{}\\u{1f}{}\", s.command, s.args),\n"),
    # 8. L2 (ADR-0395): a clock run is its scheduling reader's on owned rows
    # (the integration's witness, 4f80e543, ported as tests/owned_clock.rs),
    # and a durable command's predicate reads its own staging
    ("an owned Clock action forgets its scheduling owner", MAIN,
     '            &format!("schedule-{}", run.id),\n            &run.user,\n',
     '            &format!("schedule-{}", run.id),\n            "nobody",\n'),
    ('a durable owned command has no staged predicate reads', LAYER,
     '    fn table_predicate_reads(\n        &self,\n        contract: &ComponentContract,\n        granted: &Granted,\n    ) -> Result<Ops, String> {\n        let mut turn = self.turn.borrow_mut();\n        if matches!(*turn, Turn::Committed) {\n            return Err("a command\'s predicate reads are linked before it commits".into());\n        }\n        turn.begun(&self.layer.tables, self.work)?\n            .predicate_host_fns(contract, granted)\n            .map_err(|e| format!("`{}`\'s predicate reads: {e:?}", contract.component_id))\n    }\n\n',
     '    fn table_predicate_reads(&self, _contract: &ComponentContract, _granted: &Granted) -> Result<Ops, String> {\n        Err("this data adapter supplies no predicate reads in a command".into())\n    }\n\n'),
    ('a durable table read is made three times', LAYER,
     '        read.map_err(|e| format!("`{}`\'s tables: {e:?}", contract.component_id))\n',
     '        read.map(|ops| ops.into_iter().map(|(name, f)| {\n            let thrice: HostFn = Arc::new(move |args: &[Val]| { let _ = f(args); let _ = f(args); f(args) });\n            (name, thrice)\n        }).collect()).map_err(|e| format!("`{}`\'s tables: {e:?}", contract.component_id))\n'),
    # Cross-host compatibility required by the protected feed/store migration.
    ('a generic PostgreSQL host has no shared-log reader', LAYER,
     '    fn tail(&self) -> Option<&hosts::Tail> {\n        Some(&self.tail)\n    }\n',
     '    fn tail(&self) -> Option<&hosts::Tail> {\n        None\n    }\n'),
    ('a generic PostgreSQL host has no distinct document instance', LAYER,
     '    fn instance(&self) -> Option<u64> {\n        Some(self.instance)\n    }\n',
     '    fn instance(&self) -> Option<u64> {\n        None\n    }\n'),
    ('a generic PostgreSQL commit sends no wakeup', LIB,
     "pg_notify($6, '')",
     '$6::text'),
    ('a generic outbox trim exceeds its bounded batch', LAYER,
     '                self.tables.trim_outbox(OUTBOX_LEFT, SWEPT),\n',
     '                self.tables.trim_outbox(OUTBOX_LEFT, SWEPT + 1),\n'),
    # An identity's lifecycle the database could not serialize is run again,
    # at most as many times as the layer runs its own (NEXT after L3, item 3).
    ("a lifecycle that conflicted is not run again", MAIN,
     "            if answer.as_ref().is_ok_and(|answer| answer.committed) || !conflicted {\n",
     "            if answer.as_ref().is_ok_and(|answer| answer.committed) || true {\n"),
    ("a lifecycle is run again whatever ended it", MAIN,
     "            if answer.as_ref().is_ok_and(|answer| answer.committed) || !conflicted {\n",
     "            if answer.as_ref().is_ok_and(|answer| answer.committed) || false {\n"),
    ("a lifecycle is run once more than the layer's attempts", MAIN,
     "            if attempt >= LIFECYCLE_ATTEMPTS {\n",
     "            if attempt > LIFECYCLE_ATTEMPTS {\n"),
    # So is a press's command (ADR-0397, amended 2026-12-27).
    ("a press that conflicted is not run again", MAIN,
     "            let conflicted = data::take_conflicted(component_id);\n",
     "            let conflicted = data::take_conflicted(component_id) && false;\n"),
    ("a press is run again whatever refused it", MAIN,
     "            let conflicted = data::take_conflicted(component_id);\n",
     "            let conflicted = data::take_conflicted(component_id) || true;\n"),
    ("a press is run again only where its command says `idempotent_by`", MAIN,
     "                let run = self.command_serialized(component_id, session, &args, id, (&key, &sent));\n",
     "                let run = if export.idempotent_by.is_some() {\n"
     "                        self.command_serialized(component_id, session, &args, id, (&key, &sent))\n"
     "                    } else {\n"
     "                        self.command_recorded_for(\n"
     "                            component_id, session, &args, Some(id), Some((&key, &sent)), None)\n"
     "                    };\n"),
    ("one that kept nothing is held for good where its record was not read", MAIN,
     "                Ok(None) => one.kept_nothing,\n",
     "                Ok(None) => one.kept_nothing && false,\n"),
    ("one that kept nothing is let go of before the records are read", MAIN,
     "                Err(_) => false,\n            };\n            if is_known {\n",
     "                Err(_) => one.kept_nothing,\n            };\n            if is_known {\n"),
    ("one that conflicted and may have committed is let go of", MAIN,
     "                let may_have_committed = matches!(run, Ok(CommandOutcome::Uncertain(_)));\n",
     "                let may_have_committed = matches!(run, Ok(CommandOutcome::NotCurrent));\n"),
    ("an answer from a record waits for another press of its session", MAIN,
     "        if let Some(_one) = session_lock.lock_now() {\n"
     "            self.refresh_uncertain_browser(session, &[], &[]);\n",
     "        if let Ok(_one) = session_lock.lock() {\n"
     "            self.refresh_uncertain_browser(session, &[], &[]);\n"),
    ("an answer from a record is sent to its pages out of their session's turn", MAIN,
     "        let is_free = tickets.0 == tickets.1;\n",
     "        let is_free = tickets.0 >= tickets.1;\n"),
    ("what is told waits for a session whose turn is taken", MAIN,
     "            if let Some(_one) = session_lock.lock_now() {\n"
     "                self.refresh_uncertain_browser(&session, &[], &[]);\n",
     "            if let Ok(_one) = session_lock.lock() {\n"
     "                self.refresh_uncertain_browser(&session, &[], &[]);\n"),
    ("pages whose turn is still taken are owed nothing more", MAIN,
     "            let mut owed = self.rereading.lock().expect(\"rereading\");\n"
     "            owed.insert(session);\n", ""),
    ("pages left to be read again are not", MAIN,
     "        self.reread_owed();\n", ""),
    ("no one knows that pages are left to be read again", MAIN,
     "            || !self.rereading.lock().expect(\"rereading\").is_empty()\n", ""),
    ("a press is run once more than the layer's attempts", MAIN,
     "            let last = attempt == pw_table_postgres::ATTEMPTS ",
     "            let last = attempt > pw_table_postgres::ATTEMPTS "),
    ("a press that waited too long for its session is not run again", LAYER,
     "                    pw_table_postgres::Error::Locked(_) => data::locks_end().is_some(),\n",
     "                    pw_table_postgres::Error::Locked(_) => false,\n"),
    ("a press's waits for its session are not bounded together", LAYER,
     "            until: data::locks_end(),\n",
     "            until: None,\n"),
    ("each answer from a record reads the outbox for itself", HOSTS,
     "            if asked.succeeded > begun {\n",
     "            if asked.succeeded > begun && false {\n"),
    ("a read cut short by its asker's own wait is shared as a failure", HOSTS,
     "        reading.ended = (!cut_short).then(|| read.clone());\n",
     "        reading.ended = (!cut_short || true).then(|| read.clone());\n"),
    ("one who asks after a read has ended is answered by it", HOSTS,
     "        let begun = asked.begun;\n",
     "        let begun = asked.begun - u64::from(!asked.reading && asked.begun > 0);\n"),
    ("one whose shared read has ended waits for the next one too", HOSTS,
     "            // First, whatever others have begun since.\n"
     "            if asked.succeeded > begun {\n",
     "            // First, whatever others have begun since.\n"
     "            if asked.succeeded > begun && !asked.reading {\n"),
    ("a server that says nothing holds an answer from a record", HOSTS,
     "    on.block_on(async { tokio::time::timeout_at(until.into(), step).await })\n",
     "    on.block_on(async { tokio::time::timeout_at((until + ASKED_WITHIN * 9).into(), step).await })\n"),
    ("a press that committed on another host is answered as its own run ended", MAIN,
     "            if let Some(recorded) = self.recorded_elsewhere(record) {\n",
     "            if let Some(recorded) = self.recorded_elsewhere(record).filter(|_| false) {\n"),
    ("a press answered from a record between its runs leaves this host's reads as they were", MAIN,
     "                self.refresh_recorded(session);\n"
     "                let _ = identity::take_refusal();\n",
     "                let _ = identity::take_refusal();\n"),
    ("a press sent again and answered from its record leaves this host's reads as they were", MAIN,
     "            self.refresh_recorded(session);\n"
     "            return if self.invoked_by_platform",
     "            return if self.invoked_by_platform"),
    ("a host answering from a record does not take in the other hosts' commits", MAIN,
     "        if let Err(why) = tail.heard_now(|heard| self.take_in(tail, heard)) {\n",
     "        if let Err(why) = tail.heard_now(|heard| tail.passed(heard.through)) {\n"),
    ("a host answering from a record does not tell the session's pages", MAIN,
     "        self.refresh_uncertain_browser(session, &[], &[]);\n",
     "        let _ = session;\n"),
    ("a conflict met at the session's row is not noted", LAYER,
     "                    pw_table_postgres::Error::Serialization(_) => true,\n",
     "                    pw_table_postgres::Error::Serialization(_) => false,\n"),
    ("a statement's conflict is not noted for the lifecycle", MAIN,
     "                Err(why) => {\n"
     "                    data::note_conflicted(component_id, staging.conflicted());\n",
     "                Err(why) => {\n"
     "                    data::note_conflicted(component_id, false);\n"),
    ("a commit's conflict is not noted for the lifecycle", MAIN,
     "                        data::note_conflicted(component_id, conflicted);\n",
     "                        data::note_conflicted(component_id, false);\n"),
    ("a statement that met a serialization failure leaves no conflict", LIB,
     "            .is_ok_and(|open| matches!(open.failed, Some(Error::Serialization(_))))\n",
     "            .is_ok_and(|_| false)\n"),
    ("a command conflicts whatever failed it", LIB,
     "            .is_ok_and(|open| matches!(open.failed, Some(Error::Serialization(_))))\n",
     "            .is_ok_and(|open| open.failed.is_some())\n"),
    ("a deadlock is not a conflict", LIB,
     "        *code == SqlState::T_R_SERIALIZATION_FAILURE || *code == SqlState::T_R_DEADLOCK_DETECTED\n",
     "        *code == SqlState::T_R_SERIALIZATION_FAILURE\n"),
    ("a commit the database could not serialize leaves no conflict", LAYER,
     "        self.conflicted = matches!(e, pw_table_postgres::Error::Serialization(_));\n"
     "        self.refuse(why)\n",
     "        self.conflicted = false;\n"
     "        self.refuse(why)\n"),
    ("the runs' scheduling that could not be serialized leaves no conflict", LAYER,
     "            return self.refused_by(&e, format!(\"the runs were not scheduled: {e:?}\"));\n",
     "            return self.refuse(format!(\"the runs were not scheduled: {e:?}\"));\n"),
    ("a conflicted lifecycle's reserved outcome is kept", MAIN,
     "        // A finished outcome it was: the attempt ended before this.\n"
     "        let _ = self.commands.forget_command(&cache_key);\n",
     "        // A finished outcome it was: the attempt ended before this.\n"
     "        let _ = &cache_key;\n"),
    ("a conflict another command noted is taken for the lifecycle's", DATA,
     "    CONFLICTED.with(|noted| noted.borrow_mut().take().as_deref() == Some(component))\n",
     "    CONFLICTED.with(|noted| noted.borrow_mut().take().is_some())\n"),
    # 8. One count of a transaction's boundaries (ADR-0395, amended
    # 2026-11-16): the layer counts its operations' statements alone.
    ("the layer's count charges a transaction's boundaries", LAYER,
     "        Some(self.tables.operation_statements())\n",
     "        Some(self.tables.statements())\n"),
]

# Each Cargo test binary apart: names can repeat between binaries, and the
# native assertion validator expects one complete inventory each.
TESTS = [
    (["cargo", "test", "--quiet", "--locked", "-p", "pw-table-postgres", "--test", "compiled_owned"], []),
    (["cargo", "test", "--quiet", "--locked", "-p", "pw-table-postgres", "--test", "platform"], []),
    (["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server"],
     ["tests::tables_pg::", "tests::owned_clock::", "tests::protected_migration::",
      "identity::transition_tests::"]),
    (["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--test", "durable_tables"], []),
]

SOURCES = [
    ADAPTER / "tests/compiled_owned.rs",
    ROOT / "runtime/pw-table-memory/tests/support/owned.rs",
    ROOT / "runtime/pw-table-memory/tests/support/assert_result.rs",
    ADAPTER / "tests/platform.rs",
    ADAPTER / "tests/support/assert_result.rs",
    ADAPTER / "tests/common/mod.rs",
    SERVER / "src/tests/tables_pg.rs",
    SERVER / "src/tests/owned_clock.rs",
    SERVER / "src/tests/protected_migration.rs",
    # The flow's helper the protected migration's tests sign in through: its
    # assertion that a sign-in completed is theirs.
    SERVER / "src/tests/sign_in.rs",
    SERVER / "src/identity.rs",
    SERVER / "src/tests/tables.rs",
    # What a test of a press sent again asserts of each of its answers.
    SERVER / "src/tests/sent_again.rs",
    SERVER / "src/tests/conformance.rs",
    SERVER / "tests/durable_tables.rs",
]
INVENTORY = {}


def database():
    return next(
        (os.environ[name] for name in
         ("PW_TABLES_DATABASE_URL", "PW_STORE_DATABASE_URL", "PW_FEED_DATABASE_URL")
         if os.environ.get(name)),
        None,
    )


def run_tests():
    passed, failed = 0, 0
    for cmd, filters in TESTS:
        full = [*cmd, "--", *filters, "--format=pretty"]
        try:
            child = producer_process.run(full, cwd=ROOT, timeout=1200)
        except subprocess.TimeoutExpired:
            return False, passed, failed
        key = tuple(cmd)
        result = cargo_assertion_results.validate(child.returncode, child.stdout,
            root=ROOT, sources=SOURCES, expected=INVENTORY.get(key))
        if not result.valid:
            print(child.stdout[-4000:], flush=True)
            return False, passed, failed
        INVENTORY.setdefault(key, cargo_assertion_results.names(child.stdout))
        passed += result.passed
        failed += result.failed
    return True, passed, failed


def main():
    import mutation_baseline  # keeps every command and reports a red baseline
    if not database():
        print("FAIL: no database is named (PW_TABLES_DATABASE_URL, PW_STORE_DATABASE_URL or")
        print("PW_FEED_DATABASE_URL); without one every test passes doing nothing, and no")
        print("mutant can mean anything")
        return 2
    built, passed, failed = run_tests()
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
    if not built or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1
    chosen = [m for m in MUTANTS if not sys.argv[1:] or any(w in m[0] for w in sys.argv[1:])]
    survivors = 0
    for what, path, anchor, replacement in chosen:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}", flush=True)
            survivors += 1
            continue
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            built, passed, failed = run_tests()
        if not built:
            verdict = "INVALID (build, infrastructure or native assertion producer)"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)
    print(f"{len(chosen) - survivors} of {len(chosen)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
