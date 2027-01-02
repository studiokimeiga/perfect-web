//! **Nothing in a tag is skipped** (ADR-0469).
//!
//! What stood in a tag and was no attribute was passed over, and nobody was
//! told. `<button @click="go()">` was sent as `<button click="go()">`, which
//! does nothing; `<img {src}>` as `<img src>`; and `<b data-1="a">` as
//! `<b data>`. Each checked clean.

use std::time::{Duration, Instant};

use pw_syntax::{SyntaxKind as K, SyntaxNode, parse_tree, tree_text};

fn page(markup: &str) -> String {
    format!("module t\n\nview V() {{\n    <main>{markup}<p>next</p></main>\n}}\n")
}

/// What is said of `markup`, and the names of its attributes. The tree holds
/// every byte, whatever is wrong.
fn read(markup: &str) -> (Vec<String>, Vec<String>) {
    let src = page(markup);
    let p = parse_tree(&src);
    assert_eq!(tree_text(&p.green), src);
    let names = p.green.descendants().filter(|n| n.kind() == K::AttrName);
    (
        p.errors.iter().map(|e| e.message.clone()).collect(),
        names.map(|n| n.text().to_string()).collect(),
    )
}

/// What each framework writes there, and what a slip leaves there.
const NONE: &[(&str, &str, &str)] = &[
    (
        "<b @click=\"go()\">x</b>",
        "@click",
        "`on:press={() => ..}`",
    ),
    ("<b @open=\"go()\">x</b>", "@open", "`on:press={() => ..}`"),
    ("<b {onclick}>x</b>", "{onclick}", "`on:press={() => ..}`"),
    (
        "<b (click)=\"go()\">x</b>",
        "(click)",
        "`on:press={() => ..}`",
    ),
    ("<b :title=\"id\">x</b>", ":title", "`title={value}`"),
    ("<b [title]=\"id\">x</b>", "[title]", "`title={value}`"),
    ("<img {src} alt=\"\">", "{src}", "`src={src}`"),
    ("<b {...props}>x</b>", "{...props}", "by its name"),
    ("<b { ...props }>x</b>", "{ ...props }", "by its name"),
    ("<img { src } alt=\"\">", "{ src }", "`src={src}`"),
    (
        "<b {first_name}>x</b>",
        "{first_name}",
        "`first_name={first_name}`",
    ),
    ("<b {#if a}>x</b>", "{#if a}", "a value is chosen"),
    ("<b {once}>x</b>", "{once}", "`once={once}`"),
    ("<b -x>x</b>", "-x", "an attribute is written"),
    ("<b #ref>x</b>", "#ref", "`id=\"ref\"`"),
    ("<b *ngIf=\"a > b\">x</b>", "*ngIf", "`{#if open} .. {/if}`"),
    ("<b $x=\"a <i> b\">x</b>", "$x", "an attribute is written"),
    ("<b class=\"a\", id=\"b\">x</b>", ",", "a space alone"),
    ("<a href==\"/a\">x</a>", "=", "an attribute is written"),
    ("<b title='it's mine'>x</b>", "s", "the other kind"),
    ("<b title='it's'>x</b>", "s'", "the other kind"),
    (
        "<b title=\"say \"hi\" now\">x</b>",
        "hi\"",
        "the other kind",
    ),
    (
        "<b class=\"a\"id=\"b\">x</b>",
        "id",
        "a space stands between",
    ),
    ("<b class=\"a\" \"b\">x</b>", "\"b\"", "the other kind"),
    ("<b /* note */ id=\"b\">x</b>", "/*", "`<!-- .. -->`"),
    (
        "<b {/* note */} id=\"b\">x</b>",
        "{/* note */}",
        "`<!-- .. -->`",
    ),
    ("<b data-é=\"a\">x</b>", "é", "an attribute is written"),
    ("<b.>x</b>", ".", "an attribute is written"),
    ("<b {a>x</b>", "{a", "`a={a}`"),
];

#[test]
fn what_is_no_attribute_is_refused_once_where_it_stands() {
    for (markup, word, help) in NONE {
        let src = page(markup);
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        let first = p
            .errors
            .first()
            .unwrap_or_else(|| panic!("{markup}: refused"));
        assert_eq!(first.code, "PW0001", "{markup}");
        assert_eq!(
            first.message,
            format!("expected an attribute's name, found `{word}`"),
            "{markup}"
        );
        assert!(src[first.span.start..].starts_with(word), "{markup}");
        let told = first.help.as_deref().unwrap_or_default();
        assert!(told.contains(help), "{markup}\n{told}");
        assert_eq!(p.errors.len(), 1, "{markup}\n{:#?}", p.errors);
        // What stands after the tag is read as it is.
        let after = p
            .green
            .descendants()
            .any(|n| n.kind() == K::Element && n.text() == "<p>next</p>");
        assert!(after, "{markup}");
    }
}

/// `markup` is told `message` where `at` first stands in it, and nothing more;
/// and the page after it is read, but where the last tag is what went wrong.
fn told_once(markup: &str, at: &str, message: &str) {
    let src = page(markup);
    let p = parse_tree(&src);
    assert_eq!(tree_text(&p.green), src);
    let said: Vec<&str> = p.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(said, [message], "{markup}");
    let from = src.find(markup).expect("in the page") + markup.find(at).expect("in the markup");
    assert_eq!(p.errors[0].span.start, from, "{markup}");
    assert!(p.errors[0].help.is_some(), "{markup}");
    let mut names = p.green.descendants().filter(|n| n.kind() == K::Element);
    assert!(names.any(|n| n.text() == "<p>next</p>"), "{markup}");
}

/// A tag whose `>` was left out ends where the next one begins. Until
/// 2026-12-27 it took the next one's words for attributes, and a closing tag
/// took all of the next one: `<b>a</b <i>c</i>` showed no `<i>`.
#[test]
fn a_tag_with_no_end_is_said_once() {
    told_once("<b <i>x</i></b>", "<b", "`<b` is not closed");
    told_once("<b id=\"a\" <i>x</i></b>", "<b", "`<b` is not closed");
    told_once("<b </b>", "<b", "`<b` is not closed");
    told_once("<b>a</b <i>c</i>", "</b", "`</b` is not closed");
    let word = "expected an attribute's name, found `@x`";
    told_once("<b @x <i>x</i></b>", "@x", word);
    // What follows a value that went wrong is its rest, and no mistake more.
    let sign = "expected an expression, found `+`";
    told_once("<b id={a ++}>x</b>", "+}", sign);
    told_once("<b @x={a ++ 1} y={b ++ 1}>x</b>", "@x", word);
    let src = page("<b id={a ++ 1} @x>x</b>");
    let said = parse_tree(&src).errors;
    assert!(
        said.iter().all(|e| !e.message.contains("attribute's name")),
        "{said:?}"
    );
}

/// **What is wrong in a `{ }` is told once**, and what follows it is read: the
/// rest of `{open && <p>Hi</p>}` was told as a second and a third mistake. One
/// whose `}` was left out ends at the tag that closes what is around it.
#[test]
fn what_is_wrong_in_a_hole_is_told_once() {
    let page = |hole: &str| page(&format!("<b id={hole} title=\"t\">{hole}</b>"));
    for (hole, at, message) in [
        ("{a ++ 1}", "+ 1", "expected an expression, found `+`"),
        (
            "{a && <i>{b}</i>}",
            "& <",
            "expected an expression, found `&`",
        ),
        (
            "{a ? <i>x</i> : null}",
            "/i",
            "expected an expression, found `/`",
        ),
        (
            "{a ++ f({ x: 1 })}",
            "+ f",
            "expected an expression, found `+`",
        ),
        (
            "{f([a[], b)}",
            "[], b",
            "expected `]` to close a list literal, found `[`",
        ),
    ] {
        let src = page(hole);
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        let said: Vec<_> = p
            .errors
            .iter()
            .map(|e| (e.span.start, e.message.as_str()))
            .collect();
        let from = |n: usize| src.match_indices(hole).nth(n).expect("two").0;
        let inside = hole.find(at).expect("in the hole");
        let both = [(from(0) + inside, message), (from(1) + inside, message)];
        assert_eq!(said, both, "{hole}");
        // It has its `}`, and is not told to end with one.
        let mut helps = p.errors.iter().filter_map(|e| e.help.as_deref());
        assert!(!helps.any(|h| h.starts_with("end the `{`")), "{hole}");
        // The attribute after the one, and the page after the other, are read.
        let mut nodes = p
            .green
            .descendants()
            .map(|n| (n.kind(), n.text().to_string()));
        assert!(
            nodes.any(|n| n == (K::Attr, "title=\"t\"".into())),
            "{hole}"
        );
        assert!(
            nodes.any(|n| n == (K::Element, "<p>next</p>".into())),
            "{hole}"
        );
    }
    // On a line of its own it is a mistake of its own.
    let lines = "<b on:press={() => {\n    a ++ 1\n    b ++ 1\n}}>x</b>";
    assert_eq!(parse_tree(&crate::page(lines)).errors.len(), 2);
    // One with no `}` ends at the tag that closes what is around it.
    let brace = "expected `}` to close an interpolation, found `<`";
    let value = "expected an expression, found `<`";
    for (hole, message) in [
        ("{a", brace),
        ("{", value),
        ("{a + ", value),
        ("{f(", value),
        ("{f(a, ", value),
        ("{if a { ", "unclosed block, expected `}`"),
        ("{if a { b } else { ", "unclosed block, expected `}`"),
        ("{match a { ", "unclosed match, expected `}`"),
        ("{match a { 0 => b, ", "unclosed match, expected `}`"),
        ("{match a { 0 => ", value),
        ("{Dog { ", "unclosed record literal, expected `}`"),
        ("{Dog { a: ", value),
    ] {
        told_once(&format!("<b>{hole}</b>"), "</b>", message);
    }
}

/// **A closing tag closes the element it names**, and holds nothing else.
/// Until 2026-12-27 its name was not read: `<p>one</b> two</p>` was sent as
/// `<p>one</p> two</main>`, and what follows it stood outside the `<main>`.
#[test]
fn a_closing_tag_closes_what_it_names() {
    let none = |name: &str| format!("`</{name}>` closes no element that is open");
    // One too many.
    told_once("<b>one</i> two</b>", "</i>", &none("i"));
    told_once("</i>", "</i>", &none("i"));
    told_once("<b>a<br></br>b</b>", "</br>", &none("br"));
    told_once("{#if a}</i>{/if}", "</i>", &none("i"));
    // A slip of the pen, for the one that is open.
    told_once("<b>one</bb>", "</bb>", &none("bb"));
    told_once("<b><i>one</ii></b>", "</ii>", &none("ii"));
    told_once("<b>a</ b>", "</", "a closing tag names its element");
    // One left out.
    told_once("<b><i>one</b>", "<i>", "`<i>` is not closed");
    told_once("<b>{#if a}<i>one{/if}</b>", "<i>", "`<i>` is not closed");
    told_once(
        "<b>{#if a}<i>one{:else}two{/if}</b>",
        "<i>",
        "`<i>` is not closed",
    );
    told_once(
        "<b>{#if a}one{:else}<i>two{/if}</b>",
        "<i>",
        "`<i>` is not closed",
    );
    for (markup, before) in [
        ("<b><i>one</b>", "write `</i>` before the `</b>`"),
        (
            "<b>{#if a}<i>one{/if}</b>",
            "write `</i>` before the `{/if}`",
        ),
        (
            "<b>{#if a}<i>one{:else}two{/if}</b>",
            "write `</i>` before the `{:else}`",
        ),
        (
            "<b><i>one<i></b>",
            "write `</i>` here, if it ends the `<i>` before it",
        ),
    ] {
        let errors = parse_tree(&page(markup)).errors;
        assert_eq!(errors.len(), 1, "{markup}\n{errors:?}");
        assert_eq!(errors[0].help.as_deref(), Some(before), "{markup}");
    }
    // A block's end of no block is the checker's to refuse, and closes nothing.
    let (said, _) = read("<b>a{/if}</b>");
    assert!(said.is_empty(), "{said:?}");
    // What it holds.
    let found = |word: &str| format!("expected the `>` of `</b>`, found `{word}`");
    told_once("<b>a</b id=\"x\">", "id", &found("id"));
    told_once("<b>a</b/>", "/>", &found("/"));
    // An element's name is in either case, as in HTML, and is all of one.
    for markup in [
        "<b>a</B>",
        "<b>a</b >",
        "<b>a</b\n>",
        "<my-card>a</my-card>",
        "<ui.Card>a</ui.Card>",
    ] {
        let (said, _) = read(markup);
        assert!(said.is_empty(), "{markup}\n{said:?}");
    }
}

/// **An element that nothing closes is told where it begins**, and the block
/// around it ends at its own `}`: until 2026-12-27 it took the rest of the
/// file, which was told at its end.
#[test]
fn an_element_that_nothing_closes_ends_with_its_block() {
    let next = "view B() {\n    <p>next</p>\n}\n";
    for (block, at, name) in [
        (
            "view A() {\n    <main>\n        <p>a</p>\n}\n",
            "<main>",
            "main",
        ),
        ("view A() {\n    <main><b>a\n    </main>\n}\n", "<b>", "b"),
        (
            "view A() {\n    <main>a\n    </main\n}\n",
            "</main",
            "/main",
        ),
        ("view A() {\n    <main\n}\n", "<main", "main"),
        (
            "page A() {\n    route \"/\"\n    view {\n        <ul>\n    }\n}\n",
            "<ul>",
            "ul",
        ),
    ] {
        let src = format!("module t\n\n{block}\n{next}");
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        let said: Vec<&str> = p.errors.iter().map(|e| e.message.as_str()).collect();
        let end = if at.ends_with('>') { ">" } else { "" };
        assert_eq!(said, [format!("`<{name}{end}` is not closed")], "{src}");
        assert_eq!(p.errors[0].span.start, src.find(at).unwrap(), "{src}");
        let views = p.green.children().filter(|n| n.text() == next.trim_end());
        assert_eq!(views.count(), 1, "{src}");
    }
    // A `}` that begins its line is text where the element is closed after it,
    // and what a comment or a string holds closes nothing.
    for held in [
        "",
        "<!-- </p> -->",
        "{if a { \"</p>\" } else { \"x\\\"</p>\" }}",
        "{if a { \"x\" } else { // </p>\n\"y\" }}",
        "{if a { <b>\"http://x</b> } else { <i>it's</i> }}",
        "<b title=\"</p>\">x</b>",
        "<p>{a<b}</p>",
        "{#if a<b}<b>x</b>{/if}",
        "{f(() => { let xs: List<Int> = [1] })}",
        "<style>a{background:url(/a//b.png)}/*</p><p>*/</style>",
        "<b>{\"\"\"\n a \"</p>\" b\n</p>\n\"\"\"}</b>",
    ] {
        // A closing tag is its element's in any case.
        for end in ["pre", "PRE"] {
            let src =
                format!("module t\n\nview A() {{\n    <pre>\n}}\n{held}x</{end}>\n}}\n\n{next}");
            let p = parse_tree(&src);
            assert!(p.ok(), "{src}\n{:?}", p.errors);
            assert_eq!(tree_text(&p.green), src);
        }
    }
    // A closing tag is its element's in any case, and is no other's that begins
    // with its name.
    for (open, close) in [("pre", "PRE"), ("pre", "Pre"), ("my-pre", "my-PRE")] {
        let src =
            format!("module t\n\nview A() {{\n        <{open}>\n}}\nx</{close}>\n}}\n\n{next}");
        let p = parse_tree(&src);
        assert!(p.ok(), "{src}\n{:?}", p.errors);
        assert_eq!(tree_text(&p.green), src);
    }
    let src = format!(
        "module t\n\nview A() {{\n    <p>a\n}}\n\nview C() {{\n    <pre>b</pre>\n}}\n\n{next}"
    );
    let p = parse_tree(&src);
    let said: Vec<&str> = p.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(said, ["`<p>` is not closed"], "{src}");
    // Nor does a mistake elsewhere in the markup end the block at one: that is
    // told, and alone.
    for end in ["pre", "PRE"] {
        let src =
            format!("module t\n\nview A() {{\n    <pre><b>a</i></b>\n}}\nx</{end}>\n}}\n\n{next}");
        let p = parse_tree(&src);
        let said: Vec<&str> = p.errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(said, ["`</i>` closes no element that is open"], "{src}");
        let views = p.green.children().filter(|n| n.text() == next.trim_end());
        assert_eq!(views.count(), 1, "{src}");
    }
    // A block that nothing closes is the checker's to tell, and ends there too.
    for block in ["{#if a}", "{#each xs as x}", "<p>a</p>{#if a}<b>x</b>"] {
        let src = format!("module t\n\nview A() {{\n    {block}\n        <b>x</b>\n}}\n\n{next}");
        let p = parse_tree(&src);
        assert!(p.ok(), "{src}\n{:?}", p.errors);
        let views = p.green.children().filter(|n| n.text() == next.trim_end());
        assert_eq!(views.count(), 1, "{src}");
    }
    // A `}` in what an element shows is text, where it is closed after it.
    for text in ["a } b", "\n}\n", "fn a() {\"{\"}\n}\nfn b() {\"{\"}\n}\n"] {
        let (said, _) = read(&format!("<pre>{text}</pre>"));
        assert!(said.is_empty(), "{text}\n{said:?}");
    }
}

/// **A value is one expression, or one text.** `width={n}px` was sent as two
/// attributes, `title={}` and `title={#if a}` as a `title` with no value, and
/// `<a href=/>home</a>` as a link with no text.
#[test]
fn a_value_is_all_of_one_kind() {
    told_once(
        "<b title={a}px>x</b>",
        "px",
        "expected an attribute's name, found `px`",
    );
    told_once(
        "<b title={}>x</b>",
        "}",
        "expected an expression, found `}`",
    );
    told_once("<b>{}</b>", "}", "expected an expression, found `}`");
    for marker in ["#if a", ":else", "/if"] {
        let markup = format!("<b title={{{marker}}}>x</b>");
        told_once(&markup, marker, "a block is no value");
    }
    // A mark that nothing in a value opens is part of no value.
    for (value, mark, help) in [
        ("cart\"", '"', "write the value in quotes, `id=\"cart\"`"),
        ("cart'", '\'', "write the value in quotes, `id=\"cart\"`"),
        ("it's", '\'', "write the value in quotes, `id=\"..\"`"),
        ("a\"b", '"', "write the value in quotes, `id=\"..\"`"),
        ("tone(id)}", '}', "write `id={tone(id)}`"),
        ("/p/{id}}", '}', "write the value in quotes, `id=\"..\"`"),
    ] {
        let markup = format!("<b id={value}>x</b>");
        let message = format!("the value `{value}` holds a `{mark}` that nothing opens");
        told_once(&markup, value, &message);
        let told = parse_tree(&page(&markup)).errors.remove(0).help;
        assert_eq!(told.as_deref(), Some(help), "{markup}");
    }
    for value in ["/p/{id}", "{id}", "a=b", "/p/{f(\"a\")}"] {
        let (said, _) = read(&format!("<b id={value}>x</b>"));
        assert!(said.is_empty(), "{value}\n{said:?}");
    }
    let nothing = "expected an expression, found `/>`";
    told_once("<img alt={ />", "/>", nothing);
    for close in [">x</b>", " >x</b>", " id>x</b>"] {
        let markup = format!("<b title={close}");
        let (said, _) = read(&markup);
        let word = close.trim_start().strip_prefix("id").is_some();
        assert_eq!(said.is_empty(), word, "{markup}\n{said:?}");
    }
    for (tag, value, close) in [
        ("a", "", "home</a>"),
        ("a", "/p/1", "home</a>"),
        ("a", "/p/1", "home</A>"),
        ("img", "/a.png", ""),
        ("Icon", "x", ""),
    ] {
        let message = format!("the `/` after `src={value}` may end the value or the tag");
        let markup = format!("<{tag} src={value}/>{close}");
        told_once(&markup, "/>", &message);
        for told in [
            format!("<{tag} src=\"{value}/\"/>"),
            format!("<{tag} src={value}x />"),
        ] {
            let (said, _) = read(&told);
            assert!(said.is_empty(), "{told}\n{said:?}");
        }
    }
}

/// **A quote in text is text**, and a `<` is not: `say "{name}"` showed its
/// braces, `"<b>x</b>"` its tags, and `5" tall` was an unclosed block.
#[test]
fn a_quote_in_text_is_text() {
    for (text, holes, elements) in [
        ("say \"{id}\" now", 1, 0),
        ("\"<i>x</i>\"", 0, 1),
        ("5\" tall", 0, 0),
        ("it's \"fine\" and 5\" tall, {id}", 1, 0),
        ("\"\"\"{id}\"\"\"", 1, 0),
        ("\"a\" <i>\"{id}\"</i> \"", 1, 1),
    ] {
        let markup = format!("<b>{text}</b>");
        let src = page(&markup);
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        assert!(p.ok(), "{markup}\n{:?}", p.errors);
        let b = p
            .green
            .descendants()
            .find(|n| n.kind() == K::Element && n.text() == markup.as_str());
        let b = b.unwrap_or_else(|| panic!("{markup}: one element"));
        let count = |kind: K| b.descendants().skip(1).filter(|n| n.kind() == kind).count();
        assert_eq!(count(K::Interpolation), holes, "{markup}");
        assert_eq!(count(K::Element), elements, "{markup}");
    }
    // A string in code is one still.
    let (said, _) = read("<b>{\"<\"} {\"{\"}</b>");
    assert!(said.is_empty(), "{said:?}");
    told_once("<>a</>", ">", "expected an element's name, found `>`");
    let nothing = "`<!` and `<?` begin nothing in a view";
    told_once("<b><!doctype html></b>", "<!", nothing);
    told_once("<b><?xml?></b>", "<?", nothing);
    // Where markup begins, a `<` is a tag's, with a space after it too.
    for tag in ["< >", "<// a\n    >", "< >= 3"] {
        let p = parse_tree(&format!(
            "module t\n\nview V() {{\n    <b>a</b>\n    {tag}x</>\n}}\n"
        ));
        let said: Vec<&str> = p.errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(said, ["expected an element's name, found `>`"], "{tag}");
    }
}

/// **A `<` that begins no tag is text**, as HTML reads it: before anything but
/// a letter, a `/`, a `!` or a `?`. Until 2026-12-27 `5 < 6` was sent as an
/// element with no name.
#[test]
fn a_less_than_in_text_is_text() {
    for text in [
        "a < c",
        "I <3 it",
        "press \"<\" now",
        "<- back",
        "a <= c",
        "a << 1",
        "{id}<{id}",
        "<",
    ] {
        let markup = format!("<b>{text}</b>");
        let src = page(&markup);
        let p = parse_tree(&src);
        assert_eq!(tree_text(&p.green), src);
        assert!(p.ok(), "{markup}\n{:?}", p.errors);
        let mut all = p.green.descendants();
        let b = all.find(|n| n.kind() == K::Element && n.text() == markup.as_str());
        let b = b.unwrap_or_else(|| panic!("{markup}: one element"));
        let inside = b.descendants().skip(1);
        assert_eq!(
            inside.filter(|n| n.kind() == K::Element).count(),
            0,
            "{markup}"
        );
    }
}

/// Is `many` less than `times` as long as `few`? Each is the least of three
/// runs, and of up to ten, in ten seconds, where that is not so yet: what else
/// the computer does lengthens a run, and shortens none.
fn is_less_than(times: u32, few: impl Fn() -> Duration, many: impl Fn() -> Duration) {
    let start = Instant::now();
    let mut least = (few(), many());
    for run in 1..10 {
        if run >= 3 && (least.1 < least.0 * times || start.elapsed().as_secs() >= 10) {
            break;
        }
        least = (least.0.min(few()), least.1.min(many()));
    }
    assert!(least.1 < least.0 * times, "{least:?}, of {times} times");
}

/// **A long page is read once.** Each tag, comment and quote is read again as
/// what it is in markup, and until 2026-12-27 the rest of the file was too: a
/// list of 1,000 rows took 15 seconds. The tokens it leaves are the same.
#[test]
fn what_is_read_again_costs_no_more_than_itself() {
    let row = "<li class=\"row\">it's <a href=/p/a>\"{id}\"</a> // a <b>= 3</b><!-- - --></li>\n";
    let time = |rows: usize| {
        let src = page(&row.repeat(rows));
        let start = Instant::now();
        let p = parse_tree(&src);
        let took = start.elapsed();
        assert!(p.ok(), "{:?}", p.errors);
        assert_eq!(tree_text(&p.green), src);
        took
    };
    // Sixteen times the rows are 256 times the work where each reads the rest.
    is_less_than(80, || time(100), || time(1600));
    // Which mistake a closing tag is, is asked of the tags after it: once for
    // each, and not of each to the file's end.
    let time = |rows: usize| {
        let src = page(&"</x><a {\n".repeat(rows));
        let start = Instant::now();
        assert!(!parse_tree(&src).ok());
        start.elapsed()
    };
    is_less_than(36, || time(60), || time(240));
    // An element that nothing closes is known by the tags after it. Where one is
    // taken for its own, `</pre>` for a `<p>`'s, the rest of the file is read again
    // for each: what is told is the same, and these took 20 times as long.
    let time = |last: &str| {
        let views: String = (0..200)
            .map(|n| format!("view V{n}() {{\n    <p>a\n}}\n\n"))
            .collect();
        let src = format!("module t\n\n{views}view W() {{\n    <{last}>b</{last}>\n}}\n");
        let start = Instant::now();
        let p = parse_tree(&src);
        let took = start.elapsed();
        assert_eq!(p.errors.len(), 200, "{:?}", p.errors);
        took
    };
    is_less_than(3, || time("div"), || time("pre"));
}

/// A name is every character HTML has in one, among those a program writes.
#[test]
fn an_attributes_name_is_read_whole() {
    for name in [
        "id",
        "aria-label",
        "data-1",
        "data-1a-2",
        "data--x",
        "data-x.y",
        "xlink:href",
        "xml:lang",
        "on:press",
        "on:submit|prevent",
        "x_y",
        "x1",
    ] {
        for value in ["=\"a\"", "='a'", "=a", "={a}", ""] {
            for end in [">", " >", " />", "\n>"] {
                let markup = format!("<b {name}{value}{end}");
                let close = if end == " />" { "" } else { "</b>" };
                let (said, names) = read(&format!("{markup}x{close}"));
                assert!(said.is_empty(), "{markup}\n{said:?}");
                assert_eq!(names, [name], "{markup}");
            }
        }
    }
}

/// So is an element's, in each part of one with dots: `<my.widget-tag>` was
/// sent as `<my.widget tag>`.
#[test]
fn an_elements_name_is_read_whole() {
    for name in [
        "b",
        "my-tag",
        "my_tag",
        "my-2",
        "my.widget",
        "my.widget-tag",
        "a-b.c_d-1.e-f",
    ] {
        for (open, close) in [(">", ""), (" id=\"a\">", ""), ("\n>", ""), (">", "\n")] {
            let markup = format!("<{name}{open}x</{name}{close}>");
            let src = page(&markup);
            let p = parse_tree(&src);
            assert!(p.ok(), "{markup}\n{:?}", p.errors);
            assert_eq!(tree_text(&p.green), src);
            let tags = p.green.descendants().filter(|n| n.kind() == K::OpenTag);
            let names = tags.flat_map(|n| n.children().find(|c| c.kind() == K::Name));
            assert!(names.into_iter().any(|n| n.text() == name), "{markup}");
        }
    }
}

/// `<b>= 3</b>`: `>=` is one mark in code, and two in a page.
#[test]
fn a_tag_ends_at_its_own_mark() {
    for text in ["= 3", "> 3", "=> 3", ">= 3"] {
        for tag in ["<b>", "<b id=\"a\">", "<b id>"] {
            let markup = format!("{tag}{text}</b>");
            let (said, _) = read(&markup);
            assert!(said.is_empty(), "{markup}\n{said:?}");
            let src = page(&markup);
            let p = parse_tree(&src);
            let whole = |n: &SyntaxNode| n.kind() == K::Element && n.text() == markup.as_str();
            assert!(p.green.descendants().any(|n| whole(&n)), "{markup}");
        }
        let (said, _) = read(&format!("<b><i>x</i>{text}</b><br/>{text}"));
        assert!(said.is_empty(), "{text}\n{said:?}");
    }
}
