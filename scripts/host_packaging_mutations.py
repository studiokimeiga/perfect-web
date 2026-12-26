#!/usr/bin/env python3
"""ADR-0447: what a production host does for the machine it is put on.

Each control undoes one rule. It works out what its data needs before it
listens: it asks its data layer, which for kiokun.com's makes the search index;
where that cannot be done, it does not start, and says why; and what one that
was ended half way left is cleared. And an answer that is said as it comes says
so to the proxy, which takes any other whole.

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
KIOKUN = SERVER / "src/kiokun.rs"
SEARCH = SERVER / "src/kiokun/search.rs"

PROCESS_NAMES = ["a_dictionary_is_ready_before_it_listens",
                 "a_deployment_told_to_stop_finishes_what_it_is_answering"]
DOCUMENT_NAMES = ["tests::a_streamed_region_follows_its_document_in_the_same_response"]
SUITES = {
    "document": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server",
                    "--bin", "pw-dev-server", "--", *DOCUMENT_NAMES,
                    "--exact", "--test-threads=1", "--format=pretty"],
        "names": DOCUMENT_NAMES,
        "sources": [MAIN],
    },
    "process": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server",
                    "--test", "production", "--", *PROCESS_NAMES,
                    "--exact", "--test-threads=1", "--format=pretty"],
        "names": PROCESS_NAMES,
        "sources": [SERVER / "tests/production.rs"],
    },
}

# (what, suite, file, anchor, replacement)
MUTANTS = [
    ("it listens first", "process", MAIN,
     "    if !deployment.development\n        && let Err(e) = server.data.prepare()\n",
     "    if deployment.development\n        && let Err(e) = server.data.prepare()\n"),
    ("the index is not among it", "process", KIOKUN,
     "        self.search.index()?;\n        self.search.aliases()?;\n",
     "        self.search.aliases()?;\n"),
    ("one that cannot be made is passed over", "process", KIOKUN,
     "        self.search.index()?;\n        self.search.aliases()?;\n",
     "        let _ = self.search.index();\n        self.search.aliases()?;\n"),
    ("what was left half made stays", "process", KIOKUN,
     "        search::clear_abandoned(&search_cache());\n", ""),
    ("an index that is whole is cleared too", "process", SEARCH,
     "starts_with(BUILDING)", "starts_with(\"kiokun-search-\")"),
    ("a page's stream does not say that it is one", "process", MAIN,
     "{PRIVATE}{cookie}{AS_IT_IS_SAID}connection: close", "{PRIVATE}{cookie}connection: close"),
    ("a document's parts do not say that they follow", "document", MAIN,
     "{build}{delivery}{policy}{AS_IT_IS_SAID}connection: close",
     "{build}{delivery}{policy}connection: close"),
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
    report = {"scope": "a host is ready before it listens (ADR-0447)",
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
