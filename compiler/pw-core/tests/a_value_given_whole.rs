//! **A value given whole gives what is in it.**
//!
//! A record with a secret in it is no secret: `c.name` of a
//! `Creds { key: Secret<Payments>, name: String }` may be logged. A public log
//! given `c` writes both. Until 2026-12-30 what a value *is* was asked and what
//! is in it was not, so each program told something here checked clean, but for
//! those whose log is given what a call made of a secret.
//!
//! Each case has beside it one as near to it as can be that tells nothing.

use pw_core::check::check_sources;

fn sources(src: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for d in ["packages/pw-std", "packages/pw-platform-web"] {
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(d))
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        paths.sort();
        for p in paths {
            let text = std::fs::read_to_string(&p).expect("read");
            out.push((p.display().to_string(), text));
        }
    }
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

const DECLARED: &str = "module t\n\nimport log\nimport List\nimport secrets.{ payments }\n\
     import capability.{ Payments, Public, Secret, Session, SessionId }\n\n\
     type Creds = Creds { key: Secret<Payments>, name: String }\n\
     type Plain = Plain { key: String, name: String }\n\
     type Outer = Outer { inner: Creds, n: Int }\n\
     type Pair<A> = Pair { a: A, n: Int }\n\
     type Shape = Has(Creds) | Empty\n\
     type Rose = Rose { c: Creds, kids: List<Rose> }\n\
     type Loads = Loads { load: fn() -> Secret<Payments>, n: Int }\n\
     type Mine = Mine { s: Session<SessionId>, n: Int }\n\
     opaque type Tok = Secret<Payments>\n\
     opaque type Wrap = Creds\n\
     type Held = Held { t: Tok, n: String }\n\n\
     fn make() -> Creds !{ secret<Payments> } { Creds { key: payments(), name: \"a\" } }\n\
     fn note(c: Creds) -> () !{ log<Public> } { log.public(c.name) }\n\
     fn show<T>(x: T) -> () !{ log<Public> } { log.public(x) }\n\
     fn same<T>(a: T, b: T) -> Bool !{} { a == b }\n\
     fn also<T>(a: T, b: T) -> Bool !{} { same(a, b) }\n\
     fn by<T>(a: T, b: T, eq: fn(T, T) -> Bool) -> Bool !{} { eq(a, b) }\n\
     fn two_of<T>(xs: List<T>) -> Bool !{} { List.length(xs) == 2 }\n\
     fn give<T>(f: fn(T) -> (), t: T) -> () !{} { f(t) }\n\
     fn one<T, U>(f: fn(T) -> (), t: T, u: U) -> () !{} { f(t) }\n\
     fn with(f: fn(Creds) -> (), c: Creds) -> () !{ log<Public> } { f(c) }\n\
     fn both(f: fn(Creds) -> (), g: fn(String) -> (), c: Creds) -> () !{} { f(c)\n g(c.name) }\n\
     fn each(c: Creds, xs: List<String>, f: fn(String) -> ()) -> () !{} { let u = List.map(xs, f)\n () }\n\
     fn uses(l: fn(Creds) -> (), c: Creds) -> () !{} { l(c) }\n\n";

/// What `fn go(params)` with `body` is told, each by the text it points at.
fn told(params: &str, body: &str) -> Vec<String> {
    let src = format!("{DECLARED}fn go({params}) -> () !{{ log<Public> }} {{ {body} }}\n");
    check_sources(&sources(&src))
        .into_iter()
        .filter(|(path, _)| path == "t.pw")
        .flat_map(|(_, ds)| ds)
        .map(|d| format!("{} `{}` {}", d.code, &src[d.primary_span], d.message))
        .collect()
}

/// `leaks` is told one thing, at `at`, that says `what`; `keeps` nothing.
fn beside(params: &str, leaks: &str, at: &str, what: &str, keeps: &str) {
    let expected = format!("PW5006 `{at}` cannot log a whole {what}");
    assert_eq!(told(params, leaks), [expected], "{leaks}");
    assert_eq!(told(params, keeps), [""; 0], "{keeps}");
}

/// What is said of a whole `ty` with the payments' secret at `path`.
fn a(ty: &str, path: &str) -> String {
    format!("`{ty}` at privacy level `Public`: it holds a `Secret<Payments>` value in `{path}`")
}

/// And where no type says where the secret is.
const SOME: &str = "value at privacy level `Public`: it holds a `Secret<Payments>` value";

#[test]
fn a_record_gives_its_fields() {
    let log = |x: &str| format!("log.public({x})");
    for (params, whole, ty, path, part) in [
        ("c: Creds", "c", "Creds", "key", "c.name"),
        ("o: Outer", "o", "Outer", "inner.key", "o.inner.name"),
        ("o: Outer", "o.inner", "Creds", "key", "o.n"),
        ("o: Option<Creds>", "o", "Option<Creds>", "key", "1"),
        (
            "xs: List<Creds>",
            "xs",
            "List<Creds>",
            "key",
            "List.length(xs)",
        ),
        ("p: Pair<Creds>", "p", "Pair<Creds>", "key", "p.a.name"),
        (
            "s: Shape",
            "s",
            "Shape",
            "Has.key",
            "match s { Has(c) => c.name, Empty => \"\", }",
        ),
        ("r: Rose", "r.kids", "List<Rose>", "c.key", "r.c.name"),
        ("w: Wrap", "w", "Wrap", "key", "1"),
        ("h: Held", "h", "Held", "t", "h.n"),
        ("c: Creds, p: Plain", "[c]", "List<Creds>", "key", "p"),
        (
            "c: Creds",
            "if c.name == \"a\" { c } else { c }",
            "Creds",
            "key",
            "if c.name == \"a\" { c.name } else { \"b\" }",
        ),
    ] {
        beside(params, &log(whole), whole, &a(ty, path), &log(part));
    }
    // Whoever's it is, and not a secret alone.
    let mine = "`Mine` at privacy level `Public`: it holds a `Session<SessionId>` value in `s`";
    beside("m: Mine", "log.public(m)", "m", mine, "log.public(m.n)");
    // A function is not called by being written.
    assert_eq!(told("l: Loads", "log.public(l)"), [""; 0]);
    assert_eq!(told("p: Pair<String>", "log.public(p)"), [""; 0]);
}

#[test]
fn an_opaque_type_is_what_it_is_made_of() {
    let secret = |at: &str| {
        format!("PW5006 `{at}` cannot log a `Secret<Payments>` value at privacy level `Public`")
    };
    assert_eq!(told("t: Tok", "log.public(t)"), [secret("t")]);
    assert_eq!(told("t: Tok", "log.public(\"{t}\")"), [secret("t")]);
    assert_eq!(told("h: Held", "log.public(h.t)"), [secret("h.t")]);
    assert_eq!(told("h: Held", "log.public(h.n)"), [""; 0]);
}

#[test]
fn what_takes_any_value_is_told_what_is_in_it() {
    let creds = a("Creds", "key");
    // Its own text says `T`, and what `T` is the call says.
    beside("c: Creds", "show(c)", "c", &creds, "show(c.name)");
    beside(
        "c: Creds",
        "c |> log.public",
        "c",
        &creds,
        "c.name |> log.public",
    );
    // One that says `Creds` answers for what of it is logged.
    beside("c: Creds", "show(c)", "c", &creds, "note(c)");
    let (xs, on) = ("xs: List<Creds>", "for x in xs { log.public(x) }");
    beside(xs, on, "x", &creds, "for x in xs { log.public(x.name) }");
    // A nested function's row is not written: its body says what it logs.
    beside(
        "c: Creds",
        "fn inner<T>(x: T) { log.public(x) }\n inner(c)",
        "c",
        &creds,
        "fn inner<T>(x: T) { log.public(1) }\n inner(c)",
    );
}

#[test]
fn a_function_value_that_takes_any_is_told_what_it_may_be_given() {
    let creds = a("Creds", "key");
    let map = |f: &str| format!("let u = List.map(xs, {f})\n ()");
    let xs = "xs: List<Creds>";
    beside(xs, &map("log.public"), "xs", &creds, &map("note"));
    let (leaks, keeps) = ("fn(x) { log.public(x) }", "fn(x) { log.public(x.name) }");
    beside(xs, &map(leaks), "x", &creds, &map(keeps));
    // By a binding, and by one of two.
    let c = "c: Creds";
    for (leaks, keeps) in [
        ("let f = log.public\n f(c)", "let f = note\n f(c)"),
        (
            "let f = fn(x) { log.public(x) }\n f(c)",
            "let f = fn(x: Creds) { log.public(x.name) }\n f(c)",
        ),
        (
            "let f = if c.name == \"a\" { note } else { log.public }\n f(c)",
            "let f = if c.name == \"a\" { note } else { note }\n f(c)",
        ),
    ] {
        beside(c, leaks, "c", &creds, keeps);
    }
    // What the callee says it calls it with.
    beside(
        c,
        "with(log.public, c)",
        "log.public",
        &creds,
        "with(note, c)",
    );
    beside(
        c,
        "both(log.public, log.public, c)",
        "log.public",
        &creds,
        "both(note, log.public, c)",
    );
    // Of its two parameters, the one it is called with.
    beside(
        c,
        "one(log.public, c, 1)",
        "c",
        &creds,
        "one(log.public, 1, c)",
    );
    let names = "c: Creds, xs: List<String>";
    beside(
        names,
        "with(log.public, c)",
        "log.public",
        &creds,
        "each(c, xs, log.public)",
    );
}

#[test]
fn a_function_that_gives_one_all_of_a_value_says_so() {
    let c = "c: Creds";
    for (leaks, at, keeps) in [
        // It says nothing of what it calls it with.
        (
            "let w = fn(f) { f(c) }\n w(log.public)",
            "w",
            "let w = fn(f) { f(c) }\n w(note)",
        ),
        (
            "let h = fn(l) { l(c) }\n give(h, log.public)",
            "h",
            "let h = fn(l) { l(c) }\n give(h, note)",
        ),
        (
            "let h = fn(l) { l(c) }\n give(h, log.public)",
            "h",
            "let h = fn(l) { l(c.name) }\n give(h, log.public)",
        ),
        // Nor of what it gives it.
        (
            "let w = fn(f) { f(log.public) }\n let h = fn(l) { l(c) }\n w(h)",
            "h",
            "let w = fn(f) { f(note) }\n let h = fn(l) { l(c) }\n w(h)",
        ),
        // Through one that passes it on.
        (
            "let h = fn(l) { with(l, c) }\n give(h, log.public)",
            "h",
            "let h = fn(l) { with(l, c) }\n give(h, note)",
        ),
    ] {
        beside(c, leaks, at, SOME, keeps);
    }
}

#[test]
fn whether_two_are_the_same_tells_what_is_in_them() {
    let two = "a: Creds, b: Creds";
    let decided = |by: &str| {
        let whole = format!("if {by} {{ log.public(\"same\") }}");
        let found = told(two, &whole);
        let what =
            "cannot log at privacy level `Public` where a `Secret<Payments>` value decides it";
        assert!(
            found.len() == 1 && found[0].contains(what),
            "{by}: {found:?}"
        );
    };
    let kept = |by: &str| {
        let part = format!("if {by} {{ log.public(\"same\") }}");
        assert_eq!(told(two, &part), [""; 0], "{by}");
    };
    decided("a == b");
    kept("a.name == b.name");
    // One that takes any compares what its caller gives it.
    decided("same(a, b)");
    kept("same(a.name, b.name)");
    decided("also(a, b)");
    kept("also(a.name, b.name)");
    decided("by(a, b, same)");
    kept("by(a, b, fn(x, y) { x.name == y.name })");
    decided("List.length(List.filter([a], fn(x) { x == b })) == 1");
    kept("List.length(List.filter([a], fn(x) { x.name == b.name })) == 1");
    kept("two_of([a, b])");
}

/// How many times the program `rest` is told `code`.
fn count(rest: &str, code: &str) -> usize {
    let found = check_sources(&sources(&format!("{DECLARED}{rest}\n"))).into_iter();
    let mine = found.filter(|(path, _)| path == "t.pw");
    mine.flat_map(|(_, ds)| ds)
        .filter(|d| d.code == code)
        .count()
}

#[test]
fn what_is_kept_for_everyone_is_kept_whole() {
    let query = |params: &str, ty: &str, value: &str| {
        let q = format!("query Q({params}) -> {ty} !{{}} {{ cache shared\n {value} }}");
        count(&q, "PW5001")
    };
    // Whose the answer is, by what its type says is in it.
    let again = |ty: &str| {
        let kept = format!("fn kept(id: String) -> {ty} !{{}} {{ kept(id) }}\n");
        count(
            &(kept + &format!("query Q(id: String) -> {ty} !{{}} {{ cache shared\n kept(id) }}")),
            "PW5001",
        )
    };
    assert_eq!((again("Mine"), again("Plain")), (1, 0));
    assert_eq!((again("Option<Mine>"), again("Option<Plain>")), (1, 0));
    // And by what it is given.
    assert_eq!(
        (
            query("m: Mine", "Int", "m.n"),
            query("m: Plain", "String", "m.name")
        ),
        (1, 0)
    );
    // A key it is given to use is not in its answer.
    assert_eq!(query("c: Creds", "String", "c.name"), 0);
}

#[test]
fn what_a_page_leaves_for_its_handlers_is_left_whole() {
    let page = |params: &str, sent: &str, ty: &str| {
        let p = format!(
            "command Send(it: {ty}) -> () !{{}} {{ () }}\n\
             page P({params}) {{\n    view {{ <button type=\"button\" on:press={{() => {{ \
             Send({sent}) }}}}>\"x\"</button> }}\n}}"
        );
        count(&p, "PW5007")
    };
    assert_eq!(
        (
            page("c: Creds", "c", "Creds"),
            page("c: Plain", "c", "Plain")
        ),
        (1, 0)
    );
    assert_eq!(
        (
            page("m: Mine", "m", "Mine"),
            page("m: Pair<Int>", "m", "Pair<Int>")
        ),
        (1, 0)
    );
    // Through a view whose handler it is.
    let through = |ty: &str| {
        let p = format!(
            "command Send(it: {ty}) -> () !{{}} {{ () }}\n\
             view V(it: {ty}) {{ <button type=\"button\" on:press={{() => {{ Send(it) }}}}>\"x\"\
             </button> }}\npage P(c: {ty}) {{\n    view {{ <V it={{c}} /> }}\n}}"
        );
        count(&p, "PW5007")
    };
    assert_eq!((through("Creds"), through("Plain")), (2, 0));
}

#[test]
fn a_handler_is_told_what_is_in_what_a_page_read() {
    let page = |log: &str| {
        let src = format!(
            "{DECLARED}query Cart(id: String) -> Creds !{{ secret<Payments> }} {{ make() }}\n\
             component Card(c: Creds) {{\n    view {{ <button type=\"button\" on:press={{() => {{ \
             log.public({log}) }}}}>\"x\"</button> }}\n}}\n"
        );
        let found = check_sources(&sources(&src)).into_iter();
        let mine = found
            .filter(|(path, _)| path == "t.pw")
            .flat_map(|(_, ds)| ds);
        mine.filter(|d| d.code == "PW5006").count()
    };
    assert_eq!((page("c"), page("c.name")), (1, 0));
}
