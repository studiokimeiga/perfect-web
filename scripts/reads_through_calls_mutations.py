#!/usr/bin/env python3
"""Mutation controls for ADR-0118 and ADR-0474: what a declaration reads, it
reads through what it calls and through the views its markup uses.

Each mutant undoes one piece: following a read's own reads, joining a read's
declared label, leaving a command's reads to it, PW5101 reading them,
leaving a secret out, the contract reading the same labels, a view's tag
being a read, and the source a refusal names. The tests in
`reads_through_calls.rs` must then fail.

"A body reads one call deep" is retired (2026-10-07): it dropped what a
body's reads return from `body_label`, whose one reader, the shared-cache
rule, has joined `Reads::observed` since ADR-0128, from the same reads. It
survived its first whole run since, and the join it undid is removed.

Run from the repository root; `just e10-reads-through-calls` records the
output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
GRAPH = ROOT / "compiler/pw-core/src/graph.rs"
CONTRACT = ROOT / "compiler/pw-core/src/contract.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a read's own reads are not followed",
        CHECK,
        "                    returned = returned.join(&me.through(*r));\n",
        "                    returned = returned.join(&me.results.get(r).cloned().unwrap_or_default());\n",
    ),
    (
        "a read's declared label is not joined",
        CHECK,
        "                    declared = declared.join(&me.declared(*r));\n",
        "",
    ),
    (
        "a command's reads are its caller's",
        CHECK,
        "                if decl.kind == DeclKind::Command {\n",
        "                if false {\n",
    ),
    (
        "PW5101 reads declarations only",
        GRAPH,
        "            let read = resources.get(&e.to);\n",
        "            let read: Option<&crate::privacy::Label> = None;\n",
    ),
    (
        "a secret a query uses is its value",
        CHECK,
        # Re-anchored by ADR-0282: what a value holds, its secrets left out
        # but those it answers.
        "        without_secrets(&self.observed(def)).join(&answered)\n",
        "        self.observed(def).join(&answered)\n",
    ),
    (
        "a view a body uses is no read of it",
        CHECK,
        "            .map(|(_, view, _, _)| view),\n",
        "            .filter_map(|_| None),\n",
    ),
    (
        "the view that shows a reader's value is not named",
        CHECK,
        "        .map(|(_, _, tag, _)| format!(\"what `<{tag}>` shows\"))\n",
        "        .and_then(|_| None)\n",
    ),
    (
        "the first view is named, whatever it shows",
        CHECK,
        "        .find(|(_, view, _, _)| !reads.observed(*view).is_public())\n",
        "        .find(|_| true)\n",
    ),
    (
        "a view that shows what a keyword alone labels is not named",
        CHECK,
        "        .find(|(_, view, _, _)| !reads.observed(*view).is_public())\n",
        "        .find(|(_, view, _, _)| !reads.through(*view).is_public())\n",
    ),
    # "the contract reads declared labels only" is retired, equivalent since
    # ADR-0282: the contract's demand joins `Reads::holds`, whose declared
    # fixed point covers every label `labels()` names, so the map it replaced
    # changes no placement. `held_labels_mutations.py`'s "the contract reads
    # the keywords alone" undoes what is left of it, and is killed.
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "reads_through_calls"],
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
