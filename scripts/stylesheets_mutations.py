#!/usr/bin/env python3
"""Mutation controls for ADR-0464: a `<style>` is CSS, as it is written.

Each mutant undoes one part of it: where a `<style>`'s text begins and ends,
what of it is no CSS, what it loads, what a value written there is told, and
how it is sent. Each must fail `compiler/pw-syntax/tests/stylesheets.rs` or
`compiler/pw-core/tests/stylesheets.rs`, at an `assert`. What the host's policy
hashes is `page_policy_mutations.py`'s.

Run from the repository root; `just e14-stylesheets` records the output.
The source is restored after every mutant, whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
SYNTAX = ROOT / "compiler/pw-syntax/src"
CORE = ROOT / "compiler/pw-core/src"
GRAMMAR = SYNTAX / "grammar.rs"
CSS = SYNTAX / "stylesheet.rs"
RULE = CORE / "stylesheets.rs"
CHECK = CORE / "check.rs"
IR = CORE / "template_ir.rs"

# The parser's tests first: most of what they fail need not build the checker.
SUITES = [
    ("pw-syntax", ROOT / "compiler/pw-syntax/tests/stylesheets.rs"),
    ("pw-core", ROOT / "compiler/pw-core/tests/stylesheets.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "a brace in a stylesheet opens a hole",
        GRAMMAR,
        "                    if stylesheet::is_style(name) && !self_closing {\n",
        "                    if false && !self_closing {\n",
    ),
    (
        "`<style-guide>` is a stylesheet",
        GRAMMAR,
        "                    if stylesheet::is_style(name) && !self_closing {\n",
        "                    if stylesheet::is_style(name.split('-').next().unwrap_or(name)) && !self_closing {\n",
    ),
    (
        "a `<style>` with no end runs on to a later one's",
        GRAMMAR,
        "        let unclosed = close.is_none() || sheet.another.is_some();\n",
        "        let unclosed = close.is_none();\n",
    ),
    (
        "a stray closing tag in a closed `<style>` is taken for its end",
        GRAMMAR,
        "sheet.tag.filter(|_| unclosed).filter(|at| {\n",
        "sheet.tag.filter(|at| {\n",
    ),
    (
        "an element's name ends at its first hyphen",
        GRAMMAR,
        "            while self.cur_span().end <= to && !self.at_eof() {\n",
        "            while false {\n",
    ),
    (
        "an element's name goes on at a dot after a space",
        GRAMMAR,
        "            while self.name_goes_on(Kind::Dot) {\n",
        "            while self.at(Kind::Dot) && self.nth_is(1, Kind::Ident) {\n",
    ),
    (
        "an element is void by its name's first word",
        GRAMMAR,
        "        let mut self_closing = VOID_ELEMENTS.contains(&name);\n",
        "        let mut self_closing = VOID_ELEMENTS.contains(&name.split('-').next().unwrap_or(name));\n",
    ),
    (
        "`</stlye>` closes the element around the `<style>`",
        GRAMMAR,
        "        if let Some(at) = meant {\n",
        "        if let Some(at) = meant.filter(|_| false) {\n",
    ),
    (
        "the end of the element around a `<style>` was meant for the `<style>`",
        GRAMMAR,
        "                        tag_name(&self.src[from + 1..]).eq_ignore_ascii_case(ends)\n",
        "                        tag_name(&self.src[from + 1..]).is_empty()\n",
    ),
    (
        "an element's end is known in its own case alone",
        GRAMMAR,
        "                        tag_name(&self.src[from + 1..]).eq_ignore_ascii_case(ends)\n",
        "                        tag_name(&self.src[from + 1..]) == ends\n",
    ),
    (
        "markup in a `<style>` is sent as CSS",
        GRAMMAR,
        "        if let Some(at) = sheet.markup {\n",
        "        if let Some(at) = sheet.markup.filter(|_| false) {\n",
    ),
    (
        "a type in an at-rule or in brackets is markup",
        CSS,
        " && (closing || !allowed) {\n",
        " && (closing || allowed || !allowed) {\n",
    ),
    (
        "an address's brace takes its `)`",
        CSS,
        "                            .filter(|r| balanced(&css[(*r).clone()]))\n",
        "",
    ),
    (
        "a string's `{` that nothing closes names nothing",
        CSS,
        "    found.extend(unclosed.filter(|_| !data).map(",
        "    found.extend(unclosed.filter(|_| false).map(",
    ),
    (
        "a drawing's `{` that nothing closes is a value",
        CSS,
        "    found.extend(unclosed.filter(|_| !data).map(",
        "    found.extend(unclosed.filter(|_| true).map(",
    ),
    (
        "what a module declares is no name of its pages'",
        RULE,
        "        if matches!(d.kind, DeclKind::Fn | DeclKind::Let | DeclKind::Signal) {\n",
        "        if d.kind == DeclKind::Fn {\n",
    ),
    (
        "a module's functions are no names of its pages'",
        RULE,
        "        if matches!(d.kind, DeclKind::Fn | DeclKind::Let | DeclKind::Signal) {\n",
        "        if matches!(d.kind, DeclKind::Let | DeclKind::Signal) {\n",
    ),
    (
        "what a module imports is no name of its pages'",
        RULE,
        "        out.extend(d.imports.iter().map(String::as_str));\n",
        "",
    ),
    (
        "a `</style` in a string ends the text, and the rest is markup",
        GRAMMAR,
        "                close = stylesheet::end(&rest[next..]).map_or(close, |n| Some(next + n));\n",
        "                let _ = next;\n",
    ),
    (
        "a `}` that closes nothing is not said",
        GRAMMAR,
        "        if let Some(stray) = sheet.stray {\n",
        "        if let Some(stray) = sheet.stray.filter(|_| false) {\n",
    ),
    (
        "`</STYLE>` ends no stylesheet",
        CSS,
        "        .position(|w| w.eq_ignore_ascii_case(b\"</style\"))\n",
        "        .position(|w| w == b\"</style\")\n",
    ),
    (
        "braces that nothing stands before are CSS",
        CSS,
        "                        Item::Start\n                            | Item::Value {\n",
        "                        Item::Value {\n",
    ),
    (
        "braces may be a property's value",
        CSS,
        "                                custom: false,\n                                begun: false\n",
        "                                custom: false,\n                                begun: true\n",
    ),
    (
        "braces that say nothing are CSS",
        CSS,
        "            let hole = f.misplaced || (f.held && !f.says);\n",
        "            let hole = f.misplaced;\n",
    ),
    (
        "empty braces are no CSS",
        CSS,
        "            let hole = f.misplaced || (f.held && !f.says);\n",
        "            let hole = f.misplaced || !f.says;\n",
    ),
    (
        "a comment is read as CSS",
        CSS,
        "        if b[i..].starts_with(b\"/*\") {\n",
        "        if false && b[i..].starts_with(b\"/*\") {\n",
    ),
    (
        "a name in a string's braces is not noted",
        CSS,
        "                sheet.quoted.extend(values_in_braces(css, text.clone()));\n",
        "",
    ),
    (
        "only a name alone in a string's braces is noted",
        CSS,
        "            false => names_read(held).next().is_some(),\n",
        "            false => path(held),\n",
    ),
    (
        "a drawing's braces are a program's",
        CSS,
        "            true => path(held),\n",
        "            true => names_read(held).next().is_some(),\n",
    ),
    (
        "a `{` that is escaped is no text",
        CSS,
        "        if css.as_bytes()[open] == b'\\\\' {\n",
        "        if css.as_bytes()[open] == b'\\\\' && css.as_bytes().get(open + 1) != Some(&b'{') {\n",
    ),
    (
        "a field's name is one the program has",
        CSS,
        "            if begins && !after_dot && !after.starts_with(':') {\n",
        "            if begins && !after.starts_with(':') {\n",
    ),
    (
        "what a text names is one the program has",
        CSS,
        "            if begins && !after_dot && !after.starts_with(':') {\n",
        "            if begins && !after_dot {\n",
    ),
    (
        "a call's `)` ends the address it is written in",
        CSS,
        "                        b'{' if !data => braces_in(css, to..line_end(b, to))\n",
        "                        b'{' if false && !data => braces_in(css, to..line_end(b, to))\n",
    ),
    (
        "an address is read without its escapes",
        CSS,
        "                let address = unescaped(css[from..to].trim());\n",
        "                let address = css[from..to].trim().to_string();\n",
    ),
    (
        "an `@import` of a string loads nothing",
        CSS,
        "if name == \"import\")\n",
        "if name == \"imports\")\n",
    ),
    (
        "a `@namespace` loads what it names",
        CSS,
        "if name == \"namespace\");\n",
        "if name == \"namespaces\");\n",
    ),
    (
        "the rule does not run",
        CHECK,
        "        per_unit.extend(crate::stylesheets::check(&u.hir));\n",
        "",
    ),
    (
        "what a loop binds is not a name the program has",
        RULE,
        "                out.insert(&head.binder);\n",
        "                let _ = head;\n",
    ),
    (
        "what a match binds is not a name the program has",
        RULE,
        "                out.extend(arm.bindings.iter().map(String::as_str));\n",
        "                let _ = arm;\n",
    ),
    (
        "any name in a string's braces is a value",
        RULE,
        ".any(|name| bound.contains(name))\n",
        ".any(|name| bound.contains(name) || !name.is_empty())\n",
    ),
    (
        "a string is not told how to say that its braces are text",
        RULE,
        "        .take(if hole { 2 } else { 3 })\n",
        "        .take(2)\n",
    ),
    (
        "an attribute that nothing reads is not told",
        RULE,
        "                    .filter_map(|a| read_by_nothing(hir, decl_id, a)),\n",
        "                    .filter_map(|a| read_by_nothing(hir, decl_id, a).filter(|_| false)),\n",
    ),
    (
        "a `lang` of any kind is another language",
        RULE,
        "        \"lang\" if OTHER_LANGUAGES.contains(&written.as_str()) => (\n",
        "        \"lang\" => (\n",
    ),
    (
        "`text/css` is no CSS",
        RULE,
        "matches!(written.as_str(), \"\" | \"text/css\")",
        "matches!(written.as_str(), \"\")",
    ),
    (
        "a stylesheet's text names a control",
        CHECK,
        "                Node::Element { tag, .. } if pw_syntax::stylesheet::is_style(tag) => false,\n",
        "",
    ),
    (
        "a stylesheet loads from anywhere",
        RULE,
        "                    let Some(origin) = crate::origins::another_origin(address) else {\n",
        "                    let Some(origin) = crate::origins::another_origin(address).filter(|_| false) else {\n",
    ),
    (
        "a `data:` image is not told of the file that may hold it",
        RULE,
        "                    if origin == \"data:\" {\n",
        "                    if origin == \"data\" {\n",
    ),
    (
        "a `data:` font is told of a file that may not hold it",
        RULE,
        "starts_with(\"data:image/\")",
        "starts_with(\"data:\")",
    ),
    (
        "a stylesheet is sent escaped, as text is",
        IR,
        "        Node::Text(css) if ix.parents.last().is_some_and(|p| is_style(p)) => {\n",
        "        Node::Text(css) if ix.parents.last().is_some_and(|p| false && is_style(p)) => {\n",
    ),
    (
        "a stylesheet is sent where HTML reads markup",
        IR,
        "            out.push(match read_as_markup(css, &ix.parents) {\n",
        "            out.push(match false && read_as_markup(css, &ix.parents) {\n",
    ),
    (
        "an `<sVG>` is not an `<svg>`",
        IR,
        "        match p.to_ascii_lowercase().as_str() {\n            \"svg\" =>",
        "        match p.as_str() {\n            \"svg\" =>",
    ),
    (
        "a `<foreignObject>` holds no HTML",
        IR,
        "            \"foreignobject\" if within == \"svg\" => within = \"\",\n",
        "",
    ),
    (
        "a `<math>`'s `<foreignObject>` holds HTML",
        IR,
        "            \"foreignobject\" if within == \"svg\" => within = \"\",\n",
        "            \"foreignobject\" => within = \"\",\n",
    ),
    (
        "a character reference is sent where HTML reads one",
        IR,
        "    !within.is_empty() && (css.contains('<') || css.match_indices('&').any(reference))\n",
        "    let _ = reference;\n    !within.is_empty() && css.contains('<')\n",
    ),
]


def run():
    """(ran, passed, failed), up to the first suite that fails: a failure is
    one at an `assert` of the tests', and anything else is no run."""
    passed = 0
    for package, tests in SUITES:
        command = ["cargo", "test", "--locked", "-p", package, "--test", "stylesheets"]
        r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        result = cargo_assertion_results.validate(r.returncode, r.stdout + r.stderr, root=ROOT, sources=[tests])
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
