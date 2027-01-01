#!/usr/bin/env python3
"""ADR-0459: `pw lsp` says in an editor what `pw check` says.

Each control undoes one rule of the server: a place is counted as an editor
counts it, and a note is in its own file; what is open is read before the disk;
what is told is of the text the editor shows, and is taken back when it no
longer holds; a file that does not parse is wrong alone; a file is checked with
the program it is part of; and the protocol's messages are told apart, and
begin and end as it has them. An outline is what the program wrote; a file is
formatted where it parses, and says the same after; a fix is an edit the checker
wrote; and what is asked while a check is due is answered of the new text. A name
means what the check read it as: its binding, or a declaration of its namespace.

Strict, as the other controls of this kind: the shared native assertion
validator (each failing test fails at one `assert` in the named sources), the
exact test inventory on the baseline and every control, every source restored
and checked by digest. A build, timeout or other panic is an invalid run, never
a kill; the first invalid or surviving control stops it. Run from the
repository root, whole.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
CLI = ROOT / "compiler/pw-cli"
MAIN = CLI / "src/main.rs"
SERVER = CLI / "src/lsp.rs"
PROGRAMS = CLI / "src/lsp/programs.rs"
TEXT = CLI / "src/lsp/text.rs"
SYMBOLS = CLI / "src/lsp/symbols.rs"
FORMAT = CLI / "src/lsp/format.rs"
NAMES = CLI / "src/lsp/names.rs"
FMT = ROOT / "compiler/pw-syntax/src/fmt.rs"
WIRE = CLI / "src/lsp/wire.rs"

EDITOR = [
    "a_file_beside_a_project_that_names_it_is_the_projects",
    "a_file_is_checked_with_the_program_it_is_part_of",
    "a_file_is_formatted_as_pw_fmt_formats_it",
    "a_file_of_a_project_that_cannot_be_read_is_not_checked",
    "a_file_that_does_not_parse_is_wrong_alone",
    "a_fix_that_is_an_edit_is_offered_and_puts_it_right",
    "a_name_goes_to_what_it_means",
    "a_name_that_use_binds_is_one",
    "a_nearest_project_that_cannot_be_read_has_what_it_last_named",
    "a_note_is_in_its_own_file_and_a_column_is_counted_as_editors_count",
    "a_program_is_held_to_its_projects_schema_lock",
    "an_edit_is_checked_as_it_is_typed_and_the_disk_is_not",
    "an_expression_nested_deep_ends_nothing",
    "an_outline_is_what_the_file_declares",
    "it_begins_and_ends_as_the_protocol_has_it",
    "messages_come_in_pieces_and_together",
    "of_two_projects_that_name_a_file_the_one_that_can_be_read_has_it",
    "over_a_name_is_what_it_is",
    "two_programs_with_one_file_do_not_take_back_each_others_findings",
    "what_a_project_names_is_the_directorys_once_no_file_of_the_project_is_open",
    "what_a_table_gives_goes_to_the_table",
    "what_is_asked_while_a_check_is_due_is_answered_or_cancelled",
]
PARTS = [
    "lsp::format::tests::a_text_that_would_say_something_else_is_not_written",
    "lsp::programs::tests::a_check_that_stops_is_said_and_is_not_the_end",
    "lsp::programs::tests::a_projects_findings_are_those_of_pw_check",
    "lsp::tests::nothing_is_told_after_it_is_shut_down",
    "lsp::tests::what_a_check_found_in_a_text_that_is_gone_is_not_told",
    "lsp::text::tests::a_column_is_counted_in_utf_16_units",
    "lsp::text::tests::a_files_name_is_the_same_there_and_back",
    "lsp::text::tests::a_line_ends_in_each_way_the_protocol_has",
    "lsp::text::tests::a_place_is_the_byte_it_was_counted_from",
    "lsp::wire::tests::messages_are_told_apart_by_their_lengths",
    "lsp::wire::tests::what_cannot_be_told_apart_is_an_error",
]
# Every program of the guide, and every one the corpus has refused.
AGREES = ["lsp::programs::tests::one_server_says_of_each_program_what_a_first_check_says"]


def of_the_binary(names):
    return {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-cli", "--bin", "pw",
                    "--", *names, "--exact", "--format=pretty"],
        "names": names,
        "sources": [SERVER, PROGRAMS, TEXT, WIRE, FORMAT],
    }


ENDS = ["fmt::tests::a_file_keeps_the_ends_its_lines_have"]

SUITES = {
    "editor": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-cli", "--test", "lsp",
                    "--", "--format=pretty"],
        "names": EDITOR,
        "sources": [CLI / "tests/lsp.rs"],
    },
    "parts": of_the_binary(PARTS),
    "agrees": of_the_binary(AGREES),
    "ends": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-syntax", "--lib", "--",
                    *ENDS, "--exact", "--format=pretty"],
        "names": ENDS,
        "sources": [FMT],
    },
}

MUTANTS = [
    ("a column is counted in bytes", "editor", TEXT,
     "text[start..at].encode_utf16().count()", "text[start..at].len()"),
    ("a column is counted in characters", "parts", TEXT,
     "text[start..at].encode_utf16().count()", "text[start..at].chars().count()"),
    ("a line ends at a newline alone", "parts", TEXT,
     "        if bytes[i] == b'\\n' || (bytes[i] == b'\\r' && !within) {\n",
     "        if bytes[i] == b'\\n' {\n"),
    ("a file's name is written as it is", "editor", TEXT,
     '            b => uri.push_str(&format!("%{b:02X}")),\n',
     "            b => uri.push(b as char),\n"),
    ("a note is in the file of its finding", "editor", PROGRAMS,
     "let file = r.file.as_deref().unwrap_or(path);", "let file = path;"),
    ("the disk is read over what is open", "editor", PROGRAMS,
     "                .find(|open| open.path.as_ref() == Some(&path));\n",
     "                .find(|_| false);\n"),
    ("what a check found in a text that is gone is told", "parts", SERVER,
     "if self.due.is_some() || self.shut_down {", "if self.shut_down {"),
    ("what a check found is told after it is shut down", "parts", SERVER,
     "if self.due.is_some() || self.shut_down {", "if self.due.is_some() {"),
    ("it checks after it is shut down", "parts", SERVER,
     "                self.due = None;\n                for (id, ..) in",
     "                for (id, ..) in"),
    ("findings that are gone are not taken back", "editor", PROGRAMS,
     '            .map(|uri| json!({ "uri": uri, "diagnostics": [] }))\n',
     '            .map(|uri| json!({ "uri": uri, "diagnostics": [] }))\n            .take(0)\n'),
    ("one finding of two programs is told twice", "editor", PROGRAMS,
     "                    if !told.contains(&finding) {\n", "                    if true {\n"),
    ("the rest is checked beside a text that does not parse", "editor", PROGRAMS,
     "files.push((path.clone(), parsed.unwrap_or(text).clone()));",
     "let _ = parsed;\n            files.push((path.clone(), text.clone()));"),
    ("a note in a text that is gone is shown", "editor", PROGRAMS,
     ".filter(|read| read.errors.is_empty())?", "?"),
    ("a changed text is not read again", "agrees", PROGRAMS,
     "is_none_or(|read| read.text != *text)", "is_none()"),
    ("findings are told in the order they were found", "agrees", PROGRAMS,
     "                found.sort_by_key(|d| d.primary_span.start);\n",
     "                found.sort_by_key(|d| std::cmp::Reverse(d.primary_span.start));\n"),
    ("a project file is not looked for", "editor", PROGRAMS,
     "        .find(|dir| dir.join(project::FILE).is_file())\n",
     "        .find(|_| false)\n"),
    ("a file its project does not name is the project's", "editor", PROGRAMS,
     "&& files_of(dir) == Some(true)", "&& files_of(dir).is_none_or(|_| true)"),
    ("a nearest project that cannot be read has all that is under it", "editor", PROGRAMS,
     "&& files_of(dir) == Some(true)", "&& files_of(dir).unwrap_or(true)"),
    ("a project that was never read has nothing", "editor", PROGRAMS,
     "sources.is_empty() && above == Some(dir)", "sources.is_empty() && above != Some(dir)"),
    ("a project beside a file is not asked for it", "editor", PROGRAMS,
     "dirs.find(|dir| files_of(dir) == Some(true))",
     "dirs.find(|dir| dir.as_os_str().is_empty() && files_of(dir) == Some(true))"),
    ("a project is forgotten with the file that led to it", "editor", PROGRAMS,
     "        for dir in above.collect::<Vec<_>>() {\n",
     "        self.projects.clear();\n        for dir in above.collect::<Vec<_>>() {\n"),
    ("a project's files are in another order than the command's", "parts", PROGRAMS,
     "Ok((files.into_iter().collect(), project.schema_lock))",
     "Ok((files.into_iter().rev().collect(), project.schema_lock))"),
    ("a file not saved yet is not of its project", "editor", PROGRAMS,
     ".is_ok_and(|rest| source.is_dir() && ", ".is_ok_and(|rest| path.is_file() && "),
    ("a project's schema lock is not read", "editor", PROGRAMS,
     "                lock = schema_lock;\n", "                lock = schema_lock.filter(|_| false);\n"),
    ("a program that cannot be read says nothing", "editor", PROGRAMS,
     "                    .map(|name| (name, vec![not_checked(why)]))\n",
     "                    .map(|name| (name, vec![not_checked(why)]))\n                    .take(0)\n"),
    ("a check that stops ends the server", "parts", PROGRAMS,
     "match guarded(|| program.check(&inputs)) {",
     "match Ok::<_, String>(program.check(&inputs)) {"),
    ("a file opened after a check stopped is told that it is right", "parts", PROGRAMS,
     "if let Some(why) = &program.stopped {",
     "if let Some(why) = program.stopped.as_ref().filter(|_| ran) {"),
    ("a nested expression ends the process", "editor", MAIN,
     ".stack_size(256 << 20)", ".stack_size(8 << 20)"),
    ("a saved file has nothing read again", "editor", SERVER,
     '"textDocument/didSave" | "workspace/didChangeWatchedFiles" => {}',
     '"workspace/didChangeWatchedFiles" => {}'),
    ("a length is read in one case alone", "parts", WIRE,
     'name.eq_ignore_ascii_case("Content-Length")', 'name == "Content-Length"'),
    ("a message cut short is taken", "parts", WIRE,
     "    match body.len() as u64 == length {\n", "    match true {\n"),
    ("it answers before it is initialized", "editor", SERVER,
     "            _ if !self.initialized => {\n", "            _ if false => {\n"),
    ("it answers after it is shut down", "editor", SERVER,
     "            _ if self.shut_down => return", "            _ if false => return"),
    ("its end is always a good one", "editor", SERVER,
     "                false => ExitCode::FAILURE,\n", "                false => ExitCode::SUCCESS,\n"),
    ("what the compiler wrote is in the outline", "editor", SYMBOLS,
     "if decl.name.is_empty() || is_generated(hir, id) {", "if decl.name.is_empty() {"),
    ("a test is not in the outline", "editor", SYMBOLS,
     '        DeclKind::Test => (FUNCTION, "test"),\n', "        DeclKind::Test => return None,\n"),
    ("what is in a page is beside it", "editor", SYMBOLS,
     ".filter(|(id, _)| !nested.contains(id))", ".filter(|_| !nested.is_empty())"),
    ("a file that does not parse is formatted", "editor", FORMAT,
     "if !pw_syntax::parse_tree(text).ok() {", "if text.is_empty() {"),
    ("a formatted text that says something else is written", "parts", FORMAT,
     "pw_syntax::meaning_kept(text, out)", "pw_syntax::meaning_kept(text, text)"),
    ("a repair in words is a fix", "editor", PROGRAMS,
     "if let Some((span, text)) = repair.replacement {",
     "{\n                            let (span, text) = repair.replacement.unwrap_or_default();"),
    ("a fix is offered wherever one asks", "editor", PROGRAMS,
     '.filter(|fix| touch(&fix.found["range"], &params["range"]))',
     '.filter(|fix| touch(&fix.found["range"], &fix.found["range"]))'),
    ("a fix is offered to who asks for another kind", "editor", PROGRAMS,
     "self.checked(uri).filter(|_| wanted)", "self.checked(uri).filter(|_| wanted || true)"),
    ("what is asked while a check is due is answered at once", "editor", SERVER,
     "_ if (self.due.is_some() || self.checking) && programs::is_of_a_program(method) => {",
     "_ if self.checking && programs::is_of_a_program(method) => {"),
    ("what waits cannot be cancelled", "editor", SERVER,
     '.position(|(id, ..)| *id == params["id"])?', ".position(|(id, ..)| id.is_null())?"),
    ("what waits is not told of the end", "editor", SERVER,
     "for (id, ..) in std::mem::take(&mut self.waiting) {",
     "for (id, ..) in std::mem::take(&mut self.waiting).into_iter().take(0) {"),
    ("a name that is bound is looked for among the declarations", "editor", NAMES,
     "                    Some(binder) => local(binder),\n                    None =>",
     "                    Some(_) | None =>"),
    ("a type is looked for among the functions", "editor", NAMES,
     "        let ty = |path: &str| self.declared(unit, Namespace::Type, path);\n"
     "        self.in_path(unit, &path, span(&name).start, at, ty)",
     "        let ty = |path: &str| self.declared(unit, Namespace::Term, path);\n"
     "        self.in_path(unit, &path, span(&name).start, at, ty)"),
    ("a test's sentence is a name", "editor", NAMES,
     "(decl.kind != DeclKind::Test).then_some(", "(!decl.name.is_empty()).then_some("),
    ("a field given alone is only the type's", "editor", NAMES,
     "if body.expr_span(value).start == at.start\n", "if body.expr_span(value).start != at.start\n"),
    ("a declaration is in the file that names it", "editor", NAMES,
     "(def.unit, self.decl(def).2.name_span.clone())",
     "(found.unit, self.decl(def).2.name_span.clone())"),
    ("the expression around a name is the one it is of", "editor", NAMES,
     "body.exprs().find_map(|(e, expr, span)| {",
     "body.exprs().collect::<Vec<_>>().into_iter().rev().find_map(|(e, expr, span)| {\n"
     "            let span = &(span.start..if covers(span, at) { at.end } else { span.end });"),
    ("what is written for a table is no table's", "editor", NAMES,
     "        match table.or(upload) {", "        match upload {"),
    ("a declaration is told without its effects", "editor", NAMES,
     "inference.effective_effects(def.unit, hir, id);", "Vec::<String>::new();"),
    ("a query that is read is not a name", "editor", NAMES,
     'let before = text.get(span.start + keyword.len()..path.start)?;',
     'let before = text.get(span.start..path.start)?;'),
    ("a generic field is told as it is declared", "editor", NAMES,
     "read.filter(|_| !decl.type_params.is_empty())", "read.filter(|_| false)"),
    ("names are not read again", "editor", PROGRAMS,
     "        self.sigs = OnceCell::new();\n", ""),
    ("a place that has moved is told", "editor", PROGRAMS,
     "(text.get(span.clone())? == &unit.src[span.clone()])",
     "text.get(span.clone()).is_some()"),
    ("a name is told of a text that is not shown", "editor", PROGRAMS,
     "(read.errors.is_empty() && read.text == open.text)", "(!read.text.is_empty())"),
    ("Markdown is told to an editor that reads none", "editor", PROGRAMS,
     "let contents = match self.markdown {", "let contents = match !self.markdown {"),
    ("a place is counted in characters", "parts", TEXT,
     "left.saturating_sub(c.len_utf16() as u64)", "left.saturating_sub(1)"),
    ("a project that cannot be read names nothing", "editor", PROGRAMS,
     "sources.iter().any(named) || never(", "never("),
    ("a project that cannot be read comes before one that can", "editor", PROGRAMS,
     "dirs.find(|dir| files_of(dir) == Some(true))",
     "dirs.find(|dir| files_of(dir) != Some(false))"),
    ("what a project last named is forgotten", "editor", PROGRAMS,
     "if let Ok(project) = project::Project::of(dir) {",
     "{\n                let project = project::Project::of(dir).ok().flatten();"),
    ("a directory tells of a project's file", "editor", PROGRAMS,
     "matches!(own, Which::Project(_))", "matches!(own, Which::Alone(_))"),
    ("what a project names is passed by when none of it is open", "editor", PROGRAMS,
     "                    && open.contains_key(&own)\n", ""),
    ("what was asked before an edit is answered after it", "editor", SERVER,
     '.partition(|(_, _, asked)| asked["textDocument"]["uri"] == uri);',
     ".partition(|(id, ..)| id.is_null());"),
    ("an edit ends what was asked of another file", "editor", SERVER,
     '.partition(|(_, _, asked)| asked["textDocument"]["uri"] == uri);',
     ".partition(|(id, ..)| !id.is_null());"),
    ("a name that `use` binds is not one there", "editor", NAMES,
     ".or_else(said)", ""),
    ("what `use` binds is the statement", "editor", NAMES,
     "named(text, &(start..body.expr_span(e).end), modifiers.first()?)",
     "modifiers.first().map(|_| start..body.expr_span(e).end)"),
    ("a file is formatted into two line ends", "editor", FMT,
     "    if windows == 0 {\n", "    if windows < usize::MAX {\n"),
    ("a file with both line ends gets the longer", "ends", FMT,
     "None if windows * 2 > src.matches('\\n').count() => {", "None if windows > 0 => {"),
    ("a string's line ends are the file's", "ends", FMT,
     "strings(&token).then(|| written.next()).flatten();",
     "strings(&token).then(|| written.next()).flatten().filter(|_| false);"),
    ("a string that changes its line ends says the same", "ends", FMT,
     "(w.kind() != K::Str && ends(w) == ends(n))", "ends(w) == ends(n)"),
]


# How long one run of the tests may take. Past it the run is invalid.
TIMEOUT = 1200


def run_tests(name):
    suite = SUITES[name]
    try:
        child = producer_process.run(suite["command"], cwd=ROOT, timeout=TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"INVALID test producer: {type(error).__name__}", flush=True)
        return None
    print(child.stdout, flush=True)
    return cargo_assertion_results.validate(child.returncode, child.stdout, root=ROOT,
                                            sources=suite["sources"], expected=suite["names"])


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "what an editor is told (ADR-0459)",
              "commands": {name: suite["command"] for name, suite in SUITES.items()},
              "producer_sha256": digest(Path(__file__)),
              "sources": before, "baseline": {}, "controls": [], "restored": False,
              "valid": False}
    try:
        for name, suite in SUITES.items():
            baseline = run_tests(name)
            report["baseline"][name] = baseline._asdict() if baseline else None
            if (not baseline or not baseline.valid or baseline.failed
                    or baseline.passed != len(suite["names"])):
                print(f"the {name} suite's baseline:")
                print("FAIL: the unmutated baseline is not green; no control can mean anything")
                mutation_baseline.explain()
                return 1
        for name, suite, path, anchor, replacement in MUTANTS:
            original = path.read_text()
            if original.count(anchor) != 1 or anchor == replacement:
                print(f"INVALID anchor: {name}")
                report["error"] = f"anchor: {name}"
                return 1
            with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
                result = run_tests(suite)
            restored = digest(path) == before[str(path.relative_to(ROOT))]
            killed = bool(restored and result and result.valid and result.failed > 0)
            report["controls"].append({"name": name, "killed": killed, "restored": restored,
                                       "native": result._asdict() if result else None})
            print(f"{name}: {'KILLED' if killed else 'INVALID OR SURVIVED'}"
                  + (f" ({result.failed} of {result.passed + result.failed} tests fail)"
                     if killed else ""), flush=True)
            if not killed:
                return 1
        report["valid"] = True
    finally:
        report["restored"] = all(digest(path) == before[str(path.relative_to(ROOT))]
                                 for path in files)
        report["valid"] = report["valid"] and report["restored"]
        if args.report:
            args.report.write_text(json.dumps(report, indent=2) + "\n")
        killed = sum(control["killed"] for control in report["controls"])
        print(f"{killed} of {len(MUTANTS)} mutants killed; valid={report['valid']}, "
              f"restored={report['restored']}", flush=True)
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    sys.exit(main())
