#!/usr/bin/env python3
"""ADR-0456: the feed over tables it declares, and what it asked of the platform.

Each control undoes one rule: a deployment's first rows go in, and a file or a
program that cannot hold them is refused; a record literal is held to the type it
names, by its name or by a path; and the feed's own, that its newest comes first,
that a post is its author's to delete and takes what answers it out of sight, that
a like is told of once, that a thread stays one that can be shown, and that a
message is between two, and none hides another's.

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
import os
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server"
FIRST = SERVER / "src/first_rows.rs"
BACKEND = ROOT / "compiler/pw-core/src/backend/lower.rs"
LOWER = ROOT / "compiler/pw-core/src/lower.rs"
NAMED = ROOT / "compiler/pw-core/src/names.rs"
APP = ROOT / "examples/feed-tables/app.pw"
FEED = ROOT / "examples/feed-tables/Feed.pw"

HOST = [
    "tests::feed_tables::a_deleted_post_takes_its_answers_out_of_sight",
    "tests::feed_tables::a_deleted_posts_likes_take_no_ones_place",
    "tests::feed_tables::a_mark_reads_what_came_before_it_and_no_more",
    "tests::feed_tables::a_mark_takes_no_number",
    "tests::feed_tables::a_message_is_between_two",
    "tests::feed_tables::a_person_likes_a_post_once",
    "tests::feed_tables::a_post_has_one_address",
    "tests::feed_tables::a_thread_that_is_full_is_still_read",
    "tests::feed_tables::an_attached_image_wants_words",
    "tests::feed_tables::an_unfollow_takes_its_notification_back",
    "tests::feed_tables::posts_are_listed_newest_first",
    "tests::feed_tables::who_writes_much_hides_no_one",
    "tests::first_rows::a_file_that_says_nothing_or_too_much_is_refused",
    "tests::first_rows::a_host_that_starts_again_puts_none_back",
    "tests::first_rows::a_program_with_no_tables_refuses_them",
    "tests::first_rows::a_store_starts_with_them",
    "tests::first_rows::one_that_is_refused_refuses_them_all",
]
RECORDS = [
    "a_clause_whose_block_is_empty_names_no_type",
    "a_name_no_type_has_is_refused",
    "it_is_compiled",
    "its_fields_are_held_to_its_type",
    "its_value_has_its_type",
]
SUITES = {
    "host": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin",
                    "pw-dev-server", "--", *HOST, "--exact", "--test-threads=4",
                    "--format=pretty"],
        "names": HOST,
        "sources": [SERVER / "src/tests/feed_tables.rs", SERVER / "src/tests/first_rows.rs",
                    SERVER / "src/tests/tables.rs", SERVER / "src/tests/uploads.rs"],
    },
    "records": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-core", "--test",
                    "qualified_records", "--", "--test-threads=4", "--format=pretty"],
        "names": RECORDS,
        "sources": [ROOT / "compiler/pw-core/tests/qualified_records.rs"],
    },
    "maps": {
        "command": ["cargo", "test", "--quiet", "--locked", "-p", "pw-conformance", "--test",
                    "maps", "--", "a_helper_is_given_a_map_or_a_set", "--exact", "--format=pretty"],
        "names": ["a_helper_is_given_a_map_or_a_set"],
        "sources": [ROOT / "compiler/pw-conformance/tests/maps.rs"],
    },
}

MUTANTS = [
    ("the first rows are not put in", "host", FIRST,
     "seed(&self.inserts(tables)?)", "seed(&self.inserts(tables).map(|_| Vec::new())?)"),
    ("a file that holds no row is taken", "host", FIRST,
     "        if rows.is_empty() {\n", "        if false {\n"),
    ("what a first row does not mean is passed over", "host", FIRST,
     "#[serde(deny_unknown_fields)]\n", ""),
    ("a program with no tables is passed over", "host", FIRST,
     "    if layer.is_none() && first.is_some() {\n", "    if false {\n"),
    ("a path to a type is dropped", "records", LOWER,
     "                    .find(|c| matches!(c.kind(), K::NameExpr | K::FieldExpr))\n",
     "                    .find(|c| matches!(c.kind(), K::NameExpr))\n"),
    ("a record of a type nothing declares passes", "records", NAMED,
     "                    self.built(name, self.body.expr_span(id));\n",
     "                    let _ = (name, Self::built);\n"),
    ("a clause whose block is empty names a type", "records", NAMED,
     "        if !name.contains('.') && !name.starts_with(char::is_uppercase) {\n",
     "        if name.is_empty() {\n"),
    ("a refused first row says whose it met", "host", SERVER / "src/tables.rs",
     "Error::Conflict { table, .. } => {\n                    format!(\"`{table}` has a row by one's key already\")\n",
     "Error::Conflict { existing, .. } => {\n                    format!(\"a row by one's key already: {existing}\")\n"),
    ("the oldest comes first", "host", APP,
     "items(Posts.last_by_first(true, limit), ",
     "items(List.reverse(Posts.last_by_first(true, limit)), "),
    ("a post is anyone's to delete", "host", APP,
     "    owner(post) == capability.id_of(current_user())\n",
     "    owner(post) == owner(post)\n"),
    ("a helper is given no map", "maps", BACKEND,
     "            (Builtin::Map, Type::Map(k, v)) => {\n                args.len() == 2\n",
     "            (Builtin::Map, Type::Map(k, v)) => {\n                args.len() == 3\n"),
    ("a helper is given no set", "maps", BACKEND,
     "            (Builtin::Set, Type::Set(t)) => {\n                args.first().is_some_and(|a| instantiate(sigs, a, t, subst))\n",
     "            (Builtin::Set, Type::Set(t)) => {\n                args.get(1).is_some_and(|a| instantiate(sigs, a, t, subst))\n"),
    ("what answers a deleted post is shown", "host", APP,
     "            if Feed.stands_in(rows, row) {\n", "            if row.id == row.id {\n"),
    ("what answers a deleted post is liked", "host", APP,
     "        Some(row) => if Feed.stands(row) {\n            Feed.liked(row)\n",
     "        Some(row) => if row.id == row.id {\n            Feed.liked(row)\n"),
    ("what answers a deleted post is answered", "host", FEED,
     "        None => Gone,\n", "        None => Open,\n"),
    ("what is in a thread that is gone is told of", "host", FEED,
     "List.filter(all, n => n.stands)", "List.filter(all, n => n.at == n.at)"),
    ("a thread takes any number", "host", FEED,
     "List.length(thread) >= 500", "List.length(thread) >= 5000"),
    ("a thread takes any depth", "host", FEED, "depth >= 60", "depth >= 6000"),
    ("a post has more addresses than one", "host", FEED,
     " & List.all(List.take(digits, 1), (d) => d > 48)", ""),
    ("reading marks nothing", "host", FEED,
     "    if seen > read_to(current_user(), with) {\n", "    if seen < 0 {\n"),
    ("whom a reader only heard from is not listed", "host", FEED,
     "b => last_in(wrote, b.other) < b.at", "b => b.at < 0"),
    ("what is gone hides what is there", "host", FEED,
     "Posts.last_likes_by_author(me, 300)", "Posts.last_likes_by_author(me, 20)"),
    ("an attached image is left behind", "host", APP,
     "    if List.length(PostImage.attached(current_session())) == 0 {\n        Ok(answered(Feed.written(text.value, None, None, \"\")))\n    } else {\n        Err(Undescribed)\n",
     "    if List.length(PostImage.attached(current_session())) < 9 {\n        Ok(answered(Feed.written(text.value, None, None, \"\")))\n    } else {\n        Err(Undescribed)\n"),
    ("a like is told of again", "host", FEED,
     "    match Likes.get(me, post.id) {\n", "    match Likes.get(me, 0) {\n"),
    ("a message goes to whom it may not", "host", APP,
     "    Feed.may_message(current_user(), to)\n", "    to == to\n"),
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
    if not os.environ.get("PW_TABLES_DATABASE_URL"):
        print("REFUSED: PW_TABLES_DATABASE_URL names no database, and the tests ask it")
        return 1
    files = sorted({path for _, _, path, _, _ in MUTANTS}
                   | {path for suite in SUITES.values() for path in suite["sources"]})
    before = {str(path.relative_to(ROOT)): digest(path) for path in files}
    report = {"scope": "the feed over tables it declares (ADR-0456)",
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
