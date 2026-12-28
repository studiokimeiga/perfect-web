#!/usr/bin/env python3
"""ADR-0460: what a host keeps for its readers has an end.

Each control undoes one rule:
- of what a session's commands leave: how long it is kept and how much, which go
  first, and that none goes with a command under way or while its page may ask
  for it; what goes with it; its turns; its commands' ids; a trace's events;
- of the documents held for their pages: how long one waits to be subscribed to,
  how many wait, and how many are kept for pages that left;
- of uploads: when one is counted, how many are sent at once and how large, how
  long one has to arrive, and that who spent nothing is forgotten;
- of a page that changes at each reading of it: that no other page waits;
- of queries' answers: how many are kept and how many bytes, which go first,
  that none goes while it is read, and what goes with a session;
- of materializations: the same, and that one a page reads or that is being
  made stays;
- of outcomes that are not known: that each goes once its record is read, and
  neither before nor while its session sends a command.

Strict, as the other controls of this kind: the shared native assertion
validator (each failing test fails at one `assert` in the named sources), the
exact test inventory on the baseline and every control, every source restored
and checked by digest. A build, timeout or other panic is an invalid run, never
a kill; the first invalid or surviving control stops it. Run from the
repository root, whole.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server"
MAIN = SERVER / "src/main.rs"
VISITS = SERVER / "src/visits.rs"
RECORDS = SERVER / "src/records.rs"
MATERIALIZATIONS = SERVER / "src/materializations.rs"
UPLOADS = SERVER / "src/uploads.rs"
RESOURCE = ROOT / "runtime/pw-resource/src/lib.rs"
KEPT = ROOT / "runtime/pw-resource/src/kept.rs"

HOST_NAMES = [
    *(f"tests::kept_bounded::{name}" for name in (
        "a_command_under_way_keeps_its_session",
        "a_command_whose_outcome_is_settled_is_not_run_again",
        "a_commands_arguments_are_not_kept",
        "a_document_is_weighed_with_what_it_shows",
        "a_document_waits_a_minute_for_its_page",
        "a_page_read_again_keeps_no_other_waiting",
        "a_page_whose_answers_went_is_told_of_a_change",
        "a_private_answer_is_kept_while_its_session_is_here",
        "a_reader_with_a_page_is_not_let_go_of",
        "a_session_with_no_page_is_let_go_of",
        "a_sessions_turns_are_kept_while_they_are_taken",
        "an_interaction_is_held_to_its_form",
        "an_unknown_outcome_is_kept_until_its_record_is_read",
        "as_many_answers_are_kept_as_may_be",
        "as_many_documents_are_kept_for_pages_that_left_as_may_be",
        "as_many_documents_wait_for_their_page_as_may",
        "what_documents_show_is_bounded_in_bytes",
        "as_many_materializations_are_kept_as_may_be",
        "as_many_sessions_are_kept_as_may_be",
    )),
    *(f"materializations::tests::{name}" for name in (
        "past_the_most_the_least_recently_used_entries_go",
        "what_the_entries_come_to_is_held_to_the_most_too",
    )),
    *(f"visits::tests::{name}" for name in (
        "a_session_is_kept_while_its_page_may_ask_again_and_no_longer",
        "a_session_with_a_command_under_way_is_never_let_go_of",
        "past_the_most_the_oldest_without_a_page_go_first",
        "what_a_few_sessions_keep_is_counted_too",
    )),
]
UPLOAD_NAMES = [f"uploads::tests::{name}" for name in (
    "a_budget_is_kept_for_its_hour",
    "a_larger_upload_has_longer_to_arrive",
    "a_user_attaches_within_an_hours_budget",
    "an_upload_arrives_whole_by_its_deadline",
    "an_upload_is_counted_before_it_is_read",
    "an_upload_past_the_hours_budget_is_not_read",
    "an_upload_that_sends_little_does_not_hold_its_place",
    "as_many_uploads_are_sent_at_once_as_may_be",
)]
TRACE_NAMES = ["a_trace_keeps_its_latest_events"]
KEPT_NAMES = [
    "a_change_is_known_of_a_value_that_is_gone",
    "a_value_that_is_awaited_is_computed_once",
    "a_value_that_is_read_stays",
    "only_an_unknown_outcome_is_settled",
    "past_the_most_the_least_recently_used_go",
    "what_no_one_was_given_lately_is_forgotten_where_it_is_named",
    "what_the_values_come_to_is_held_to_the_most_too",
]
TEST = ["cargo", "test", "--quiet", "--locked", "-p"]
EXACT = ["--exact", "--test-threads=1", "--format=pretty"]
SUITES = {
    "host": {
        "command": [*TEST, "pw-dev-server", "--bin", "pw-dev-server", "--", *HOST_NAMES, *EXACT],
        "names": HOST_NAMES,
        "sources": [SERVER / "src/tests/kept_bounded.rs", VISITS, MATERIALIZATIONS],
    },
    "uploads": {
        "command": [*TEST, "pw-dev-server", "--bin", "pw-dev-server", "--", *UPLOAD_NAMES, *EXACT],
        "names": UPLOAD_NAMES,
        "sources": [UPLOADS],
    },
    "trace": {
        "command": [*TEST, "pw-resource", "--test", "concurrency_regressions", "--",
                    *TRACE_NAMES, *EXACT],
        "names": TRACE_NAMES,
        "sources": [ROOT / "runtime/pw-resource/tests/concurrency_regressions.rs"],
    },
    "kept": {
        "command": [*TEST, "pw-resource", "--test", "kept", "--", *KEPT_NAMES, *EXACT],
        "names": KEPT_NAMES,
        "sources": [ROOT / "runtime/pw-resource/tests/kept.rs"],
    },
}

# (what, suite, file, anchor, replacement)
MUTANTS = [
    # --- a session's commands -----------------------------------------------
    ("a session is kept for good", "host", VISITS,
     "now.saturating_duration_since(visit.last) >= KEPT_FOR)", "false && visit.last == now)"),
    ("a session is let go of while its page may ask", "host", VISITS,
     "now.saturating_duration_since(visit.last) >= KEPT_FOR)",
     "now.saturating_duration_since(visit.last) >= KEPT_FOR / 2)"),
    ("a session whose page is open is let go of", "host", VISITS,
     "            .filter(|(session, _)| !is_open(session))\n", ""),
    ("a session with a command under way is let go of", "host", VISITS,
     "let at_rest = |visit: &Visit| visit.under_way == 0;",
     "let at_rest = |visit: &Visit| visit.under_way < usize::MAX;"),
    ("any number of sessions are kept", "host", VISITS,
     "self.sessions.len() > most.sessions || self.bytes > most.bytes",
     "self.bytes > most.bytes"),
    ("a few sessions may keep any amount", "host", VISITS,
     "self.sessions.len() > most.sessions || self.bytes > most.bytes",
     "self.sessions.len() > most.sessions"),
    ("a session is counted again for each command", "host", VISITS,
     "self.bytes = self.bytes - visit.bytes + bytes;", "self.bytes += bytes;"),
    ("a session let go of is counted still", "host", VISITS,
     "            self.bytes -= visit.bytes;\n", "            let _ = visit.bytes;\n"),
    ("a reader with a page goes before those who left", "host", VISITS,
     "(is_open(session), visit.last, session.clone())", "(false, visit.last, session.clone())"),
    ("the latest go first", "host", VISITS,
     "            oldest.sort();\n", "            oldest.sort();\n            oldest.reverse();\n"),
    ("no more room is made than one needs", "host", VISITS,
     "self.most.sessions - self.most.sessions / 8", "self.most.sessions"),
    ("nothing makes room as a command comes", "host", MAIN,
     "                if is_full {\n", "                if is_full && false {\n"),
    ("what is kept of a session is not counted", "host", MAIN,
     "            2 * key.len() + sent.len() + answer + 256\n",
     "            (2 * key.len() + sent.len() + answer + 256) * 0\n"),
    ("a session's outcomes are kept", "host", MAIN,
     "        self.forget_commands(&gone);\n", ""),
    ("what a session's pages were shown is kept", "host", MAIN,
     "            .retain(|(cookie, _), _| !sessions.contains(cookie));\n",
     "            .retain(|(cookie, _), _| !cookie.is_empty() || sessions.is_empty());\n"),
    ("a command's arguments are kept", "host", RECORDS,
     "    DIGESTED.to_string() + &identity::session_field(identity::SENT_DOMAIN, &bound)\n",
     "    let _ = bound;\n    sent.to_string()\n"),
    ("a session's turns are kept for good", "host", MAIN,
     "        held.retain(|_, turns| turns.strong_count() != 0);\n        if let Some(turns)",
     "        if let Some(turns)"),
    ("each who waits has turns of their own", "host", MAIN,
     "        held.insert(session.to_string(), Arc::downgrade(&turns));\n        turns\n",
     "        turns\n"),
    ("an interaction no command is idempotent by has any form", "host", MAIN,
     "                    } else if interaction.is_some() {\n",
     "                    } else if interaction.is_some() && false {\n"),
    ("a trace keeps every event", "trace", RESOURCE,
     "            self.0.drain(..TRACED);\n", ""),
    ("a trace keeps its first events", "trace", RESOURCE,
     "            self.0.drain(..TRACED);\n", "            self.0.truncate(TRACED);\n"),
    # --- the documents held for their pages ---------------------------------
    ("what is kept of a document let go of stays", "host", MAIN,
     "            documents.extend(past.0);\n            forgotten.extend(past.1);\n",
     "            documents.extend(past.0.into_iter().take(0));\n            forgotten.extend(past.1);\n"),
    ("any number of documents wait for their page", "host", MAIN,
     "let past = forget_past(&mut queue, now, self.connections.at_most());",
     "let past = forget_past(&mut queue, now, usize::MAX);"),
    ("the latest document goes first", "host", MAIN,
     "            them.sort();\n", "            them.sort();\n            them.reverse();\n"),
    ("a document whose page subscribed is counted with those that wait", "host", MAIN,
     "past(&|w| w.served && !w.asked)", "past(&|w| w.served)"),
    ("a document being rendered goes", "host", MAIN,
     "past(&|w| w.served && !w.asked)", "past(&|w| !w.asked)"),
    ("any number are kept for pages that left", "host", MAIN,
     "    over.extend(past(&|w| w.asked && !w.live(now)));\n", ""),
    ("documents that wait show any amount", "host", MAIN,
     "while bytes > DOCUMENT_BYTES && over + 1 < them.len() {",
     "while false && bytes > DOCUMENT_BYTES && over + 1 < them.len() {"),
    ("the one document there is goes for its size", "host", MAIN,
     "while bytes > DOCUMENT_BYTES && over + 1 < them.len() {",
     "while bytes > DOCUMENT_BYTES && over < them.len() {"),
    ("the largest documents go for their size, and not the oldest", "host", MAIN,
     "        if over > 0 || bytes > DOCUMENT_BYTES {\n            them.sort();\n",
     "        if over > 0 || bytes > DOCUMENT_BYTES {\n            them.sort_by_key(|(_, _, holds)| std::cmp::Reverse(*holds));\n"),
    ("what an address says is not weighed", "host", MAIN,
     "(w.seen, doc, w.shows + w.named)", "(w.seen, doc, w.shows)"),
    ("a document is not weighed as it is served", "host", MAIN,
     "        waiting.shows = shown.weight();\n", ""),
    ("a document is not weighed as it is told of a change", "host", MAIN,
     "                            waiting.shows = shows;\n", "                            let _ = (waiting, shows);\n"),
    ("a page that asks now goes", "host", MAIN,
     "past(&|w| w.asked && !w.live(now))", "past(&|w| w.asked)"),
    ("that a page subscribed is not known", "host", MAIN,
     "        self.asked = true;\n", ""),
    ("that a document was served is not known", "host", MAIN,
     "        waiting.served = true;\n", ""),
    ("a document waits as long as a page that left", "host", MAIN,
     "true => FIRST_ASKED_WITHIN,", "true => IDLE,"),
    ("one whose page subscribed is kept no longer than one that waits", "host", MAIN,
     "let most = match w.served && !w.asked {", "let most = match w.served {"),
    ("one that is rendered is kept no longer than one that waits", "host", MAIN,
     "let most = match w.served && !w.asked {", "let most = match !w.asked {"),
    ("a page read for the last time keeps every other waiting", "host", MAIN,
     "for attempt in 1..=DOCUMENT_ATTEMPTS {", "for attempt in 1..DOCUMENT_ATTEMPTS {"),
    ("a page read for the last time is not read in its turn", "host", MAIN,
     "(attempt == DOCUMENT_ATTEMPTS).then(|| self.one_at_a_time(session))",
     "(attempt > DOCUMENT_ATTEMPTS).then(|| self.one_at_a_time(session))"),
    # --- the answers of queries ---------------------------------------------
    ("any number of values are kept", "kept", KEPT,
     "self.by.len() > most.entries || self.bytes > most.bytes", "self.bytes > most.bytes"),
    ("a few values may be of any size", "kept", KEPT,
     "self.by.len() > most.entries || self.bytes > most.bytes", "self.by.len() > most.entries"),
    ("no more room is made than one value needs", "kept", KEPT,
     "self.entries - self.entries / 8", "self.entries"),
    ("a value that is used again is as old as before", "kept", KEPT,
     "            one.used = self.uses;\n", ""),
    ("the latest used go first", "kept", KEPT,
     "        oldest.sort_by_key(|(used, _)| *used);\n",
     "        oldest.sort_by_key(|(used, _)| std::cmp::Reverse(*used));\n"),
    ("a value goes while it is read", "kept", KEPT,
     "one.used != self.uses && !is_held(key)", "one.used != self.uses || is_held(key)"),
    ("a value that takes the room for all is kept", "kept", KEPT,
     "if bytes > self.most.bytes / 8 {", "if bytes > self.most.bytes {"),
    ("a value that is gone is counted still", "kept", KEPT,
     "            self.bytes -= one.bytes;\n", "            let _ = one.bytes;\n"),
    ("values that went together are counted still", "kept", KEPT,
     "                bytes -= one.bytes;\n", "                bytes -= 0 * one.bytes;\n"),
    ("a value given since is forgotten", "kept", KEPT,
     "            one.used_at = now;\n", ""),
    ("a value is forgotten whoever it is for", "kept", KEPT,
     "one.used_at <= before && forget(key)", "one.used_at <= before && (forget(key) || true)"),
    ("a value is forgotten while it is read", "kept", RESOURCE,
     "            !subscribers.contains_key(key) && !in_flight.contains_key(key) && forget(key)\n",
     "            !in_flight.contains_key(key) && forget(key)\n"),
    ("what is asked for is not known to be here", "kept", RESOURCE,
     "            || st.in_flight.contains_key(key)\n", ""),
    ("a known outcome is settled as an unknown one", "kept", RESOURCE,
     ".is_some_and(|c| matches!(c.get(), Some(Err(_))));", ".is_some_and(|c| c.get().is_some());"),
    ("the host keeps any number of answers", "host", MAIN,
     "                ANSWERS_AT_MOST,\n",
     "                pw_resource::Most { entries: usize::MAX, ..ANSWERS_AT_MOST },\n"),
    ("an answer's texts are not weighed", "host", MATERIALIZATIONS,
     "        Val::String(text) | Val::Enum(text) => text.len(),\n",
     "        Val::String(_) | Val::Enum(_) => 0,\n"),
    ("a private answer of a session that left is kept", "host", MAIN,
     '            k.key.starts_with("session=") && !theirs(&k.key)\n',
     '            k.key.starts_with("session=") && theirs(&k.key) && false\n'),
    ("a reader's private answers go while they are here", "host", MAIN,
     '            k.key.starts_with("session=") && !theirs(&k.key)\n',
     '            k.key.starts_with("session=") && (theirs(&k.key) || true)\n'),
    ("a public answer goes with those who left", "host", MAIN,
     '            k.key.starts_with("session=") && !theirs(&k.key)\n',
     '            !theirs(&k.key)\n'),
    ("one who sends commands is not counted as here", "host", MAIN,
     '        here.extend(self.visits.lock().expect("visits").sessions());\n', ""),
    ("until when a value held outlives it", "host", MAIN,
     "        held.retain(|key, _| self.queries.is_kept(key));\n",
     "        held.retain(|key, _| self.queries.is_kept(key) || true);\n"),
    ("until when a kept value holds is forgotten", "host", MAIN,
     "        held.retain(|key, _| self.queries.is_kept(key));\n",
     "        held.retain(|key, _| self.queries.is_kept(key) && false);\n"),
    # --- materializations ---------------------------------------------------
    ("any number of materializations are kept", "host", MATERIALIZATIONS,
     "self.entries.len() > most.entries || self.bytes > most.bytes", "self.bytes > most.bytes"),
    ("a few materializations may be of any size", "host", MATERIALIZATIONS,
     "self.entries.len() > most.entries || self.bytes > most.bytes",
     "self.entries.len() > most.entries"),
    ("a materialization goes while it is made", "host", MATERIALIZATIONS,
     "one.used <= before && one.making == 0 && !is_read(name)",
     "one.used <= before && !is_read(name)"),
    ("one that a page began to read meanwhile goes", "host", MATERIALIZATIONS,
     "one.used <= before && one.making == 0 && !is_read(name)",
     "(one.used <= before || true) && one.making == 0 && !is_read(name)"),
    ("one that a page reads goes", "host", MAIN,
     "kept.let_go(before, |name| read.contains(name))",
     "kept.let_go(before, |name| read.contains(name) && false)"),
    ("a materialization read again is as old as before", "host", MATERIALIZATIONS,
     "            one.used = self.uses;\n", ""),
    ("one made again is counted twice", "host", MATERIALIZATIONS,
     "self.bytes = self.bytes - one.bytes + bytes;", "self.bytes += bytes;"),
    ("one that is gone is counted still", "host", MATERIALIZATIONS,
     "                self.bytes -= one.bytes;\n", "                let _ = one.bytes;\n"),
    ("one that is gone is served still", "host", MAIN,
     "            self.materializer.evict(&Self::key_named(&name));\n",
     "            let _ = Self::key_named(&name);\n"),
    # --- outcomes that are not known ----------------------------------------
    ("an outcome that is not known is not asked after", "host", MAIN,
     "                    all.push_back(unsettled);\n", "                    let _ = (&mut all, unsettled);\n"),
    ("an outcome with a record is kept", "host", MAIN,
     "                    self.commands.settle_command(&one.outcome);\n", ""),
    ("an outcome let go of is known as one that is held", "host", MAIN,
     "                        queue.retain(|(key, _)| *key != one.outcome);\n",
     "                        queue.retain(|(key, _)| *key != one.outcome || true);\n"),
    ("an outcome with no record goes", "host", MAIN,
     "                Ok(None) => one.kept_nothing,\n", "                Ok(None) => true,\n"),
    ("an outcome goes while its session sends a command", "host", MAIN,
     "if !visits.is_under_way(&one.session) {",
     "if !visits.is_under_way(&one.session) || visits.holds(&one.session) {"),
    ("an outcome is asked after once", "host", MAIN,
     "            all.push_back(one);\n", "            let _ = (&mut all, one);\n"),
    # --- uploads ------------------------------------------------------------
    ("an upload is not counted while it is sent", "uploads", UPLOADS,
     "        state.sending.entry(user.clone()).or_default().push(bytes);\n", ""),
    ("an upload that failed is counted still", "uploads", UPLOADS,
     "        if self.is_counted {\n", "        if self.is_counted && false {\n"),
    ("an upload is counted as sent and as spent", "uploads", UPLOADS,
     "        sending.ends(&mut state);\n", "        sending.is_counted = false;\n"),
    ("what is being sent is not counted in the hour", "uploads", UPLOADS,
     "        let images = spent.map_or(0, |s| s.len()) + sending.map_or(0, Vec::len);\n",
     "        let images = spent.map_or(0, |s| s.len());\n"),
    ("one user may send any number at once", "uploads", UPLOADS,
     "map_or(0, Vec::len) >= SENDING_EACH {", "map_or(0, Vec::len) >= usize::MAX {"),
    ("any number are sent at once", "uploads", UPLOADS,
     "all().count() >= SENDING_AT_MOST || ", ""),
    ("any amount is sent at once", "uploads", UPLOADS,
     " || all().sum::<u64>() + bytes > SENDING_BYTES", ""),
    ("each read of an upload has the whole time", "uploads", UPLOADS,
     "        let left = within.saturating_sub(self.began.elapsed());\n",
     "        let left = Duration::from_millis(300).max(within.saturating_sub(self.began.elapsed()));\n"),
    ("an upload that sends little keeps its place", "uploads", UPLOADS,
     "self.within.min(arrives_within(self.arrived));", "self.within;"),
    ("what is read of an upload is not counted as come", "uploads", UPLOADS,
     "        self.arrived += read as u64;\n        Ok(read)\n", "        Ok(read)\n"),
    ("what is taken of an upload is not counted as come", "uploads", UPLOADS,
     "        self.arrived += read as u64;\n        self.reader.consume(read);\n",
     "        self.reader.consume(read);\n"),
    ("an upload has as long whatever it holds", "uploads", UPLOADS,
     "(Duration::from_secs(30) + at_that_pace)", "(Duration::from_secs(30) + 0 * at_that_pace)"),
    ("a large upload has any time", "uploads", UPLOADS,
     ".min(Duration::from_secs(10 * 60))", ".min(Duration::from_secs(100 * 60))"),
    ("who spent nothing in an hour is remembered", "uploads", UPLOADS,
     "            !spent.is_empty()\n", "            true\n"),
]


# How long one run of the tests may take. Past it the run is invalid.
TIMEOUT = 1200


def run_tests(name):
    suite = SUITES[name]
    try:
        child = producer_process.run(suite["command"], cwd=ROOT, timeout=TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"INVALID test producer: {type(error).__name__}", flush=True)
        return None
    print(child.stdout, flush=True)
    return cargo_assertion_results.validate(child.returncode, child.stdout, root=ROOT,
                                            sources=suite["sources"], expected=suite["names"])


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "what a host keeps for its readers has an end (ADR-0460)",
              "commands": {name: suite["command"] for name, suite in SUITES.items()},
              "producer_sha256": digest(Path(__file__)),
              "sources": before, "baseline": {}, "controls": [], "restored": False,
              "valid": False}
    try:
        for name, suite in SUITES.items():
            baseline = run_tests(name)
            report["baseline"][name] = baseline._asdict() if baseline else None
            if (not baseline or not baseline.valid or baseline.failed
                    or baseline.passed != len(suite["names"])):
                print(f"the {name} suite's baseline:")
                print("FAIL: the unmutated baseline is not green; no control can mean anything")
                mutation_baseline.explain()
                return 1
        for name, suite, path, anchor, replacement in MUTANTS:
            original = path.read_text()
            if original.count(anchor) != 1 or anchor == replacement:
                print(f"INVALID anchor: {name}")
                report["error"] = f"anchor: {name}"
                return 1
            with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
                result = run_tests(suite)
            restored = digest(path) == before[str(path.relative_to(ROOT))]
            killed = bool(restored and result and result.valid and result.failed > 0)
            report["controls"].append({"name": name, "killed": killed, "restored": restored,
                                       "native": result._asdict() if result else None})
            print(f"{name}: {'KILLED' if killed else 'INVALID OR SURVIVED'}"
                  + (f" ({result.failed} of {result.passed + result.failed} tests fail)"
                     if killed else ""), flush=True)
            if not killed:
                return 1
        report["valid"] = True
    finally:
        report["restored"] = all(digest(path) == before[str(path.relative_to(ROOT))]
                                 for path in files)
        report["valid"] = report["valid"] and report["restored"]
        if args.report:
            args.report.write_text(json.dumps(report, indent=2) + "\n")
        killed = sum(control["killed"] for control in report["controls"])
        print(f"{killed} of {len(MUTANTS)} mutants killed; valid={report['valid']}, "
              f"restored={report['restored']}", flush=True)
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    sys.exit(main())
