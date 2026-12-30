#!/usr/bin/env python3
"""Mutation controls for ADR-0167: markup text is text, and a comment in
markup is `<!-- -->`.

Each mutant undoes one piece:
- the parser: a `//` in markup content, between elements or inside a run of
  text, read as a comment again; markup text read to the line's end; an
  HTML comment read as an element, ended at its first `>`, quiet when it is
  not closed, or kept as text; an unquoted attribute value ended at its
  first mark, run over `/>`, or read as a comment when it begins with `//`;
  what is in a tag and is no attribute skipped, or said twice (ADR-0469);
- the checker (PW5028): a line that reads as a comment let be, only `//`
  read so, or a stylesheet's own comment refused.

A parser mutant must fail `pw-syntax`'s tests, all of them run; a checker
mutant, or one the page would show, `compiler/pw-core/tests/
markup_comments.rs`.

Run from the repository root; `just e14-markup-comments` records the
output. The source is restored after every mutant, whatever happens.
"""

import os
import pathlib
import re
import signal
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"

# (what, suite, file, anchor, replacement)
MUTANTS = [
    (
        "a `//` between elements is a comment again",
        "syntax",
        GRAMMAR,
        "            if depth > 0 {\n                self.markup_text();\n            }\n",
        "",
    ),
    (
        "a `//` inside a run of text is a comment again",
        "syntax",
        GRAMMAR,
        "            // comment, it ran to the line's end, over the closing tag.\n"
        "            self.markup_text();\n",
        "            // comment, it ran to the line's end, over the closing tag.\n",
    ),
    (
        "markup text runs to the line's end",
        "syntax",
        GRAMMAR,
        "        let end = start + rest.find(['<', '{', '}']).unwrap_or(rest.len());\n",
        "        let end = start + rest.find('\\n').unwrap_or(rest.len());\n",
    ),
    (
        "an HTML comment is read as an element",
        "syntax",
        GRAMMAR,
        "                Kind::LAngle if self.src[self.cur_span().start..].starts_with(\"<!--\") => {\n"
        "                    self.markup_comment();\n"
        "                }\n",
        "",
    ),
    (
        "an HTML comment ends at its first `>`",
        "syntax",
        GRAMMAR,
        "        let (end, closed) = match rest.find(\"-->\") {\n"
        "            Some(at) => (start + at + \"-->\".len(), true),\n",
        "        let (end, closed) = match rest.find('>') {\n"
        "            Some(at) => (start + at + \">\".len(), true),\n",
    ),
    (
        "a comment that is not closed is quiet",
        "syntax",
        GRAMMAR,
        "        if !closed {\n"
        "            self.error_help(\n"
        "                \"PW0006\",\n",
        "        if false && !closed {\n"
        "            self.error_help(\n"
        "                \"PW0006\",\n",
    ),
    (
        "a comment in markup is sent as text",
        "core",
        GRAMMAR,
        "                \"close it with `-->`\",\n"
        "            );\n"
        "        }\n"
        "        self.bump();\n",
        "                \"close it with `-->`\",\n"
        "            );\n"
        "        }\n"
        "        self.start(K::Text);\n"
        "        self.bump();\n"
        "        self.finish();\n",
    ),
    (
        "an unquoted value ends at its first mark",
        "syntax",
        GRAMMAR,
        "            .find(|(at, c)| c.is_whitespace() || *c == '>' || rest[*at..].starts_with(\"/>\"))\n",
        "            .find(|(_, c)| !c.is_alphanumeric())\n",
    ),
    (
        "an unquoted value runs over `/>`",
        "syntax",
        GRAMMAR,
        "            .find(|(at, c)| c.is_whitespace() || *c == '>' || rest[*at..].starts_with(\"/>\"))\n",
        "            .find(|(_, c)| c.is_whitespace() || *c == '>')\n",
    ),
    (
        "an unquoted value that begins with `//` is a comment again",
        "syntax",
        GRAMMAR,
        "                .is_some_and(|t| matches!(t.kind, Kind::LineComment | Kind::DocAttr))\n"
        "            {\n"
        "                self.read_unquoted_value();\n"
        "            }\n",
        "                .is_some_and(|t| matches!(t.kind, Kind::LineComment | Kind::DocAttr))\n"
        "                && false\n"
        "            {\n"
        "                self.read_unquoted_value();\n"
        "            }\n",
    ),
    (
        "a value in single quotes ends at a space",
        "syntax",
        GRAMMAR,
        "        let quote = rest.chars().next().filter(|c| matches!(c, '\"' | '\\''));\n",
        "        let quote = rest.chars().next().filter(|c| matches!(c, '\"'));\n",
    ),
    (
        "a quote that nothing closes is a character",
        "syntax",
        GRAMMAR,
        "        if let (Some(q), None) = (quote, closed) {\n",
        "        if let (Some(q), None, true) = (quote, closed, false) {\n",
    ),
    (
        "a value's closing quote may be on a later line",
        "syntax",
        GRAMMAR,
        "            let line = rest[1..].lines().next()?;\n",
        "            let line = &rest[1..];\n",
    ),
    (
        "what is no attribute is skipped",
        "syntax",
        GRAMMAR,
        "            if self.errors.len() == told {\n                self.no_attribute(",
        "            if false {\n                self.no_attribute(",
    ),
    (
        "what follows a value that went wrong is told again",
        "syntax",
        GRAMMAR,
        "            if self.errors.len() == told {\n                self.no_attribute(",
        "            if true {\n                self.no_attribute(",
    ),
    (
        "a name that touches a value's quote is an attribute",
        "syntax",
        GRAMMAR,
        "            if name && after.is_none() {\n",
        "            if name {\n",
    ),
    (
        "the rest of a tag is read after what is no attribute",
        "syntax",
        GRAMMAR,
        "        let end = start + rest_of_tag(&self.src[start..]);\n",
        "        let end = self.cur_span().end;\n",
    ),
    (
        "a tag ends at a `>` in a value's quotes",
        "syntax",
        GRAMMAR,
        "                at += line.find(c).map_or(0, |n| n + 1);\n",
        "                at += line.find(c).map_or(0, |_| 0);\n",
    ),
    (
        "a brace that nothing closes takes the rest of the file",
        "syntax",
        GRAMMAR,
        "    rest.find(['>', '<']).unwrap_or(rest.len()).max(1)\n",
        "    rest.len()\n",
    ),
    (
        "an attribute's name ends at a digit",
        "syntax",
        GRAMMAR,
        "        let ends = |c: char| !(c.is_ascii_alphanumeric() || marks.contains(&c));\n",
        "        let ends = |c: char| !(c.is_ascii_alphabetic() || marks.contains(&c));\n",
    ),
    (
        "`>=` after a tag's last attribute is no end",
        "syntax",
        GRAMMAR,
        "            if rest.starts_with('>') {\n",
        "            if self.at(Kind::RAngle) {\n",
    ),
    (
        "a tag with no end takes the next one's words",
        "syntax",
        GRAMMAR,
        "        while !self.at_eof() && !self.at(Kind::LAngle) {\n            if self.begins",
        "        while !self.at_eof() {\n            if self.begins",
    ),
    (
        'a closing tag closes the innermost, whatever its name',
        "syntax",
        GRAMMAR,
        'Open::Element(_, n) if n.eq_ignore_ascii_case(name));\n        if let Some(i)',
        'Open::Element(_, n) if n.len() < usize::MAX);\n        if let Some(i)',
    ),
    (
        'a closing tag is known in its own case alone',
        "syntax",
        GRAMMAR,
        'Open::Element(_, n) if n.eq_ignore_ascii_case(name));\n        if let Some(i)',
        'Open::Element(_, n) if *n == name);\n        if let Some(i)',
    ),
    (
        'the closing tag of what shows a `}` is known in its own case alone',
        "syntax",
        GRAMMAR,
        'after.any(|tag| element_name(tag).eq_ignore_ascii_case(name))',
        'after.any(|tag| element_name(tag) == *name)',
    ),
    (
        'a closing tag is that of any element its name begins with',
        "syntax",
        GRAMMAR,
        'after.any(|tag| element_name(tag).eq_ignore_ascii_case(name))',
        'after.any(|tag| tag.to_ascii_lowercase().starts_with(&name.to_ascii_lowercase()))',
    ),
    (
        'the next closing tag is known in its own case alone, where a `}` stands',
        "syntax",
        GRAMMAR,
        '|o: &Open| matches!(o, Open::Element(_, n) if n.eq_ignore_ascii_case(name));\n                open',
        '|o: &Open| matches!(o, Open::Element(_, n) if *n == name);\n                open',
    ),
    (
        'the next closing tag is known in its own case alone, after a `/`',
        "syntax",
        GRAMMAR,
        '.is_some_and(|n| n.eq_ignore_ascii_case(name));\n                self_closing',
        '.is_some_and(|n| n == name);\n                self_closing',
    ),
    (
        'a part of a name after its dot ends at its hyphen',
        "syntax",
        GRAMMAR,
        "                // As the first part is: `<my.widget-tag>`.\n                self.name_with(&['-', '_']);\n",
        '                self.bump();\n',
    ),
    (
        'a closing tag too many closes what is open',
        "syntax",
        GRAMMAR,
        'inner.filter(|_| !own);',
        'inner.filter(|_| !own || true);',
    ),
    (
        'a slip in a closing tag closes nothing',
        "syntax",
        GRAMMAR,
        'inner.filter(|_| !own);',
        'inner.filter(|_| !own && false);',
    ),
    (
        'what a closing tag holds is skipped',
        "syntax",
        GRAMMAR,
        "            if self.errors.len() == told {\n                self.error_help(\n",
        "            if false {\n                self.error_help(\n",
    ),
    (
        '`>=` after a closing tag is no end',
        "syntax",
        GRAMMAR,
        "let ends = self.src[self.cur_span().start..].starts_with(['>', '<']);",
        'let ends = self.at(Kind::RAngle) || self.at(Kind::LAngle);',
    ),
    (
        'an element left open is not told',
        "syntax",
        GRAMMAR,
        "                && inner != told\n",
        "                && false\n",
    ),
    (
        'an element that nothing closes takes the rest of the file',
        "syntax",
        GRAMMAR,
        'depth <= 0 || self.ends_the_block(region, &open)',
        'depth <= 0',
    ),
    (
        'a `}` that an element shows ends its block',
        "syntax",
        GRAMMAR,
        'open.iter().any(of)\n',
        'open.iter().any(of) && false\n',
    ),
    (
        'text goes on after a value in braces',
        "syntax",
        GRAMMAR,
        'matches!(c, \'"\' | \'\\\'\' | \'}\');\n            let after',
        'matches!(c, \'"\' | \'\\\'\');\n            let after',
    ),
    (
        'a block is a value',
        "syntax",
        GRAMMAR,
        '            if in_a_tag {',
        '            if false && in_a_tag {',
    ),
    (
        'the `/` a value may hold ends its tag',
        "syntax",
        GRAMMAR,
        'self.src[after..].starts_with("/>")',
        'self.src[after..].starts_with("/>>")',
    ),
    (
        'an `=` with no value after it is let be',
        "syntax",
        GRAMMAR,
        "self.at_eof() || self.src[start..].starts_with(['>', '<']) {\n                self.error_help(",
        "self.at_eof() || self.src[start..].starts_with(['>', '<']) {\n                let _ = |p: &mut Self| p.error_help(",
    ),
    (
        'a quote in text begins a string',
        "syntax",
        GRAMMAR,
        '            self.quoted_text();\n',
        '',
    ),
    (
        'a `<` in text begins a tag',
        "syntax",
        GRAMMAR,
        'depth > 0 && self.no_tag()',
        'depth > 0 && false && self.no_tag()',
    ),
    (
        'a `{/if}` of no block closes an element',
        "syntax",
        GRAMMAR,
        "if block.is_some() && ends {",
        "if ends {",
    ),
    (
        'the rest of the file is read again at each tag',
        "syntax",
        GRAMMAR,
        'let again = lex_from(self.src, first.span.end, known);',
        'let again = lex_from(self.src, first.span.end, |_| false);\n        let _ = known;',
    ),
    (
        'a quote that nothing opens is part of a value',
        "syntax",
        GRAMMAR,
        '\'"\' | \'\\\'\' | \'}\' => return holes == 0,',
        "'}' => return holes == 0,",
    ),
    (
        'a `}` that nothing opens is part of a value',
        "syntax",
        GRAMMAR,
        '\'"\' | \'\\\'\' | \'}\' => return holes == 0,',
        '\'"\' | \'\\\'\' => return holes == 0,',
    ),
    (
        'a hole in a value with no quotes is a stray mark',
        "syntax",
        GRAMMAR,
        "            '{' => holes += 1,\n",
        '',
    ),
    (
        '`<!` in a page is text',
        "syntax",
        GRAMMAR,
        "if self.src[self.cur_span().start + 1..].starts_with(['!', '?']) {",
        'if false {',
    ),
    (
        'an element opened in a block ends after it',
        "syntax",
        GRAMMAR,
        'depth -= self.end_what_is_open(&mut open, i + 1, "");',
        'let _ = i;',
    ),
    (
        'the second of two that nothing closes is told too',
        "syntax",
        GRAMMAR,
        '                && inner != told\n',
        '                && (inner != told || true)\n',
    ),
    (
        "a tag with no end takes the block's",
        "syntax",
        GRAMMAR,
        'if self.begins_its_line(Kind::RBrace) && self.errors.len() == told {',
        'if false {',
    ),
    (
        "a closing tag with no end takes the block's",
        "syntax",
        GRAMMAR,
        '&& !ends && !self.begins_its_line(Kind::RBrace)',
        '&& !ends',
    ),
    (
        'what is wrong in a hole is told twice',
        "syntax",
        GRAMMAR,
        'if closed || self.errors.len() == told {',
        'if closed || self.errors.len() >= told {',
    ),
    (
        'a closing tag is an operand',
        "syntax",
        GRAMMAR,
        '            if self.the_pages() {\n                break;',
        '            if false {\n                break;',
    ),
    (
        'a closing tag begins a value',
        "syntax",
        GRAMMAR,
        'Kind::LAngle if !self.the_pages() => self.template_region(),',
        'Kind::LAngle => self.template_region(),',
    ),
    (
        'a block in a hole with no `}` takes the closing tag',
        "syntax",
        GRAMMAR,
        '!self.at_eof() && !self.the_pages() {\n            guard += 1;',
        '!self.at_eof() {\n            guard += 1;',
    ),
    (
        'a hole with no `}` is told without a hint',
        "syntax",
        GRAMMAR,
        'first.help.get_or_insert_with(help);',
        'let _ = (&first.help, help);',
    ),
    (
        'a tag with no name is one whose `>` stands alone',
        "syntax",
        GRAMMAR,
        "if self.src[self.cur_span().start..].starts_with('>') {",
        'if self.at(Kind::RAngle) {',
    ),
    (
        "a tag's end is looked for again for each closing tag",
        "syntax",
        GRAMMAR,
        'let ends = *ends.or_insert_with(|| at + rest_of_tag(tag));',
        'let _ = ends;\n                let ends = at + rest_of_tag(tag);',
    ),
    (
        'every hole ends at a closing tag',
        "syntax",
        GRAMMAR,
        'std::mem::replace(&mut self.cut_hole, end.is_none())',
        'std::mem::replace(&mut self.cut_hole, true)',
    ),
    (
        'the rest of a hole that went wrong is read as text',
        "syntax",
        GRAMMAR,
        'end.is_some_and(|end| self.cur_span().start < end)',
        'end.is_some_and(|_| false)',
    ),
    (
        'what a mistake makes of its line is told too',
        "syntax",
        GRAMMAR,
        'rest.retain(|e| line(e.span.start) != first);',
        'let _ = (&rest, first);',
    ),
    (
        'a hole ends at the first `}` in it',
        "syntax",
        GRAMMAR,
        '                Kind::LBrace => inside += 1,\n                Kind::RBrace if inside == 0 => return true,',
        '                Kind::LBrace => inside += 0,\n                Kind::RBrace if inside == 0 => return true,',
    ),
    (
        'a space after the `<` hides that a tag has no name',
        "syntax",
        GRAMMAR,
        "if self.src[self.cur_span().start..].starts_with('>') {",
        "if self.src[tag + 1..].starts_with('>') {",
    ),
    (
        'a comment after the `<` hides that a tag has no name',
        "syntax",
        GRAMMAR,
        "if self.src[self.cur_span().start..].starts_with('>') {",
        "if self.src[tag + 1..].trim_start().starts_with('>') {",
    ),
    (
        'a `}` ends the block of markup that is right',
        "syntax",
        GRAMMAR,
        '        let right = closed\n',
        '        let right = false\n',
    ),
    (
        'markup that is wrong is taken for right',
        "syntax",
        GRAMMAR,
        '                trial.errors.is_empty()\n',
        '                true\n',
    ),
    (
        'markup that leaves a block open is taken for right',
        "syntax",
        GRAMMAR,
        '                Open::Block if self.trial => {\n',
        '                Open::Block if self.trial && self.src.is_empty() => {\n',
    ),
    (
        'a hole that has its `}` is told to end with one',
        "syntax",
        GRAMMAR,
        '        if !closed\n            && let Some(tag)',
        '        if (!closed || closed)\n            && let Some(tag)',
    ),
    (
        'a match in a hole with no `}` takes the page as its arms',
        "syntax",
        GRAMMAR,
        '!self.at_eof() && !self.the_pages() {\n                guard += 1;\n                if guard > 5_000 {',
        '!self.at_eof() {\n                guard += 1;\n                if guard > 5_000 {',
    ),
    (
        'a record in a hole with no `}` takes the page as its fields',
        "syntax",
        GRAMMAR,
        '!self.at_eof() && !self.the_pages() {\n            self.start(K::Field);',
        '!self.at_eof() {\n            self.start(K::Field);',
    ),
    (
        'a record that went wrong takes the page to a `}`',
        "syntax",
        GRAMMAR,
        '(depth > 0 || !self.at(Kind::RBrace)) && !self.the_pages() {',
        '(depth > 0 || !self.at(Kind::RBrace)) {',
    ),
    (
        "a line that reads as a comment is let be",
        "core",
        CHECK,
        "                if !(written.starts_with(\"//\") || written.starts_with(\"/*\")) {\n",
        "                if true {\n",
    ),
    (
        "a stylesheet's own comment is refused",
        "core",
        CHECK,
        "                && matches!(tag.to_ascii_lowercase().as_str(), \"style\" | \"script\")\n",
        "                && matches!(tag.to_ascii_lowercase().as_str(), \"script\")\n",
    ),
    (
        "only `//` reads as a comment",
        "core",
        CHECK,
        "                if !(written.starts_with(\"//\") || written.starts_with(\"/*\")) {\n",
        "                if !written.starts_with(\"//\") {\n",
    ),
]

CARGO = {
    "syntax": ["cargo", "test", "--quiet", "--locked", "-p", "pw-syntax"],
    "core": ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test", "markup_comments"],
}

# How long one run may take. Past the bound it is killed with everything it
# started, and the run counts as failing.
BOUND = 900


def run(suite):
    """(built, passed, failed) over the suite's tests."""
    p = subprocess.Popen(CARGO[suite], cwd=ROOT, start_new_session=True,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    try:
        out, _ = p.communicate(timeout=BOUND)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        p.communicate()
        return True, 0, 1
    found = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", out)
    if not found:
        return False, 0, 0
    return True, sum(int(p) for p, _ in found), sum(int(f) for _, f in found)


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    # Stopped from outside, the source is still restored: SIGTERM raises
    # here, and the `finally` below runs.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    for suite in CARGO:
        built, passed, failed = run(suite)
        print(f"baseline ({suite}): {passed} passed, {failed} failed")
        if not built or failed or not passed:
            print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
            mutation_baseline.explain()
            return 1

    survivors = 0
    for what, suite, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        try:
            path.write_text(original.replace(anchor, replacement, 1))
            built, passed, failed = run(suite)
        finally:
            path.write_text(original)
        if not built:
            verdict = "KILLED (does not build)"
        elif failed:
            verdict = f"KILLED ({failed} of {passed + failed} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what} [{suite}]: {verdict}")

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
