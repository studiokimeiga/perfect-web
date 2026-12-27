//! **A `<style>` is CSS, as it is written** (ADR-0464).
//!
//! Until 2026-12-27 no page could hold a stylesheet: a brace in a `<style>`
//! opened a hole. And a `>` in one was sent as `&gt;`, which HTML does not
//! read back there, so `ul > li` was no selector.
//!
//! - What a page is sent is the text as it is written, and nothing else: the
//!   host allows a page's `<style>` by the hash of its text (ADR-0333).
//! - No value is in it. What was written for one is refused (PW5023), as each
//!   was before, and not sent as text.
//! - What it fetches is this origin's (PW5052).

use pw_core::check::{Unit, check_program_sources, check_sources};
use pw_core::lower::lower_file;

/// A page whose `<main>` holds `markup`, its names a parameter, a signal, a
/// binding and a view's.
fn page(markup: &str) -> String {
    format!(
        "module t\n\ntype Row = Row {{ id: String, color: String }}\n\n\
         view Chip(tone: String) !{{}} {{\n    <b style={{tone}}>chip</b>\n}}\n\n\
         page P(id: String) {{\n    route \"/p/{{id}}\"\n    cache private\n\n    \
         signal dark: Bool = false\n    signal last: Option<String> = None\n    \
         signal rows: List<Row> = [Row {{ id: \"1\", color: \"red\" }}, Row {{ id: \"2\", color: \"blue\" }}]\n\n    \
         view {{\n        <title>T</title>\n        <main>\n            <h1>T</h1>\n            \
         {markup}\n        </main>\n    }}\n}}\n"
    )
}

fn found(markup: &str) -> Vec<pw_core::diagnostics::Diagnostic> {
    check_sources(&[("t.pw".to_string(), page(markup))])
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .collect()
}

fn reported(markup: &str) -> Vec<String> {
    found(markup)
        .into_iter()
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// The page as the renderer writes it.
fn rendered(markup: &str) -> String {
    let src = page(markup);
    let parsed = pw_syntax::parse_tree(&src);
    assert!(parsed.ok(), "{src}\n{:?}", parsed.errors);
    let unit = Unit {
        path: "t.pw".to_string(),
        hir: lower_file(&src, &parsed.green),
        src,
    };
    let templates: Vec<pw_render::Template> = pw_core::template_ir::build(&[&unit.hir])
        .iter()
        .map(|t| serde_json::from_value(serde_json::to_value(t).expect("writes")).expect("reads"))
        .collect();
    let page = templates.iter().find(|t| t.path == "t.P~ui");
    let compiled = pw_core::backend::signals::compile(&[unit]).expect("checks");
    let signals = compiled.iter().find(|c| c.page == "t.P~ui");
    let value = |v: &serde_json::Value| pw_render::Value::from_wire(v).expect("a value");
    let mut env = pw_render::Env::new().set("id", value(&serde_json::json!("7")));
    for s in signals.expect("the page").signals.as_ref().expect("data") {
        env = env.set(&s.name, value(&s.initial));
    }
    pw_render::render(page.expect("the page"), &env, &templates).expect("renders")
}

/// Each `<style>`'s text, read as the host's policy reads it to hash it
/// (`spikes/own-renderer/server/src/csp.rs`): from its tag's end to the next
/// `</style`, in any case, and no escape read.
fn styles(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find("<style") {
        rest = &rest[open..];
        rest = &rest[rest.find('>').expect("the tag's end") + 1..];
        let end = rest.to_ascii_lowercase().find("</style").expect("its end");
        out.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    out
}

#[test]
fn a_page_is_sent_its_css_as_it_is_written() {
    for css in [
        "p { color: red }",
        "\n                ul > li + li { margin: 0 }\n                @media (width < 40rem) { p { margin: 0 } }\n            ",
        "/* it's { \"here\" } & </p> */ p::before { content: \"<b> & > {\" }",
        ".card { &:hover { color: red } --x: {} }",
        "\r\np { }\r\n",
        "p { color: red } // a rule, and not a comment\n",
    ] {
        let markup = format!("<style>{css}</style><p>after</p>");
        assert_eq!(reported(&markup), Vec::<String>::new(), "{css}");
        let html = rendered(&markup);
        assert_eq!(styles(&html), [css], "{html}");
        assert!(html.contains("</style><p>after</p>"), "{html}");
    }
    // Text anywhere else is still text.
    assert!(rendered("<p>a > b</p>").contains("<p>a &gt; b</p>"));
    // An attribute of its own is the page's, and may be a value.
    let html = rendered("<style media={id}>a > b { }</style>");
    assert_eq!(styles(&html), ["a > b { }"]);
    assert!(html.contains("media=\"7\""), "{html}");
}

/// Rendered once for each row, it is the same text each time: one hash.
#[test]
fn a_style_in_a_loop_is_the_same_text_each_time() {
    let markup =
        "{#each rows as row (row.id)}<div><style>b > i { }</style>{row.color}</div>{/each}";
    assert_eq!(reported(markup), Vec::<String>::new());
    let html = rendered(markup);
    assert_eq!(styles(&html), ["b > i { }", "b > i { }"], "{html}");
}

#[test]
fn what_was_written_for_a_value_is_refused_and_not_sent_as_text() {
    let refused = "is no CSS: no value is written into a stylesheet";
    for (css, said) in [
        ("{id}", "`{id}`"),
        ("p { color: {id} }", "`{id}`"),
        (":root { --accent: {row.color} }", "`{row.color}`"),
        (".card-{id} { color: red }", "`{id}`"),
        ("p { background: url(/images/{id}.png) }", "`{id}`"),
        (
            "p { color: {if dark { \"red\" } else { \"blue\" }} }",
            "`{if dark { \"red\" } else { \"blue\" }}`",
        ),
        ("{#if dark} p { color: red } {/if}", "`{#if dark}`"),
        (
            "p { color: {id\n   |> tones.of_a_long_name(\"and\", \"more\", \"and more\")} }",
            "`{id |> tones.of_a_long_name(\"and\", \"more\u{2026}}`",
        ),
    ] {
        assert_eq!(
            reported(&format!("<style>{css}</style>")),
            [format!("PW5023 {said} in a `<style>` {refused}")],
            "{css}"
        );
    }
    // Two are one defect, said at the first, and beside the second.
    let markup = "<style>p { color: {id}; margin: {gap} }</style>";
    let both = found(markup);
    assert_eq!(both.len(), 1, "{both:#?}");
    let d = &both[0];
    let src = page(markup);
    assert_eq!(&src[d.primary_span.clone()], "{id}");
    assert_eq!(&src[d.related[0].span.clone()], "{gap}");
    // Two stylesheets are two.
    assert_eq!(reported("<style>{id}</style><style>{id}</style>").len(), 2);
}

/// In a string any text is CSS. A name the program has is taken for the
/// value, and any other is the text it is.
#[test]
fn a_string_that_names_a_value_is_refused() {
    for name in ["id", "dark", "rows", "row.color", "kept"] {
        let markup = format!(
            "<ul>{{#each rows as row (row.id)}}<li>{{row.id}}</li>{{/each}}</ul>\
             {{#match last}}{{:Some(kept)}}<p>{{kept}}</p>{{:None}}<p>none</p>{{/match}}\
             <style>p::before {{ content: '{{{name}}}' }}</style>"
        );
        assert_eq!(
            reported(&markup),
            [format!(
                "PW5023 `{{{name}}}` in a CSS string is that text, and not the value: no value \
                 is written into a stylesheet"
            )]
        );
    }
    for css in [
        "p::before { content: \"{other}\" }",
        "p::before { content: \"{\" }",
        "/* {id} */ p { color: red }",
        // As text, where a program has the name.
        "p::before { content: \"\\7b id}\" }",
    ] {
        let markup = format!("<style>{css}</style>");
        assert_eq!(reported(&markup), Vec::<String>::new(), "{css}");
    }
}

/// What the message says to write instead is one the compiler takes.
#[test]
fn what_the_refusal_offers_is_accepted() {
    for markup in [
        "<style>.dark { color: white } .light { color: black }</style>\
         <p class={if dark { \"dark\" } else { \"light\" }}>x</p>",
        "<p style={id}>x</p>",
        "<Chip tone={id} />",
    ] {
        assert_eq!(reported(markup), Vec::<String>::new(), "{markup}");
    }
    // A signal is no `style`, as the message says.
    assert_eq!(reported("<Chip tone={id} /><p style={rows}>x</p>").len(), 1);
}

#[test]
fn a_stylesheet_loads_from_its_pages_origin() {
    let refused = |origin: &str| {
        format!(
            "PW5052 a `<style>` in `P` loads from `{origin}`, another origin: a page loads from \
             its own"
        )
    };
    for (css, origin) in [
        ("@import \"https://x.y/a.css\";", "https://x.y"),
        ("@import url(//x.y/a.css);", "//x.y"),
        (
            "p { background: url(\"https://x.y/a.png\") }",
            "https://x.y",
        ),
        ("p { background: url(\\68ttps://x.y/a.png) }", "https://x.y"),
        (
            "@font-face { font-family: A; src: url(https://x.y/a.woff2) }",
            "https://x.y",
        ),
        (
            "p { background: image-set(\"https://x.y/a.png\" 1x) }",
            "https://x.y",
        ),
    ] {
        let markup = format!("<style>{css}</style>");
        assert_eq!(reported(&markup), [refused(origin)], "{css}");
    }
    // A `data:` image is one a page is allowed only by a stylesheet file, and
    // the refusal says so.
    let data = found("<style>p { background: url(data:image/png;base64,AA==) }</style>");
    assert_eq!(data.len(), 1, "{data:#?}");
    let d = &data[0];
    assert_eq!(format!("{} {}", d.code, d.message), refused("data:"));
    assert_eq!(d.repairs.len(), 2);
    for css in [
        "@import \"/a.css\";",
        "p { background: url(/a.png) } q { mask: url(#m) }",
        "@namespace svg url(http://www.w3.org/2000/svg);",
        "/* https://x.y */ p::before { content: \"https://x.y\" }",
    ] {
        let markup = format!("<style>{css}</style>");
        assert_eq!(reported(&markup), Vec::<String>::new(), "{css}");
    }
}

/// Inside an `<svg>` HTML reads a `<style>` as markup, so what it would read
/// otherwise is not sent there, through a view as in place.
#[test]
fn a_style_where_html_reads_markup_holds_none() {
    // As a build says it: it is the template's writing that is refused.
    let built = |markup: &str| -> Vec<String> {
        check_program_sources(&[("t.pw".to_string(), page(markup))])
            .into_iter()
            .flat_map(|(_, ds)| {
                ds.into_iter()
                    .map(|d| format!("{} {}", d.code, d.message))
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    for markup in [
        "<svg><style>@media (width < 9px) { a { } }</style></svg>",
        "<svg><g><style>a { fill: url(\"#a&amp;b\") }</style></g></svg>",
        "<svg><style>a::before { content: \"&#60;\" }</style></svg>",
        // Each name in any case, as HTML reads it.
        "<sVG><style>@media (width < 9px) { a { } }</style></sVG>",
        "<mATH><style>@media (width < 9px) { a { } }</style></mATH>",
        "<svg><foreignObject><svg><style>@media (width < 9px) { a { } }</style></svg></foreignObject></svg>",
    ] {
        let said = built(markup);
        assert_eq!(said.len(), 1, "{markup}\n{said:#?}");
        assert!(said[0].starts_with("PW6601 "), "{said:#?}");
        assert!(
            said[0].contains("HTML reads a `<style>` inside an `<svg>`"),
            "{said:#?}"
        );
    }
    for markup in [
        "<svg><style>g > a { &:hover { fill: red } }</style></svg>",
        "<svg><foreignObject><style>@media (width < 9px) { a { } }</style></foreignObject></svg>",
        "<svg><foreignobject><style>@media (width < 9px) { a { } }</style></foreignobject></svg>",
        "<svg></svg><style>@media (width < 9px) { a { } }</style>",
    ] {
        assert_eq!(built(markup), Vec::<String>::new(), "{markup}");
        assert_eq!(styles(&rendered(markup)).len(), 1, "{markup}");
    }
}
