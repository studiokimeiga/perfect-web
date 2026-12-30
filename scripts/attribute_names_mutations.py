#!/usr/bin/env python3
"""Mutation controls for ADR-0471: an attribute is one its element has.

Each mutant undoes one part of it: which attributes an element is given, what
is not held to it, what a name is told, and that one mistake is told once. Each
must fail `compiler/pw-core/tests/attribute_names.rs` or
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
TABLE = CORE / "html_attributes.rs"
RULE = CORE / "attributes.rs"
CHECK = CORE / "check.rs"
ADVICE = CORE / "habits.rs"
IR = CORE / "template_ir.rs"
SIGNALS = CORE / "signals.rs"
ROUTES = CORE / "routes.rs"
HABITS = ROOT / "compiler/pw-syntax/src/habits.rs"

# The rule's own tests first, which fail most.
SUITES = [
    ("attribute_names", ROOT / "compiler/pw-core/tests/attribute_names.rs"),
    ("habits", ROOT / "compiler/pw-core/tests/habits.rs"),
]

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "the rule does not run",
        CHECK,
        "        per_unit.extend(crate::attributes::check(&u.hir));\n",
        "",
    ),
    # --- which attributes an element has ---
    (
        "an attribute is left out of the table on one of its elements",
        TABLE,
        '    ("colspan", &["td", "th"]),\n',
        '    ("colspan", &["td"]),\n',
    ),
    (
        "an attribute is given to an element that has it not",
        TABLE,
        '    ("checked", &["input"]),\n',
        '    ("checked", &["b", "input"]),\n',
    ),
    (
        "an attribute only the list of elements has is left out",
        TABLE,
        '    ("rel", &["a", "area", "form", "link"]),\n',
        '    ("rel", &["a", "area", "link"]),\n',
    ),
    (
        "an attribute only the list of attributes has is left out",
        TABLE,
        '    ("closedby", &["dialog"]),\n',
        "",
    ),
    (
        "an attribute of every element is no element's",
        TABLE,
        '    "enterkeyhint",\n',
        "",
    ),
    (
        "an element is not in the list",
        TABLE,
        '    "figcaption",\n',
        "",
    ),
    (
        "an element that takes any attribute is held to the table",
        TABLE,
        'pub const TAKE_ANY: &[&str] = &["embed"];\n',
        "pub const TAKE_ANY: &[&str] = &[];\n",
    ),
    (
        "a name is read in the case it is written",
        RULE,
        "    let name = a.name.to_ascii_lowercase();\n",
        "    let name = a.name.clone();\n",
    ),
    (
        'a tag is read in the case it is written',
        RULE,
        '(tag.to_ascii_lowercase(), attrs.as_slice())',
        '(tag.clone(), attrs.as_slice())',
    ),
    # --- what is taken beside it ---
    (
        "an event is no attribute",
        RULE,
        '["on:", "style:", "bind:"]',
        '["style:", "bind:"]',
    ),
    (
        "a frame's value is no attribute",
        RULE,
        '["on:", "style:", "bind:"]',
        '["on:", "bind:"]',
    ),
    (
        "`On:press` is an event",
        RULE,
        "            .any(|p| a.name.starts_with(p)) =>\n",
        "            .any(|p| name.starts_with(p)) =>\n",
    ),
    (
        "`data-row` is no attribute",
        RULE,
        '        _ if name.starts_with("data-") => true,\n',
        "",
    ),
    (
        "`role` is no attribute",
        RULE,
        '        "role" => true,\n',
        "",
    ),
    (
        "a textarea has no value",
        RULE,
        '        "value" if element == "textarea" => true,\n',
        "",
    ),
    (
        "every element has a value",
        RULE,
        '        "value" if element == "textarea" => true,\n',
        '        "value" => true,\n',
    ),
    (
        "a stylesheet has no type",
        RULE,
        '        "type" if element == "style" => true,\n',
        "",
    ),
    (
        "`xml:lang` is read",
        RULE,
        '        "xml:lang" => beside(&["lang"]),\n',
        '        "xml:lang" => true,\n',
    ),
    (
        "`xml:lang` is refused beside a `lang`",
        RULE,
        '        "xml:lang" => beside(&["lang"]),\n',
        "",
    ),
    (
        "RDFa's attributes are no element's",
        RULE,
        "        _ if RDFA.contains(&name.as_str()) => true,\n",
        "",
    ),
    (
        "RDFa's `content` is refused beside its `property`",
        RULE,
        "        _ if RDFA_BESIDE.contains(&name.as_str()) && beside(RDFA) => true,\n",
        "",
    ),
    (
        "`content` alone is RDFa's",
        RULE,
        "        _ if RDFA_BESIDE.contains(&name.as_str()) && beside(RDFA) => true,\n",
        "        _ if RDFA_BESIDE.contains(&name.as_str()) => true,\n",
    ),
    (
        "what other standards add is refused",
        RULE,
        "on(ATTRIBUTES, false) || on(ELSEWHERE, true)",
        "on(ATTRIBUTES, false)",
    ),
    (
        "what another standard adds to one element is every element's",
        RULE,
        '    ("disablepictureinpicture", &["video"]),\n',
        '    ("disablepictureinpicture", &[]),\n',
    ),
    (
        "an animation's name is no attribute",
        RULE,
        'false => !self.animates(a) && !takes(',
        'false => !takes(',
    ),
    (
        "any name is an animation's",
        RULE,
        'if self.animated.contains(n.as_str())',
        'if self.animated.contains(n.as_str()) || !n.is_empty()',
    ),
    # --- what is not judged ---
    (
        "an element HTML does not list is judged",
        RULE,
        "    ELEMENTS.contains(&element)\n",
        "    !element.is_empty()\n",
    ),
    (
        'what a drawing holds is judged',
        RULE,
        'let drawn = self.drawn.contains(&n);',
        'let drawn = self.drawn.contains(&n) && false;',
    ),
    (
        'a part of a drawing in a view of its own is judged',
        RULE,
        '            tag => DRAWING.contains(&tag),\n',
        '            _ => false,\n',
    ),
    (
        'a link in a drawing is judged in a view of its own',
        RULE,
        '            "a" => holds_a_part(body, children),\n',
        '',
    ),
    (
        'a part in a block of a link is not seen',
        RULE,
        '        Node::Block { children, .. } => holds_a_part(body, children),\n',
        '',
    ),
    (
        "every link is a drawing's",
        RULE,
        '"a" => holds_a_part(body, children)',
        '"a" => true',
    ),
    (
        "a name of React's in a drawing is taken",
        RULE,
        'of_a_drawing(&a.name).is_some() || habits::attribute(&a.name).is_some()',
        'of_a_drawing(&a.name).is_some()',
    ),
    (
        '`strokeWidth` is taken',
        RULE,
        'of_a_drawing(&a.name).is_some() || habits::attribute(&a.name).is_some()',
        'habits::attribute(&a.name).is_some()',
    ),
    (
        "a component's prop in a drawing is judged",
        RULE,
        "            || tag.starts_with(|c: char| c.is_ascii_uppercase())\n            || attrs.iter()",
        '            || attrs.iter()',
    ),
    (
        "a custom element's attribute in a drawing is judged",
        RULE,
        "        if tag.contains(['-', '.'])\n",
        "        if tag.contains(['.'])\n",
    ),
    (
        "a resource's argument in a drawing is judged",
        RULE,
        '            || attrs.iter().any(crate::template_ir::mounts))\n',
        '            || attrs.is_empty())\n',
    ),
    (
        "MathML's `fontstyle` is told SVG's",
        RULE,
        'if !written.contains(|c: char| c.is_ascii_uppercase()) {',
        'if written.is_empty() {',
    ),
    (
        "a custom element's `alpha` is its presence",
        IR,
        "    if tag.contains('-') && matches!(&*name.to_ascii_lowercase(),",
        "    if tag.is_empty() && matches!(&*name.to_ascii_lowercase(),",
    ),
    (
        "a custom element's `Switch` is its presence",
        IR,
        "    if tag.contains('-') && matches!(&*name.to_ascii_lowercase(),",
        "    if tag.contains('-') && matches!(name,",
    ),
    (
        "a custom element's `open` is a text",
        IR,
        '    if tag.contains(\'-\') && matches!(&*name.to_ascii_lowercase(), "alpha" | "switch") {\n',
        "    if tag.contains('-') {\n",
    ),
    (
        '`xlinkHref` is taken',
        RULE,
        'let href = written.eq_ignore_ascii_case("xlinkHref").then_some("href");',
        'let href = None;',
    ),
    (
        "SVG's names are told on HTML's elements",
        RULE,
        'match markup.drawn.contains(&n) {',
        'match !markup.roots.is_empty() {',
    ),
    (
        '`<math>` is no drawing',
        RULE,
        '"svg" | "math" => true,',
        '"svg" => true,',
    ),
    (
        "markup a value chooses in a drawing is judged",
        RULE,
        "                            inside.extend(roots.iter().copied());\n",
        "                            let _ = roots;\n",
    ),
    (
        "a component named as an element is judged",
        RULE,
        "!names_its_own(self.body, n) && (",
        "(!drawn || !names_its_own(self.body, n)) && (",
    ),
    (
        "a page's metadata is judged twice",
        RULE,
        '        && (element != "meta" || attrs.iter().any(|a| a.name == "itemprop"))\n',
        "",
    ),
    (
        "an item's property is not judged",
        RULE,
        '(element != "meta" || attrs.iter().any(|a| a.name == "itemprop"))',
        '(element != "meta")',
    ),
    (
        "a page's canonical link is judged twice",
        RULE,
        "        && !crate::canonical::is_canonical_link(body, n)\n",
        "",
    ),
    (
        "a `<script>`, which is refused whole, is judged too",
        RULE,
        "        && !NOT_WRITTEN.contains(&element)\n",
        "",
    ),
    # --- where, and what it is told ---
    (
        "the whole attribute is the place, and not its name",
        RULE,
        "        primary_span: a.span.start..a.span.start + a.name.len(),\n",
        "        primary_span: a.span.clone(),\n",
    ),
    (
        'what CSS says is not told so',
        RULE,
        'LEFT_TO_CSS.iter().any(on) || LOOKS',
        'LOOKS',
    ),
    (
        'what CSS says is told on some elements alone',
        RULE,
        'LEFT_TO_CSS.iter().any(on) || LOOKS.contains(&&*name)',
        'LEFT_TO_CSS.iter().any(on)',
    ),
    (
        'what a page computes is told to be a style',
        RULE,
        '    let in_css = match computed {\n',
        '    let in_css = match false && computed {\n',
    ),
    (
        'what is written in braces is taken for computed',
        RULE,
        '!matches!(body.expr(*e), Expr::Literal(_))',
        '!matches!(body.expr(*e), Expr::Error)',
    ),
    (
        "an item's `content` is told to be left out",
        RULE,
        '    if name == "content"\n',
        '    if name == "no"\n',
    ),
    (
        "what was replaced is not told by what",
        RULE,
        "REPLACED.iter().find(replaced)",
        "REPLACED.iter().find(replaced).filter(|_| false)",
    ),
    (
        "a colour is another element's to have",
        RULE,
        '            "color" | "height" | "width" => in_css.into(),\n',
        '            "height" | "width" => in_css.into(),\n',
    ),
    (
        "a `<script>` is offered to write an attribute on",
        RULE,
        "        !NOT_WRITTEN.contains(e) && !host",
        "        !host",
    ),
    (
        "the page's own `<meta>` is offered to write an attribute on",
        RULE,
        "        !NOT_WRITTEN.contains(e) && !host",
        "        !NOT_WRITTEN.contains(e) && (!host || host)",
    ),
    (
        "`srcdoc` is offered for a name near it",
        RULE,
        'on.contains(&element) && *a != "srcdoc"',
        "on.contains(&element)",
    ),
    (
        "two letters that changed places are two slips",
        RULE,
        "                least = least.min(rows[i - 2][j - 2] + 1);\n",
        "                least = least.min(rows[i - 2][j - 2] + 2);\n",
    ),
    (
        "two slips in a short name are near",
        RULE,
        "        3..8 => 1,\n",
        "        3..7 => 1,\n",
    ),
    (
        "two slips in a long name are far",
        RULE,
        "        _ => 2,\n",
        "        _ => 1,\n",
    ),
    (
        "another letter in a short word is a slip",
        RULE,
        "letters > 4 || a.len()",
        "letters > 2 || a.len()",
    ),
    (
        'another word is a slip',
        RULE,
        '        _ if WORDS.contains(&name) => return Vec::new(),\n',
        '',
    ),
    (
        'a name of two letters is near',
        RULE,
        '            a.len() > 2\n                && ',
        '            a.len() > 1\n                && ',
    ),
    (
        '`validate` is told `novalidate`',
        RULE,
        '                && a.starts_with("no") == name.starts_with("no")\n',
        '',
    ),
    (
        '`unchecked` is told `checked`',
        RULE,
        '                && !name.starts_with("un")\n',
        '',
    ),
    (
        "the page's `<meta media>` is offered",
        RULE,
        '"charset" | "http-equiv" | "media"',
        '"charset" | "http-equiv"',
    ),
    (
        'any `xmlns` is taken',
        RULE,
        '"xmlns" => a.value.text() == Some("http://www.w3.org/1999/xhtml"),',
        '"xmlns" => true,',
    ),
    (
        "HTML's own `xmlns` is refused",
        RULE,
        '        "xmlns" => a.value.text() == Some("http://www.w3.org/1999/xhtml"),\n',
        '',
    ),
    (
        "what is farther is told beside what is near",
        RULE,
        "    found.retain(|(n, _)| Some(*n) == least);\n",
        "    let _ = least;\n",
    ),
    (
        "`role` is no name that is near",
        RULE,
        '        .chain(["role"])\n',
        "",
    ),
    (
        "ARIA's names are not near",
        RULE,
        "        .chain(aria)\n",
        "        .chain(aria.filter(|_| false))\n",
    ),
    (
        "`xml:lang` is not told `lang`",
        RULE,
        '        Some(("xml" | "xlink", local)) if has(element, local) => {\n',
        '        Some(("xml" | "xlink", local)) if false && has(element, local) => {\n',
    ),
    (
        "a name of one's own keeps its capitals",
        RULE,
        "        out.push(c.to_ascii_lowercase());\n",
        "        out.push(c);\n",
    ),
    (
        "a name that no `data-` can hold is told as one",
        RULE,
        "        if !(c.is_ascii_alphanumeric() || c == '-') {\n",
        "        if false && !(c.is_ascii_alphanumeric() || c == '-') {\n",
    ),
    # --- one mistake, told once ---
    (
        "what another rule answers is told twice",
        CHECK,
        "    found.retain(|d| d.code != unknown || !known.contains(&d.primary_span.start));\n",
        "    let _ = known;\n",
    ),
    (
        "what any rule says of an attribute no element has is told too",
        CHECK,
        "    found.retain(|d| d.code == unknown || !told.contains(&d.primary_span.start));\n",
        "    let _ = told;\n",
    ),
    (
        "a value on a `<select>` is told by its name",
        CHECK,
        "        crate::codes::FORM_CONTROL_VALUE.id,\n",
        "",
    ),
    (
        "a value bound where nobody types is told by its name",
        CHECK,
        "        crate::codes::BOUND_VALUE.id,\n",
        "",
    ),
    (
        "an attribute given twice is told twice that it is not there",
        CHECK,
        "        crate::codes::DECLARED_TWICE.id,\n",
        "",
    ),
    (
        "an event attribute is told twice",
        CHECK,
        "        crate::codes::CODE_IN_MARKUP.id,\n",
        "",
    ),
    (
        'a mistyped `alt` is asked for',
        CHECK,
        '&& !has_alt(attrs) && !has_a_slip("alt") {',
        '&& !has_alt(attrs) {',
    ),
    (
        "an image button's mistyped `alt` is asked for",
        CHECK,
        '                    && !has_a_slip("alt")\n',
        "",
    ),
    (
        'a mistyped `aria-label` is asked for',
        CHECK,
        '["aria-label", "aria-labelledby", "type"]',
        '["type"]',
    ),
    (
        'an input whose `type` is mistyped is asked for a label',
        CHECK,
        '["aria-label", "aria-labelledby", "type"]',
        '["aria-label", "aria-labelledby"]',
    ),
    (
        'a mistyped `rel` is asked for',
        CHECK,
        '                (None, None) if crate::attributes::meant(body, n, "rel").is_some() => None,\n',
        '',
    ),
    (
        'a mistyped `method` is asked for',
        ROUTES,
        'crate::attributes::meant(body, n, "method").is_some()',
        'crate::attributes::meant(body, n, "method").is_some() && false',
    ),
    (
        'a mistyped `open` is asked for',
        SIGNALS,
        '                    && crate::attributes::meant(body, n, "open").is_none()\n',
        '',
    ),
    (
        "a label's `htmlFor` names no field",
        CHECK,
        "    if let Some(a) = attrs.iter().find(names).or_else(meant) {\n",
        "    if let Some(a) = attrs.iter().find(names).or_else(|| meant().filter(|_| false)) {\n",
    ),
    (
        "a label's `htmlFor` is not `for`",
        RULE,
        'name == "for" && written == "htmlfor"',
        'name == "for" && written == "for"',
    ),
    (
        'any name an element has not is the one that is asked for',
        RULE,
        '            || written != name && nearest(&tag.to_ascii_lowercase(), &written).contains(&name)',
        '            || !written.is_empty()',
    ),
    (
        'a name that is right is looked for among the slips of its page',
        RULE,
        '            || written != name && nearest(',
        '            || nearest(',
    ),
    (
        'a slip nobody tells keeps another rule quiet',
        RULE,
        '    Markup::of(body).wrong(n).find(near)\n',
        '    attrs.iter().find(near)\n',
    ),
    (
        "a `bind:` in a view of no signal is told by nothing",
        SIGNALS,
        "handlers.is_empty() && !dialog && !binds {\n",
        "handlers.is_empty() && !dialog && (binds || !binds) {\n",
    ),
    # --- the rules that read a name in its own case ---
    (
        'a boolean attribute is one in its own case alone',
        IR,
        '    known.any(|b| name.eq_ignore_ascii_case(b))\n',
        '    known.any(|b| name == *b)\n',
    ),
    (
        "another standard's boolean is text",
        IR,
        '        .chain(crate::attributes::BOOLEAN_ELSEWHERE)\n',
        '',
    ),
    (
        '`hidden` is text',
        IR,
        '        .chain(&["hidden"]);\n',
        '        .chain(&[]);\n',
    ),
    (
        'a boolean the standard marks is text',
        TABLE,
        '    "switch",\n];\n',
        '];\n',
    ),
    (
        "a view's `bind:title` is told twice",
        SIGNALS,
        '                if is_a_view(tag) {\n                    continue;\n                }\n',
        '',
    ),
    (
        "a handler's `tabIndex` is not read",
        CHECK,
        "                    attrs.iter().any(|a| a.name.eq_ignore_ascii_case(name))\n                        || crate::attributes::meant",
        "                    attrs.iter().any(|a| a.name == name)\n                        || crate::attributes::meant",
    ),
    (
        "an ARIA name in capitals is not read",
        CHECK,
        '            let name = a.name.to_ascii_lowercase();\n            if name == "role" {\n',
        '            let name = a.name.clone();\n            if name == "role" {\n',
    ),
    # --- what another framework writes ---
    (
        "no attribute is another framework's",
        ADVICE,
        "            let help = attribute(quoted(d, 1)?)?;\n",
        "            let help = attribute(quoted(d, 1)?).filter(|_| false)?;\n",
    ),
    (
        "`htmlFor` is `for` on any element",
        ADVICE,
        '"htmlfor" => matches!(tag.as_str(), "label" | "output").then_some(help),',
        '"htmlfor" => Some(help),',
    ),
    (
        '`defaultValue` is `value` on any element',
        ADVICE,
        '                    "input" | "textarea" => Some(help),\n                    // As',
        '                    "input" | "textarea" | "p" => Some(help),\n                    // As',
    ),
    (
        "a `<select>`'s `defaultValue` is told nothing of its own",
        ADVICE,
        '                    "select" => Some("mark the chosen `<option>` with `selected={..}`"),\n',
        '',
    ),
    (
        "`v-model` binds a checkbox's value",
        ADVICE,
        '                        "input" if !picked => Some(help),\n',
        '                        "input" if picked || !picked => Some(help),\n',
    ),
    (
        "`v-model` is nothing where a person chooses",
        ADVICE,
        '                        "input" | "select" => of(Place::Event, "change"),\n',
        "",
    ),
    (
        "a habit's name is read in its own case",
        HABITS,
        "        false => name.eq_ignore_ascii_case(s),\n",
        "        false => name == *s,\n",
    ),
    (
        "a habit's modifiers are part of its name",
        HABITS,
        "    let name = name.split('.').next()?;\n",
        "",
    ),
    (
        "`v-on:click` is told of no press",
        HABITS,
        '    let on = ["v-on:", "x-on:"].iter().find_map(|p| name.strip_prefix(p));\n',
        '    let on = ["on-"].iter().find_map(|p| name.strip_prefix(p));\n',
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
