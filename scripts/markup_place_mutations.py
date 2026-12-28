#!/usr/bin/env python3
"""Mutation controls for ADR-0472: markup is a line of its view.

Each mutant undoes one part of it: where markup may stand, what a choice of
markup is told, which line of a view is shown nowhere, and that one mistake is
told once. Each must fail `compiler/pw-core/tests/markup_place.rs` or
`compiler/pw-core/tests/habits.rs`, at an `assert`.

Run from the repository root. The source is restored after every mutant,
whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / "compiler/pw-core/src"
RULE = CORE / "markup_place.rs"
CHECK = CORE / "check.rs"
POLICY = CORE / "policy.rs"

# The rule's own tests first, which fail most.
SUITES = [
    ("markup_place", ROOT / "compiler/pw-core/tests/markup_place.rs"),
    ("habits", ROOT / "compiler/pw-core/tests/habits.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "markup in a value is not looked for",
        RULE,
        "        place.in_a_value(&mut out);\n",
        "",
    ),
    (
        "a line that is no markup is not looked for",
        RULE,
        "        place.shown_nowhere(&mut out);\n",
        "",
    ),
    (
        "a line of a view is no place for markup",
        RULE,
        "                || self.lines.contains(&e)\n",
        "",
    ),
    (
        "an operand is told as a value too",
        RULE,
        "                || parent.is_some_and(|p| self.operands_of(*p).contains(&e))\n",
        "",
    ),
    (
        "a block in a view holds no lines",
        RULE,
        "                blocks.push(line);\n",
        "",
    ),
    (
        "a page's own block is a view's",
        RULE,
        "let own = block == body.root && decl.kind != DeclKind::View;",
        "let own = false;",
    ),
    (
        "markup in a page's own block is in no place",
        RULE,
        "                    is_markup(line)\n                        || is_return(body, line)",
        "                    is_return(body, line)",
    ),
    (
        "a `return` in a page's own block is not told",
        RULE,
        "                        || is_return(body, line)\n",
        "",
    ),
    (
        "a page's `view` shows nothing",
        RULE,
        "                _ if is_a_view => true,\n",
        "",
    ),
    (
        "text in a page's own block, beside its markup, is not told",
        RULE,
        "                        || shows_some && is_text(line) && is_its_own\n",
        "",
    ),
    (
        "a call's block in a page's own block is text",
        RULE,
        "shows_some && is_text(line) && is_its_own\n",
        "shows_some && is_text(line)\n",
    ),
    (
        "what a `materialize` with no markup gives is told",
        RULE,
        "                        || shows_some && is_text(line)",
        "                        || is_text(line)",
    ),
    (
        "a value in a page's own block is not told",
        RULE,
        "Expr::Interpolated { .. } | Expr::Block { .. } => true,\n        _ => false,",
        "Expr::Interpolated { .. } => true,\n        _ => false,",
    ),
    (
        "a call's block is lines of the view",
        RULE,
        "                false => is_its_own,\n",
        "                false => true,\n",
    ),
    (
        "two values in braces on one line are one and its block",
        RULE,
        "                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. }\n            )\n        };\n        let Some(before)",
        "                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. } | Expr::Block { .. }\n            )\n        };\n        let Some(before)",
    ),
    (
        "a page's `view` is a word",
        RULE,
        "                _ if heads_one || within(&clauses, &body.expr_span(line)) => false,\n",
        "                _ if within(&clauses, &body.expr_span(line)) => false,\n",
    ),
    (
        "a clause is a line",
        RULE,
        "                _ if heads_one || within(&clauses, &body.expr_span(line)) => false,\n",
        "                _ if heads_one => false,\n",
    ),
    (
        "clauses are not in order",
        RULE,
        "    clauses.sort_by_key(|at| at.start);\n",
        "    clauses.sort_by_key(|at| std::cmp::Reverse(at.start));\n",
    ),
    (
        "a clause a view does not read is told nothing",
        RULE,
        "        place.clauses_in_place(&mut out.found);\n",
        "",
    ),
    (
        "a clause in a block of its own is the view's",
        RULE,
        "self.clauses.iter().filter(|c| heads.contains(&c.1.start));",
        "self.clauses.iter().filter(|_| !heads.is_empty());",
    ),
    (
        "a clause in a page's own block is told nothing",
        RULE,
        "        let shown = self.lines.iter().chain([&self.body.root]);\n",
        "        let shown = self.lines.iter();\n",
    ),
    (
        "a block on the next line is a call's",
        RULE,
        "            .is_none_or(|t| t.contains(['\\n', ';', ',']))",
        "            .is_none_or(|t| t.contains([';', ',']))",
    ),
    (
        "a function's lines are a view's",
        RULE,
        "Vec::from_iter(shows(decl.kind).then_some(body.root))",
        "Vec::from_iter(Some(body.root))",
    ),
    (
        "the innermost choice is told, and not the outermost",
        RULE,
        "            if self.is_a_choice(at) {\n                choice = Some(at);",
        "            if self.is_a_choice(at) && choice.is_none() {\n                choice = Some(at);",
    ),
    (
        "a value ends at no markup",
        RULE,
        "            let ends = matches!(self.body.expr(up), Expr::Template { .. })\n                || self.lines",
        "            let ends = self.lines",
    ),
    (
        "a value ends at no line",
        RULE,
        "                || self.lines.contains(&at)\n                || up == self.body.root;",
        "                || up == self.body.root;",
    ),
    (
        "an `if` is no choice",
        RULE,
        "            Expr::If { .. } | Expr::Match { .. } | Expr::For { .. } => true,",
        "            Expr::Match { .. } | Expr::For { .. } => true,",
    ),
    (
        "a `match` is no choice",
        RULE,
        "            Expr::If { .. } | Expr::Match { .. } | Expr::For { .. } => true,",
        "            Expr::If { .. } | Expr::For { .. } => true,",
    ),
    (
        "a `for` is no choice",
        RULE,
        "            Expr::If { .. } | Expr::Match { .. } | Expr::For { .. } => true,",
        "            Expr::If { .. } | Expr::Match { .. } => true,",
    ),
    (
        "a `map` over a list is no choice",
        RULE,
        "                matches!(self.body.expr(*callee), Expr::Field { .. })\n                    && args",
        "                false\n                    && args",
    ),
    (
        "each side of a choice is told",
        RULE,
        "            if !told.insert(value) || self.is_told",
        "            if !told.insert(e) || self.is_told",
    ),
    (
        "markup in `div { .. }` is told too",
        RULE,
        " || self.is_told_of_its_block(value) {",
        " {",
    ),
    (
        "markup in a block that a page runs is told nothing",
        RULE,
        "self.lines.contains(line) && self.is_nowhere(*line)",
        "self.is_nowhere(*line)",
    ),
    (
        "a block is told where none can stand",
        RULE,
        ".filter(|c| is_shown && *c == value)",
        ".filter(|c| *c == value)",
    ),
    (
        "a block is told to a value around the choice",
        RULE,
        ".filter(|c| is_shown && *c == value)",
        ".filter(|_| is_shown)",
    ),
    (
        "a line of a view is no place for a block",
        RULE,
        "self.lines.contains(&value) || self.in_braces.contains(&value);",
        "self.in_braces.contains(&value);",
    ),
    (
        "an element's braces are no place for a block",
        RULE,
        "self.lines.contains(&value) || self.in_braces.contains(&value);",
        "self.lines.contains(&value);",
    ),
    (
        "a choice is told at the whole of it",
        RULE,
        "        start..start + letters\n",
        "        start..start + letters.max(self.body.expr_span(choice).len())\n",
    ),
    (
        "an `if` with no `else` is told one",
        RULE,
        "els.map_or(\"\", |_| \"{:else}..\")",
        "els.map_or(\"{:else}..\", |_| \"{:else}..\")",
    ),
    (
        "an `else` is left out of what is told",
        RULE,
        "els.map_or(\"\", |_| \"{:else}..\")",
        "els.map_or(\"\", |_| \"\")",
    ),
    (
        "the source's condition is not said",
        RULE,
        "{{#if {}}}..{otherwise}{{/if}}\", self.text(*cond))",
        "{{#if {}}}..{otherwise}{{/if}}\", self.text(*cond).replace(|_| true, \"\"))",
    ),
    (
        "a condition is said again however long it is",
        RULE,
        "written.len() <= 40 &&",
        "written.len() <= 4000 &&",
    ),
    (
        "a condition of two lines is said again",
        RULE,
        " && !written.contains('\\n')).then_some(written)",
        ").then_some(written)",
    ),
    (
        "the cases of one arm are read from the last",
        RULE,
        "            Pattern::Or(each) => each.iter().flat_map(|p| self.each_of(*p)).collect(),",
        "            Pattern::Or(each) => each.iter().rev().flat_map(|p| self.each_of(*p)).collect(),",
    ),
    (
        "one case of an arm is asked for",
        RULE,
        "            Pattern::Or(each) => each.iter().flat_map(|p| self.each_of(*p)).collect(),",
        "            Pattern::Or(each) => each.iter().take(1).flat_map(|p| self.each_of(*p)).collect(),",
    ),
    (
        "a `match` on `true` is told what `true` equals",
        RULE,
        "                (_, \"true\") => of.clone(),\n",
        "",
    ),
    (
        "a `match` on `false` is told its opposite",
        RULE,
        "                (_, \"false\") => format!(\"!{alone}\"),",
        "                (_, \"false\") => of.clone(),",
    ),
    (
        "a sign before two values is the first one's",
        RULE,
        "                (_, \"false\") => format!(\"!{alone}\"),",
        "                (_, \"false\") => format!(\"!{of}\"),",
    ),
    (
        "a sign before a sign is written with none between",
        RULE,
        "            Expr::Binary { .. } | Expr::Unary { .. } => format!(\"({of})\"),",
        "            Expr::Binary { .. } => format!(\"({of})\"),",
    ),
    (
        "a `match` on a text is told that no value is left",
        RULE,
        "                (Pattern::Literal(_), other) => format!(\"{alone} == {other}\"),\n",
        "",
    ),
    (
        "a case that holds a value to compare is written as it stands",
        RULE,
        "                let case = match args.iter().all(is_plain) {",
        "                let case = match true {",
    ),
    (
        "a case's name for what it holds is not said",
        RULE,
        "                let case = match args.iter().all(is_plain) {",
        "                let case = match args.is_empty() {",
    ),
    (
        "an `Option` of markup is told as a list of it",
        RULE,
        "                    Some((of, Builtin::Option)) => (",
        "                    Some((of, Builtin::Result)) => (",
    ),
    (
        "a `for` over an `Option` is told as one over a list",
        RULE,
        "            Expr::For { iterable, .. } if self.is_an_option(*iterable) => (",
        "            Expr::For { iterable, .. } if false && self.is_an_option(*iterable) => (",
    ),
    (
        "a list whose type is not known is told nothing of a list",
        RULE,
        "                    None if name == \"map\" => list(\"a list of markup is no value\"),\n",
        "",
    ),
    (
        "a function's markup is told as a view's",
        RULE,
        "if !shows(self.decl.kind) {\n            let name",
        "if false {\n            let name",
    ),
    (
        "markup in braces is told as any value is",
        RULE,
        "        } else if self.in_braces.contains(&value) && e == value {",
        "        } else if false {",
    ),
    (
        "a `let` of markup is told as any value is",
        RULE,
        "        } else if matches!(self.body.expr(value), Expr::Let { .. }) {",
        "        } else if false {",
    ),
    (
        "a prop that is markup is told as an attribute's",
        RULE,
        "        } else if self.props.contains(&value) {",
        "        } else if false {",
    ),
    (
        "any element's attribute is a prop",
        RULE,
        "                        true => props.extend(given),\n                        false => attributes.extend(given),",
        "                        _ => props.extend(given),",
    ),
    (
        "an attribute that is markup is told as any value is",
        RULE,
        "        } else if self.attributes.contains(&value) && !is_a_handler {",
        "        } else if false {",
    ),
    (
        "a handler that is markup is told as an attribute",
        RULE,
        "self.attributes.contains(&value) && !is_a_handler {",
        "self.attributes.contains(&value) {",
    ),
    (
        "a value whose markup is told is told too",
        RULE,
        "            _ => !self.holds_markup(line),",
        "            _ => true,",
    ),
    (
        "a value that stands on a line is told nothing",
        RULE,
        "            _ => !self.holds_markup(line),",
        "            _ => false,",
    ),
    (
        "a body not written yet is told",
        RULE,
        "            Expr::Name(name) => name != \"todo\",",
        "            Expr::Name(_) => true,",
    ),
    (
        "`()` is told",
        RULE,
        "            Expr::Literal(Literal::Unit)\n            | Expr::Let { .. }",
        "            Expr::Let { .. }",
    ),
    (
        "a `let` on a line is shown nowhere",
        RULE,
        "            Expr::Literal(Literal::Unit)\n            | Expr::Let { .. }",
        "            Expr::Let { .. } => true,\n            Expr::Literal(Literal::Unit)",
    ),
    (
        "what a view provides is shown nowhere",
        RULE,
        "                op: BinOp::Assign, ..\n            } => false,",
        "                op: BinOp::Assign, ..\n            } => true,",
    ),
    (
        "two on one line of the source are two",
        RULE,
        "                self.on_one_line(whole.end..next.start).is_some()\n",
        "                self.on_one_line(whole.end..next.start).is_some() && false\n",
    ),
    (
        "two lines of the source are one",
        RULE,
        "        let is_one = !written.contains(['\\n', ';', '<', '{', '}']);",
        "        let is_one = !written.contains([';', '<', '{', '}']);",
    ),
    (
        "two that a `;` parts are one",
        RULE,
        "        let is_one = !written.contains(['\\n', ';', '<', '{', '}']);",
        "        let is_one = !written.contains(['\\n', '<', '{', '}']);",
    ),
    (
        "text ends at its last value",
        RULE,
        "                at = whole.start..whole.end + rest.len();\n",
        "                at = whole.start..whole.end;\n",
    ),
    (
        "a comment after a text is text",
        RULE,
        "rest.find(['\\n', ';', '<', '{', '}', '/']);",
        "rest.find(['\\n', ';', '<', '{', '}']);",
    ),
    (
        "what `return` gives is told as text",
        RULE,
        "            is_one |= is_return(self.body, line);\n",
        "",
    ),
    (
        "a name that is markup is told to be shown nowhere",
        RULE,
        "self.is_nowhere(*e) && !is_markup(*e))",
        "self.is_nowhere(*e))",
    ),
    (
        "a value on a line of text is written with no braces",
        RULE,
        "            _ => format!(\"{{{written}}}\"),\n",
        "            _ => written,\n",
    ),
    (
        "a word on a line of text is written in braces",
        RULE,
        "            Expr::Name(_) if self.is_a_word(line) => self.written(self.whole(line)),\n",
        "",
    ),
    (
        "`Total: {name}` on a line of text is written in braces",
        RULE,
        "            Expr::Record { .. } => written,\n",
        "",
    ),
    (
        "the braces of a value are left out of its line",
        RULE,
        "            && self.body.children(block).len() == 1\n        {\n            at =",
        "            && self.body.children(block).is_empty()\n        {\n            at =",
    ),
    (
        "any word with a block is an element",
        RULE,
        "                if ELEMENTS.contains(&n.as_str()) ||",
        "                if !ELEMENTS.is_empty() ||",
    ),
    (
        "no word with a block is an element",
        RULE,
        "                if ELEMENTS.contains(&n.as_str()) ||",
        "                if ELEMENTS.is_empty() ||",
    ),
    (
        "a call with a block is told as one with none",
        RULE,
        "            Expr::Call { .. } if self.blocks.contains_key(&line) => {",
        "            Expr::Call { .. } if false && self.blocks.contains_key(&line) => {",
    ),
    (
        "what an element's block holds is told too",
        RULE,
        " || within(&placed.elements, at)",
        "",
    ),
    (
        "a line too long to say again is said to be nothing",
        RULE,
        "                    None => format!(\"this line {NOWHERE}\"),",
        "                    None => format!(\"`` {NOWHERE}\"),",
    ),
    (
        "a `return` is told as a name is",
        RULE,
        "            _ if is_return(self.body, line) => return habit(\"return <\"),\n",
        "",
    ),
    (
        "an `if` with no `else` is told an element",
        RULE,
        "                cond, els: None, ..\n            } => {\n                let cond = self.text(*cond);\n                return",
        "                cond, els: None, ..\n            } if false => {\n                let cond = self.text(*cond);\n                return",
    ),
    (
        "a function on a line is told an element",
        RULE,
        "            Expr::Lambda { .. } => return \"leave it out, or name it with `let`\".to_string(),\n",
        "",
    ),
    (
        "a transition on a line is told an element",
        RULE,
        "            } => return \"leave it out\".to_string(),",
        "            } if false => return \"leave it out\".to_string(),",
    ),
    (
        "a text is told in braces though it need not be",
        RULE,
        "text.len() <= 40 && is_plain(&text)",
        "text.len() <= 1 && is_plain(&text)",
    ),
    (
        "a text with a `<` is told as it stands",
        RULE,
        "!t.contains(['\\n', '<', '{', '}', '&', '\\\\'])",
        "!t.contains(['\\n', '{', '}', '&', '\\\\'])",
    ),
    (
        "a list on a line is told an element",
        RULE,
        "            (Some(Builtin::List), _) => habit(\"{list}\"),\n",
        "",
    ),
    (
        "an `Option` on a line is told an element",
        RULE,
        "                format!(\"take it apart: `{}`\", self.taken_apart(line))",
        "                element()",
    ),
    (
        "a call that gives nothing is told an element",
        RULE,
        "            (_, Some(Primitive::Unit)) if is_call => in_a_handler,\n",
        "",
    ),
    (
        "a value with no text form is told an element",
        RULE,
        "            _ => \"write what it holds in an element: a field of it, or a `String` made from it\"\n                .to_string(),",
        "            _ => element(),",
    ),
    (
        "an opaque text on a line is told to have no text form",
        RULE,
        ") && !crate::routes::is_text(self.sigs, &ty)",
        ")",
    ),
    (
        "text with a value in it is told as a record alone",
        RULE,
        "            c if c == crate::codes::UNRESOLVED_TYPE.id => begins(&lines, at),\n",
        "",
    ),
    (
        "a word nobody declared is told twice",
        RULE,
        "                placed.words.contains(&(at.start, at.end))",
        "                false",
    ),
    (
        "a word nobody declared is told on no line",
        RULE,
        "                placed.words.contains(&(at.start, at.end))",
        "                true",
    ),
    (
        "a name in braces is a word",
        RULE,
        " && self.own_braces(line).is_none()\n    }",
        "\n    }",
    ),
    (
        "a word in a page's `view { .. }` is a name",
        RULE,
        "!before.trim_end().ends_with(\"view\")",
        "!before.is_empty()",
    ),
    (
        "a value that holds markup is told to have no text form",
        RULE,
        "                holds(at, &held) || placed.named.contains(&(at.start, at.end))",
        "                placed.named.contains(&(at.start, at.end))",
    ),
    (
        "no value is told to have no text form",
        RULE,
        "                holds(at, &held) || placed.named.contains(&(at.start, at.end))",
        "                true",
    ),
    (
        "a name that is markup is told to have no text form",
        RULE,
        "                holds(at, &held) || placed.named.contains(&(at.start, at.end))",
        "                holds(at, &held)",
    ),
    (
        "a `for` over an `Option` is told so twice",
        RULE,
        "                    out.named.insert((at.start, at.end));\n",
        "                    let _ = at;\n",
    ),
    (
        "a `map` over markup is told to be no member",
        RULE,
        "                crate::codes::UNKNOWN_MEMBER.id,\n                crate",
        "                crate",
    ),
    (
        "a `map` over an `Option` is told to be absent",
        RULE,
        "                crate::codes::OPTION_USED_AS_VALUE.id,\n",
        "",
    ),
    (
        "a `map` over markup is told to have no type",
        RULE,
        "                crate::codes::MEMBER_RECEIVER_UNTYPED.id,\n",
        "",
    ),
    (
        "a row given to `.map` is told to have no type",
        RULE,
        "                        && placed.rows.contains(&at.start)",
        "                        && false",
    ),
    (
        "no row is told to have no type",
        RULE,
        "                        && placed.rows.contains(&at.start)",
        "                        && true",
    ),
    (
        "a row of another list is one of markup",
        RULE,
        "                    let uses = uses.filter(|at| all.start <= at.start && at.end <= all.end);\n",
        "                    let _ = all;\n",
    ),
    (
        "no mistake in a value's markup is told",
        RULE,
        "                within(&heads, at) && begins(&heads, at)\n",
        "                within(&heads, at)\n",
    ),
    (
        "a prop that is markup is told as computed too",
        RULE,
        "            c if c == crate::codes::VIEW_ELEMENT.id => holds(at, &held),\n",
        "",
    ),
    (
        "a line with a mistake of its own is told of both",
        RULE,
        "    found.retain(|d| d.code != nowhere || !holds(&d.primary_span, &others));\n",
        "    let _ = others;\n",
    ),
    (
        "a warning on a line hides that it is shown nowhere",
        RULE,
        "        d.code != nowhere && d.severity == Severity::Error\n",
        "        d.code != nowhere\n",
    ),
    (
        "a signal a choice reads is told to be read once",
        RULE,
        "in_order([&lines[..], &heads].concat())",
        "in_order([&lines[..], &[]].concat())",
    ),
    (
        "a signal on a line shown nowhere is told to be read once",
        RULE,
        "in_order([&lines[..], &heads].concat())",
        "heads.clone()",
    ),
    (
        "no signal is told to be read once",
        RULE,
        "            c if c == crate::codes::SIGNAL_READ_WHERE_IT_CANNOT_CHANGE.id => within(&read, at),",
        "            c if c == crate::codes::SIGNAL_READ_WHERE_IT_CANNOT_CHANGE.id => true,",
    ),
    (
        "what a choice asks ends with its word",
        RULE,
        "        self.body.expr_span(asked).end\n",
        "        self.body.expr_span(asked).start\n",
    ),
    (
        "a choice in a choice asks nothing",
        RULE,
        "            if self.is_a_choice(e) {\n                out.heads",
        "            if self.is_a_choice(e) && e == value {\n                out.heads",
    ),
    (
        "no declaration is told",
        RULE,
        "            out.told.insert(id);\n",
        "            let _ = id;\n",
    ),
    (
        "the checks are not told what was said",
        CHECK,
        "            crate::markup_place::told_once(&mut out, &placed[i]);\n",
        "",
    ),
    (
        "a page that returns its markup is told that it has no title",
        CHECK,
        " || crate::markup_place::returns(body) {",
        " {",
    ),
    (
        "a view told of a line is told where it is shown too",
        CHECK,
        "composes(workspace, hirs, def).filter(|_| {\n",
        "composes(workspace, hirs, def).filter(|_| {\n                    true ||\n",
    ),
    (
        "a view is never told where it is shown",
        CHECK,
        "composes(workspace, hirs, def).filter(|_| {\n",
        "composes(workspace, hirs, def).filter(|_| {\n                    false &&\n",
    ),
    (
        "a `.map` in a choice is told that a list has none",
        RULE,
        "                within(&heads, at) && begins(&heads, at)\n",
        "                within(&held, at) && begins(&held, at)\n",
    ),
    (
        "a value of a line is not asked for a text form",
        RULE,
        "            let mut other = (!self.is_text(line)).then_some(line);\n",
        "            let mut other: Option<ExprId> = None;\n",
    ),
    (
        "a line's next values are not asked for one",
        RULE,
        "                other = other.or((!self.is_text(next)).then_some(next));\n",
        "",
    ),
    (
        "one value of a line is told as many are",
        RULE,
        "                _ if is_one => self.help_for_a_line(line),\n",
        "",
    ),
    (
        "an element that holds nothing is told an end",
        RULE,
        "match VOID_ELEMENTS.contains(&name.as_str()) {",
        "match false && VOID_ELEMENTS.contains(&name.as_str()) {",
    ),
    (
        "no element is told its end",
        RULE,
        "match VOID_ELEMENTS.contains(&name.as_str()) {",
        "match true || VOID_ELEMENTS.contains(&name.as_str()) {",
    ),
    (
        "a drawing with a block is a text",
        RULE,
        " || matches!(n.as_str(), \"svg\" | \"math\"))",
        ")",
    ),
    (
        "the brackets of a value are left out of its line",
        RULE,
        "            at = before.len()..self.src.len() - after.len();\n",
        "            let _ = (before, after);\n            break;\n",
    ),
    (
        "a number with a fraction has no text",
        RULE,
        "        is_written || !self",
        "        is_written && false || !self",
    ),
    (
        "the brackets of a value in braces are left out of its line",
        RULE,
        "            at = self.body.expr_span(block);\n",
        "            return self.body.expr_span(block);\n",
    ),
    (
        "an empty block after a word is its text",
        RULE,
        "(is_text && !self.body.children(block).is_empty())",
        "(is_text)",
    ),
    (
        "a text takes the block after it",
        RULE,
        "                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. }\n            )\n        };\n        let Some(before)",
        "                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. } | Expr::Literal(_)\n            )\n        };\n        let Some(before)",
    ),
    (
        "a call takes no block after it",
        RULE,
        "                Expr::Name(_) | Expr::Call { .. } | Expr::Field { .. }\n            )\n        };\n        let Some(before)",
        "                Expr::Name(_) | Expr::Field { .. }\n            )\n        };\n        let Some(before)",
    ),
    (
        "a `let`'s call takes no block after it",
        RULE,
        "                Expr::Let { init: Some(of), .. } => *of,\n                _ => *b,\n",
        "                _ => *b,\n",
    ),
    (
        "no value holds markup",
        RULE,
        "            for e in self.body.walk().into_iter().filter(|e| self.is_markup(*e)) {",
        "            for e in self.body.walk().into_iter().filter(|e| false && self.is_markup(*e)) {",
    ),
    (
        "only the markup itself holds it",
        RULE,
        "                    at = self.parents.get(&e).copied();\n                }\n            }\n            holding",
        "                    at = None;\n                    let _ = e;\n                }\n            }\n            holding",
    ),
    (
        "a hook is told to go to a component's body",
        POLICY,
        "(&[], \"an `unsafe.lifecycle` statement\")",
        "(&[], \"a component's body\")",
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
