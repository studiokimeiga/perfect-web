#!/usr/bin/env python3
"""ADR-0459: `pw check DIR` checks a whole app, which its project file names.

Each control undoes one rule: a directory is an app and files given by name are
not; the standard packages are added; a file named twice is one source; what a
project file names is what is read, and one that is wrong is refused by what is
wrong with it; and a program is held to the schema lock its project names,
unless another is given.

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
MAIN = CLI / "src/main.rs"
PROJECT = CLI / "src/project.rs"
TEST = CLI / "src/test_command.rs"

NAMES = [
    "a_directory_is_checked_as_the_long_command_checks_it",
    "a_file_named_twice_is_checked_once",
    "a_project_file_names_the_sources",
    "a_project_file_that_is_wrong_is_refused_by_what_is_wrong",
    "a_project_is_held_to_the_schema_lock_it_names",
    "what_is_a_tools_is_no_source_and_a_link_is_followed_once",
]
SUITES = {
    "command": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-cli", "--test", "project",
                    "--", "--format=pretty"],
        "names": NAMES,
        "sources": [CLI / "tests/project.rs"],
    },
}

MUTANTS = [
    ("`pw test` is held to no schema lock", "command", TEST,
     "validate_for_cli(sources, released)", "validate_for_cli(sources, None)"),
    ("a directory is no app", "command", MAIN,
     '(cmd == "check" && paths.iter().any(|p| Path::new(p).is_dir()))', "false"),
    ("a file alone is a whole app", "command", MAIN,
     'paths.iter().any(|p| Path::new(p).is_dir())', "!paths.is_empty()"),
    ("the standard packages are not added", "command", PROJECT,
     '    for package in ["pw-std", "pw-platform-web"] {\n',
     '    for package in Vec::<&str>::new() {\n'),
    ("a file named twice is two sources", "command", PROJECT,
     "        .filter(|p| seen.insert(p.clone()))\n",
     "        .filter(|p| {\n            seen.insert(p.clone());\n            true\n        })\n"),
    ("a project file is not read", "command", PROJECT,
     "        if !file.is_file() {\n", "        if true {\n"),
    ("an unknown key is accepted", "command", PROJECT,
     '            .find(|key| !["sources", "schema_lock"].contains(&key.as_str()))\n',
     "            .find(|_| false)\n"),
    ("a project of no sources is accepted", "command", PROJECT,
     "            .filter(|s| !s.is_empty())\n", ""),
    ("a source that is not there is passed by", "command", PROJECT,
     '                return Err(wrong("is not there"));\n', ""),
    ("a source that holds no program is passed by", "command", PROJECT,
     "                if out.len() == before {\n", "                if false {\n"),
    ("a project's schema lock is not read", "command", MAIN,
     "        project_lock = app.schema_lock;\n", "        let _ = app.schema_lock;\n"),
    ("a project's schema lock is held to over the one given", "command", MAIN,
     "release_path.flatten().or(project_lock.as_ref())",
     "project_lock.as_ref().or(release_path.flatten())"),
    ("the first of two schema locks is held to", "command", PROJECT,
     "                if schema_lock.as_ref().is_some_and(|other| *other != lock) {\n",
     "                if false {\n"),
    ("a lock named in two ways is two locks", "command", PROJECT,
     "= project.schema_lock.map(canonical) {", "= project.schema_lock {"),
    ("a source that is no .pw file is taken", "command", PROJECT,
     "            } else if !is_source(source) {\n", "            } else if false {\n"),
    ("what is a tool's is read", "command", PROJECT,
     "        if passed_by(&e.file_name()) {\n", "        if false {\n"),
    ("a link to nothing is a source", "command", PROJECT,
     "} else if p.is_file() && is_source(&p) {", "} else if is_source(&p) {"),
    ("a link to a directory is not followed", "command", PROJECT,
     "            if seen.insert(p.canonicalize()?) {\n",
     "            if !p.is_symlink() && seen.insert(p.canonicalize()?) {\n"),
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
    report = {"scope": "which files are a program (ADR-0459)",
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
