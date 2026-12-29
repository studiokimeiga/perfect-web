//! **A named argument is given to the parameter of its name** (ADR-0081).
//!
//! Until 2026-09-26 a call that named an argument related none of its
//! arguments to their parameters: a signature carried no parameter names. The
//! backend passed arguments in written order, so `g(b = 1, a = 10)` computed
//! `g(1, 10)`, and the labels carried a generic result's label from the
//! argument in the wrong place. Each test states one case, with a control;
//! `pw-conformance`'s `named_arguments.rs` runs the call.

use pw_core::check::check_sources;

fn program(src: &str) -> Vec<(String, String)> {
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
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).expect("read"),
            ));
        }
    }
    out.push(("t.pw".to_string(), src.to_string()));
    out
}

fn reported(src: &str) -> Vec<String> {
    check_sources(&program(src))
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
        .collect()
}

fn with_f(body: &str) -> String {
    format!("module t\n\nfn f(n: Int, s: String) -> Int !{{}} {{ n }}\n\n{body}\n")
}

fn one(body: &str, says: &str) {
    let found = reported(&with_f(body));
    assert_eq!(found.len(), 1, "{body}: {found:#?}");
    assert!(found[0].contains(says), "{body}: {found:#?}");
}

fn clean(body: &str) {
    let found = reported(&with_f(body));
    assert!(found.is_empty(), "{body}: {found:#?}");
}

#[test]
fn a_named_argument_is_related_to_its_parameter() {
    one(
        "fn h() -> Int !{} { f(n = \"a\", s = \"b\") }",
        "PW0605 argument 1 of `t.f` is declared `Int` and this is `String`",
    );
    // Given in another order, by name.
    clean("fn h() -> Int !{} { f(s = \"b\", n = 1) }");
    clean("fn h() -> Int !{} { f(1, s = \"b\") }");
}

#[test]
fn a_named_argument_names_a_parameter_once() {
    one(
        "fn h() -> Int !{} { f(z = 1, s = \"b\") }",
        "PW0617 `t.f` has no parameter `z`",
    );
    one(
        "fn h() -> Int !{} { f(1, n = 2) }",
        "PW0617 `t.f`'s parameter `n` is given twice",
    );
    one(
        "fn h() -> Int !{} { f(s = \"b\", 1) }",
        "PW0617 a positional argument follows a named one",
    );
}

#[test]
fn a_function_values_parameters_have_no_names() {
    one(
        "fn h() -> Int !{} {\n    let g = f\n    g(n = 1, s = \"b\")\n}",
        "PW0617 `g` is a function value, whose parameters have no names",
    );
    clean("fn h() -> Int !{} {\n    let g = f\n    g(1, \"b\")\n}");
}

/// **A key named out of its place is still the key** (ADR-0081, ADR-0129):
/// an argument is given to the parameter of its name, and a secret that
/// parameter states is not in what the call makes. Since ADR-0129 an argument
/// carries its label whichever parameter it is given to, so until 2026-10-11
/// no test told one parameter from another: every argument could have gone
/// to the parameters in the order written, and every test passed.
#[test]
fn a_key_named_out_of_its_place_is_still_the_key() {
    let src = |call: &str| {
        format!(
            "module t\n\nimport log\nimport secrets\nimport capability.{{ Payments, Public, Secret }}\n\n\
             fn stamp(key: Secret<Payments>, n: Int) -> String !{{}} {{ \"stamped\" }}\n\n\
             fn audit() -> () !{{ log<Public>, secret<Payments> }} {{\n    let v = {call}\n    log.public(v)\n}}\n"
        )
    };
    for call in [
        "stamp(key = secrets.payments(), n = 0)",
        "stamp(n = 0, key = secrets.payments())",
    ] {
        let found = reported(&src(call));
        assert!(found.is_empty(), "{call}: {found:#?}");
    }
}

/// A generic result carries the label of the argument its type comes from
/// (ADR-0064), found by name.
#[test]
fn a_label_is_carried_from_the_argument_named() {
    let src = |call: &str| {
        format!(
            "module t\n\nimport log\nimport secrets\nimport capability.{{ Payments, Public }}\n\n\
             fn pick<T>(n: Int, x: T) -> T !{{}} {{ x }}\n\n\
             fn leak() -> () !{{ log<Public>, secret<Payments> }} {{\n    let v = {call}\n    log.public(v)\n}}\n"
        )
    };
    let found = reported(&src("pick(x = secrets.payments(), n = 0)"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("PW5006"), "{found:#?}");
    // The public argument, named, is public.
    let found = reported(&src("pick(x = \"public\", n = 0)"));
    assert!(found.is_empty(), "{found:#?}");
}

/// Two parameters, and a use of each that passes its arguments on in the
/// order written.
fn in_order(kind: &str, args: &str) -> String {
    let greet = |more: &str, ret: &str, value: &str| {
        format!(
            "query Greet(first: String, last: String) -> {ret}\n    cache private\n    \
             key first, last\n{more}{{ {value} }}\n\n"
        )
    };
    let plain = greet("", "String", "first");
    let page = |body: &str, view: &str| {
        format!(
            "page P(a: String, b: String) {{\n    route \"/p/{{a}}/{{b}}\"\n    cache private\n\
             {body}    view {{ <title>\"P\"</title><main><h1>\"P\"</h1>{view}</main> }}\n}}\n"
        )
    };
    let header = "module t\n\nimport log\nimport clock.{ minutes }\nimport capability.{ Public }\n\nopaque type Key = String\n\n";
    let body = match kind {
        "query" => plain + &page(&format!("    let g = query Greet({args})\n"), "<p>{g}</p>"),
        "stream" => {
            greet(
                "    delivery streamed\n    timeout 3.seconds\n",
                "Result<String, String>",
                "Ok(first)",
            ) + &page(
                "",
                &format!(
                    "<stream query={{Greet({args})}}><placeholder><p>\"w\"</p></placeholder>\
                     <ready as={{m}}><p>{{m}}</p></ready>\
                     <failed as={{_e}}><p>\"f\"</p></failed></stream>"
                ),
            )
        }
        "navigate" => {
            "page Q(first: String, last: String) {\n    route \"/q/{first}/{last}\"\n    \
             view { <title>\"Q\"</title><main><h1>\"Q\"</h1><p>{first}{last}</p></main> }\n}\n\n\
             command save() -> Result<Int, String> !{}\n    requires Anyone\n    \
             idempotent_by Key\n{ Ok(1) }\n\n"
                .to_string()
                + &page(
                    "    signal said: String = \"\"\n",
                    &format!(
                        "<p>{{said}}</p><button type=\"button\" on:press={{() => {{ match save() \
                         {{ Ok(_) => navigate Q({args}), Err(_) => {{ said = \"no\" }}, }} }}}}>\
                         \"go\"</button>"
                    ),
                )
        }
        "schedule" => format!(
            "command remind(first: String, last: String) -> Result<Int, String> \
             !{{ log<Public> }}\n    invoked_by Clock\n    \
             idempotent_by Key\n{{\n    log.public(first)\n    \
             log.public(last)\n    Ok(1)\n}}\n\n\
             command later(a: String, b: String) -> Result<Int, String> !{{ clock.schedule }}\n    \
             requires Anyone\n    idempotent_by Key\n{{\n    \
             schedule remind({args}) after minutes(30)\n    Ok(1)\n}}\n"
        ),
        "optimistic" => format!(
            "query Latest(first: String, last: String) -> List<String>\n    cache private\n    \
             key first, last\n{{ [] }}\n\n\
             command add(a: String, b: String) -> Result<Int, String> !{{}}\n    \
             requires Anyone\n    idempotent_by Key\n    \
             optimistic Latest({args}) as shown => [a]\n    invalidates Latest(a, b)\n{{ Ok(1) }}\n"
        ),
        other => unreachable!("{other}"),
    };
    header.to_string() + &body
}

/// **What passes its arguments on in the order written is given them in that
/// order.** Until 2026-12-29 a statement's names were read and dropped, and a
/// stream's and an `optimistic` entry's checked and then ignored: `query
/// Greet(last: a, first: b)` checked, built, and gave `first` the value
/// written for `last`; and `query Greet(nope: a, first: b)` did too.
#[test]
fn a_name_out_of_its_place_is_refused_where_nothing_arranges_it() {
    for kind in ["query", "stream", "navigate", "schedule", "optimistic"] {
        for (args, says) in [
            ("a, b", None),
            ("first = a, last = b", None),
            ("a, last = b", None),
            (
                "last = a, first = b",
                Some("is given its arguments in the order written here, and `last` is not in"),
            ),
            ("nope = a, last = b", Some("has no parameter `nope`")),
            ("a, first = b", Some("`first` is given twice")),
            (
                "first = a, b",
                Some("a positional argument follows a named one"),
            ),
        ] {
            let found = reported(&in_order(kind, args));
            match says {
                None => assert!(found.is_empty(), "{kind} ({args}): {found:#?}"),
                Some(says) => {
                    assert_eq!(found.len(), 1, "{kind} ({args}): {found:#?}");
                    assert!(
                        found[0].starts_with("PW0617") && found[0].contains(says),
                        "{kind} ({args}): {found:#?}"
                    );
                }
            }
        }
    }
    // A call arranges its own.
    clean("fn h() -> Int !{} { f(s = \"b\", n = 1) }");
}

/// **An argument left out is the one mistake.** `last` alone is written where
/// `first` goes, and no order of one argument puts it right, so what is said
/// is that one is missing.
#[test]
fn an_argument_left_out_is_not_said_to_be_out_of_place() {
    for kind in ["query", "stream", "navigate", "schedule", "optimistic"] {
        for args in ["last = b", "first = a", "a"] {
            let found = reported(&in_order(kind, args));
            assert_eq!(found.len(), 1, "{kind} ({args}): {found:#?}");
            assert!(
                found[0].starts_with("PW0604"),
                "{kind} ({args}): {found:#?}"
            );
        }
    }
}

/// **A clause's key is held in its parameters' order, however it is written.**
/// The materializer compares a listener's key with an event's values position
/// by position. Until 2026-12-29 `invalidates_on Changed(last = b, first = a)`
/// was held as `b, a`: the entry that changed stayed, and another was dropped.
#[test]
fn a_clauses_key_is_held_in_its_parameters_order() {
    let keys = |args: &str| {
        let src = format!(
            "module t\n\nopaque type Key = String\n\n\
             event Changed(first: String, last: String)\n\n\
             query Greet(first: String, last: String) -> String\n    cache shared\n    \
             key first, last\n    invalidates_on Changed({args})\n{{ first }}\n\n\
             command save(first: String, last: String) -> Result<Int, String> !{{}}\n    \
             requires Anyone\n    idempotent_by Key\n    emits Changed({args})\n    \
             invalidates Greet({args})\n{{ Ok(1) }}\n\n\
             materialize Card(first: String, last: String) {{\n    placement origin\n    \
             partition private\n    depends_on Greet({args})\n    \
             invalidates_on Changed({args})\n    regenerate on_invalidation\n}}\n"
        );
        assert!(reported(&src).is_empty(), "{args}: {:#?}", reported(&src));
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        let ws = pw_core::resolve::Workspace::build(&[&hir]);
        let graph = pw_core::graph::Graph::build(&[&hir], &ws);
        let edges = graph.edges.iter();
        edges
            .map(|e| (e.from.clone(), e.to.clone(), e.kind, e.key.clone()))
            .collect::<Vec<_>>()
    };
    let placed = keys("first, last");
    assert_eq!(placed.len(), 5, "{placed:#?}");
    assert!(placed.iter().all(|(.., key)| key == &["first", "last"]));
    for named in [
        "first = first, last = last",
        "last = last, first = first",
        "first, last = last",
    ] {
        assert_eq!(keys(named), placed, "{named}");
    }
    let swapped = keys("last = first, first = last");
    assert!(swapped.iter().all(|(.., key)| key == &["last", "first"]));
    assert_eq!(swapped, keys("last, first"));
}
