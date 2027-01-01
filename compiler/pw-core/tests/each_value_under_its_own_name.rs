//! **A page shows what each name means where it is written** (ADR-0486).
//!
//! A page's document holds its queries' answers and its signals by name, and its parameters
//! beside them. Until 2027-01-01 two of them that were spelled alike were one to the template:
//! a page whose query answered under the name of a signal showed the signal, and one in which a
//! view read a module's `theme` showed that in place of its own parameter `theme`.
//!
//! Each program here is built, and its page rendered as a host renders it: each query answered
//! from the keys the plan gives it, each signal at its first value.

use pw_core::backend::wasm::Encoding;
use pw_core::build::Build;
use pw_core::check::{Unit, check_sources};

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

fn reported(src: &str) -> Vec<String> {
    check_sources(&sources(src))
        .into_iter()
        .filter(|(n, _)| n == "t.pw")
        .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
        .collect()
}

/// What the build tells of a program that the language's own rules say nothing of.
fn not_built(src: &str) -> Vec<String> {
    assert_eq!(reported(src), Vec::<String>::new(), "{src}");
    let mut told = pw_core::program::validate_sources(&sources(src)).diagnostics;
    let own = told.iter_mut().find(|(n, _)| n == "t.pw").expect("its own");
    let said = own.1.iter();
    said.map(|d| format!("{} {}", d.code, d.message)).collect()
}

fn built(src: &str) -> Build {
    built_with(src, &[])
}

fn built_with(src: &str, others: &[String]) -> Build {
    let others = (others.iter().enumerate()).map(|(i, o)| (format!("m{i}.pw"), o.clone()));
    let units: Vec<Unit> = sources(src)
        .into_iter()
        .chain(others)
        .map(|(path, src)| Unit {
            path,
            hir: pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green),
            src,
        })
        .collect();
    let b = pw_core::build::build(&units).expect("builds");
    assert!(b.refusals().is_empty(), "{:#?}\n{src}", b.refusals());
    b
}

const QUERIES: &str = "query X() -> String !{}\n    freshness 5.minutes\n{ \"x\" }\n\n\
    query Y() -> String !{}\n    freshness 5.minutes\n{ \"y\" }\n\n\
    query Yes() -> Bool !{}\n    freshness 5.minutes\n{ true }\n\n\
    query Of(k: String) -> String !{}\n    freshness 5.minutes\n    \
    on_key_change supersede\n{ \"of-{k}\" }\n\n";

/// A signal that the module declares, and a view that reads it.
const PROVIDED: &str = "signal a: String\n\nview Shared() { <b>{a}</b> }\n\n";

/// One that the device keeps.
const KEPT: &str = "signal a: String = \"kept\"\n    storage  device \"a\"\n    \
    privacy  Device\n    conflict last_write_wins\n    version  1\n\n\
    view Shared() { <b>{a}</b> }\n\n";

/// A page with the parameter `a`, or none.
fn page(declares: &str, given: bool, statements: &[&str], markup: &str) -> String {
    let (param, slug) = if given {
        ("a: String", "/{a}")
    } else {
        ("", "")
    };
    let statements: String = statements.iter().map(|s| format!("    {s}\n")).collect();
    format!(
        "module t\n\n{QUERIES}{declares}page Home({param}) {{\n    route \"/p{slug}\"\n\
         {statements}    view {{ <title>t</title><main>{markup}</main> }}\n}}\n"
    )
}

/// The page at `/p/given`, as a host renders it.
fn shown(src: &str) -> String {
    shown_with(src, &[])
}

/// The page beside other modules.
fn shown_with(src: &str, others: &[String]) -> String {
    let b = built_with(src, others);
    let plan = (b.pages.iter())
        .find(|p| p.page == "t.Home~ui")
        .and_then(|p| p.plan.as_ref().ok())
        .expect("the page's plan");
    let text = |v: &serde_json::Value| pw_render::Value::from_wire(v).expect("a value");
    let mut env = pw_render::Env::new();
    for p in &plan.params {
        env = env.set(p, text(&"given".into()));
    }
    for s in &plan.signals {
        env = env.set(&s.name, text(&s.initial));
    }
    for b in &plan.bindings {
        // As a host finds what a query is asked with: among the page's parameters first, and
        // then its signals.
        let keys: Vec<String> = (b.args.iter())
            .map(|k| match plan.params.contains(k) {
                true => "given".to_string(),
                false => (plan.signals.iter().find(|s| s.name == *k))
                    .and_then(|s| s.initial.as_str())
                    .unwrap_or_else(|| panic!("`{k}` keys `{}`, and nothing is it", b.binding))
                    .to_string(),
            })
            .collect();
        let answer = match b.resource.as_str() {
            "t.X" => "x".into(),
            "t.Y" => "y".into(),
            "t.Yes" => true.into(),
            "t.Of" => format!("of-{}", keys.join(",")).into(),
            other => panic!("{other}"),
        };
        env = env.set(&b.binding, text(&answer));
    }
    let templates: Vec<pw_render::Template> = (b.templates.iter())
        .map(|t| serde_json::from_value(serde_json::to_value(t).expect("writes")).expect("reads"))
        .collect();
    let page = (templates.iter())
        .find(|t| t.path == "t.Home~ui")
        .expect("the page");
    pw_render::render(page, &env, &templates).expect("renders")
}

/// What a person reads in the page's `<main>`, its elements' texts apart.
fn read(html: &str) -> String {
    let main = html.split_once("<main").expect("main").1;
    let main = main.split_once("</main>").expect("its end").0;
    let text: Vec<&str> = (main.split('<').skip(1))
        .filter_map(|t| t.split_once('>').map(|(_, text)| text.trim()))
        .filter(|t| !t.is_empty())
        .collect();
    text.join(" ")
}

#[test]
fn a_page_reads_the_last_that_its_body_gives_the_name() {
    let (query, other) = ("let a = query X()", "let a = query Y()");
    let signal = "signal a: String = \"s\"";
    for (given, statements, want) in [
        (true, vec![], "given"),
        (true, vec![query], "x"),
        (true, vec![signal], "s"),
        (false, vec![query, other], "y"),
        (false, vec![query, signal], "s"),
        (false, vec![signal, query], "x"),
        (true, vec![signal, query, other], "y"),
        (true, vec!["let a = \"l\"", query], "x"),
        (false, vec!["let a = \"l\"", signal], "s"),
    ] {
        let src = page("", given, &statements, "<p>{a}</p>");
        assert_eq!(read(&shown(&src)), want, "{src}");
    }
}

#[test]
fn a_query_is_asked_with_what_its_key_means() {
    let signal = "signal a: String = \"s\"";
    for (given, statements, want) in [
        (true, vec!["let q = query Of(a)"], "of-given given"),
        (true, vec!["let q = query Of(a)", signal], "of-given s"),
        (true, vec![signal, "let q = query Of(a)"], "of-s s"),
        (
            true,
            vec!["let q = query X()", "let a = query Of(a)"],
            "x of-given",
        ),
        (true, vec!["let a = query X()", "let q = query Y()"], "y x"),
        (
            false,
            vec![signal, "let q = query X()", "let a = query Of(a)"],
            "x of-s",
        ),
    ] {
        let src = page("", given, &statements, "<p>{q}</p><p>{a}</p>");
        assert_eq!(read(&shown(&src)), want, "{src}");
    }
}

/// **And so is a stream**, whose query a host asks with the page's parameters. Until 2027-01-01
/// `/p/victim` showed the victim's orders where `let who = query Me(..)` stood before
/// `<stream query={Orders(who)}>`, and the same page with that `let` called `me` was refused.
#[test]
fn a_stream_is_asked_with_what_its_key_means() {
    let declares = "query Later(k: String) -> String !{}\n    freshness 0.seconds\n    \
                    delivery  streamed\n    timeout   3.seconds\n{ \"later-{k}\" }\n\n";
    let stream = |key: &str| {
        format!(
            "<stream query={{Later({key})}}><placeholder><i>..</i></placeholder>\
             <ready as={{r}}><b>{{r}}</b></ready><failed><u>no</u></failed></stream>"
        )
    };
    let through = format!(
        "{declares}view Shows(of: String) {{ {} }}\n\n",
        stream("of")
    );
    for name in ["a", "b"] {
        let answer = format!("let {name} = query X()");
        // The stream itself, and one in a view that is given the answer.
        for (declares, markup) in [
            (declares, stream(name)),
            (&through, format!("<Shows of={{{name}}} />")),
        ] {
            let told = not_built(&page(declares, true, &[&answer], &markup));
            let which = match name {
                "a" => "not the page's parameter `a` but another value of that name: ",
                _ => "neither a page parameter nor an invocation-context call",
            };
            let why = format!("'s query is given `{name}`, which is {which}");
            assert!(
                matches!(told.as_slice(), [one] if one.starts_with("PW6601") && one.contains(&why)),
                "{name}: {told:#?}"
            );
        }
        // The page's parameter, which its address gives: beside the answer, and before it.
        let before = format!(
            "module t\n\n{QUERIES}{declares}page Home(a: String) {{\n    route \"/p/{{a}}\"\n    \
             view {{ <title>t</title><main>{}</main> }}\n    {answer}\n}}\n",
            stream("a")
        );
        let beside = page(declares, true, &[&answer], &stream("a"));
        for src in [Some(before), (name != "a").then_some(beside)] {
            let Some(src) = src else { continue };
            let plans = built(&src).pages;
            let plan = plans[0].plan.as_ref().expect("a plan");
            assert_eq!(plan.params, ["a"]);
            assert_eq!(plan.streams[0].args, ["a"], "{src}");
            assert_ne!(plan.bindings[0].binding, "a", "{src}");
        }
    }
    // What a layout's stream is asked with is the layout's own, and the page's parameter is the
    // page's. And a part of the parameter is no other value of its name.
    let layout = format!(
        "{declares}layout Frame {{\n    let a = query X()\n    view {{ <header>{}</header><slot /> \
         }}\n}}\n\n",
        stream("a")
    );
    let loud = format!("{declares}fn loud(s: String) -> String !{{}} {{ \"{{s}}!\" }}\n\n");
    let hides = "`a`, which is not the page's parameter `a` but another value of that name: ";
    for (declares, statements, markup, why) in [
        (&layout, vec!["layout Frame"], "<p>{a}</p>".into(), hides),
        (
            &loud,
            vec![],
            stream("a.loud()"),
            "`a.loud()`, which is neither a page parameter nor",
        ),
    ] {
        let told = not_built(&page(declares, true, &statements, &markup));
        assert!(
            matches!(told.as_slice(), [one] if one.starts_with("PW6601") && one.contains(why)),
            "{told:#?}"
        );
    }
}

/// **The graph says a parameter only where a key is one**, and of a local what it is made of. A
/// cached document is built again when what it was built from changes, and which of the entries
/// that is, is found by the parameters that the graph's keys name. `let id = query Which(id)` and
/// then `query Item(id)` was there as `Item` asked with the parameter, until 2027-01-01: a change
/// to the item that `Which` answered reached no document.
#[test]
fn the_graph_asks_with_what_its_key_means() {
    const BOTH: &str = "fn both(a: String, b: String) -> String !{} { \"{a}{b}\" }\n\n";
    let asked = |src: &str, from: &str, to: &str| -> Vec<Vec<String>> {
        let edges = built(src).graph.edges.into_iter();
        edges
            .filter(|e| e.from == from && e.to == to)
            .map(|e| e.key)
            .collect()
    };
    let kept = |statements: &str| {
        let src = format!(
            "module t\n\n{QUERIES}{BOTH}materialize Kept(k: String) -> String {{\n    \
             partition public\n    regenerate on_invalidation\n    stampede single_flight\n    \
             fallback last_known_good\n\n{statements}\n}}\n"
        );
        asked(&src, "t.Kept", "t.Of")
    };
    for name in ["k", "other"] {
        for (made, key) in [
            ("let NAME = query X()", "X()"),
            ("let NAME = k", "k"),
            ("let first = query X()\n    let NAME = first", "X()"),
            // What no key says, and what has more than one value.
            ("let NAME = \"{k}!\"", "_"),
            ("let mut NAME = k", "_"),
            (
                "let loud: fn(String) -> String = (s) => \"{s}!\"\n    let NAME = loud(k)",
                "_(k)",
            ),
        ] {
            let made = made.replace("NAME", name);
            let src = format!("    {made}\n    let got = query Of({name})\n    got");
            assert_eq!(kept(&src), [[key]], "{src}");
        }
    }
    assert_eq!(kept("    let got = query Of(k)\n    got"), [["k"]]);
    // Its own first, which the parameter keys, and then what that answered.
    let both = kept("    let k = query Of(k)\n    let got = query Of(k)\n    got");
    assert_eq!(both, [["Of(k)"], ["k"]]);
    // **Two locals are two keys**, so that `pw diff` tells a document that reads the other.
    let chain = |last: &str| {
        let lets = "let a = query X()\n    let b = query Of(a)";
        kept(&format!(
            "    {lets}\n    let got = query Of({last})\n    got"
        ))
    };
    assert_eq!(chain("a"), [["X()"]]);
    assert_eq!(chain("b"), [["Of(X())"], ["X()"]]);
    // One whose words are long is any: each of these is made of the one before it, twice.
    let twice: Vec<String> = (1..40)
        .map(|n| format!("    let t{n} = both(t{0}, t{0})", n - 1))
        .collect();
    let long = format!(
        "    let t0 = k\n{}\n    let got = query Of(t39)\n    got",
        twice.join("\n")
    );
    let keys = kept(&long);
    assert!(
        keys[0][0].contains('_') && keys[0][0].len() <= 160,
        "{keys:?}"
    );

    // A page's signal beside its parameter, and its layout's, which is given neither.
    let markup = "<p>{got}</p>";
    let own = ["signal a: String = \"s\"", "let got = query Of(a)"];
    let keys = asked(&page("", true, &own, markup), "t.Home~ui", "t.Of");
    assert_eq!(keys, [["_"]]);
    let param = page("", true, &["let got = query Of(a)"], markup);
    assert_eq!(asked(&param, "t.Home~ui", "t.Of"), [["a"]]);
    let layout = "layout Frame {\n    signal a: String = \"s\"\n    let of = query Of(a)\n    \
                  view { <h1>{of}</h1><slot /> }\n}\n\n";
    let src = page(layout, true, &["layout Frame"], "<p>{a}</p>");
    assert_eq!(asked(&src, "t.Home~ui", "t.Of"), [["_"]]);
}

/// The signal a module declares is another than the page's own of its name.
#[test]
fn a_modules_signal_is_held_beside_the_pages_own() {
    let provide = "provide a = \"module\"";
    for (given, statements, want) in [
        (true, vec![provide], "given module"),
        (false, vec!["let a = query X()", provide], "x module"),
        (false, vec![provide, "let a = query X()"], "x module"),
        (false, vec!["signal a: String = \"s\"", provide], "s module"),
        (false, vec![provide], "module module"),
    ] {
        let src = page(PROVIDED, given, &statements, "<p>{a}</p><Shared />");
        assert_eq!(read(&shown(&src)), want, "{src}");
    }
    for (given, statements, want) in [
        (true, vec![], "given kept"),
        (false, vec!["let a = query X()"], "x kept"),
        (false, vec!["signal a: String = \"s\""], "s kept"),
        (false, vec![], "kept kept"),
    ] {
        let src = page(KEPT, given, &statements, "<p>{a}</p><Shared />");
        assert_eq!(read(&shown(&src)), want, "{src}");
    }
}

#[test]
fn a_view_reads_its_parameter_beside_what_it_provides() {
    let around = format!(
        "{PROVIDED}view Around(a: String) {{\n    provide a = \"module\"\n    \
         <i>{{a}}</i><Shared />\n}}\n\n"
    );
    let src = page(&around, true, &[], "<Around a={a} />");
    assert_eq!(read(&shown(&src)), "given module");
    // Where the page provides the same signal, and gives the view another value.
    let src = page(
        &around,
        false,
        &["let x = query X()", "provide a = \"outer\""],
        "<Around a={x} /><Shared />",
    );
    assert_eq!(read(&shown(&src)), "x module outer");
    // Its own signal, written after what it provides.
    let around = format!(
        "{PROVIDED}view Around() {{\n    provide a = \"module\"\n    \
         signal a: String = \"own\"\n    <i>{{a}}</i><Shared />\n}}\n\n"
    );
    let src = page(&around, false, &[], "<Around />");
    assert_eq!(read(&shown(&src)), "own module");
}

/// A layout's names are its own, and the signal the device keeps is the page's for both.
#[test]
fn a_layout_reads_what_its_body_gives_the_name() {
    let framed = |statements: &str, heads: &str| {
        let frame = format!(
            "{KEPT}layout Frame {{\n{statements}    view {{ <main><h1>{{a}}</h1>{heads}\
             <slot /></main> }}\n}}\n\n"
        );
        page(&frame, true, &["layout Frame"], "").replace("<main></main>", "<p>{a}</p><Shared />")
    };
    for (statements, want) in [
        ("    let a = query X()\n", "x kept given kept"),
        (
            "    signal a: String = \"s\"\n    let a = query X()\n",
            "x kept given kept",
        ),
        (
            "    let a = query X()\n    signal a: String = \"s\"\n",
            "s kept given kept",
        ),
        ("", "kept kept given kept"),
    ] {
        let src = framed(statements, "<Shared />");
        assert_eq!(read(&shown(&src)), want, "{src}");
    }
}

/// A block that a query's answer decides is the host's to show, and may hold what another query
/// answers. A block that a signal decides is the browser's, and may not (ADR-0137): a signal that
/// the answer hides does not make it one.
#[test]
fn a_block_is_decided_by_what_its_name_means() {
    let statements = [
        "signal a: Bool = false",
        "let a = query Yes()",
        "let y = query Y()",
    ];
    let block = "{#if a}<p>{y}</p>{:else}<p>no</p>{/if}";
    let src = page("", false, &statements, block);
    assert_eq!(read(&shown(&src)), "y", "{src}");
    let frame = format!(
        "layout Frame {{\n{}    view {{ <main>{block}<slot /></main> }}\n}}\n\n",
        statements.map(|s| format!("    {s}\n")).concat()
    );
    let src = page(&frame, false, &["layout Frame"], "").replace("<main></main>", "<p>page</p>");
    assert_eq!(read(&shown(&src)), "y page", "{src}");
}

/// What a layout provides is beside its own value of the name, and a provided signal's value is
/// what its own body means by the name.
#[test]
fn a_layout_provides_beside_what_it_holds() {
    let frame = format!(
        "{PROVIDED}layout Frame {{\n    provide a = \"module\"\n    let a = query X()\n    \
         view {{ <main><h1>{{a}}</h1><Shared /><slot /></main> }}\n}}\n\n"
    );
    let src = page(&frame, true, &["layout Frame"], "").replace("<main></main>", "<p>{a}</p>");
    assert_eq!(read(&shown(&src)), "x module given");
}

/// Two modules each keep a signal of one name on the device.
#[test]
fn two_signals_the_device_keeps_are_two() {
    let kept = |module: &str| {
        let kept = KEPT
            .replace("\"kept\"", &format!("\"{module}\""))
            .replace("device \"a\"", &format!("device \"{module}\""))
            .replace("Shared", &format!("Shared{module}"));
        format!("module {module}\n\n{kept}")
    };
    let (one, two) = (kept("one"), kept("two"));
    let src = page("", true, &[], "<p>{a}</p><Sharedone /><Sharedtwo />").replace(
        "module t\n",
        "module t\n\nimport one.{ Sharedone }\nimport two.{ Sharedtwo }\n",
    );
    assert_eq!(read(&shown_with(&src, &[one, two])), "given one two");
}

/// The address's fragment sets the signal that the page reads by the name.
#[test]
fn a_fragment_sets_the_signal_that_its_name_means() {
    let fragment = "fragment a \"/\" => \"here\", \"/far\" => \"there\"";
    let own = [
        "signal a: String = \"first\"",
        "signal a: String = \"here\"",
    ];
    for (statements, want) in [(&own[1..], "here"), (&own[..], "here")] {
        let mut all = vec![fragment];
        all.extend(statements);
        let src = page("", false, &all, "<p>{a}</p>");
        assert_eq!(read(&shown(&src)), want);
        let b = built(&src);
        let plan = (b.pages.iter())
            .find(|p| p.page == "t.Home~ui")
            .and_then(|p| p.plan.as_ref().ok())
            .expect("the page's plan");
        let sets = &plan.fragment.as_ref().expect("its fragment").signal;
        let set = plan.signals.iter().find(|s| s.name == *sets);
        assert_eq!(set.map(|s| &s.initial), Some(&"here".into()), "{sets}");
    }
}

/// A predicate that the view may ask is hidden by what the page gives the name.
#[test]
fn a_page_asks_a_predicate_where_it_gives_the_name_nothing() {
    let asked = "predicate a()\n    says \"Asked.\"\n\n";
    let markup = "{#if a}<p>yes</p>{:else}<p>no</p>{/if}";
    let src = page(asked, false, &["signal a: Bool = true"], markup);
    assert_eq!(read(&shown(&src)), "yes");
}

/// A handler is given what the name means where it is written.
#[test]
fn a_handler_captures_what_the_name_means() {
    let press = "<button on:press={() => { n = a }}>{n}</button>";
    for (declares, given, statements, want) in [
        ("", true, vec![], "given"),
        (
            "",
            false,
            vec!["signal a: String = \"s\"", "let a = query X()"],
            "x",
        ),
        (KEPT, true, vec![], "given"),
        (PROVIDED, true, vec!["provide a = \"module\""], "given"),
    ] {
        let mut statements = statements;
        statements.insert(0, "signal n: String = \"n\"");
        let shared = if declares.is_empty() {
            ""
        } else {
            "<Shared />"
        };
        let src = page(declares, given, &statements, &format!("{press}{shared}"));
        let html = shown(&src);
        let captured = format!("data-pw-captures=\"{{&quot;a&quot;:&quot;{want}&quot;}}\"");
        assert!(html.contains(&captured), "{captured}\n{html}\n{src}");
        // What it captures is no signal, which its element would say it reads.
        assert!(!html.contains("data-pw-signals"), "{html}\n{src}");
    }
    // A layout's, whose signals are each held under another name: `n` alone is one it sets.
    let frame = format!(
        "layout Frame {{\n    signal n: String = \"n\"\n    signal a: String = \"s\"\n    \
         let a = query X()\n    view {{ <main>{press}<slot /></main> }}\n}}\n\n"
    );
    let src = page(&frame, false, &["layout Frame"], "").replace("<main></main>", "<p>page</p>");
    let html = shown(&src);
    let element = html
        .split_once("data-pw-signals=\"")
        .expect("its signals")
        .1;
    let signals = element.split_once('"').expect("their end").0;
    assert!(signals.starts_with("{&quot;n&quot;:"), "{signals}");
    assert!(!signals.contains(','), "{signals}");
    // And a signal it reads by the one that its element names.
    let src = page(
        KEPT,
        false,
        &["signal a: String = \"s\""],
        "<button on:press={() => { a = \"z\" }}>{a}</button><Shared />",
    );
    let html = shown(&src);
    assert!(!html.contains("data-pw-signals"), "{html}");
}

/// What a page's own `let` computes, no host holds.
#[test]
fn a_view_reads_no_value_that_its_page_computes_in_a_let() {
    for markup in [
        "<p>{a}</p>",
        "<p title={a}>t</p>",
        "<p title=\"the {a}\">t</p>",
        "{#if a == \"x\"}<p>t</p>{/if}",
        "<button on:press={() => { n = a }}>{n}</button>",
        "<Shown text={a} />",
    ] {
        for given in [true, false] {
            let src = page(
                "view Shown(text: String) { <b>{text}</b> }\n\n",
                given,
                &["signal n: String = \"n\"", "let a = \"computed\""],
                markup,
            );
            assert_eq!(
                not_built(&src),
                ["PW5058 the view of `Home` reads `a`, which the page computes with a `let`"],
                "{src}"
            );
        }
    }
    let title = page("", false, &["let a = \"computed\""], "").replace("<title>t<", "<title>{a}<");
    assert_eq!(not_built(&title).len(), 1, "{title}");
    let layout =
        "layout Frame {\n    let a = \"computed\"\n    view { <h1>{a}</h1><slot /> }\n}\n\n";
    assert_eq!(
        not_built(&page(layout, false, &["layout Frame"], "")),
        ["PW5058 the view of `Frame` reads `a`, which the layout computes with a `let`"]
    );
    // Bound by a `use`, and a function value, which has no text and which the host does not call.
    let by_use = page("", false, &["use a = X()"], "<p>{a}</p>");
    assert_eq!(
        not_built(&by_use),
        ["PW5058 the view of `Home` reads `a`, which the page computes with a `use`"]
    );
    for markup in ["<p class={a}>t</p>", "<p>{a(\"x\")}</p>"] {
        let src = page("", false, &["let a = (x: String) => x"], markup);
        let told = not_built(&src);
        assert!(
            matches!(&told[..], [one] if one.starts_with("PW5058 ") && one.contains("reads `a`")),
            "{told:#?}"
        );
    }
    // One that the view does not read, and one that the markup binds itself.
    for (statements, markup) in [
        (vec!["let a = \"computed\""], "<p>t</p>"),
        (
            vec!["signal n: String = \"n\"", "let a = \"computed\""],
            "<button on:press={() => { let a = n; n = a }}>{n}</button>",
        ),
        (
            vec!["let a = \"computed\"", "let a = query X()"],
            "<p>{a}</p>",
        ),
    ] {
        let src = page("", false, &statements, markup);
        assert_eq!(not_built(&src), Vec::<String>::new(), "{src}");
    }
}

/// A view is written anywhere among the statements, and a name means the last that came before.
#[test]
fn a_view_reads_what_came_before_it() {
    let after = |given, after: &str, markup: &str, declares: &str| {
        let src = page(declares, given, &[], markup);
        src.strip_suffix("}\n").expect("a page").to_string() + "    " + after + "\n}\n"
    };
    let of_query = after(true, "let a = query X()", "<p>{a}</p>", "");
    assert_eq!(read(&shown(&of_query)), "given");
    let of_signal = after(true, "signal a: String = \"s\"", "<p>{a}</p>", "");
    assert_eq!(read(&shown(&of_signal)), "given");
    // The one that the device keeps, and a view that reads the same.
    let kept = after(
        false,
        "signal a: String = \"s\"",
        "<p>{a}</p><Shared />",
        KEPT,
    );
    assert_eq!(read(&shown(&kept)), "kept kept");
    // In a view's own body, before its signal and after it, and in a layout's.
    let view = "view V(a: String) {\n    <i>{a}</i>\n    signal a: String = \"s\"\n    \
                <b>{a}</b>\n}\n\n";
    let used = page(view, true, &[], "<V a={a} />");
    assert_eq!(read(&shown(&used)), "given s");
    let fixed = page(view, false, &[], "<V a=\"fixed\" />");
    assert_eq!(read(&shown(&fixed)), "fixed s");
    let layout = format!(
        "{KEPT}layout Frame {{\n    view {{ <main><h1>{{a}}</h1><slot /></main> }}\n    \
         signal a: String = \"s\"\n}}\n\n"
    );
    let framed = page(&layout, false, &["layout Frame"], "").replace("<main></main>", "<p>{a}</p>");
    assert_eq!(read(&shown(&framed)), "kept kept");
}

/// A handler changes the signal that stands before its button, of that signal's type.
#[test]
fn a_handler_changes_the_signal_that_came_before_it() {
    let press = "<button type=\"button\" on:press={() => a = \"pressed\"}>{a}</button>";
    let changes = |declares: &str, before: &[&str], after: &str| {
        let src = page(declares, false, before, press);
        let src = src.strip_suffix("}\n").expect("a page").to_string() + after + "\n}\n";
        assert_eq!(not_built(&src), Vec::<String>::new(), "{src}");
        read(&shown(&src))
    };
    let text = "signal a: String = \"first\"";
    assert_eq!(changes("", &[text], ""), "first");
    // A later one of another type, which the handler does not mean.
    assert_eq!(changes("", &[text], "    signal a: Int = 0"), "first");
    assert_eq!(changes("", &["signal a: Int = 0", text], ""), "first");
    // And the module's own, before the page's has the name.
    let provided = "provide a = \"provided\"";
    let after = "    signal a: Int = 0";
    assert_eq!(changes(PROVIDED, &[provided], after), "provided");
}

/// What a command shows before the server answers is told to the value that the page holds.
#[test]
fn a_speculation_names_what_the_page_holds() {
    let command = "type Shop = Shop { count: Int }\n\nopaque type PressId = String\n\n\
        public query Count() -> Shop\n    freshness 5.minutes\n    cache shared\n\
        { Shop { count: 1 } }\n\npublic query Other() -> Shop\n    freshness 5.minutes\n    \
        cache shared\n{ Shop { count: 50 } }\n\n\
        fn raised(s: Shop, by: Int) -> Shop !{} { Shop { count: s.count + by } }\n\n\
        command add(k: Int) -> Result<Int, String>\n    requires Anyone\n    \
        idempotent_by PressId\n    optimistic Count() as shown => raised(shown, k)\n    \
        invalidates Count()\n{ Ok(k) }\n\n";
    let press = "<button type=\"button\" on:press={() => { let _r = add(1) }}>b</button>";
    // Each binding that the speculation writes, and each that the plan asks `Count` for.
    let told = |declares: &str, statements: &[&str]| {
        let declares = format!("{command}{declares}");
        let markup = format!("<p>{{shop.count}}</p>{press}");
        let b = built(&page(&declares, false, statements, &markup));
        let plan = (b.pages.iter().find(|p| p.page == "t.Home~ui"))
            .and_then(|p| p.plan.as_ref().ok())
            .expect("the page's plan");
        let mut asked: Vec<String> = (plan.bindings.iter())
            .filter(|b| b.resource == "t.Count")
            .map(|b| b.binding.clone())
            .collect();
        let speculation = b.speculations.iter().find(|s| s.page == "t.Home~ui");
        let Some(Encoding::Encoded(module)) = speculation.map(|s| &s.module) else {
            panic!("{speculation:?}");
        };
        let mut shown: Vec<String> = (module.bindings.iter())
            .flat_map(|b| b.aliases.iter().chain([&b.binding]).cloned())
            .collect();
        asked.sort();
        shown.sort();
        (asked, shown)
    };
    let both = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        (names.clone(), names)
    };
    let count = "let shop = query Count()";
    assert_eq!(told("", &[count]), both(&["shop"]));
    let after = |first: &str| told("", &[first, count]);
    assert_eq!(after("let shop = query Other()"), both(&["shop~own2"]));
    assert_eq!(after("let shop = query X()"), both(&["shop~own2"]));
    assert_eq!(after("signal shop: Int = 1"), both(&["shop~own2"]));
    let layout = "layout Frame {\n    signal shop: Int = 1\n    let shop = query Count()\n    \
                  view { <h1>{shop.count}</h1><slot /> }\n}\n\n";
    assert_eq!(
        told(layout, &["layout Frame", count]),
        both(&["shop", "shop~own2~Frame"])
    );
}

/// **The value a clause names is the one shown, whatever the command's parameters are called.**
/// `command add(n: Int)`, `optimistic Count() as n => n + 1`: pressed with 10 where the page
/// shows 1, it showed 11, until 2027-01-01, and the same clause written `as m => m + 1` showed 2.
#[test]
fn a_speculation_is_made_of_the_value_its_clause_names() {
    let module = |params: &str, clause: &str| {
        let declares = format!(
            "opaque type PressId = String\n\npublic query Count() -> Int\n    freshness 5.minutes\n    \
             cache shared\n{{ 1 }}\n\ncommand add({params}) -> Result<Int, String>\n    \
             requires Anyone\n    idempotent_by PressId\n    optimistic Count() {clause}\n    \
             invalidates Count()\n{{ Ok(1) }}\n\n"
        );
        let markup = "<p>{count}</p><button type=\"button\" \
                      on:press={() => { let _r = add(10, 20) }}>b</button>";
        let src = page(&declares, false, &["let count = query Count()"], markup);
        let b = built(&src);
        match b.speculations.iter().find(|s| s.page == "t.Home~ui") {
            Some(s) => match &s.module {
                Encoding::Encoded(m) => m.source.clone(),
                other => panic!("{other:?}\n{src}"),
            },
            None => panic!("no speculation\n{src}"),
        }
    };
    let alone = module("k: Int, j: Int", "as shown => shown + 1");
    assert_eq!(module("n: Int, j: Int", "as n => n + 1"), alone);
    assert_eq!(module("k: Int, n: Int", "as n => n + 1"), alone);
    // The command's parameter of another name is its own.
    let both = module("k: Int, j: Int", "as shown => shown + j");
    assert_ne!(both, alone);
    assert_eq!(module("n: Int, j: Int", "as n => n + j"), both);
}
