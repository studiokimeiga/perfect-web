#!/usr/bin/env python3
"""Mutation controls for ADR-0482: a view may be given a value the source fixes.

Each mutant undoes one part of it: what is a fixed value, how it is written in each
place, which branch it chooses, what a handler is given of it, what a signal begins at,
and what is refused. One of the compiler must fail `compiler/pw-core/tests/fixed_props.rs`,
one of the server's renderer `runtime/pw-render/tests/properties.rs`, one of the host its
own test of its handler table, each at an `assert`, and one of the browser's renderer, or of
the code a page has for its own lists, `spikes/own-renderer/renderer-agreement.test.mjs`,
which asks both renderers the same.

Run from the repository root. The source is restored after every mutant, whatever
happens.
"""

import pathlib
import re
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
FIXED = ROOT / "compiler/pw-core/src/fixed.rs"
TEMPLATE = ROOT / "compiler/pw-core/src/template_ir.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"
SIGNALS = ROOT / "compiler/pw-core/src/backend/signals.rs"
RENDER = ROOT / "runtime/pw-render/src/lib.rs"
RUNTIME = ROOT / "spikes/own-renderer/public/pw-runtime.mjs"
OWN_ROWS = ROOT / "spikes/own-renderer/own-rows.mjs"
HOST = ROOT / "spikes/own-renderer/server/src/main.rs"
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
ROUTES = ROOT / "compiler/pw-core/src/routes.rs"
UPLOADS = ROOT / "compiler/pw-core/src/uploads.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    # --- what is a fixed value
    (
        "a negative number is none",
        FIXED,
        "whole(&format!(\"-{n}\")).map(Fixed::Int)",
        "whole(n).filter(|_| false).map(Fixed::Int)",
    ),
    (
        "a negative number loses its sign",
        FIXED,
        "whole(&format!(\"-{n}\")).map(Fixed::Int)",
        "whole(n).map(Fixed::Int)",
    ),
    (
        "`true` is a name again",
        FIXED,
        "Expr::Name(n) if n == \"true\" => Some(Fixed::Bool(true)),",
        "Expr::Name(n) if n == \"true\" && false => Some(Fixed::Bool(true)),",
    ),
    (
        "`false` is true",
        FIXED,
        "Expr::Name(n) if n == \"false\" => Some(Fixed::Bool(false)),",
        "Expr::Name(n) if n == \"false\" => Some(Fixed::Bool(true)),",
    ),
    (
        "a prop given alone is false",
        FIXED,
        "AttrValue::None => Some(Fixed::Bool(true)),",
        "AttrValue::None => Some(Fixed::Bool(false)),",
    ),
    (
        "a text with a hole is fixed",
        FIXED,
        "(!text.contains('{')).then(",
        "(!text.contains('{') || true).then(",
    ),
    (
        "a number past what a browser holds is fixed",
        FIXED,
        "(n.unsigned_abs() <= 1 << 53).then_some(n)",
        "(n.unsigned_abs() <= 1 << 62).then_some(n)",
    ),
    (
        "an empty text is there",
        FIXED,
        "Fixed::Text(s) => !s.is_empty(),",
        "Fixed::Text(_) => true,",
    ),
    # --- how it is written
    (
        "a text hole is not escaped",
        TEMPLATE,
        "            out.push(Chunk::Static(escape_static_text(&text)));\n        }\n",
        "            out.push(Chunk::Static(text));\n        }\n",
    ),
    (
        "an attribute is not escaped",
        TEMPLATE,
        "    let text = escape_static_attribute(&text);\n"
        "    Some(Chunk::Static(format!(\" {name}=\\\"{text}\\\"\")))",
        "    Some(Chunk::Static(format!(\" {name}=\\\"{text}\\\"\")))",
    ),
    (
        "a condition of an element is written as its text",
        TEMPLATE,
        "    if is_boolean(tag, name) {\n"
        "        return value.truth()",
        "    if is_boolean(tag, name) && false {\n"
        "        return value.truth()",
    ),
    (
        "one that is false is there",
        TEMPLATE,
        "return value.truth().then(|| Chunk::Static(format!(\" {name}\")));",
        "return Some(Chunk::Static(format!(\" {name}\")));",
    ),
    (
        "an address that runs code is written",
        TEMPLATE,
        "    if Context::of_attribute(name) == Context::Url\n"
        "        && let Some(why) = crate::check::executing_url(&text)",
        "    if false\n"
        "        && let Some(why) = crate::check::executing_url(&text)",
    ),
    (
        "a value inside an address is written as it is",
        TEMPLATE,
        "Context::Url => url_component(&v.text()),",
        "Context::Url => v.text(),",
    ),
    (
        "a value inside an attribute's text is not escaped",
        TEMPLATE,
        "_ => escape_static_attribute(&v.text()),",
        "_ => v.text(),",
    ),
    (
        "a text in braces on an element is no text of its attribute",
        LOWER,
        "                if !canonical && !tag.starts_with(|c: char| c.is_ascii_uppercase()) {",
        "                if false && !canonical {",
    ),
    (
        "a line break that opens a `<pre>` is lost",
        TEMPLATE,
        "            if opens_a_pre && text.starts_with(['\\n', '\\r']) {",
        "            if false && text.starts_with(['\\n', '\\r']) {",
    ),
    (
        "one after a text in it is doubled",
        TEMPLATE,
        "            let text = as_shown(t, &ix.parents);\n"
        "            ix.opens_a_pre = opens_a_pre && text.is_empty();",
        "            let text = as_shown(t, &ix.parents);\n"
        "            ix.opens_a_pre = opens_a_pre;",
    ),
    (
        "one after a value in it is doubled",
        TEMPLATE,
        "            }\n"
        "            ix.opens_a_pre = opens_a_pre && text.is_empty();",
        "            }\n"
        "            ix.opens_a_pre = opens_a_pre;",
    ),
    (
        "one after an element in it is doubled",
        TEMPLATE,
        "            ix.opens_a_pre = opens_a_pre && tag.starts_with(|c: char| c.is_ascii_uppercase());",
        "            ix.opens_a_pre = opens_a_pre;",
    ),
    (
        "one after a block in it is doubled",
        TEMPLATE,
        "    let Some(value) = ctx.fixed(body, condition) else {\n"
        "        ix.opens_a_pre = false;\n",
        "    let Some(value) = ctx.fixed(body, condition) else {\n",
    ),
    (
        "one in a branch that opens it is lost",
        TEMPLATE,
        "                ix.opens_a_pre = opens_a_pre;\n"
        "                let (lead, branches)",
        "                let (lead, branches)",
    ),
    # --- which use, and which name
    (
        "a signal hides a prop of its name",
        TEMPLATE,
        "        if body.is_local(i) || out.iter().any(|(n, _)| n == name) {",
        "        if out.iter().any(|(n, _)| n == name) {",
    ),
    (
        "a name a `match` binds is the prop of that name",
        TEMPLATE,
        " && is_param(*x)\n",
        " && (true || is_param(*x))\n",
    ),
    (
        "nor is it the page's, where a signal begins",
        SIGNALS,
        "            Some(crate::lexical::Binder::Param(i)) => decl\n"
        "                .params\n"
        "                .get(i)",
        "            Some(_) => decl\n"
        "                .params\n"
        "                .first()",
    ),
    (
        "a view gives its own value on under the page's name",
        TEMPLATE,
        "Expr::Name(n) if self.fixed.contains_key(n) => self.fixed.get(n).cloned(),",
        "Expr::Name(n) if false && self.fixed.contains_key(n) => self.fixed.get(n).cloned(),",
    ),
    (
        "a row's name is the prop of that name",
        TEMPLATE,
        "            inner.fixed.remove(b);\n",
        "",
    ),
    (
        "a signal's name is the prop of that name",
        TEMPLATE,
        "            here.fixed.retain(|name, _| of_a_parameter(name));\n",
        "            let _ = of_a_parameter;\n",
    ),
    # --- the branch it chooses
    (
        "the branch that is false is written",
        TEMPLATE,
        "    if value.truth() {\n"
        "        return place(run, ix);\n"
        "    }",
        "    if !value.truth() {\n"
        "        return place(run, ix);\n"
        "    }",
    ),
    (
        "an `{:else if}` that is fixed is asked of the page",
        TEMPLATE,
        "            Some(c) if ctx.fixed(body, c).is_some() => {",
        "            Some(c) if false && ctx.fixed(body, c).is_some() => {",
    ),
    (
        "what a branch holds is of the block around it",
        TEMPLATE,
        "                ix.depth += 1;\n"
        "                branch_of(body, c, run, more, ctx, ix, &mut chosen);\n"
        "                ix.depth -= 1;",
        "                branch_of(body, c, run, more, ctx, ix, &mut chosen);",
    ),
    (
        "the `{:else}` is not written",
        TEMPLATE,
        "        Some(((_, run), _)) => place(run, ix),",
        "        Some(((_, _), _)) => {}",
    ),
    (
        "a branch that is not written marks its element",
        TEMPLATE,
        "                    if fixed.as_ref().is_some_and(|v| !v.truth()) {\n"
        "                        continue;",
        "                    if false && fixed.as_ref().is_some_and(|v| !v.truth()) {\n"
        "                        continue;",
    ),
    (
        "one after the branch it chooses marks it",
        TEMPLATE,
        "                    if fixed.is_some() {\n"
        "                        return false;",
        "                    if false && fixed.is_some() {\n"
        "                        return false;",
    ),
    # --- what a handler is given
    (
        "a list's own code writes none where nothing else is captured",
        OWN_ROWS,
        "runs.some((v) => v.captures?.length > 0 || v.fixed);",
        "runs.some((v) => v.captures?.length > 0);",
    ),
    (
        "the host's table says none",
        HOST,
        "                    .chain(fixed.keys())\n",
        "",
    ),
    (
        "a handler reads it from the page",
        TEMPLATE,
        "                .partition(|c| ctx.fixed.contains_key(c));",
        "                .partition(|c| false && ctx.fixed.contains_key(c));",
    ),
    (
        "the document writes none",
        RENDER,
        "        object.extend(fixed.clone());\n",
        "",
    ),
    (
        "nor where nothing else is captured",
        RENDER,
        "if paths.is_empty() && object.is_empty() {",
        "if paths.is_empty() {",
    ),
    (
        "the browser's renderer writes none",
        RUNTIME,
        "    const fixed = events.flatMap((p) => Object.entries(p.fixed ?? {}));\n",
        "    const fixed = [];\n",
    ),
    (
        "a planned row whose handler is given nothing else writes none",
        RUNTIME,
        "    found = { parts, capturing: parts.some((q) => Array.isArray(q) && q.some((v) => v.captures?.length > 0 || v.fixed)) };\n",
        "    found = { parts, capturing: parts.some((q) => Array.isArray(q) && q.some((v) => v.captures?.length > 0)) };\n",
    ),
    # --- what a signal begins at
    (
        "a signal of a view is none of its page's",
        SIGNALS,
        "instance.name.split('~').next().unwrap_or_default()",
        "instance.name.as_str()",
    ),
    (
        "a prop the page is asked for with is no error of its own",
        SIGNALS,
        "                .filter(|p| !instance.given.contains_key(&p.name)),",
        "                .filter(|_| false),",
    ),
    # --- what is refused
    (
        "a view that computes with it is not refused",
        CHECK,
        "                if why.is_none() {\n"
        "                    why = fixed.iter().find_map(|prop| {",
        "                if false && why.is_none() {\n"
        "                    why = fixed.iter().find_map(|prop| {",
    ),
    (
        "a view that gives it to one that does is not",
        FIXED,
        "            if let Some(why) = out.refused.get(to).cloned() {",
        "            if let Some(why) = out.refused.get(to).filter(|_| false).cloned() {",
    ),
    (
        "a view that contains itself is given one",
        CHECK,
        "                    && crate::template_ir::contains_itself(workspace, hirs, def)\n",
        "                    && false\n",
    ),
    (
        "nor one that gives it to one",
        FIXED,
        "                            && crate::template_ir::contains_itself(ws, hirs, view)\n",
        "                            && false\n",
    ),
    (
        "nor however many views it is given on by",
        FIXED,
        "        if out.refused.len() == before {",
        "        if true || out.refused.len() == before {",
    ),
    # --- an address
    (
        "one given to a view may run code",
        CHECK,
        "                let mut told = code_in_markup(given);\n",
        "                let mut told = Vec::new();\n",
    ),
    (
        "one given to a view may be another origin's",
        CHECK,
        "                told.extend(crate::origins::check(given));\n",
        "",
    ),
    (
        "one given to a view may name no route",
        CHECK,
        "                crate::routes::check(given, &routes, &mut told);\n",
        "",
    ),
    (
        "a form given an upload's address is not asked",
        CHECK,
        "                told.extend(crate::uploads::forms_given(hirs, given));\n",
        "",
    ),
    (
        "one written in braces is not asked",
        FIXED,
        "                    is_address(&a.name) && !(in_quotes && inside.given.is_none())\n",
        "                    is_address(&a.name) && inside.given.is_some()\n",
    ),
    (
        "one given on by a view is asked nothing",
        FIXED,
        "        if let (Some(given), Expr::Name(n)) = (&self.given, self.body.expr(e))\n",
        "        if let (Some(given), Expr::Name(n)) = (&self.given.clone().filter(|g| !g.contains_key(\"at\")), self.body.expr(e))\n",
    ),
    (
        "each text a view is given is one",
        FIXED,
        "            return given.get(n).cloned();\n",
        "            return given.get(n).or(given.values().next()).cloned();\n",
    ),
    (
        "a name bound in a view is what it was given",
        FIXED,
        "            && let Some(Binder::Param(_)) = self.lexical.binder(e)\n",
        "            && self.lexical.binder(e).is_some()\n",
    ),
    (
        "a form's method is not what its use gives",
        FIXED,
        "const OF_AN_ADDRESS: [&str; 4] = [\"rel\", \"itemprop\", \"method\", \"enctype\"];",
        "const OF_AN_ADDRESS: [&str; 3] = [\"rel\", \"itemprop\", \"enctype\"];",
    ),
    (
        "nor how it is sent",
        FIXED,
        "const OF_AN_ADDRESS: [&str; 4] = [\"rel\", \"itemprop\", \"method\", \"enctype\"];",
        "const OF_AN_ADDRESS: [&str; 3] = [\"rel\", \"itemprop\", \"method\"];",
    ),
    (
        "nor what its fields are",
        FIXED,
        "const OF_A_FIELD: [&str; 2] = [\"type\", \"name\"];",
        "const OF_A_FIELD: [&str; 1] = [\"name\"];",
    ),
    (
        "nor what they are named",
        FIXED,
        "const OF_A_FIELD: [&str; 2] = [\"type\", \"name\"];",
        "const OF_A_FIELD: [&str; 1] = [\"type\"];",
    ),
    (
        "an address that a view writes is not asked with what its use gives",
        FIXED,
        "                    let by_use = || inside.sent_as_given(tag, attrs, children);\n",
        "                    let by_use = || None;\n",
    ),
    (
        "nor with what its fields are given",
        FIXED,
        "        of(attrs, &OF_AN_ADDRESS).or_else(|| fields.into_iter().find_map(of_a_field))\n",
        "        of(attrs, &OF_AN_ADDRESS).or_else(|| fields.into_iter().filter(|_| false).find_map(of_a_field))\n",
    ),
    (
        "what a view is told alone is told of its use",
        CHECK,
        "    let mut said: BTreeSet<_> = alone.iter().map(words).collect();\n",
        "    let mut said: BTreeSet<_> = alone.iter().filter(|_| false).map(words).collect();\n",
    ),
    (
        "what a view alone knows is what its use gives",
        FIXED,
        "        (!alone || given.is_none()).then_some(value)\n",
        "        (alone || !alone || given.is_none()).then_some(value)\n",
    ),
    (
        "a method that nothing fixes is `GET`",
        ROUTES,
        "        .any(|a| a.name == \"method\" && matches!(a.value, AttrValue::Expr(_)));\n",
        "        .any(|a| false && a.name == \"method\" && matches!(a.value, AttrValue::Expr(_)));\n",
    ),
    (
        "a method that nothing fixes is answered by anything",
        ROUTES,
        "    if !answered.is_empty() {\n",
        "    if only_the_page_knows || !answered.is_empty() {\n",
    ),
    (
        "one that a `post` answers too is asked its fields",
        ROUTES,
        "        if answered == [\"GET\"] {\n",
        "        if answered.contains(&\"GET\") || only_the_page_knows {\n",
    ),
    (
        "one that nothing fixes is none, in the form asked",
        FIXED,
        "                        let unread = Expr::Name(a.name.clone());\n",
        "                        continue;\n"
        "                        #[allow(unreachable_code)]\n"
        "                        let unread = Expr::Name(a.name.clone());\n",
    ),
    (
        "a form that sends a file is told in its view and at its use",
        FIXED,
        "                    let Some(at) = given.or_else(by_use).filter(|_| !is_told) else {\n",
        "                    let Some(at) = given.or_else(by_use).filter(|_| is_told || !is_told) else {\n",
    ),
    (
        "what a file form is given is told as not written",
        UPLOADS,
        "                attrs.iter().any(has).then(said)\n",
        "                attrs.iter().any(has).then(said).filter(|_| false)\n",
    ),
    (
        "two elements of a view say one address twice",
        CHECK,
        "    let once = |d: &Diagnostic| said.insert(words(d));\n",
        "    let once = |d: &Diagnostic| said.insert(words(d)) || true;\n",
    ),
    (
        "one that is there or not is there where its text is empty",
        LOWER,
        "        && !crate::template_ir::is_boolean(tag, &a.name)\n",
        "",
    ),
    (
        "the line break that opens a `<textarea>` is lost",
        TEMPLATE,
        "    if s.starts_with(['\\n', '\\r']) {\n"
        "        out.push('\\n');\n"
        "    }\n",
        "",
    ),
    (
        "any text is right for any prop",
        VALUES,
        "if matches!(unify(&mut Subst::default(), &t, &of), Verdict::Disagree) {",
        "if false && matches!(unify(&mut Subst::default(), &t, &of), Verdict::Disagree) {",
    ),
    (
        "no text is right for a prop",
        VALUES,
        "if matches!(unify(&mut Subst::default(), &t, &of), Verdict::Disagree) {",
        "if true || matches!(unify(&mut Subst::default(), &t, &of), Verdict::Disagree) {",
    ),
]


def cargo(package, suite, tests):
    """(ran, passed, failed): a failure is one at an `assert` of the tests', and anything
    else is no run."""
    command = ["cargo", "test", "--locked", "-p", package, "--test", suite]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(
        r.returncode, r.stdout + r.stderr, root=ROOT, sources=[ROOT / tests]
    )
    return result.valid, result.passed, result.failed


def host():
    """The host's own test of its handler table, which is in its source."""
    command = ["cargo", "test", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server"]
    command += ["the_handler_table"]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(
        r.returncode, r.stdout + r.stderr, root=ROOT, sources=[HOST]
    )
    return result.valid, result.passed, result.failed


def compiler():
    return cargo("pw-core", "fixed_props", "compiler/pw-core/tests/fixed_props.rs")


def server():
    return cargo("pw-render", "properties", "runtime/pw-render/tests/properties.rs")


def browser():
    """The two renderers, asked the same: the server's is built from the source."""
    oracle = ["cargo", "build", "--quiet", "--locked", "-p", "pw-render-oracle", "--bin", "oracle"]
    if subprocess.run(oracle, cwd=ROOT, capture_output=True).returncode:
        return False, 0, 0
    suite = "spikes/own-renderer/renderer-agreement.test.mjs"
    r = subprocess.run(
        ["node", "--test", "--test-reporter=spec", suite], cwd=ROOT, capture_output=True, text=True
    )
    passed, failed = (
        sum(int(n) for n in re.findall(rf"(?m)^ℹ {what} (\d+)$", r.stdout))
        for what in ("pass", "fail")
    )
    return passed + failed > 0, passed, failed


# What runs for a mutant of each file: the compiler's own tests, unless it is a renderer's.
RUNS = {RENDER: server, RUNTIME: browser, OWN_ROWS: browser, HOST: host}


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline

    for run in (compiler, server, browser, host):
        ran, passed, failed = run()
        print(f"baseline ({run.__name__}): {passed} passed, {failed} failed", flush=True)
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
            ran, passed, failed = RUNS.get(target, compiler)()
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
