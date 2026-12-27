#!/usr/bin/env python3
"""ADR-0446: a host takes what it can hold, and ends when it is told.

Each control undoes one rule:
- of what it takes (`spikes/own-renderer/server/src/connections.rs`): how many
  connections, the last place given once, one past them told so; what
  subscriptions leave to everything else, and what kept connections do; the
  number a deployment says, and the files it needs, asked for at start;
- of a reader who takes nothing: a write that waits for them no longer than it
  may;
- of its end: told, it takes no more, lets go of what waits, a kept connection,
  a stream, a long poll and a scheduled run, and finishes what it is answering,
  for no longer than it says; told twice, it ends;
- of its log: a line for each request, of what the program declares and never
  what was asked; those that come with every page only where they fail; and a
  panic's place without its words.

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
TAKES = SERVER / "src/connections.rs"
HOST = SERVER / "src/production.rs"

UNIT_NAMES = [f"tests::host_stays_up::{name}" for name in (
    "a_host_takes_as_many_as_it_says",
    "a_host_that_stops_begins_no_scheduled_run",
    "a_host_that_stops_wakes_what_waits",
    "a_host_waits_for_what_it_is_answering",
    "a_panic_says_where_it_was_and_not_what_it_said",
    "an_answer_nobody_takes_ends",
    "how_many_it_takes_is_a_number_a_process_can_hold",
    "kept_connections_leave_room_for_a_press",
    "subscriptions_leave_room_for_a_press",
)]
PROCESS_NAMES = [
    "a_deployment_asks_for_the_files_its_connections_need",
    "a_deployment_says_what_it_answered_and_not_to_whom",
    "a_deployment_takes_as_many_connections_as_it_says",
    "a_deployment_that_must_not_start_says_every_reason_and_ends",
    "a_deployment_told_to_stop_ends",
    "a_deployment_told_to_stop_finishes_what_it_is_answering",
    "a_deployment_told_twice_ends_at_once",
    "a_deployment_whose_log_nothing_takes_goes_on",
]
TEST = ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server"]
EXACT = ["--exact", "--test-threads=1", "--format=pretty"]
SUITES = {
    "unit": {
        "command": [*TEST, "--bin", "pw-dev-server", "--", *UNIT_NAMES, *EXACT],
        "names": UNIT_NAMES,
        "sources": [SERVER / "src/tests/host_stays_up.rs"],
    },
    "process": {
        "command": [*TEST, "--test", "production", "--", *PROCESS_NAMES, *EXACT],
        "names": PROCESS_NAMES,
        "sources": [SERVER / "tests/production.rs"],
    },
}

# (what, suite, file, anchor, replacement)
MUTANTS = [
    # --- what it takes ------------------------------------------------------
    ("one more is taken than it says", "unit", TAKES,
     "        if count.open >= self.at_most {\n", "        if count.open > self.at_most {\n"),
    ("a place is not given back", "unit", TAKES,
     "        self.0.count().open -= 1;\n", ""),
    ("nobody hears that one closed", "unit", TAKES,
     "        self.0.closed.notify_all();\n", ""),
    ("how many were turned away is said for each", "unit", TAKES,
     "count.turned_away == 0 || count.said.is_some_and(lately)", "count.turned_away == 0"),
    ("those turned away are not counted", "unit", TAKES,
     "            count.turned_away += 1;\n", ""),
    ("a subscription leaves no room", "unit", TAKES,
     "self.at_most - self.at_most / 4", "self.at_most"),
    ("a subscription's place is not given back", "unit", TAKES,
     "        self.0.count().held -= 1;\n", ""),
    ("kept connections leave no room", "unit", TAKES,
     "at_most.min(self.at_most / 8)", "at_most"),
    ("kept connections and subscriptions are all it takes", "unit", TAKES,
     "at_most.min(self.at_most / 8)", "at_most.min(self.at_most / 4)"),
    ("kept connections are as many as an eighth of what it takes", "unit", TAKES,
     "at_most.min(self.at_most / 8)", "(self.at_most / 8)"),
    ("a deployment may take none", "unit", TAKES,
     "(4..=65_536)", "(0..=65_536)"),
    ("a deployment may take any number", "unit", TAKES,
     "(4..=65_536)", "(4..=usize::MAX)"),
    ("what it says it takes is not what it takes", "process", MAIN,
     "                s.connections = Arc::new(connections::Connections::new(connections));\n", ""),
    ("one past the most is told nothing", "process", TAKES,
     "    let _ = stream.write_all(BUSY.as_bytes());\n", "    let _ = BUSY;\n"),
    ("a subscription past its share is held", "process", MAIN,
     "    let Some(_held) = server.connections.hold() else {\n",
     "    let _held = server.connections.hold();\n    if false {\n"),
    ("that it is full is not said", "process", MAIN,
     "        if let Some(some) = server.connections.turned_away() {\n",
     "        if let Some(some) = server.connections.turned_away().filter(|_| false) {\n"),
    ("the files it needs are not asked for", "process", MAIN,
     "            Ok(at_most) => connections::allow_files_for(*at_most).err(),\n",
     "            Ok(_) => None,\n"),
    ("the files it needs are not taken", "process", TAKES,
     "limit.rlim_max >= needed && libc::setrlimit(libc::RLIMIT_NOFILE, &limit) == 0",
     "limit.rlim_max >= needed"),
    # --- a reader who takes nothing -----------------------------------------
    ("a write waits for ever", "unit", MAIN,
     "    let _ = stream.set_write_timeout(Some(server.write_at_most));\n", ""),
    # --- its end ------------------------------------------------------------
    ("it is not told to stop", "process", MAIN,
     "    if server.production {\n        let told = server.clone();\n",
     "    if server.production && false {\n        let told = server.clone();\n"),
    ("it does not wait for what it is answering", "process", MAIN,
     "closed_within(connections::STOP_WITHIN)", "closed_within(std::time::Duration::ZERO)"),
    ("it waits for ever", "process", TAKES,
     "Duration = Duration::from_secs(8);", "Duration = Duration::from_secs(800);"),
    ("a kept connection is waited for", "process", MAIN,
     "            let _ = conn.shutdown(std::net::Shutdown::Read);\n", "            let _ = conn;\n"),
    ("a stream is waited for", "process", MAIN,
     "server.cut_off(session, opened) || server.connections.is_stopping()",
     "server.cut_off(session, opened)"),
    ("a long poll is waited for", "process", MAIN,
     "            if server.connections.is_stopping() {\n                break;\n            }\n", ""),
    ("those that wait are not woken", "unit", MAIN,
     '        drop(self.pending.lock().expect("pending"));\n        self.pending.wake();\n        connections::wake(port);\n',
     "        connections::wake(port);\n"),
    ("it goes on taking them", "process", MAIN,
     "        connections::wake(port);\n        // Last", "        let _ = port;\n        // Last"),
    ("what it answers as it ends is kept", "process", MAIN,
     "        && !server.connections.is_stopping()\n        && !server.dropping",
     "        && !server.dropping"),
    ("a scheduled run is begun as it ends", "unit", MAIN,
     "            || !self.connections.is_stopping(),\n", "            || true,\n"),
    ("told twice, it goes on", "process", TAKES,
     "libc::SA_RESTART | libc::SA_RESETHAND", "libc::SA_RESTART"),
    ("an interrupt is not heard", "process", TAKES,
     "[libc::SIGTERM, libc::SIGINT]", "[libc::SIGTERM]"),
    ("how many it cut off is not said", "process", MAIN,
     "        0 => production::say(\"stopped\"),\n", "        _ if true => production::say(\"stopped\"),\n"),
    # --- its log ------------------------------------------------------------
    ("a page's address is in the log", "process", HOST,
     "page.or(upload).unwrap_or(route)", "page.and(upload).unwrap_or(route)"),
    ("an address it does not have is in the log", "process", HOST,
     '    ("a route it does not have", false)\n', "    (route, false)\n"),
    ("a module's name is in the log", "process", HOST,
     "        return (under, true);\n", "        let _ = under;\n        return (route, true);\n"),
    ("a method is in the log as it was sent", "process", HOST,
     "let method = known.into_iter().find(|known| *known == method);\n",
     "let method = known.first().map(|_| method);\n"),
    ("what comes with every page is in the log", "process", HOST,
     "        if self.is_quiet && status < 400 {\n", "        if false {\n"),
    ("a module that is not there is not in the log", "process", HOST,
     "self.is_quiet && status < 400", "self.is_quiet"),
    ("a request that could not be read is not in the log", "process", MAIN,
     "            let _said = production::answering(server, &stream, None);\n", ""),
    ("a status is the one before's", "process", MAIN,
     "        self.keeping\n            .status\n            .store(0, std::sync::atomic::Ordering::SeqCst);\n", ""),
    ("a line of the log that nothing takes ends the host", "process", HOST,
     "    let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());\n",
     "    eprint!(\"{line}\");\n"),
    ("a number of connections that is none is not said with the rest", "process", MAIN,
     "            Err(why) => Some(why.clone()),\n", "            Err(_) => None,\n"),
    ("a panic says its words", "unit", HOST,
     "    std::panic::set_hook(Box::new(|panic| {\n",
     "    std::panic::set_hook(Box::new(|panic| {\n        eprintln!(\"{panic}\");\n"),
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
    report = {"scope": "a host takes what it can hold, and ends when it is told (ADR-0446)",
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
