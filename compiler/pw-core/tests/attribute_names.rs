//! **An attribute is one its element has** (ADR-0471).
//!
//! PW5054 refuses `<p className="big">`, `<img scr="/a.png">` and `<button
//! href="/x">`: until 2026-12-27 each checked clean, was sent, and did nothing.
//! Which attributes an element has is the HTML standard's to say, and the
//! compiler's table is made from its index by `scripts/html_attributes.py`.
//!
//! What another framework's names are told is `habits.rs`'s, which compiles what
//! each help says to write.

use std::time::{Duration, Instant};

use pw_core::check::check_sources;
use pw_core::html_attributes::{ATTRIBUTES, ELEMENTS, GLOBAL};
use pw_core::template_ir::{Chunk, Part};

/// Every diagnostic of `src`: its code, its message, its helps, and the text it
/// is about.
type Told = (String, String, Vec<String>, String);

fn told(src: &str) -> Vec<Told> {
    check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .map(|d| {
            (
                d.code.to_string(),
                d.message.clone(),
                d.repairs.iter().map(|r| r.description.clone()).collect(),
                src[d.primary_span.clone()].to_string(),
            )
        })
        .collect()
}

/// A view given a text, a `Bool` and a list, which holds `markup`.
fn view(markup: &str) -> String {
    format!(
        "module t\n\nview Card(name: String) {{\n    <b>{{name}}</b>\n}}\n\n\
         view V(name: String, open: Bool, names: List<String>) {{\n    <div>{markup}</div>\n}}\n"
    )
}

fn clean(markup: &str) {
    assert_eq!(told(&view(markup)), Vec::<Told>::new(), "{markup}");
}

/// `markup` is told one thing: that `tag` has no attribute `name`, at the name,
/// and to write `help`.
fn refused(markup: &str, tag: &str, name: &str, help: &str) {
    let expected = (
        "PW5054".to_string(),
        format!("`<{tag}>` has no attribute `{name}`"),
        vec![help.to_string()],
        name.to_string(),
    );
    assert_eq!(told(&view(markup)), [expected], "{markup}");
}

/// The standard's own list of elements, each with the attributes it gives it
/// alone: the index's other table, written beside this by the same script. The
/// first line, `*`, is what every element has.
fn listed() -> Vec<(&'static str, Vec<&'static str>)> {
    include_str!("html_elements.txt")
        .lines()
        .map(|line| {
            let (element, attributes) = line.split_once(':').expect("a line's `:`");
            (element, attributes.split_whitespace().collect())
        })
        .collect()
}

/// `<e a="x"></e>`, or `<e a="x">` where HTML gives `e` no end tag.
fn written(element: &str, attribute: &str) -> String {
    let void = pw_syntax::grammar::VOID_ELEMENTS.contains(&element);
    let end = if void {
        String::new()
    } else {
        format!("</{element}>")
    };
    format!("<{element} {attribute}=\"x\">{end}")
}

/// The attributes each of `markup` is told its element does not have. All are
/// one program, a view for each.
fn unknown(markup: &[String]) -> Vec<String> {
    let views: Vec<String> = markup
        .iter()
        .enumerate()
        .map(|(n, m)| format!("view V{n}() {{\n    {m}\n}}\n"))
        .collect();
    let told = told(&format!("module t\n\n{}", views.join("\n")));
    // Nothing was left unread.
    let unread: Vec<&Told> = told.iter().filter(|t| t.0.starts_with("PW000")).collect();
    assert_eq!(unread, Vec::<&Told>::new());
    told.into_iter()
        .filter(|(code, ..)| code == "PW5054")
        .map(|(_, message, ..)| message)
        .collect()
}

/// **Every attribute of the standard's is taken on each of its elements**: as
/// its index of attributes has it, and as its list of elements does.
#[test]
fn every_attribute_the_standard_gives_an_element_is_taken() {
    let mut markup = Vec::new();
    for (attribute, elements) in ATTRIBUTES {
        markup.extend(elements.iter().map(|e| written(e, attribute)));
    }
    assert!(markup.len() > 220, "{}", markup.len());
    let mut listed = listed();
    assert_eq!(listed.remove(0), ("*", GLOBAL.to_vec()));
    let names: Vec<&str> = listed.iter().map(|(e, _)| *e).collect();
    assert_eq!(names, ELEMENTS);
    for (element, attributes) in &listed {
        markup.extend(attributes.iter().map(|a| written(element, a)));
        markup.push(
            GLOBAL
                .iter()
                .map(|a| written(element, a))
                .collect::<String>(),
        );
    }
    assert_eq!(unknown(&markup), Vec::<String>::new());
    // Each of the page's two lists leaves out one that the other has.
    clean("<form rel=\"search\"></form><dialog open closedby=\"none\">Hi</dialog>");
}

/// **And one it does not give is refused**, on each element but the few that
/// other rules judge, or that take any.
#[test]
fn an_attribute_the_standard_does_not_give_an_element_is_refused() {
    let judged_elsewhere = ["base", "embed", "meta", "script", "slot"];
    let held: Vec<&str> = ELEMENTS
        .iter()
        .copied()
        .filter(|e| !judged_elsewhere.contains(e))
        .collect();
    let markup: Vec<String> = held.iter().map(|e| written(e, "zzz")).collect();
    let expected: Vec<String> = held
        .iter()
        .map(|e| format!("`<{e}>` has no attribute `zzz`"))
        .collect();
    assert_eq!(unknown(&markup), expected);

    // A `<b>` has the attributes every element has, and no other. `srcdoc` is
    // PW5023's, wherever it is written.
    let names: Vec<&str> = ATTRIBUTES
        .iter()
        .map(|(a, _)| *a)
        .filter(|a| *a != "srcdoc")
        .collect();
    let markup: Vec<String> = names.iter().map(|a| written("b", a)).collect();
    let expected: Vec<String> = names
        .iter()
        .map(|a| format!("`<b>` has no attribute `{a}`"))
        .collect();
    assert_eq!(unknown(&markup), expected);

    let others: Vec<String> = ["embed", "slot", "script", "base"]
        .iter()
        .map(|e| written(e, "zzz"))
        .collect();
    assert_eq!(unknown(&others), Vec::<String>::new());
}

#[test]
fn a_name_mistyped_is_told_the_nearest_its_element_has() {
    refused(
        "<p clas=\"big\">Hi</p>",
        "p",
        "clas",
        "write `class`, the nearest name `<p>` has",
    );
    refused(
        "<img scr=\"/a.png\" alt=\"A\">",
        "img",
        "scr",
        "write `src`, the nearest name `<img>` has",
    );
    // Two slips in a long name.
    refused(
        "<input aria-label=\"Name\" placehoder=\"Ada\">",
        "input",
        "placehoder",
        "write `placeholder`, the nearest name `<input>` has",
    );
    refused(
        "<p contenteditble>Hi</p>",
        "p",
        "contenteditble",
        "write `contenteditable`, the nearest name `<p>` has",
    );
    refused(
        "<p contntedtable>Hi</p>",
        "p",
        "contntedtable",
        "write `contenteditable`, the nearest name `<p>` has",
    );
    refused(
        "<p ariahidden=\"true\">Hi</p>",
        "p",
        "ariahidden",
        "write `aria-hidden`, the nearest name `<p>` has",
    );
    refused(
        "<p rol=\"note\">Hi</p>",
        "p",
        "rol",
        "write `role`, the nearest name `<p>` has",
    );
    // As near to two.
    refused(
        "<link itemprop=\"url\" href=\"/a\" rle=\"a\">",
        "link",
        "rle",
        "write `rel` or `role`, the nearest names `<link>` has",
    );
    // `maxlength` is two slips away, and is not told beside the nearer.
    refused(
        "<input aria-label=\"A\" mainlength=\"3\">",
        "input",
        "mainlength",
        "write `minlength`, the nearest name `<input>` has",
    );
}

/// **A hint that is false is worse than none**: another word is no slip.
#[test]
fn another_word_is_not_taken_for_a_slip() {
    let own = |markup: &str, tag: &str, name: &str| {
        refused(
            markup,
            tag,
            name,
            &format!("take it out, or write a name of your own as `data-{name}`"),
        );
    };
    // Not `role`, `lang`, `rel` or `href`, nor two slips from `itemref`.
    own("<p rule=\"a\">Hi</p>", "p", "rule");
    own("<p lane=\"a\">Hi</p>", "p", "lane");
    own("<a row=\"a\">Hi</a>", "a", "row");
    own("<a ref=\"a\">Hi</a>", "a", "ref");
    own("<p itemkey=\"a\">Hi</p>", "p", "itemkey");
    // A name of two letters is near too many.
    for name in ["ids", "idx", "uid", "sid"] {
        own(&format!("<p {name}=\"a\">Hi</p>"), "p", name);
    }
    // Words of their own, and not `lang`, `inert`, `title`, `alt` or `form`.
    for name in ["lat", "lng", "insert", "tile", "none"] {
        own(&format!("<p {name}=\"a\">Hi</p>"), "p", name);
    }
    own("<input aria-label=\"A\" from=\"a\">", "input", "from");
    // The opposite of `novalidate`, `autoplay`, `controls` and `spellcheck`.
    own("<form validate></form>", "form", "validate");
    own("<input aria-label=\"A\" unchecked>", "input", "unchecked");
    own("<video noautoplay></video>", "video", "noautoplay");
    own("<video nocontrols></video>", "video", "nocontrols");
    own("<p nospellcheck>Hi</p>", "p", "nospellcheck");
    // Nothing is said of what is too short to tell, or of what no template
    // writes.
    own("<p x=\"a\">Hi</p>", "p", "x");
    own(
        "<iframe srcdocs=\"a\" title=\"b\"></iframe>",
        "iframe",
        "srcdocs",
    );
}

#[test]
fn a_real_attribute_on_another_element_is_told_which_have_it() {
    refused(
        "<button type=\"button\" href=\"/x\">Go</button>",
        "button",
        "href",
        "take it out, or write it on an element that has it: `<a>`, `<area>` or `<link>`",
    );
    refused(
        "<p for=\"q\">Hi</p>",
        "p",
        "for",
        "take it out, or write it on an element that has it: `<label>`, `<output>` or `<template>`",
    );
    refused(
        "<p rowspan=\"2\">Hi</p>",
        "p",
        "rowspan",
        "take it out, or write it on an element that has it: `<td>` or `<th>`",
    );
    refused(
        "<p capture>Hi</p>",
        "p",
        "capture",
        "take it out, or write it on an element that has it: `<input>`",
    );
    // No template writes a `<script>` or the page's `<meta charset>`.
    refused("<p async>Hi</p>", "p", "async", "take it out");
    refused("<p charset=\"utf-8\">Hi</p>", "p", "charset", "take it out");
    // Nor a page's metadata that is for a medium (PW5034).
    refused(
        "<p media=\"print\">Hi</p>",
        "p",
        "media",
        "take it out, or write it on an element that has it: `<link>`, `<source>` or `<style>`",
    );
    // An item's value in a form of its own has an element that holds it.
    refused(
        "<p itemscope><span itemprop=\"price\" content=\"10.00\">$10</span></p>",
        "span",
        "content",
        "write both on a `<meta>` beside it, as `<meta itemprop=\"price\" content=\"10.00\" />`",
    );
    clean("<p itemscope>$10<meta itemprop=\"price\" content=\"10.00\" /></p>");
    // A colour or a size is a style's.
    for name in ["color", "height", "width"] {
        refused(&format!("<p {name}=\"9\">Hi</p>"), "p", name, IN_CSS);
    }
}

/// No style holds a value a page computes, so what is computed is a class.
const IN_A_CLASS: &str = "take it out, and choose a class whose CSS says it, as \
     `class={if wide { \"wide\" } else { \"\" }}`";

const IN_CSS: &str = "take it out, and say it in CSS, in a `<style>` or the element's `style`";

#[test]
fn what_html_took_out_is_told_what_took_its_place() {
    refused("<p align=\"center\">Hi</p>", "p", "align", IN_CSS);
    refused("<hr size=\"1\">", "hr", "size", IN_CSS);
    refused("<hr size={1}>", "hr", "size", IN_CSS);
    refused("<hr size={name}>", "hr", "size", IN_A_CLASS);
    refused("<p width={name}>Hi</p>", "p", "width", IN_A_CLASS);
    clean("<p class={if open { \"wide\" } else { \"\" }}>Hi</p>");
    // Wherever it is written, and HTML never had it there.
    refused("<span align=\"center\">Hi</span>", "span", "align", IN_CSS);
    refused("<p bgcolor=\"red\">Hi</p>", "p", "bgcolor", IN_CSS);
    refused("<ul type=\"square\"><li>Hi</li></ul>", "ul", "type", IN_CSS);
    refused(
        "<iframe src=\"/a\" title=\"A\" frameborder=\"0\"></iframe>",
        "iframe",
        "frameborder",
        IN_CSS,
    );
    refused("<a name=\"top\">Hi</a>", "a", "name", "write `id`");
    refused(
        "<a rev=\"made\">Hi</a>",
        "a",
        "rev",
        "write `rel`, with the opposite word",
    );
    refused(
        "<table summary=\"Sizes\"><tbody><tr><td>1</td></tr></tbody></table>",
        "table",
        "summary",
        "write it as the table's `<caption>`",
    );
}

#[test]
fn a_name_of_ones_own_begins_with_data() {
    refused(
        "<p foo=\"a\">Hi</p>",
        "p",
        "foo",
        "take it out, or write a name of your own as `data-foo`",
    );
    refused(
        "<p userId=\"a\">Hi</p>",
        "p",
        "userId",
        "take it out, or write a name of your own as `data-user-id`",
    );
    refused(
        "<p a.b>Hi</p>",
        "p",
        "a.b",
        "take it out, or write a name of your own as `data-..`",
    );
    clean("<p data-foo=\"a\" data-user-id={name}>Hi</p>");
}

#[test]
fn a_name_with_a_colon_is_told_what_has_one() {
    let an_event = "take it out: an event is written `on:press={() => ..}`, and a field's value \
                    `bind:value={name}`";
    refused("<p use:tip>Hi</p>", "p", "use:tip", an_event);
    // An event's name is written in lower case.
    refused("<p On:press>Hi</p>", "p", "On:press", an_event);
    refused(
        "<p xml:lang=\"fr\">Hi</p>",
        "p",
        "xml:lang",
        "write `lang`, which HTML reads without the prefix",
    );
    refused("<p xmlns:x=\"urn:x\">Hi</p>", "p", "xmlns:x", "take it out");
    // HTML allows it beside the `lang` that is read.
    clean("<p lang=\"fr\" xml:lang=\"fr\">Hi</p>");
}

/// `v-model` is `bind:value` where a person types, and a handler's where one
/// chooses; `htmlFor` is `for` where the element has a `for`.
#[test]
fn a_habit_is_told_what_its_element_takes() {
    let habit = |markup: &str| -> Vec<String> {
        let found = told(&view(markup));
        assert_eq!(found.len(), 1, "{markup}: {found:?}");
        found.into_iter().flat_map(|t| t.2).collect()
    };
    let name = |name: &str| {
        vec![format!(
            "take it out, or write a name of your own as `data-{name}`"
        )]
    };
    assert_eq!(habit("<p v-model=\"a\">Hi</p>"), name("v-model"));
    assert_eq!(habit("<p htmlFor=\"a\">Hi</p>"), name("html-for"));
    assert_eq!(habit("<p defaultValue=\"a\">Hi</p>"), name("default-value"));
    assert_eq!(
        habit("<textarea aria-label=\"A\" defaultValue=\"a\"></textarea>"),
        ["write `value`, as `value={name}`"]
    );
    assert_eq!(
        habit("<select aria-label=\"A\" defaultValue=\"a\"><option>a</option></select>"),
        ["mark the chosen `<option>` with `selected={..}`"]
    );
    let typed = habit("<input aria-label=\"A\" v-model=\"a\">");
    assert_eq!(
        typed,
        ["write `bind:value={name}`, where `name` is a signal that holds a `String`"]
    );
    // Whatever its other attributes hold.
    let radio = habit("<input aria-label=\"radio station\" v-model=\"a\">");
    assert_eq!(radio, typed);
    for markup in [
        "<input v-model=\"a\" type=\"checkbox\" aria-label=\"A\">",
        "<input v-model=\"a\" aria-label=\"a > b\" type=\"checkbox\">",
    ] {
        let chosen = habit(markup);
        assert!(chosen.concat().contains("for a checkbox"), "{chosen:?}");
    }
}

/// **A value is not asked about**: a name is refused whatever is written after
/// it, and nothing is.
#[test]
fn a_dynamic_attribute_and_a_static_one_are_the_same() {
    let help = "write `class`, the nearest name `<p>` has";
    for value in ["", "=\"big\"", "={name}", "=\"{name} big\"", "=big"] {
        refused(&format!("<p clas{value}>Hi</p>"), "p", "clas", help);
        clean(&format!("<p class{value}>Hi</p>"));
    }
    // In a loop and in a branch, as anywhere.
    refused(
        "{#each names as n (n)}{#if open}<p clas={n}>Hi</p>{/if}{/each}",
        "p",
        "clas",
        help,
    );
    refused(
        "{#if open}<p clas=\"a\">Hi</p>{:else}<p>Hi</p>{/if}",
        "p",
        "clas",
        help,
    );
}

/// **HTML reads a name whatever its case**, so React's `tabIndex` is sent as it
/// is written, and works.
#[test]
fn a_name_is_read_whatever_its_case() {
    clean("<input aria-label=\"A\" tabIndex=\"0\" readOnly autoComplete=\"off\" maxLength=\"3\">");
    clean("<img srcSet=\"/a.png 2x\" src=\"/a.png\" ALT=\"A\">");
    clean("<p CLASS=\"big\" Data-Row=\"1\" ROLE=\"note\">Hi</p>");
    // A tag's too.
    refused(
        "<tABLE summery=\"a\"></tABLE>",
        "tABLE",
        "summery",
        "take it out, or write a name of your own as `data-summery`",
    );
    // An ARIA attribute's name is held to WAI-ARIA in any case (PW5033).
    let found = told(&view("<p ARIA-LABLE=\"a\">Hi</p>"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`ARIA-LABLE` is no ARIA attribute");
    clean("<p ARIA-LABEL=\"a\">Hi</p>");
    // And a handler's element is read as it is written (PW5013).
    let page = "module t\n\npage P() {\n    route \"/\"\n\n    signal n: Int = 0\n\n    view {\n        \
                <title>P</title>\n        <div role=\"button\" tabIndex=\"0\" on:press={() => n = 1}>\
                Go</div>\n    }\n}\n";
    assert_eq!(told(page), Vec::<Told>::new());
    let found = told(&page.replace(" tabIndex=\"0\"", ""));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "PW5013");
}

/// **And so is one whose presence is its value.** Until ADR-0471
/// `readOnly={open}` was sent as `readOnly="false"`, and the field was read-only.
#[test]
fn a_boolean_attribute_is_one_whatever_its_case() {
    let parts = |attribute: &str| {
        let src = view(&format!("<input aria-label=\"A\" {attribute}={{open}}>"));
        assert_eq!(told(&src), Vec::<Told>::new(), "{attribute}");
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        let built = pw_core::template_ir::build(&[&hir]);
        let v = built.iter().find(|t| t.path == "t.V~ui").expect("the view");
        v.chunks
            .iter()
            .filter_map(|c| match c {
                Chunk::Dynamic(Part::BooleanAttribute { name, .. }) => Some(format!("is {name}")),
                Chunk::Dynamic(Part::Attribute { name, .. }) => Some(format!("text {name}")),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(parts("readonly"), ["is readonly"]);
    assert_eq!(parts("readOnly"), ["is readOnly"]);
    assert_eq!(parts("DISABLED"), ["is DISABLED"]);
    assert_eq!(parts("title"), ["text title"]);
    // The standard marks each of its own, and other standards have some.
    assert_eq!(parts("hidden"), ["is hidden"]);
    assert_eq!(parts("switch"), ["is switch"]);
    assert_eq!(parts("webkitdirectory"), ["is webkitdirectory"]);
    // Text round a value is no presence, in any case.
    for name in ["readonly", "readOnly"] {
        let src = view(&format!("<input aria-label=\"A\" {name}=\"{{name}}!\">"));
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        let built = format!("{:?}", pw_core::template_ir::build(&[&hir]));
        assert!(
            built.contains("a boolean attribute's value is its presence"),
            "{name}"
        );
    }
}

/// **A custom element's names are its author's**, and HTML's `alpha` and
/// `switch` are an `<input>`'s: a text there stays one. So with each name that one or two of
/// HTML's elements have: `<my-frame credentialless={name}>` was sent as the name alone, and
/// refused in quotes, when the tables grew by them and these two were all that was left out.
#[test]
fn a_custom_elements_attribute_is_the_text_it_is_given() {
    let sent = |markup: &str| {
        let src = view(markup);
        assert_eq!(told(&src), Vec::<Told>::new(), "{markup}");
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        format!("{:?}", pw_core::template_ir::build(&[&hir]))
    };
    for markup in [
        "<color-picker alpha={name}></color-picker>",
        "<color-picker alpha=\"{name}%\"></color-picker>",
        "<my-tag switch={name}></my-tag>",
        // In any case, as HTML reads a name.
        "<my-tag Switch={name}></my-tag>",
        "<color-picker ALPHA=\"{name}%\"></color-picker>",
    ] {
        let built = sent(markup);
        assert!(!built.contains("BooleanAttribute"), "{markup}\n{built}");
        assert!(!built.contains("Blocked"), "{markup}\n{built}");
    }
    for name in [
        "alpha",
        "autopictureinpicture",
        "credentialless",
        "disablepictureinpicture",
        "disableremoteplayback",
        "shadowrootclonable",
        "shadowrootcustomelementregistry",
        "shadowrootdelegatesfocus",
        "shadowrootserializable",
        "switch",
        "webkitdirectory",
    ] {
        for value in ["{name}", "\"a {name}\""] {
            let markup = format!("<my-tag {name}={value}></my-tag>");
            let built = sent(&markup);
            assert!(!built.contains("BooleanAttribute"), "{markup}\n{built}");
            assert!(!built.contains("Blocked"), "{markup}\n{built}");
        }
    }
    // The names a component of anyone's means by being there, and those of every element.
    for name in [
        "allowfullscreen",
        "async",
        "autofocus",
        "autoplay",
        "checked",
        "controls",
        "customelementregistry",
        "default",
        "defer",
        "disabled",
        "formnovalidate",
        "headingreset",
        "hidden",
        "inert",
        "ismap",
        "itemscope",
        "loop",
        "multiple",
        "muted",
        "nomodule",
        "novalidate",
        "open",
        "playsinline",
        "readonly",
        "required",
        "reversed",
        "selected",
    ] {
        let markup = format!("<my-tag {name}={{open}}></my-tag>");
        assert!(sent(&markup).contains("BooleanAttribute"), "{markup}");
    }
}

/// What the language itself writes in a tag, and what other standards add.
#[test]
fn what_is_not_the_standards_and_is_read_is_taken() {
    clean("<p role=\"note\" aria-hidden=\"true\" slot=\"a\" style:width=\"3\">Hi</p>");
    // RDFa (ADR-0186's Open Graph is a page's `<meta property>`).
    clean("<p vocab=\"https://schema.org/\" typeof=\"Book\">Hi</p>");
    clean("<span property=\"price\" content=\"9.99\">9,99</span>");
    clean("<div rel=\"author\" resource=\"/ada\">Hi</div>");
    refused(
        "<span content=\"9.99\">9,99</span>",
        "span",
        "content",
        "take it out, or write it on an element that has it: `<meta>`",
    );
    // Other standards' that a browser reads.
    clean("<input type=\"file\" aria-label=\"A\" capture=\"user\" webkitdirectory>");
    clean("<p part=\"text\" elementtiming=\"text\">Hi</p>");
    clean("<video disablePictureInPicture disableRemotePlayback></video>");
    clean("<video controls controlsList=\"nodownload\" x-webkit-airplay=\"allow\"></video>");
    clean("<iframe src=\"/a\" title=\"A\" credentialless csp=\"default-src 'self'\"></iframe>");
    clean("<button type=\"button\" interestfor=\"a\">Hi</button><p id=\"a\" popover>A</p>");
    clean("<div role=\"toolbar\" aria-label=\"A\" focusgroup=\"toolbar\">Hi</div>");
    // Which HTML allows, and one value alone.
    clean("<p xmlns=\"http://www.w3.org/1999/xhtml\">Hi</p>");
    refused(
        "<p xmlns=\"http://www.w3.org/2000/svg\">Hi</p>",
        "p",
        "xmlns",
        "take it out, or write a name of your own as `data-xmlns`",
    );
    refused(
        "<audio disablepictureinpicture></audio>",
        "audio",
        "disablepictureinpicture",
        "take it out, or write it on an element that has it: `<video>`",
    );
    // A textarea's value is its text (PW5036), and a stylesheet's type CSS's.
    clean("<textarea aria-label=\"A\" value=\"Ada\"></textarea>");
    clean("<style type=\"text/css\">p { color: red }</style>");
}

/// A program of the corpus is told nothing of its attributes: a resource's
/// arguments, an animation's name and a stream's parts are the language's.
#[test]
fn the_corpus_is_taken() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/accepted");
    let mut read = 0;
    for entry in std::fs::read_dir(root).expect("the corpus") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|x| x != "pw") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("a program");
        let found: Vec<Told> = told(&src).into_iter().filter(|t| t.0 == "PW5054").collect();
        assert_eq!(found, Vec::<Told>::new(), "{}", path.display());
        read += usize::from(src.contains(" animation={") || src.contains(" resource={"));
    }
    assert!(read >= 2, "{read}");
    // What nothing of that name animates is no animation.
    refused(
        "<p animation={name}>Hi</p>",
        "p",
        "animation",
        "take it out, or write a name of your own as `data-animation`",
    );
}

/// **What the table does not know is not judged.**
#[test]
fn a_component_a_custom_element_and_a_drawing_are_not_held_to_it() {
    clean("<my-field clas=\"a\" className=\"b\">Hi</my-field>");
    clean("<marquee clas=\"a\">Hi</marquee>");
    clean(
        "<svg viewBox=\"0 0 9 9\" clas=\"a\"><path d=\"M0 0\" /><a xlink:href=\"#a\">Hi</a></svg>",
    );
    clean("<math display=\"block\"><mi mathvariant=\"normal\">x</mi></math>");
    clean("<math><mtext><b foo=\"1\">x</b></mtext></math>");
    // What stands beside a resource is given to it.
    let resource = told(&view("<div resource={names} center={open}></div>"));
    assert!(resource.iter().all(|t| t.0 != "PW5054"), "{resource:?}");
    clean("<svg>{#if open}<a foo=\"a\">Hi</a>{/if}</svg>");
    clean("<svg>{#if open}<a foo=\"a\">Hi</a>{:else}<g />{/if}</svg>");
    // Markup that a value chooses is told that alone (ADR-0472).
    let chosen = told(&view("<svg>{if open { <a foo=\"a\">Hi</a> }}</svg>"));
    let chosen: Vec<&str> = chosen.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(chosen, ["PW5055"]);
    // Beside a drawing, HTML's own is held.
    refused(
        "<svg></svg><a foo=\"a\">Hi</a>",
        "a",
        "foo",
        "take it out, or write a name of your own as `data-foo`",
    );
    // A component's props are its own, and another rule's.
    let found = told(&view("<Card name={name} clas=\"a\" />"));
    assert!(found.iter().all(|t| t.0 != "PW5054"), "{found:?}");
    assert!(!found.is_empty());
}

/// **A component may have an element's name.** `<Header text={name} />` is the
/// program's `Header`, and no `<header>`: until the whole suite was run, it was
/// told that it has no attribute `text`.
#[test]
fn a_component_named_as_an_element_is_a_component() {
    for (element, _) in listed().into_iter().skip(1) {
        let name = element[..1].to_uppercase() + &element[1..];
        let own = format!("view {name}(text: String) {{\n    <b>{{text}}</b>\n}}\n");
        let used = view(&format!("<main><{name} text={{name}} /></main>"));
        let found = told(&format!("{used}\n{own}"));
        assert!(found.iter().all(|t| t.0 != "PW5054"), "{name}: {found:?}");
    }
}

/// **A view may hold a part of a drawing**, which nothing in it says: what only
/// SVG has begins one, and so does an `<a>` that holds it.
#[test]
fn a_part_of_a_drawing_is_one() {
    clean("<g><a fill=\"red\">Hi</a><video x=\"1\"></video></g>");
    clean("<a href=\"/\" transform=\"translate(4 0)\"><rect width=\"3\" /></a>");
    clean("<a href=\"/\" fill=\"red\">{#if open}<text>Hi</text>{/if}</a>");
    // A link that shows a drawing is HTML's.
    refused(
        "<a href=\"/\" fill=\"red\"><svg viewBox=\"0 0 9 9\"><path d=\"M0 0\" /></svg></a>",
        "a",
        "fill",
        "take it out, or write a name of your own as `data-fill`",
    );
}

/// **An icon copied from a React program** has names no drawing's standard has,
/// and was drawn without what they say.
#[test]
fn a_name_of_reacts_in_a_drawing_is_told_svgs() {
    let in_a_drawing = |tag: &str, name: &str, help: &str| {
        let element = format!("<{tag} {name}=\"a\">");
        let markup = match tag {
            "svg" => format!("{element}</svg>"),
            _ => format!("<svg>{element}</{tag}></svg>"),
        };
        refused(&markup, tag, name, help);
    };
    in_a_drawing("svg", "className", "write `class`, as `class=\"big\"`");
    in_a_drawing("path", "strokeWidth", "write `stroke-width`, as SVG does");
    in_a_drawing(
        "path",
        "strokeLinecap",
        "write `stroke-linecap`, as SVG does",
    );
    in_a_drawing("use", "xlinkHref", "write `href`, as SVG does");
    in_a_drawing(
        "g",
        "v-if",
        "write `{#if open} .. {/if}` around the element",
    );
    // SVG's own names have capitals too.
    clean(
        "<svg viewBox=\"0 0 9 9\" preserveAspectRatio=\"none\"><linearGradient \
         gradientUnits=\"userSpaceOnUse\"><stop stop-color=\"red\" /></linearGradient></svg>",
    );
    // MathML once had these, with no capital.
    clean("<math><mi fontstyle=\"normal\" fontweight=\"bold\">x</mi></math>");
    // What a component, a custom element and a resource are given is theirs.
    let src = view("<svg><Bar strokeWidth={name} className={name} key={name} /></svg>");
    let bar = "view Bar(strokeWidth: String, className: String, key: String) {\n    \
               <text class={className} stroke-width={strokeWidth}>{key}</text>\n}\n";
    assert_eq!(told(&format!("{src}\n{bar}")), Vec::<Told>::new());
    clean(
        "<svg><foreignObject><my-tag key=\"a\" className=\"b\" \
         fontSize=\"3\">Hi</my-tag></foreignObject></svg>",
    );
    let resource = told(&view("<svg resource={names} fontSize={open}></svg>"));
    assert!(resource.iter().all(|t| t.0 != "PW5054"), "{resource:?}");
    // And HTML's elements have none of SVG's.
    refused(
        "<p strokeWidth=\"3\">Hi</p>",
        "p",
        "strokeWidth",
        "take it out, or write a name of your own as `data-stroke-width`",
    );
}

/// **What this rule does not judge, another still does.** A slip keeps PW5013,
/// PW5014, PW5035 and PW5053 quiet where PW5054 says it, and only there.
#[test]
fn a_slip_no_one_else_tells_is_told_as_before() {
    let codes =
        |markup: &str| -> Vec<String> { told(&view(markup)).into_iter().map(|t| t.0).collect() };
    let press = "on:press={() => go()}";
    let inside = |markup: &str| format!("<svg><foreignObject>{markup}</foreignObject></svg>");
    for (markup, code) in [
        (
            format!("<my-tag rol=\"button\" tabindx=\"0\" {press}>A</my-tag>"),
            "PW5013",
        ),
        (
            format!("<svg><g rol=\"button\" tabindex=\"0\" {press}></g></svg>"),
            "PW5013",
        ),
        (inside("<img atl=\"A\" src=\"/a.png\">"), "PW5053"),
        (
            inside("<input type=\"image\" atl=\"A\" src=\"/a.png\">"),
            "PW5053",
        ),
        (inside("<input arialabel=\"A\">"), "PW5014"),
        (
            inside("<label fro=\"b\">A</label><input id=\"b\">"),
            "PW5014",
        ),
        (
            inside("<link rell=\"stylesheet\" href=\"/a.css\">"),
            "PW5035",
        ),
    ] {
        let found = codes(&markup);
        assert!(found.iter().any(|c| c == code), "{markup}: {found:?}");
        assert!(
            !found.contains(&"PW5054".to_string()),
            "{markup}: {found:?}"
        );
    }
    // Control: where it is judged, PW5054 alone says it.
    let judged = codes(&format!("<p rol=\"button\" tabindx=\"0\" {press}>A</p>"));
    assert!(!judged.contains(&"PW5013".to_string()), "{judged:?}");
    assert_eq!(judged.iter().filter(|c| *c == "PW5054").count(), 2);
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

/// **A page of icons is checked as fast as before**: each of its names was
/// measured against every one HTML has, at every element.
#[test]
fn a_drawing_costs_no_more_than_its_size() {
    let icon = "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke-width=\"2\" \
                stroke-linecap=\"round\"><path d=\"M0 0\" stroke-dasharray=\"3\" /></svg>";
    let time = |src: &str| {
        let start = Instant::now();
        assert_eq!(told(src), Vec::<Told>::new());
        start.elapsed()
    };
    let plain = view(&"<div class=\"a\"><p id=\"{name}\">a</p></div>".repeat(200));
    let icons = view(&icon.repeat(200));
    is_less_than(6, || time(&plain), || time(&icons));
}

/// **A form that is right does not read its page again** to be asked whether its
/// `method` is a slip of one: 1,600 of them took five seconds.
#[test]
fn a_form_costs_no_more_than_its_size() {
    let time = |form: &str| {
        let form = format!("<form{form}><button>go</button></form>").repeat(800);
        let src = format!(
            "module t\n\npage P() {{\n    route \"/p\"\n    view {{\n        \
             <title>a</title>{form}\n    }}\n}}\n"
        );
        let start = Instant::now();
        assert_eq!(told(&src), Vec::<Told>::new());
        start.elapsed()
    };
    // A form of no `method` reads no more than itself.
    is_less_than(3, || time(""), || time(" method=\"get\""));
}

/// **One mistake is told once.** What another rule answers it answers alone, and
/// a rule that asks for an attribute does not ask for one that is mistyped.
#[test]
fn one_mistake_is_one_error() {
    let codes =
        |markup: &str| -> Vec<String> { told(&view(markup)).into_iter().map(|t| t.0).collect() };
    for (markup, code) in [
        ("<p onClick=\"go()\">Hi</p>", "PW5023"),
        ("<p onmouseenter=\"go()\">Hi</p>", "PW5023"),
        ("<style scoped>p { color: red }</style>", "PW5023"),
        ("<style lang=\"scss\">p { color: red }</style>", "PW5023"),
        ("<style src=\"/a.css\"></style>", "PW5023"),
        ("<p srcdoc=\"a\">Hi</p>", "PW5023"),
        ("<p aria-lable=\"a\">Hi</p>", "PW5033"),
        // In a view of no signal too, which only the backend refused.
        ("<p bind:title={name}>Hi</p>", "PW5304"),
        // What it names is no element's, and it is no `<label>`'s.
        ("<p for=\"nobody\">Hi</p>", "PW5054"),
        (
            "<select aria-label=\"A\" value=\"a\"><option>a</option></select>",
            "PW5036",
        ),
        // Of its own, each asked for once.
        ("<img atl=\"A\" src=\"/a.png\">", "PW5054"),
        ("<input type=\"image\" atl=\"A\" src=\"/a.png\">", "PW5054"),
        ("<link rell=\"stylesheet\" href=\"/a.css\">", "PW5054"),
        ("<link rle=\"stylesheet\" href=\"/a.css\">", "PW5054"),
        ("<input tpye=\"hidden\" name=\"a\" value=\"b\">", "PW5054"),
        ("<form action=\"/x\" methd=\"post\"></form>", "PW5054"),
        ("<dialog opne aria-label=\"A\">Hi</dialog>", "PW5054"),
        // A view's prop, and no element's.
        ("<Card name={name} bind:title={name} />", "PW0619"),
        ("<input arialabel=\"A\">", "PW5054"),
        (
            "<label htmlFor=\"a\">A</label><input id=\"a\" name=\"a\">",
            "PW5054",
        ),
        (
            "<label fro=\"a\">A</label><input id=\"a\" name=\"a\">",
            "PW5054",
        ),
    ] {
        assert_eq!(codes(markup), [code], "{markup}");
    }
    // What answers a form is asked once its method is one: a post is a command's
    // or an upload's to answer, and a page has only its own address.
    let form = |given: &str| {
        let page = "page Sent() {\n    route \"/sent\"\n    view {\n        \
                    <title>Sent</title>\n        <p>a</p>\n    }\n}\n";
        let form = view(&format!("<form action=\"/save\" {given}></form>"));
        let all = told(&format!("{form}\n{page}")).into_iter();
        all.map(|t| t.0).collect::<Vec<_>>()
    };
    assert_eq!(form("methd=\"post\""), ["PW5054"]);
    assert!(!form("").is_empty() && !form("").contains(&"PW5054".to_string()));
    // A view's prop, where a signal is read too.
    let own = view("a")
        + "\ncomponent Own() {\n    signal text: String = \"\"\n    view {\n        \
           <Card name={text} bind:title={text} />\n    }\n}\n";
    let own: Vec<String> = told(&own).into_iter().map(|t| t.0).collect();
    assert_eq!(own, ["PW0619"]);
    // `bind:value` is written as a `value`, which a `<p>` has not: PW5304 says
    // whose it is.
    let bound = codes("<p bind:value={name}>Hi</p>");
    assert!(bound.contains(&"PW5304".to_string()), "{bound:?}");
    assert!(!bound.contains(&"PW5054".to_string()), "{bound:?}");
    // Written twice, it is two mistakes: that it is, and that it is there.
    assert_eq!(codes("<p foo foo>Hi</p>"), ["PW5054", "PW0028"]);
    // What is left out is still asked for.
    assert_eq!(
        codes("<img foo=\"A\" src=\"/a.png\">"),
        ["PW5053", "PW5054"]
    );
    assert_eq!(
        codes("<label htmlFor=\"b\">A</label><input id=\"a\" name=\"a\">"),
        ["PW5054", "PW5014"]
    );
}

/// A page's metadata and its canonical address are the host's to write, and
/// PW5034 and PW5035 say what of them it writes.
#[test]
fn a_pages_metadata_is_not_judged_twice() {
    let page = |markup: &str| {
        format!(
            "module t\n\npage P() {{\n    route \"/\"\n\n    view {{\n        <title>P</title>\n        \
             {markup}\n        <main><p>Hi</p></main>\n    }}\n}}\n"
        )
    };
    assert_eq!(
        told(&page("<meta property=\"og:title\" content=\"P\">")),
        Vec::<Told>::new()
    );
    let codes =
        |markup: &str| -> Vec<String> { told(&page(markup)).into_iter().map(|t| t.0).collect() };
    assert_eq!(
        codes("<meta name=\"description\" contnt=\"P\">"),
        ["PW5034"]
    );
    let canonical = codes("<link rel=\"canonical\" herf=\"/\">");
    assert!(canonical.contains(&"PW5035".to_string()), "{canonical:?}");
    assert!(!canonical.contains(&"PW5054".to_string()), "{canonical:?}");
    // An item's property is markup like any other.
    refused(
        "<p itemscope><meta itemprop=\"price\" contnt=\"9\"></p>",
        "meta",
        "contnt",
        "write `content`, the nearest name `<meta>` has",
    );
}
