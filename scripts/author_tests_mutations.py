#!/usr/bin/env python3
"""Mutation controls for ADR-0465: the tests an app's author writes.

Each mutant undoes one thing `pw test` must never get wrong:
- only a test that ran to its end, reached an `expect` and missed none is a
  pass: not one that failed, stopped, checked nothing or was not run;
- only a run of at least one test, all of them passes, ends with 0: not one of
  no test, of words no name has, of a refused program, or of a runner that did
  not finish;
- what a failure says is so: the line, what came, what should have, how often;
- a test expects something, in its own body, under a name of its own, and drops
  no `Bool` it works out;
- a test that performs an effect, or reaches a query or a predicate, is not run;
- `test` and `expect` stay names wherever a program uses them as names;
- a build has nothing of a test, nor of what is written in one.

Every one must fail a test of its package's, named in `SUITES`. One that does
not build shows nothing, and is told as INVALID and counted with the survivors.

Run from the repository root; `just e14-author-tests` records the output. The
source is restored after every mutant, whatever happens.
"""

import pathlib
import re
import signal
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RUN = ROOT / "runtime/pw-test/src/run.rs"
TELL = ROOT / "runtime/pw-test/src/main.rs"
SHOWN = ROOT / "runtime/pw-test/src/shown.rs"
COMMAND = ROOT / "compiler/pw-cli/src/test_command.rs"
TESTING = ROOT / "compiler/pw-core/src/testing.rs"
LOWER = ROOT / "compiler/pw-core/src/backend/lower.rs"
CHECK = ROOT / "compiler/pw-core/src/check.rs"
VALUES = ROOT / "compiler/pw-core/src/values.rs"
PROGRAM = ROOT / "compiler/pw-core/src/program.rs"
HIR = ROOT / "compiler/pw-core/src/hir.rs"
HIR_LOWER = ROOT / "compiler/pw-core/src/lower.rs"
GRAMMAR = ROOT / "compiler/pw-syntax/src/grammar.rs"
HABITS = ROOT / "compiler/pw-syntax/src/habits.rs"
MARKUP = ROOT / "compiler/pw-core/src/markup_place.rs"

RUNNER = ["-p", "pw-test"]
BINARY = ["-p", "pw-cli", "--test", "author_tests"]
RULES = ["-p", "pw-core", "--test", "author_tests"]
PARSER = ["-p", "pw-syntax", "--lib"]

# What a mutant of each file is held to. The runner's own tests come first
# where it is what changes: the binary's tests build it themselves, so that a
# runner that does not build would fail them, and look like a kill.
SUITES = {
    RUN: [RUNNER, BINARY],
    TELL: [RUNNER, BINARY],
    SHOWN: [RUNNER, BINARY],
    COMMAND: [BINARY],
    TESTING: [RULES, BINARY],
    LOWER: [BINARY],
    CHECK: [RULES],
    VALUES: [RULES],
    PROGRAM: [RULES, BINARY],
    HIR: [RULES, BINARY],
    HIR_LOWER: [BINARY],
    GRAMMAR: [PARSER],
    HABITS: [PARSER],
    MARKUP: [RULES],
}

# (what, file, anchor, replacement)
MUTANTS = [
    # --- what is a pass ----------------------------------------------------
    ("a failing test is reported as passing", RUN,
     "        Ok(()) if !missed.is_empty() => Outcome::Failed(missed),\n",
     "        Ok(()) if !missed.is_empty() => Outcome::Passed { unreached: Vec::new() },\n"),
    ("a test that stopped is reported as passing", RUN,
     "        Err(why) => Outcome::Stopped {\n",
     "        Err(_) if true => Outcome::Passed { unreached: Vec::new() },\n"
     "        Err(why) => Outcome::Stopped {\n"),
    ("a test that reached no `expect` is reported as passing", RUN,
     "        Ok(()) if found.reached.is_empty() => Outcome::CheckedNothing,\n",
     ""),
    ("a test that could not be compiled is reported as passing", RUN,
     "        return Outcome::NotRun {\n"
     "            file: refused.file.clone(),\n"
     "            line: refused.line,\n"
     "            why: refused.why.clone(),\n"
     "        };\n",
     "        let _ = refused;\n        return Outcome::Passed { unreached: Vec::new() };\n"),
    ("an `expect` that was not reached is not said", RUN,
     "        .filter(|e| !reached.contains(&e.at))\n",
     "        .filter(|_| false)\n"),
    ("one `expect` compiled twice is said to be unreached", RUN,
     "        .filter(|e| !reached.contains(&e.at))\n",
     "        .enumerate()\n        .filter(|(n, _)| !found.reached.contains_key(n))\n"
     "        .map(|(_, e)| e)\n"),
    ("any outcome is counted a pass", TELL,
     "        if matches!(outcome, Outcome::Passed { .. }) {\n",
     "        if true {\n"),
    # --- how a run ends ----------------------------------------------------
    ("no tests ran is a success", TELL,
     '{{ expect .. }}");\n        return 2;\n',
     '{{ expect .. }}");\n        return 0;\n'),
    ("a filter that matches nothing is a success", TELL,
     '            counted(suite.tests.len(), "test")\n        );\n        return 2;\n',
     '            counted(suite.tests.len(), "test")\n        );\n        return 0;\n'),
    ("a run with a miss ends with 0", TELL,
     '                counted(picked.len(), "test")\n            );\n            1\n',
     '                counted(picked.len(), "test")\n            );\n            0\n'),
    ("`--only` picks every test", TELL,
     "        .filter(|t| only.is_none_or(|words| t.name.contains(words)))\n",
     "        .filter(|_| only.is_none_or(|_| true))\n"),
    ("what the runner answers is dropped", COMMAND,
     "        Some(code @ 0..=2) => ExitCode::from(code as u8),\n",
     "        Some(0..=2) => ExitCode::SUCCESS,\n"),
    ("a runner that was killed is a success", COMMAND,
     '                code.map_or("it was killed".to_string(), |c| format!("it exited {c}"))\n'
     "            );\n            ExitCode::from(1)\n",
     '                code.map_or("it was killed".to_string(), |c| format!("it exited {c}"))\n'
     "            );\n            ExitCode::SUCCESS\n"),
    ("a run that did not happen is a success", COMMAND,
     '        eprintln!("pw test: {why}");\n        ExitCode::from(2)\n',
     '        eprintln!("pw test: {why}");\n        ExitCode::SUCCESS\n'),
    ("a refused program is a success", COMMAND,
     '        println!("pw test: the program is refused, so no test ran");\n'
     "        return ExitCode::from(1);\n",
     '        println!("pw test: the program is refused, so no test ran");\n'
     "        return ExitCode::SUCCESS;\n"),
    ("the tests of a refused program are run", COMMAND,
     "    if refused(&sources, released.as_ref(), asked.plain) {\n",
     "    if refused(&sources, released.as_ref(), asked.plain) && false {\n"),
    ("an option there is none of is taken for a path", COMMAND,
     '            flag if flag.starts_with("--") => return Err(format!("no option `{flag}`")),\n',
     ""),
    ("what a run wrote is left behind", COMMAND,
     "        let _ = std::fs::remove_dir_all(Path::new(&self.0));\n",
     "        let _ = Path::new(&self.0);\n"),
    # --- what an `expect` holds, and what is said of it --------------------
    ("`==` holds of any two values", RUN,
     '        (Some("=="), [came, wanted]) => Ok(same(came, wanted)),\n',
     '        (Some("=="), [_, _]) => Ok(true),\n'),
    ("`!=` is read as `==`", RUN,
     "Ok(!same(came, wanted)),\n",
     "Ok(same(came, wanted)),\n"),
    ("an ordering always holds", RUN,
     "        (Some(_), [_, _, Val::Bool(held)]) | (None, [Val::Bool(held)]) => Ok(*held),\n",
     "        (Some(_), [_, _, Val::Bool(_)]) => Ok(true),\n"
     "        (None, [Val::Bool(held)]) => Ok(*held),\n"),
    ("a `Bool` always holds", RUN,
     "        (Some(_), [_, _, Val::Bool(held)]) | (None, [Val::Bool(held)]) => Ok(*held),\n",
     "        (Some(_), [_, _, Val::Bool(held)]) => Ok(*held),\n"
     "        (None, [Val::Bool(_)]) => Ok(true),\n"),
    ("how often it was missed is not counted", RUN,
     "                    counted.1 += 1;\n",
     ""),
    ("the last `expect` reached is not said", RUN,
     "                found.last = Some(n);\n",
     ""),
    ("a missed `expect` is said to have passed", TELL,
     "                Some(line) if missed.iter().any(|m| m.line == *line) => {\n",
     "                Some(line) if missed.is_empty() => {\n"),
    ("a test is given more than the app's server gives a call", RUN,
     "        fuel: Some(50_000_000),\n",
     "        fuel: Some(60_000_000),\n"),
    ("a list is the same as one it begins", SHOWN,
     "        |a: &[Val], b: &[Val]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b));\n",
     "        |a: &[Val], b: &[Val]| a.iter().zip(b).all(|(a, b)| same(a, b));\n"),
    ("what is not a number is the same as itself", SHOWN,
     "        (Val::Float64(a), Val::Float64(b)) => a == b,\n",
     "        (Val::Float64(a), Val::Float64(b)) => a.to_bits() == b.to_bits(),\n"),
    ("a space at a string's end is not seen", SHOWN,
     "        (Shown::String, Val::String(s)) => quoted(s),\n",
     "        (Shown::String, Val::String(s)) => s.to_string(),\n"),
    ("a line is told as the one after it", TESTING,
     "    1 + src.as_bytes()[..at.min(src.len())]\n",
     "    2 + src.as_bytes()[..at.min(src.len())]\n"),
    ("a miss is told on the lines its name has", TELL,
     "            c if c.is_control() => c.escape_default().to_string(),\n",
     ""),
    # --- what a test is not given ------------------------------------------
    ("a test that performs an effect is run", TESTING,
     "    let source = performed.sources.iter().min_by_key(|s| s.span.start)?;\n",
     "    let source = performed.sources.iter().min_by_key(|s| s.span.start).filter(|_| false)?;\n"),
    ("a query is run as a function", TESTING,
     "                kind @ (DeclKind::Query |",
     "                kind @ (DeclKind::Command |"),
    ("a resource is run as a function", TESTING,
     " | DeclKind::Resource |",
     " |"),
    ("a predicate is not told as one", TESTING,
     "                DeclKind::Predicate => format!(\n",
     "                DeclKind::Predicate if false => format!(\n"),
    ("a query a function reads is not seen", TESTING,
     "                    left.extend(named(cx, inference, reached).into_iter().map(|(_, d)| d));\n",
     ""),
    ("what a function cannot do is told of the test's file", TESTING,
     "        at: Some((reached.map_or(unit, |def| def.unit), span)),\n",
     "        at: Some((unit, span)),\n"),
    ("an opaque type that is given another is not compared", TESTING,
     "!args.is_empty() && !opaque(*def) =>",
     "!args.is_empty() || opaque(*def) =>"),
    ("a run compares what it cannot be handed", TESTING,
     "            Type::Unit => \"a `()` has no form a component can hand its host\".into(),\n",
     "            Type::Unit if false => \"\".into(),\n"),
    ("a result with nothing in it is not compared", TESTING,
     "            Type::Unit if empty_sides > 0 => {\n",
     "            Type::Unit if empty_sides > 9 => {\n"),
    ("a unit anywhere in such a result is compared", TESTING,
     "                empty_sides -= 1;\n",
     ""),
    ("a side with no type of its own is not told where to go", LOWER,
     "                        construct: UNTYPED_CASE | UNTYPED_LIST,\n",
     "                        construct: UNTYPED_CASE,\n"),
    ("an ordering is given to the host without its answer", LOWER,
     "                        Lowering::Lowered(v) => given.push(v),\n"
     "                        other => return other,\n"
     "                    }\n                }\n                (Some(op.clone()), ty)\n",
     "                        Lowering::Lowered(_) => given.push(came),\n"
     "                        other => return other,\n"
     "                    }\n                }\n                (Some(op.clone()), ty)\n"),
    # --- the rules ---------------------------------------------------------
    ("no rule of tests is asked", CHECK,
     "            out.extend(crate::testing::check(&u.hir, i, workspace, sigs));\n",
     ""),
    ("a test that expects nothing is taken", TESTING,
     "        if is_test && expects == 0 {\n",
     "        if false && expects == 0 {\n"),
    ("an `expect` in a function value is taken", TESTING,
     "            if is_test && !within.contains(&e) {\n",
     "            if is_test {\n"),
    ("two tests of one name are taken", TESTING,
     "            if let Some(first) = named.get(&(module, decl.name.as_str())) {\n",
     "            if let Some(first) = named.get(&(module, decl.name.as_str())).filter(|_| false) {\n"),
    ("a `Bool` a test drops is taken", TESTING,
     "    for e in dropped(body) {\n",
     "    for e in dropped(body).into_iter().filter(|_| false) {\n"),
    ("a `Bool` dropped before a block's end is taken", TESTING,
     "            each(body, before, &mut out);\n",
     "            each(body, &before[..0], &mut out);\n"),
    ("a `return` in a test is taken", TESTING,
     '            Expr::Name(n) if n == "return" => tell(\n',
     '            Expr::Name(n) if n == "return" && false => tell(\n'),
    ("a `?` in a test is taken", TESTING,
     "            Expr::Try { .. } => tell(\n",
     "            Expr::Try { .. } if false => tell(\n"),
    ("a value left uncompared is taken", VALUES,
     "            Expr::Keyword { keyword, args, .. } if keyword == crate::testing::EXPECT => {\n",
     "            Expr::Keyword { keyword, args, .. } if false && keyword == crate::testing::EXPECT => {\n"),
    # --- the words ---------------------------------------------------------
    ("`expect` is no keyword in a test", GRAMMAR,
     "        let outer = std::mem::replace(&mut self.in_test, true);\n",
     "        let outer = std::mem::replace(&mut self.in_test, false);\n"),
    ("what follows a test is still in it", GRAMMAR,
     "        self.in_test = outer;\n",
     "        let _ = outer;\n"),
    ("`test` begins a declaration wherever it is written", GRAMMAR,
     '            && (text != "test" || self.nth_is(n + 1, Kind::Str))\n',
     ""),
    ("a value named `expect` is no value before `as`", GRAMMAR,
     '                && next != "as"\n',
     ""),
    ("a value named `expect` is no value before a clause", GRAMMAR,
     "                && !STMT_CLAUSE_KEYWORDS.contains(&next))\n",
     "                && !next.is_empty())\n"),
    ("what follows an `expect` on its line is dropped", GRAMMAR,
     "                    self.expect_followed(before);\n",
     ""),
    ("a test may declare what its module then has", GRAMMAR,
     "            if test || (self.in_test && self.at_a_declaration()) {\n",
     "            if test {\n"),
    ("a test may be in a function", GRAMMAR,
     "            if test || (self.in_test && self.at_a_declaration()) {\n",
     "            if self.in_test && self.at_a_declaration() {\n"),
    ("`expect a = b` is taken", GRAMMAR,
     "                Kind::Eq if open.iter().all(|group| *group) => {\n",
     "                Kind::Eq if false && open.iter().all(|group| *group) => {\n"),
    ("a test may be named by nothing, or by a value", GRAMMAR,
     "        if plain.is_none_or(|name| name.trim().is_empty()) {\n",
     "        if false && plain.is_none_or(|name| name.trim().is_empty()) {\n"),
    ("a test's own help gives way to another language's habit", HABITS,
     ' || error.code.starts_with("PW71") {\n',
     ' || error.code.starts_with("PW79") {\n'),
    ("a test that holds markup is told to write a view", MARKUP,
     "if self.decl.kind == DeclKind::Test {\n",
     "if false && self.decl.kind == DeclKind::Test {\n"),
    ("two of markup compared in a test are told of braces", MARKUP,
     "                DeclKind::Test => IN_A_TEST,\n",
     ""),
    ("an attribute's `=` in an `expect` is told as a comparison", GRAMMAR,
     "            if Self::begins_markup(&toks, i) {\n",
     "            if false && Self::begins_markup(&toks, i) {\n"),
    ("the `=` of a `===` is told as a name's", GRAMMAR,
     "                Kind::Eq if i > 0 && toks[i - 1].kind == Kind::Cmp => {}\n",
     ""),
    ("what follows a `===` is another statement", GRAMMAR,
     "            if k == Kind::Cmp && self.at(Kind::Eq) {\n",
     "            if false && k == Kind::Cmp && self.at(Kind::Eq) {\n"),
    ("a help repeats what the language does not read", GRAMMAR,
     "        (read && !text.contains('\\n')).then_some(text)\n",
     "        ((read || !read) && !text.contains('\\n')).then_some(text)\n"),
    ("a test is named by its quotes and what follows them", GRAMMAR,
     "held.chars().next().filter(|c| matches!(c, '\\'' | '`'))",
     "held.chars().next().filter(|_| false)"),
    # --- what ships --------------------------------------------------------
    ("a build is made of the program with its tests", PROGRAM,
     "        .map(|u| u.hir.without_tests().filter(|_| tests == Tests::Left))\n",
     "        .map(|u| u.hir.without_tests().filter(|_| false && tests == Tests::Left))\n"),
    ("a part of a build is made of a file with its tests", HIR_LOWER,
     "    hir.without_tests().unwrap_or(hir)\n",
     "    hir\n"),
    ("what a test holds is in what is built", HIR,
     "                *body = Body::empty(*id);\n",
     "                let _ = (body, Body::empty(*id));\n"),
]


def suite(path):
    """(built, passed, failed) over what a mutant of `path` is held to."""
    passed = failed = 0
    for package in SUITES[path]:
        run = subprocess.run(
            ["cargo", "test", "--quiet", "--locked", *package],
            cwd=ROOT, capture_output=True, text=True,
        )
        found = re.findall(
            r"test result: \w+\. (\d+) passed; (\d+) failed", run.stdout + run.stderr)
        if not found:
            return False, 0, 0
        passed += sum(int(p) for p, _ in found)
        failed += sum(int(f) for _, f in found)
        if failed:
            break
    return True, passed, failed


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    # Every suite once, each by a file that is held to it.
    for path in (RUN, TESTING, GRAMMAR):
        built, passed, failed = suite(path)
        print(f"baseline of {path.name}: {passed} passed, {failed} failed", flush=True)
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
            built, passed, failed = suite(path)
        finally:
            path.write_text(original)
        if not built:
            verdict = "INVALID (does not build)"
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
