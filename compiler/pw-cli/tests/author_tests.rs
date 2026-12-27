//! **`pw test` runs the tests an app's author wrote** (ADR-0465), and tells of
//! each as what it is. Only a test that ran to its end, reached an `expect`
//! and missed none is a pass, and only a run of at least one test, all of them
//! passes, ends with 0.
//!
//! The binary is run as an author runs it, and it starts the real host of
//! tests: `pw-test`, which another package builds, is built here first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const PW: &str = env!("CARGO_BIN_EXE_pw");

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository")
}

/// The host of tests, beside this `pw` and made of the sources as they are: an
/// older one left there would answer for them. Built once a run.
fn runner() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let beside = Path::new(PW).parent().expect("a directory");
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "--quiet", "--locked", "-p", "pw-test"])
            .current_dir(repository());
        if beside.file_name().is_some_and(|n| n == "release") {
            cargo.arg("--release");
        }
        let built = cargo.output().expect("cargo runs");
        assert!(
            built.status.success(),
            "pw-test builds:\n{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let runner = beside.join(format!("pw-test{}", std::env::consts::EXE_SUFFIX));
        assert!(runner.is_file(), "{} is there", runner.display());
        runner
    })
}

/// An app of its own directory, gone when the test ends.
struct App(PathBuf);

impl App {
    fn new(name: &str, files: &[(&str, &str)]) -> App {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("author-tests-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the app's directory");
        for (file, source) in files {
            std::fs::write(dir.join(file), source).expect("a source");
        }
        App(dir)
    }

    /// `pw` in the app's directory: how it ended, and what it printed.
    fn pw(&self, args: &[&str]) -> (Option<i32>, String, String) {
        self.by(Path::new(PW), args)
    }

    fn by(&self, pw: &Path, args: &[&str]) -> (Option<i32>, String, String) {
        let out = Command::new(pw)
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("pw runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    }

    /// `pw test --plain .`, with `more` after it.
    fn tested(&self, more: &[&str]) -> (Option<i32>, String, String) {
        runner();
        let mut args = vec!["test", "--plain", "."];
        args.extend(more);
        self.pw(&args)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The functions the tests below are of. Fourteen lines, so that a test's
/// first line is the file's sixteenth.
const SHAPES: &str = "module shapes

import List

type Shape = Box(Int, Int) | Dot

type Card = Card { title: String, shape: Shape }

fn area(shape: Shape) -> Int !{} {
    match shape {
        Box(w, h) => w * h,
        Dot => 0,
    }
}
";

fn shapes(name: &str, tests: &str) -> App {
    assert_eq!(SHAPES.lines().count(), 14);
    App::new(name, &[("shapes.pw", &format!("{SHAPES}\n{tests}"))])
}

const PASSES: &str = "test \"a dot has no area\" {
    expect area(Dot) == 0
    expect area(Box(2, 3)) != 0
    expect area(Box(2, 3)) >= 6
    expect area(Dot) == 0 & area(Box(1, 1)) == 1
}
";

#[test]
fn a_run_whose_tests_all_pass_ends_with_0_and_says_how_many() {
    let app = shapes("passes", PASSES);
    let (code, out, err) = app.tested(&[]);
    assert_eq!(
        out, "shapes.pw\n  ok      a dot has no area\n\n1 test passed\n",
        "{err}"
    );
    assert_eq!(code, Some(0));
}

#[test]
fn a_test_that_fails_says_where_what_came_and_what_should_have() {
    let app = shapes(
        "fails",
        "test \"a card\" {
    expect Card { title: \"hi\", shape: Box(2, 3) } == Card { title: \"hi \", shape: Dot }
    expect area(Dot) == 0
    expect area(Dot) > 1
    expect area(Dot) != 0
    expect area(Dot) == 0 & area(Dot) == 2
}
",
    );
    let (code, out, err) = app.tested(&[]);
    assert_eq!(
        out,
        "shapes.pw
  FAILED  a card
            shapes.pw:17  expect Card { title: \"hi\", shape: Box(2, 3) } == Card { title: \"hi \", shape: Dot }
              came      Card { title: \"hi\", shape: Box(2, 3) }
              expected  Card { title: \"hi \", shape: Dot }
            shapes.pw:19  expect area(Dot) > 1
              came      0
              expected  > 1
            shapes.pw:20  expect area(Dot) != 0
              came      0
              expected  anything but 0
            shapes.pw:21  expect area(Dot) == 0 & area(Dot) == 2
              came      false

1 of 1 test did not pass
",
        "{err}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn one_expect_missed_in_a_loop_is_told_once_with_how_often() {
    let app = shapes(
        "loops",
        "test \"each is small\" {
    for n in List.range(1, 4) {
        expect n < 2
    }
}
",
    );
    let (code, out, _) = app.tested(&[]);
    assert_eq!(
        out,
        "shapes.pw
  FAILED  each is small
            shapes.pw:18  expect n < 2
              came      2
              expected  < 2
              2 of the 3 times it was reached; the first is shown

1 of 1 test did not pass
"
    );
    assert_eq!(code, Some(1));
}

/// A program that stops, and one that never ends, are neither passes nor
/// missed `expect`s: what they had passed before is said, and that they
/// stopped. A test after one that stopped is run.
#[test]
fn a_test_that_stops_or_never_ends_is_told_as_stopped() {
    let app = shapes(
        "stops",
        "fn waits(n: Int) -> Int !{} {
    if n < 2 { n } else { waits(n - 1) + waits(n - 2) }
}

test \"it divides by nothing\" {
    expect area(Dot) == 0
    expect 10 / area(Dot) == 1
}

test \"it never ends\" {
    expect waits(60) == 1
}

test \"it misses, then stops\" {
    expect area(Dot) == 1
    expect 10 / area(Dot) == 1
}

test \"the one after is run\" {
    expect area(Dot) == 0
}
",
    );
    let (code, out, _) = app.tested(&[]);
    assert_eq!(
        out,
        "shapes.pw
  STOPPED it divides by nothing
            shapes.pw:20  the program stopped: division by zero
              it had passed line 21's `expect`
  STOPPED it never ends
            shapes.pw:25  it did not end within what an app's host lets one call do; does a loop or a recursion never finish?
              it had reached no `expect`
  STOPPED it misses, then stops
            shapes.pw:30  expect area(Dot) == 1
              came      0
              expected  1
            shapes.pw:29  the program stopped: division by zero
              it had reached line 30's `expect`
  ok      the one after is run

3 of 4 tests did not pass
"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn a_test_that_reaches_no_expect_checked_nothing() {
    let app = shapes(
        "nothing",
        "test \"over nothing\" {
    for n in List.range(1, 1) {
        expect n == 1
    }
}
",
    );
    let (code, out, _) = app.tested(&[]);
    assert_eq!(
        out,
        "shapes.pw
  NOTHING over nothing
            shapes.pw:16  it ran to its end and reached no `expect`, so it checked nothing

1 of 1 test did not pass
"
    );
    assert_eq!(code, Some(1));
}

/// A side that takes its type from the other is written on the right, as the
/// language's own `==` has it. On the left it is not run, and the run says
/// what to write.
#[test]
fn a_side_with_no_type_of_its_own_is_written_on_the_right() {
    let functions = "fn found(n: Int) -> Option<Int> !{} {
    if n > 0 { Some(n) } else { None }
}

fn to(n: Int) -> List<Int> !{} {
    List.range(0, n)
}
";
    let sides = [
        ("no number", "None", "found(0)"),
        ("an empty list", "[]", "to(0)"),
    ];
    for (name, untyped, typed) in sides {
        let app = shapes(
            "sides",
            &format!(
                "{functions}
test \"{name} on the right\" {{
    expect {typed} == {untyped}
}}

test \"{name} on the left\" {{
    expect {untyped} == {typed}
}}
"
            ),
        );
        let (code, out, _) = app.tested(&[]);
        assert_eq!(
            out,
            format!(
                "shapes.pw
  ok      {name} on the right
  NOT RUN {name} on the left
            shapes.pw:29  what is on the left of `==` is read first, and this one takes its type from the other side: write it on the right, beside a value whose type is known

1 of 2 tests did not pass
"
            )
        );
        assert_eq!(code, Some(1));
    }
}

/// What a test is not given yet: a table, the signed-in user and a query. Each
/// is refused by its name, never answered by nothing.
#[test]
fn a_test_that_reaches_what_it_is_not_given_is_not_run() {
    let guestbook = repository().join("examples/guestbook");
    let app = App::new("not-given", &[]);
    for file in ["Books.pw", "Entries.pw", "book.pw", "pages.pw"] {
        std::fs::copy(guestbook.join(file), app.0.join(file)).expect("the guestbook");
    }
    let book = app.0.join("book.pw");
    let source = std::fs::read_to_string(&book).expect("book.pw");
    let tests = "
test \"a refusal says why\" {
    expect refused(NotYours) == \"Only its author removes an entry.\"
}

test \"a table\" {
    expect List.length(Entries.all()) == 0
}

test \"the reader\" {
    expect viewer(account_of(current_user())).signed_in
}

test \"a query\" {
    let lines = query Latest(current_user(), 10)
    expect lines == []
}
";
    std::fs::write(&book, format!("{source}{tests}")).expect("book.pw");
    let (code, out, err) = app.tested(&[]);
    assert!(out.contains("  ok      a refusal says why\n"), "{out}{err}");
    for (name, why) in [
        (
            "a table",
            "it reaches `pw:tables/entries#all`, which a test is not given",
        ),
        (
            "the reader",
            "it reaches `pw:host/principal#account`, which a test is not given",
        ),
        ("a query", "it reads a query, which a test does not run yet"),
    ] {
        let told = out
            .split(&format!("  NOT RUN {name}\n"))
            .nth(1)
            .unwrap_or_else(|| panic!("`{name}` is not run:\n{out}"));
        assert!(
            told.lines().next().unwrap_or("").contains(why),
            "{name}:\n{out}"
        );
    }
    assert!(out.ends_with("\n3 of 4 tests did not pass\n"), "{out}");
    assert_eq!(code, Some(1));
}

/// **A run that checked nothing is no success**: an app with no tests, and
/// words no test's name has.
#[test]
fn a_run_of_no_test_ends_with_2() {
    let none = shapes("none", "");
    let (code, out, _) = none.tested(&[]);
    assert!(
        out.starts_with("no tests: these files declare none, so nothing was checked\n"),
        "{out}"
    );
    assert_eq!(code, Some(2));

    let app = shapes(
        "only",
        &format!("{PASSES}\ntest \"a box\" {{\n    expect area(Box(1, 1)) == 2\n}}\n"),
    );
    let (code, out, _) = app.tested(&["--only", "a circle"]);
    assert_eq!(
        out,
        "no test's name has \"a circle\" in it, of 2 tests, so nothing was checked\n"
    );
    assert_eq!(code, Some(2));

    // The words of one: the other, which fails, is said to be left.
    let (code, out, _) = app.tested(&["--only", "dot"]);
    assert_eq!(
        out,
        "shapes.pw\n  ok      a dot has no area\n\n1 test passed (1 test not picked by --only)\n"
    );
    assert_eq!(code, Some(0));
    let (code, _, _) = app.tested(&["--only", "box"]);
    assert_eq!(code, Some(1));
}

#[test]
fn a_command_line_it_cannot_follow_runs_nothing() {
    let app = shapes("asked", PASSES);
    for (args, why) in [
        (&["test"][..], "give the app's sources"),
        (&["test", "--onyl", "dot", "."][..], "no option `--onyl`"),
        (
            &["test", ".", "--only"][..],
            "--only needs words of a test's name",
        ),
        (&["test", "nowhere"][..], "nowhere"),
    ] {
        let (code, out, err) = app.pw(args);
        assert_eq!(code, Some(2), "{args:?}: {out}{err}");
        assert!(err.contains(why), "{args:?}: {err}");
        assert_eq!(out, "", "{args:?}");
    }
}

/// A test of a program the compiler refuses would be of some other program.
#[test]
fn a_program_the_compiler_refuses_has_no_test_run() {
    let wrong = "fn wrong() -> Int !{} {\n    \"one\"\n}\n";
    let unread = "fn unread( -> Int !{} { 1 }\n";
    for (name, more) in [("checked", wrong), ("parsed", unread)] {
        let app = shapes(name, &format!("{PASSES}\n{more}"));
        let (code, out, err) = app.tested(&[]);
        assert!(out.contains("error: [PW"), "{name}: {out}{err}");
        assert!(
            out.ends_with("pw test: the program is refused, so no test ran\n"),
            "{name}: {out}"
        );
        assert!(!out.contains("  ok  "), "{name}: {out}");
        assert_eq!(code, Some(1), "{name}");
    }
}

/// Every file under `dir`, by its path there.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in std::fs::read_dir(&at).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                left.push(path);
            } else {
                let name = path.strip_prefix(dir).expect("under it").to_path_buf();
                out.insert(name, std::fs::read(&path).expect("a file"));
            }
        }
    }
    out
}

/// **A build has nothing of a test**: the guestbook with tests and without
/// builds to the same files, byte for byte.
#[test]
fn a_build_is_the_same_with_tests_and_without() {
    let guestbook = repository().join("examples/guestbook");
    let packages: Vec<String> = ["packages/pw-std", "packages/pw-platform-web"]
        .iter()
        .flat_map(|d| std::fs::read_dir(repository().join(d)).expect("the packages"))
        .map(|e| e.expect("an entry").path().display().to_string())
        .filter(|p| p.ends_with(".pw"))
        .collect();
    let sources = ["Books.pw", "Entries.pw", "book.pw", "pages.pw"];
    let app = App::new("built", &[]);
    let built = |out: &str| {
        let mut args = vec!["build", "--out", out];
        args.extend(packages.iter().map(String::as_str));
        args.extend(sources);
        let (code, said, err) = app.pw(&args);
        assert_eq!(code, Some(0), "{said}{err}");
        files(&app.0.join(out))
    };
    for file in sources {
        std::fs::copy(guestbook.join(file), app.0.join(file)).expect("the guestbook");
    }
    let without = built("without");
    assert!(!without.is_empty());
    let entries = app.0.join("Entries.pw");
    let source = std::fs::read_to_string(&entries).expect("Entries.pw");
    std::fs::write(
        &entries,
        format!("{source}\ntest \"words are trimmed\" {{\n    expect words(\"  hi \") == Some(Words(\"hi\"))\n}}\n"),
    )
    .expect("Entries.pw");
    let with = built("with");
    assert_eq!(
        without.keys().collect::<Vec<_>>(),
        with.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in &without {
        assert!(bytes == &with[name], "{} differs", name.display());
    }
}

/// `pw` in a directory of its own, so that what is beside it is the test's to
/// say: the file itself where a link to it can be made.
fn alone(app: &App) -> PathBuf {
    let dir = app.0.join("bin");
    std::fs::create_dir_all(&dir).expect("a directory");
    let pw = dir.join(format!("pw{}", std::env::consts::EXE_SUFFIX));
    std::fs::hard_link(PW, &pw)
        .or_else(|_| std::fs::copy(PW, &pw).map(|_| ()))
        .expect("pw, alone");
    pw
}

#[test]
fn without_its_runner_no_test_ran_and_none_passed() {
    let app = shapes("alone", PASSES);
    let pw = alone(&app);
    let (code, out, err) = app.by(&pw, &["test", "shapes.pw"]);
    assert_eq!(out, "");
    assert!(err.contains("no test ran: `pw-test`"), "{err}");
    assert_eq!(code, Some(2));
}

/// A runner that ends as none does, or is killed, did not run the tests to
/// their end: that is no pass, whatever it printed before.
#[cfg(unix)]
#[test]
fn a_runner_that_does_not_finish_is_no_pass() {
    let app = shapes("unfinished", PASSES);
    let pw = alone(&app);
    let runner = app.0.join("bin/pw-test");
    for (script, said) in [
        ("exit 101", "it exited 101"),
        ("kill -9 $$", "it was killed"),
    ] {
        // Written by a process of its own: one this process wrote could be
        // held open, and so not run, by another test's child.
        let source = format!("#!/bin/sh\necho '1 test passed'\n{script}\n");
        let made = Command::new("sh")
            .args([
                "-c",
                "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
                "sh",
            ])
            .arg(&source)
            .arg(&runner)
            .status()
            .expect("sh runs");
        assert!(made.success());
        let (code, _, err) = app.by(&pw, &["test", "shapes.pw"]);
        assert!(err.contains(said), "{script}: {err}");
        assert_eq!(code, Some(1), "{script}");
    }
}

/// What a run writes is a directory of its own, gone when it ends.
#[test]
fn a_run_leaves_nothing_behind() {
    runner();
    let app = shapes("tidy", PASSES);
    let temporary = app.0.join("tmp");
    std::fs::create_dir_all(&temporary).expect("a directory");
    let status = Command::new(PW)
        .args(["test", "shapes.pw"])
        .current_dir(&app.0)
        .env("TMPDIR", &temporary)
        .env("TMP", &temporary)
        .env("TEMP", &temporary)
        .output()
        .expect("pw runs")
        .status;
    assert_eq!(status.code(), Some(0));
    assert_eq!(files(&temporary).len(), 0);
    assert_eq!(std::fs::read_dir(&temporary).expect("it").count(), 0);
}

/// **The example with tests is an app**: its tests pass, it is as `pw fmt`
/// writes it, and it checks clean.
#[test]
fn the_example_with_tests_passes_them() {
    runner();
    let example = App(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("author-tests-no-app"));
    std::fs::create_dir_all(&example.0).expect("a directory");
    let dir = repository().join("examples/tested");
    let path = dir.display().to_string();
    let (code, out, err) = example.pw(&["test", "--plain", &path]);
    assert!(out.ends_with("\n4 tests passed\n"), "{out}{err}");
    assert_eq!(code, Some(0));
    let guests = dir.join("guests.pw").display().to_string();
    let pages = dir.join("pages.pw").display().to_string();
    let (code, out, err) = example.pw(&["fmt", "--check", &guests, &pages]);
    assert_eq!(code, Some(0), "{out}{err}");
}

/// **What the guide says a run prints is what it prints** (ADR-0343): the
/// tour's section on tests has one program and, after it, one run of it.
#[test]
fn the_guide_shows_what_a_run_prints() {
    let page = std::fs::read_to_string(repository().join("docs/guide/tour.md")).expect("the tour");
    let section = page
        .split("\n## Tests\n")
        .nth(1)
        .expect("the tour has a section on tests");
    let section = section.split("\n## ").next().expect("a section");
    let block = |fence: &str| {
        section
            .split(&format!("\n```{fence}\n"))
            .nth(1)
            .and_then(|rest| rest.split("\n```").next())
            .unwrap_or_else(|| panic!("the section has a ```{fence} block"))
    };
    // Run as the page says to.
    assert!(block("sh").starts_with("pw test shop\n"));
    runner();
    let app = App::new("guide", &[]);
    std::fs::create_dir(app.0.join("shop")).expect("a directory");
    std::fs::write(app.0.join("shop/prices.pw"), format!("{}\n", block("pw"))).expect("a source");
    let (code, out, err) = app.pw(&["test", "--plain", "shop"]);
    assert_eq!(out.trim_end(), block("text"), "{err}");
    assert_eq!(code, Some(1), "the run it shows has a test that fails");
}
