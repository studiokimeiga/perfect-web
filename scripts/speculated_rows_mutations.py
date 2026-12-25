#!/usr/bin/env python3
"""Mutation controls for ADR-0449: a block's list has its rows' members.

Each mutant undoes one part of how a page's module gives a list inside a
region what its rows read through a member, or says that it does not. Each
must fail `compiler/pw-core/tests/speculated_rows.rs`, at an `assert`.

Run from the repository root; `just e14-speculated-rows` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
SPECULATION = ROOT / "compiler/pw-core/src/backend/speculation.rs"
TESTS = ROOT / "compiler/pw-core/tests/speculated_rows.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "a block's list is not given its rows' members",
        SPECULATION,
        "            .filter(|((b, _), given)| b == name && !given.is_empty())\n",
        "            .filter(|((b, _), given)| b == name && given.len() > 99)\n",
    ),
    (
        "a list whose rows read fields alone is made again",
        SPECULATION,
        "            .filter(|((b, _), given)| b == name && !given.is_empty())\n",
        "            .filter(|((b, _), _)| b == name)\n",
    ),
    (
        "a value computed from the item whole is not given",
        SPECULATION,
        "            name.clone()\n        } else {\n",
        "            continue;\n        } else {\n",
    ),
    (
        "a member is given once for each read",
        SPECULATION,
        "        if given.iter().any(|(p, _)| p == rest) {\n",
        "        if false {\n",
    ),
    (
        "two loops over one list are two lists",
        SPECULATION,
        "                    .entry((region.binding.clone(), each.collection.clone()))\n",
        "                    .entry((region.binding.clone(), format!(\"{}{}\", each.collection, \" \".repeat(each.part as usize))))\n",
    ),
    (
        "a loop inside a row is not looked at",
        SPECULATION,
        "            walk(q, around, out);\n",
        "            if around.is_empty() {\n                walk(q, around, out);\n            }\n",
    ),
    (
        "a member no module gives is not refused",
        SPECULATION,
        "member_read_in(cx, &lowered, &each, &mut typed) {\n",
        "member_read_in(cx, &lowered, &each, &mut typed).filter(|_| false) {\n",
    ),
    (
        "a row's field is refused as a member",
        SPECULATION,
        "            inputs.is_some()\n                || ",
        "            inputs.is_none()\n                || ",
    ),
]


def run():
    """(ran, passed, failed): a failure is one at an `assert` of the tests',
    and anything else is no run."""
    command = ["cargo", "test", "--locked", "-p", "pw-core", "--test", "speculated_rows"]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(r.returncode, r.stdout + r.stderr, root=ROOT, sources=[TESTS])
    return result.valid, result.passed, result.failed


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
