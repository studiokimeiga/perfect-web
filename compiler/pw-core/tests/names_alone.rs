//! **A name written where a value is names one** (PW0027, ADR-0467).
//!
//! Until 2026-12-27 the name check asked only that a name be declared, in any
//! namespace. `h(Dog)`, a type where a `Dog` is, checked, and so did a view, a
//! page or an event passed as a value.

use pw_core::check::check_sources;

fn std_files() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .expect(dir)
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out
}

const STORE: &str = "module store

type Cat = Cat { lives: Int }
";

const DECLARED: &str = "module t

import store.{ Cat }
import store

type Dog = Dog { age: Int, name: String }

type Mood =
    | Calm
    | Loud

type Shape =
    | Circle(Int)
    | Empty

opaque type Tag = String

event Barked {}

public view Card(name: String) {
    <p>{name}</p>
}

fn g(a: Int) -> Bool { a > 1 }

fn h(d: Dog) -> Int { d.age }

";

/// Each thing said of `f`'s body: its code, the text it points at, its
/// message and what it says to write.
fn said(body: &str) -> Vec<(String, String, String, String)> {
    let src = format!("{DECLARED}fn f(a: Int) -> Int {{\n    {body}\n    a\n}}\n");
    let mut all = std_files();
    all.push(("store.pw".to_string(), STORE.to_string()));
    all.push(("t.pw".to_string(), src.clone()));
    check_sources(&all)
        .into_iter()
        .flat_map(|(n, ds)| ds.into_iter().map(move |d| (n.clone(), d)))
        .map(|(n, d)| {
            assert_eq!(n, "t.pw", "{d:#?}");
            (
                d.code.to_string(),
                src[d.primary_span.clone()].to_string(),
                d.message.clone(),
                d.repairs
                    .first()
                    .map(|r| r.description.clone())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

fn clean(body: &str) {
    let found = said(body);
    assert!(found.is_empty(), "{body}\n{found:#?}");
}

/// Refused once, as what the name is, at the name.
fn no_value(body: &str, name: &str, what: &str, help: &str) {
    let found = said(body);
    assert_eq!(found.len(), 1, "{body}\n{found:#?}");
    let (code, at, message, repair) = &found[0];
    assert_eq!(
        (code.as_str(), at.as_str()),
        ("PW0027", name),
        "{body}\n{found:#?}"
    );
    assert_eq!(
        message,
        &format!("`{name}` is {what}, and is no value"),
        "{body}"
    );
    assert_eq!(repair, help, "{body}");
}

const BUILD: &str = "build one, `Dog { age: .., name: .. }`, or name a value that is one";

#[test]
fn a_type_is_no_value() {
    for body in [
        "h(Dog)",
        "let d = Dog",
        "if g(Dog) { }",
        "if Dog { }",
        "let d = [Dog]",
        "let d = Dog.age",
    ] {
        no_value(body, "Dog", "a type", BUILD);
    }
    no_value(
        "let m = Mood",
        "Mood",
        "a type",
        "write one of its cases, `Calm` or `Loud`",
    );
    no_value(
        "let m = Tag",
        "Tag",
        "a type",
        "build one, `Tag(..)`, or name a value that is one",
    );
    no_value(
        "let m = Tag.nope",
        "Tag",
        "a type",
        "build one, `Tag(..)`, or name a value that is one",
    );
}

/// A case that holds something is written with it, and the language's own
/// types are types: `Int` was said to be bound by nothing.
#[test]
fn what_is_said_to_write_is_right() {
    no_value(
        "let s = Shape",
        "Shape",
        "a type",
        "write one of its cases, `Circle(..)` or `Empty`",
    );
    for own in ["Int", "String", "Bool", "Option"] {
        no_value(
            &format!("g({own})"),
            own,
            "a type",
            &format!("name a value that is a `{own}`"),
        );
    }
}

/// In a page it is told once, by the rule of what a page shows (PW0629).
#[test]
fn a_page_that_shows_a_type_is_told_once() {
    for page in [
        "view V() {\n    <p>{Dog}</p>\n}\n",
        "view V() {\n    <p class={Dog}>x</p>\n}\n",
        "view V() {\n    {#if Dog}<p>x</p>{/if}\n}\n",
        "view V() {\n    <p>{Card}</p>\n}\n",
        "page P() {\n    signal d: Dog = Dog\n    <p>x</p>\n}\n",
    ] {
        let mut all = std_files();
        all.push(("store.pw".to_string(), STORE.to_string()));
        all.push(("t.pw".to_string(), format!("{DECLARED}{page}")));
        let codes: Vec<String> = check_sources(&all)
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .map(|d| d.code.to_string())
            .collect();
        assert_eq!(codes, ["PW0629"], "{page}");
    }
}

/// What a press calls is told once too, by its own rule (PW0614).
#[test]
fn a_type_a_press_calls_is_told_once() {
    for named in ["Dog", "V"] {
        let view = format!(
            "view V() {{\n    <button type=\"button\" on:press={{{named}}}>x</button>\n}}\n"
        );
        let mut all = std_files();
        all.push(("store.pw".to_string(), STORE.to_string()));
        all.push(("t.pw".to_string(), format!("{DECLARED}{view}")));
        let codes: Vec<String> = check_sources(&all)
            .into_iter()
            .flat_map(|(_, ds)| ds)
            .map(|d| d.code.to_string())
            .collect();
        assert_eq!(codes, ["PW0614"], "{named}");
    }
}

/// By its module's name, and imported by its own.
#[test]
fn another_modules_type_is_no_value() {
    no_value(
        "let c = Cat",
        "Cat",
        "a type",
        "build one, `Cat { lives: .. }`, or name a value that is one",
    );
    for body in ["let c = store.Cat", "let c = store.Cat.lives"] {
        let found = said(body);
        assert_eq!(found.len(), 1, "{body}\n{found:#?}");
        assert_eq!(found[0].0, "PW0027");
        assert!(
            found[0].2.starts_with("`store.Cat` is a type"),
            "{found:#?}"
        );
    }
}

#[test]
fn what_markup_or_a_command_names_is_no_value() {
    no_value(
        "let c = Card",
        "Card",
        "a view",
        "use `Card` as a view is used, or name a value",
    );
    no_value(
        "let e = Barked",
        "Barked",
        "an event",
        "use `Barked` as an event is used, or name a value",
    );
}

/// A predicate is whether it holds, where a page reads it (`{#if SignedIn}`).
#[test]
fn a_predicate_is_a_value() {
    let mut all = std_files();
    let src = "module p

predicate SignedIn() says \"You are signed out.\"

session page Home() {
    route     \"/\"
    placement origin
    cache     private

    view {
        <title>Home</title>
        <main>
            {#if SignedIn}<p hidden={!SignedIn}>Hello</p>{/if}
        </main>
    }
}
";
    all.push(("p.pw".to_string(), src.to_string()));
    let found: Vec<_> = check_sources(&all)
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

/// What names a value, and what is told by another rule.
#[test]
fn what_names_a_value_is_one() {
    clean("let d = Dog { age: a, name: \"Rex\" }\n    h(d)");
    clean("let d = Dog(1, \"Rex\")\n    h(d)");
    clean("let m = Calm\n    if m == Mood.Loud { }");
    clean("let m = t.Calm");
    clean("let k = g\n    k(a)");
    // A binding of a type's name is the binding.
    clean("let Dog = a\n    g(Dog)");
    // A case its type does not have is the typer's, once.
    let found = said("let m = Mood.Nope");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "PW0608");
    // And a name nothing declares is still that.
    let found = said("h(Dgo)");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "PW0021");
}
