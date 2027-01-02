#!/usr/bin/env python3
"""Mutation controls for ADR-0310 and ADR-0486: a name means its binding, in every
analysis and in what is built.

Each mutant undoes one piece:
- `Lexical`: `<ready as={x}>`'s own name left unbound where it binds;
- the effect inference: a call through a local resolved by its spelling, or
  no body's scopes kept to ask;
- the handler's requests: a call through a local counted as a command's;
- privacy's reads: a call through a local read as its namesake's, in a
  declaration's label, in the reads a body makes, and in the cause a label
  names;
- the template's lowering: a block that binds a name the template can
  already read keeps it, where the page's names, a composed view's use's,
  or the blocks around it are not known, or in a layout; and a block's
  binding does not hide a signal of its spelling;
- the one question of a body, `declared_path`: a local answered as the
  declaration of its spelling, `todo` read as the placeholder where a local
  has the name, and the names a `release` is given not known for locals;
- the name a page holds each value under: two values of one spelling held
  under one name, or a read given another value than its own;
- a name in an optimistic clause, and in a key that the graph has: what a
  local hides read in its place.

Each must fail `compiler/pw-core/tests/names_mean_their_binding.rs` or
`compiler/pw-core/tests/each_value_under_its_own_name.rs`. Run
from the repository root; `just e14-name-bindings` records the output. The source
is restored after every mutant, whatever happens.
"""

import os
import pathlib
import re
import signal
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LEXICAL = ROOT / "compiler/pw-core/src/lexical.rs"
EFFECTS = ROOT / "compiler/pw-core/src/effects.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
TEMPLATE = ROOT / "compiler/pw-core/src/template_ir.rs"
PAGE_NAMES = ROOT / "compiler/pw-core/src/page_names.rs"
SPECULATION = ROOT / "compiler/pw-core/src/backend/speculation.rs"
PAGE_VALUES = ROOT / "compiler/pw-core/src/page_values.rs"
DEVICE = ROOT / "compiler/pw-core/src/device_store.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
NESTED = ROOT / "compiler/pw-core/src/nested.rs"
RESUME = ROOT / "compiler/pw-core/src/resume_artifacts.rs"
GRAPH = ROOT / "compiler/pw-core/src/graph.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "a stream part's name is left unbound where it binds",
        LEXICAL,
        "                            self.out.uses.insert(e, Binder::Stream(element));\n",
        "",
    ),
    (
        "a call through a local is resolved by its spelling",
        EFFECTS,
        "            let Some(path) = body.declared_path(*callee) else {\n                continue;\n            };\n\n"
        "            // A signature first",
        "            let path = path_of(body, *callee);\n\n            // A signature first",
    ),
    (
        "no body's scopes are kept to ask",
        EFFECTS,
        "            self.lexicals.insert((*unit, *id), types.lexical().clone());\n",
        "            let _ = (unit, id, types);\n",
    ),
    (
        "a handler's call through a local is a command's request",
        CHECK,
        "    let path = body.declared_path(*callee)?;\n"
        "    let def = crate::page_values::resolve_term(sigs.workspace(), unit, &path)?;\n"
        "    (sigs.kind_of(def) == Some(DeclKind::Command)).then_some((path, def))\n",
        "    let path = path_of(body, *callee);\n"
        "    let def = crate::page_values::resolve_term(sigs.workspace(), unit, &path)?;\n"
        "    (sigs.kind_of(def) == Some(DeclKind::Command)).then_some((path, def))\n",
    ),
    # One place since ADR-0474, where there were three: a declaration's label, the
    # reads a body makes, and the cause that a message names.
    (
        "what a declaration reads, and the cause named, is a local's namesake",
        CHECK,
        "        Expr::Call { callee, .. } => body.declared_path(*callee)?,\n",
        "        Expr::Call { callee, .. } => path_of(body, *callee),\n",
    ),
    (
        "a page's names are not around its markup",
        TEMPLATE,
        "        around,\n        in_layout: false,\n",
        "        around: { let _ = around; BTreeSet::new() },\n        in_layout: false,\n",
    ),
    (
        "a composed view is not given what its use can read",
        TEMPLATE,
        "        around: ctx.around.clone(),\n",
        "        around: BTreeSet::new(),\n",
    ),
    (
        "a layout's blocks keep their names",
        TEMPLATE,
        "        around: BTreeSet::new(),\n        in_layout: true,\n",
        "        around: BTreeSet::new(),\n        in_layout: false,\n",
    ),
    (
        "a view in a layout keeps its blocks' names",
        TEMPLATE,
        "        in_layout: ctx.in_layout,\n",
        "        in_layout: false,\n",
    ),
    (
        "a block's binding is not around the blocks inside it",
        TEMPLATE,
        "            inner.around.insert(name.clone());\n",
        "",
    ),
    (
        "a block that binds a name the template can read keeps it",
        TEMPLATE,
        "            let hides = self.in_layout\n                || self.around.contains(b)\n",
        "            let hides = self.in_layout\n",
    ),
    (
        "a block's binding does not hide a signal of its spelling",
        TEMPLATE,
        "            inner.signals.remove(b);\n",
        "",
    ),
    # What a page holds, each under a name of its own (ADR-0486).
    (
        "a query's answer and a signal of one name are held under it",
        PAGE_NAMES,
        "        let held = free(name, \"own\", |n| self.taken.contains(n) || beside(n));\n",
        "        let held = free(name, \"own\", &beside);\n",
    ),
    (
        "a page's signal is held under its parameter's name",
        PAGE_NAMES,
        "            if is_a_signal || is_a_query(body, *init) {\n                names.hold(id, name, |n| params.contains(n));\n",
        "            if is_a_signal || is_a_query(body, *init) {\n                names.hold(id, name, |n| !is_a_signal && params.contains(n));\n",
    ),
    (
        "a query's answer is held under its page's parameter's name",
        PAGE_NAMES,
        "            if is_a_signal || is_a_query(body, *init) {\n                names.hold(id, name, |n| params.contains(n));\n",
        "            if is_a_signal || is_a_query(body, *init) {\n                names.hold(id, name, |n| is_a_signal && params.contains(n));\n",
    ),
    (
        "a handler sets the signal that is held under its own name for one",
        TEMPLATE,
        "            instances.insert(n, to);\n",
        "            let _ = to;\n",
    ),
    (
        "a handler captures the value that is held under its own name for one",
        TEMPLATE,
        "                    (to != root).then(|| (root.to_string(), to.clone()))\n",
        "                    (to != root && false).then(|| (root.to_string(), to.clone()))\n",
    ),
    (
        "a signal a page provides is held under the page's own value's name",
        PAGE_NAMES,
        "            names.hold(*id, name, |n| own.contains(n));\n",
        "            names.hold(*id, name, |n| own.contains(n) && false);\n",
    ),
    (
        "a signal the device keeps is held under the page's own value's name",
        PAGE_NAMES,
        "            self.gives(n) || self.taken.contains(n) || others.contains(n)\n",
        "            others.contains(n)\n",
    ),
    (
        "two signals the device keeps are held under one name",
        PAGE_NAMES,
        "            self.gives(n) || self.taken.contains(n) || others.contains(n)\n",
        "            self.gives(n) || self.taken.contains(n) || (others.contains(n) && false)\n",
    ),
    (
        "a name that the body gives something is read as its module's",
        TEMPLATE,
        "            for (name, read) in &given {\n",
        "            for (name, read) in given.iter().filter(|(n, _)| of_modules.iter().all(|(m, _)| m != *n)) {\n",
    ),
    (
        "markup reads what comes after it",
        PAGE_NAMES,
        "            .filter(|(at, ..)| *at < place)\n",
        "            .filter(|(at, ..)| *at < place || true)\n",
    ),
    (
        "a speculation is told a value by the name that is written",
        SPECULATION,
        "            name: names.held(e, name),\n",
        "            name: { let _ = &names; name.clone() },\n",
    ),
    (
        "what a page computes with a `use` is the host's to show",
        PAGE_NAMES,
        "                _ => Some((Binder::Use(*s), *s)),\n",
        "                _ => None,\n",
    ),
    (
        "a page's function value is the host's to show",
        PAGE_NAMES,
        "                } => (!is_a_query(body, *init)).then_some((Binder::Pattern(*p), *s)),\n",
        "                } => (!is_a_query(body, *init) && !matches!(body.expr(*init), Expr::Lambda { .. }))\n                    .then_some((Binder::Pattern(*p), *s)),\n",
    ),
    (
        "what a page's query is asked with is the first that has the name",
        PAGE_VALUES,
        "                    let named = names.by(bound, body).unwrap_or_else(|| n.clone());\n",
        "                    let named = n.clone();\n",
    ),
    (
        "a page's fragment sets the first signal of its name",
        PAGE_VALUES,
        "                    signals_of(body).iter().rfind(|(n, ..)| *n == f.signal)\n",
        "                    signals_of(body).iter().find(|(n, ..)| *n == f.signal)\n",
    ),
    (
        "what the device keeps is held as if the page held nothing",
        DEVICE,
        "                out.push((names.beside(&declared, &others), signal));\n",
        "                let _: (_, BTreeSet<String>) = (&names, others);\n                out.push((declared, signal));\n",
    ),
    (
        "a `provide` gives the body's own value of the name",
        LEXICAL,
        "                if self.body.provides.contains(&id)\n",
        "                if self.body.provides.contains(&id) && false\n",
    ),
    (
        "a view reads what its page computes in a `let`",
        PAGE_NAMES,
        "    hirs.iter().enumerate().flat_map(of).collect()\n",
        "    hirs.iter().enumerate().flat_map(of).filter(|_| false).collect()\n",
    ),
    (
        "a layout's view reads what it computes in a `let`",
        PAGE_NAMES,
        "        if !matches!(decl.kind, DeclKind::Page | DeclKind::Layout) {\n",
        "        if !matches!(decl.kind, DeclKind::Page) {\n",
    ),
    (
        "a value that the markup binds is one that its page computes",
        PAGE_NAMES,
        "                let Some(declared) = lexical.binder(e).and_then(|b| computed.get(&b)) else {\n",
        "                let named = |d: &&ExprId| {\n"
        "                    matches!(body.expr(**d), Expr::Let { pat: Some(p), .. }\n"
        "                        if matches!(body.pat(*p), Pattern::Bind { name: n, .. } if n == name))\n"
        "                };\n"
        "                let _ = &lexical;\n"
        "                let Some(declared) = computed.values().find(named) else {\n",
    ),
    (
        "a local is the declaration that it is spelled as",
        HIR,
        "        (!self.is_local(head)).then(|| crate::infer::path_of(self, e))\n",
        "        (!self.is_local(head) || true).then(|| crate::infer::path_of(self, e))\n",
    ),
    (
        "a local named `todo` is work not written yet",
        HIR,
        "        matches!(self.expr(e), Expr::Name(n) if n == \"todo\") && !self.is_local(e)\n",
        "        matches!(self.expr(e), Expr::Name(n) if n == \"todo\")\n",
    ),
    (
        "what a `release` is given is no local where it is named",
        LEXICAL,
        "                            self.out.given.insert(at);\n",
        "                            let _ = at;\n",
    ),
    (
        "a function that a handler calls reads the page's signals",
        LOWER,
        "        (held.signals).retain(|name, (_, bound)| bound.is_some_and(|b| means(name, b)));\n",
        "",
    ),
    (
        "what a handler binds is a capture of its spelling",
        RESUME,
        "        .filter(|e| !its_own(e))\n",
        "        .filter(|e| !its_own(e) || true)\n",
    ),
    (
        "a local is what another declaration has inside it",
        NESTED,
        "        Expr::Name(n) if !body.is_local(e) && !qualifies.contains(&e) => Some((n.as_str(), at)),\n",
        "        Expr::Name(n) if !qualifies.contains(&e) => Some((n.as_str(), at)),\n",
    ),
    (
        "a function that a handler calls reads what the handler captured",
        LOWER,
        "        (held.captured).retain(|path, c| "
        "means(path.split('.').next().unwrap_or_default(), c.root));\n",
        "",
    ),
    (
        "a function of the page reads each value of the page that has the name",
        LOWER,
        "|name: &str, bound: Bound| crate::lexical::sees(hir, id, name, bound);\n",
        "|name: &str, bound: Bound| true || crate::lexical::sees(hir, id, name, bound);\n",
    ),
    (
        "a function two deep sees nothing of the page",
        LEXICAL,
        "        false => bound_in(hir, home, parent, around),\n",
        "        false => None,\n",
    ),
    (
        "what a function of the page reads for a handler is not the handler's",
        LEXICAL,
        "            None => called.push(n.clone()),\n            Some(b) if !own",
        "            None => {}\n            Some(b) if !own",
    ),
    (
        "what a function reads through another is not the handler's",
        LEXICAL,
        "                    None => called.push(n.clone()),\n                    Some(b) => {",
        "                    None => {}\n                    Some(b) => {",
    ),
    (
        "a function keeps out what its caller is not given",
        LOWER,
        "            std::mem::take(&mut self.out_of_reach),\n",
        "            self.out_of_reach.clone(),\n",
    ),
    (
        "two handlers of an element share two signals of one name",
        TEMPLATE,
        "            if instances.get(&n).is_some_and(|other| *other != to) {\n",
        "            if false {\n",
    ),
    (
        "markup shows the page's value for its module's",
        TEMPLATE,
        "self.fixed(body, r).is_some() || self.is_its_modules(body, r)",
        "self.fixed(body, r).is_some()",
    ),
    (
        "a loop is over the page's list for its module's",
        TEMPLATE,
        "            .filter(|_| !list.is_some_and(|name| ctx.is_its_modules(body, name)));\n",
        "            .filter(|_| list.is_some() || list.is_none());\n",
    ),
    (
        "a handler reads the last signal of a name that its page declares",
        LOWER,
        "if !read.contains(&bound) {",
        "if read.is_empty() && read.len() == 1 {",
    ),
    (
        "what a command shows is made of its parameter, and not of the value shown",
        LOWER,
        "        f.locals.entry(name.clone()).or_insert(v);\n",
        "        f.locals.insert(name.clone(), v);\n",
    ),
    (
        "the graph takes a local for the parameter that it is spelled as",
        GRAPH,
        '        Some(local) => made.get(&local).cloned().unwrap_or_else(|| "_".into()),\n',
        "        Some(_) => written.to_string(),\n",
    ),
    (
        "a key says what a signal and a `let mut` began as",
        GRAPH,
        "        if mutable(*pat) {\n",
        "        if false && mutable(*pat) {\n",
    ),
    (
        "a key says of no local what it is made of",
        GRAPH,
        "            made.insert(Binder::Pattern(*pat), of);\n",
        "",
    ),
    (
        "a key says all of a local that is long to say",
        GRAPH,
        "    const LONGEST: usize = 160;\n",
        "    const LONGEST: usize = 1600;\n",
    ),
    (
        "a key says the name of a local that it calls",
        GRAPH,
        "key_text(body, *callee, named)",
        "key_text(body, *callee, &|_, n| n.to_string())",
    ),
    (
        "a part of a parameter is told as another value of its name",
        PAGE_VALUES,
        "                let which = match named(written) && !named(held) {\n",
        "                let which = match named(written) {\n",
    ),
    (
        "a button's own name is read as the page's signal of its spelling",
        LOWER,
        "        (bound.is_some() == body.is_local(e)).then(|| ty.clone())\n",
        "        let _ = (bound, body, e);\n        Some(ty.clone())\n",
    ),
    (
        "a called function is given no more of the page than the one that calls it",
        LOWER,
        "        let held = held.filter(|p| p.unit == callee.unit);\n",
        "        let (captured, signals) = (self.captured.clone(), self.signals.clone());\n"
        "        let own = OfItsPage { unit: self.unit, captured, signals };\n"
        "        let held = Some(&own);\n",
    ),
    (
        "a function of another file is given what it binds alike",
        LOWER,
        "        let held = held.filter(|p| p.unit == callee.unit);\n",
        "        let held = held.filter(|p| p.unit == callee.unit || true);\n",
    ),
    (
        "a handler that means two signals by one name is told that one is a function",
        LOWER,
        "        (a_modules && the_pages).then(|| {",
        "        (false && a_modules && the_pages).then(|| {",
    ),
    (
        "what a function called as a member reads is not the handler's",
        LEXICAL,
        "        Expr::Field { name, .. } if types.runs_a_member(body, x) => Some((name.clone(), None)),\n",
        "",
    ),
    (
        "a field is taken for a call of the function that has its name",
        LEXICAL,
        "        Expr::Field { name, .. } if types.runs_a_member(body, x) => Some((name.clone(), None)),\n",
        "        Expr::Field { name, .. } => Some((name.clone(), None)),\n",
    ),
]

CARGO = ["cargo", "test", "--quiet", "--locked", "--no-fail-fast", "-p", "pw-core", "--test"]
TESTS = [
    [*CARGO, "names_mean_their_binding", "--test", "each_value_under_its_own_name"],
    # Each program of `fixtures/spelled_pairs`, where a name is one thing and then another.
    [*CARGO, "spelled_otherwise", "a_local_may_have_the_name_of_anything"],
]

# How long one command may run. Past the bound it is killed with everything
# it started, and the run counts as failing.
BOUND = 900


def bounded(cmd, **kw):
    """(output, returncode), or (output, None) when it ran past the bound."""
    p = subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, **kw)
    try:
        out, _ = p.communicate(timeout=BOUND)
        return out, p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        out, _ = p.communicate()
        return out, None


def tests():
    """(built, passed, failed) over the tests."""
    passed = failed = 0
    for command in TESTS:
        out, code = bounded(command, cwd=ROOT)
        if code is None:
            return True, passed, failed + 1
        found = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
        if not found:
            return False, 0, 0
        passed += sum(int(p) for p, _ in found)
        failed += sum(int(f) for _, f in found)
    return True, passed, failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    # Stopped from outside, the source is still restored: SIGTERM raises
    # here, and the `finally` below runs.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    built, passed, failed = tests()
    print(f"baseline: {passed} passed, {failed} failed", flush=True)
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
            built, passed, failed = tests()
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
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
