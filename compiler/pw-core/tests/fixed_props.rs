//! **A value the source fixes is written into the template** (ADR-0482): `label="Add"`,
//! `size={3}`, `wide={true}` or `wide` alone, given to a view, and the same values in an
//! element's own attributes, its text and its conditions.
//!
//! Until then `<Card label="Add" />` and `<Card size={3} />` were refused, and
//! `<Card wide={true} />`, `<button disabled={true}>` and `{#if true}` checked, built, and
//! read a value named `true` that no page has.
//!
//! What each test compares with is the same markup written in place.

use pw_core::check::{Unit, check_sources};
use pw_core::lower::lower_file;
use pw_core::template_ir::{Chunk, Part, Template, build};
use pw_syntax::parse_tree;

/// A page of `markup`, beside `views`, with a signal to decide by.
fn page(views: &str, markup: &str) -> String {
    format!(
        "module t\n\n{views}\n\npage P(id: Int, say: String) !{{}} {{\n    \
         signal open: Bool = false\n    view {{\n        \
         <button type=\"button\" on:press={{() => open = !open}}>{{open}}</button>\n        \
         {markup}\n    }}\n}}\n"
    )
}

fn unit(src: &str) -> Unit {
    let (path, hir) = ("t.pw".to_string(), lower_file(src, &parse_tree(src).green));
    let src = src.to_string();
    Unit { path, hir, src }
}

/// The page's template, once the checker says nothing of `src`.
fn template(src: &str) -> Template {
    assert_eq!(said(src), Vec::<String>::new(), "{src}");
    let found = build(&[&unit(src).hir]);
    let page = found.into_iter().find(|t| t.path == "t.P~ui");
    page.expect("the page")
}

/// What `pw check` says of `src`: each code and message.
fn said(src: &str) -> Vec<String> {
    let found = check_sources(&[("t.pw".to_string(), src.to_string())]);
    let all = found.into_iter().flat_map(|(_, ds)| ds);
    all.map(|d| format!("{} {}", d.code, d.message)).collect()
}

/// Whether the view used as `used` builds the template `inlined` does.
fn is_written_in_place(view: &str, used: &str, inlined: &str) {
    let (composed, by_hand) = (template(&page(view, used)), template(&page("", inlined)));
    assert_eq!(composed.chunks, by_hand.chunks, "{view}\n{used}");
    assert_eq!(composed.schema, by_hand.schema, "{view}\n{used}");
}

const LABELLED: &str = "view Labelled(label: String) !{} {\n    <p title={label}>{label}</p>\n}";

#[test]
fn a_view_given_a_fixed_value_is_its_markup_with_the_value_written() {
    let written = "<p title=\"Add\">Add</p>";
    is_written_in_place(LABELLED, "<Labelled label=\"Add\" />", written);
    is_written_in_place(LABELLED, "<Labelled label='Add' />", written);
    is_written_in_place(LABELLED, "<Labelled label={\"Add\"} />", written);

    let sized = "view Sized(n: Int) !{} {\n    <p>{n}</p><b tabindex={n}>a</b>\n}";
    for (given, n) in [("3", "3"), ("-3", "-3"), ("1_000", "1000"), ("0", "0")] {
        let used = format!("<Sized n={{{given}}} />");
        let written = format!("<p>{n}</p><b tabindex=\"{n}\">a</b>");
        is_written_in_place(sized, &used, &written);
    }

    // A truth: a boolean attribute's presence, the text of any other, and its text.
    let wide = "view W(on: Bool) !{} {\n    \
                <button type=\"button\" disabled={on} aria-pressed={on}>{on}</button>\n}";
    let on = "<button type=\"button\" disabled aria-pressed=\"true\">true</button>";
    let off = "<button type=\"button\" aria-pressed=\"false\">false</button>";
    is_written_in_place(wide, "<W on={true} />", on);
    is_written_in_place(wide, "<W on />", on);
    is_written_in_place(wide, "<W on={false} />", off);
}

#[test]
fn a_value_in_an_address_is_one_component_of_it() {
    let view = "view To(id: String) !{} {\n    <a href=\"/items/{id}?of={id}\">x</a>\n}";
    let written = "<a href=\"/items/a%20b%2Fc?of=a%20b%2Fc\">x</a>";
    is_written_in_place(view, "<To id=\"a b/c\" />", written);
    // Beside one the page reads, whose address is still its own.
    let both = "view To(kind: String, id: Int) !{} {\n    <a href=\"/{kind}/{id}/\">x</a>\n}";
    is_written_in_place(
        both,
        "<To kind=\"a b\" id={id} />",
        "<a href=\"/a%20b/{id}/\">x</a>",
    );
    // And the whole of one, as written there.
    let whole = "view Go(to: String) !{} {\n    <a href={to}>x</a>\n}";
    is_written_in_place(
        whole,
        "<Go to=\"/a?b=1&c=2\" />",
        "<a href=\"/a?b=1&c=2\">x</a>",
    );
}

#[test]
fn a_view_gives_a_fixed_value_on() {
    let views = format!(
        "{LABELLED}\n\nview Twice(label: String, wide: Bool) !{{}} {{\n    \
         <Labelled label={{label}} />\n    {{#if wide}}<Labelled label=\"Wide\" />{{/if}}\n}}"
    );
    is_written_in_place(
        &views,
        "<Twice label=\"Add\" wide />",
        "<p title=\"Add\">Add</p>\n    <p title=\"Wide\">Wide</p>",
    );
    // A name the view binds is its own, whatever its parameter was given.
    let shadowed = "view S(x: String, xs: List<Int>) !{} {\n    \
                    <ul title={x}>{#each xs as x (x)}<li>{x}</li>{/each}</ul>\n}";
    let src =
        page(shadowed, "<S x=\"a\" xs={ids} />").replace("id: Int", "id: Int, ids: List<Int>");
    let by_hand = "<ul title=\"a\">{#each ids as x (x)}<li>{x}</li>{/each}</ul>";
    let by_hand = page("", by_hand).replace("id: Int", "id: Int, ids: List<Int>");
    assert_eq!(template(&src).chunks, template(&by_hand).chunks);
}

/// Each way a condition of three branches can be fixed, or left to the page.
#[test]
fn an_if_is_the_branch_a_fixed_condition_chooses() {
    let view = "view C(a: Bool, b: Bool) !{} {\n    \
                <div>{#if a}<b>A</b>{:else if b}<i>B</i>{:else}<u>C</u>{/if}</div>\n}";
    let page_decides = [
        // a, b: what is left of the block.
        ("{true}", "{true}", "<b>A</b>"),
        ("{true}", "{open}", "<b>A</b>"),
        ("{false}", "{true}", "<i>B</i>"),
        ("{false}", "{false}", "<u>C</u>"),
        (
            "{false}",
            "{open}",
            "{#if open}<i>B</i>{:else}<u>C</u>{/if}",
        ),
        ("{open}", "{true}", "{#if open}<b>A</b>{:else}<i>B</i>{/if}"),
        (
            "{open}",
            "{false}",
            "{#if open}<b>A</b>{:else}<u>C</u>{/if}",
        ),
    ];
    for (a, b, left) in page_decides {
        let used = format!("<C a={a} b={b} />");
        is_written_in_place(view, &used, &format!("<div>{left}</div>"));
    }
    // What stands in an `{:else if}` that is fixed is still in the block of the first.
    let page = |rest: &str| {
        let src = page(
            "query Q() -> String !{} { \"x\" }",
            &format!(
                "<div>{{#if open}}a{rest}<stream query={{Q()}}><p>b</p></stream>{{/if}}</div>"
            ),
        );
        let found = build(&[&unit(&src).hir])
            .into_iter()
            .find(|t| t.path == "t.P~ui");
        found.expect("the page").chunks
    };
    let by_hand = page("{:else}");
    assert!(
        format!("{by_hand:?}").contains("inside a block"),
        "{by_hand:?}"
    );
    assert_eq!(page("{:else if true}"), by_hand);
    // With no `{:else}`, nothing is left; and text is tested for being there.
    let bare = "view B(a: String) !{} {\n    <div>{#if a}<b>{a}</b>{/if}</div>\n}";
    is_written_in_place(bare, "<B a=\"\" />", "<div></div>");
    is_written_in_place(bare, "<B a=\"x\" />", "<div><b>x</b></div>");
}

/// The same in an element's own markup, and in a page's own.
#[test]
fn a_fixed_value_in_markup_is_written_there() {
    for (markup, written) in [
        (
            "<button type=\"button\" disabled={true}>x</button>",
            "<button type=\"button\" disabled>x</button>",
        ),
        (
            "<button type=\"button\" disabled={false}>x</button>",
            "<button type=\"button\">x</button>",
        ),
        ("{#if true}<p>a</p>{:else}<p>b</p>{/if}", "<p>a</p>"),
        ("{#if false}<p>a</p>{:else}<p>b</p>{/if}", "<p>b</p>"),
        (
            "<p title={\"a\"}>{\"b\"} {3} {true}</p>",
            "<p title=\"a\">b 3 true</p>",
        ),
    ] {
        is_written_in_place("", markup, written);
    }
}

/// What a page's own value of the same text renders, in each place it is escaped.
#[test]
fn a_fixed_value_is_escaped_as_one_the_page_reads() {
    let view = "view E(t: String) !{} {\n    <p>{t}</p>\n    <a href=\"/x/{t}\">y</a>\n    \
                <i title=\"of {t}\" lang={t}>z</i>\n}";
    let rendered = |used: &str, say: &str| {
        let found = template(&page(view, used));
        let found = serde_json::to_value(found).expect("writes");
        let page: pw_render::Template = serde_json::from_value(found).expect("reads");
        let env = pw_render::Env::new()
            .set("say", pw_render::Value::Text(say.to_string()))
            .set("open", pw_render::Value::Bool(false));
        let html = pw_render::render(&page, &env, &[]);
        assert!(html.is_ok(), "{html:?}");
        let html = html.unwrap_or_default();
        // The marks that say where a page's own value is, which a fixed one has none of.
        let marks = |rest: &str| {
            (
                rest.len() - rest.trim_start_matches(|c: char| c != '>').len(),
                1,
            )
        };
        let mut out = String::new();
        let mut rest = html.as_str();
        while let Some(i) = rest.find("<!--pw:") {
            out.push_str(&rest[..i]);
            let (n, end) = marks(&rest[i..]);
            rest = &rest[i + n + end..];
        }
        out.push_str(rest);
        let mut parts = out.split(" data-pw=\"");
        let mut bare = parts.next().unwrap_or_default().to_string();
        for p in parts {
            bare.push_str(p.split_once('"').expect("a mark").1);
        }
        // `>` and `'` are written as themselves in what the build escapes: an attribute's
        // value ends at its `"` alone.
        bare.replace("&gt;", ">").replace("&#39;", "'")
    };
    for (literal, text) in [
        ("a", "a"),
        ("<b>&amp; \\\"it's\\\"</b>", "<b>&amp; \"it's\"</b>"),
        ("a b/c?d#e%f&g=h", "a b/c?d#e%f&g=h"),
        ("\\nfirst", "\nfirst"),
        ("é日😀", "é日😀"),
        ("</textarea><script>", "</textarea><script>"),
        ("", ""),
    ] {
        let fixed = rendered(&format!("<E t={{\"{literal}\"}} />"), "");
        assert_eq!(fixed, rendered("<E t={say} />", text), "{literal}");
    }
}

/// What a handler captures of a fixed value, the document carries (ADR-0136).
#[test]
fn a_handler_is_given_the_fixed_value_it_captures() {
    let view = "view Step(by: Int, name: String, from: Int) !{} {\n    signal n: Int = 0\n    \
                <button type=\"button\" on:press={() => n = n + by + from}>{name} {n}</button>\n}";
    let src = page(view, "<Step by={5} name=\"Up\" from={id} />");
    assert_eq!(said(&src), Vec::<String>::new());
    let b = pw_core::build::build(&[unit(&src)]).expect("builds");
    assert!(b.refusals().is_empty(), "{:#?}", b.refusals());
    let t = b.templates.iter().find(|t| t.path == "t.P~ui");
    let mut events = t.expect("the page").chunks.iter().filter_map(|c| match c {
        Chunk::Dynamic(Part::Event {
            captures,
            fixed,
            renames,
            ..
        }) if !captures.is_empty() => Some((captures.clone(), fixed.clone(), renames.clone())),
        _ => None,
    });
    let (captures, fixed, renames) = events.next().expect("the view's handler");
    assert_eq!(captures, ["from"]);
    assert_eq!(serde_json::to_string(&fixed).expect("writes"), "{\"by\":5}");
    assert_eq!(renames["from"], "id");
    assert_eq!(events.next(), None);
}

/// `<Counter from={3} />`: a view's own signal, and one it provides, begin at a value it
/// is given, which is written at build as any first value is (ADR-0130).
#[test]
fn a_views_signal_begins_at_a_fixed_value() {
    let view = "view C(from: Int, name: String, on: Bool) !{} {\n    \
                signal n: Int = from\n    signal last: Option<Int> = Some(from)\n    \
                signal names: List<String> = [name, \"b\"]\n    signal shown: Bool = on\n    \
                <button type=\"button\" on:press={() => n = n + from}>{n} {shown}</button>\n    \
                <p>{#match last}{:Some(x)}{x}{:None}none{/match}</p>\n    \
                <ul>{#each names as x (x)}<li>{x}</li>{/each}</ul>\n}";
    let two = "<C from={3} name=\"a\" on /><C from={-4} name=\"c\" on={false} />";
    let src = page(view, two);
    assert_eq!(said(&src), Vec::<String>::new());
    let found = pw_core::backend::signals::compile(&[unit(&src)]).expect("checks");
    let signals = found[0].signals.as_ref().expect("data");
    let first: Vec<String> = signals
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s.name.split('~').next().expect("a name"),
                s.initial
            )
        })
        .collect();
    let (three, four) = (
        r#"last {"$case":"some","value":3}"#,
        r#"last {"$case":"some","value":-4}"#,
    );
    assert_eq!(
        first,
        [
            "open false",
            "n 3",
            three,
            "names [\"a\",\"b\"]",
            "shown true",
            "n -4",
            four,
            "names [\"c\",\"b\"]",
            "shown false",
        ]
    );
    // One of a parameter's name is the signal, wherever the markup reads it.
    let shadow = "view S(n: Int) !{} {\n    signal n: Int = 7\n    <p>{n}</p>\n}";
    let t = template(&page(shadow, "<S n={3} />"));
    let reads = |c: &Chunk| matches!(c, Chunk::Dynamic(Part::Text { value, .. }) if value.starts_with("n~"));
    assert!(t.chunks.iter().any(reads), "{t:#?}");

    // What the page is asked with is not known when it is built.
    let refused = |src: &str| {
        let found = pw_core::backend::signals::compile(&[unit(src)]).expect("checks");
        found[0].signals.clone().expect_err("no data")
    };
    let later = "`n`'s first value is written when the page is built, and `from` is not known until \
                 the page is asked for";
    let given = page(view, "<C from={id} name=\"a\" on />");
    assert_eq!(refused(&given), later);
    let own =
        "module t\n\npage P(id: Int) !{} {\n    signal n: Int = id\n    view { <p>{n}</p> }\n}\n";
    assert_eq!(refused(own), later.replace("from", "id"));
    // A name a `match` arm binds is not the parameter it hides.
    let hidden = own.replace("= id", "= match Some(4) { Some(id) => id, None => 0 }");
    let why = refused(&hidden);
    assert!(why.contains("a computed first value"), "{why}");
}

#[test]
fn a_fixed_value_of_another_type_is_told_so() {
    let view = "view V(n: Int, t: String, on: Bool, at: Option<String>) !{} {\n    \
                <p>{n}{t}{on}{#match at}{:Some(a)}{a}{:None}{/match}</p>\n}";
    let given = |n: &str, t: &str, on: &str| {
        let src = page(view, &format!("<V {n} {t} {on} at={{maybe}} />"));
        said(&src.replace("id: Int", "id: Int, maybe: Option<String>"))
    };
    let right = given("n={1}", "t=\"a\"", "on");
    assert_eq!(right, Vec::<String>::new());
    for (n, t, on, wrong) in [
        (
            "n=\"1\"",
            "t=\"a\"",
            "on",
            "PW0619 `<V>`'s prop `n` is given as text, and it takes `Int`",
        ),
        (
            "n",
            "t=\"a\"",
            "on",
            "PW0619 `<V>`'s prop `n` is given no value, and it is no `Bool`: it takes `Int`",
        ),
        (
            "n={1}",
            "t",
            "on",
            "PW0619 `<V>`'s prop `t` is given no value, and it is no `Bool`: it takes `String`",
        ),
        (
            "n={1}",
            "t=\"a\"",
            "on=\"true\"",
            "PW0619 `<V>`'s prop `on` is given as text, and it takes `Bool`",
        ),
    ] {
        assert_eq!(given(n, t, on), [wrong]);
    }
    for (n, t, on) in [
        ("n={true}", "t=\"a\"", "on"),
        ("n={1}", "t={1}", "on"),
        ("n={1}", "t=\"a\"", "on={\"a\"}"),
    ] {
        let found = given(n, t, on);
        assert!(
            matches!(found.as_slice(), [one] if one.starts_with("PW0605")),
            "{n} {t} {on}: {found:?}"
        );
    }
}

/// What is not built yet is said where the view is used, however deep it computes.
#[test]
fn a_view_that_computes_with_a_prop_is_given_no_fixed_one() {
    let computes = "PW5020 `<V>`'s prop `n` is given a fixed value, and its markup computes with it, \
                    which the build does not do yet";
    let sum = "view Sum(n: Int, m: Int) !{} {\n    <p>{n + 1} {m}</p>\n}\n\n";
    for body in [
        "<p>{n + 1}</p>",
        "<p>{#if n > 1}a{/if}</p>",
        "<p>{#if on}a{:else if n > 1}b{/if}</p>",
        "<p tabindex={n + 1}>a</p>",
        "<Sum n={n} m={n} />",
    ] {
        let view = format!("{sum}view V(n: Int, on: Bool) !{{}} {{\n    {body}\n}}");
        assert_eq!(said(&page(&view, "<V n={3} on />")), [computes], "{body}");
        // The control: a value the page has.
        let read = said(&page(&view, "<V n={id} on />"));
        assert!(
            read.iter().all(|s| !s.starts_with("PW5020")),
            "{body}: {read:?}"
        );
    }
    // However far the one that computes is, and whichever is written first.
    let chain = "view A(n: Int) !{} {\n    <C n={n} />\n}\n\nview C(n: Int) !{} {\n    <D n={n} />\n}\n\n\
                 view D(n: Int) !{} {\n    <p>{n + 1}</p>\n}";
    let far = computes.replace("`<V>`", "`<A>`");
    assert_eq!(said(&page(chain, "<A n={3} />")), [far]);
    // The other parameter is only written.
    assert_eq!(
        said(&page(sum, "<Sum n={id} m={3} />")),
        Vec::<String>::new()
    );
    // And one a view that contains itself takes, which is given it as it runs.
    let tree = "view Tree(of: List<Int>, deep: Bool) !{} {\n    \
                <ul>{#each of as n (n)}<li>{n}</li>{/each}</ul>\n    \
                {#if deep}<Tree of={of} deep={deep} />{/if}\n}";
    let src = page(tree, "<Tree of={ids} deep />").replace("id: Int", "id: Int, ids: List<Int>");
    let found = said(&src);
    assert!(
        matches!(found.as_slice(), [one] if one.starts_with("PW5020 `<Tree>` contains itself, and its prop `deep`")),
        "{found:?}"
    );
}

/// What is not a value as written is told so, and not that it is computed.
#[test]
fn what_no_browser_holds_and_a_brace_that_opens_nothing_are_told() {
    let of = |given: &str| {
        let views = format!("{LABELLED}\n\nview N(n: Int) !{{}} {{\n    <p>{{n}}</p>\n}}");
        said(&page(&views, given))
    };
    let past = "PW5020 `<N>`'s prop `n` is past 9007199254740992, the last whole number that a \
                browser counts up to exactly";
    assert_eq!(of("<N n={9007199254740993} />"), [past]);
    assert_eq!(of("<N n={-9007199254740993} />"), [past]);
    assert_eq!(of("<N n={9007199254740992} />"), Vec::<String>::new());
    assert_eq!(of("<N n={-9007199254740992} />"), Vec::<String>::new());
    let brace = "PW5020 `<Labelled>`'s prop `label` has a `{` that opens no expression";
    assert_eq!(of("<Labelled label=\"a { b\" />"), [brace]);
    assert_eq!(of("<Labelled label=\"{}\" />"), [brace]);
    assert_eq!(of("<Labelled label=\"a } b\" />"), Vec::<String>::new());
    let src = page("", "<p>{9007199254740993}</p>");
    let found = pw_core::check::check_program_sources(&[("t.pw".to_string(), src)]);
    let told: Vec<_> = found.iter().flat_map(|(_, ds)| ds).collect();
    assert!(
        matches!(told.as_slice(), [one] if one.message.contains(" past 9007199254740992, the last whole")),
        "{told:?}"
    );
}

/// An address that runs code is none, whoever writes it (ADR-0094).
#[test]
fn a_fixed_address_that_runs_code_is_refused() {
    let view = "view Go(to: String) !{} {\n    <a href={to}>x</a>\n}";
    let src = page(view, "<Go to=\"javascript:go()\" />");
    let built = pw_core::build::build(&[unit(&src)]);
    let refused = match built {
        Ok(b) => format!("{:?}", b.refusals()),
        Err(e) => format!("{e:?}"),
    };
    assert!(refused.contains("begins with `javascript:`"), "{refused}");
    // Nor is it in the template, which holds none that a check did not ask about.
    let templates = pw_core::template_ir::build(&[&unit(&src).hir]);
    let blocked = "the address it is given begins with `javascript:`";
    assert!(format!("{templates:?}").contains(blocked), "{templates:?}");
}

/// The markup of a page's template that no value of the page's decides.
fn written(src: &str) -> String {
    let chunks = template(src).chunks;
    let text = chunks.iter().map(|c| match c {
        Chunk::Static(s) => s.as_str(),
        Chunk::Dynamic(_) => "",
    });
    text.collect()
}

/// What `pw check` says of `markup` beside `views`, in a program whose pages are `/p`'s
/// and `/other`'s: each code.
fn routed(views: &str, markup: &str) -> Vec<String> {
    let told = told_of(views, markup);
    let code = |told: String| told.split(' ').next().unwrap_or_default().to_string();
    told.into_iter().map(code).collect()
}

/// [`routed`]'s, each code with its message.
fn told_of(views: &str, markup: &str) -> Vec<String> {
    said(&program_of(views, markup))
}

fn program_of(views: &str, markup: &str) -> String {
    format!(
        "module t\n\n{views}\n\npage P() {{\n    route \"/p\"\n    view {{\n        \
         <title>t</title>\n        <main>{markup}</main>\n    }}\n}}\n\npage O() {{\n    \
         route \"/other\"\n    view {{\n        <title>o</title>\n        <main><p>o</p></main>\n    \
         }}\n}}\n"
    )
}

/// An address the source fixes is asked what one written in the element is, whether it is
/// written there in braces, given to a view, or given on by one.
#[test]
fn a_fixed_address_is_held_to_what_a_written_one_is() {
    let forms = "<button type=\"submit\">go</button></form>";
    let asks = format!("><input name=\"q\" aria-label=\"q\" />{forms}");
    for (open, attribute, close, address, code) in [
        (
            "<img alt=\"\"",
            "src",
            " />",
            "https://evil.test/a.png",
            Some("PW5052"),
        ),
        (
            "<img alt=\"\"",
            "src",
            " />",
            "//evil.test/a.png",
            Some("PW5052"),
        ),
        ("<img alt=\"\"", "src", " />", "/a.png", None),
        (
            "<iframe title=\"a\"",
            "src",
            "></iframe>",
            "https://evil.test/",
            Some("PW5052"),
        ),
        ("<a", "href", ">x</a>", "/nope", Some("PW5009")),
        ("<a", "href", ">x</a>", "/other", None),
        ("<a", "href", ">x</a>", "javascript:go()", Some("PW5023")),
        ("<a", "href", ">x</a>", "https://evil.test/", None),
        (
            "<form method=\"post\"",
            "action",
            &format!(">{forms}"),
            "/other",
            Some("PW5041"),
        ),
        (
            "<form",
            "action",
            &format!(">{forms}"),
            "/nope",
            Some("PW5041"),
        ),
        ("<form", "action", &format!(">{forms}"), "/other", None),
        ("<form", "action", &asks, "/other", Some("PW5050")),
    ] {
        let expected: Vec<&str> = code.into_iter().collect();
        let written = format!("{open} {attribute}=\"{address}\"{close}");
        assert_eq!(routed("", &written), expected, "{written}");
        let braces = format!("{open} {attribute}={{\"{address}\"}}{close}");
        assert_eq!(routed("", &braces), expected, "{braces}");

        let view = format!(
            "view V(to: String) !{{}} {{\n    <div>{open} {attribute}={{to}}{close}</div>\n}}\n\n\
             view On(at: String, say: String) !{{}} {{\n    <p>{{say}}</p>\n    <V to={{at}} />\n}}"
        );
        for used in [
            format!("<V to=\"{address}\" />"),
            format!("<V to={{\"{address}\"}} />"),
            format!("<On at=\"{address}\" say=\"/nope\" />"),
        ] {
            assert_eq!(routed(&view, &used), expected, "{view}\n{used}");
        }
    }
    // One with both quotes or a `{` in it stays in its braces.
    for (address, expected) in [
        ("https://evil.test/a?b='\\\"'", vec!["PW5052"]),
        ("https://evil.test/a\\{b", vec!["PW5052"]),
        ("/a?b='\\\"'", vec![]),
    ] {
        let markup = format!("<img alt=\"\" src={{\"{address}\"}} />");
        assert_eq!(routed("", &markup), expected, "{markup}");
    }
    for address in ["/nope?b='\\\"'", "/nope\\{b"] {
        let link = format!("<a href={{\"{address}\"}}>x</a>");
        assert_eq!(routed("", &link), ["PW5009"], "{link}");
        let form = format!("<form method=\"post\" action={{\"{address}\"}}>{forms}");
        assert_eq!(routed("", &form), ["PW5041"], "{form}");
    }
    // A name that the view binds is not the one it is given.
    let bound = "query Ways() -> List<String> !{}\n    freshness 5.minutes\n{\n    [\"a\"]\n}\n\n\
                 view V(to: String, ways: List<String>) !{} {\n    <ul>\n        \
                 {#each ways as to (to)}<li><a href={to}>{to}</a></li>{/each}\n    </ul>\n}";
    let used = "<V to=\"/nope\" ways={ways} />";
    let page = "    view {\n        <title>t</title>";
    let asks = format!("    let ways = query Ways()\n{page}");
    let src = program_of(bound, used).replace(page, &asks);
    assert_eq!(said(&src), Vec::<String>::new());
    // Two elements of a view that write one address are told of it once, where it is given.
    let twice = "view V(to: String) !{} {\n    <p><a href={to}>x</a> or <a href={to}>y</a></p>\n}";
    assert_eq!(routed(twice, "<V to=\"/nope\" />"), ["PW5009"]);
    assert_eq!(
        routed(twice, "<V to=\"/nope\" /><V to=\"/nope\" />"),
        ["PW5009", "PW5009"]
    );
}

/// An upload, as a program declares one.
const BANNER: &str = "upload Banner\n    route      \"/uploads/banner\"\n    \
                      serves     \"/banners\"\n    max_bytes  1_000_000\n    types      png\n    \
                      max_width  2048\n    max_height 512\n\n";

/// A form is asked with everything its use gives it: written in place, given to the view
/// that holds the form, or given on by one. The first form of this read the address alone,
/// told a right method as `GET`, and crashed on one written in braces.
#[test]
fn a_form_is_what_its_whole_use_gives() {
    let program = |views: &str, markup: &str| told_of(&format!("{BANNER}{views}"), markup);
    for (to, method, name, right) in [
        ("/other", "get", "", true),
        ("/other", "get", "q", false),
        ("/other", "post", "q", false),
        ("/nope", "get", "", false),
        ("/uploads/banner", "post", "", false),
    ] {
        let form = |to: &str, method: &str, name: &str| {
            let field = match name {
                "" => String::new(),
                _ => format!("<input name={name} aria-label=\"q\" />"),
            };
            format!(
                "<form method={method} action={to}>{field}\
                 <button type=\"submit\">go</button></form>"
            )
        };
        let named = |written: &str| match name {
            "" => String::new(),
            _ => written.to_string(),
        };
        let (here, how) = (format!("\"{to}\""), format!("\"{method}\""));
        let what = named("{\"q\"}");
        let expected = program("", &form(&here, &how, &what));
        assert_eq!(expected.is_empty(), right, "{to} {method}: {expected:?}");

        for written in [
            form("{to}", "{m}", &named("{n}")),
            form(&here, "{m}", &what),
            form("{to}", &how, &what),
            form(&here, &how, &named("{n}")),
        ] {
            let view = format!(
                "view V(to: String, m: String, n: String) !{{}} {{\n    <p>{{to}} {{m}} {{n}}</p>\n    \
                 {written}\n}}\n\n\
                 view On(at: String, by: String, n: String) !{{}} {{\n    \
                 <V to={{at}} m={{by}} n={{n}} />\n}}"
            );
            // Alone, a view says nothing of what it is not given: one that says where is
            // told there, where no way to send it is right, and so is one that names an
            // upload.
            let alone = program(&view, "<p>a</p>");
            let says_how = !written.contains("{m}");
            let is_wrong = match says_how {
                true => method == "post",
                false => written.contains("\"q\""),
            };
            let is_told = !written.contains("{to}") && (to != "/other" || is_wrong);
            assert_eq!(alone.is_empty(), !is_told, "{view}\n{alone:?}");
            let mut wrong = alone;
            // A `post` that nothing answers is the use's mistake, and the field the view's.
            if !is_told || (!says_how && to == "/other" && method == "post") {
                wrong.extend(expected.clone());
            }
            wrong.sort();
            for used in [
                format!("<V to=\"{to}\" m=\"{method}\" n=\"{name}\" />"),
                format!("<On at={{\"{to}\"}} by={{\"{method}\"}} n={{\"{name}\"}} />"),
            ] {
                let mut told = program(&view, &used);
                told.sort();
                assert_eq!(told, wrong, "{view}\n{used}");
            }
        }
    }
}

/// A form that sends a file writes where and how in itself, and is told so there alone.
#[test]
fn a_form_that_sends_a_file_is_given_nothing_of_how() {
    let form = |to: &str, method: &str, enctype: &str| {
        format!(
            "<form method={method} enctype={enctype} action={to}>\
             <input type=\"file\" name=\"f\" aria-label=\"f\" />\
             <button type=\"submit\">go</button></form>"
        )
    };
    let (to, post, multipart) = ("\"/uploads/banner\"", "\"post\"", "\"multipart/form-data\"");
    let right = form(to, post, multipart);
    assert_eq!(told_of(BANNER, &right), Vec::<String>::new());
    for (name, given) in [
        ("action", form("{x}", post, multipart)),
        ("method", form(to, "{x}", multipart)),
        ("enctype", form(to, post, "{x}")),
    ] {
        let view = format!("{BANNER}view V(x: String) !{{}} {{\n    {given}\n}}");
        for used in ["<p>a</p>", "<V x=\"/nope\" />", "<V x=\"post\" />"] {
            let told = told_of(&view, used);
            let said = format!("is given its `{name}`, where an upload's is written in it");
            assert_eq!(told.len(), 1, "{view}\n{used}\n{told:?}");
            assert!(
                told[0].starts_with("PW5603") && told[0].ends_with(&said),
                "{told:?}"
            );
        }
    }
}

/// A form whose method only the page knows is sent by either: it is told where neither is
/// answered, once, and of its fields where only a `get` is.
#[test]
fn a_form_of_a_method_the_page_knows_is_sent_by_either() {
    let view = |to: &str, field: &str| {
        format!(
            "view V(m: String) !{{}} {{\n    <form method={{m}} action=\"{to}\">{field}\
             <button type=\"submit\">go</button></form>\n}}"
        )
    };
    let field = "<input name=\"q\" aria-label=\"q\" />";
    let nothing = "PW5041 a form is sent to `/nope`, and nothing answers it";
    for (to, field, told) in [
        ("/nope", "", Some(nothing)),
        ("/other", "", None),
        ("/other", field, Some("PW5050")),
        ("/sign-out", "", None),
        ("/sign-out", field, None),
        // This page answers a `get` there too, and takes no `q`: a `post` may be meant.
        ("/sign-out", &format!("{field} "), None),
    ] {
        let any = "page Any(n: String) {\n    route \"/{n}\"\n    view {\n        \
                   <title>{n}</title>\n        <main><p>{n}</p></main>\n    }\n}";
        let written = match field.ends_with(' ') {
            true => format!("{any}\n\n{}", view(to, field)),
            false => view(to, field),
        };
        let given_on = format!("{written}\n\nview W(n: String) !{{}} {{\n    <V m={{n}} />\n}}");
        let right = if to == "/sign-out" { "post" } else { "get" };
        // Told in the view, whatever a use of it gives.
        for (views, markup) in [
            (&written, "<p>a</p>".to_string()),
            (&written, format!("<V m=\"{right}\" />")),
            (&given_on, format!("<W n=\"{right}\" />")),
        ] {
            let got = told_of(views, &markup);
            let is_it = |t: &String| told.is_some_and(|w| t.starts_with(w));
            assert_eq!(got.len(), usize::from(told.is_some()), "{views}: {got:?}");
            assert!(got.iter().all(is_it), "{views}\n{markup}: {got:?}");
        }
    }
    // So is one whose address a use gives, and whose method that use does not know.
    for (to, told) in [
        ("/sign-out", None),
        ("/other", None),
        ("/nope", Some(nothing)),
    ] {
        let views = format!(
            "view V(to: String, m: String) !{{}} {{\n    <form method={{m}} action={{to}}>\
             <button type=\"submit\">go</button></form>\n}}\n\n\
             view W(n: String) !{{}} {{\n    <V to=\"{to}\" m={{n}} />\n}}"
        );
        let got = told_of(&views, "<p>a</p>");
        assert_eq!(got, told.into_iter().collect::<Vec<_>>(), "{to}");
    }
}

/// A use can say that a form sends a file, by its `enctype` or by what a field of it is. It is
/// told what that form is where it is written in place, beside what its view is told alone.
/// One that posts to an upload is told in its view.
#[test]
fn a_use_makes_a_form_one_that_sends_a_file() {
    let form = |to: &str, method: &str, enctype: &str, of: &str| {
        let stated = |name: &str, value: &str| match value {
            "" => String::new(),
            _ => format!(" {name}={value}"),
        };
        format!(
            "<form method=\"{method}\" action={to}{}><input{} name=\"f\" aria-label=\"f\" />\
             <button type=\"submit\">go</button></form>",
            stated("enctype", enctype),
            stated("type", of),
        )
    };
    let sorted = |mut all: Vec<String>| {
        all.sort();
        all
    };
    for to in ["\"/other\"", "\"/nope\"", "\"/uploads/banner\""] {
        for method in ["get", "post"] {
            for (enctype, of) in [
                ("\"multipart/form-data\"", ""),
                ("\"text/plain\"", ""),
                ("", "\"file\""),
                ("", "\"text\""),
            ] {
                let by_hand = told_of(BANNER, &form(to, method, enctype, of));
                let is_told = by_hand.iter().any(|t| t.starts_with("PW5603"));
                let of_an_upload = to.contains("/uploads");
                assert_eq!(is_told, of_an_upload || of != "\"text\"", "{by_hand:?}");

                let given = |value: &str, name: &str| match value {
                    "" => String::new(),
                    _ => name.to_string(),
                };
                let (e, t) = (given(enctype, "{e}"), given(of, "{t}"));
                for address in [to, "{to}"] {
                    let view = format!(
                        "{BANNER}view V(to: String, e: String, t: String) !{{}} {{\n    \
                         <p>{{to}}{{e}}{{t}}</p>\n    {}\n}}",
                        form(address, method, &e, &t)
                    );
                    let alone = told_of(&view, "<p>a</p>");
                    let or_none = |value: &str| match value {
                        "" => "\"\"".to_string(),
                        _ => value.to_string(),
                    };
                    let used = format!("<V to={to} e={} t={} />", or_none(enctype), or_none(of));
                    let told = sorted(told_of(&view, &used));
                    let expected = match of_an_upload && address == to {
                        true => alone,
                        false => [alone, by_hand.clone()].concat(),
                    };
                    let mut expected = sorted(expected);
                    expected.dedup();
                    assert_eq!(told, expected, "{view}\n{used}");
                }
            }
        }
    }
}

/// What a use gives one prop is nothing of another: a label that reads as an address is no
/// address, and the address beside it is only known where the page is asked for.
#[test]
fn a_prop_is_given_its_own_value() {
    let view = "query Name() -> String !{}\n    freshness 5.minutes\n{\n    \"x\"\n}\n\n\
                view V(to: String, label: String) !{} {\n    <a href={to}>{label}</a>\n}";
    let of = |used: &str| {
        let src = program_of(view, used);
        said(&src.replacen(
            "    view {\n        <title>t",
            "    let name = query Name()\n    view {\n        <title>t",
            1,
        ))
    };
    assert_eq!(of("<V to={name} label=\"/nope\" />"), Vec::<String>::new());
    let told = of("<V to=\"/nope\" label={name} />");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("PW5009"), "{told:?}");
}

/// A parameter is nearer than a signal of its module, in a view given one as in a page.
#[test]
fn a_prop_hides_a_signal_of_its_name() {
    let meal = "signal meal: String\n\nview V(meal: String) !{} {\n    <p>{meal}</p>\n}";
    let src = page(meal, "<V meal=\"x\" /><i>{meal}</i>")
        .replace("signal open", "provide meal = \"none\"\n    signal open");
    let by_hand = src.replace("<V meal=\"x\" />", "<p>x</p>");
    assert_eq!(template(&src).chunks, template(&by_hand).chunks);

    let src = page(meal, "<V meal={say} /><i>{meal}</i>")
        .replace("signal open", "provide meal = \"none\"\n    signal open");
    let by_hand = src.replace("<V meal={say} />", "<p>{say}</p>");
    assert_eq!(template(&src).chunks, template(&by_hand).chunks);

    // And a handler in it captures the prop.
    let press = "signal meal: String\n\nview V(meal: String) !{} {\n    signal said: String = \"\"\n    \
                 <button type=\"button\" on:press={() => said = meal}>{said}</button>\n}";
    let other = press
        .replace("V(meal", "V(dish")
        .replace("= meal", "= dish");
    let with = |view: &str, used: &str| {
        let src =
            page(view, used).replace("signal open", "provide meal = \"none\"\n    signal open");
        format!("{:?}", template(&src).chunks)
    };
    assert_eq!(
        with(press, "<V meal=\"x\" />").replace("meal", "dish"),
        with(&other, "<V dish=\"x\" />")
    );
}

/// And where the device keeps that signal, a page whose every `kept` is a prop holds none of it.
#[test]
fn a_prop_of_a_kept_signals_name_has_the_page_hold_nothing_of_the_device() {
    let held = |used: &str| {
        let views = "signal kept: String = \"a\"\n    storage device \"t-kept\"\n    \
                     privacy Device\n    conflict last_write_wins\n\n\
                     view V(kept: String) !{} {\n    <p>{kept}</p>\n}";
        let src = page(views, used);
        assert_eq!(said(&src), Vec::<String>::new(), "{src}");
        let hir = lower_file(&src, &parse_tree(&src).green);
        let hirs = [&hir];
        let ws = pw_core::resolve::Workspace::build(&hirs);
        let sigs = pw_core::signatures::Signatures::build(&ws, &hirs);
        let planned = pw_core::page_values::pages(&hirs, &ws, &sigs).remove(0);
        let device = planned.plan.expect("the page's plan").device;
        device.into_iter().map(|h| h.signal).collect::<Vec<_>>()
    };
    assert_eq!(held("<V kept={say} />"), Vec::<String>::new());
    assert_eq!(held("<V kept={say} /><i>{kept}</i>"), ["kept"]);
}

/// A view that contains itself is told where a fixed value is given on to it, too.
#[test]
fn a_view_that_contains_itself_is_given_no_fixed_value_through_another() {
    let views = "type N = N { id: Int, kids: List<N> }\n\n\
                 view T(n: N, deep: Bool) !{} {\n    <div>{n.id}{#if deep}<b>d</b>{/if}\
                 {#each n.kids as k (k.id)}<T n={k} deep={deep} />{/each}</div>\n}\n\n\
                 view W(n: N, deep: Bool) !{} {\n    <T n={n} deep={deep} />\n}\n\n\
                 view Out(n: N, d: Bool) !{} {\n    <W n={n} deep={d} />\n}";
    for used in [
        "<T n={r} deep />",
        "<W n={r} deep={true} />",
        "<Out n={r} d={true} />",
    ] {
        let src = page(views, used).replace("id: Int, say", "r: N, say");
        let found = check_sources(&[("t.pw".to_string(), src.clone())]);
        let told: Vec<_> = found.iter().flat_map(|(_, ds)| ds).collect();
        assert_eq!(told.len(), 1, "{used}\n{told:?}");
        assert_eq!(told[0].code, "PW5020");
        let at = &src[told[0].primary_span.clone()];
        assert!(used.contains(at), "{used}\n{at}");
    }
    let src = page(views, "<Out n={r} d={open} />").replace("id: Int, say", "r: N, say");
    assert_eq!(said(&src), Vec::<String>::new());
}

/// A name bound nearer than a parameter is its own, in an expression as in a block.
#[test]
fn a_name_bound_in_an_expression_is_no_prop() {
    let view = "view V(n: Int, m: Option<Int>) !{} {\n    \
                <p>{n} {match m { Some(n) => n, None => 0 }}</p>\n}";
    let used = "signal m: Option<Int> = None\n    signal open";
    let src = page(view, "<V n={3} m={m} />").replace("signal open", used);
    let by_hand = page("", "<p>3 {match m { Some(n) => n, None => 0 }}</p>");
    let by_hand = by_hand.replace("signal open", used);
    assert_eq!(template(&src).chunks, template(&by_hand).chunks);
}

/// Of a branch no fixed condition chooses, nothing is left: not what it reads either.
#[test]
fn a_branch_that_is_not_chosen_marks_nothing() {
    let kept = "signal presses: Int = 0\n    storage device \"presses\"\n    \
                privacy Device\n    conflict last_write_wins";
    for (markup, written) in [
        ("<p>{#if true}x{:else}{presses}{/if}</p>", "<p>x</p>"),
        ("<p>{#if false}{presses}{:else}x{/if}</p>", "<p>x</p>"),
        (
            "<p>{#if false}{presses}{:else if true}x{:else}{presses}{/if}</p>",
            "<p>x</p>",
        ),
        (
            "<p>{#if false}a{:else}{presses}{/if}</p>",
            "<p>{presses}</p>",
        ),
        (
            "<p>{#if false}a{:else if open}{presses}{:else}b{/if}</p>",
            "<p>{#if open}{presses}{:else}b{/if}</p>",
        ),
        // A block's markers come before what it shows, so a line break in it is kept.
        (
            "<pre>{#if false}a{:else if open}{\"\\nb\"}{/if}</pre>",
            "<pre>{#if open}{\"\\nb\"}{/if}</pre>",
        ),
    ] {
        let of = |m: &str| template(&page(kept, &format!("{m}<i>{{presses}}</i>"))).chunks;
        assert_eq!(of(markup), of(written), "{markup}");
    }
}

/// HTML drops a line break that opens a `<pre>`, and the page's text begins with it.
#[test]
fn a_pre_keeps_the_line_break_a_fixed_value_begins_with() {
    let pre = "view Code(text: String) !{} {\n    <pre>{text}</pre>\n}";
    let of = |used: &str| {
        let text = written(&page(pre, used));
        let from = text.find("<pre>").expect("a pre") + 5;
        text[from..text.find("</pre>").expect("its end")].to_string()
    };
    assert_eq!(of("<Code text=\"a\" />"), "a");
    assert_eq!(of("<Code text={\"\\nfirst\"} />"), "\n\nfirst");
    assert_eq!(of("<pre>{\"\\nfirst\"}</pre>"), "\n\nfirst");
    assert_eq!(of("<pre>a{\"\\nfirst\"}</pre>"), "a\nfirst");
    // Nothing but the first thing in it: a value before it, an element, a block.
    assert_eq!(of("<pre>{\"a\"}{\"\\nfirst\"}</pre>"), "a\nfirst");
    assert_eq!(of("<pre><br />{\"\\nfirst\"}</pre>"), "<br>\nfirst");
    assert_eq!(of("<pre><b>a</b>{\"\\nfirst\"}</pre>"), "<b>a</b>\nfirst");
    // And it is the first where what is written before it is nothing.
    assert_eq!(of("<pre>{\"\"}{\"\\nfirst\"}</pre>"), "\n\nfirst");
    assert_eq!(of("<pre>{#if true}{\"\\nfirst\"}{/if}</pre>"), "\n\nfirst");
    assert_eq!(
        of("<pre>{#if false}a{/if}{\"\\nfirst\"}</pre>"),
        "\n\nfirst"
    );
}

/// A text in braces on an element is written as one a view is given.
#[test]
fn an_attribute_in_braces_is_the_one_a_view_is_given() {
    let view = "view V(t: String) !{} {\n    <p title={t} data-t=\"{t}\">x</p>\n}";
    for text in [
        "a",
        "",
        "a & b",
        "&amp;",
        "<b>",
        "it's",
        "a \\\"b\\\"",
        "it's \\\"b\\\"",
        "a\\nb",
        "a \\{ b",
    ] {
        let braces = format!("<p title={{\"{text}\"}} data-t={{\"{text}\"}}>x</p>");
        let given = format!("<V t={{\"{text}\"}} />");
        assert_eq!(
            template(&page("", &braces)).chunks,
            template(&page(view, &given)).chunks,
            "{text}"
        );
    }
}

/// One that is there or not is what a value of it is, in braces as given to a view: an empty
/// text is not there.
#[test]
fn an_attribute_that_is_there_or_not_is_asked_which() {
    let view = "view V(h: String) !{} {\n    <p hidden={h}>x</p>\n}";
    for (text, place) in [("", "<p>x</p>"), ("until-found", "<p hidden>x</p>")] {
        let place = template(&page("", place)).chunks;
        for used in [
            format!("<p hidden={{\"{text}\"}}>x</p>"),
            format!("<V h=\"{text}\" />"),
        ] {
            assert_eq!(template(&page(view, &used)).chunks, place, "{used}");
        }
    }
}

/// HTML drops a line break that a `<textarea>` opens with, so one that its value begins
/// with is written twice, as the renderer writes one it is given.
#[test]
fn a_textarea_keeps_the_line_break_a_fixed_value_begins_with() {
    for text in ["\n", "\nx", "\n\nx", "x\n", "x", "", "\r\nx"] {
        let source = text.replace('\n', "\\n").replace('\r', "\\r");
        let used = format!("<textarea aria-label=\"a\" value={{\"{source}\"}}></textarea>");
        let html = written(&page("", &used));
        let content = pw_render::escape::content(text);
        let held = format!("<textarea aria-label=\"a\">{content}</textarea>");
        assert!(html.contains(&held), "{used}\n{html:?}\n{held:?}");
    }
}
