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
            "it performs `database.read<Entries>`: `Entries.all` performs it. A test has no table",
        ),
        (
            "the reader",
            "it performs `session.read`: `account_of` performs it. A test has no table",
        ),
        (
            "a query",
            "it reads the query `Latest`, and a test runs none yet",
        ),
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

/// **A function of the platform's with a body that stands for nothing**
/// answered a test as if it were real: `clock.now()` was 0, and a line of the
/// log went nowhere. A test that performs an effect is not run, and says
/// which, and by what.
#[test]
fn a_test_that_performs_an_effect_is_not_run() {
    let app = App::new(
        "effects",
        &[(
            "e.pw",
            "module e

import List
import clock
import log

fn stamp() -> String !{ clock.read } {
    \"{clock.now()}\"
}

test \"the clock\" {
    expect clock.now() == 0
}

test \"through a function\" {
    expect 1 == 1
    expect stamp() == \"0\"
}

test \"through a function value\" {
    expect List.map([1], n => n + clock.now()) == [1]
}

test \"the log\" {
    log.public(\"hello\")
    expect 1 == 1
}

test \"none of them\" {
    expect 1 == 1
}
",
        )],
    );
    let (code, out, err) = app.tested(&[]);
    let none = "A test has no table, no signed-in user, no clock and no log: give a function \
                the value it needs, and test that";
    assert_eq!(
        out,
        format!(
            "e.pw
  NOT RUN the clock
            e.pw:12  it performs `clock.read`: `clock.now` performs it. {none}
  NOT RUN through a function
            e.pw:17  it performs `clock.read`: `stamp` performs it. {none}
  NOT RUN through a function value
            e.pw:21  it performs `clock.read`: the callback passed to `List.map` calls `clock.now`. {none}
  NOT RUN the log
            e.pw:25  it performs `log<Public>`: `log.public` performs it. {none}
  ok      none of them

4 of 5 tests did not pass
"
        ),
        "{err}"
    );
    assert_eq!(code, Some(1));
}

/// A query run as a function skips what a host asks before it runs one, and
/// what it answers with is not what a page would be. So one is not run,
/// however it is reached, and nor is a resource, a subscription, or a
/// predicate, which the host answers.
#[test]
fn what_a_host_runs_is_not_run_however_it_is_reached() {
    let app = App::new(
        "queries",
        &[(
            "q.pw",
            "module q

import List

predicate Allowed
    says \"You may not.\"

public query Twice(n: Int) -> Int
    freshness 1.seconds
    cache shared
    key n
    concurrency   one_per_key
    on_key_change cancel
    timeout       2.seconds
{
    n * 2
}

fn four_times(n: Int) -> Int !{} {
    Twice(n) * 2
}

resource Rate(n: Int) -> Int
    freshness 1.seconds
    cache shared
    key n
    concurrency   one_per_key
    on_key_change cancel
    timeout       2.seconds
{
    n * 2
}

subscription Ticks(n: Int) -> Int
    freshness 1.seconds
    cache shared
    key n
{
    n * 2
}

test \"as a page reads one\" {
    expect query Twice(2) == 4
}

test \"called\" {
    expect 1 == 1
    expect Twice(2) == 4
}

test \"through a function\" {
    expect four_times(2) == 8
}

test \"a predicate\" {
    expect Allowed
}

test \"a resource\" {
    expect Rate(2) == 4
}

test \"a subscription\" {
    expect Ticks(2) == 4
}
",
        )],
    );
    let (code, out, err) = app.tested(&[]);
    let none = "and a test runs none yet: move what it computes into a function, and test that";
    assert_eq!(
        out,
        format!(
            "q.pw
  NOT RUN as a page reads one
            q.pw:43  it reads the query `Twice`, {none}
  NOT RUN called
            q.pw:48  it reads the query `Twice`, {none}
  NOT RUN through a function
            q.pw:52  it reads the query `Twice` through `four_times`, {none}
  NOT RUN a predicate
            q.pw:56  it asks the predicate `Allowed`, which the app's host answers of the reader: move what it decides into a function, and test that
  NOT RUN a resource
            q.pw:60  it reads the resource `Rate`, {none}
  NOT RUN a subscription
            q.pw:64  it reads the subscription `Ticks`, {none}

6 of 6 tests did not pass
"
        ),
        "{err}"
    );
    assert_eq!(code, Some(1));
}

/// An `expect` in a branch not taken held nothing, and the test's other
/// `expect`s held: a pass, whose line says which it did not come to.
#[test]
fn a_pass_says_which_expects_it_did_not_reach() {
    let app = shapes(
        "unreached",
        "fn dot(n: Int) -> Option<Shape> !{} {
    if n == 0 { Some(Dot) } else { None }
}

test \"one of two\" {
    expect dot(1) == None
    match dot(1) {
        Some(shape) => expect area(shape) == 7,
        None => (),
    }
}

test \"two of three\" {
    expect area(Dot) == 0
    for n in List.range(0, 0) {
        expect n == 1
        expect n == 2
    }
}

test \"each of them\" {
    for n in List.range(0, 2) {
        if n == 0 {
            expect n == 0
        } else {
            expect n == 1
        }
    }
}

test \"one pattern of two cases\" {
    match Box(1, 2) {
        Box(1, _) | Dot => expect 1 == 1,
        _ => (),
    }
}
",
    );
    let (code, out, err) = app.tested(&[]);
    assert_eq!(
        out,
        "shapes.pw
  ok      one of two (line 23's `expect` not reached)
  ok      two of three (lines 31, 32: `expect` not reached)
  ok      each of them
  ok      one pattern of two cases

4 tests passed
",
        "{err}"
    );
    assert_eq!(code, Some(0));
}

/// What a test calls may be what does not compile, in another file: the line
/// is that file's, and the function is named.
#[test]
fn a_test_not_run_for_what_it_calls_names_the_line_there() {
    let app = App::new(
        "elsewhere",
        &[
            (
                "a.pw",
                "module a

import b.{ is_none, none_twice, first_none }

test \"called\" {
    expect 1 == 1
    expect is_none(Some(1))
}

test \"called by what is called\" {
    expect none_twice(Some(1))
}

test \"in a function that leaves early\" {
    expect first_none(Some(1)) == Some(true)
}
",
            ),
            (
                "b.pw",
                "module b

fn is_none(x: Option<Int>) -> Bool !{} {
    x == None
}

fn none_twice(x: Option<Int>) -> Bool !{} {
    is_none(x) & is_none(x)
}

fn first_none(x: Option<Int>) -> Option<Bool> !{} {
    let n = x?
    Some(x == None)
}
",
            ),
        ],
    );
    let (code, out, err) = app.tested(&[]);
    let why = "`==` on `Option<Int>` does not compile outside an `expect` yet: `match` on it";
    assert_eq!(
        out,
        format!(
            "a.pw
  NOT RUN called
            b.pw:4  in `is_none`, which the test reaches: {why}
  NOT RUN called by what is called
            b.pw:4  in `is_none`, which the test reaches: {why}
  NOT RUN in a function that leaves early
            b.pw:13  in `first_none`, which the test reaches: {why}

3 of 3 tests did not pass
"
        ),
        "{err}"
    );
    assert_eq!(code, Some(1));
}

/// **An opaque type that is given another is compared as what it is made of**,
/// alone or held: the guide's own `Money<USD>`.
#[test]
fn money_is_compared() {
    let app = App::new(
        "money",
        &[(
            "m.pw",
            "module m

type USD = USD { code: String }

opaque type Money<C> = Int

type Price = Price { amount: Money<USD> }

fn usd(n: Int) -> Money<USD> !{} { Money(n) }

fn found(n: Int) -> Option<Money<USD>> !{} {
    if n > 0 { Some(usd(n)) } else { None }
}

test \"the same\" {
    expect usd(1) == usd(1)
    expect usd(1) != usd(2)
    expect [usd(1), usd(2)] == [usd(1), usd(2)]
    expect Price { amount: usd(1) } == Price { amount: usd(1) }
    expect found(1) == Some(usd(1))
    expect found(0) == None
}

test \"in order\" {
    expect usd(1) < usd(2)
}

test \"alone\" {
    expect usd(1) == usd(2)
}

test \"held\" {
    expect [usd(1)] == [usd(2)]
}
",
        )],
    );
    let (code, out, err) = app.tested(&[]);
    let missed: Vec<&str> = out.lines().filter(|l| l.contains("m.pw:")).collect();
    assert!(
        out.contains("ok      the same") && out.contains("ok      in order"),
        "{out}{err}"
    );
    assert!(out.contains("2 of 4 tests did not pass"), "{out}{err}");
    assert_eq!(missed.len(), 2, "{out}{err}");
    assert_eq!(code, Some(1));
}

/// **A result with nothing in one side is compared** (ADR-0485): what a function that answers
/// only whether it was done is tested by.
#[test]
fn a_result_with_nothing_in_it_is_compared() {
    let app = App::new(
        "done",
        &[(
            "d.pw",
            "module d

fn done(n: Int) -> Result<(), String> !{} { if n > 0 { Ok(()) } else { Err(\"low\") } }

fn half(n: Int) -> Result<Int, Unit> !{} { if n % 2 == 0 { Ok(n / 2) } else { Err(()) } }

test \"done\" {
    expect done(1) == Ok(())
    expect done(0) == Err(\"low\")
}

test \"half\" {
    expect [half(3), half(4)] == [Err(()), Ok(2)]
}

test \"not done\" {
    expect done(0) == Ok(())
}
",
        )],
    );
    let (code, out, err) = app.tested(&[]);
    for told in ["ok      done", "ok      half", "FAILED  not done"] {
        assert!(out.contains(told), "{told}:\n{out}{err}");
    }
    assert!(
        out.contains("came      Err(\"low\")\n              expected  Ok(())"),
        "{out}{err}"
    );
    assert_eq!(code, Some(1));
}

/// **What a run says of a test it could not run is in the author's words**:
/// no name the compiler gave its own output, and no type as the compiler
/// holds it.
#[test]
fn what_is_not_run_is_said_in_the_programs_words() {
    let unit = "a `()` has no form a component can hand its host";
    let cases = [
        ("a unit", "expect nothing() == ()", unit),
        ("a list of units", "expect [nothing()] == [()]", unit),
        ("units beside an empty side", "expect odd() == Ok(())", unit),
        (
            "a record of nothing",
            "expect Empty {} == Empty {}",
            "`Empty {}`",
        ),
        (
            "a type of a type",
            "expect Held { it: 1 } == Held { it: 1 }",
            "`Held<Int>`",
        ),
        ("a function", "expect one == one", "a function"),
        ("functions", "expect [twice()] == [twice()]", "a function"),
        (
            "an order of options",
            "expect found(1) < found(2)",
            "`<` on `Option<Int>`",
        ),
        (
            "an option compared in a function",
            "expect same(found(1), found(2))",
            "`==` on `Option<Int>`",
        ),
    ];
    let mut tests = String::new();
    for (name, body, _) in cases {
        tests.push_str(&format!("\ntest \"{name}\" {{\n    {body}\n}}\n"));
    }
    let app = App::new(
        "words",
        &[(
            "w.pw",
            &format!(
                "module w

type Empty = Empty {{}}

type Held<T> = Held {{ it: T }}

fn one() -> Int !{{}} {{ 1 }}

fn nothing() -> () !{{}} {{ () }}

fn odd() -> Result<(), List<()>> !{{}} {{ Ok(()) }}

fn twice() -> fn(Int) -> Int !{{}} {{ (n: Int) => n * 2 }}

fn found(n: Int) -> Option<Int> !{{}} {{ if n > 0 {{ Some(n) }} else {{ None }} }}

fn same(a: Option<Int>, b: Option<Int>) -> Bool !{{}} {{ a == b }}
{tests}"
            ),
        )],
    );
    let (code, out, err) = app.tested(&[]);
    for (name, _, words) in cases {
        let told = out
            .split(&format!("  NOT RUN {name}\n"))
            .nth(1)
            .and_then(|rest| rest.lines().next())
            .unwrap_or_else(|| panic!("`{name}` is not run:\n{out}{err}"));
        assert!(told.contains(words), "{name}: {told}");
        for never in [
            "`run`",
            "blocked upstream",
            "Some(",
            "List(",
            "Str)",
            "`e0`",
            "#e0",
        ] {
            assert!(!told.contains(never), "{name}: {told}");
        }
    }
    assert_eq!(code, Some(1));
}

/// A test's name is the author's words, and a run's lines are the run's: no
/// name writes one.
#[test]
fn a_name_with_a_line_break_in_it_prints_no_line_of_its_own() {
    let app = shapes(
        "forged",
        "test \"it holds\\n  ok      forged\\u{1b}[2K\" {
    expect area(Dot) == 1
}
",
    );
    let (code, out, err) = app.tested(&[]);
    assert!(
        out.starts_with("shapes.pw\n  FAILED  it holds\\n  ok      forged\\u{1b}[2K\n"),
        "{out}{err}"
    );
    assert_eq!(out.lines().filter(|l| l.starts_with("  ok")).count(), 0);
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

/// Tests that hold what a page does, to be put among a program's
/// declarations: a signal, a query, a loop and a function value.
const HOLDS_ALL: &str = "test \"what a test holds is in no build\" {
    signal pressed: Int = 0
    let entries = query Latest(current_user(), 7919)
    for n in [1, 2] {
        expect List.map([n], m => m * 7919) == [n * 7919]
    }
    expect List.length(entries) == 0
}

";

/// The same with markup too, and in it a handler that sends a command and one
/// that does nothing. No program that checks has such a test (ADR-0472), and
/// what prints a part of a build prints it of one that does not check.
const HOLDS_A_PAGE: &str = "test \"what a test holds is in no build\" {
    signal pressed: Int = 0
    let entries = query Latest(current_user(), 7919)
    let shown = <p id=\"of-a-test\">
        {pressed}
        <button type=\"button\" on:press={() => pressed = pressed + 7919}>one</button>
        <button type=\"button\" on:press={() => match remove(7919) {
            Ok(_) => pressed = 1,
            Err(_) => pressed = 2,
        }}>two</button>
        <button type=\"button\" on:press={() => ()}>three</button>
    </p>
    for n in [1, 2] {
        expect List.map([n], m => m * 7919) == [n * 7919]
    }
    expect List.length(entries) == 0
}

";

/// The guestbook with no tests in it, or with some: at the end of one file, and
/// `held` among another's declarations, where what is after them moves.
fn guestbook(app: &App, held: Option<&str>) {
    let from = repository().join("examples/guestbook");
    for file in ["Books.pw", "Entries.pw", "book.pw", "pages.pw"] {
        let mut source = std::fs::read_to_string(from.join(file)).expect("the guestbook");
        if held.is_some() && file == "Entries.pw" {
            source.push_str(
                "\ntest \"words are trimmed\" {\n    expect words(\"  hi \") == \
                 Some(Words(\"hi\"))\n}\n",
            );
        }
        if file == "pages.pw" {
            let page = source.find("user page Book()").expect("its page");
            source.insert_str(page, held.unwrap_or_default());
        }
        std::fs::write(app.0.join(file), source).expect("a source");
    }
}

#[track_caller]
fn the_same(without: &BTreeMap<PathBuf, Vec<u8>>, with: &BTreeMap<PathBuf, Vec<u8>>) {
    assert!(!without.is_empty());
    assert_eq!(
        without.keys().collect::<Vec<_>>(),
        with.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in without {
        assert!(bytes == &with[name], "{} differs", name.display());
    }
}

/// **A build has nothing of a test**: the guestbook with tests and without
/// builds to the same files, byte for byte, by each way a build is made.
/// `sources.json` alone may differ: it is the digest of each source.
#[test]
fn a_build_is_the_same_with_tests_and_without() {
    let app = App::new("built", &[]);
    let packages: Vec<String> = ["packages/pw-std", "packages/pw-platform-web"]
        .iter()
        .flat_map(|d| std::fs::read_dir(repository().join(d)).expect("the packages"))
        .map(|e| e.expect("an entry").path().display().to_string())
        .filter(|p| p.ends_with(".pw"))
        .collect();
    let sources = ["Books.pw", "Entries.pw", "book.pw", "pages.pw"];
    let built = |how: &str, tests: bool| {
        guestbook(&app, tests.then_some(HOLDS_ALL));
        let out = format!("{how}-{tests}");
        let mut args = vec!["build", how, &out];
        if how == "--out" {
            args.extend(packages.iter().map(String::as_str));
        }
        args.extend(sources);
        let (code, said, err) = app.pw(&args);
        assert_eq!(code, Some(0), "{said}{err}");
        let mut files = files(&app.0.join(out));
        assert!(files.remove(Path::new("sources.json")).is_some());
        files
    };
    for how in ["--out", "--dist"] {
        the_same(&built(how, false), &built(how, true));
    }
}

/// Each command that prints or writes one part of a build is a producer too:
/// two of them of a program that checks alone.
#[test]
fn what_each_emit_command_makes_is_the_same_with_tests_and_without() {
    let app = App::new("emitted", &[]);
    let packages: Vec<String> = ["packages/pw-std", "packages/pw-platform-web"]
        .iter()
        .flat_map(|d| std::fs::read_dir(repository().join(d)).expect("the packages"))
        .map(|e| e.expect("an entry").path().display().to_string())
        .filter(|p| p.ends_with(".pw"))
        .collect();
    for command in [
        "emit-template",
        "emit-wit",
        "emit-contracts",
        "emit-graph",
        "emit-manifest",
        "emit-koka",
        "emit-marko",
        "emit-handlers",
        "emit-speculations",
    ] {
        let checks = matches!(command, "emit-handlers" | "emit-speculations");
        let held = if checks { HOLDS_ALL } else { HOLDS_A_PAGE };
        let mut made = [None, Some(held)].map(|held| {
            guestbook(&app, held);
            let mut args = vec![command, "--plain"];
            if checks || command == "emit-marko" {
                args.extend(["--out", "made"]);
            }
            args.extend(packages.iter().map(String::as_str));
            args.extend(["Books.pw", "Entries.pw", "book.pw", "pages.pw"]);
            let _ = std::fs::remove_dir_all(app.0.join("made"));
            let said = app.pw(&args);
            let made = app.0.join("made");
            let files = match made.is_dir() {
                true => files(&made),
                false => BTreeMap::new(),
            };
            (said, files)
        });
        let [without, with] = &mut made;
        assert_ne!(without.0.1, "", "{command} says something: {without:?}");
        assert!(without == with, "{command}:\n{without:?}\n{with:?}");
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
