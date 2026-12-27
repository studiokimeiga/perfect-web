#!/usr/bin/env python3
"""ADR-0455: what a test makes one operation meet is the host's, for one session.

Each control undoes one rule of `/bench/fault`: what is planted is met by the
calls of the session that asked, at a table's operation and at the host's own, as
often as was asked; a value kept is read again and not forgotten; what is held is
let go; and what nothing could meet is refused.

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
import os
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server"
FAULTS = SERVER / "src/faults.rs"
MAIN = SERVER / "src/main.rs"
TESTS = SERVER / "src/tests/operation_faults.rs"

NAMES = [
    "tests::operation_faults::a_fault_that_nothing_could_meet_is_refused",
    "tests::operation_faults::a_held_command_holds_its_turn",
    "tests::operation_faults::a_read_fails_for_the_session_that_asked_and_as_often",
    "tests::operation_faults::a_write_that_fails_commits_nothing",
    "tests::operation_faults::an_operation_is_slow_or_held_until_it_is_let_go",
    "tests::operation_faults::an_operation_of_the_hosts_fails_as_a_tables_does",
    "tests::operation_faults::what_is_kept_is_still_there_to_fall_back_to",
]
SUITES = {
    "host": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin",
                    "pw-dev-server", "--", *NAMES, "--exact", "--test-threads=4",
                    "--format=pretty"],
        "names": NAMES,
        "sources": [TESTS, SERVER / "src/tests/tables.rs"],
    },
}

MUTANTS = [
    ("a table's operation is handed as it is", "host", MAIN,
     "                    body: self.faults.met(\n                        session,\n",
     "                    body: self.faults.met(\n                        \"\",\n"),
    ("the host's own operation is handed as it is", "host", MAIN,
     "            met = self.faults.met(session, host.clone());\n",
     "            met = host.clone();\n"),
    ("one that fails once fails for ever", "host", FAULTS,
     "            Some(left) => *left -= 1,\n", "            Some(_) => {}\n"),
    ("a slow one is not slow", "host", FAULTS,
     "std::thread::sleep(wait)", "drop(wait)"),
    ("a held one is not held", "host", FAULTS,
     "gate.wait()", "drop(gate)"),
    ("a held one is not let go", "host", FAULTS,
     "            gate.open();\n", "            drop(gate);\n"),
    ("a kept value is not read again", "host", FAULTS,
     "            server.queries.expire(component);\n", "            let _ = component;\n"),
    ("a kept value is forgotten", "host", FAULTS,
     "server.queries.expire(component)", "server.queries.invalidate(component)"),
    ("what no component calls is planted", "host", FAULTS,
     "    if importing.is_empty() {\n", "    if false {\n"),
    ("what a predicate alone calls is planted", "host", FAULTS,
     "        .filter(|c| c.exports.iter().all(|e| e.kind != \"predicate\"))\n", ""),
    ("one that is met no times is planted", "host", FAULTS,
     "            Ok(0) | Err(_) =>", "            Err(_) =>"),
    ("a delay has no end", "host", FAULTS,
     "            if ms > LONGEST_MS {\n", "            if false {\n"),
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
    if not os.environ.get("PW_TABLES_DATABASE_URL"):
        print("REFUSED: PW_TABLES_DATABASE_URL names no database, and one of the tests asks it")
        return 1
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "what a test makes one operation meet (ADR-0455)",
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
