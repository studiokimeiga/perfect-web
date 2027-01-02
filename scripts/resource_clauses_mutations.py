#!/usr/bin/env python3
"""Mutation controls for ADR-0251: a resource's clauses are held to PW2005.

Each mutant undoes one piece: the term roots walked; the `acquire` clause
holding its value, a clause's value dropped, and a statement's `release`
block's; the obligation a `release` clause owes, in each form, and only
where its `acquire` acquires; the clause it runs through, the releases and
bindings counted in it, an alias read in it; what an `acquire` clause binds
moving to its resource; and the label the diagnostic gives. And what a
clause's block is told: a failure dropped, a log a secret decides, a read
for each element, whose work it is, and whose its value is. The tests of
each must then fail.

Run from the repository root; `just e14-resource-clauses` records the
output. The source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
AFFINE = ROOT / "compiler/pw-core/src/affine.rs"
LEXICAL = ROOT / "compiler/pw-core/src/lexical.rs"
LABELS = ROOT / "compiler/pw-core/src/labels.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
ANNOTATIONS = ROOT / "compiler/pw-core/src/annotations.rs"
CONTEXTS = ROOT / "compiler/pw-core/src/contexts.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
EFFECTS = ROOT / "compiler/pw-core/src/effects.rs"
BOUNDED = ROOT / "compiler/pw-core/src/bounded.rs"

# (what is undone, file, anchor, replacement)
MUTANTS = [
    (
        "a clause's terms are not walked",
        AFFINE,
        "        .chain(decl.term_roots().map(|(_, r)| r.root))\n        .flat_map(|r| body.walk_from(r))\n",
        "        .chain(decl.term_roots().map(|(_, r)| r.root).filter(|_| false))\n        .flat_map(|r| body.walk_from(r))\n",
    ),
    (
        "an `acquire` clause holds nothing",
        AFFINE,
        "        if self.resource.contains(&at) {\n            return Some(",
        "        if false && self.resource.contains(&at) {\n            return Some(",
    ),
    (
        "a clause's value is the declaration's",
        AFFINE,
        "            None => at != self.body.root,\n",
        "            None => false,\n",
    ),
    (
        "a statement's `release` block holds its value",
        AFFINE,
        "matches!(self.body.expr(at), Expr::Block { .. }) && around(p).is_some_and(statement)\n",
        "false && matches!(self.body.expr(at), Expr::Block { .. }) && around(p).is_some_and(statement)\n",
    ),
    (
        "a release clause owes nothing",
        AFFINE,
        "        owned.extend(released_clauses(body, decl, sigs, &types, &reached));\n",
        "        let _ = released_clauses;\n",
    ),
    (
        "a declaration's release clause owes nothing",
        AFFINE,
        "        if r.context != Cx::Release {\n            continue;\n        }\n",
        "        if true || r.context != Cx::Release {\n            continue;\n        }\n",
    ),
    (
        "what a declared `release` is given is no one's",
        LEXICAL,
        "            if root.context == ExecutionContext::Release\n",
        "            if false && root.context == ExecutionContext::Release\n",
    ),
    (
        "a secret that is released is no secret",
        LABELS,
        "                me.carry(binder, l, at);\n",
        "                let _ = (l, at);\n",
    ),
    (
        "a statement's release clause owes nothing",
        AFFINE,
        "    for (binder, _, acquire) in types.lexical().released() {\n",
        "    for (binder, _, acquire) in types.lexical().released().filter(|_| false) {\n",
    ),
    (
        "a release owes what its acquire did not acquire",
        AFFINE,
        "            .find_map(|x| type_argument(x, \"resource.acquire\"))\n",
        "            .find_map(|x| type_argument(x, \"resource.acquire\").or(Some(\"MapHandle\".to_string())))\n",
    ),
    (
        "a release clause's obligation runs through the body",
        AFFINE,
        "        (paths.expr(clause), body.expr_span(clause))\n",
        "        (paths.expr(body.root), body.expr_span(body.root))\n",
    ),
    (
        "a release in a clause is not counted",
        AFFINE,
        "    let (mut out, mut given) = (Vec::new(), Vec::new());\n"
        "    let callees = body.callees();\n    for &id in reached {\n",
        "    let (mut out, mut given) = (Vec::new(), Vec::new());\n"
        "    let callees = body.callees();\n    for &id in &body.walk_from(body.root) {\n",
    ),
    (
        "a binding in a clause is not followed",
        AFFINE,
        "        let (stmts, at) = reached.iter().find_map(|&b| match body.expr(b) {\n",
        "        let (stmts, at) = body.walk_from(body.root).into_iter().find_map(|b| match body.expr(b) {\n",
    ),
    (
        "what an `acquire` clause binds does not move to its resource",
        AFFINE,
        "    for r in resource {\n        given_by(body, types, *r, &mut out);\n",
        "    for _ in resource {\n",
    ),
    (
        "an alias in a clause is not read",
        AFFINE,
        "    body.exprs().find_map(|(_, e, _)| match e {\n",
        "    body.walk_from(body.root).into_iter().map(|id| ((), body.expr(id), ())).find_map(|(_, e, _)| match e {\n",
    ),
    (
        "the label calls what a clause is given acquired here",
        AFFINE,
        "    let acquired = if a.clause.is_some() {\n",
        "    let acquired = if false && a.clause.is_some() {\n",
    ),
    (
        "a failure dropped in a declared clause is told to no one",
        ANNOTATIONS,
        "    for at in body.work() {\n",
        "    for at in [body.root] {\n",
    ),
    (
        "a clause's own value is dropped",
        ANNOTATIONS,
        "        let fate = if at == body.root { fate } else { Fate::Used };\n",
        "        let fate = if at == body.root { fate } else { Fate::Dropped };\n",
    ),
    (
        "what decides a log in a declared clause is not asked",
        LABELS,
        "        for at in body.work() {\n            self.under(",
        "        for at in [body.root] {\n            self.under(",
    ),
    (
        "what a declared clause performs is not its declaration's",
        EFFECTS,
        "        for at in body.work() {\n            let mut found =\n",
        "        for at in [body.root] {\n            let mut found =\n",
    ),
    (
        "what a declared clause performs is not its body's, asked of the body alone",
        EFFECTS,
        "        for at in body.work() {\n            out.absorb(self.infer_rooted(",
        "        for at in [body.root] {\n            out.absorb(self.infer_rooted(",
    ),
    (
        "a resource an element mounts is charged to its view",
        CONTEXTS,
        "                        } else if crate::template_ir::mounts(a) && resource(e) {\n",
        "                        } else if false && resource(e) {\n",
    ),
    (
        "anything an element is given as its resource is charged to no one",
        CONTEXTS,
        "                        } else if crate::template_ir::mounts(a) && resource(e) {\n",
        "                        } else if crate::template_ir::mounts(a) {\n",
    ),
    (
        "a function an element is given as its resource is one",
        EFFECTS,
        "        (self.sigs.kind_of(def) == Some(DeclKind::Resource)).then_some(def)\n",
        "        Some(def)\n",
    ),
    (
        "a parameter an element is given as its resource is the declaration's",
        EFFECTS,
        "        if lexical.binder(root).is_some() {\n            return None;\n        }\n"
        "        // Among",
        "        let _ = (root, lexical);\n        // Among",
    ),
    (
        "a mounted resource performs what it likes",
        CHECK,
        "                    out.push(mounted_outside_the_browser(decl, body, at, effect));\n",
        "",
    ),
    (
        "one that says it is placed in the browser is told again where it is mounted",
        CHECK,
        "            if declared_world(resource) == Some(World::Browser) {\n",
        "            if false {\n",
    ),
    (
        "what a mounted resource's row says is told again as it is inferred",
        CHECK,
        "                let said = row.contains(effect) || "
        "!crate::effects::row_covers(&row, effect);\n",
        "                let said = row.contains(effect) || !row.contains(effect);\n",
    ),
    (
        "a `return` in an `acquire` clause moves nothing to its resource",
        AFFINE,
        "    for (_, value) in body.returns(id) {\n",
        "    for (_, value) in body.returns(id).into_iter().take(0) {\n",
    ),
    (
        "a `return` in a clause is the declaration's",
        AFFINE,
        "                            None => self.given_back(at),\n",
        "                            None => self.given(at),\n",
    ),
    (
        "a `return` in a `release` clause is held",
        AFFINE,
        "        other.then(|| Holder::Nothing(Dropped::Clause(self.body.expr_span(at))))\n",
        "        other.then(|| Holder::Kept)\n",
    ),
    (
        "a resource named to a loop reads once",
        BOUNDED,
        "        matches!(self.decl_of(def).kind, DeclKind::Fn | DeclKind::Resource).then_some(def)\n",
        "        matches!(self.decl_of(def).kind, DeclKind::Fn).then_some(def)\n",
    ),
    (
        "what a `release` reads by is no key of its resource's",
        BOUNDED,
        "            return std::iter::once(made)\n",
        "            return std::iter::empty()\n",
    ),
    (
        "what a `release` reads by is no key where its `acquire` returns it",
        BOUNDED,
        "                .chain(cx.body.returns(made).into_iter().map(|(_, value)| value))\n",
        "                .chain(cx.body.returns(made).into_iter().map(|(_, value)| value).take(0))\n",
    ),
    (
        "a family in a mounted resource's row hides what it performs",
        CHECK,
        "                .filter(|e| refused(e))\n",
        "",
    ),
    (
        "a `return` in a `release` clause is what the clause stands in makes",
        AFFINE,
        "            if let Some(holder) = self.clause(root) {\n",
        "            if let Some(holder) = self.clause(root).filter(|h| matches!(h, Holder::Kept)) {\n",
    ),
    (
        "what a `release` is given is only what its `acquire` ends in",
        LABELS,
        "                let l = me.value_of_body(body, acquired).join(&me.typed(binder));\n",
        "                let l = me.label(body, acquired).join(&me.typed(binder));\n",
    ),
    (
        "a `return` in no clause of a held resource is what holds it makes",
        AFFINE,
        "                Some(&p) if is_resource(self.body, p) => {\n",
        "                Some(&p) if false && is_resource(self.body, p) => {\n",
    ),
    (
        "a block after any call of `release` is its clause",
        AFFINE,
        "matches!(self.body.expr(at), Expr::Block { .. }) && around(p).is_some_and(statement)\n",
        "matches!(self.body.expr(at), Expr::Block { .. }) && around(p).is_some()\n",
    ),
    (
        "a name that a `release` clause returns is what the clause stands in gives",
        HIR,
        "                Expr::Keyword { keyword, .. } if keyword == \"resource\" => continue,\n",
        "",
    ),
    (
        "a type of its name hides a mounted resource",
        EFFECTS,
        "            self.workspace.resolve_path_in(unit, term, &path)\n",
        "            Some(term).map(|_| self.workspace.resolve(unit, &path)).unwrap()\n",
    ),
    (
        "whose a resource is is whose its last clause's value is",
        CHECK,
        "            let answers = || std::iter::once(body.root).chain(decl.acquired());\n",
        "            let answers = || std::iter::once(body.root).chain(body.blocks.last().copied());\n",
    ),
    (
        "whose a resource is is no one's",
        CHECK,
        "            let answers = || std::iter::once(body.root).chain(decl.acquired());\n",
        "            let answers = || std::iter::once(body.root);\n",
    ),
    (
        "what a resource's own lines answer is no one's",
        CHECK,
        "            let answers = || std::iter::once(body.root).chain(decl.acquired());\n",
        "            let answers = || std::iter::once(decl.acquired().unwrap_or(body.root));\n",
    ),
    (
        "a failure's or a return's label in any clause is the resource's",
        LABELS,
        "    out.extend(tries(body, root));\n",
        "    out.extend(body.work().flat_map(|at| tries(body, at)));\n",
    ),
    (
        "a component's `release` above its `acquire` is given nothing",
        LEXICAL,
        "                        if let Some(a) = acquired {\n",
        "                        if let Some(a) = acquired.filter(|a| stmts[..i].contains(a)) {\n",
    ),
    (
        "what an `acquire` clause makes by a member read is not seen",
        AFFINE,
        "        let callee = run_by(body, types, &callees, e)?;\n"
        "        signature_of(sigs, types, body, callee)?\n",
        "        let _ = &callees;\n"
        "        let Expr::Call { callee, .. } = body.expr(e) else {\n"
        "            return None;\n"
        "        };\n"
        "        signature_of(sigs, types, body, *callee)?\n",
    ),
]

TESTS = [
    ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "resource_clauses"],
]


def run_tests():
    """(built, passed, failed) over every test command."""
    built, passed, failed = True, 0, 0
    for cmd in TESTS:
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
        out = r.stdout + r.stderr
        results = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if not results:
            built = False
            continue
        for p, f in results:
            passed += int(p)
            failed += int(f)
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
