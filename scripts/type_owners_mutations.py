#!/usr/bin/env python3
"""Mutation controls for ADR-0483: what the language declares is no one's.

Each mutant undoes one part of it: which types a query's keyword gives a reader to, and
that what a query answers is that reader's, whatever its type. Each must fail
`compiler/pw-core/tests/boundary_matrix.rs`, at an `assert`.

Run from the repository root. The source is restored after every mutant, whatever
happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
BOUNDARY = ROOT / "compiler/pw-core/src/boundary.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"

SUITES = [
    ("boundary_matrix", ROOT / "compiler/pw-core/tests/boundary_matrix.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- which types are a reader's
    (
        "a text is the reader's whose query answers one",
        BOUNDARY,
        "                        if t.def_id().is_none() {\n",
        "                        if false && t.def_id().is_none() {\n",
    ),
    (
        "no type is any reader's",
        BOUNDARY,
        "                        if t.def_id().is_none() {\n",
        "                        if true || t.def_id().is_none() {\n",
    ),
    (
        "the first type inside an answer is, and none inside that",
        BOUNDARY,
        "                    Self::walk(part, &mut |t| {\n",
        "                    let first = part.args().first().unwrap_or(part);\n"
        "                    [first].into_iter().for_each(|t| {\n",
    ),
    (
        "an answer that is a list's own type alone is",
        BOUNDARY,
        "                    Self::walk(part, &mut |t| {\n",
        "                    [part].into_iter().for_each(|t| {\n",
    ),
    (
        "an error is the reader's whose query fails with it",
        BOUNDARY,
        "result.args().get(..1).unwrap_or_default()",
        "result.args()",
    ),
    # --- whose what a query answers is
    (
        "what a query answers is labelled by its body alone",
        CHECK,
        "            if read && !label_of(decl).is_public() {\n",
        "            if false && read && !label_of(decl).is_public() {\n",
    ),
    (
        "a view is told of a text that no page has given it",
        BOUNDARY,
        "        let mut produced_scope: Option<Label> = None;\n",
        "        let mut produced_scope: Option<Label> = ty\n"
        "            .as_primitive()\n"
        "            .and_then(|_| self.scoped.values().next().cloned());\n",
    ),
]


def run():
    """(ran, passed, failed), up to the first suite that fails: a failure is
    one at an `assert` of the tests', and anything else is no run."""
    passed = 0
    for suite, tests in SUITES:
        command = ["cargo", "test", "--locked", "-p", "pw-core", "--test", suite]
        r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        result = cargo_assertion_results.validate(
            r.returncode, r.stdout + r.stderr, root=ROOT, sources=[tests]
        )
        passed += result.passed
        if not result.valid or result.failed:
            return result.valid, passed, result.failed
    return True, passed, 0


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    ran, passed, failed = run()
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
    if not ran or failed or not passed:
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1

    survivors = 0
    for what, target, anchor, replacement in MUTANTS:
        original = target.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE")
            survivors += 1
            continue
        try:
            target.write_text(original.replace(anchor, replacement, 1))
            ran, passed, failed = run()
        finally:
            target.write_text(original)
        if not ran:
            # Nothing was shown: it did not build, or failed elsewhere.
            verdict = "INVALID"
            survivors += 1
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
