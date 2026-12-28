#!/usr/bin/env python3
"""Mutation controls for ADR-0473: every clause of a declaration is read.

Each mutant undoes one part of it: which lines of a block a clause may be on,
what says that a word is a value's name there, where a clause's value ends, that
the clauses before the brace and in it are one list, that the code in each is
read, and told what any code is, and that a clause written as another
language writes a setting is told so. Each must fail
`compiler/pw-core/tests/every_clause.rs`, at an `assert`.

Run from the repository root. The source is restored after every mutant,
whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
POLICY = ROOT / "compiler/pw-core/src/policy.rs"

SUITES = [
    ("every_clause", ROOT / "compiler/pw-core/tests/every_clause.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- which lines a clause may be on
    (
        "a clause after a line is not one",
        GRAMMAR,
        "                && self.at_clause(Written::AfterALine { flags })\n",
        "                && false\n",
    ),
    (
        "a clause beside a statement, with nothing between, is one",
        GRAMMAR,
        "                && !same_line\n                && self.at_clause",
        "                && self.at_clause",
    ),
    (
        "a query's lines are clauses",
        GRAMMAR,
        '            "query" | "command" => Clauses::First,\n',
        '            "command" => Clauses::First,\n',
    ),
    (
        "a command's lines are clauses",
        GRAMMAR,
        '            "query" | "command" => Clauses::First,\n',
        '            "query" => Clauses::First,\n',
    ),
    (
        "a function's lines are clauses",
        GRAMMAR,
        "        self.block_expr_with(Clauses::Nowhere);\n",
        "        self.block_expr_with(Clauses::AnyLine { flags: false });\n",
    ),
    (
        "a handler policy's clauses are names",
        GRAMMAR,
        "            // expressions until ADR-0473.\n            self.policy_block_body(after_vis_text);\n",
        "            // expressions until ADR-0473.\n            self.body();\n",
    ),
    (
        "a word the parser does not know is a clause after a line",
        GRAMMAR,
        "        let unknown_too = !matches!(written, Written::AfterALine { .. });\n",
        "        let unknown_too = written != Written::BeforeTheBrace || true;\n",
    ),
    # --- what says that a word is a value's name
    (
        "`affine` is a clause of every block",
        GRAMMAR,
        '                flags: noun == "resource",\n',
        "                flags: true,\n",
    ),
    (
        "`affine` after a line is a name",
        GRAMMAR,
        '                flags: noun == "resource",\n',
        "                flags: false,\n",
    ),
    (
        "any word alone is a clause with no value",
        GRAMMAR,
        "            _ if alone => flag && FLAG_HEADS.contains(&head),\n",
        "            _ if alone => flag,\n",
    ),
    (
        "a clause with no value does not end at a `;`",
        GRAMMAR,
        "matches!(next.kind, Kind::Semi | Kind::RBrace);",
        "matches!(next.kind, Kind::RBrace);",
    ),
    (
        "nor at the block's end",
        GRAMMAR,
        "matches!(next.kind, Kind::Semi | Kind::RBrace);",
        "matches!(next.kind, Kind::Semi);",
    ),
    (
        "a word before a `{` is a clause",
        GRAMMAR,
        "            Written::AfterALine { flags } => (flags, false),\n",
        "            Written::AfterALine { flags } => (flags, true),\n",
    ),
    (
        "a block on the next line is not its clause's",
        GRAMMAR,
        "            Kind::LBrace if is_block => true,\n",
        "",
    ),
    (
        "`release(h) { .. }` after a line is a call",
        GRAMMAR,
        "            Kind::LParen if is_block => !self.at_ordinary_call(),\n",
        "",
    ),
    (
        "a call of a clause's word is a clause",
        GRAMMAR,
        "            Kind::LParen => block && !self.at_ordinary_call(),\n",
        "            Kind::LParen => block,\n",
    ),
    (
        "an operator does not say that a word is a value",
        GRAMMAR,
        "            _ => !self.a_value_goes_on() && &self.src[next.span.clone()] != \"as\",\n",
        "            _ => &self.src[next.span.clone()] != \"as\",\n",
    ),
    (
        "a cast does not say that a word is a value",
        GRAMMAR,
        "            _ => !self.a_value_goes_on() && &self.src[next.span.clone()] != \"as\",\n",
        "            _ => !self.a_value_goes_on(),\n",
    ),
    (
        "a word that heads no block has one, first in the braces",
        GRAMMAR,
        "            Written::First => (true, self.at_policy_head()),\n",
        "            Written::First => (true, true),\n",
    ),
    (
        "a `[` after a word says that it is a value",
        GRAMMAR,
        "            Kind::LBracket => true,\n",
        "",
    ),
    (
        "a word that heads no clause is one with no value",
        NAMES,
        "        if own && pw_syntax::POLICY_KEYWORDS.contains(&head) {\n",
        "        if false && own && pw_syntax::POLICY_KEYWORDS.contains(&head) {\n",
    ),
    (
        "a block clause with no block is told nothing",
        POLICY,
        "        Domain::Body => (!value.is_empty() && !value.ends_with('}')).then_some(ValueFault::Block),\n",
        "        Domain::Body => None,\n",
    ),
    (
        "nor is its block one",
        POLICY,
        "        Domain::Body => (!value.is_empty() && !value.ends_with('}')).then_some(ValueFault::Block),\n",
        "        Domain::Body => (!value.is_empty()).then_some(ValueFault::Block),\n",
    ),
    (
        "a block clause of another declaration's is told of its value too",
        CHECK,
        "                .is_some_and(|(kinds, _)| !kinds.contains(&decl.kind)) =>\n",
        "                .is_some_and(|(kinds, _)| false && !kinds.contains(&decl.kind)) =>\n",
    ),
    # --- where a value ends
    (
        "a clause's value goes over a `;`",
        GRAMMAR,
        "                if in_block && depth == 0 && k == Kind::Semi {\n",
        "                if false && in_block && depth == 0 && k == Kind::Semi {\n",
    ),
    (
        "what follows a clause and a `;` is not another's line",
        GRAMMAR,
        "                separated = self.policies(Written::AfterALine { flags });\n",
        "                self.policies(Written::AfterALine { flags });\n                separated = false;\n",
    ),
    # --- one list
    (
        "the clauses in the braces are not read",
        LOWER,
        "        .chain(block)\n",
        "",
    ),
    (
        "the clauses in the braces are read before the others",
        LOWER,
        "    std::iter::once(declared.clone())\n        .chain(block)\n",
        "    block\n        .into_iter()\n        .chain(std::iter::once(declared.clone()))\n",
    ),
    (
        "a clause's code is another's",
        LOWER,
        "        for (p, node) in policies.iter_mut().zip(policy_nodes(declared)) {\n",
        "        for (p, node) in policies\n            .iter_mut()\n            .zip(policy_nodes(declared).into_iter().rev())\n        {\n",
    ),
    (
        "a clause's code is not read where there is no body",
        LOWER,
        "                || crate::policy::execution_context(&p.name).is_some()\n",
        "",
    ),
    # --- told what any code is
    (
        "a clause's code is not read for its names",
        NAMES,
        "            walk.term(root);\n",
        "            let _ = root;\n",
    ),
    (
        "what a clause's header binds is nothing",
        NAMES,
        "        let binders = root.binders.iter().map(",
        "        let binders = root.binders.iter().take(0).map(",
    ),
    (
        "a clause's code sees what the body binds",
        NAMES,
        "            walk.term(root);\n",
        "            walk.bind(crate::resolve::local_bindings_from(body, body.root));\n            walk.term(root);\n",
    ),
    (
        "a name that the body binds is told as any other",
        NAMES,
        "            if i >= in_the_body && let_by_the_body",
        "            if false && i >= in_the_body && let_by_the_body",
    ),
    (
        "a name read in the body is told as a clause's",
        NAMES,
        "            if i >= in_the_body && let_by_the_body",
        "            if i < usize::MAX && let_by_the_body",
    ),
    (
        "a clause's block is no part of its declaration's code",
        LOWER,
        "            b.blocks.push(root);\n",
        "",
    ),
    (
        "the walk leaves out a clause's block",
        HIR,
        "std::iter::once(self.root).chain(self.blocks.iter().copied())",
        "std::iter::once(self.root).chain(self.blocks.iter().copied().take(0))",
    ),
    (
        "a call in a clause's block is told twice",
        CHECK,
        "            if !body.blocks.contains(&root.root) {\n",
        "            if true || !body.blocks.contains(&root.root) {\n",
    ),
    # --- a clause written another way
    (
        'a clause written another way is told as its names',
        NAMES,
        '            if own && let Some((head, value)) = self.written_another_way(',
        '            if false && own && let Some((head, value)) = self.written_another_way(',
    ),
    (
        '`route("/x")` is a call',
        NAMES,
        '            Expr::Call { callee, .. } => is_head(*callee),\n',
        '            Expr::Call { callee, .. } => false && is_head(*callee),\n',
    ),
    (
        '`cache = private` is an assignment',
        NAMES,
        '            } => is_head(*lhs),\n',
        '            } => false && is_head(*lhs),\n',
    ),
    (
        '`freshness -1.seconds` is a sum',
        NAMES,
        '                let glued = value.strip_prefix(\'-\');\n',
        '                let glued = value.strip_prefix(\'~\');\n',
    ),
    (
        '`cache => private` is a function',
        NAMES,
        '            Expr::Lambda { .. } => value.starts_with("=>"),\n',
        '            Expr::Lambda { .. } => false && value.starts_with("=>"),\n',
    ),
    (
        '`route: "/x"` is a labelled line',
        NAMES,
        '                self.kind != DeclKind::View && value.starts_with(\':\')\n',
        '                false && self.kind != DeclKind::View && value.starts_with(\':\')\n',
    ),
    (
        'a text of a view is a clause',
        NAMES,
        '                self.kind != DeclKind::View && value.starts_with(\':\')\n',
        '                value.starts_with(\':\')\n',
    ),
    (
        'a clause\'s word alone is a name',
        NAMES,
        '                !in_text && (line.is_empty()',
        '                false && !in_text && (line.is_empty()',
    ),
    (
        '`private` before a declaration is a clause with no value',
        NAMES,
        '(line.is_empty() || [',
        '(!line.starts_with(\'~\') || [',
    ),
    (
        'a name that is bound is a clause',
        NAMES,
        '        let is_free = !self.bound(head) && matches!(',
        '        let is_free = matches!(',
    ),
    (
        'a function that is imported is a clause',
        NAMES,
        '        let is_free = !self.bound(head) && matches!(self.named(head), Named::Nothing);\n',
        '        let is_free = !self.bound(head);\n',
    ),
    (
        'a clause is told to a query after its first line',
        NAMES,
        '            DeclKind::Query | DeclKind::Command => (first, true),\n',
        '            DeclKind::Query | DeclKind::Command => (true, true),\n',
    ),
    (
        'a clause is told to a function',
        NAMES,
        '            DeclKind::Fn | DeclKind::Task | DeclKind::Test => (false, false),\n',
        '            DeclKind::Fn | DeclKind::Task | DeclKind::Test => (true, true),\n',
    ),
    (
        'the names of a clause written another way are told too',
        CHECK,
        '            d.code != crate::codes::UNRESOLVED_NAME.id || !miswritten.iter().any(within)\n',
        '            d.code != crate::codes::UNRESOLVED_NAME.id || !miswritten.iter().any(within) || true\n',
    ),
    (
        'a call of a clause\'s word is no call of nothing',
        CHECK,
        '    if ["retry",',
        '    if crate::policy::domain_of(path).is_some() || ["retry",',
    ),
    (
        'the head of a block in a block of its own is a call',
        CHECK,
        '                if unowned && !heads.contains(&id) {\n',
        '                if unowned {\n',
    ),
    (
        '`cache: private` above the brace is a clause `cache:`',
        LOWER,
        'matches!(c, \'(\' | \':\'))\n',
        'matches!(c, \'(\'))\n',
    ),
    (
        'what is no route is told twice',
        CHECK,
        '                another_way: value.starts_with(\':\') && !told_there,\n',
        '                another_way: value.starts_with(\':\'),\n',
    ),
    (
        'a clause with no value is told where it is out of place',
        CHECK,
        '            if no_value && clause_out_of_place(',
        '            if false && no_value && clause_out_of_place(',
    ),
    (
        'a block\'s clause with no block is told nothing',
        CHECK,
        '    (is_block && written.value.is_empty())\n',
        '    (false && is_block && written.value.is_empty())\n',
    ),
    (
        'a clause with no value is told nothing',
        CHECK,
        '            true => Some("it is given no value".to_string()),\n',
        '            true => None,\n',
    ),
    (
        'what a value in quotes is meant to be is not said',
        CHECK,
        '    let right = [meant, quoted]\n',
        '    let right = [meant, quoted.filter(|_| false)]\n',
    ),
    (
        '`(private)` is no other way to write one',
        POLICY,
        '    after.or_else(in_parentheses).map(str::trim)\n',
        '    after.or_else(|| in_parentheses().filter(|_| false)).map(str::trim)\n',
    ),
    (
        '`requires` on a page is told to have another value',
        CHECK,
        '        (None, Some(why)) if written.head == "requires" && !is_invoked(written) => policy_fault(\n',
        '        (None, Some(why)) if false && written.head == "requires" && !is_invoked(written) => policy_fault(\n',
    ),
    (
        '`private fn` in a block is a clause',
        GRAMMAR,
        '        if head == "private" && !self.private_heads_a_clause() {\n',
        '        if false && head == "private" && !self.private_heads_a_clause() {\n',
    ),
    (
        '`n as Int` is an unknown policy',
        GRAMMAR,
        '            && self.src[self.nth(1).span.clone()] != *"as"\n    }\n',
        '    }\n',
    ),
    (
        '`n; n` is an unknown policy',
        GRAMMAR,
        '                | Kind::Comma\n                | Kind::Semi\n                | Kind::LBrace\n',
        '                | Kind::Comma\n                | Kind::LBrace\n',
    ),
    (
        'a clause written twice may take another name',
        CHECK,
        '                true => "write it once",\n',
        '                true => "write it once, or give the second its own name",\n',
    ),
    (
        'a clause takes what follows it on its line',
        GRAMMAR,
        '                separated = self.policies(Written::AfterALine { flags });\n                takes = Takes::Nothing;\n',
        '                separated = self.policies(Written::AfterALine { flags });\n                takes = Takes::Rest;\n',
    ),
    (
        'a clause with an error is told of its separator too',
        GRAMMAR,
        '                read = self.errors.len() == errors;\n                continue;\n',
        '                read = self.errors.len() >= errors;\n                continue;\n',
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
