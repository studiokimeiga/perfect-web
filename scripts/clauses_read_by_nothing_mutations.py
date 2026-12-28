#!/usr/bin/env python3
"""Mutation controls for ADR-0480: a clause that nothing reads is told, and a page's
`privacy` is kept.

Each mutant undoes one part of it: which block a clause is said to stand in, which
clauses a statement's block reads, that a line told so is told once, that a page is a
scope, and whose what a page holds is. Each must fail
`compiler/pw-core/tests/clauses_read_by_nothing.rs`, at an `assert`.

Run from the repository root. The source is restored after every mutant, whatever
happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
POLICY = ROOT / "compiler/pw-core/src/policy.rs"
SCOPE = ROOT / "compiler/pw-core/src/scope.rs"

SUITES = [
    (
        "clauses_read_by_nothing",
        ROOT / "compiler/pw-core/tests/clauses_read_by_nothing.rs",
    ),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- the block a clause stands in
    (
        "a `view { .. }` is a block that no word opens",
        NAMES,
        "                    self.opens = section.then(|| head.clone());\n",
        "",
    ),
    (
        "a statement's block is one too",
        NAMES,
        "                    self.opens = Some(keyword);\n",
        "                    let _ = keyword;\n",
    ),
    (
        "a clause's block is one too",
        NAMES,
        "        self.opens = is_a_block.then(|| word.to_string());\n",
        "        let _ = (is_a_block, word);\n",
    ),
    (
        "`release(h) { .. }` in a block is no clause",
        NAMES,
        "                    let clause = (head, String::new(), at);\n                    self.clauses.push((clause, self.block.clone()));\n",
        "                    let _ = (head, at);\n",
    ),
    (
        "a block inside a statement's is opened by its word",
        NAMES,
        "                let opened = self.opens.take().unwrap_or_default();\n",
        "                let opened = self.opens.clone().unwrap_or_default();\n",
    ),
    (
        "what follows a block stands in it",
        NAMES,
        "                self.block = outer;\n",
        "                let _ = outer;\n",
    ),
    # --- what is told
    (
        "a clause that nothing reads is told nothing",
        CHECK,
        "                return Some(unread);\n",
        "                let _ = unread;\n",
    ),
    (
        "the names in it are told too",
        CHECK,
        "&& !(unnamed && unread.iter().any(|c| within(c)))",
        "&& !(false && unnamed && unread.iter().any(|c| within(c)))",
    ),
    (
        "a clause its block reads is told",
        CHECK,
        "    if read.contains(&&c.head[..]) {\n",
        "    if false && read.contains(&&c.head[..]) {\n",
    ),
    (
        "one that this declaration takes is told to move to another",
        CHECK,
        "    let repair = match kinds.contains(&decl.kind) {\n",
        "    let repair = match false && kinds.contains(&decl.kind) {\n",
    ),
    (
        "one that it does not take is told to be written on its own lines",
        CHECK,
        "    let repair = match kinds.contains(&decl.kind) {\n",
        "    let repair = match true || kinds.contains(&decl.kind) {\n",
    ),
    # --- which block reads which
    (
        "a resource's block reads no `scope`",
        POLICY,
        '        "resource" => &["scope", "acquire", "release"],\n',
        '        "resource" => &["acquire", "release"],\n',
    ),
    (
        "a resource's block reads none",
        POLICY,
        '        "resource" => &["scope", "acquire", "release"],\n',
        "",
    ),
    (
        "a resource's block reads `placement`",
        POLICY,
        '        "resource" => &["scope", "acquire", "release"],\n',
        '        "resource" => &["scope", "acquire", "release", "placement"],\n',
    ),
    (
        "an `observe`'s reads none",
        POLICY,
        '        "observe" | "subscribe" => &["scope"],\n',
        '        "subscribe" => &["scope"],\n',
    ),
    (
        "a `subscribe`'s reads none",
        POLICY,
        '        "observe" | "subscribe" => &["scope"],\n',
        '        "observe" => &["scope"],\n',
    ),
    (
        "a `subtree`'s reads none",
        POLICY,
        '        "subtree" => &["intrinsic_height"],\n',
        "",
    ),
    (
        "an `animate`'s reads none",
        POLICY,
        '        "animate" => &["respects"],\n',
        "",
    ),
    (
        "an `unsafe.lifecycle`'s reads none",
        POLICY,
        '        "unsafe.lifecycle" => &["on_mount", "on_unmount"],\n',
        "",
    ),
    # --- the scope of a page
    (
        "`scope page` is no scope",
        CHECK,
        '        "route" | "page" => ScopeKind::Route,\n',
        '        "route" => ScopeKind::Route,\n',
    ),
    (
        "a resource's scope is read by nothing",
        CHECK,
        '"observe" | "subscribe" | "resource") => {\n',
        '"observe" | "subscribe") => {\n',
    ),
    (
        "a resource is told as a subscription",
        CHECK,
        '                    "resource" => HandleKind::Resource,\n',
        '                    "resource" => HandleKind::Subscription,\n',
    ),
    (
        "and its scope explained as one's",
        CHECK,
        "                    HandleKind::Resource => format!(\n",
        "                    HandleKind::Resource if false => format!(\n",
    ),
    # --- what a page says of itself
    (
        "a page's `privacy` is any word",
        CHECK,
        "        Some(Domain::LabelCtor) if decl.kind == DeclKind::Page => {\n",
        "        Some(Domain::LabelCtor) if false && decl.kind == DeclKind::Page => {\n",
    ),
    (
        "`Device` is no page's",
        POLICY,
        '&["Public", "Session", "User", "Organization", "Device"];',
        '&["Public", "Session", "User", "Organization"];',
    ),
    (
        "a page is held to nothing that it says",
        CHECK,
        "        if let Some(more) = beyond.find(|r| r.kind() != said) {\n",
        "        if let Some(more) = beyond.find(|r| false && r.kind() != said) {\n",
    ),
    (
        "a page that keeps its word is told",
        CHECK,
        "        if let Some(more) = beyond.find(|r| r.kind() != said) {\n",
        "        if let Some(more) = beyond.find(|r| true || r.kind() != said) {\n",
    ),
    (
        "one that holds a secret is told of its `privacy` too",
        CHECK,
        "        let mut beyond = held.restrictions().filter(|r| labels.contains(&r.kind()));\n",
        "        let mut beyond = held.restrictions();\n",
    ),
    (
        "what its layout shows is said to be the page's",
        CHECK,
        "                Some(By::Layout) => format!(\"{repair}, or show it in another layout\"),\n",
        "",
    ),
    (
        "the first query it reads is named, and not the one that holds it",
        CHECK,
        "            let brings = |s: &HeldFrom| s.label.restrictions().any(|r| r == more);\n            let brought",
        "            let brings = |s: &HeldFrom| !s.label.is_public();\n            let brought",
    ),
    (
        "a parameter that holds it is not named",
        CHECK,
        "    out.extend(reads.given_by(def).and_then(|(name, own)| {\n",
        "    out.extend(reads.given_by(def).filter(|_| false).and_then(|(name, own)| {\n",
    ),
    (
        "one word is said for two kinds",
        CHECK,
        "                [one] => format!(\"write `privacy {one}`\"),\n",
        "                [one, ..] => format!(\"write `privacy {one}`\"),\n",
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
