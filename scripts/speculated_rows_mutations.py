#!/usr/bin/env python3
"""Mutation controls for ADR-0449: a block's list has its rows' members.

Each mutant undoes one part of how a page's module gives a value's lists what
their rows read through a member. Each must fail `compiler/pw-core/tests/speculated_rows.rs`, at an `assert`.

Run from the repository root; `just e14-speculated-rows` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
SPECULATION = ROOT / "compiler/pw-core/src/backend/speculation.rs"
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
TESTS = ROOT / "compiler/pw-core/tests/speculated_rows.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "a block is not given its lists' members",
        SPECULATION,
        "            && regions.iter().any(whole)\n",
        "            && regions.iter().any(|r| whole(r) && r.part == u32::MAX)\n",
    ),
    (
        "a value whose rows read fields alone is made again",
        SPECULATION,
        "        if let Some(given) = given.get(name).filter(|g| !g.is_empty())\n",
        "        if let Some(given) = given.get(name)\n",
    ),
    (
        "a page whose lists are drawn row by row is given the value whole",
        SPECULATION,
        "        let whole = |r: &Region| r.binding == *name && r.kind != RegionKind::List;\n",
        "        let whole = |r: &Region| r.binding == *name;\n",
    ),
    (
        "a value computed from the item is not given",
        SPECULATION,
        "                lower::pure_expr_of(cx, unit, decl, e, (name, read), &of, &export, span)\n",
        "                let _ = (name, read, of, e, &export, &span);\n                continue;\n",
    ),
    (
        "a value from a field of the item is computed of the item",
        LOWER,
        "path.split('.').skip(1), &span)",
        "path.split('.').skip(usize::MAX), &span)",
    ),
    (
        "a value from several is looked for in the item",
        SPECULATION,
        "            Some(inputs) => inputs.len() == 1,\n",
        "            Some(_) => true,\n",
    ),
    (
        "a member is given once for each read",
        SPECULATION,
        "        if !computed || given.computed.iter().any(|(p, _)| p == rest) {\n",
        "        if !computed {\n",
    ),
    (
        "a member of what a member computes is the first alone",
        LOWER,
        "f.read_along(it[0], path.split('.'), &span)",
        "f.read_along(it[0], path.split('.').take(1), &span)",
    ),
    (
        "a loop inside a row is not looked at",
        SPECULATION,
        "            for region in p.nested() {\n                walk(region, around, out);\n",
        "            for region in p.nested().into_iter().filter(|_| depth == 0) {\n                walk(region, around, out);\n",
    ),
    (
        "a list inside a row is looked for in the value",
        SPECULATION,
        "                        path.push(\"*\".to_string());\n",
        "",
    ),
    (
        "a part is no loop's but the one right around it",
        SPECULATION,
        "            for &at in around.iter() {\n",
        "            for &at in around.iter().rev().take(1) {\n",
    ),
    (
        "a row at the top of the page has none of its lists' members",
        SPECULATION,
        "            .map(|(name, given)| (json(name), given.js(&format!(\"row[{}]\", json(name)))))\n",
        "            .map(|(name, given)| (json(name), given.js(&format!(\"row[{}]\", json(name)))))\n            .take(0)\n",
    ),
    (
        "a list in a record of the value's is not given its rows' members",
        SPECULATION,
        "            .map(|(name, given)| (json(name), given.js(&format!(\"{of}[{}]\", json(name)))))\n",
        "            .map(|(name, given)| (json(name), given.js(&format!(\"{of}[{}]\", json(name)))))\n            .take(1)\n",
    ),
    (
        "the rows of a list are not known on the way to another",
        SPECULATION,
        "            ty = element(&ty)?;\n            continue;\n",
        "            return None;\n",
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
