#!/usr/bin/env python3
"""Mutation controls for ADR-0467: a record is opened by its type's name, and
a name written where a value is names one.

Each mutant undoes one piece:
1. the parser: a `{` opens a record after a type's name alone, by its capital,
   its path among it, and not a page's block or what a later line opens; the
   braces of an `if`'s, a `for`'s and a `match`'s head are its body's, but
   inside brackets of the head's own; a record written there is told once, as
   one; a missing comma is told as that; nothing more is told of a record one
   of whose fields is refused; and no pattern, `let` or parameter takes a
   record apart;
2. the values check: a record of a type nothing declares, of one with no
   fields, and of a case, each told, and one whose import failed not told
   twice; and a field given alone has the value of its name, everywhere one
   given a value does;
3. the names check: a type, this file's, another's or the language's, is no
   value, told once, with how one is built; a predicate and a sum type's case
   are;
4. a type is named with a capital letter (PW0625).

Each must fail a test of `record_heads.rs`, `names_alone.rs`,
`fields_alone.rs` or `case_names.rs`.

Run from the repository root; `just e14-record-heads` records the output. The
source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "compiler/pw-core/src/check.rs"
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
NAMES = ROOT / "compiler/pw-core/src/names.rs"
RULES = ROOT / "compiler/pw-core/src/rules.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"

# (what, file, anchor, replacement)
MUTANTS = [
    (
        "any name before a `{` opens a record",
        GRAMMAR,
        "            || pattern_kind(name) != PatternKind::Case\n"
        "            || self.nth_is(1, Kind::Hash)",
        "            || self.nth_is(1, Kind::Hash)",
    ),
    (
        "a page's own braces are a record's",
        GRAMMAR,
        "            || self.nth_is(1, Kind::Hash)\n"
        "            || self.nth_is(1, Kind::Colon)",
        "            || self.nth_is(1, Kind::Colon)",
    ),
    (
        "a later line's braces are a record's",
        GRAMMAR,
        "            fields || !self.newline_ahead()\n",
        "            true\n",
    ),
    (
        "a later line's braces are never a record's",
        GRAMMAR,
        "            fields || !self.newline_ahead()\n",
        "            !self.newline_ahead()\n",
    ),
    (
        "a type's path opens no record",
        GRAMMAR,
        "                path = path.map(|p| p.start..self.nth(1).span.end);\n",
        "",
    ),
    (
        "a call of a type's name is a record's head",
        GRAMMAR,
        "                path = None;\n                self.b.start_at(cp, K::CallExpr);\n",
        "                self.b.start_at(cp, K::CallExpr);\n",
    ),
    (
        "a head's braces are a record's",
        GRAMMAR,
        "            self.record_in_a_head(fields)\n",
        "            true\n",
    ),
    (
        "a body that labels a property is a record",
        GRAMMAR,
        "            self.record_in_a_head(fields)\n",
        "            fields || self.record_in_a_head(fields)\n",
    ),
    (
        "a record in a head is not read as one",
        GRAMMAR,
        "            self.record_in_a_head(fields)\n",
        "            false\n",
    ),
    (
        "a record of one field alone in a head is not read as one",
        GRAMMAR,
        "        if !fields && !one && !self.nth_is(1, Kind::RBrace) {\n",
        "        if !fields && !self.nth_is(1, Kind::RBrace) {\n",
    ),
    (
        "a head's record is one only before the body",
        GRAMMAR,
        "                    return (fields || same_line)\n"
        "                        && matches!(k, Kind::Dot | Kind::Cmp | Kind::Amp | Kind::Pipe);\n",
        "                    return false && fields;\n",
    ),
    (
        "a head's record is not one before an operator on the next line",
        GRAMMAR,
        "                    return (fields || same_line)\n"
        "                        && matches!(k, Kind::Dot | Kind::Cmp | Kind::Amp | Kind::Pipe);\n",
        "                    return same_line\n"
        "                        && matches!(k, Kind::Dot | Kind::Cmp | Kind::Amp | Kind::Pipe);\n",
    ),
    (
        "a head's record is not one before `|`",
        GRAMMAR,
        "                    return (fields || same_line)\n"
        "                        && matches!(k, Kind::Dot | Kind::Cmp | Kind::Amp | Kind::Pipe);\n",
        "                    return (fields || same_line)\n"
        "                        && matches!(k, Kind::Dot | Kind::Cmp | Kind::Amp);\n",
    ),
    (
        "a head's record is not one before `|>`",
        GRAMMAR,
        "                Kind::PipeGt if closed => return same_line,\n",
        "",
    ),
    (
        "a `let` with no name is one when a block follows",
        GRAMMAR,
        "            if !self.at(Kind::LBrace) || self.newline_ahead() {\n",
        "            if !self.at(Kind::LBrace) {\n",
    ),
    (
        "a block on the line after a body makes a record of it",
        GRAMMAR,
        "                Kind::LBrace if closed => return fields || same_line,\n",
        "                Kind::LBrace if closed => return true,\n",
    ),
    (
        "a record in a head is not told",
        GRAMMAR,
        "                if self.in_head {\n",
        "                if false {\n",
    ),
    (
        "any braces with a body after them are a record's",
        GRAMMAR,
        "        if !fields && !one && !self.nth_is(1, Kind::RBrace) {\n",
        "        if false && !one {\n",
    ),
    (
        "a head's parentheses are the head",
        GRAMMAR,
        "                let outside = std::mem::replace(&mut self.in_head, false);\n",
        "                let outside = self.in_head;\n",
    ),
    (
        "a call's arguments in a head are the head",
        GRAMMAR,
        "                        self.bump();\n                        self.bump();\n"
        "                    }\n                    self.headed(false, |p| p.expr(0));\n",
        "                        self.bump();\n                        self.bump();\n"
        "                    }\n                    self.expr(0);\n",
    ),
    (
        "a list in a head is the head",
        GRAMMAR,
        "                        break;\n                    }\n"
        "                    self.headed(false, |p| p.expr(0));\n",
        "                        break;\n                    }\n"
        "                    self.expr(0);\n",
    ),
    (
        "a block in a head is the head",
        GRAMMAR,
        "        self.headed(false, |p| p.block_of(clauses));\n",
        "        self.block_of(clauses);\n",
    ),
    (
        "an arm in a head is the head",
        GRAMMAR,
        "                    self.headed(false, Self::arm_body);\n",
        "                    self.arm_body();\n",
    ),
    (
        "a record in a record in a head is told too",
        GRAMMAR,
        "                self.headed(false, Self::record_fields);\n",
        "                self.record_fields();\n",
    ),
    (
        "a missing comma is not told as that",
        GRAMMAR,
        "            } else if another || self.at(Kind::Semi) {\n",
        "            } else if self.at(Kind::Semi) {\n",
    ),
    (
        "a `;` between two fields is not told as that",
        GRAMMAR,
        "            } else if another || self.at(Kind::Semi) {\n",
        "            } else if another {\n",
    ),
    (
        "a refused field's record is read on as a block",
        GRAMMAR,
        "        if self.errors.len() > errors {\n            // One of its fields",
        "        if false {\n            // One of its fields",
    ),
    (
        "a missing value takes the `}` after it",
        GRAMMAR,
        "                if !self.at(Kind::RBrace) && !self.the_pages() {\n                    self.bump();\n",
        "                {\n                    self.bump();\n",
    ),
    (
        "a record's pattern is read on as arms",
        GRAMMAR,
        "                } else if is_ctor && self.at(Kind::LBrace) {\n",
        "                } else if false && is_ctor {\n",
    ),
    (
        "a `let` takes a record apart",
        GRAMMAR,
        "            if self.at(Kind::LBrace) && !self.newline_ahead() {\n",
        "            if false {\n",
    ),
    (
        "a lambda takes a record apart",
        GRAMMAR,
        "                if self.at(Kind::FatArrow) {\n"
        "                    self.no_braces",
        "                if false {\n"
        "                    self.no_braces",
    ),
    (
        "a field given alone has no value",
        LOWER,
        "b.expr(Expr::Name(name.clone()), span.clone())",
        "b.expr(Expr::Error, span.clone())",
    ),
    (
        "a type's path keeps the space in it",
        LOWER,
        "                        .filter(|t| !t.kind().is_trivia())\n                        .map(|t| t.text().to_string())\n",
        "                        .map(|t| t.text().to_string())\n",
    ),
    (
        "a type nothing declares is not told",
        VALUES,
        "                return told(\n                    RelationKind::Annotation,\n",
        "                if true {\n                    return unknown;\n                }\n"
        "                return told(\n                    RelationKind::Annotation,\n",
    ),
    (
        "a type whose import failed is told twice",
        VALUES,
        "            _ if owned_by_a_failed_import(self.ws, self.at, name) => return unknown,\n",
        "",
    ),
    (
        "one of the language's own types is told as undeclared",
        VALUES,
        "            _ if crate::resolved::is_provided(name) => return no_fields(),\n",
        "",
    ),
    (
        "a type with no fields is not told",
        VALUES,
        "            return no_fields();\n",
        "            return unknown;\n",
    ),
    (
        "a case is told as an undeclared type",
        VALUES,
        "                if let Some((of, holds, named)) = self.case_written(name) {\n",
        "                if let Some((of, holds, named)) = self.case_written(name).filter(|_| false) {\n",
    ),
    (
        "a module that is there answers for a type it does not declare",
        VALUES,
        "                    module.is_none()\n"
        "                        && !t\n",
        "                    !t\n",
    ),
    (
        "a type of this file is a value",
        NAMES,
        "            return Named::NoValue(Some(*def));\n",
        "            return Named::Value;\n",
    ),
    (
        "a type of another module is a value",
        NAMES,
        "                    Named::NoValue(Some(d))\n",
        "                    let _ = d;\n"
        "                    Named::Value\n",
    ),
    (
        "a predicate is no value",
        NAMES,
        "        for ns in [Namespace::Term, Namespace::Predicate] {\n",
        "        for ns in [Namespace::Term] {\n",
    ),
    (
        "a case read by its type's name is refused",
        NAMES,
        "                    true if cases => {}\n",
        "",
    ),
    (
        "a sum type alone is a value",
        NAMES,
        "                    true if cases => {}\n",
        "                    _ if cases => {}\n",
    ),
    (
        "a member of any type is a case",
        NAMES,
        "                    true if cases => {}\n",
        "                    true => {}\n",
    ),
    (
        "the language's own type is bound by nothing",
        NAMES,
        "            true => Named::NoValue(None),\n",
        "            true => Named::Nothing,\n",
    ),
    (
        "a case that holds something is written alone",
        NAMES,
        "                    false => format!(\"`{}(..)`\", c.name),\n",
        "                    false => format!(\"`{}`\", c.name),\n",
    ),
    (
        "an opaque type is built of nothing",
        NAMES,
        "        _ if named.is_some_and(|d| d.kind == DeclKind::Opaque) => {\n",
        "        _ if false => {\n",
    ),
    (
        "a type a page shows, and a page a press calls, are told twice",
        CHECK,
        "            told_by_its_own_rule(&mut out);\n",
        "",
    ),
    (
        "a page a press calls is told twice",
        CHECK,
        "                || d.reason == \"event_attribute_names_no_handler\"\n",
        "",
    ),
    (
        "a type named in lowercase is accepted",
        RULES,
        "        check_type_name(decl, &mut out);\n",
        "",
    ),
    (
        "a name is told to be written with its underscore",
        RULES,
        "        .trim_start_matches(|c: char| !c.is_alphabetic())\n",
        "",
    ),
]

CARGO = [
    "cargo", "test", "--color=never", "--locked", "--no-fail-fast", "-p", "pw-core",
    "--test", "record_heads", "--test", "names_alone", "--test", "case_names",
    "--test", "fields_alone", "--", "--format=pretty",
]

TARGETS = {CARGO[i + 1] for i, arg in enumerate(CARGO) if arg == "--test"}


def inventory(status, output):
    """Require every target, every named test and a consistent native exit."""
    import cargo_test_results

    result = cargo_test_results.parse(status, output)
    if not result.valid:
        return None
    sections = re.split(r"^ +Running tests/(\w+)\.rs .*\n", output, flags=re.M)
    if sorted(sections[1::2]) != sorted(TARGETS):
        return None
    names = []
    for target, section in zip(sections[1::2], sections[2::2]):
        summaries = re.findall(
            r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; "
            r"0 ignored; 0 measured; 0 filtered out;", section, re.M
        )
        tests = re.findall(r"^test (\S+) \.\.\. (ok|FAILED)$", section, re.M)
        passed = sum(verdict == "ok" for _, verdict in tests)
        if not tests or summaries != [(str(passed), str(len(tests) - passed))]:
            return None
        names.extend((target, name) for name, _ in tests)
    if len(names) != result.passed + result.failed or len(set(names)) != len(names):
        return None
    return sorted(names), result.failed


def valid_report(report):
    """Check the complete report, including diagnostics emitted on exit."""
    import ci_summary
    import evidence_counts

    if ci_summary.memory_failures(report) or "produced by: just e14-record-heads\n" not in report:
        return False
    baseline, _, controls = report.partition("== mutation controls")
    result = inventory(0, baseline)
    if not result:
        return False
    count = len(result[0])
    if f"baseline: {count} passed, 0 failed\n" not in controls:
        return False
    blocks = evidence_counts.blocks(controls)
    if len(blocks) != 1:
        return False
    _, killed, total, verdicts = blocks[0]
    if not total or killed != total or evidence_counts.disagree(MUTANTS, killed, total, verdicts):
        return False
    for _, _, verdict in verdicts:
        match = re.fullmatch(rf"KILLED \((\d+) of {count} tests fail\)", verdict)
        if not match or not 1 <= int(match[1]) <= count:
            return False
    return True


def cargo_tests(baseline=False):
    import producer_process

    try:
        child = producer_process.run(CARGO, cwd=ROOT, timeout=900)
    except subprocess.TimeoutExpired:
        print("FAIL: Cargo timed out")
        return None
    result = inventory(child.returncode, child.stdout)
    if result is None or (baseline and result[1]):
        print(child.stdout)
    elif baseline:
        for line in child.stdout.splitlines():
            if line.startswith("test ") or line.lstrip().startswith("Running tests/"):
                print(line)
    return result


def main():
    import mutation_baseline  # capture diagnostics from the first Cargo run
    import mutation_source

    watch = mutation_baseline.mutation_bound.start()
    baseline = cargo_tests(baseline=True)
    if not baseline or baseline[1] or (watch and watch.stopped):
        print("FAIL: the unmutated baseline is not green; no mutant can mean anything")
        mutation_baseline.explain()
        return 1
    names, _ = baseline
    print("\n== mutation controls (scripts/record_head_mutations.py)\n")
    print(f"baseline: {len(names)} passed, 0 failed", flush=True)

    survivors = 0
    for what, path, anchor, replacement in MUTANTS:
        original = path.read_text()
        if original.count(anchor) != 1:
            print(f"{what}: ANCHOR NOT FOUND EXACTLY ONCE in {path.name}")
            survivors += 1
            continue
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            result = cargo_tests()
        if not result or result[0] != names or (watch and watch.stopped):
            print(f"FAIL: {what}: invalid or incomplete Cargo result")
            return 1
        if result[1]:
            verdict = f"KILLED ({result[1]} of {len(names)} tests fail)"
        else:
            verdict = "SURVIVED"
            survivors += 1
        print(f"{what}: {verdict}", flush=True)

    print(f"{len(MUTANTS) - survivors} of {len(MUTANTS)} mutants killed")
    return 1 if survivors else 0


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--check-report":
        if not valid_report(pathlib.Path(sys.argv[2]).read_text()):
            sys.exit("FAIL: incomplete or invalid record-head evidence")
        sys.exit(0)
    sys.exit(main())
