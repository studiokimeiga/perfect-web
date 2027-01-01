#!/usr/bin/env python3
"""Mutation controls for ADR-0091: a listener binds its entry's key.

Each mutant undoes one piece: lowering a listener's arguments in their own
context, relating them to the event, the rule that each is a parameter or
`_`, and the materializer comparing an event's values position by position.
The tests in `listener_keys.rs` and pw-materialize's `listeners.rs` must then
fail.

Run from the repository root; `just e10-listeners` records the output. The
source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
POLICY = ROOT / "compiler/pw-core/src/policy.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
GRAPH = ROOT / "runtime/pw-materialize/src/graph.rs"
MATERIALIZE = ROOT / "runtime/pw-materialize/src/lib.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a listener's argument is a key's",
        LOWER,
        "            Some(crate::policy::Domain::Listener) => crate::hir::ExecutionContext::Listener,",
        "            Some(crate::policy::Domain::Listener) => crate::hir::ExecutionContext::Key,",
    ),
    (
        "a listener names no event",
        POLICY,
        "        Domain::EventRef | Domain::Listener => Some(EVENT),",
        "        Domain::EventRef => Some(EVENT),",
    ),
    (
        "the listener rule does not run",
        CHECK,
        "        per_unit.extend(listener_keys(&u.hir, &u.src));\n",
        "",
    ),
    (
        "any name is a parameter",
        CHECK,
        "                        && (n == \"_\" || decl.params.iter().any(|q| q.name == *n))",
        "                        && (n == \"_\" || true)",
    ),
    (
        "`_` is not any value",
        CHECK,
        "                        && (n == \"_\" || decl.params.iter().any(|q| q.name == *n))",
        "                        && decl.params.iter().any(|q| q.name == *n)",
    ),
    (
        "a listener's argument is resolved as a term",
        NAMES,
        "        if root.context == Cx::Listener\n",
        "        if false && root.context == Cx::Listener\n",
    ),
    (
        "an event's values are read as a set",
        MATERIALIZE,
        "                if !g.reaches(&key.fragment, &c.event.name, &c.event.args, &key.key) {",
        "                if !(g.listeners_for(&c.event.name).contains(&key.fragment) && (c.event.args.is_empty() || c.event.args.iter().all(|a| key.key.contains(a)))) {",
    ),
    (
        "a position `_` binds must match",
        GRAPH,
        "                        None => true,",
        "                        None => false,",
    ),
    (
        "a value matches any part of the key",
        GRAPH,
        "                        Some(j) => key.get(j).is_some_and(|k| k.is_none_or(|k| k == value)),",
        "                        Some(_) => key.contains(&Some(value.as_str())),",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "listener_keys"],
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-materialize", "--test", "listeners"],
]

def run_tests():
    """(built, passed, failed) over every test command."""
    built, passed, failed = True, 0, 0
    for cmd in TESTS:
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        out = r.stdout + r.stderr
        m = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if m is None:
            built = False
            continue
        passed += int(m.group(1))
        failed += int(m.group(2))
    return built, passed, failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    built, passed, failed = run_tests()
    print(f"baseline: {passed} passed, {failed} failed")
    if not built or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = run_tests()
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
