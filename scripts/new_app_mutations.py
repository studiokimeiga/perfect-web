#!/usr/bin/env python3
"""ADR-0459: `pw new NAME` writes an app to start from.

Each control undoes one rule: it is the app the guide ends with, whole, with the
project file that says so; its build is not kept; its readme names no machine;
nothing that is there is written over; and one that cannot be written whole is
not there.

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
CLI = ROOT / "compiler/pw-cli"
NEW = CLI / "src/new.rs"

NAMES = [
    "a_new_app_checks_and_builds_where_it_is",
    "nothing_that_is_there_is_written_over",
]
PARTS = ["new::tests::what_cannot_be_written_whole_is_not_there"]
SUITES = {
    "command": {
        # The one that serves the app needs `pw-dev-server`: `e14-new-app-served`.
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-cli", "--test", "new",
                    "--", "--format=pretty", "--skip", "served_from_outside"],
        "names": NAMES,
        "sources": [CLI / "tests/new.rs"],
    },
    "parts": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-cli", "--bin", "pw",
                    "--", *PARTS, "--exact", "--format=pretty"],
        "names": PARTS,
        "sources": [NEW],
    },
}

MUTANTS = [
    ("what is there is written beside", "command", NEW,
     "if dir.exists() && std::fs::read_dir(dir).map_err(wrong)?.next().is_some() {",
     "if dir.exists() && std::fs::read_dir(dir).map_err(wrong)?.next().is_none() {"),
    ("what is there is written over", "command", NEW,
     "    if dir.exists() && std::fs::read_dir(dir).map_err(wrong)?.next().is_some() {\n",
     "    if dir.is_file() {\n"),
    ("the app is not the guide's", "command", NEW,
     'include_str!("../../../examples/notes/Notes.pw")', '"module Notes\\n"'),
    ("the project file is left out", "command", NEW,
     "        (FILE, PROJECT),\n", ""),
    ("the build is not ignored", "command", NEW,
     'const IGNORED: &str = "dist/\\n";', 'const IGNORED: &str = "";'),
    ("the readme names the checkout it is from", "command", NEW,
     '&README.replace("{name}", &name)',
     '&README.replace("{name}", &name).replace("at http", env!("CARGO_MANIFEST_DIR"))'),
    ("an app with no name is written here", "command", NEW,
     "[name] if name.is_empty() => {", "[name] if name.len() > 4096 => {"),
    ("a file is left of an app that is not whole", "parts", NEW,
     "            let _ = std::fs::remove_file(file);\n", "            let _ = file;\n"),
    ("a directory is left of an app that is not whole", "parts", NEW,
     "            let _ = std::fs::remove_dir(dir);\n", "            let _ = dir;\n"),
    ("all that is there goes with an app that is not whole", "parts", NEW,
     "    if written.is_err() {\n",
     "    if written.is_err() {\n        let _ = std::fs::remove_dir_all(dir);\n"),
    ("the readme is of the path and not of the name", "command", NEW,
     "let there = dir.canonicalize().ok();", "let there = Some(dir.to_path_buf());"),
    ("two names are one app", "command", NEW,
     "[name] if !name", "[name, ..] if !name"),
    ("a flag is an app's name", "command", NEW,
     "if !name.starts_with('-')", "if !name.is_empty()"),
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
    report = {"scope": "an app to start from (ADR-0459)",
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
