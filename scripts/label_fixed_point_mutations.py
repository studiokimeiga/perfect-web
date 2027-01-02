#!/usr/bin/env python3
"""Mutation controls for "A label is followed to its fixed point, past an
early return and through a function value".

Each mutant undoes one piece: the rounds that reach the fixed point, a
binding's join, what a type says of a payload, what a way out tells the rest
of its block and a loop's next turn, what a value may do and everything it is
read through, what is a call, which of a helper's parameters its log is told,
what a function hands and is handed, what comes back to it, and markup a
secret decides. The tests in `labels_fixed_point.rs` must then fail.

Run from the repository root; `just e14-label-fixed-point` records the
output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a binding keeps the first label it was given",
        LABELS,
        "            .and_modify(|(held, _)| *held = held.join(&label))\n",
        "",
    ),
    (
        "an annotation hides what the value carries",
        LABELS,
        "                            me.carry(binder, sigs.label(resolved), body.expr_span(id));\n",
        "                            me.carry(binder, sigs.label(resolved), body.expr_span(id));\n"
        "                            if !sigs.label(resolved).is_public() { continue; }\n",
    ),
    (
        "a payload's type says nothing",
        LABELS,
        "            .map(|t| self.sigs.label(t))\n"
        "            .unwrap_or_default()\n"
        "    }\n"
        "\n"
        "    /// **The label of what a body makes**",
        "            .map(|_| Label::public())\n"
        "            .unwrap_or_default()\n"
        "    }\n"
        "\n"
        "    /// **The label of what a body makes**",
    ),
    (
        "a `return` tells nothing",
        LABELS,
        "                    let bare = is_return(body, *s) && i + 1 == stmts.len();\n"
        "                    if bare || (i > 0 && is_return(body, stmts[i - 1])) {\n",
        "                    let bare = is_return(body, *s) && i + 1 == stmts.len();\n"
        "                    if false && (bare || (i > 0 && is_return(body, stmts[i - 1]))) {\n",
    ),
    (
        "a `?` tells what was tried, and not that it was",
        LABELS,
        "                also(&mut left, pc);\n"
        "                left = deeper(&left, &self.label(body, *value), *value);\n",
        "                left = deeper(&left, &self.label(body, *value), *value);\n",
    ),
    (
        "a branch's way out tells its own block alone",
        LABELS,
        "                also(&mut left, &self.under(body, *then, &inner, out));\n",
        "                self.under(body, *then, &inner, out);\n",
    ),
    (
        "an arm's way out tells its own block alone",
        LABELS,
        "                    also(&mut left, &self.under(body, a.body, &inner, out));\n",
        "                    self.under(body, a.body, &inner, out);\n",
    ),
    (
        "a loop's next turn is not told",
        LABELS,
        "                if !turn.0.flows_into(&inner.0) {\n",
        "                if false && !turn.0.flows_into(&inner.0) {\n",
    ),
    (
        "what follows a loop is not told",
        LABELS,
        "                also(&mut left, &turn);\n",
        "",
    ),
    (
        "a function value's way out leaves the body",
        LABELS,
        "                for c in body.children(id) {\n"
        "                    self.under(body, c, pc, out);\n"
        "                }\n",
        "                for c in body.children(id) {\n"
        "                    also(&mut left, &self.under(body, c, pc, out));\n"
        "                }\n",
    ),
    (
        "a lambda given to a call leaves the body",
        LABELS,
        "                    self.under(body, lambda, &inner, out);\n",
        "                    let told = self.under(body, body.children(lambda)[0], &inner, out);\n"
        "                    also(&mut left, &told);\n",
    ),
    (
        "a piped value is not given",
        LABELS,
        "        let first = self.piped.get(&call).copied().or(receiver);\n",
        "        let first = receiver;\n",
    ),
    (
        "no callee reads a function's answer",
        LABELS,
        "        !answer.is_some_and(|t| {\n",
        "        false && !answer.is_some_and(|t| {\n",
    ),
    (
        "every callee reads a function's answer",
        LABELS,
        "        !answer.is_some_and(|t| {\n",
        "        true || !answer.is_some_and(|t| {\n",
    ),
    (
        "an address carries nothing",
        LABELS,
        "            Expr::Address { args, .. } => args\n"
        "                .iter()\n",
        "            Expr::Address { args, .. } => args\n"
        "                .iter()\n"
        "                .take(0)\n",
    ),
    (
        "the rounds stop at eight",
        LABELS,
        "        loop {\n"
        "            let before = me.state();\n",
        "        for _ in 0..8 {\n"
        "            let before = me.state();\n",
    ),
    (
        "an answer from an earlier round is kept",
        LABELS,
        "            let before = me.state();\n"
        "            me.forget();\n",
        "            let before = me.state();\n",
    ),
    (
        "a later argument is not told",
        LABELS,
        "                        let cur = deeper(pc, &left.0, left.1);\n"
        "                        also(&mut left, &self.under(body, c, &cur, out));\n",
        "                        let cur = pc.clone();\n"
        "                        also(&mut left, &self.under(body, c, &cur, out));\n",
    ),
    (
        "a function value's early answer is not in what it makes",
        LABELS,
        "            Expr::Lambda { body: inner, .. } => self.value_of_body(body, *inner),\n",
        "            Expr::Lambda { body: inner, .. } => self.label(body, *inner),\n",
    ),
    (
        "a binding holds no function",
        LABELS,
        "                Some(b) => self.functions.get(&b).cloned().unwrap_or_default(),\n",
        "                Some(_) => Function::default(),\n",
    ),
    (
        "a name bound by a pattern holds no function",
        LABELS,
        "                        me.bind(body, Binder::Pattern(q), from, span);\n",
        "                        let l = me.label(body, from).join(&me.typed(Binder::Pattern(q)));\n"
        "                        me.carry(Binder::Pattern(q), l, span);\n",
    ),
    (
        "an assignment gives no function",
        LABELS,
        "                me.bind(body, b, *rhs, body.expr_span(id));\n",
        "                let l = me.label(body, *rhs);\n"
        "                me.carry(b, l, body.expr_span(id));\n",
    ),
    (
        "which function a secret had assigned is not told",
        LABELS,
        "                        chosen: when,\n",
        "                        chosen: Label::public(),\n",
    ),
    (
        "which function a secret chose is not told",
        LABELS,
        "            chosen: f.chosen.join(&self.label(body, by)),\n",
        "            chosen: f.chosen.join(&self.label(body, by)).beyond(&self.label(body, by)),\n",
    ),
    (
        "a branch gives no function",
        LABELS,
        "                chosen_by(any(&mut std::iter::once(*then).chain(*els)), *cond)\n",
        "                chosen_by(any(&mut std::iter::once(*then).chain(*els).take(0)), *cond)\n",
    ),
    (
        "an arm gives no function",
        LABELS,
        "                chosen_by(any(&mut arms.iter().map(|a| a.body)), *scrutinee)\n",
        "                chosen_by(any(&mut arms.iter().map(|a| a.body).take(0)), *scrutinee)\n",
    ),
    (
        "a record holds no function",
        LABELS,
        "            Expr::Record { fields, .. } => any(&mut fields.iter().map(|f| f.value)),\n",
        "",
    ),
    (
        "a list holds no function",
        LABELS,
        "            Expr::List { items } => any(&mut items.iter().copied()),\n",
        "",
    ),
    (
        "what a call makes holds nothing it was given",
        LABELS,
        "            return any(&mut site.given.iter().map(|g| g.value))\n",
        "            return any(&mut site.given.iter().map(|g| g.value).take(0))\n",
    ),
    (
        "what a lambda does is not read",
        LABELS,
        "                let done = self.does(body, *inner).join(&self.answers(body, *inner));\n",
        "                let done = self.answers(body, *inner);\n",
    ),
    (
        "what a lambda answers is not read",
        LABELS,
        "                let done = self.does(body, *inner).join(&self.answers(body, *inner));\n",
        "                let done = self.does(body, *inner);\n",
    ),
    (
        "what a declaration answers is not read",
        CHECK,
        "            let answered = any(&mut answers().map(|at| labels.answers(body, at)));\n",
        "            let answered = crate::labels::Function::default();\n",
    ),
    (
        "a function answered early is not read",
        LABELS,
        "    pub fn answers(&self, body: &Body, root: ExprId) -> Function {\n"
        "        ways_out(body, root)\n"
        "            .into_iter()\n",
        "    pub fn answers(&self, body: &Body, root: ExprId) -> Function {\n"
        "        ways_out(body, root)\n"
        "            .into_iter()\n"
        "            .take(0)\n",
    ),
    (
        "a nested function's surroundings hold no function",
        LABELS,
        "                    ..held.unwrap_or_default()\n",
        "                    ..held.map(|_| Function::default()).unwrap_or_default()\n",
    ),
    (
        "a nested function calls nothing its parent was given",
        LABELS,
        "            given: done.around,\n"
        "            around: done.around && self.nested,\n"
        "            ..done\n",
        "            given: false,\n"
        "            around: false,\n"
        "            ..done\n",
    ),
    (
        "a parameter is no function that was given",
        LABELS,
        "            me.functions.insert(Binder::Param(i), given_one());\n",
        "",
    ),
    (
        "a lambda's parameter is no function that was given",
        LABELS,
        "                        me.functions.insert(b, given_one());\n",
        "                        let _ = b;\n",
    ),
    (
        "a member read as a field is no call of it",
        LABELS,
        "                    Some(crate::infer::MemberRead::Member(Some(sig))) if !sig.is_field() => {\n"
        "                        site(",
        "                    Some(crate::infer::MemberRead::Member(Some(sig)))\n"
        "                        if !sig.is_field() && sig.path.is_empty() =>\n"
        "                    {\n"
        "                        site(",
    ),
    (
        "a bare pipe is no call",
        LABELS,
        "            } if !matches!(body.expr(*rhs), Expr::Call { .. }) => {\n"
        "                site(",
        "            } if body.children(*rhs).len() > 99 => {\n"
        "                site(",
    ),
    (
        "a query is no call",
        LABELS,
        "                let sig = self.declaration_named(modifiers.first()?)?;\n",
        "                let sig = self.declaration_named(modifiers.first()?).filter(|_| false)?;\n",
    ),
    (
        "a binding with a logger's name asks it",
        LABELS,
        "            } if asks_a_declaration(keyword) => {\n",
        "            } if asks_a_declaration(keyword) || keyword == \"use\" => {\n",
    ),
    (
        "a record's field is called as a declaration",
        LABELS,
        "            Some(sig) if !sig.is_field() => Callee::Declared(sig),\n",
        "            Some(sig) => Callee::Declared(sig),\n",
    ),
    (
        "a binding with a module's name is the module",
        LABELS,
        "            Expr::Name(_) | Expr::Field { .. } if self.types.lexical().unbound_path(body, id) => {\n",
        "            Expr::Name(_) | Expr::Field { .. } => {\n",
    ),
    (
        "a declaration logs by its written row alone",
        LABELS,
        "        let logs = done.logs || sig.effects.iter().any(|e| is_public_log(e));\n",
        "        let logs = sig.effects.iter().any(|e| is_public_log(e));\n",
    ),
    (
        "a level written by its path is another",
        LABELS,
        "        .is_some_and(|level| level == \"Public\" || level.ends_with(\".Public\"))\n",
        "        .is_some_and(|level| level == \"Public\")\n",
    ),
    (
        "a function that logs, handed to another, is no sink",
        LABELS,
        "                if !function.logs {\n"
        "                    continue;\n"
        "                }\n",
        "                if !function.logs || function.hands.is_public() {\n"
        "                    continue;\n"
        "                }\n",
    ),
    (
        "a function that gives what it holds to one that logs is no sink",
        LABELS,
        "                if fed.a_logger {\n"
        "                    // It gives",
        "                if fed.a_logger && function.hands.is_public() {\n"
        "                    // It gives",
    ),
    (
        "which function a secret chose is not told where it is handed on",
        LABELS,
        "                reaching.push((value, function.chosen));\n",
        "",
    ),
    (
        "a helper is told everything it is given",
        LABELS,
        "            return Label::public();\n"
        "        }\n"
        "        let stated",
        "            return label;\n"
        "        }\n"
        "        let stated",
    ),
    (
        "a helper's parameters reach no log",
        LABELS,
        "            .is_some_and(|r| r.contains(&at))\n",
        "            .is_some_and(|r| r.contains(&at) && r.is_empty())\n",
    ),
    (
        "what a helper's branch tells is not read",
        CHECK,
        "        if let Some((label, _)) = labels.condition(sink.at) {\n"
        "            told = told.join(label);\n"
        "        }\n",
        "",
    ),
    (
        "what a nested function logs reaches from no parameter",
        CHECK,
        "    if !decl.children.is_empty() {\n"
        "        return (0..decl.params.len()).collect();\n"
        "    }\n",
        "",
    ),
    (
        "a written row promises nothing",
        LABELS,
        "        if called && sig.effects.iter().any(|e| is_public_log(e)) {\n"
        "            return label;\n"
        "        }\n",
        "",
    ),
    (
        "a key a helper states is told to its log",
        LABELS,
        "        label.beyond(&stated)\n",
        "        let _ = stated;\n"
        "        label\n",
    ),
    (
        "what a body hands a function it was given is not told",
        LABELS,
        "                    .chain(std::iter::once((hands.clone(), site.named)))\n",
        "",
    ),
    (
        "what a callee hands a named function is not told",
        LABELS,
        "                    handed: Some((site.named, callee.hands.clone())),\n",
        "                    handed: None,\n",
    ),
    (
        "a callee's callee hands nothing",
        LABELS,
        "            if passed.is_empty() {\n"
        "                continue;\n"
        "            }\n",
        "            if passed.len() < 99 {\n"
        "                continue;\n"
        "            }\n",
    ),
    (
        "a function called where a secret says is handed nothing",
        LABELS,
        "            let told = |l: Label| match self.condition(site.at) {\n"
        "                Some((c, _)) => l.join(c),\n"
        "                None => l,\n"
        "            };\n",
        "            let told = |l: Label| l;\n",
    ),
    (
        "what one function hands another beside it is not told",
        LABELS,
        "                    .map(|i| (answers[i].join(&gives[i].hands), given[i].value))\n",
        "                    .map(|i| (answers[i].clone(), given[i].value))\n",
    ),
    (
        "a callee that supplies a logger supplies none",
        LABELS,
        "                a_logger: callee.hands_a_logger\n"
        "                    ||",
        "                a_logger: false\n"
        "                    ||",
    ),
    (
        "a lambda's parameter is given no function",
        LABELS,
        "                    self.hold(b, held.clone());\n",
        "                    let _ = &held;\n",
    ),
    (
        "an answer never comes back",
        LABELS,
        "                if back {\n",
        "                if back && at > 99 {\n",
    ),
    (
        "an answer comes back as every parameter",
        LABELS,
        "        answer.type_parameter().is_some() && mentions(taken, answer)\n",
        "        answer.type_parameter().is_some() || mentions(taken, answer)\n",
    ),
    (
        "an answer never comes by way of another function",
        LABELS,
        "        for _ in given {\n"
        "            for i in 0..given.len() {\n",
        "        for _ in given.iter().take(0) {\n"
        "            for i in 0..given.len() {\n",
    ),
    (
        "markup a secret decides is rendered",
        CHECK,
        "        let Some((decided, cause)) = labels.condition(id) else {\n",
        "        let Some((decided, cause)) = labels.condition(id).filter(|_| false) else {\n",
    ),
    (
        "what a declaration's clauses do is not its work",
        CHECK,
        "            let does = any(&mut body.work().map(|at| labels.does(body, at)));\n",
        "            let does = any(&mut answers().take(1).map(|at| labels.does(body, at)));\n",
    ),
    (
        "the function an `acquire` makes is not read",
        CHECK,
        "            let answered = any(&mut answers().map(|at| labels.answers(body, at)));\n",
        "            let answered = any(&mut answers().take(1).map(|at| labels.answers(body, at)));\n",
    ),
    (
        "a `release` is given no function",
        LABELS,
        "                let function = me.answers(body, acquired);\n"
        "                me.hold(binder, function);\n",
        "",
    ),
    (
        "a `return` in a held resource leaves what holds it",
        LABELS,
        "            } if keyword == \"resource\" => {\n",
        "            } if false && keyword == \"resource\" => {\n",
    ),
    (
        "a failure in a held resource tells nothing after it",
        LABELS,
        "                    for (at, value) in tries(body, s) {\n",
        "                    for (at, value) in tries(body, s).into_iter().take(0) {\n",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "labels_fixed_point"],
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
        # A mutant that does not build shows nothing about the tests.
        if not built:
            verdict = "INVALID (does not build)"
            survivors += 1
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
