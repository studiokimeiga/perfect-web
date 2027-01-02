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
     type Held = Held { t: Tok, n: String }\n\
     type Ref<T> = Ref { id: String }\n\
     type Many<T> = Many { all: List<T> }\n\
     type Stage<T> = Idle | Busy(Int)\n\
     type Turn<T> = Mine1 | Yours1\n\
     opaque type Feed<T> = String\n\
     type Makes<T> = Makes { make: fn() -> T, next: Option<Makes<T>> }\n\
     type Two<A, B> = Two { a: A, b: B }\n\
     type Reads = Reads { read: fn() -> Creds, n: Int }\n\n\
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
     fn uses(l: fn(Creds) -> (), c: Creds) -> () !{} { l(c) }\n\
     fn wrap(c: Creds) -> Option<Creds> !{} { Some(c) }\n\
     fn tag<T>(r: Ref<T>) -> () !{ log<Public> } { log.public(r.id) }\n\
     fn none<T>(o: Option<T>) -> Bool !{} { o == None }\n\
     fn named(c: Creds) -> String !{} { c.name }\n\
     fn run<T>(make: fn() -> T, then: fn(T) -> ()) -> () !{} { then(make()) }\n\
     fn find_by<T, K>(xs: List<T>, key: fn(T) -> K, k: K) -> Option<T> !{} {\n\
     \x20   List.find(xs, fn(x) { key(x) == k })\n}\n\n";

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
        ("p: Pair<Creds>", "p", "Pair<Creds>", "a.key", "p.a.name"),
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
fn a_type_holds_only_what_a_value_of_it_may() {
    // What `T` is says nothing of a value none of whose parts is a `T`, or
    // only a function of it.
    let log = "log.public(r)";
    for (params, ty, path) in [
        ("r: Pair<Creds>", "Pair<Creds>", "a.key"),
        (
            "r: Two<Ref<Creds>, Creds>",
            "Two<Ref<Creds>, Creds>",
            "b.key",
        ),
        ("r: Many<Creds>", "Many<Creds>", "all.key"),
        // What an opaque type is made of says nothing of what it gives: a
        // `Stream<Post>` is a `String`, and a sequence of `Post`s.
        ("r: Feed<Creds>", "Feed<Creds>", "key"),
    ] {
        beside(params, log, "r", &a(ty, path), "1");
    }
    for kept in [
        "Ref<Creds>",
        "Makes<Creds>",
        "List<Ref<Creds>>",
        "Two<Int, Ref<Creds>>",
        "Stage<Creds>",
        "Turn<Creds>",
        "Feed<String>",
    ] {
        assert_eq!(told(&format!("r: {kept}"), log), [""; 0], "{kept}");
        let shown = told(&format!("r: {kept}"), "show(r)");
        assert_eq!(shown, [""; 0], "{kept}");
    }
    assert_eq!(told("r: Ref<Creds>", "tag(r)"), [""; 0]);
}

#[test]
fn what_is_known_of_a_type_is_asked() {
    let creds = a("Creds", "key");
    let c = "c: Creds";
    // The error `Ok(c)` might be is nowhere said, and the `Creds` in it is.
    let some = format!("{SOME} in `key`");
    beside(
        c,
        "log.public(Ok(c))",
        "Ok(c)",
        &some,
        "log.public(Ok(c.name))",
    );
    beside(
        c,
        "let get = fn() { c }\n log.public(get())",
        "get()",
        &creds,
        "let get = fn() { c.name }\n log.public(get())",
    );
    beside(
        c,
        "run(fn() { c }, log.public)",
        "fn() { c }",
        &creds,
        "run(fn() { c.name }, log.public)",
    );
    // `x |> f` is `f(x)`, and not `f`.
    beside(
        c,
        "c |> wrap |> log.public",
        "c |> wrap",
        &a("Option<Creds>", "key"),
        "c |> named |> log.public",
    );
    // A call of what a field holds is what that gives, and not the field.
    beside(
        "r: Reads",
        "log.public(r.read())",
        "r.read()",
        &creds,
        "log.public(r.read)",
    );
    // In a function of any `T`, a type that says more than `T`.
    let each = |log: &str| {
        let f = format!(
            "fn every<T>(xs: List<Two<Creds, T>>) -> () !{{ log<Public> }} {{ for x in xs {{ \
             log.public({log}) }} }}"
        );
        count(&f, "PW5006")
    };
    assert_eq!((each("x"), each("x.a.name")), (1, 0));
}

#[test]
fn a_function_with_no_body_answers_for_nothing_it_is_given() {
    let host = |given: &str| {
        let f = format!(
            "fn audit(c: Creds) -> () !{{ log<Public> }}\n    host \"audit\"\n\
             fn hand<F>(c: Creds, f: F) -> () !{{}}\n    host \"hand\"\n\
             fn go(c: Creds) -> () !{{ log<Public> }} {{ {given} }}"
        );
        count(&f, "PW5006")
    };
    assert_eq!((host("audit(c)"), host("note(c)")), (1, 0));
    assert_eq!((host("uses(audit, c)"), host("uses(note, c)")), (1, 0));
    // Nor says what it does with one it is given beside a function.
    assert_eq!((host("hand(c, log.public)"), host("hand(c, note)")), (1, 0));
}

#[test]
fn a_function_that_answers_one_that_logs_any_says_so() {
    beside(
        "c: Creds",
        "let pick = fn(n) { log.public }\n let f = pick(1)\n f(c)",
        "c",
        &a("Creds", "key"),
        "let pick = fn(n) { note }\n let f = pick(1)\n f(c)",
    );
}

#[test]
fn one_that_says_what_it_is_given_answers_for_what_it_gives_on() {
    let c = "c: Creds";
    beside(
        c,
        "fn tell(d: Creds, out) { out(d) }\n tell(c, log.public)",
        "tell",
        SOME,
        "fn tell(d: Creds, out) { out(d.name) }\n tell(c, log.public)",
    );
    beside(
        c,
        "fn tell<T>(d: T, out) { out(d) }\n tell(c, log.public)",
        "c",
        &a("Creds", "key"),
        "fn tell<T>(d: T, out) { out(d) }\n tell(c.name, log.public)",
    );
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
    // By what it compares of them, and not by what it is given beside.
    let found = |key: &str, by: &str| format!("find_by([a], fn(x) {{ {key} }}, {by}) == None");
    decided(&found("x", "b"));
    kept(&found("x.name", "b.name"));
    // By all it is given, where what it compares is not known.
    let (each, by) = (
        "fn eq(x, y) { x == y }",
        "fn eq(x: Creds, y: Creds) { x.name == y.name }",
    );
    let after = |first: &str, by: &str| {
        let found = told(
            two,
            &format!("{first}\n if {by} {{ log.public(\"same\") }}"),
        );
        found.len()
    };
    assert_eq!((after(each, "eq(a, b)"), after(by, "eq(a, b)")), (1, 0));
    let found = "find_by([a], pick, pick(b)) == None";
    let (all, part) = (
        "fn pick(d: Creds) { d }",
        "fn pick(d: Creds) -> String { d.name }",
    );
    assert_eq!((after(all, found), after(part, found)), (1, 0));
    // One written in a function of any `T` compares what its text says, and
    // that function's caller is the one who says what `T` is.
    let within = |by: &str| {
        let f = format!(
            "fn of<T>(x: T, y: T, c: Creds) -> () !{{ log<Public> }} {{\n    let eq = fn(d: Creds) {{ \
             {by} }}\n    if eq(c) {{ log.public(\"same\") }}\n}}"
        );
        count(&f, "PW5006")
    };
    assert_eq!((within("d == d"), within("x == y")), (1, 0));
    // What is the same as nothing has nothing in it, and what is not, something.
    decided("also(Some(a), Some(b))");
    let (some, none) = ("let kept = Some(b)", "let kept = None");
    let kept_as = "Some(a) == kept";
    assert_eq!((after(some, kept_as), after(none, kept_as)), (1, 0));
    kept("none(Some(a))");
    decided("Some(a) == Some(b)");
    kept("Some(a) == None");
    decided("[a] == [b]");
    kept("[a] == []");
    decided("Shape.Has(a) == Shape.Has(b)");
    kept("Shape.Has(a) == Shape.Empty");
    kept("Shape.Has(a) == Empty");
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
    // One that answers a session's value is that session's, as the value is.
    assert_eq!(
        (
            query("f: fn() -> Session<SessionId>", "Bool", "f() == f()"),
            query("f: fn() -> Int", "Bool", "f() == f()")
        ),
        (1, 0)
    );
    // And where the value is an opaque type made of one.
    let opaque = |of: &str| {
        let q = format!(
            "opaque type Ticket = {of}\nquery Q(f: fn() -> Ticket) -> Bool !{{}} {{ cache shared\n \
             f() == f() }}"
        );
        count(&q, "PW5001")
    };
    assert_eq!((opaque("Session<SessionId>"), opaque("String")), (1, 0));
}

#[test]
fn what_fills_a_shared_cache_may_be_named_and_not_called() {
    let filled = |by: &str| {
        let q = format!(
            "fn mine(n: Int) -> Int !{{ session.read }} {{ let s = context.current_session()\n n }}\n\
             fn theirs(n: Int) -> Int !{{ session.read }} {{ n }}\n\
             type Mines = Mines {{ mine: Int }}\n\
             subscription Q(ns: List<Int>) -> List<Int> !{{ session.read }}\n    cache shared\n\
             {{ {by} }}"
        );
        count(&format!("import context\n{q}"), "PW5001")
    };
    assert_eq!(
        (filled("List.map(ns, mine)"), filled("List.map(ns, theirs)")),
        (1, 0)
    );
    assert_eq!(filled("[mine(1)]"), 1);
    // Or read from a value of the type it takes first.
    assert_eq!(
        (
            filled("let n = List.length(ns)\n [n.mine]"),
            filled("let n = List.length(ns)\n [n.theirs]")
        ),
        (1, 0)
    );
    assert_eq!(
        (
            filled("let s = context.current_session\n ns"),
            filled("let s = List.reverse\n ns")
        ),
        (1, 0)
    );
    // A field is no function that has its name.
    assert_eq!(filled("let r = Mines { mine: 1 }\n [r.mine]"), 0);
}

/// The host finds a user by the session (ADR-0481), and a function's own types may
/// say whose it read: by what each is. An order says whose its buyer is, and nothing
/// of whose session was read, which is the session's then.
#[test]
fn who_is_in_what_the_host_is_given_says_nothing_of_whose_it_reads() {
    let kept = |row: &str| {
        count(
            &format!(
                "import capability.{{ User, UserId }}\n\
                 type Order = Order {{ buyer: User<UserId>, n: Int }}\n\
                 fn sum(os: List<Order>) -> Int !{{ {row} }}\n    host \"store:data/orders#sum\"\n\
                 query Q(n: Int) -> Int !{{ {row} }} {{ cache shared\n sum([]) }}"
            ),
            "PW5001",
        )
    };
    assert_eq!(
        (kept("session.read"), kept("database.read<Orders>")),
        (1, 0)
    );
}

#[test]
fn a_shared_key_covers_what_it_gives_and_nothing_else() {
    let asked = |params: &str, key: &str, made: &str| {
        let q = format!(
            "import context\nimport capability.{{ Organization, OrganizationId }}\n\
             type Tenant = Tenant {{ org: Organization<OrganizationId>, n: Int }}\n\
             type Each = Of(Tenant) | And(Each, Each)\n\
             opaque type Tenancy = Organization<OrganizationId>\n\
             fn price(o: Organization<OrganizationId>, n: Int) -> Int !{{}} {{ price(o, n) }}\n\
             fn total(t: Tenant) -> Int !{{}} {{ t.n }}\n\
             query Q({params}) -> {made} }}"
        );
        count(
            &q.replace("KEY", &format!("cache shared\n    key {key}")),
            "PW5004",
        )
    };
    let mine = "Int !{ session.read }\n    KEY\n{ price(context.current_organization(), 1)";
    let given = "Int !{}\n    KEY\n{ 1";
    // Whoever reads it, a value of it in the key is that value: two readers
    // who give it two tenants have two keys. And what is read beside it is
    // the reader's own tenant's, which a supplier in the key does not say.
    for ty in [
        "Organization<OrganizationId>",
        "Tenant",
        "Tenancy",
        "Each",
        "Option<Tenant>",
        "List<Tenant>",
        "Result<Int, Tenant>",
    ] {
        let asked = |key: &str, made: &str| asked(&format!("t: {ty}, n: Int"), key, made);
        assert_eq!((asked("t", mine), asked("t", given)), (1, 0), "{ty}");
        assert_eq!(
            (asked("n", given), asked("t, organization", mine)),
            (1, 0),
            "{ty}"
        );
    }
    // What a function it calls takes, it gives that function.
    let called = "Int !{}\n    KEY\n{ total(t)";
    assert_eq!(
        (
            asked("t: Tenant", "n", called),
            asked("t: Tenant", "t", called)
        ),
        (1, 0)
    );
    // One tenant in the key is not the other one.
    let two = "a: Tenant, b: Tenant";
    assert_eq!((asked(two, "b", given), asked(two, "a, b", given)), (1, 0));
    // The answer is of the tenant it was given, and of no other.
    let theirs = "Organization<OrganizationId> !{}\n    KEY\n{ t.org";
    let other = "Organization<OrganizationId> !{ session.read }\n    KEY\n{ \
                 context.current_organization()";
    assert_eq!(
        (
            asked("t: Tenant", "t", other),
            asked("t: Tenant", "t", theirs)
        ),
        (1, 0)
    );
}

/// `query Q({given}, n: Int)`, a shared one, whose answer is `makes`, with `key {key}`: how
/// often it is told that its key leaves an organization out.
fn an_organization_is_left_out(given: &str, key: &str, makes: &str) -> usize {
    what_a_key_leaves_out(given, key, makes).len()
}

/// The same, as it is told.
fn what_a_key_leaves_out(
    given: &str,
    key: &str,
    makes: &str,
) -> Vec<pw_core::diagnostics::Diagnostic> {
    let src = format!(
        "module t\n\nimport context\nimport capability.{{ Organization, OrganizationId }}\n\
         type Bill = Bill {{ to: Organization<OrganizationId>, n: Int }}\n\
         type Asks = Asks {{ who: fn() -> Organization<OrganizationId> }}\n\
         type Other = Other(String)\n\
         opaque type Tenancy = Organization<OrganizationId>\n\
         let ours = context.current_organization()\n\
         fn bill(o: Organization<OrganizationId>) -> Bill !{{}}\n\
         fn again(b: Bill) -> Bill !{{}}\n\
         fn mine(o: Organization<OrganizationId>) -> Bill !{{ session.read }}\n\
         fn someones() -> Bill !{{}}\n\
         fn rate(o: Organization<OrganizationId>) -> Int !{{}}\n\
         fn owed(b: Bill) -> Int !{{}}\n\
         fn my_rate(o: Organization<OrganizationId>) -> Int !{{ session.read }}\n\
         fn by_my_rate(o: Organization<OrganizationId>) -> Int !{{ session.read }} {{\n\
         \x20   my_rate(o) + 1\n}}\n\
         fn family(o: Organization<OrganizationId>) -> Int !{{ session }}\n\
         fn note(o: Organization<OrganizationId>) -> () !{{ session.read }}\n\
         fn said(o: Organization<OrganizationId>) -> Int !{{ session.read }} {{ rate(o) }}\n\
         fn partner(o: Organization<OrganizationId>) -> Organization<Other> !{{}}\n\
         fn worth(o: Organization<Other>) -> Int !{{}}\n\
         fn find<T>(id: String) -> Option<T> !{{}}\n\
         fn asks() -> Asks !{{}}\n\
         fn of_it(o: Organization<OrganizationId>) -> Int !{{}} {{ bill(o).n }}\n\
         fn beside(o: Organization<OrganizationId>) -> Int !{{}} {{ rate(o) + someones().n }}\n\
         fn third(o: Organization<OrganizationId>) -> Int !{{}} {{ second(o) }}\n\
         fn second(o: Organization<OrganizationId>) -> Int !{{}} {{ first(o) }}\n\
         fn first(o: Organization<OrganizationId>) -> Int !{{}} {{ rate(o) + someones().n }}\n\
         fn held(t: Tenancy) -> Int !{{}}\n\
         fn of_mine(n: Int) -> Int !{{ session.read }} {{\n\
         \x20   rate(context.current_organization()) + n\n}}\n\
         fn by(f: fn(Organization<OrganizationId>) -> Bill, o: Organization<OrganizationId>)\
         \x20-> Int !{{}} {{ f(o).n }}\n\
         query Q({given}, n: Int) -> Int !{{ session }}\n    \
         cache shared\n    key {key}\n{{ {makes} }}"
    );
    let found = check_sources(&sources(&src)).into_iter();
    let mine = found.filter(|(path, _)| path == "t.pw");
    let mut mine: Vec<_> = mine.flat_map(|(_, ds)| ds).collect();
    let codes: Vec<_> = mine.iter().map(|d| d.code).collect();
    // A parameter that is left out of the key and read is told by PW0336 as well.
    let other = codes.iter().find(|c| !["PW5004", "PW0336"].contains(c));
    assert_eq!(other, None, "{given}, key {key}: {makes}: {codes:?}");
    mine.retain(|d| d.code == "PW5004");
    mine
}

/// `org` in a key tells apart what is made of that `org`. Whose value a function answers
/// that was given none, or that reads who is asking, it does not say.
#[test]
fn an_organization_in_a_key_stands_for_itself_alone() {
    let told = an_organization_is_left_out;
    let org = "x: Organization<OrganizationId>";
    for (makes, left_out) in [
        ("bill(x).n", 0),
        ("of_it(x)", 0),
        ("again(bill(x)).n", 0),
        ("by(bill, x)", 0),
        ("rate(x)", 0),
        // It answers nothing, so nothing of who asked is in the answer.
        ("{\n    note(x)\n    rate(x)\n}", 0),
        // Its row says more than it does, and what it does is there to read.
        ("said(x)", 0),
        ("if n == 0 { rate(x) } else { Q(x, n - 1) }", 0),
        ("worth(partner(x))", 0),
        ("bill(context.current_organization()).n", 1),
        ("mine(x).n", 1),
        ("rate(x) + of_mine(n)", 1),
        ("by(mine, x)", 1),
        ("someones().n", 1),
        ("beside(x)", 1),
        // Each of these is written above the one that it calls.
        ("third(x)", 1),
        // Its answer is a number, which says nothing of whose it is.
        ("my_rate(x)", 1),
        ("by_my_rate(x)", 1),
        ("family(x)", 1),
        ("if x == context.current_organization() { 1 } else { 2 }", 1),
    ] {
        assert_eq!(told(org, "x", makes), left_out, "{makes}");
        // Left out of the key, each is told; and the reader's own in it is enough
        // beside it.
        assert_eq!(told(org, "n", makes), 1, "{makes}");
        assert_eq!(told(org, "x, organization", makes), 0, "{makes}");
    }
}

/// A parameter is no reader's own for being called `organization`.
#[test]
fn a_parameter_called_organization_is_a_parameter() {
    let told = an_organization_is_left_out;
    for given in ["Organization<OrganizationId>", "Bill", "String"] {
        let given = format!("organization: {given}");
        let theirs = "bill(context.current_organization()).n";
        assert_eq!(told(&given, "organization", theirs), 1, "{given}");
        assert_eq!(told(&given, "organization", "n"), 0, "{given}");
    }
    let given = "organization: Organization<OrganizationId>";
    assert_eq!(told(given, "organization", "rate(organization)"), 0);
}

/// In the key, `organization` is that parameter. So what to do is not to add the word alone.
#[test]
fn who_has_a_parameter_called_organization_is_told_to_name_it_something_else() {
    let theirs = "bill(context.current_organization()).n";
    let repair = |given: &str, key: &str| {
        let told = what_a_key_leaves_out(given, key, theirs);
        let repairs = told.into_iter().flat_map(|d| d.repairs);
        Vec::from_iter(repairs.map(|r| r.description))
    };
    let add = "add organization to the key, or make the cache private";
    let first = "give the parameter `organization` another name, then ";
    for key in ["organization", "n"] {
        assert_eq!(repair("organization: Bill", key), [format!("{first}{add}")]);
    }
    assert_eq!(repair("x: Bill", "x"), [add]);
}

/// Two organizations of two kinds are one thing that the key leaves out.
#[test]
fn what_a_key_leaves_out_is_said_once() {
    let makes =
        "rate(ours()) + worth(partner(ours()))".replace("ours()", "context.current_organization()");
    let told = what_a_key_leaves_out("x: Int", "n", &makes);
    let said: Vec<_> = told.iter().map(|d| d.message.as_str()).collect();
    assert!(
        said.len() == 1 && said[0].ends_with("but its shared cache key omits organization"),
        "{said:?}"
    );
}

/// Of a record in the key that has an organization in it, more is asked: no function that
/// has to do with one may be read beside it, but to be given the record. It is the only way
/// that these, which are not followed, are told.
#[test]
fn a_record_in_a_key_covers_less_than_an_organization() {
    let told = an_organization_is_left_out;
    for (makes, left_out) in [
        ("x.n", 0),
        ("owed(x)", 0),
        ("owed(x) + rate(ours)", 1),
        (
            "{\n    let b: Option<Bill> = find(\"b\")\n    \
             match b { Some(k) => rate(k.to), None => owed(x), }\n}",
            1,
        ),
        ("owed(x) + rate(asks().who())", 1),
        // This one is made of the record alone, and is told as well.
        ("rate(x.to)", 1),
    ] {
        assert_eq!(told("x: Bill", "x", makes), left_out, "{makes}");
        assert_eq!(told("x: Bill", "x, organization", makes), 0, "{makes}");
    }
    // So has a type that is made of one.
    assert_eq!(told("x: Tenancy", "x", "held(x)"), 0);
    assert_eq!(told("x: Tenancy", "x", "held(x) + rate(ours)"), 1);
    let both = "x: Bill, o: Organization<OrganizationId>";
    assert_eq!(told(both, "x, o", "owed(x) + rate(o)"), 0);
}

/// `!{ session }` reads the session as `!{ session.read }` does.
#[test]
fn a_row_that_names_the_family_reads_the_session() {
    for (row, told) in [("session", 1), ("session.read", 1), ("database.read", 0)] {
        let src = format!(
            "fn basket() -> Int !{{ {row} }}\n\
             query Q(n: Int) -> Int !{{ {row} }}\n    cache shared\n    key n\n{{ basket() + n }}"
        );
        assert_eq!(count(&src, "PW5001"), told, "{row}");
    }
}

#[test]
fn a_deep_chain_of_opaque_types_is_read_once() {
    // Each is made of two of the one below it, which was read once for each
    // way down to it.
    let mut chain = "opaque type T0 = Secret<Payments>\n".to_string();
    for i in 1..40 {
        let below = i - 1;
        chain += &format!("opaque type T{i} = Two<T{below}, T{below}>\n");
    }
    let asked = |ty: &str| {
        let go = format!("fn go(t: {ty}) -> () !{{ log<Public> }} {{ log.public(t) }}");
        count(&format!("{chain}{go}"), "PW5006")
    };
    assert_eq!((asked("T39"), asked("Int")), (1, 0));
    // Each gives the one below it two of its own `T`, and the last is refused
    // without a word on where in it the secret is.
    let mut chain = "type R0<T> = R0 { a: T }\n".to_string();
    for i in 1..30 {
        chain += &format!("type R{i}<T> = R{i} {{ a: R{}<Two<T, T>> }}\n", i - 1);
    }
    let asked = |ty: &str| {
        let go = format!("fn go(t: {ty}) -> () !{{ log<Public> }} {{ log.public(t) }}");
        count(&format!("{chain}{go}"), "PW5006")
    };
    assert_eq!((asked("R29<Creds>"), asked("R29<Int>")), (1, 0));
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
    // What the handler reads of it is left, and not the rest.
    assert_eq!(
        (
            page("c: Creds", "c.key", "Secret<Payments>"),
            page("c: Creds", "c.name", "String")
        ),
        (1, 0)
    );
    assert_eq!(
        (
            page("o: Outer", "o.inner", "Creds"),
            page("o: Outer", "o.inner.name", "String")
        ),
        (1, 0)
    );
    // A function of it read as its member is what that function makes.
    let member = |read: &str| {
        let p = format!(
            "fn who(m: Mine) -> String !{{}} {{ \"{{m.s}}\" }}\nfn size(m: Mine) -> String !{{}} {{ \
             \"{{m.n}}\" }}\ncommand Send(it: String) -> () !{{}} {{ () }}\n\
             view V(m: Mine) {{ <button type=\"button\" on:press={{() => {{ Send(m.{read}) }}}}>\
             \"x\"</button> }}\npage P(m: Mine) {{\n    view {{ <div><V m={{m}} /><button \
             type=\"button\" on:press={{() => {{ Send(m.{read}) }}}}>\"x\"</button></div> }}\n}}"
        );
        count(&p, "PW5007")
    };
    assert_eq!((member("who"), member("size")), (3, 0));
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
    // One that does not say of what type it is given: what it is given says.
    let any = |ty: &str| {
        let p = format!(
            "view V(it) {{ <button type=\"button\" on:press={{() => {{ log.public(it) }}}}>\"x\"\
             </button> }}\npage P(c: {ty}) {{\n    view {{ <V it={{c}} /> }}\n}}"
        );
        count(&p, "PW5007")
    };
    assert_eq!((any("Creds"), any("Plain")), (1, 0));
    // Which reads a part of it, in a view inside the one it is given to.
    let part = |read: &str, ty: &str| {
        let p = format!(
            "command Send(it: {ty}) -> () !{{}} {{ () }}\n\
             view In(it: Creds) {{ <button type=\"button\" on:press={{() => {{ Send(it.{read}) }}}}>\
             \"x\"</button> }}\nview V(o: Outer) {{ <In it={{o.inner}} /> }}\n\
             page P(o: Outer) {{\n    view {{ <V o={{o}} /> }}\n}}"
        );
        count(&p, "PW5007")
    };
    assert_eq!(
        (part("key", "Secret<Payments>"), part("name", "String")),
        (3, 0)
    );
}

/// What is in a value of a type that is applied to something is what that makes it: a
/// `Scoped<SessionId>` has this session's value in it, and the page of a session may leave
/// that, as it may leave a `Mine`.
#[test]
fn what_is_in_a_value_is_read_under_what_its_type_is_applied_to() {
    let page = |ty: &str| {
        let types = "type Other = Other(String)\n\
             type Scoped<S> = Scoped { session: Session<S>, n: Int }\n\
             type Of<S> = Of(Session<S>) | No\n\
             type Far<S> = Far { near: List<Scoped<S>> }\n\
             type Both<S, T> = Both { a: Scoped<S>, b: Scoped<T> }\n\
             type Chain<S> = Chain { s: Session<S>, next: Option<Chain<S>> }\n\
             type Deep<S> = Deep { s: Session<SessionId>, next: Option<Deep<List<S>>> }\n\
             type After<S> = After { last: Creds, next: Option<After<List<S>>> }\n\
             type Worse<S> = Worse { next: Option<Worse<List<S>>>, s: Session<S> }\n\
             opaque type Kept<S> = Session<S>\n\
             opaque type Pairs<S, T> = Two<Kept<S>, Kept<T>>\n";
        let src = format!(
            "{types}command Send(it: {ty}) -> () !{{}} {{ () }}\n\
             session page P(m: {ty}) {{\n    view {{ <button type=\"button\" \
             on:press={{() => {{ Send(m) }}}}>\"x\"</button> }}\n}}"
        );
        count(&src, "PW5007")
    };
    let mut wrong = Vec::new();
    for (ty, told) in [
        ("Mine", 0),
        ("Session<SessionId>", 0),
        ("Scoped<SessionId>", 0),
        ("Scoped<Other>", 1),
        ("Of<SessionId>", 0),
        ("Of<Other>", 1),
        ("Far<SessionId>", 0),
        ("Far<Other>", 1),
        ("Both<SessionId, SessionId>", 0),
        ("Both<SessionId, Other>", 1),
        ("Both<Other, SessionId>", 1),
        ("Pair<Scoped<SessionId>>", 0),
        ("Pair<Scoped<Other>>", 1),
        ("Chain<SessionId>", 0),
        ("Chain<Other>", 1),
        ("Kept<SessionId>", 0),
        ("Kept<Other>", 1),
        ("Pairs<SessionId, SessionId>", 0),
        ("Pairs<SessionId, Other>", 1),
        ("Pairs<Other, SessionId>", 1),
        // Each holds one of itself at another type, and has no end of those.
        ("Deep<Int>", 0),
        ("Worse<SessionId>", 1),
        ("After<Int>", 1),
    ] {
        if page(ty) != told {
            wrong.push(ty);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_manifest_is_told_where_in_it_the_private_value_is() {
    let src = format!(
        "{DECLARED}command Send(it: Outer) -> () !{{}} {{ () }}\npage P(o: Outer) {{\n    view {{ \
         <button type=\"button\" on:press={{() => {{ Send(o) }}}}>\"x\"</button> }}\n}}\n"
    );
    let found = check_sources(&sources(&src)).into_iter();
    let found = found
        .filter(|(path, _)| path == "t.pw")
        .flat_map(|(_, ds)| ds);
    let why: Vec<String> = found
        .filter(|d| d.code == "PW5007")
        .filter_map(|d| d.explanation)
        .collect();
    assert!(
        why.len() == 1 && why[0].contains("`o.inner.key` is `Secret<Payments>`"),
        "{why:?}"
    );
}

#[test]
fn a_subscription_kept_longer_than_its_page_is_refused_however_it_is_spelled() {
    let kept = |by: &str, scope: &str| {
        let src = format!(
            "subscription Tick(n: Int) -> Int !{{}} {{ n }}\ncomponent C(n: Int) {{\n    \
             let t = {by} Tick(n) {{ scope {scope} }}\n    view {{ <p>{{t}}</p> }}\n}}"
        );
        count(&src, "PW2004")
    };
    for by in ["subscription", "subscribe"] {
        assert_eq!(
            (kept(by, "application"), kept(by, "component")),
            (1, 0),
            "{by}"
        );
    }
}

#[test]
fn a_handler_is_told_what_is_in_what_a_page_read() {
    let page = |log: &str| {
        let src = format!(
            "{DECLARED}fn kept(id: String) -> Creds !{{}} {{ kept(id) }}\n\
             query Cart(id: String) -> Creds !{{}} {{ kept(id) }}\n\
             component Card(id: String) {{\n    let c = query Cart(id)\n    view {{ <button type=\"button\" on:press={{() => {{ \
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
