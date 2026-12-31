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
TABLES = ROOT / "compiler/pw-core/src/tables.rs"
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
ROUTES = ROOT / "compiler/pw-core/src/routes.rs"
POLICY = ROOT / "compiler/pw-core/src/policy.rs"
BOUNDED = ROOT / "compiler/pw-core/src/bounded.rs"

SUITES = [
    ("every_clause", ROOT / "compiler/pw-core/tests/every_clause.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    # --- which lines a clause may be on
    (
        "a clause after a line is not one",
        GRAMMAR,
        "                && self.at_clause(after)\n",
        "                && false\n",
    ),
    (
        "a clause beside a statement, with nothing between, is one",
        GRAMMAR,
        "after_a_line.filter(|_| !same_line)",
        "after_a_line",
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
        "        self.block_expr_with(Clauses::AnyLine { flags: false, labels: false });\n",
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
        "        let unknown_too = true || !matches!(written, Written::AfterALine { .. });\n",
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
        "=> (flags, false, labels),\n",
        "=> (flags, true, labels),\n",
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
        "            Kind::LParen => false,\n",
        "            Kind::LParen => block,\n",
    ),
    (
        "a call of a clause's word is one where a block is below it",
        GRAMMAR,
        "            Kind::LParen => false,\n",
        "            Kind::LParen => block && !self.at_ordinary_call(),\n",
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
        "a text's hole is a clause's value, first in a view",
        GRAMMAR,
        "            Kind::LBrace => block && labels,\n",
        "            Kind::LBrace => block,\n",
    ),
    (
        "`private` with no field after it is a declaration's, before the brace",
        GRAMMAR,
        "        if !self.nth_is(1, Kind::Ident) {\n            return true;\n",
        "        if !self.nth_is(1, Kind::Ident) {\n            return false;\n",
    ),
    (
        "`private` on the line above its function is a clause",
        GRAMMAR,
        "        if alone && !self.nth_starts_line(1) {\n",
        "        if alone || self.nth_starts_line(1) {\n",
    ),
    (
        "`private` on the line above a clause is a declaration's",
        GRAMMAR,
        "        if alone && !self.nth_starts_line(1) {\n",
        "        if self.nth_starts_line(1) {\n            return false;\n        }\n        if alone {\n",
    ),
    (
        "`layout` on the line above its name is a clause",
        GRAMMAR,
        "always || !(self.nth_is(1, Kind::Ident) && ",
        "always || !(self.nth_is(1, Kind::Ident) && !self.nth_starts_line(1) && ",
    ),
    (
        "a table's `row` with a wrong value is told as missing too",
        TABLES,
        '        if !t.misreads("row") {\n',
        '        if !t.misreads("~") {\n',
    ),
    (
        "a table's `key` with a wrong value is told as missing too",
        TABLES,
        '        None if t.misreads("key") => {}\n',
        "",
    ),
    (
        "a table's clause with no value is told twice",
        CHECK,
        "                && (written.another_way || !d.is_told_by_its_table())\n",
        "",
    ),
    (
        "a word alone in a table's block is told to have a space and its value",
        CHECK,
        "                && (written.another_way || !d.is_told_by_its_table())\n",
        "                && !d.is_told_by_its_table()\n",
    ),
    (
        "a function's `set` with no value names a function too",
        BOUNDED,
        "decl.kind != DeclKind::Fn || policy.value.trim().is_empty()",
        "decl.kind != DeclKind::Fn",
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
        "                separated = self.policies(after);\n",
        "                self.policies(after);\n                separated = false;\n",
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
        "            walk.term(&policy.name, root);\n",
        "            let _ = (policy, root);\n",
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
        "            walk.term(&policy.name, root);\n",
        "            walk.bind(crate::resolve::local_bindings_from(body, body.root));\n            walk.term(&policy.name, root);\n",
    ),
    (
        "a name that the body binds is told as any other",
        NAMES,
        "if in_a_block.iter().any(|b| b.contains(&i)) && let_by_the_body",
        "if false && in_a_block.iter().any(|b| b.contains(&i)) && let_by_the_body",
    ),
    (
        "a name read in the body is told as a clause's",
        NAMES,
        "if in_a_block.iter().any(|b| b.contains(&i)) && let_by_the_body",
        "if i < usize::MAX && let_by_the_body",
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
        "a clause written another way is told as its names",
        NAMES,
        "                self.miswritten.extend(clause);\n",
        "",
    ),
    (
        '`route("/x")` is a call',
        NAMES,
        "                names(*callee) && !is_right\n",
        "                false && names(*callee) && !is_right\n",
    ),
    (
        "`cache = private` is an assignment",
        NAMES,
        "            _ if is_set => true,\n",
        "            _ if false && is_set => true,\n",
    ),
    (
        "`freshness -1.seconds` is a sum",
        NAMES,
        "                let glued = value.strip_prefix('-');\n",
        "                let glued = value.strip_prefix('~');\n",
    ),
    (
        "`cache - 1` is a clause",
        NAMES,
        "glued.is_some_and(|v| !v.starts_with(' '))\n",
        "glued.is_some()\n",
    ),
    (
        "`cache => private` is a function",
        NAMES,
        "                !self.body.walk_from(s).into_iter().any(names)\n",
        "                false && !self.body.walk_from(s).into_iter().any(names)\n",
    ),
    (
        "`key => key + 1` is a clause",
        NAMES,
        "                !self.body.walk_from(s).into_iter().any(names)\n",
        "                true || !self.body.walk_from(s).into_iter().any(names)\n",
    ),
    (
        '`route: "/x"` is a labelled line',
        NAMES,
        "                self.kind != DeclKind::View && value.starts_with(':')\n",
        "                false && self.kind != DeclKind::View && value.starts_with(':')\n",
    ),
    (
        "a text of a view is a clause",
        NAMES,
        "                self.kind != DeclKind::View && value.starts_with(':')\n",
        "                value.starts_with(':')\n",
    ),
    (
        "a label is a use of the name",
        NAMES,
        "        let is_one = match self.body.expr(s) {\n            Expr::Record { name: None, .. } => {\n",
        "        let is_one = match self.body.expr(s) {\n            _ if self.bound(head) || !matches!(self.named(head), Named::Nothing) => false,\n            Expr::Record { name: None, .. } => {\n",
    ),
    (
        "a clause's word alone is a name",
        NAMES,
        "                self.kind != DeclKind::View && is_alone\n",
        "                false && self.kind != DeclKind::View && is_alone\n",
    ),
    (
        "a clause's word alone on a line of a view is a clause",
        NAMES,
        "                self.kind != DeclKind::View && is_alone\n",
        "                is_alone\n",
    ),
    (
        "a query's last line is a clause",
        NAMES,
        "            _ if self.is_code() && next.is_none() => false,\n",
        "",
    ),
    (
        "a query's first line alone is a name",
        NAMES,
        "            _ if self.is_code() && next.is_none() => false,\n",
        "            _ if self.is_code() => false,\n",
    ),
    (
        "`private` before a declaration is a clause with no value",
        NAMES,
        "                let is_alone = line.is_empty() || [",
        "                let is_alone = !line.starts_with('~') || [",
    ),
    (
        "a name that is bound is a clause",
        NAMES,
        "!self.bound(head) && matches!(self.named(head), Named::Nothing)",
        "matches!(self.named(head), Named::Nothing)",
    ),
    (
        "a function that is imported is a clause",
        NAMES,
        "!self.bound(head) && matches!(self.named(head), Named::Nothing)",
        "!self.bound(head)",
    ),
    (
        "a missing name is a clause of another declaration's",
        NAMES,
        "            && crate::policy::declared_by(head).is_none_or(|(kinds, _)| kinds.contains(&self.kind))\n",
        "",
    ),
    (
        "a clause is told to a query after its first line",
        NAMES,
        "heads = clause.is_some() || !self.is_code();",
        "heads = true;",
    ),
    (
        "a clause is told to a function",
        NAMES,
        "            || matches!(self.kind, DeclKind::Fn | DeclKind::Task | DeclKind::Test)\n        {\n            return None;",
        "            || matches!(self.kind, DeclKind::Task | DeclKind::Test)\n        {\n            return None;",
    ),
    (
        "a value ends at its first comma or space",
        NAMES,
        "                last = s;\n",
        "                break;\n",
    ),
    (
        "a value goes on over the next line",
        NAMES,
        "                if !self.same_line(last, s)\n                    || self.separators(last, s)",
        "                if self.separators(last, s)",
    ),
    (
        "and over a `;`",
        NAMES,
        "                    || self.separators(last, s).contains(&pw_syntax::Kind::Semi)\n",
        "",
    ),
    (
        "and over another clause",
        NAMES,
        "                    || !of_a_list && self.sets_a_clause(s, after(n), nothing).is_some()\n",
        "",
    ),
    (
        "a value in parentheses is told without its last",
        NAMES,
        "            end += 1;\n",
        "            break;\n",
    ),
    (
        "a value over lines is told over lines",
        NAMES,
        "            pw_syntax::collapse_policy_whitespace(value.trim()),\n            start..end,\n",
        "            value.trim().to_string(),\n            start..end,\n",
    ),
    (
        "two statements after a value given to a name are told nothing",
        NAMES,
        "                _ => own && self.gives_a_word_a_value(s),\n",
        "                _ => false,\n",
    ),
    (
        "a value of more than one word is two statements",
        GRAMMAR,
        "                _ if matches!(clauses, Clauses::AnyLine { .. }) && self.sets_a_clause(before) => {\n",
        "                _ if false && self.sets_a_clause(before) => {\n",
    ),
    (
        "what is in the line of a clause written another way is told too",
        CHECK,
        "                !miswritten.iter().any(within)\n",
        "                (miswritten.is_empty() || true)\n",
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
        "`cache: private` above the brace is a clause `cache:`",
        LOWER,
        ".find(|c: char| !(c.is_alphanumeric() || c == '_'))\n                    .unwrap_or(trimmed.len());",
        ".find(|c: char| c.is_whitespace() || c == '(')\n                    .unwrap_or(trimmed.len());",
    ),
    (
        "what is no route is told twice",
        ROUTES,
        "        if malformed && is_told {\n",
        "        if false && malformed && is_told {\n",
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
        "what a value in quotes is meant to be is not said",
        CHECK,
        "        None => (unquoted.filter(|v|",
        "        None => (unquoted.filter(|_| false).filter(|v|",
    ),
    (
        "`privacy = Public` above the brace is told nothing",
        POLICY,
        "    let is_one = rest.trim_start().starts_with([':', '='])",
        "    let is_one = rest.trim_start().starts_with(':')",
    ),
    (
        "a route in no quotes is told to be written so",
        CHECK,
        "meant.filter(|_| unquoted.is_some_and(|v| v.starts_with(begins)))",
        "meant.filter(|_| unquoted.is_none_or(|v| v.starts_with(begins)))",
    ),
    (
        "one with no `/` is told to be written so",
        CHECK,
        "meant.filter(|_| unquoted.is_some_and(|v| v.starts_with(begins)))",
        "meant.filter(|_| unquoted.is_some_and(|v| v.starts_with(begins) || true))",
    ),
    (
        "`(edge), (browser)` is one thing in parentheses",
        POLICY,
        "            depth >= 0\n",
        "            depth >= -9\n",
    ),
    (
        "`release(1) { 1 }` in a function is a clause",
        CHECK,
        "    let own = (!is_code).then_some(body.root);\n",
        "    let own = (!is_code || true).then_some(body.root);\n",
    ),
    (
        "`private page` declares a page",
        GRAMMAR,
        "        if alone && !self.nth_starts_line(1) {\n",
        "        if false && alone {\n",
    ),
    (
        "`private page` does, at the end of its line",
        GRAMMAR,
        "        let alone = self.nth_starts_line(2) || ends.contains(&self.nth(2).kind);\n",
        "        let alone = ends.contains(&self.nth(2).kind);\n",
    ),
    (
        "`private page, at` does",
        GRAMMAR,
        "        let ends = [Kind::Comma, Kind::Semi, Kind::RBrace, Kind::Eof];\n",
        "        let ends = [Kind::Semi, Kind::RBrace, Kind::Eof];\n",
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
        "a clause takes what follows it on its line",
        GRAMMAR,
        "                separated = self.policies(after);\n                takes = Takes::Nothing;\n",
        "                separated = self.policies(after);\n                takes = Takes::Rest;\n",
    ),
    (
        'a clause with an error is told of its separator too',
        GRAMMAR,
        '                read = self.errors.len() == errors;\n                continue;\n',
        '                read = self.errors.len() >= errors;\n                continue;\n',
    ),
    # --- a clause written another way is read as the one it means (the third review)
    (
        "a painter with no braces has no body",
        LOWER,
        "                if is_code {\n",
        "                if false && is_code {\n",
    ),
    (
        '`route"/x"` is a clause whose word is all of it',
        LOWER,
        ".find(|c: char| !(c.is_alphanumeric() || c == '_'))\n                    .unwrap_or(trimmed.len());",
        ".find(|c: char| c.is_whitespace() || matches!(c, '(' | ':'))\n                    .unwrap_or(trimmed.len());",
    ),
    (
        "a right clause below a wrong one is names",
        NAMES,
        "                    let below = self.is_code() && i > 0;\n",
        "                    let below = false && self.is_code() && i > 0;\n",
    ),
    (
        "a right clause below a wrong one is told",
        CHECK,
        "    found.iter().filter(|c| !c.right).filter_map(told).collect()\n",
        "    found.iter().filter_map(told).collect()\n",
    ),
    (
        "what needs a clause is told beside one written as a call",
        CHECK,
        "                            && is_in(&u.hir.decl_span(c.decl))\n",
        "                            && false\n",
    ),
    (
        "a clause's own line is told what its value is told",
        CHECK,
        "                    && (of_its_form || !as_a_clause.iter().any(|s| is_in(s)))\n",
        "",
    ),
    (
        "the block of `release: (h) { h }` is no part of it",
        NAMES,
        "matches!(self.body.expr(s), Expr::Block { .. }) && !is_a_block\n",
        "matches!(self.body.expr(s), Expr::Block { .. })\n",
    ),
    (
        "a `let` beside a clause written as a call is its value",
        NAMES,
        "                    || matches!(self.body.expr(s), Expr::Let { .. })\n",
        "",
    ),
    (
        "a `let` after a clause's `,` is its value",
        GRAMMAR,
        ' || word == "let" || ',
        " || ",
    ),
    (
        "a `,` at a line's end is a clause's own",
        GRAMMAR,
        " || self.nth_starts_line(1) && !goes_on;\n",
        ";\n",
    ),
    (
        "an answer is one of a list",
        GRAMMAR,
        "        let ends = another || answers || word ==",
        "        let ends = another || word ==",
    ),
    (
        "an answer is one of a list on its line",
        GRAMMAR,
        "        let ends = another || answers || word ==",
        "        let ends = another || answers && self.nth_starts_line(1) || word ==",
    ),
    (
        "a statement named as a clause hides that clause in its block",
        NAMES,
        "        if self.bound(head) && !is_here {\n",
        "        if self.bound(head) {\n",
    ),
    (
        "a name in any statement's block is a clause",
        NAMES,
        "let is_here = self.is_read_here(head) && ",
        "let is_here = self.block.is_some() && ",
    ),
    (
        "a clause that is a block needs none, where a name is its word",
        NAMES,
        "self.beside(s, next) && is_whole;\n",
        "self.beside(s, next) && (is_whole || true);\n",
    ),
    (
        "a statement's block goes on after its `}`",
        NAMES,
        "                self.block = outer;\n",
        "                self.block = outer.clone().and(self.block.take());\n",
    ),
    (
        "a word beside a name is a clause",
        NAMES,
        "(self.is_clause(head, stmts[i], next, false) || is_a_name(head))",
        "self.is_clause(head, stmts[i], next, false)",
    ),
    (
        "a list ends where its line does",
        GRAMMAR,
        "self.nth_starts_line(1) && !goes_on;\n",
        "self.nth_starts_line(1);\n",
    ),
    (
        "another setting after a `,` is the first one's value",
        GRAMMAR,
        "        let ends = another || ",
        "        let ends = false && another || ",
    ),
    (
        "a `,` that ends a clause is a statement",
        GRAMMAR,
        "            separated |= another_way && self.a_setting_ends() && self.eat(Kind::Comma);\n",
        "",
    ),
    (
        "a `,` that ends a clause is told to nobody",
        CHECK,
        "    let and = if written.comma {\n",
        "    let and = if false && written.comma {\n",
    ),
    (
        "a label after a line names an address to nobody",
        GRAMMAR,
        "            Kind::Colon => true,\n",
        "            Kind::Colon => false,\n",
    ),
    (
        '`route = "/x"` names an address to nobody',
        GRAMMAR,
        "            Kind::Eq => !self.is_bound_above(head),\n",
        "            Kind::Eq => false,\n",
    ),
    (
        "a signal given a value is a clause",
        GRAMMAR,
        "            Kind::Eq => !self.is_bound_above(head),\n",
        "            Kind::Eq => true,\n",
    ),
    (
        "a `let mut` binds no name",
        GRAMMAR,
        'goes_on || matches!(text, "signal" | "let")',
        'matches!(text, "signal" | "let")',
    ),
    (
        "a value in braces is a clause's",
        GRAMMAR,
        " || self.nth_is(2, Kind::LBrace) => false,\n",
        " => false,\n",
    ),
    (
        "a function given to a block's word is its value",
        GRAMMAR,
        "if !labels || is_block || ",
        "if !labels || ",
    ),
    (
        "a view's line is a clause's",
        GRAMMAR,
        '                labels: noun != "view",\n',
        "                labels: true,\n",
    ),
    (
        "a table's line in parentheses is a call",
        GRAMMAR,
        '            "table" => Clauses::EveryLine,\n',
        "",
    ),
    (
        "`timeout(3.seconds)` over the body heads it",
        GRAMMAR,
        "may_be_a_block && self.at_block_policy_header()",
        "self.at_block_policy_header()",
    ),
    (
        "a statement's own block tells no clause",
        NAMES,
        "            if of_a_statement {\n",
        "            if false && of_a_statement {\n",
    ),
    (
        "a statement's lines are read before the names above them are bound",
        NAMES,
        "                self.scoped(BTreeSet::new(), |w| {\n",
        "                if of_a_statement {\n"
        "                    (0..stmts.len()).fold(None, |r, i| self.clause_of_a_statement(&stmts, i, r));\n"
        "                }\n"
        "                let of_a_statement = false;\n"
        "                self.scoped(BTreeSet::new(), |w| {\n",
    ),
    (
        "the value of a statement's right clause is one",
        NAMES,
        "        if right.as_ref().is_some_and(goes_on) {\n",
        "        if false && right.as_ref().is_some_and(goes_on) {\n",
    ),
    (
        "a statement's right clause goes on after a `;`",
        NAMES,
        "            self.same_line(*at, stmts[i]) && !ends.contains(&pw_syntax::Kind::Semi)\n",
        "            self.same_line(*at, stmts[i]) && (ends.is_empty() || true)\n",
    ),
    (
        "an animation's label is a clause",
        NAMES,
        '(keyword != "animate").then_some(b)',
        "Some(b)",
    ),
    (
        "a statement's clause is judged as the declaration's",
        NAMES,
        "                Read::Nested(word, block) => clause(written, Some((word, block))),\n",
        "                Read::Nested(..) => clause(written, None),\n",
    ),
    (
        "a statement's clause is one that the declaration takes",
        NAMES,
        "self.sets_a_clause(stmts[i], next, |head| self.names_nothing(head));",
        "self.sets_a_clause(stmts[i], next, |head| self.is_no_name(head));",
    ),
    (
        "`release(held) { .. }` in a statement's block is a call",
        NAMES,
        "                names(*callee) && !is_right\n",
        "                names(*callee)\n",
    ),
    (
        "a block of code is told of a value",
        CHECK,
        "    let is_a_block = crate::policy::block_of(written.head);\n",
        "    let is_a_block = crate::policy::block_of(written.head).filter(|_| false);\n",
    ),
    (
        "a name in quotes is read with them",
        POLICY,
        ".filter(is_no_text)).unwrap_or(value);\n",
        ".filter(is_no_text).filter(|_| false)).unwrap_or(value);\n",
    ),
    (
        "a text in quotes is said to be a name",
        CHECK,
        "        is_a_label || workspace.resolve(unit, name) != crate::resolve::Resolution::Unresolved\n",
        "        true || is_a_label || workspace.resolve(unit, name) != crate::resolve::Resolution::Unresolved\n",
    ),
    (
        "two texts are one",
        CHECK,
        ".filter(|v| !v.contains('\"'));\n    let is_a_block",
        ";\n    let is_a_block",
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
