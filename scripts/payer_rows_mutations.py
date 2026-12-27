#!/usr/bin/env python3
"""ADR-0451: what a payment settles is written as the reader who began it, and
an account names its handle.

Each control undoes one rule. The command a payment's outcome invokes runs as
the reader who began it, and no one else; a table it writes says who may write
its rows, as one a reader's own command writes does, wherever the payment was
begun; and an account's handle is the one its provider gave, in a reader's own
call and in what the platform runs on their behalf.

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
IDENTITY = SERVER / "src/identity.rs"
NOTES = SERVER / "src/notifications.rs"
MAIN = SERVER / "src/main.rs"
TABLES = ROOT / "compiler/pw-core/src/tables.rs"
OWNERS = ROOT / "compiler/pw-core/tests/table_owners.rs"


def native(package, target, names):
    return ["cargo", "test", "--quiet", "--locked", "-p", package, *target, "--", *names,
            "--exact", "--test-threads=4", "--format=pretty"]


RULE = [
    "pw6920_a_table_a_command_the_clock_runs_for_a_reader_writes_says_who_may_write",
    "pw6920_a_table_a_command_writes_for_a_payer_says_who_may_write",
    "pw6920_a_table_written_as_a_reader_signs_in_says_who_may_write",
]
HOST = [
    "notifications::tests::a_stand_in_answers_its_readers_account_and_never_one_of_its_own",
    "notifications::tests::the_account_operation_answers_the_readers_account_for_their_handle_alone",
    "tests::owned_payer::a_payments_command_writes_its_payers_owned_rows_after_sign_out_in_memory",
    "tests::sign_in::an_account_with_no_name_is_not_shown_by_its_providers_sub",
]
SUITES = {
    "rule": {
        "command": native("pw-core", ["--test", "table_owners"], RULE),
        "names": RULE,
        "sources": [OWNERS],
    },
    "host": {
        "command": native("pw-dev-server", ["--bin", "pw-dev-server"], HOST),
        "names": HOST,
        "sources": [SERVER / "src/tests/owned_payer.rs", SERVER / "src/tests/store_payments.rs",
                    SERVER / "src/tests/tables.rs", SERVER / "src/tests/sign_in.rs", NOTES],
    },
}

MUTANTS = [
    # 1. whose writes they are, as the compiler reads them
    ("a payment's command writes for no reader", "rule", TABLES,
     '    let begins = |effect: &str| effect.trim() == "payments.begin";\n',
     '    let begins = |effect: &str| effect.trim() == "payments.begun";\n'),
    ("a payment no command begins is a reader's", "rule", TABLES,
     "    if inference\n        .effective_effects(unit, hir, id)\n        .iter()\n"
     "        .any(|e| begins(e))\n    {\n",
     "    {\n"),
    ("one begun by what the clock runs is no one's", "rule", TABLES,
     "                        on_its_behalf(hirs, ws, inference, &settling, def.unit, turn)\n",
     "                        on_its_behalf(hirs, ws, inference, &[], def.unit, turn)\n"),
    ("what a payment settles is told as a schedule", "rule", TABLES,
     "                .map(|def| (*def, at.clone(), OnBehalf::Payment)),\n",
     "                .map(|def| (*def, at.clone(), OnBehalf::Schedule)),\n"),
    ("another invoker's command answers a payment", "rule", TABLES,
     '        .remove("Payments")\n', '        .remove("Clock")\n'),
    ("a payment is told at the command's name", "rule", TABLES,
     "            .find(|s| begins(&s.effect))\n", "            .find(|_| false)\n"),
    ("what a payment's command schedules is no one's", "rule", TABLES,
     "    let mut out: Vec<(DefId, Span, OnBehalf)> = scheduled_by(hirs, ws, unit, decl)\n"
     "        .into_iter()\n",
     "    let mut out: Vec<(DefId, Span, OnBehalf)> = scheduled_by(hirs, ws, unit, decl)\n"
     "        .into_iter()\n"
     '        .filter(|_| decl.policy("invoked_by").is_none_or(|by| by.value.trim() != "Payments"))\n'),
    ("a way of more than two commands is not followed", "rule", TABLES,
     "                            .into_iter()\n                            .map(|(d, ..)| d),\n",
     "                            .into_iter()\n                            .filter(|_| seen.len() < 2)\n"
     "                            .map(|(d, ..)| d),\n"),
    ("the first on the way is told as the one that writes", "rule", TABLES,
     "                        behalf: Some((how, name(first), writer)),\n",
     "                        behalf: Some((how, name(first), name(first))),\n"),
    ("what runs as a reader signs in is no reader's", "rule", TABLES,
     '                Some(by) if by.value.trim() == "Identity" => true,\n', ""),
    ("one who signs in is told as one who asks", "rule", TABLES,
     '        true => "runs for any reader who signs in",\n',
     '        true => "runs for any reader\'s request",\n'),
    # 2. whom the host runs it as
    ("a payment is settled as no one", "host", MAIN,
     '            &format!("payment-{}", settled.intent),\n            &settled.owner,\n',
     '            &format!("payment-{}", settled.intent),\n            "no-one",\n'),
    ("a payment is begun for its session", "host", MAIN,
     "                    let reader = self.identity.principals().user_of(session);\n"
     "                    host.extend(payments::operations(\n",
     "                    let reader = identity::session_handle(session);\n"
     "                    host.extend(payments::operations(\n"),
    # 3. the account's handle
    ("an account's handle is its id", "host", NOTES,
     '            ("handle".into(), Val::String(account.handle)),\n',
     '            ("handle".into(), Val::String(principals.user_of(session))),\n'),
    ("an account is kept without its handle", "host", IDENTITY,
     "            .insert(principal.user.clone(), principal.clone());\n",
     "            .insert(principal.user.clone(), Principal { handle: String::new(), "
     "..principal.clone() });\n"),
    ("an address is a handle, and a name", "host", IDENTITY,
     "name.filter(|name| !is_an_address(name));", "name.filter(|name| !name.trim().is_empty());"),
    ("an address is a name", "host", IDENTITY,
     "            name: said(claims.name).unwrap_or_else(|| handle.clone()),\n",
     "            name: claims.name.filter(|name| !name.trim().is_empty())"
     ".unwrap_or_else(|| handle.clone()),\n"),
    ("a telephone number is a handle", "host", IDENTITY,
     "        || !name.chars().any(char::is_alphabetic)\n",
     "        || name.trim().is_empty()\n"),
    ("one with a word beside it is a handle", "host", IDENTITY,
     "        || name.starts_with(['+', '\\u{ff0b}'])\n", ""),
    ("a reader's behalf is answered no account", "host", NOTES,
     "        return recorded;\n", "        return None;\n"),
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
    report = {"scope": "what a payment settles is its payer's, and an account names its handle (ADR-0451)",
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
