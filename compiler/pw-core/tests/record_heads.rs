//! **A record is opened by its type's name** (ADR-0467, ADR-0195's ruling 1).
//!
//! Until 2026-12-27 the parser read `{ }` or `{ name:` after any expression as
//! a record, and dropped what stood before it when that was no name: the call
//! `foo(nosuch) { }` was a record of no type, and nothing asked what `foo` or
//! `nosuch` were. A record of a type nothing declares, `Nte { text: t }`, was
//! told by the backend alone, over the whole declaration; and `Point { x }`
//! was the name `Point` and then a block. Each test has its control.

use pw_core::check::check_sources;
use pw_core::diagnostics::Diagnostic;

fn std_files() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/pw-std");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .expect("pw-std")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "pw"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            (
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            )
        })
        .collect()
}

const DECLARED: &str = "module t

import List

type Dog = Dog { age: Int, name: String }

type Mood =
    | Calm
    | Loud

type Shape =
    | Circle(Int)
    | Empty

opaque type Tag = String

fn g(a: Int) -> Bool { a > 1 }

fn h(d: Dog) -> Int { d.age }

";

/// One thing said of a program.
#[derive(Debug)]
struct Said {
    code: String,
    message: String,
    /// The text it points at.
    at: String,
    /// What it says to write.
    help: String,
}

/// What is said of `f`'s body. Syntax errors too: a program is read before it
/// is checked.
fn said(body: &str) -> Vec<Said> {
    let src = format!("{DECLARED}fn f(a: Int, name: String) -> Int {{\n    {body}\n    a\n}}\n");
    let parsed = pw_syntax::parse_tree(&src);
    if !parsed.ok() {
        return parsed
            .errors
            .iter()
            .map(|e| Said {
                code: e.code.to_string(),
                message: e.message.clone(),
                at: src[e.span.clone()].to_string(),
                help: e.help.clone().unwrap_or_default(),
            })
            .collect();
    }
    let mut all = std_files();
    all.push(("t.pw".to_string(), src.clone()));
    check_sources(&all)
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d: Diagnostic| Said {
            code: d.code.to_string(),
            message: d.message.clone(),
            at: src[d.primary_span.clone()].to_string(),
            help: d
                .repairs
                .first()
                .map(|r| r.description.clone())
                .unwrap_or_default(),
        })
        .collect()
}

fn clean(body: &str) {
    let found = said(body);
    assert!(found.is_empty(), "{body}\n{found:#?}");
}

/// Refused with exactly these codes, each at the text beside it.
fn refused(body: &str, expected: &[(&str, &str)]) {
    let found = said(body);
    let got: Vec<(&str, &str)> = found
        .iter()
        .map(|s| (s.code.as_str(), s.at.as_str()))
        .collect();
    assert_eq!(got, expected, "{body}\n{found:#?}");
}

/// The one thing said of a body.
fn once(body: &str) -> Said {
    let mut found = said(body);
    assert_eq!(found.len(), 1, "{body}\n{found:#?}");
    found.remove(0)
}

/// What stands before braces is read and checked, whatever it is.
#[test]
fn what_stands_before_braces_is_checked() {
    refused("foo(a) { }", &[("PW0021", "foo(a)")]);
    refused("g(nosuch) { }", &[("PW0021", "nosuch")]);
    refused("g(nosuch) { x: 1 }", &[("PW0021", "nosuch")]);
    refused("nosuch { }", &[("PW0021", "nosuch")]);
    refused("[nosuch] { }", &[("PW0021", "nosuch")]);
    refused("let d = foo(a) { }", &[("PW0021", "foo(a)")]);
    clean("g(a) { }");
    // A record built by its values in order is a call, and no record's head.
    clean("Dog(1, \"Rex\") { }");
}

/// A record's type is a name like any other, told where it is written.
#[test]
fn a_records_type_is_one_that_is_declared() {
    refused(
        "let d = Dgo { age: 1, name: \"Rex\" }",
        &[("PW0026", "Dgo")],
    );
    refused("let d = Dgo { }", &[("PW0026", "Dgo")]);
    refused(
        "let d = kennel.Dog { age: 1, name: \"Rex\" }",
        &[("PW0026", "kennel.Dog")],
    );
    assert_eq!(
        once("let d = Dgo { age: 1 }").message,
        "this record names `Dgo`: `Dgo` is not a type visible here"
    );
    clean("let d = Dog { age: 1, name: \"Rex\" }");
    clean("let d = t.Dog { age: 1, name: \"Rex\" }");
    clean("let d = t . Dog { age: 1, name: \"Rex\" }");
    // Its fields are its type's by its long name too.
    refused(
        "let d = t.Dog { age: 1 }",
        &[("PW0612", "t.Dog { age: 1 }")],
    );
}

/// Through the path of a module that is there and does not declare it, where
/// nothing said so until 2026-12-27; and a type written so is told too.
#[test]
fn a_type_a_module_does_not_declare_is_told() {
    let of = |src: &str| -> Vec<(String, String)> {
        let mut all = std_files();
        all.push((
            "kennel.pw".to_string(),
            "module kennel\n\ntype Pup = Pup { age: Int }\n\ntype Mood =\n    | Calm\n    | Loud\n"
                .to_string(),
        ));
        let src = format!("module t\n\nimport kennel\nimport List\n\n{src}\n");
        all.push(("t.pw".to_string(), src.clone()));
        check_sources(&all)
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .map(|d| (d.code.to_string(), src[d.primary_span.clone()].to_string()))
            .collect()
    };
    let one = |code: &str, at: &str| vec![(code.to_string(), at.to_string())];
    assert_eq!(
        of("fn f(n: Int) -> Int {\n    let p = kennel.Pop { age: n }\n    1\n}"),
        one("PW0026", "kennel.Pop")
    );
    assert_eq!(
        of("fn f(n: Int) -> Int {\n    let p = List.Pop { age: n }\n    1\n}"),
        one("PW0026", "List.Pop")
    );
    assert_eq!(
        of("fn f(n: Int) -> Int {\n    let p = kennel.Calm { }\n    1\n}"),
        one("PW0612", "kennel.Calm")
    );
    assert_eq!(of("fn f(p: kennel.Cat) -> Int { 1 }").len(), 1);
    assert_eq!(
        of("fn f(n: Int) -> kennel.Pup { kennel.Pup { age: n } }"),
        []
    );
}

/// A page's own braces, and what a later line opens, are no record's.
#[test]
fn a_block_after_a_capital_is_no_records() {
    let page = |body: &str| {
        let src = format!("{DECLARED}page P() {{\n{body}\n}}\n");
        let mut all = std_files();
        all.push(("t.pw".to_string(), src));
        let found: Vec<_> = check_sources(&all)
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .collect();
        assert!(found.is_empty(), "{body}\n{found:#?}");
    };
    page(
        "    signal mood: Mood = Calm\n\n    \
         {#match mood}{:Calm}<p>c</p>{:Loud}<p>l</p>{/match}",
    );
    page(
        "    signal pick: Option<Int> = None\n    \
         {#match pick}{:Some(n)}<p>{n}</p>{:None}<p>none</p>{/match}",
    );
    page("    let c = Calm\n    {#each [1, 2] as n (n)}<p>{n}</p>{/each}");
    page("    let c = Mood.Calm {#if 1 == 1}<p>c</p>{/if}");
    clean("let m = Calm\n    { g(a) }");
    clean("let m = Calm\n    { a }");
}

/// A type that has no fields is built another way.
#[test]
fn a_type_with_no_fields_is_built_by_no_record() {
    for (body, name) in [
        ("let m = Mood { }", "Mood"),
        ("let m = Tag { value: \"x\" }", "Tag"),
        ("let m = Int { value: 1 }", "Int"),
        ("let m = List { }", "List"),
    ] {
        refused(body, &[("PW0612", name)]);
        assert!(once(body).message.contains("has no fields"));
    }
    let s = once("let m = Tag { value: \"x\" }");
    assert_eq!(s.help, "build one, `Tag(..)`");
}

/// A case is built by its name, with what it holds in parentheses.
#[test]
fn a_case_is_built_by_no_record() {
    for (body, name, of, help) in [
        ("let m = Calm { }", "Calm", "Mood", "write `Calm` alone"),
        (
            "let m = Circle { r: 1 }",
            "Circle",
            "Shape",
            "write `Circle(..)`",
        ),
        (
            "let m = Mood.Calm { }",
            "Mood.Calm",
            "Mood",
            "write `Mood.Calm` alone",
        ),
        (
            "let m = t.Circle { r: 1 }",
            "t.Circle",
            "Shape",
            "write `Circle(..)`",
        ),
        (
            "let m = Some { a: 1 }",
            "Some",
            "Option",
            "write `Some(..)`",
        ),
        ("let m = None { }", "None", "Option", "write `None` alone"),
        ("let m = Err { a: 1 }", "Err", "Result", "write `Err(..)`"),
    ] {
        let s = once(body);
        assert_eq!((s.code.as_str(), s.at.as_str()), ("PW0612", name), "{s:#?}");
        assert!(
            s.message.contains(&format!("is a case of `{of}`")),
            "{s:#?}"
        );
        assert!(s.help.contains(help), "{s:#?}");
    }
}

/// `Dog { age, name }` takes each field from the value of its name.
#[test]
fn a_field_alone_is_the_value_of_its_name() {
    clean("let age = 3\n    let d = Dog { age, name }");
    clean("let d = Dog { name, age: 1 }");
    clean("let age = 3\n    let d = Dog { age, name: \"Rex\" }");
    // One alone, which was a block that answered the field's value.
    refused(
        "let age = 3\n    let d = Dog { age }",
        &[("PW0612", "Dog { age }")],
    );
    refused("let d = Dog { age, name }", &[("PW0021", "age")]);
    refused(
        "let age = \"three\"\n    let d = Dog { age, name }",
        &[("PW0605", "age")],
    );
}

/// In the head of an `if`, a `for` and a `match` the braces are its body's.
#[test]
fn a_head_holds_a_record_in_parentheses() {
    // A case before a body's braces is the case.
    clean("let m = Calm\n    if m == Calm { g(a) } else { g(1) }");
    clean("let m = Calm\n    if m == Calm { }");
    clean("let m = Calm\n    if m == Calm\n    { }");
    clean("let m = Calm\n    let age = 1\n    let b = if m == Loud { age } else { 2 }");
    clean("let m = Calm\n    let b = if g(a) { 1 } else if m == Loud { a } else { 2 }");
    clean(
        "let d = Dog { age: 1, name }\n    let b = if d == (Dog { age: 1, name }) { 1 } else { 2 }",
    );
    // Inside a head's own brackets it is no head's.
    clean(
        "let ds = [Dog { age: 1, name }]\n    \
         for d in List.concat(ds, [Dog { age: 2, name }]) { g(d.age) }",
    );
    clean("if h(Dog { age: 1, name }) == 1 { g(a) }");
    clean("if (Dog { age: 1, name }).age == 1 { g(a) }");
    // Nor in the body, or in an arm.
    clean("let d = if g(a) { Dog { age: 1, name } } else { Dog { age: 2, name } }");
    clean("let d = match a { 1 => Dog { age: 1, name }, _ => Dog { age: 2, name } }");
    // And a head's own body, or its own arm, is not the head.
    clean(
        "let n = match if g(a) { Dog { age: 1, name } } else { Dog { age: 2, name } } \
         { d => d.age }",
    );
    clean(
        "let n = match match a { 1 => Dog { age: 1, name }, _ => Dog { age: 2, name } } \
         { d => d.age }",
    );
    // One a record holds is not told too.
    let s = once("if g(a) == Kennel { dog: Dog { age: 1, name } } { g(1) }");
    assert_eq!(
        (s.code.as_str(), s.at.as_str()),
        ("PW0032", "Kennel"),
        "{s:#?}"
    );
    for body in [
        "let d = Dog { age: 1, name }\n    let b = if d == Dog { age: 1, name } { 1 } else { 2 }",
        "let d = Dog { age: 1, name }\n    let b = if g(a) { 1 } else if d == Dog { age: 1, name } { 1 } else { 2 }",
        "let n = match Dog { age: 1, name } { d => 1 }",
        "for d in Dog { age: 1, name } { g(1) }",
        // Whatever follows it: an operator, a field, a line.
        "let d = Dog { age: 1, name }\n    if Dog { age: 1, name } == d { g(1) }",
        "let d = Dog { age: 1, name }\n    if d == Dog { age: 1, name } & g(a) { g(1) }",
        "let d = Dog { age: 1, name }\n    if d == Dog { name, age: 1 }\n    { g(1) }",
        "if Dog { age: 1, name }.age == 1 { g(1) }",
        "let n = match Dog { age: 1, name }.age { 1 => 1, _ => 2 }",
        "let age = 1\n    if h(a) == Dog { age } { g(1) }",
        "let age = 1\n    if h(a) == Dog { age } & g(a) { g(1) }",
        "let d = Dog { age: 1, name }\n    if d == Dog { age: 1, name } | g(a) { g(1) }",
        "let d = Dog { age: 1, name }\n    if d == Dog { age: 1, name }\n        & g(a) { g(1) }",
        "let n = match Dog { age: 1, name } |> h() { _ => 1 }",
        "let d = Dog { age: 1, name }\n    if d == Dog { } { g(1) }",
    ] {
        let s = once(body);
        assert_eq!(
            (s.code.as_str(), s.at.as_str()),
            ("PW0032", "Dog"),
            "{body}\n{s:#?}"
        );
        assert_eq!(s.help, "write `(Dog { .. })`");
    }
    // A `let` with no name, and a block on the next line, are not one either.
    let found = said("let\n    { g(1) }");
    assert!(found.iter().any(|s| s.code == "PW0001"), "{found:#?}");
    // A block after an empty body, on a line of its own, is a block.
    clean("let m = Calm\n    if m == Calm { }\n    { g(a) }");
    clean("let m = Calm\n    let age = 1\n    if m == Calm { g(age) }\n    { g(a) }");
    // A body that labels a property is one, as an animation's is.
    clean("let m = Calm\n    let b = if m == Calm { age: 2 } else { age: 3 }");
    let src = "module t

type Mode =
    | Slow
    | Fast

component Pulse(mode: Mode) {
    placement browser
    animate pulse {
        if mode == Fast { opacity: 1.0 -> 0.85 -> 1.0 }
        if mode == Slow {
            opacity: 1.0 -> 0.5 -> 1.0
            duration: 180.milliseconds
        }
    }
    view { <span class=\"badge\" animation={pulse} /> }
}
";
    let parsed = pw_syntax::parse_tree(src);
    assert!(parsed.ok(), "{:#?}", parsed.errors);
    // A body and a block after it are neither.
    let found = said("let m = Calm\n    if m == Calm { g(1); g(2) } { g(a) }");
    assert!(found.iter().all(|s| s.code != "PW0032"), "{found:#?}");
}

/// An `if` whose body is empty is an `if`.
#[test]
fn an_empty_body_is_a_body() {
    clean("if g(a) { }");
    clean("if g(a) { } else { }");
    refused("if g(nosuch) { }", &[("PW0021", "nosuch")]);
    refused("if g(nosuch) { } else { }", &[("PW0021", "nosuch")]);
    refused("for x in nosuch { }", &[("PW0021", "nosuch")]);
}

/// The braces open the record on the next line too, as Rust's do.
#[test]
fn braces_on_the_next_line_open_the_record() {
    clean("let d = Dog\n    { age: 1, name }\n    g(d.age)");
    refused(
        "let d = Dog\n    { age: 1 }",
        &[("PW0612", "Dog\n    { age: 1 }")],
    );
}

/// What a record holds that is no field is said as that, once.
#[test]
fn what_is_no_field_is_told_once() {
    for (body, at) in [
        ("let d = Dog { 1 }", "1"),
        ("let d = Dog { age = 1, name }", "="),
        ("let d = Dog { a.b }", "."),
        ("let d = Dog { age: 1, { }, name }", "{"),
    ] {
        let s = once(body);
        assert_eq!(
            (s.code.as_str(), s.at.as_str()),
            ("PW0001", at),
            "{body}\n{s:#?}"
        );
        assert!(s.message.contains("a record's field"), "{body}\n{s:#?}");
    }
    // A field with no value leaves the record's `}` its own, and a block's.
    refused("let d = Dog { age: }", &[("PW0009", "}")]);
    refused("let k = { let x = }", &[("PW0009", "}")]);
}

/// No pattern takes a record apart, `Dog { age }`, and that is said once.
#[test]
fn a_record_is_taken_apart_by_no_pattern() {
    for body in [
        "let d = Dog { age: 1, name }\n    let n = match d { Dog { age, name } => age }",
        "let d = Dog { age: 1, name }\n    let n = match d { t.Dog { age: { }, .. } => 1, _ => 2 }",
        "for Dog { age } in [Dog { age: 1, name }] { g(1) }",
        "let n = match Circle(1) { Circle { r } => r, Empty => 0 }",
        "let age = 1\n    let Dog { age } = Dog { age: 1, name }",
        "let age = 1\n    let { age } = Dog { age: 1, name }",
        "let age = 1\n    let ns = List.map([Dog { age: 1, name }], Dog { age } => age)",
    ] {
        let s = once(body);
        assert_eq!(
            (s.code.as_str(), s.at.as_str()),
            ("PW0001", "{"),
            "{body}\n{s:#?}"
        );
        assert_eq!(s.message, "no pattern is written with braces");
        // Whether the name is a record's or a case's is not known here, and a
        // case is no `let`'s and no parameter's.
        assert!(s.help.contains("`d.age`"), "{s:#?}");
        let cases = !(body.contains("let Dog") || body.contains("let {") || body.contains("List"));
        assert_eq!(s.help.contains("`Circle(r)`"), cases, "{body}\n{s:#?}");
        assert_eq!(s.help.contains("`match`"), !cases, "{body}\n{s:#?}");
    }
}

/// A comma left out is what is said, and not that the record is unclosed.
#[test]
fn a_comma_left_out_is_told_as_that() {
    for (body, at) in [
        ("let d = Dog { age: 1 name: \"Rex\" }", "name"),
        (
            "let d = Dog {\n        age: 1\n        name: \"Rex\"\n    }",
            "name",
        ),
        ("let d = Dog { name age: 1 }", "age"),
        ("let d = Dog { age: 1 name }", "name"),
    ] {
        let s = once(body);
        assert_eq!(
            s.message, "a record's fields are separated by `,`",
            "{body}"
        );
        assert_eq!(s.at, at, "{s:#?}");
        assert_eq!(s.help, format!("write `,` before `{at}`"));
    }
    let s = once("let d = Dog { age: 1; name: \"Rex\" }");
    assert_eq!(s.message, "a record's fields are separated by `,`");
    assert_eq!((s.at.as_str(), s.help.as_str()), (";", "write `,` for `;`"));
    // What is neither a comma nor the end is said as it is, once.
    for (body, at) in [
        ("let d = Dog { age: 1 \"name\": \"Rex\" }", "\"name\""),
        ("let d = Dog { age: 1 ..d }", "."),
    ] {
        let s = once(body);
        assert!(s.message.starts_with("expected `,` or `}` after"), "{s:#?}");
        assert_eq!(s.at, at);
    }
    clean("let d = Dog {\n        age: 1,\n        name,\n    }");
}

/// A type whose import failed is told by its import, once.
#[test]
fn a_type_whose_import_failed_is_told_by_its_import() {
    let mut all = std_files();
    let src = "module t\n\nimport kennel.{ Puppy }\n\nfn f() -> Int {\n    let p = Puppy { age: 1 }\n    1\n}\n";
    all.push(("t.pw".to_string(), src.to_string()));
    let codes: Vec<String> = check_sources(&all)
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["PW0020"]);
}
