#!/usr/bin/env python3
"""Mutation controls for ADR-0085: a call carries what it is given.

Each mutant undoes one piece of how a declared call's label is made: the
join of every argument given to a parameter that states no label, and the
contract a parameter that states one keeps. The plain-value label tests must
then fail.

Run from the repository root; `just e10-labels-through-plain-values` records
the output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LABELS = ROOT / "compiler/pw-core/src/labels.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a declared call carries nothing it is given",
        LABELS,
        # Re-anchored by ADR-0129: an argument carries into the result,
        # less a secret its parameter states.
        "                            l = l.join(&self.label(body, g.value).given_to(&stated));\n",
        "                            let _ = (g, stated);\n",
    ),
    (
        "a pipe joins what it pipes beside its call",
        LABELS,
        "            } if matches!(body.expr(*rhs), Expr::Call { .. }) => self.label(body, *rhs),",
        "            } if false && matches!(body.expr(*rhs), Expr::Call { .. }) => self.label(body, *rhs),",
    ),
    # Retired by ADR-0129: "a parameter that states a label carries its
    # argument too". A stated partition carries by rule now; that a stated
    # secret does not is `value_labels_mutations.py`'s "a key a parameter
    # states comes out".
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "labels_through_plain_values"],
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
