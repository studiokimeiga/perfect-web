#!/usr/bin/env python3
"""ADR-0454: an operator's command is asked for on the host's own machine.

Each control undoes one rule. The compiler holds such a command to do nothing
that is a reader's, and lets it alone act for a reader it names; the engine runs
it as the operator, and nothing else so; the host takes an asking at a socket
that its own user alone may come to, runs each once under its name, and says of
it neither its arguments nor its name.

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
INVOKED = ROOT / "compiler/pw-core/src/invoked.rs"
RULE_TESTS = ROOT / "compiler/pw-core/tests/invoked_by.rs"
ENGINE = ROOT / "runtime/pw-host/src/lib.rs"
OWNERS = ROOT / "runtime/pw-host/src/engine/table_owners.rs"
OPERATOR = SERVER / "src/operator.rs"
MAIN = SERVER / "src/main.rs"
HOST_TESTS = SERVER / "src/tests/operators.rs"
OPERATE = SERVER / "src/bin/pleris-operate.rs"
PROCESS_TESTS = SERVER / "tests/production.rs"


def native(package, target, names):
    return ["cargo", "test", "--quiet", "--locked", "-p", package, *target, "--", *names,
            "--exact", "--test-threads=4", "--format=pretty"]


RULE = [
    "an_operators_command_is_held_as_any_the_platform_invokes",
    "pw6406_an_operators_command_does_nothing_that_is_a_readers",
    "pw6407_holds_a_pages_handler_and_another_modules_function",
    "pw6407_only_an_operators_command_acts_for_a_reader_it_names",
]
GATE = [
    "engine::identity_role_tests::an_operators_authority_is_confined_to_an_operators_command",
    "engine::table_owners::tests::an_operators_call_is_the_one_of_the_reader_it_names",
]
HOST = [
    "tests::operators::a_socket_is_listened_at_where_its_own_user_alone_may_come",
    "tests::operators::an_asking_whose_record_cannot_be_read_is_not_said_to_have_failed_on_postgresql",
    "tests::operators::an_askings_arguments_are_not_logged",
    "tests::operators::an_open_page_is_told_of_what_an_operator_did",
    "tests::operators::an_operator_is_answered_where_the_host_is_full",
    "tests::operators::an_operators_command_runs_in_no_readers_session",
    "tests::operators::an_operators_commands_are_asked_at_the_hosts_socket_in_memory",
]
PROCESS = [
    "a_deployment_listens_for_its_operator_where_it_says",
    "an_operator_asks_a_host_for_a_command",
    "an_operator_is_told_what_is_not_known",
]
SUITES = {
    "rule": {
        "command": native("pw-core", ["--test", "invoked_by"], RULE),
        "names": RULE,
        "sources": [RULE_TESTS],
    },
    "gate": {
        "command": native("pw-host", ["--features", "engine", "--lib"], GATE),
        "names": GATE,
        "sources": [ENGINE, OWNERS],
    },
    "host": {
        "command": native("pw-dev-server", ["--bin", "pw-dev-server"], HOST),
        "names": HOST,
        "sources": [HOST_TESTS, SERVER / "src/tests/tables.rs"],
    },
    "process": {
        "command": native("pw-dev-server", ["--test", "production"], PROCESS),
        "names": PROCESS,
        "sources": [PROCESS_TESTS],
    },
}

MUTANTS = [
    # 1. what the compiler holds
    ("no command is an operator's", "rule", INVOKED,
     '&["Payments", "Clock", "Identity", "Operator"]', '&["Payments", "Clock", "Identity"]'),
    ("an operator's command reads its reader", "rule", INVOKED,
     '    ("session.read", "reads its reader"),\n', '    ("session.reads", "reads its reader"),\n'),
    ("an operator's command begins a payment", "rule", INVOKED,
     '    ("payments.begin", "begins a payment"),\n', '    ("payments.began", "begins a payment"),\n'),
    ("an operator's command cancels a payment", "rule", INVOKED,
     '    ("payments.cancel", "cancels a payment"),\n', '    ("payments.canceled", "cancels a payment"),\n'),
    ("an operator's command schedules a run", "rule", INVOKED,
     '    ("clock.schedule", "schedules a run"),\n', '    ("clock.scheduled", "schedules a run"),\n'),
    ("what it does is told at its name", "rule", INVOKED,
     "        .find(|s| s.effect.trim() == effect)\n", "        .find(|_| false)\n"),
    ("any command acts for a reader it names", "rule", INVOKED,
     "        decl.kind == DeclKind::Fn\n",
     "        matches!(decl.kind, DeclKind::Fn | DeclKind::Command)\n"),
    ("a query acts for a reader it names", "rule", INVOKED,
     "        decl.kind == DeclKind::Fn\n",
     "        matches!(decl.kind, DeclKind::Fn | DeclKind::Query)\n"),
    ("any command the platform invokes acts for a reader it names", "rule", INVOKED,
     '                .is_some_and(|by| by.value.trim() == "Operator")\n',
     '                .is_some_and(|by| INVOKERS.contains(&by.value.trim()))\n'),
    # 2. whom the engine runs it as
    ("an operator runs anything", "gate", ENGINE,
     "            (false, false) => Ok(()),\n", "            (false, _) => Ok(()),\n"),
    ("an operator's command runs as a reader", "gate", ENGINE,
     "            (true, true) if held => Ok(()),\n",
     "            (true, true) if held => Ok(()),\n            (true, false) => Ok(()),\n"),
    ("a query is an operator's", "gate", ENGINE,
     "            (true, true) if held => Ok(()),\n", "            (true, true) => Ok(()),\n"),
    ("a reader of no name is one", "gate", OWNERS,
     "        && !named.is_empty()\n", ""),
    # 3. where it is asked
    ("another user may come to the socket", "host", OPERATOR,
     " || found.mode() & 0o077 != 0", ""),
    ("the socket is where the host was started", "host", OPERATOR,
     ".filter(|_| at.is_absolute())", ".filter(|_| true)"),
    ("the socket takes a file's place", "host", OPERATOR,
     "if !there.file_type().is_socket() =>", "if false && !there.file_type().is_socket() =>"),
    ("the socket is taken from another host", "host", OPERATOR,
     "    if UnixStream::connect(at).is_ok() {\n", "    if false {\n"),
    ("a socket that was left is in the way", "host", OPERATOR,
     "    let _ = std::fs::remove_file(at);\n", ""),
    ("a deployment starts where another user may come", "process", MAIN,
     "                .and_then(|at| operator::may_listen(at).err()),\n",
     "                .and_then(|_| None::<String>),\n"),
    # 4. how it is run
    ("an operator asks for a reader's command", "host", OPERATOR,
     "        if !self.is_operators(command) {\n", "        if !self.is_command(command) {\n"),
    ("one asked with other arguments is run", "host", OPERATOR,
     "            && first != sent\n", "            && first != sent\n            && false\n"),
    ("one that failed is answered as it was", "host", MAIN,
     " || identity::operating(session) {\n", " {\n"),
    ("it runs in a reader's session", "host", MAIN,
     "                (self.is_operators(component_id) && identity::operating(session))\n",
     "                (self.is_operators(component_id))\n"),
    # 5. what is said of it
    ("its arguments are logged", "host", OPERATOR,
     "            Some(true) => format!(\"the operator's `{command}` committed\"),\n",
     "            Some(true) => format!(\"the operator's `{command}` committed {arguments:?}\"),\n"),
    ("no open page is told", "host", OPERATOR,
     "    server.tell_waiting();\n", ""),
    ("one that panics is the last", "host", OPERATOR,
     "        if std::panic::catch_unwind(answered).is_err() {\n",
     "        answered.0();\n        if false {\n"),
    ("whoever asked waits for every page", "host", OPERATOR,
     "    let _ = (&stream).write_all(said.line().as_bytes());\n",
     "    server.tell_waiting();\n    let _ = (&stream).write_all(said.line().as_bytes());\n"),
    ("a full host turns its operator away", "host", OPERATOR,
     "        Ok(_) if server.connections.is_stopping() => {\n",
     "        Ok(_) if server.connections.enter().is_none() => {\n"),
    ("one longer than may be is read on", "host", OPERATOR,
     "        if line.len() > ASKED_AT_MOST {\n", "        if false {\n"),
    ("one not known to have committed is said to have failed", "host", OPERATOR,
     "                committed: None,\n", "                committed: Some(false),\n"),
    # 6. what asks
    ("one that did not commit ends as one that did", "process", OPERATE,
     "        Some(false) => ExitCode::from(1),\n", "        Some(false) => ExitCode::SUCCESS,\n"),
    ("one that is not known ends as one that did not commit", "process", OPERATE,
     "            ExitCode::from(3)\n", "            ExitCode::from(1)\n"),
    ("one too long is sent", "process", OPERATE,
     "    match line.len() > ASKED_AT_MOST {\n", "    match false {\n"),
    ("the name it is given is not the one it asks under", "process", OPERATE,
     "    let name = name.map_or_else(a_name, Ok)?;\n", "    let name = a_name()?;\n"),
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
    report = {"scope": "an operator's command is asked for on the host's own machine (ADR-0454)",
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
