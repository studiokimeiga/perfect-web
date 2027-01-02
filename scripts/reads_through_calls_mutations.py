#!/usr/bin/env python3
"""Mutation controls for ADR-0118 and ADR-0474: what a declaration reads, it
reads through what it calls, and a page through all that shows in it.

Each mutant undoes one piece: following a read's own reads, joining a read's
declared label, leaving a command's reads to it, PW5101 reading them, and
leaving a secret out; and, for a page, reading the views its markup uses and
its layout, a tag naming a view and nothing else, a button's command being no
read, the source that a message names and the label it brings, and a predicate
asked in what the page shows. The tests in `reads_through_calls.rs` must then
fail.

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
HOLDS = ROOT / "compiler/pw-core/src/holds.rs"
RESUME = ROOT / "compiler/pw-core/src/resume.rs"
SIGNALS = ROOT / "compiler/pw-core/src/signals.rs"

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
    # ADR-0474: what a page shows, whatever shows it.
    (
        "a view a body uses is no read of it",
        CHECK,
        "    called.chain(shown.map(|(_, view, _, _)| view)).collect()\n",
        "    called.chain(shown.filter_map(|_| None)).collect()\n",
    ),
    (
        "a tag names whatever has its name first",
        SIGNALS,
        "    match sigs.workspace().resolve_in(unit, Namespace::Ui, tag) {\n",
        "    match { let _ = Namespace::Ui; sigs.workspace().resolve(unit, tag) } {\n",
    ),
    (
        "and what a view renders at its top",
        CHECK,
        "        workspace.resolve_in(unit, crate::resolve::Namespace::Ui, tag)\n    else {\n",
        "        workspace.resolve(unit, tag)\n    else {\n",
    ),
    (
        "and the prop that its handler keeps",
        RESUME,
        "            ws.resolve_in(at, crate::resolve::Namespace::Ui, tag)\n",
        "            ws.resolve(at, tag)\n",
    ),
    (
        "a page does not read its layout",
        CHECK,
        "                read.extend(crate::layouts::of(hirs, sigs.workspace(), unit, decl));\n",
        "",
    ),
    (
        "a command that a button sends is a read",
        CHECK,
        "            read.retain(|r| !me.commands.contains(r));\n",
        "            read.retain(|_| true);\n",
    ),
    (
        "a command's keyword labels the page with its button",
        CHECK,
        "            .filter(|(d, l)| !l.is_public() && !self.commands.contains(d))\n",
        "            .filter(|(_, l)| !l.is_public())\n",
    ),
    (
        "a secret that a query uses is shown by its page",
        CHECK,
        "            true => self.holds(def),\n",
        "            true => self.observed(def),\n",
    ),
    (
        "PW5004 asks it of all that is observed, and leaves a secret's page to PW5001",
        CHECK,
        "        declaration_label(hir, declared_labels, inference, at, decl).join(&reads.cached(def));\n",
        "        declaration_label(hir, declared_labels, inference, at, decl).join(&reads.observed(def));\n",
    ),
    (
        "what a materialization's body makes is public",
        CHECK,
        "            | DeclKind::Resource\n            | DeclKind::Materialize\n    )\n}\n",
        "            | DeclKind::Resource\n    )\n}\n",
    ),
    (
        "a command that a button sends is named",
        CHECK,
        "    for (_, called, read) in named.filter(|(_, _, r)| !reads.commands.contains(r)) {\n",
        "    for (_, called, read) in named {\n",
    ),
    (
        "a member function read as a member is no call",
        CHECK,
        "                    if !sig.is_field() {\n                        out.push((id, name.clone(), sig.definition));\n",
        "                    if !sig.is_field() && called.contains(&id) {\n"
        "                        out.push((id, name.clone(), sig.definition));\n",
    ),
    (
        "what a field holds is taken for the function of its name",
        CHECK,
        "                        out.push((id, name.clone(), sig.definition));\n                    }\n",
        "                        out.push((id, name.clone(), sig.definition));\n"
        "                    } else if let Some(def) = inference.called_from(at, name) {\n"
        "                        out.push((id, name.clone(), def));\n                    }\n",
    ),
    (
        "a query is named for the secret that it uses",
        CHECK,
        "            true => self.answers(read),\n",
        "            true => self.observed(read),\n",
    ),
    (
        "a secret that a view shows is the view's alone",
        CHECK,
        "                if self.markup.contains(r) && seen.insert(*r) {\n",
        "                if false && seen.insert(*r) {\n",
    ),
    (
        "a message names the first source, whatever it brings",
        CHECK,
        "            .find(|s| !s.label.safe_in_shared_cache());\n",
        "            .next();\n",
    ),
    (
        "and says that it brings all that the page holds",
        CHECK,
        "        let source = from.as_ref().map_or(label, |s| &s.label);\n",
        "        let source = label;\n",
    ),
    (
        "PW5002 names the first source, whatever it brings",
        CHECK,
        "        let name = bring.iter().find(brings).map(|s| s.name.as_str());\n",
        "        let _ = brings;\n        let name = bring.first().map(|s| s.name.as_str());\n",
    ),
    (
        "PW5002 names a source once for each label it brings",
        CHECK,
        "        match from.iter_mut().find(|(n, _)| *n == name) {\n",
        "        match from.iter_mut().find(|(n, _)| *n == name && false) {\n",
    ),
    (
        "a layout is not named",
        CHECK,
        "    out.extend(layout.map(|(l, name)| HeldFrom {\n",
        "    out.extend(layout.filter(|_| false).map(|(l, name)| HeldFrom {\n",
    ),
    (
        "a view is not named",
        CHECK,
        "    for (_, view, tag, _) in crate::signals::composed(sigs, at, body) {\n        out.push(source(",
        "    for (_, view, tag, _) in crate::signals::composed(sigs, at, body).into_iter().take(0) {\n        out.push(source(",
    ),
    (
        "a view that shows what a keyword alone labels brings nothing",
        CHECK,
        "        out.push(source(format!(\"what `<{tag}>` shows\"), reads.holds(view)));\n",
        "        out.push(source(format!(\"what `<{tag}>` shows\"), reads.through(view)));\n",
    ),
    (
        "a call in the markup is named by the binding before it",
        CHECK,
        "            .filter(|(b, _)| b.start <= at.start && at.end <= b.end)\n",
        "            .filter(|(b, _)| b.start <= at.start)\n",
    ),
    (
        "a predicate is asked in the page's own markup alone",
        HOLDS,
        "        next.extend(views(shown).into_iter().map(|(_, view, tag, _)| {\n",
        "        next.extend(views(shown).into_iter().take(0).map(|(_, view, tag, _)| {\n",
    ),
    (
        "and not in its layout",
        HOLDS,
        "    next.extend(layout.map(|l| {\n",
        "    next.extend(layout.filter(|_| false).map(|l| {\n",
    ),
    (
        "a predicate a view asks is said to be the page's",
        HOLDS,
        "                true => format!(\" in `<{tag}>`\"),\n",
        "                true => String::new(),\n",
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
