#!/usr/bin/env python3
"""Mutation controls for ADR-0463: a habit is told what it is written as.

Each mutant undoes one part of it:
- the table: a help that shows code no program compiles, that is no plain
  sentence, or a spelling no program proves; the guide's table, one row of it
  wrong or two of them taken for each other;
- the parser's side: a habit read where there is none, for each thing that says
  a program wrote one (what follows its word, a `?`, a `[`, a `<` or a quote;
  what a comment, a text, a type or an npm package holds), and one not read;
- the checks' side: a name, a type or a member the program declares taken for
  a habit; a record's field, an attribute, a sum, and a value with no text form
  answered as habits; and what only the build refuses.

Each must fail `compiler/pw-core/tests/habits.rs`, at an `assert`: a mutant
that does not build, or that fails by a panic anywhere else, has shown nothing,
and counts as a survivor.

Run from the repository root; `just e14-habits` records the output. The source
is restored after every mutant, whatever happens.
"""

import pathlib
import subprocess
import sys

import cargo_assertion_results

ROOT = pathlib.Path(__file__).resolve().parent.parent
TABLE = ROOT / "compiler/pw-syntax/src/habits.rs"
CHECKS = ROOT / "compiler/pw-core/src/habits.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
GUIDE = ROOT / "docs/guide/errors.md"
TESTS = ROOT / "compiler/pw-core/tests/habits.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    # --- the table ------------------------------------------------------------
    (
        "a help shows a function the library does not have",
        TABLE,
        "write `List.any(names, (name) => name == \\\"Ada\\\")` with",
        "write `List.includes(names, \\\"Ada\\\")` with",
    ),
    (
        "a help leaves out what it says to write",
        TABLE,
        '"leave out `export`: another',
        '"write `export`: another',
    ),
    (
        "a help is not one plain sentence",
        TABLE,
        '"write `String`"',
        '"write `String`."',
    ),
    (
        "a spelling is added that no program proves",
        TABLE,
        'Name "fetch(" | "axios" =>',
        'Name "fetch(" | "axios" | "superagent" =>',
    ),
    (
        "the guide says another thing than the compiler",
        GUIDE,
        "`(click)` | `on:press={() => ..}` |\n",
        "`(click)` | `on:click={() => ..}` |\n",
    ),
    (
        "two rows of the guide are taken for each other",
        GUIDE,
        "| `a === b` | `==` |\n",
        "| `a === b` | `None` |\n",
    ),
    (
        "the guide's first cell is no habit of its row",
        GUIDE,
        "| `a === b` | `==` |\n",
        "| `a == b` | `==` |\n",
    ),
    # --- the parser's side: comments and imports ------------------------------
    (
        "a string in single quotes is no import's",
        TABLE,
        "|| self.text(end) == \"'\" && self.closed(end);",
        "|| self.text(end) == \"'\" && false;",
    ),
    (
        "any quote after `import` begins a string",
        TABLE,
        "|| self.text(end) == \"'\" && self.closed(end);",
        "|| self.text(end) == \"'\";",
    ),
    (
        "any import with a string after it is JavaScript's",
        TABLE,
        "(quoted && from && self.at <= end)",
        "(quoted && (from || true) && self.at <= end)",
    ),
    (
        "an import goes on into the next",
        TABLE,
        '!named(i) || self.text(i) == "import"',
        '!named(i) || (false && self.text(i) == "import")',
    ),
    (
        "what an npm package gives is the program's",
        TABLE,
        ".is_none_or(|o| o > 0 && toks[o - 1].kind == Dot)",
        ".is_none_or(|o| o > 0)",
    ),
    (
        "a comment is told at each of its lines",
        TABLE,
        "if start < read || answered",
        "if (false && start < read) || answered",
    ),
    (
        "a comment ends with its first line",
        TABLE,
        "            Some(n) => start + 2 + n + 2,\n",
        "            Some(_) => self.line_end(start),\n",
    ),
    # --- the parser's side: names and words -----------------------------------
    (
        "a comment in markup is none",
        TABLE,
        "let braced = *i > 0 &&",
        "let braced = false &&",
    ),
    (
        "a name is any that begins as a habit's does",
        TABLE,
        "spelling.ends_with(['(', '.']) || whole(rest)",
        "!spelling.is_empty() || whole(rest)",
    ),
    (
        "a word the file names something by is a habit",
        TABLE,
        "            .filter(|_| !names.contains(self.text(i)))\n",
        "            .filter(|_| i < usize::MAX || !names.contains(self.text(i)))\n",
    ),
    (
        "a lambda's parameter and an imported name are not the file's",
        TABLE,
        "        matches!(toks[next].kind, Comma |",
        "        false && matches!(toks[next].kind, Comma |",
    ),
    (
        "a word is a habit wherever it stands",
        TABLE,
        "if !begins || !code {",
        "if (false && !begins) || !code {",
    ),
    (
        "a word is a habit whatever follows it",
        TABLE,
        "if !begins || !code {",
        "if !begins || (false && !code) {",
    ),
    (
        "words in parentheses are a call's",
        TABLE,
        "LParen => self.joined(j - 1),",
        "LParen => j > 0,",
    ),
    (
        "what a tag holds is code's",
        TABLE,
        ".take_while(|&j| !self.tag(j)).any(code)",
        ".take_while(|&j| j < usize::MAX).any(code)",
    ),
    (
        "`case` is JavaScript's whatever follows it",
        TABLE,
        '"case" => matches!(self.kind(i + 1), Some(Int | Str)),',
        '"case" => self.kind(i + 1).is_some(),',
    ),
    (
        "`export default` of a name is no habit",
        TABLE,
        '"export" if self.text(i + 1) == "default" => true,',
        '"export" if self.text(i + 1) == "default" => false,',
    ),
    (
        "an `import` with no string is JavaScript's",
        TABLE,
        '"import" => false,',
        '"import" => true,',
    ),
    (
        "a function that a `let` names is JavaScript's",
        TABLE,
        'let arrow = matches!(word, "const" | "var")',
        'let arrow = word != "await"',
    ),
    (
        "the browser's own are written by their type's name",
        TABLE,
        '"new" if !names.contains(&a_type(self.text(at + 1))) =>',
        '"new" if names.is_empty() =>',
    ),
    (
        "what a line calls says no more than the word that keeps it",
        TABLE,
        "line().skip(1).find_map(called)",
        "line().take(0).find_map(called)",
    ),
    (
        "a loop with no `const` is no loop",
        TABLE,
        '"const" | "let" | "var" | "of");',
        '"const" | "let" | "var");',
    ),
    (
        "a line is answered at each of its errors",
        TABLE,
        "|| answered.contains(&line)",
        "|| (false && answered.contains(&line))",
    ),
    # --- the parser's side: shapes --------------------------------------------
    (
        "a list written apart from a name is an index",
        TABLE,
        "(Some(Ident | RParen | RBracket), LBracket) if touches =>",
        "(Some(Ident | RParen | RBracket), LBracket) =>",
    ),
    (
        "whatever is in brackets is an index",
        TABLE,
        "Int if self.kind(at + 2) == Some(RBracket)",
        "Int | Str | Ident if self.kind(at + 2) == Some(RBracket)",
    ),
    (
        "a list's `[]` after a value is a type's",
        TABLE,
        "Some(Colon | Arrow | LAngle)",
        "Some(Colon | Arrow | LAngle | LBracket)",
    ),
    (
        "a `+` twice between two values is an increment",
        TABLE,
        "(!value || self.newline(at))",
        "(!value || !self.newline(at))",
    ),
    (
        "an apostrophe is a quote",
        TABLE,
        "(!word && self.closed(at))",
        "((!word || true) && self.closed(at))",
    ),
    (
        "a comment's backtick between declarations is a string's",
        TABLE,
        '(inside && self.closed(at)).then_some("`")?',
        '((inside || at > 0) && self.closed(at)).then_some("`")?',
    ),
    (
        "a backtick by itself begins a string",
        TABLE,
        '(inside && self.closed(at)).then_some("`")?',
        '(inside && (self.closed(at) || at > 0)).then_some("`")?',
    ),
    (
        "`&&` between two values is markup shown by one",
        TABLE,
        "self.tag(at + 1 + parens).then_some",
        "(at > 0 || self.tag(at + 1 + parens)).then_some",
    ),
    (
        "markup in parentheses is not read as markup",
        TABLE,
        "usize::from(self.kind(at + 1) == Some(LParen))",
        "usize::from(false && self.kind(at + 1) == Some(LParen))",
    ),
    (
        "a comparison with a name is a tag",
        TABLE,
        "self.kind(i) == Some(Kind::LAngle) && self.joined(i)",
        "self.kind(i) == Some(Kind::LAngle)",
    ),
    (
        "any markup between declarations wants a page",
        TABLE,
        "(None, LAngle) if self.tag(at)",
        "(_, LAngle) if self.tag(at)",
    ),
    (
        "an early return's `?` asks",
        TABLE,
        "kind.filter(|_| i > 0 && !self.joined(i - 1))",
        "kind.filter(|k| i > 0 && (*k == Kind::Question || !self.joined(i - 1)))",
    ),
    (
        "a type's `:` is a conditional's",
        TABLE,
        "kind.filter(|_| i > 0 && !self.joined(i - 1))",
        "kind.filter(|k| i > 0 && (*k == Kind::Colon || !self.joined(i - 1)))",
    ),
    (
        "an expression parsed alone is not advised",
        GRAMMAR,
        "    crate::habits::advise(src, None, &mut p.errors);\n",
        "",
    ),
    # --- the checks' side -----------------------------------------------------
    (
        "a check's refusal is not advised",
        CHECK,
        "crate::habits::advise(&mut out, hirs, &u.hir, &u.src);",
        "crate::habits::advise(&mut out[..0], hirs, &u.hir, &u.src);",
    ),
    (
        "a name the program declares is a habit",
        CHECKS,
        'head == "document" || !declares(hirs, head)',
        "!head.is_empty() || !declares(hirs, head)",
    ),
    (
        "the platform's `document` is the program's",
        CHECKS,
        'head == "document" || !declares(hirs, head)',
        "!declares(hirs, head)",
    ),
    (
        "a type the program declares is a habit",
        CHECKS,
        "of(Place::Type, ty).filter(|_| !own)",
        "of(Place::Type, ty).filter(|_| !own || own)",
    ),
    (
        "a member the program declares is a habit",
        CHECKS,
        ".filter(|_| !declares(hirs, member))",
        ".filter(|_| !member.is_empty() || !declares(hirs, member))",
    ),
    (
        "a module's name is not the program's",
        CHECKS,
        "let module = |m: &str| m.rsplit('.').next() == Some(name);",
        "let module = |m: &str| m.rsplit('.').next() == Some(name) && false;",
    ),
    (
        "a declaration's name is not the program's",
        CHECKS,
        "d.kind != DeclKind::Import && d.name == name",
        "d.kind == DeclKind::Import && d.name == name",
    ),
    (
        "a sum of a number and text joins text",
        CHECKS,
        """=> src.get(at..)?.starts_with('"')""",
        "=> true",
    ),
    (
        "text less a number joins text",
        CHECKS,
        '["+", "Int or Float", "String"] |',
        '[_, "Int or Float", "String"] |',
    ),
    (
        "the two errors of one sum are told two things",
        CHECKS,
        ' | ["+", "String", "Int" | "Bool"] =>',
        " =>",
    ),
    (
        "a key event has a field's text",
        CHECKS,
        '.filter(|r| holds || *r != "value")',
        '.filter(|r| holds || !r.is_empty())',
    ),
    (
        "the length of a query's list is not told",
        CHECKS,
        "`.length` is read from",
        "`.length` is taken from",
    ),
    (
        "an event with a key or a modifier is no event",
        TABLE,
        "event.find(|c: char| !c.is_ascii_alphabetic())",
        "event.find(|_: char| false)",
    ),
    (
        "text is joined to a value with no text form",
        CHECKS,
        "|| !textless.contains(&line(d))",
        "|| !textless.contains(&line(d)) || true",
    ),
    (
        "text is joined in an attribute as in a page",
        CHECKS,
        "&& !attribute",
        "&& (!attribute || true)",
    ),
    (
        "a list in an attribute is a page's rows",
        CHECKS,
        'quoted(d, 0) == Some("{..}") &&',
        "quoted(d, 0).is_some() &&",
    ),
    (
        "any value with no text is a list",
        CHECKS,
        'quoted(d, 1).is_some_and(|t| t.starts_with("List<"))',
        "quoted(d, 1).is_some()",
    ),
    (
        "any block that closes none is a comment",
        CHECKS,
        'b.starts_with("{/*")',
        'b.starts_with("{/")',
    ),
    (
        "a member called through its value is not told",
        CHECKS,
        '"a local member used as a callable"',
        '"a local member used as no callable"',
    ),
    (
        "a member read in text is not told",
        CHECKS,
        '"through a member function in a text part"',
        '"through no member function in a text part"',
    ),
    (
        "a length read in a handler is not told",
        CHECKS,
        '"a field of something that is not a record"',
        '"a field of something that is a record"',
    ),
    (
        "all that only the build refuses is one habit",
        CHECKS,
        ".filter(|_| read)",
        ".filter(|_| read || !read)",
    ),
]


def run():
    """(ran, passed, failed): a failure is one at an `assert` of the tests',
    and anything else is no run."""
    command = ["cargo", "test", "--locked", "-p", "pw-core", "--test", "habits"]
    r = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    result = cargo_assertion_results.validate(r.returncode, r.stdout + r.stderr, root=ROOT, sources=[TESTS])
    return result.valid, result.passed, result.failed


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
