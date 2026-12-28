#!/usr/bin/env python3
"""Mutation controls for ADR-0473: every clause of a declaration is read.

Each mutant undoes one part of it: which lines of a block a clause may be on,
what says that a word is a value's name there, where a clause's value ends, that
the clauses before the brace and in it are one list, that the code in each is
read, and that one mistake is told once. Each must fail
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
    # --- told once
    (
        "a call of nothing is told as a name too",
        CHECK,
        "        names.retain(|(name, _)| !called.contains(name));\n",
        "",
    ),
    (
        "no call of nothing in a clause is told",
        CHECK,
        "        out.extend(names.into_iter().map(|(_, told)| told));\n",
        "",
    ),
    (
        "a call into a module of nothing is told as a name too",
        CHECK,
        "            called.extend(body.walk_from(*callee));\n            out.push(Diagnostic {\n",
        "            out.push(Diagnostic {\n",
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
