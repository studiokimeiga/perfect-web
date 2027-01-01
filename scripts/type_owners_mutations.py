#!/usr/bin/env python3
"""Mutation controls for ADR-0483: what the language declares is no one's.

Each mutant undoes one part of it: which types a declaration's keyword gives a reader to,
that what it answers is that reader's, whatever its type, and that its contract says so.
Each must fail one of the suites below, at an `assert`.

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
BINDING = ROOT / "compiler/pw-core/src/binding.rs"
CONTRACT = ROOT / "compiler/pw-core/src/contract.rs"
DEVICE = ROOT / "compiler/pw-core/src/device_store.rs"

SUITES = [
    (["--test", "boundary_matrix"], ROOT / "compiler/pw-core/tests/boundary_matrix.rs"),
    (["--lib", "binding::"], BINDING),
    (["--test", "component_contract"], ROOT / "compiler/pw-core/tests/component_contract.rs"),
    (["--test", "device_store"], ROOT / "compiler/pw-core/tests/device_store.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- which types are a reader's
    (
        "a text is the reader's whose query answers one",
        BOUNDARY,
        "                    if t.def_id().is_none() {\n",
        "                    if false && t.def_id().is_none() {\n",
    ),
    (
        "no type is any reader's",
        BOUNDARY,
        "                    if t.def_id().is_none() {\n",
        "                    if true || t.def_id().is_none() {\n",
    ),
    (
        "an answer that is a list's own type alone is, and none inside it",
        BOUNDARY,
        "                Self::walk_answer(result, &mut |t| {\n                    // **A type",
        "                [result].into_iter().for_each(|t| {\n                    // **A type",
    ),
    (
        "an error is the reader's whose query fails with it",
        BOUNDARY,
        "            Some(Builtin::Result) => answer.args().get(..1).unwrap_or_default(),\n",
        "",
    ),
    (
        "an error inside an answer is the reader's",
        BOUNDARY,
        "            Self::walk_answer(part, f);\n",
        "            Self::walk(part, f);\n",
    ),
    # --- and which are not, since everyone's query answers them too
    (
        "a type everyone's query answers too is a reader's",
        BOUNDARY,
        "        f.scoped.retain(|ty, _| !everyones.contains(ty));\n",
        "",
    ),
    (
        "any query says that what it answers is everyone's",
        BOUNDARY,
        '.is_some_and(|(v, _)| v == "shared")',
        '.is_none_or(|(v, _)| v == "shared")',
    ),
    (
        "one kept for its reader says so too",
        BOUNDARY,
        '.is_some_and(|(v, _)| v == "shared")',
        ".is_some()",
    ),
    (
        "an error that is kept for everyone is a reader's",
        BOUNDARY,
        "                        Self::walk(result, &mut |t| {\n",
        "                        Self::walk_answer(result, &mut |t| {\n",
    ),
    (
        "a type in a record's field is not the record's",
        BOUNDARY,
        "        let fields = decl.record.iter().flatten().map(|(_, t)| t);\n",
        "        let fields = decl.record.iter().take(0).flatten().map(|(_, t)| t);\n",
    ),
    (
        "a type in a case is not the choice's",
        BOUNDARY,
        "        let cases = decl.variants.iter().flatten().flat_map(|(_, t)| t);\n",
        "        let cases = decl.variants.iter().take(0).flatten().flat_map(|(_, t)| t);\n",
    ),
    # --- whose what a declaration answers is
    (
        "what a declaration answers is labelled by its body alone",
        CHECK,
        "            if !reader.is_public() {\n",
        "            if false && !reader.is_public() {\n",
    ),
    (
        "a query's answer alone is labelled",
        CHECK,
        "            if !reader.is_public() {\n",
        "            if decl.kind == DeclKind::Query && !reader.is_public() {\n",
    ),
    (
        "a query's and a subscription's are",
        CHECK,
        "            if !reader.is_public() {\n",
        "            if matches!(decl.kind, DeclKind::Query | DeclKind::Subscription)\n"
        "                && !reader.is_public()\n            {\n",
    ),
    (
        "the answer of one that a host answers is not",
        CHECK,
        "            if !reader.is_public() {\n",
        "            if decl.body.is_some() && !reader.is_public() {\n",
    ),
    # --- and what a contract says of it
    (
        "a contract asks the types alone",
        BINDING,
        '        let label = match position == "result" {\n',
        '        let label = match false && position == "result" {\n',
    ),
    (
        "what it fails with is the reader's too",
        BINDING,
        '        let label = match position == "result" {\n',
        '        let label = match position == "result" || position == "error" {\n',
    ),
    (
        "what a page computes is no one's",
        CONTRACT,
        "                pages_hold.insert(def, demand.label.clone());\n",
        "",
    ),
    (
        "what nothing calls makes no one's value",
        CHECK,
        "            false => self.reads.answers(def),\n",
        "            false => Label::public(),\n",
    ),
    # --- and that a view keeps none of it
    (
        "a view that keeps what it is given is told nothing",
        DEVICE,
        "        kept_by_a_view(hirs, sigs, &kept, summaries, &own, props, &mut out);\n",
        "",
    ),
    (
        "one that a view between gives it to is not asked",
        DEVICE,
        "        keeps(hirs, sigs, kept, summaries, given, asked)\n",
        "        keeps(hirs, sigs, kept, summaries, given, asked).filter(|_| false)\n",
    ),
    (
        "a view keeps its first prop, whichever it keeps",
        DEVICE,
        "    let i = decl.params.iter().position(|p| p.name == prop)?;\n",
        "    let i = decl.params.iter().position(|_| true)?;\n",
    ),
    (
        "what a view keeps of its own is its prop's",
        DEVICE,
        "    let is_given = |e: ExprId| foreign(&given.label(body, e)) != foreign(&alone.label(body, e));\n",
        "    let is_given = |e: ExprId| foreign(&given.label(body, e)) != foreign(&alone.label(body, e)) || !foreign(&alone.label(body, e)).is_empty();\n",
    ),
]


def run():
    """(ran, passed, failed), up to the first suite that fails: a failure is
    one at an `assert` of the tests', and anything else is no run."""
    passed = 0
    for suite, tests in SUITES:
        command = ["cargo", "test", "--locked", "-p", "pw-core", *suite]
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
