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
LEXICAL = ROOT / "compiler/pw-core/src/lexical.rs"

SUITES = [
    (
        "clauses_read_by_nothing",
        ROOT / "compiler/pw-core/tests/clauses_read_by_nothing.rs",
    ),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- a name that a clause has too
    (
        "a clause's word before a block is no call, whatever has the name",
        CHECK,
        "                if unowned && !is_a_clause(id) {",
        "                let names = |d| crate::policy::domain_of(&path) == Some(d);\n"
        "                if unowned && !is_a_clause(id) && !names(crate::policy::Domain::Body) {",
    ),
    (
        "a value named as a clause is no value there",
        LEXICAL,
        "        if !self.body.exprs().any(|(_, e, _)| reads(e)) {",
        "        if false && !self.body.exprs().any(|(_, e, _)| reads(e)) {",
    ),
    (
        "a clause that a statement reads is a call of what has its name",
        LEXICAL,
        "        if !self.body.exprs().any(|(_, e, _)| reads(e)) {",
        "        if true || self.body.exprs().any(|(_, e, _)| reads(e)) {",
    ),
    (
        "the note of a clause in a block is a declaration's",
        CHECK,
        "A clause is read on a line of its declaration's own. A block",
        "On another declaration nothing reads it. A block",
    ),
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
        "                    self.opens = Some(keyword);\n"
        "                    self.scoped(first.clone(), |w| w.expr(b));\n",
        "                    let _ = keyword;\n"
        "                    self.scoped(first.clone(), |w| w.expr(b));\n",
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
        "what an unread clause holds is counted",
        CHECK,
        "    match unread.iter().all(Vec::is_empty) {\n",
        "    match true {\n",
    ),
    (
        "only in a body, and not on a declaration's own line",
        CHECK,
        "    in_a_body.chain(of_a_head).map(with_its_block).collect()\n",
        "    in_a_body.chain(of_a_head.take(0)).map(with_its_block).collect()\n",
    ),
    (
        "one written another way is counted",
        CHECK,
        "    let in_a_body = (named.clauses.iter().chain(miswritten))\n",
        "    let in_a_body = (named.clauses.iter().chain(miswritten.take(0)))\n",
    ),
    (
        "the block of an unread `release` is counted",
        CHECK,
        "        at.start..block.unwrap_or(at.end)\n",
        "        at.start..block.map_or(at.end, |_| at.end)\n",
    ),
    (
        "a clause takes the next block, wherever it stands",
        CHECK,
        "(below || !between.contains('\\n')) && pw_syntax::lex(between).iter().all(nothing)",
        "below || pw_syntax::lex(between).iter().all(nothing) || true",
    ),
    (
        "one with a block of its own takes a second",
        CHECK,
        "body.filter(|_| !has_one)",
        "body.filter(|_| !has_one || true)",
    ),
    (
        "one that is a word alone takes the block below it",
        CHECK,
        "(below || !between.contains('\\n'))",
        "(below || true)",
    ),
    (
        "one that is a block of code takes none below it",
        CHECK,
        "(below || !between.contains('\\n'))",
        "(below && false || !between.contains('\\n'))",
    ),
    (
        "a comment parts a clause from its block",
        CHECK,
        "t.kind.is_trivia() || t.kind == pw_syntax::Kind::Eof",
        "matches!(t.kind, pw_syntax::Kind::Whitespace | pw_syntax::Kind::Eof)",
    ),
    (
        "a hook takes no block below it",
        CHECK,
        "crate::policy::domain_of(head) == Some(crate::policy::Domain::Body)",
        "crate::policy::block_of(head).is_some()",
    ),
    (
        "an error told first in an unread clause is told nowhere",
        CHECK,
        "before.contains(&place(d)) || first.contains(&said(d))",
        "before.contains(&place(d)) || first.contains(&said(d)) && false",
    ),
    (
        "what the program is told without it is told alone",
        CHECK,
        "        told.retain(of_its_place);\n",
        "        told.retain(|d| of_its_place(d) && false);\n",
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
        "        _ if kinds.contains(&decl.kind) => format!(\n",
        "        _ if false && kinds.contains(&decl.kind) => format!(\n",
    ),
    (
        "one that it does not take is told to be written on its own lines",
        CHECK,
        "        _ if kinds.contains(&decl.kind) => format!(\n",
        "        _ if true || kinds.contains(&decl.kind) => format!(\n",
    ),
    (
        "`rollback` is told to move to nothing",
        CHECK,
        "        _ if whom.is_empty() => \"remove it",
        "        _ if false && whom.is_empty() => \"remove it",
    ),
    (
        "`requires` belongs to any declaration, in a block too",
        POLICY,
        '        "requires" => Some((&[K::Query, K::Command], "a command or a query")),\n',
        "",
    ),
    (
        "`not_found_on` belongs to any declaration, in a block too",
        POLICY,
        '        "not_found_on" | "redirect_on" => Some((&[K::Page], "a page")),\n',
        "",
    ),
    (
        "`layout Shell` in a `view` is no clause",
        NAMES,
        "            && (block_follows || crate::policy::domain_of(head).is_none())\n",
        "",
    ),
    (
        "an author's own `release` before a block is a clause",
        NAMES,
        "                            && self.heads_its_block(h))\n",
        "                            && (true || self.heads_its_block(h)))\n",
    ),
    (
        "a statement's block may say a clause twice",
        CHECK,
        "        if read && !seen.insert((c.decl, c.within, &c.head)) {\n",
        "        if false && read && !seen.insert((c.decl, c.within, &c.head)) {\n",
    ),
    (
        "two blocks may not say one clause each",
        CHECK,
        "        if read && !seen.insert((c.decl, c.within, &c.head)) {\n",
        "        if read && !seen.insert((c.decl, None::<()>, &c.head)) {\n",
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
        '        "observe" | "subscribe" | "subscription" => &["scope"],\n',
        '        "subscribe" | "subscription" => &["scope"],\n',
    ),
    (
        "a `subscribe`'s reads none",
        POLICY,
        '        "observe" | "subscribe" | "subscription" => &["scope"],\n',
        '        "observe" | "subscription" => &["scope"],\n',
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
        '        "page" => ScopeKind::Route,\n',
        '        "a page" => ScopeKind::Route,\n',
    ),
    (
        "`scope route` is one, that no clause may say",
        CHECK,
        '        "page" => ScopeKind::Route,\n',
        '        "route" | "page" => ScopeKind::Route,\n',
    ),
    (
        "a test's subscription is a component's",
        CHECK,
        '        DeclKind::Test => "test",\n',
        "",
    ),
    (
        "a resource's scope is read by nothing",
        CHECK,
        '"observe" | "subscribe" | "subscription" | "resource"\n',
        '"observe" | "subscribe" | "subscription"\n',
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
        "`Device` is a page's",
        POLICY,
        '&["Public", "Session", "User", "Organization"];',
        '&["Public", "Session", "User", "Organization", "Device"];',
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
        "a layout is said to show what its keyword says",
        CHECK,
        '                        (By::Layout, Some((_, name))) => format!("its layout `{name}`"),\n',
        "",
    ),
    (
        "a page is not told of its own keyword",
        CHECK,
        "            let from = match brings(&label_of(decl)) {\n",
        "            let from = match false && brings(&label_of(decl)) {\n",
    ),
    (
        "a user's is said to be an organization's",
        CHECK,
        "                \"User\" => \"a user's\",\n",
        "",
    ),
    (
        "what it may not hold is said of what it may too",
        CHECK,
        "            let whose = kinds.iter().filter(|k| **k != said).map(|k| match *k {\n",
        "            let whose = kinds.iter().filter(|_| true).map(|k| match *k {\n",
    ),
    (
        "the first query it reads is named, and not the one that holds it",
        CHECK,
        "                    .find(|s| brings(&s.label))\n",
        "                    .find(|s| !s.label.is_public())\n",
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
