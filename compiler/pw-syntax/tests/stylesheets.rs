//! **A `<style>`'s text is CSS, as it is written** (ADR-0464).
//!
//! Until 2026-12-27 a brace in it opened a hole, as in any markup text, so
//! `<style>p { color: red }</style>` was refused with "expected `}` to close
//! an interpolation, found `:`". Its text is one token now, up to `</style`,
//! as HTML reads it. No value can be written there, since nothing in it is
//! read as the program's; what someone wrote meaning one, `{css}`, is found
//! by reading the text as CSS, where such braces are none.

use pw_syntax::stylesheet::{self, Open, Sheet};
use pw_syntax::{SyntaxKind as K, SyntaxNode, format_source, meaning_kept, parse_tree, tree_text};

fn holes(css: &str) -> Vec<&str> {
    let sheet = stylesheet::read(css);
    assert_eq!(sheet.open, None, "{css}");
    assert_eq!(sheet.stray, None, "{css}");
    sheet.holes.iter().map(|h| &css[h.clone()]).collect()
}

fn page(markup: &str) -> String {
    format!("view V(css: String) !{{}} {{\n    <main>{markup}<p>next</p></main>\n}}\n")
}

/// Each `<style>`'s parts that are not its tags.
fn inside(root: &SyntaxNode) -> Vec<Vec<(K, String)>> {
    root.descendants()
        .filter(|n| n.kind() == K::Element)
        .filter(|n| {
            n.children()
                .find(|c| c.kind() == K::OpenTag)
                .and_then(|o| o.children().find(|c| c.kind() == K::Name))
                .is_some_and(|name| stylesheet::is_style(&name.text().to_string()))
        })
        .map(|n| {
            n.children_with_tokens()
                .filter(|c| !matches!(c.kind(), K::OpenTag | K::CloseTag))
                .map(|c| (c.kind(), c.to_string()))
                .collect()
        })
        .collect()
}

// --- the text as CSS ---------------------------------------------------------

#[test]
fn ordinary_css_holds_no_value() {
    for css in [
        "",
        "p { color: red }",
        "p{color:red}",
        "p {}",
        "p { }",
        "p { /* later */ }",
        "p { ; }",
        "p { color: red; }\n\nul > li + li ~ li { margin: 0 }",
        // Nested rules, with and without a declaration beside them.
        ".card { .title { font-weight: 700 } }",
        ".card { &:hover { color: red } & > a { color: blue } }",
        "a { color: red; &:hover { color: blue } }",
        "a:hover { color: red }",
        "nav { a:hover { } }",
        // At-rules, one inside another, and ones that hold no block.
        "@media (min-width: 40rem) { p { margin: 0 } }",
        "@media print { @supports (display: grid) { p { display: grid } } }",
        "@supports not (display: grid) { p { float: left } }",
        "@layer base, page; @layer base { p { margin: 0 } }",
        "@keyframes spin { from { rotate: 0deg } 50.5% { rotate: 1turn } to { rotate: 2turn } }",
        "@container card (width > 20rem) { p { color: red } }",
        "@property --x { syntax: \"<length>\"; inherits: false; initial-value: 0px }",
        "@page { @top-left { content: \"x\" } }",
        "p { @apply --mixin; }",
        "@charset \"utf-8\"; @import \"/a.css\" layer(base);",
        // Custom properties, whose value may be braces.
        ":root { --x: {} }",
        ":root { --x:{}; --y: { color: red }; --z: 1 }",
        ":root { --x: 1px { a: b } }",
        // Strings, comments and addresses that hold braces.
        "p::before { content: \"{\" } p::after { content: '}' }",
        "p::before { content: \"{css}\" }",
        "p::before { content: \"\\\"{\" }",
        "p { /* { css } */ color: red }",
        "/* {css} */",
        "p { background: url(\"/a{b}.png\") }",
        "p { background: url( /a\\).png ) }",
        // Escapes, letters that are not ASCII, and the old hacks.
        ".a\\{b\\} { color: red }",
        "p { co\\6c or: red }",
        ".\u{e9}t\u{e9} { --\u{1f600}: 1 }",
        ".clearfix { *zoom: 1 }",
        "p { _height: 1px }",
        "<!-- p { color: red } -->",
        "[data-x=\"{\"] , .a:not(.b, [c]) { color: rgb(1 2 3 / calc(1 * 2)) }",
        // An old habit, a `(` left open, is a browser's to read.
        "p { width: calc(1px } q { color: red }",
        "@media (width < 40rem) { p { color: red } }",
        "@function --half(--x <length>) { result: calc(var(--x) / 2) }",
        // An address with a brace of its own, and its rule's after it.
        "p { background: url(/a{b.png) } q { color: red }",
    ] {
        assert_eq!(holes(css), Vec::<&str>::new(), "{css}");
    }
}

#[test]
fn braces_someone_meant_as_a_value_are_no_css() {
    for (css, found) in [
        // What stands alone: no rule begins with its braces.
        ("{css}", vec!["{css}"]),
        ("{theme.css}", vec!["{theme.css}"]),
        ("{ css }", vec!["{ css }"]),
        ("{raw_html(css)}", vec!["{raw_html(css)}"]),
        ("p { color: red } {more}", vec!["{more}"]),
        ("p { color: red; {more} }", vec!["{more}"]),
        ("{@html css}", vec!["{@html css}"]),
        ("{ color: red }", vec!["{ color: red }"]),
        ("{}", vec!["{}"]),
        // As a property's value.
        ("p { color: {c} }", vec!["{c}"]),
        ("p { color:{theme.color}; }", vec!["{theme.color}"]),
        ("p { color: /* c */ {c} }", vec!["{c}"]),
        ("p { color: ${c} }", vec!["{c}"]),
        ("p { color: {\"red\"} }", vec!["{\"red\"}"]),
        ("p { margin: 0 {m}px }", vec!["{m}"]),
        ("p { width: calc({w} * 2) }", vec!["{w}"]),
        (
            "p { color: {dark ? \"a\" : \"b\"} }",
            vec!["{dark ? \"a\" : \"b\"}"],
        ),
        ("p { color: {style: c} }", vec!["{style: c}"]),
        (":root { --accent: {theme.accent} }", vec!["{theme.accent}"]),
        // An `if`, whose own braces are part of it.
        (
            "p { color: {if dark { \"black\" } else { \"white\" }} }",
            vec!["{if dark { \"black\" } else { \"white\" }}"],
        ),
        // In a selector, an at-rule's condition and an address.
        (".card-{id} { color: red }", vec!["{id}"]),
        ("{selector} { color: red }", vec!["{selector}"]),
        ("@media {query} { p { color: red } }", vec!["{query}"]),
        (
            "@media (min-width: {w}px) { p { color: red } }",
            vec!["{w}"],
        ),
        ("p { background: url(/images/{id}.png) }", vec!["{id}"]),
        // A template's block.
        (
            "{#if dark} p { color: red } {/if}",
            vec!["{#if dark}", "{/if}"],
        ),
        (
            "p { {#if dark} color: red {:else} color: blue {/if} }",
            vec!["{#if dark}", "{:else}", "{/if}"],
        ),
        // A declaration that is not one: nothing a browser keeps.
        ("p { color red }", vec!["{ color red }"]),
    ] {
        assert_eq!(holes(css), found, "{css}");
    }
}

/// Any text is CSS in a string, so a name in braces there is only noted: the
/// checker asks whether the program has one.
#[test]
fn a_name_in_a_strings_braces_is_noted() {
    let quoted = |css: &str| -> Vec<String> {
        let sheet = stylesheet::read(css);
        let found = sheet.quoted.into_iter();
        found.map(|r| css[r].to_string()).collect()
    };
    assert_eq!(quoted("p { content: '{css}' }"), ["{css}"]);
    assert_eq!(
        quoted("p { background: url(\"/{ a.b_c }/{d}\") }"),
        ["{ a.b_c }", "{d}"]
    );
    // An expression too, and whatever else reads a name.
    for held in ["{f(id)}", "{a ++ b}", "{a |> f}", "{a b}", "{if a}"] {
        assert_eq!(quoted(&format!("p {{ content: '{held}' }}")), [held]);
    }
    // One that holds a text, as Pleris writes it: to CSS its string ends there.
    assert_eq!(quoted("p { content: \"{f(id, \"a\")}\" }"), ["{f(id, \""]);
    assert_eq!(
        quoted("p { background: url(\"/{if dark { \"a\" } else { \"b\" }}.png\") }"),
        ["{if dark { \""]
    );
    for css in [
        "p { content: \"{\" }",
        "p { content: \"{\" attr(id) \"}\" }",
        "p { content: \"{}\" }",
        "p { content: \"{ }\" }",
        "p { content: \"{1}\" }",
        "p { content: \"{.a}\" }",
        // A text's own names, and a `{` that is said to be text.
        "p { content: \"{ size: 1 }\" }",
        "p { content: \"{ \\\"size\\\": 1 }\" }",
        "p { content: \"\\{id}\" }",
        "p { content: \"\\\"\\{f(id)}\" }",
        // A drawing's own stylesheet.
        "p { background: url(\"data:image/svg+xml,<style>a{fill:red}b{x y}</style>\") }",
        "p { background: url(\"data:image/svg+xml,<style>a{fill\") }",
        "p { content: \"} {\" }",
        "/* '{css}' */",
    ] {
        assert_eq!(quoted(css), Vec::<String>::new(), "{css}");
    }
}

#[test]
fn what_a_stylesheet_fetches_is_found_as_a_browser_reads_it() {
    let addresses = |css: &str| -> Vec<String> {
        let found = stylesheet::read(css).addresses.into_iter();
        found.map(|(_, text)| text).collect()
    };
    for (css, found) in [
        ("@import \"/a.css\";", vec!["/a.css"]),
        ("@IMPORT '//x.y/a.css' screen;", vec!["//x.y/a.css"]),
        ("@import url(https://x.y/a.css);", vec!["https://x.y/a.css"]),
        ("@import url( \"/a.css\" ) layer(\"b\");", vec!["/a.css"]),
        ("p { background: URL( /a.png ) }", vec!["/a.png"]),
        ("p { background: u\\72 l(/a.png) }", vec!["/a.png"]),
        (
            "p { background: url(\\68 ttps://x.y/a.png) }",
            vec!["https://x.y/a.png"],
        ),
        (
            "p { background: url(data:image/png;base64,AA//*=) }",
            vec!["data:image/png;base64,AA//*="],
        ),
        (
            "p { background: image-set(\"/a.png\" 1x, url(\"/b.png\") 2x type(\"image/png\")) }",
            vec!["/a.png", "/b.png"],
        ),
        ("p { mask: url(#m) }", vec!["#m"]),
        (
            "@font-face { src: local(\"A\"), url(/a.woff2) format(\"woff2\") }",
            vec!["/a.woff2"],
        ),
        // Names a vocabulary, and fetches nothing.
        ("@namespace svg url(http://www.w3.org/2000/svg);", vec![]),
        ("@namespace url(\"http://www.w3.org/2000/svg\");", vec![]),
        // No address: a comment, a string, another name.
        (
            "/* url(https://x.y) */ p { content: \"url(https://x.y)\" }",
            vec![],
        ),
        ("p { width: curl(/a) }", vec![]),
        (
            "@layer x; @media screen { a[href=\"https://x.y\"] { color: red } }",
            vec![],
        ),
    ] {
        assert_eq!(addresses(css), found, "{css}");
    }
}

#[test]
fn what_a_text_ends_inside_of_is_said() {
    let open = |css: &str| stylesheet::read(css).open;
    assert_eq!(open("p { /* a"), Some((Open::Comment, 4)));
    assert_eq!(open("p { content: \"a"), Some((Open::String, 13)));
    assert_eq!(open("p { content: 'a\\"), Some((Open::String, 13)));
    assert_eq!(open("p { mask: url(/a"), Some((Open::Address, 10)));
    assert_eq!(open("q {} p { color: red"), Some((Open::Block, 7)));
    assert_eq!(
        open("@media print { p { color: red }"),
        Some((Open::Block, 13))
    );
    // CSS ends a string at its line.
    assert_eq!(open("p { content: \"a\n}"), None);
    assert_eq!(open("p { content: \"a\\\n b\\\r\n c\" }"), None);
    assert_eq!(open("p { color: rgb(1 }"), None);
    let stray = |css: &str| stylesheet::read(css).stray;
    assert_eq!(stray("p { } }"), Some(6));
    assert_eq!(stray("p { content: \"}\" /* } */ }"), None);
}

/// Every reading of a text cut anywhere, a wide character and an escape at
/// its end included, ends, and each place it names is one.
#[test]
fn any_text_is_read_to_its_end() {
    let css = "@import url(\\68é\\\u{1f600}/{a}); p{--x:{};c:\"\\é{b}\\1F600 \"}/*é*/url( é\\";
    for (from, _) in css.char_indices() {
        for to in (from..=css.len()).filter(|n| css.is_char_boundary(*n)) {
            let text = &css[from..to];
            let Sheet {
                holes,
                quoted,
                addresses,
                ..
            } = stylesheet::read(text);
            for r in holes {
                assert!(text[r.clone()].starts_with('{') && text[r].ends_with('}'));
            }
            for r in quoted {
                assert!(text[r.clone()].starts_with('{') && text[r].ends_with(['}', '"']));
            }
            for (r, _) in addresses {
                assert!(text.get(r).is_some());
            }
        }
    }
}

// --- the text in a template --------------------------------------------------

#[test]
fn a_styles_text_is_one_text_as_it_is_written() {
    for css in [
        "p { color: red }",
        "\n    ul > li { color: red }\n\n\t.a::before { content: \"</p> // {\" }\n  ",
        "/* it's {here} */ p{--x:{}}",
        "// no comment of CSS's\n p { color: red }",
        "a[href^=\"http://x\"] { color: red } <!-- & -->",
        " ",
    ] {
        for (open, close) in [
            ("<style>", "</style>"),
            ("<style media=\"print\">", "</STYLE>"),
            ("<sTYLE\n>", "</style\n>"),
        ] {
            let src = page(&format!("{open}{css}{close}"));
            let p = parse_tree(&src);
            assert!(p.ok(), "{src}\n{:?}", p.errors);
            assert_eq!(tree_text(&p.green), src);
            assert_eq!(inside(&p.green), [[(K::Text, css.to_string())]], "{src}");
            assert!(src.contains("<p>next</p>"));
            let next = p.green.descendants().filter(|n| n.kind() == K::Element);
            assert!(next.map(|n| n.to_string()).any(|t| t == "<p>next</p>"));
        }
    }
    // Empty, written either way: no text.
    for markup in ["<style></style>", "<style/>", "<style />"] {
        let p = parse_tree(&page(markup));
        assert!(p.ok(), "{markup}\n{:?}", p.errors);
        assert_eq!(inside(&p.green), [Vec::new()], "{markup}");
    }
}

/// Where CSS may write a `<`, no tag begins.
#[test]
fn a_type_in_css_is_no_markup() {
    for css in [
        "@function --half(--x <length>) returns <length> { result: 1px }",
        "p { width: attr(data-w type(<length>)) }",
        "p { --syntax: <length> }",
        "@media (width <style) { }",
    ] {
        let sheet = stylesheet::read(css);
        assert_eq!((sheet.markup, sheet.another), (None, None), "{css}");
    }
}

/// An element's name holds its hyphens. Until ADR-0464 it ended at the first,
/// so `<style-guide>` was sent as a `<style>`.
#[test]
fn an_elements_name_holds_its_hyphens() {
    for (tag, name) in [
        ("<style-guide>a</style-guide>", "style-guide"),
        ("<my-card class=\"x\">a</my-card>", "my-card"),
        ("<my-card-2>a</my-card-2>", "my-card-2"),
        ("<my--card_a>a</my--card_a>", "my--card_a"),
        // No void element, and so it has a closing tag.
        ("<br-x>a</br-x>", "br-x"),
        ("<map-pin />", "map-pin"),
        // Controls: a name with none. `<card -x>` is refused (ADR-0469).
        ("<card class=\"x\">a</card>", "card"),
        ("<h1>a</h1>", "h1"),
    ] {
        let src = page(tag);
        let p = parse_tree(&src);
        assert!(p.ok(), "{tag}\n{:?}", p.errors);
        assert_eq!(tree_text(&p.green), src);
        let element = p.green.descendants().find(|n| n.to_string() == tag);
        assert!(element.is_some(), "{tag}: one element");
        let open = element.and_then(|e| e.children().find(|c| c.kind() == K::OpenTag));
        let named = open.and_then(|o| o.children().find(|c| c.kind() == K::Name));
        assert_eq!(named.map(|n| n.text().to_string()).as_deref(), Some(name));
    }
}

/// **What HTML names a `<style>`, and what the tree does, is read as one**,
/// however its tag is written: a name read two ways was how a value got into
/// a stylesheet. HTML's ends at a space, a `/` or a `>`.
#[test]
fn no_spelling_of_a_style_holds_a_value() {
    let mut styles = 0;
    for after in [
        "", " .x", "\n.x", " //\n.x", ". x", ".", ".1", ". ", ".-x", "..x", ".=x", "-", "--", "->",
        "-x", "_", "1", ":", ":x", "/x", "\n", "\"", "'x'", "=", "=x", " =", ">", "<", "{css}",
        " {css}", "/*x*/", "\u{e9}", "-\u{e9}",
    ] {
        for name in ["style", "sTyLe"] {
            for close in [format!("{name}{after}"), name.to_string()] {
                let src = page(&format!("<{name}{after}>{{css}}</{close}>"));
                let p = parse_tree(&src);
                assert_eq!(tree_text(&p.green), src);
                // The next tag begins before this one ends: it holds what
                // follows it as any element does, and is refused (ADR-0469).
                if after == "<" {
                    assert!(!p.ok(), "{src}");
                    continue;
                }
                let found = inside(&p.green);
                let ends = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>');
                let tag = format!("{name}{after}>");
                if tag.split(ends).next() == Some(name) {
                    assert_eq!(found.len(), 1, "{src}");
                }
                for held in found {
                    styles += 1;
                    let kinds: Vec<K> = held.iter().map(|(kind, _)| *kind).collect();
                    assert!(kinds.iter().all(|k| *k == K::Text), "{src}\n{kinds:?}");
                }
            }
        }
    }
    assert!(styles > 40, "only {styles} were read as one");
}

/// Controls: only `<style>` is read so. A brace in any other element's text
/// opens a hole, a view may be named `Style`, and `<style-guide>` is an
/// element of its own.
#[test]
fn another_elements_braces_still_open_a_hole() {
    for markup in [
        "<p>{css}</p>",
        "<pre>{css}</pre>",
        "<Style>{css}</Style>",
        "<style-guide>{css}</style-guide>",
        "<styles>{css}</styles>",
        "<style>p { color: red }</style><p>{css}</p>",
    ] {
        let p = parse_tree(&page(markup));
        assert!(p.ok(), "{markup}\n{:?}", p.errors);
        let held = p.green.descendants();
        let found: Vec<String> = held
            .filter(|n| n.kind() == K::Interpolation)
            .map(|n| n.to_string())
            .collect();
        assert_eq!(found, ["{css}"], "{markup}");
    }
}

#[test]
fn a_styles_opening_tag_is_known() {
    for (html, opens) in [
        ("<style>", true),
        ("<STYLE media=a>", true),
        ("<style\n>", true),
        ("<style/>", true),
        ("<style-guide>", false),
        ("<styles>", false),
        ("</style>", false),
        ("<styl", false),
        ("<style", false),
        ("<sté", false),
    ] {
        assert_eq!(stylesheet::opens(html), opens, "{html}");
    }
}

/// Each says what is wrong once, where it is, and the file goes on after it.
#[test]
fn a_style_that_does_not_end_is_said_once() {
    let unclosed = ("`<style>` is not closed", "<style>");
    for (markup, (message, at)) in [
        ("<style>p { color: red }", unclosed),
        ("<style>", unclosed),
        // One further on does not close it.
        ("<style>p {}<p>a</p><style>q {}</style>", unclosed),
        // Nor does the end of the element it is in, which that ends.
        ("<div><style>p {}</div>", unclosed),
        ("<DIV><style>p {}</div>", unclosed),
        // One of an element that is not open was meant for the style.
        (
            "<style>p {}</p>",
            ("`</p>` does not close the `<style>`", "</p>"),
        ),
        (
            "<style>p { color: red }</stlye>",
            ("`</stlye>` does not close the `<style>`", "</stlye>"),
        ),
        (
            "<style>p {}</styl ><b>x</b><style>q {}</style>",
            ("`</styl >` does not close the `<style>`", "</styl >"),
        ),
        (
            "<style>p {} <b>x</b> q {}</style>",
            (
                "this is markup, and a `<style>` holds CSS alone",
                "<b>x</b>",
            ),
        ),
        (
            "<p><style>p {} </p> q {}</style></p>",
            ("this is markup, and a `<style>` holds CSS alone", "</p> q"),
        ),
        // In one that is closed it was meant for nothing: writing `</style>` in
        // its place would leave two.
        (
            "<style>p {} </b> q {}</style>",
            ("this is markup, and a `<style>` holds CSS alone", "</b> q"),
        ),
        // One tag alone, and a `<style>` that a comment names opens none.
        (
            "<style><link rel=\"stylesheet\" href=\"/app.css\"></style>",
            ("this is markup, and a `<style>` holds CSS alone", "<link"),
        ),
        (
            "<style>/* like <style> */ p {} <br> q {}</style>",
            ("this is markup, and a `<style>` holds CSS alone", "<br>"),
        ),
        (
            "<style>p {} }</style>",
            ("this `}` closes nothing in the `<style>`", "}</style>"),
        ),
        (
            "<style>p { color: red</style>",
            (
                "this `{` in the `<style>` is not closed",
                "{ color: red</style>",
            ),
        ),
        (
            "<style>p::before { content: \"</style>\" }</style>",
            (
                "`</style` ends the `<style>` here, inside a CSS string",
                "</style>\" }",
            ),
        ),
        (
            "<style>/* not </STYLE> here */ p {}</style>",
            (
                "`</style` ends the `<style>` here, inside a CSS comment",
                "</STYLE> here",
            ),
        ),
        (
            "<style>p { background: url(data:,</style>) }</style>",
            (
                "`</style` ends the `<style>` here, inside a CSS address",
                "</style>) }",
            ),
        ),
    ] {
        let src = page(markup);
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        let said: Vec<(&str, &str)> = p.errors.iter().map(|e| (e.code, &e.message[..])).collect();
        assert_eq!(said, [("PW0006", message)], "{src}");
        assert!(src[p.errors[0].span.start..].starts_with(at), "{src}");
        assert!(p.errors[0].help.is_some());
        let mut elements = p.green.descendants().filter(|n| n.kind() == K::Element);
        assert!(elements.any(|n| n.to_string() == "<p>next</p>"), "{src}");
    }
    // The last thing in a page, with no tag after it; and another's `<style>`
    // further on.
    for next in ["<p>w</p>", "<div><style>q {}</style></div>"] {
        let src = format!(
            "view V() !{{}} {{\n    <style>p {{ color: red }}\n}}\n\nview W() !{{}} {{\n    {next}\n}}\n"
        );
        let p = parse_tree(&src);
        assert_eq!(p.errors.len(), 1, "{:?}", p.errors);
        assert_eq!(p.errors[0].message, "`<style>` is not closed");
        let views = p.green.children().filter(|n| n.kind() == K::UiDecl);
        assert_eq!(views.count(), 2);
    }
    // Escaped, as its help says, a string may hold it.
    let src = page("<style>p::before { content: \"<\\/style>\" }</style>");
    assert!(parse_tree(&src).ok());
}

/// **Nothing in a `<style>` is ever the program's**, whatever is written
/// there: where a file parses, each holds one text or nothing, and no text
/// holds the tag that would end it.
#[test]
fn no_text_puts_a_value_in_a_style() {
    const PIECES: &[&str] = &[
        "{css}",
        "{",
        "}",
        "\"",
        "'",
        "/*",
        "*/",
        "\\",
        "<",
        ">",
        "</",
        "</style>",
        "</STYLE >",
        "<style>",
        "<style/>",
        "{#if a}",
        "{/if}",
        "{:else}",
        "p",
        ":",
        ";",
        "url(",
        ")",
        "(",
        "@media",
        "//",
        "\n",
        " ",
        "<!--",
        "-->",
        "\u{e9}",
        "$",
        "&lt;",
        "<p>",
        "</p>",
        "--x:",
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut parsed = 0;
    for _ in 0..10_000 {
        let len = 1 + next(9);
        let css: String = (0..len).map(|_| PIECES[next(PIECES.len())]).collect();
        let src = page(&format!("<style>{css}</style>"));
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        for held in inside(&p.green) {
            assert!(held.len() <= 1, "{src}\n{held:?}");
            for (kind, text) in held {
                assert_eq!(kind, K::Text, "{src}");
                assert!(!p.ok() || stylesheet::end(&text).is_none(), "{src}");
            }
        }
        parsed += usize::from(p.ok());
    }
    assert!(parsed > 1_000, "only {parsed} of them parsed");
}

// --- the formatter -----------------------------------------------------------

#[test]
fn the_formatter_leaves_css_as_it_is_written() {
    let css = "\n  p{color:red}\n\n\n\n      ul   >  li {\n\tcolor : red ;   \n}   /*  a   b */\n";
    let src = format!(
        "view   V( ) !{{}} {{\n  <main>\n<style>{css}</style>\n    </main>\n}}\n\n\n\nview W() !{{}} {{\n<style>{css}</style>\n}}\n"
    );
    let once = format_source(&src);
    assert_eq!(once.matches(css).count(), 2, "{once}");
    // Around it, the program is laid out as any other.
    assert!(once.starts_with("view V() !{} {\n    <main>"), "{once}");
    assert!(once.contains("}\n\nview W() !{} {\n    <style>"), "{once}");
    assert_eq!(format_source(&once), once);
    meaning_kept(&src, &once).expect("the same program");
}
