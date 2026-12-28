//! **Markup is a line of its view, or stands in other markup** (ADR-0472).
//!
//! `{if open { <p>a</p> } else { <p>b</p> }}` checked clean and sent both
//! paragraphs, after the rest of the view, and `"Hello"` on a line of a view's
//! own was sent nowhere. Each test states what is told, and what is right.

use pw_core::check::check_sources;
use pw_core::template_ir::{Chunk, build};

/// A code, what it underlines, its message and its help.
type Told = (String, String, String, String);

fn told(src: &str) -> Vec<Told> {
    check_sources(&[("t.pw".to_string(), src.to_string())])
        .into_iter()
        .flat_map(|(_, found)| found)
        .map(|d| {
            (
                d.code.to_string(),
                src[d.primary_span.clone()].to_string(),
                d.message.clone(),
                (d.repairs.iter()).map(|r| r.description.as_str()).collect(),
            )
        })
        .collect()
}

/// A view of `lines`, given a `Bool`, a text, a list, a sum type and an `Option`.
fn view(lines: &str) -> String {
    format!(
        "module t\n\ntype Seen = New | Old(String)\n\nfn f(x: Int) -> Int {{\n    x\n}}\n\nfn g() -> () !{{}} {{\n    todo\n}}\n\n\
         view Card(head: String) {{\n    <p>{{head}}</p>\n}}\n\n\
         view V(open: Bool, name: String, names: List<String>, seen: Seen, some: Option<Int>) {{\n    {lines}\n}}\n"
    )
}

/// One error is told of `lines`: `code`, at `at`, with this message and help.
fn once(lines: &str, code: &str, at: &str, message: &str, help: &str) {
    let all: Vec<[String; 4]> = told(&view(lines)).into_iter().map(Into::into).collect();
    assert_eq!(all, [[code, at, message, help]], "{lines}");
}

fn clean(lines: &str) {
    assert_eq!(told(&view(lines)), Vec::<Told>::new(), "{lines}");
}

/// **What chooses a value chooses no markup**, and is told the block that does,
/// at its word, once.
#[test]
fn a_choice_of_markup_is_told_its_block() {
    let told_if = "an `if` chooses a value, and markup is none: a view chooses with `{#if}`";
    let both = "write `{#if open}..{:else}..{/if}`, with the markup between";
    for lines in [
        "<main>{if open { <p>a</p> } else { <p>b</p> }}</main>",
        "if open { <p>a</p> } else { <p>b</p> }",
        "{if open { <p>a</p> } else { \"b\" }}",
        // The outer one alone.
        "if open { if open { <p>a</p> } } else { <b>b</b> }",
        "if open { for n in names { <li>{n}</li> } } else { <b>b</b> }",
    ] {
        once(lines, "PW5055", "if", told_if, both);
    }
    once(
        "<main>{if name == \"a\" { <p>a</p> }}</main>",
        "PW5055",
        "if",
        told_if,
        "write `{#if name == \"a\"}..{/if}`, with the markup between",
    );
    // What is too long to say again is left out.
    once(
        "<main>{if name == \"a name that is longer than the rest\" { <p>a</p> }}</main>",
        "PW5055",
        "if",
        told_if,
        "write `{#if ..}..{/if}`, with the markup between",
    );
    // So is what is written on two lines.
    once(
        "<main>{if f(\n    1) == 1 { <p>a</p> }}</main>",
        "PW5055",
        "if",
        told_if,
        "write `{#if ..}..{/if}`, with the markup between",
    );

    let matched = |lines: &str, block: &str, help: &str| {
        let message = format!(
            "a `match` chooses a value, and markup is none: a view chooses with `{{#{block}}}`"
        );
        let help = format!("write `{help}`, with the markup between");
        once(lines, "PW5055", "match", &message, &help);
    };
    matched(
        "<main>{match seen { New => <p>a</p>, Old(d) => <p>{d}</p> }}</main>",
        "match",
        "{#match seen}{:New}..{/match}",
    );
    matched(
        "match seen { Old(d) => <p>{d}</p>, _ => <p>a</p> }",
        "match",
        "{#match seen}{:Old(d)}..{/match}",
    );
    // `{#match}` takes neither a text nor a `Bool` apart.
    matched(
        "match name { \"a\" => <p>a</p>, _ => <p>b</p> }",
        "if",
        "{#if name == \"a\"}..{:else}..{/if}",
    );
    matched(
        "match open { true => <p>a</p>, false => <p>b</p> }",
        "if",
        "{#if open}..{:else}..{/if}",
    );
    matched(
        "match open { false => <p>a</p>, true => <p>b</p> }",
        "if",
        "{#if !open}..{:else}..{/if}",
    );

    // A case is written as a block takes it, and what no block does is said.
    matched(
        "match seen { New | Old(_) => <p>a</p> }",
        "match",
        "{#match seen}{:New}..{/match}",
    );
    matched(
        "match some { Some(1) => <p>a</p>, _ => <p>b</p> }",
        "match",
        "{#match some}{:Some(..)}..{/match}",
    );
    // A sign before two values is of both, and each of two cases is asked for.
    matched(
        "match open & name == \"a\" { false => <p>a</p>, true => <p>b</p> }",
        "if",
        "{#if !(open & name == \"a\")}..{:else}..{/if}",
    );
    matched(
        "match !open { false => <p>a</p>, true => <p>b</p> }",
        "if",
        "{#if !(!open)}..{:else}..{/if}",
    );
    matched(
        "match name { \"a\" | \"b\" => <p>a</p>, _ => <p>b</p> }",
        "if",
        "{#if name == \"a\" | name == \"b\"}..{:else}..{/if}",
    );
    once(
        "match name { one => <p>{one}</p> }",
        "PW5055",
        "match",
        "a `match` chooses a value, and markup is none",
        "write the markup with no `match` round it: its arm takes every value",
    );

    let each = "write `{#each names as name (name)} .. {/each}` around the markup of one row";
    for lines in [
        "<ul>{for n in names { <li>{n}</li> }}</ul>",
        "for n in names { <li>{n}</li> }",
    ] {
        once(
            lines,
            "PW5055",
            "for",
            "a `for` shows no markup: a view repeats it with `{#each}`",
            each,
        );
    }
    for lines in [
        "<ul>{names.map((n) => <li>{n}</li>)}</ul>",
        "names.map((n) => <li>{n}</li>)",
    ] {
        once(
            lines,
            "PW5055",
            "names.map",
            "a list of markup is no value: a view repeats it with `{#each}`",
            each,
        );
    }
    // `{#each}` takes no `Option`, and the loop is not told so too.
    once(
        "for n in some { <li>{n}</li> }",
        "PW5055",
        "for",
        "a `for` shows no markup: a view takes an `Option` apart with `{#match}`",
        "write `{#match some}{:Some(value)}..{/match}`, with the markup between",
    );
    once(
        "{some.map((n) => <li>{n}</li>)}",
        "PW5055",
        "some.map",
        "an `Option` of markup is no value: a view takes it apart with `{#match}`",
        "write `{#match some}{:Some(value)}..{/match}`, with the markup between",
    );
    // In an element too, where an `Option` has no text form.
    once(
        "<ul>{some.map((n) => <li>{n}</li>)}</ul>",
        "PW5055",
        "some.map",
        "an `Option` of markup is no value: a view takes it apart with `{#match}`",
        "write `{#match some}{:Some(value)}..{/match}`, with the markup between",
    );
    once(
        "{names.filter((n) => n == \"a\").map((n) => <li>{n}</li>)}",
        "PW5055",
        "names.filter((n) => n == \"a\").map",
        "a list of markup is no value: a view repeats it with `{#each}`",
        "write `{#each names as name (name)} .. {/each}` around the markup of one row",
    );
    // One in another choice is told with it, and not that a list has no `map`.
    let map = "names.map((n) => <li>{n}</li>)";
    for (lines, at) in [
        (
            format!("<ul>{{if open {{ {map} }} else {{ <li>a</li> }}}}</ul>"),
            "if",
        ),
        (
            format!("<ul>{{match open {{ true => {map}, _ => <li>a</li> }}}}</ul>"),
            "match",
        ),
        (format!("<ul>{{for n in names {{ {map} }}}}</ul>"), "for"),
        (format!("<ul>{{names.map((m) => {map})}}</ul>"), "names.map"),
        (
            format!("let row = if open {{ {map} }} else {{ <li>a</li> }}"),
            "if",
        ),
        (format!("[<li>a</li>, {map}]"), "<li>a</li>"),
    ] {
        let all: Vec<[String; 2]> = (told(&view(&lines)).into_iter())
            .map(|t| [t.0, t.1])
            .collect();
        assert_eq!(all, [["PW5055", at]], "{lines}");
    }
    // A mistake in what chooses is one of its own.
    let filtered = "{names.filter((n) => name.nothing == n).map((n) => <li>{n}</li>)}";
    let filtered = told(&view(&format!("<ul>{filtered}</ul>"))).into_iter();
    let filtered: Vec<[String; 2]> = filtered.map(|t| [t.0, t.1]).collect();
    assert_eq!(filtered[1..], [["PW0610", "name.nothing"]]);
    // Each of two is told, and one in the markup of a block is.
    let two = "<main>{if open { <p>a</p> }}{if open { <p>b</p> }}</main>";
    assert_eq!(told(&view(two)).len(), 2);
    let inside = "{#if open}<p>{if open { <b>a</b> }}</p>{/if}";
    assert_eq!(told(&view(inside)).len(), 1);
    // The markup of a choice stands where the block's will: one in it is another.
    let within = "if open { <p>{if open { <b>a</b> }}</p> }";
    assert_eq!(told(&view(within)).len(), 2);
}

/// **Following the help gives a right view**, which sends each where it stands.
#[test]
fn the_blocks_it_names_are_right() {
    for (lines, sent) in [
        (
            "<main>{#if open}<p>a</p>{:else}<p>b</p>{/if}</main>",
            "conditional",
        ),
        (
            "<main>{#match seen}{:New}<p>a</p>{:Old(d)}<p>{d}</p>{/match}</main>",
            "match",
        ),
        ("<ul>{#each names as n (n)}<li>{n}</li>{/each}</ul>", "list"),
    ] {
        clean(lines);
        let src = view(lines);
        let hir = pw_core::lower::lower_file(&src, &pw_syntax::parse_tree(&src).green);
        let built = build(&[&hir]);
        let v = built.iter().find(|t| t.path == "t.V~ui").expect("the view");
        let between = matches!(
            &v.chunks[..],
            [Chunk::Static(open), Chunk::Dynamic(_), Chunk::Static(close)]
                if open.starts_with('<') && close.starts_with("</")
        );
        assert!(between, "{sent}: {:#?}", v.chunks);
        assert!(!format!("{:?}", v.chunks[1]).contains("Blocked"), "{sent}");
    }
}

/// **Markup is no value of any other kind either.**
#[test]
fn markup_held_by_a_value_is_told_where_it_goes() {
    let own = "write it where it is shown, or as a view of its own: `view Row() { .. }`, shown \
               as `<Row />`";
    once(
        "let row = <p>a</p>\n    <main>x</main>",
        "PW5055",
        "<p>a</p>",
        "a `let` holds a value, and markup is none",
        own,
    );
    let value = "markup is written where a value is";
    once("[<p>a</p>]", "PW5055", "<p>a</p>", value, own);
    once("<b>{[<p>a</p>]}</b>", "PW5055", "<p>a</p>", value, own);
    once("<b>{f(<p>a</p>)}</b>", "PW5055", "<p>a</p>", value, own);
    once(
        "<main>{<p>a</p>}</main>",
        "PW5055",
        "<p>a</p>",
        "markup in braces is no value",
        "leave out the braces",
    );
    once(
        "<main title={<p>a</p>}>a</main>",
        "PW5055",
        "<p>a</p>",
        "an attribute holds text, and this is markup",
        "write the attribute's text, and the markup inside the element",
    );
    once(
        "<Card head={<p>a</p>} />",
        "PW5055",
        "<p>a</p>",
        "a prop is a value, and markup is none",
        own,
    );
    // One value is told once, whatever it holds.
    once("[<p>a</p>, <p>b</p>]", "PW5055", "<p>a</p>", value, own);
    // No block can stand there, so none is named.
    once(
        "let row = if open { <p>a</p> } else { <p>b</p> }",
        "PW5055",
        "if",
        "a `let` holds a value, and markup is none",
        own,
    );
    once(
        "<Card head={if open { <p>a</p> } else { <p>b</p> }} />",
        "PW5055",
        "if",
        "a prop is a value, and markup is none",
        own,
    );
    once(
        "<main title={if open { <p>a</p> } else { <p>b</p> }}>a</main>",
        "PW5055",
        "if",
        "an attribute holds text, and this is markup",
        "write the attribute's text, and the markup inside the element",
    );
    once(
        "{#if <p>a</p>}<p>b</p>{/if}",
        "PW5055",
        "<p>a</p>",
        value,
        own,
    );
    // A name it is given has no text form, which is not told too.
    for (given, used, at) in [
        ("<p>a</p>", "{row}", "<p>a</p>"),
        ("<p>a</p>", "row", "<p>a</p>"),
        ("[<li>a</li>]", "<ul>{row}</ul>", "<li>a</li>"),
    ] {
        once(
            &format!("let row = {given}\n    {used}"),
            "PW5055",
            at,
            "a `let` holds a value, and markup is none",
            own,
        );
    }
    once(
        "<button type=\"button\" on:press={() => <p>a</p>}>a</button>",
        "PW5055",
        "<p>a</p>",
        value,
        own,
    );
    // A function has none to give.
    for (body, at) in [
        ("<p>a</p>", "<p>a</p>"),
        ("if x == 1 { <p>a</p> } else { <p>b</p> }", "if"),
    ] {
        let part = format!("module t\n\nfn part(x: Int) -> Int {{\n    {body}\n}}\n");
        let expected = [
            "PW5055",
            at,
            "`part` is no view, and markup is a view's",
            own,
        ];
        let all: Vec<[String; 4]> = told(&part).into_iter().map(Into::into).collect();
        assert_eq!(all, [expected], "{body}");
    }
    // An operator over it is PW5047's, alone.
    for lines in ["<p>a</p> + 1", "<p>a</p>?", "<p>a</p> as Int"] {
        let found = told(&view(lines));
        assert!(found.iter().all(|t| t.0 != "PW5055"), "{found:#?}");
        assert!(found.iter().any(|t| t.0 == "PW5047"), "{found:#?}");
    }
}

/// **A line that is no markup is shown nowhere**, and is told to stand in an
/// element.
#[test]
fn a_line_that_is_no_markup_is_told_where_it_is_shown() {
    let nowhere = |line: &str, help: &str| {
        let message = format!("`{line}` is no markup, so it is shown nowhere");
        for lines in [line.to_string(), format!("<p>a</p>\n    {line}")] {
            once(&lines, "PW5056", line, &message, help);
        }
    };
    nowhere("\"Hello\"", "write it in an element: `<p>Hello</p>`");
    nowhere("3", "write it in an element: `<p>3</p>`");
    nowhere(
        "\"Hello {name}\"",
        "write it in an element: `<p>{\"Hello {name}\"}</p>`",
    );
    nowhere("f(1)", "write it in an element: `<p>{f(1)}</p>`");
    // A value with no text form is told what does show it.
    nowhere("g()", "call it in a handler: `on:press={() => g()}`");
    nowhere(
        "some",
        "take it apart: `{#match some}{:Some(value)}..{/match}`",
    );
    nowhere(
        "seen",
        "write what it holds in an element: a field of it, or a `String` made from it",
    );
    nowhere(
        "if open { 3 }",
        "write `{#if open}..{/if}` around the element that shows it",
    );
    nowhere("name -> 3", "leave it out");
    // A block that is a call's is not lines of the view.
    once(
        "task.spawn(work) { f(1) }",
        "PW5056",
        "task.spawn(work)",
        "`task.spawn(work)` is no markup, so it is shown nowhere",
        "write it with its block in a page's or a component's own block, before `view { .. }`: a \
         view runs nothing",
    );
    nowhere(
        "task.spawn(work)",
        "to show what it gives, write it in an element: `<p>{task.spawn(work)}</p>`; to run it, call \
         it in a handler: `on:press={() => task.spawn(work)}`",
    );
    // One that holds nothing has no end, and a drawing is one.
    for (written, tag) in [("br {}", "<br>"), ("svg {}", "<svg>..</svg>")] {
        let word = written.trim_end_matches(" {}");
        once(
            written,
            "PW5056",
            word,
            &format!("`{word}` is no markup, so it is shown nowhere"),
            &format!("write an element with a tag: `{tag}`"),
        );
    }
    // An element as another language writes one, told once whatever it holds.
    for block in ["{ <p>a</p> }", "{ \"a\" }", "{ span { red } }"] {
        once(
            &format!("div {block}"),
            "PW5056",
            "div",
            "`div` is no markup, so it is shown nowhere",
            "write an element with a tag: `<div>..</div>`",
        );
    }
    nowhere("1 + 2", "write it in an element: `<p>{1 + 2}</p>`");
    nowhere(
        "if open { 3 } else { 4 }",
        "write it in an element: `<p>{if open { 3 } else { 4 }}</p>`",
    );
    let list = "write `{#each names as name (name)} .. {/each}` around the markup of one row";
    nowhere("[1]", list);
    nowhere("names", list);
    // A type over a text is written as one.
    let id = "module t\n\nopaque type Id = String\n\nview V(id: Id) {\n    <p>a</p>\n    id\n}\n";
    let id: Vec<Vec<String>> = told(id).into_iter().map(|t| vec![t.0, t.3]).collect();
    assert_eq!(id, [["PW5056", "write it in an element: `<p>{id}</p>`"]]);
    nowhere("for n in names { n }", list);
    nowhere("() => 3", "leave it out, or name it with `let`");
    // Text with a value in it reads as a record of a type `Hello`, or as two
    // lines.
    nowhere(
        "Hello {name}",
        "write text in an element, `<p>Hello {name}</p>`, or name it with `let`",
    );
    nowhere(
        "Hello, {name}",
        "write it in an element: `<p>Hello, {name}</p>`",
    );
    // Each value of a line is written as an element's text writes it.
    for (line, text) in [
        ("{name}, {open}", "{name}, {open}"),
        ("{name} {open}", "{name} {open}"),
        ("name, open", "{name}, {open}"),
        ("\"Hello\", {name}", "Hello, {name}"),
        ("f(1), 2", "{f(1)}, 2"),
        ("\"a < b\", {name}", "{\"a < b\"}, {name}"),
        ("Hello, there, {name}", "Hello, there, {name}"),
        ("Hello {name}, {open}", "Hello {name}, {open}"),
        ("Total: {name}, {open}", "Total: {name}, {open}"),
        ("total {name}", "total {name}"),
        ("\"Total\" {name}", "Total {name}"),
        ("(1 + 2), name", "{1 + 2}, {name}"),
        ("name, (1 + 2), ((3))", "{name}, {1 + 2}, 3"),
        ("({name}), 1.5", "{name}, 1.5"),
        ("1, ({name})", "1, {name}"),
        ("total {name}, of {open}", "total {name}, of {open}"),
        ("Hello, {name},", "Hello, {name},"),
    ] {
        nowhere(line, &format!("write it in an element: `<p>{text}</p>`"));
    }
    // A value that no element shows is told what does show it.
    nowhere("name, names", list);
    nowhere(
        "some, name",
        "take it apart: `{#match some}{:Some(value)}..{/match}`",
    );
    // Nor does a word with nothing in its braces.
    once(
        "total {}",
        "PW5056",
        "total",
        "`total` is no markup, so it is shown nowhere",
        "write it in an element: `<p>total</p>`; for a value, declare `total` and write \
         `<p>{total}</p>`",
    );
    // Two that a `;` parts are two.
    let parted = told(&view("<p>a</p>\n    name; 3")).into_iter();
    assert_eq!(parted.map(|t| t.1).collect::<Vec<_>>(), ["name", "3"]);
    // A comment is no text.
    once(
        "Hello, {name} // greets",
        "PW5056",
        "Hello, {name}",
        "`Hello, {name}` is no markup, so it is shown nowhere",
        "write it in an element: `<p>Hello, {name}</p>`",
    );
    nowhere("name", "write it in an element: `<p>{name}</p>`");
    // A word that names nothing is told this, and not to declare it.
    nowhere(
        "Hello",
        "write it in an element: `<p>Hello</p>`; for a value, declare `Hello` and write \
         `<p>{Hello}</p>`",
    );
    // What is too long to say again is left out.
    once(
        "f(1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1)",
        "PW5056",
        "f(1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1)",
        "this line is no markup, so it is shown nowhere",
        "write it in an element: `<p>{..}</p>`",
    );
    // What markup in the text would say is not said for it.
    nowhere("\"a < b\"", "write it in an element: `<p>{\"a < b\"}</p>`");
    // In braces, and after markup on its line.
    let named = "`name` is no markup, so it is shown nowhere";
    let help = "write it in an element: `<p>{name}</p>`";
    once("<p>a</p>\n    {name}", "PW5056", "name", named, help);
    let three = "`3` is no markup, so it is shown nowhere";
    for lines in ["<p>a</p>; 3", "<p>a</p>, 3"] {
        once(
            lines,
            "PW5056",
            "3",
            three,
            "write it in an element: `<p>3</p>`",
        );
    }
    for given in ["<main>a</main>", "\"Hello\"", "\"Hello\", {name}"] {
        once(
            &format!("return {given}"),
            "PW5056",
            "return",
            "`return` is no markup, so it is shown nowhere",
            "leave out `return`: a view's body is its markup, and a page's markup goes in \
             `view { .. }`, its `<title>` first",
        );
    }
}

/// **A signal is read there as it would be in a page**, and is told what to
/// write, and not that it is read once. One read in a `let` is told that.
#[test]
fn a_signal_read_there_is_told_once() {
    let page = |line: &str| {
        let signals = "signal open: Bool = false\n    signal names: List<String> = [\"Ada\"]\n    \
                       signal some: Option<String> = None";
        let src = format!(
            "module t\n\npage Home() {{\n    route \"/\"\n    {signals}\n    view {{\n        \
             <title>Home</title>\n        {line}\n    }}\n}}\n"
        );
        let codes = told(&src).into_iter().map(|t| [t.0, t.1]);
        codes.collect::<Vec<_>>()
    };
    for (line, code, at) in [
        ("if open { <p>a</p> }", "PW5055", "if"),
        (
            "match open { true => <p>a</p>, _ => <p>b</p> }",
            "PW5055",
            "match",
        ),
        ("for n in names { <p>{n}</p> }", "PW5055", "for"),
        ("{names.map((n) => <p>{n}</p>)}", "PW5055", "names.map"),
        (
            "<ul>{some.map((n) => <li>{n}</li>)}</ul>",
            "PW5055",
            "some.map",
        ),
        ("{open}", "PW5056", "open"),
        ("\"Is it {open}\"", "PW5056", "\"Is it {open}\""),
        ("let now = open", "PW5301", "open"),
        (
            "let part = if open { <p>a</p> } else { <p>b</p> }",
            "PW5055",
            "if",
        ),
        (
            "let rows = names.map((n) => <p>{n}</p>)",
            "PW5055",
            "names.map",
        ),
    ] {
        assert_eq!(page(line), [[code, at]], "{line}");
    }
    // Two mistakes are two.
    let both = page("<p>{names}</p>\n        {open}");
    assert_eq!(both, [["PW0609", "names"], ["PW5056", "open"]]);
    let both = page("let now = open\n        {names}");
    assert_eq!(both, [["PW5301", "open"], ["PW5056", "names"]]);
    let within = "if open { <p>a</p> } else { if names == [] { <p>b</p> } }";
    assert_eq!(page(within), [["PW5055", "if"]]);
    let both = page("if open { let now = names; <p>a</p> }");
    assert_eq!(both, [["PW5055", "if"], ["PW5301", "names"]]);
    let both = page("let part = <p>{names.nothing}</p>");
    let part = "<p>{names.nothing}</p>";
    assert_eq!(both, [["PW5055", part], ["PW0610", "names.nothing"]]);
}

/// **A row has the type of its list in a block**, and has none in a function
/// given to `.map`: that is not told of markup which moves to a block.
#[test]
fn a_row_of_a_list_is_told_once() {
    let of = |lines: &str| {
        let src = "module t\n\ntype Post = Post { id: Int, title: String }\n\n\
                   view Posts(posts: List<Post>) {\n    LINES\n}\n";
        let all = told(&src.replace("LINES", lines)).into_iter();
        all.map(|t| [t.0, t.1]).collect::<Vec<_>>()
    };
    let row = "<ul>{posts.map((p) => <li>{p.id} {p.title}</li>)}</ul>";
    assert_eq!(of(row), [["PW5055", "posts.map"]]);
    // One that gives no markup stays where it is, and is told.
    let ids = "<ul>{posts.map((p) => p.id)}</ul>";
    let both = of(&format!("{row}\n    {ids}"));
    assert!(both.contains(&["PW0408".to_string(), "p.id".to_string()]));
    assert_eq!(both.iter().filter(|t| t[0] == "PW0408").count(), 1);
    let each = "<ul>{#each posts as p (p.id)}<li>{p.id} {p.title}</li>{/each}</ul>";
    assert_eq!(of(each), Vec::<[String; 2]>::new());
}

/// **A clause is no line**: it is read after a line of a view as before the
/// first, by a declaration that reads it, and is told where none does.
#[test]
fn a_clause_after_a_line_is_read_or_is_told() {
    let program = |body: &str| format!("module t\n\n{body}\n");
    let titled = "view {\n        <title>Home</title>\n        <p>a</p>\n    }";
    for right in [
        "view V(name: String) {\n    let day = name\n    placement edge\n    <p>{day}</p>\n}"
            .to_string(),
        format!("page Home() {{\n    signal n: Int = 0\n    route \"/x\"\n    {titled}\n}}"),
        format!("page Home() {{\n    {titled}\n    route \"/x\"\n}}"),
        format!(
            "page Home() {{\n    signal n: Int = 0\n    route \"/x\"\n    cache shared\n    \
             placement edge\n    {titled}\n}}"
        ),
        "page Home() {\n    <title>Home</title>\n    <p>a</p>\n    route \"/x\"\n}".to_string(),
    ] {
        assert_eq!(told(&program(&right)), Vec::<Told>::new(), "{right}");
    }
    let wrong = |body: &str| {
        let all = told(&program(body)).into_iter();
        all.map(|t| [t.0, t.1]).collect::<Vec<_>>()
    };
    for line in ["cache private", "index names"] {
        let after = wrong(&format!("view V() {{\n    <p>a</p>\n    {line}\n}}"));
        assert_eq!(after, [["PW5105", line]]);
        let before = wrong(&format!("view V() {{\n    {line}\n    <p>a</p>\n}}"));
        assert_eq!(before, [["PW5105", line]]);
    }
    // So is one in a component's `view { .. }`, whose lines are names to the grammar,
    // and it is told of nothing else (ADR-0473).
    let within = "component C() {\n    view {\n        cache private\n        <p>a</p>\n        \
                  index names\n        <p>b</p>\n        route \"/x\"\n    }\n}";
    let of_none = ["cache private", "index names", "route \"/x\""];
    assert_eq!(wrong(within), of_none.map(|line| ["PW5105", line]));
    // One that a page does take is told so too: its `view` reads none (ADR-0480).
    let taken = "page Home() {\n    view {\n        <title>Home</title>\n        route \"/x\"\n\
                 \x20       <p>a</p>\n        route \"/y\"\n    }\n}";
    let routes = ["route \"/x\"", "route \"/y\""];
    assert_eq!(wrong(taken), routes.map(|line| ["PW5105", line]));
    // A resource's or an effect's is told, whose lines are not shown.
    let held = |lines: &str| {
        format!(
            "resource Held() -> Int {{\n    scope component\n    {lines}\n    acquire {{ 1 }}\n    \
             release(h) {{ g() }}\n}}\n\nfn g() -> () !{{}} {{ todo }}"
        )
    };
    let not_its_own = "delivery batched";
    for lines in [
        not_its_own.to_string(),
        format!("let x = 1\n    {not_its_own}"),
    ] {
        assert_eq!(wrong(&held(&lines)), [["PW5105", not_its_own]], "{lines}");
    }
    let effect = wrong("effect E {\n    capability c.d\n    let x = 1\n    cache private\n}");
    assert_eq!(effect, [["PW5105", "cache private"]]);
    // One in a block in a component is that block's.
    let widget = "resource widget {\n        scope component\n        acquire { g() }\n    }";
    let widget = format!(
        "component C() {{\n    placement browser\n    {widget}\n    view {{ <p>a</p> }}\n}}\n\n\
         fn g() -> () !{{}} {{ todo }}"
    );
    assert_eq!(wrong(&widget), Vec::<[String; 2]>::new());
    // A hook is no component's own, and says whose it is.
    let hook = "component C(n: Int) {\n    on_mount { () }\n    view { <p>{n}</p> }\n}";
    let hook: Vec<Told> = told(&program(hook));
    let help = "move `on_mount` to an `unsafe.lifecycle` statement, or remove it";
    assert_eq!(hook.len(), 1);
    assert_eq!((&hook[0].0[..], &hook[0].3[..]), ("PW5105", help));
    let kept = format!("signal n: Int = 0\n    storage device \"kept\"\n    {titled}");
    let kept = wrong(&format!("page Home() {{\n    route \"/\"\n    {kept}\n}}"));
    assert_eq!(kept, [["PW5105", "storage device \"kept\""]]);
}

/// **A view is told where it is written**, and not where it is used.
#[test]
fn a_view_told_of_a_line_is_not_told_where_it_is_shown() {
    let used = |lines: &str| {
        let src = view(lines) + "\nview Shown() {\n    <main><Part /></main>\n}\n";
        let src = src.replace(
            "view V(open: Bool, name: String, names: List<String>, seen: Seen, some: Option<Int>)",
            "view Part()",
        );
        told(&src).into_iter().map(|t| t.0).collect::<Vec<_>>()
    };
    assert_eq!(used("<p>a</p>"), Vec::<String>::new());
    for (lines, code) in [
        ("\"Hello\"", "PW5056"),
        ("{f(1)}", "PW5056"),
        ("return <p>a</p>", "PW5056"),
        ("if 1 == 1 { <p>a</p> }", "PW5055"),
        ("let row = <p>a</p>\n    <p>b</p>", "PW5055"),
        ("<p>a</p> -> 3", "PW5047"),
    ] {
        assert_eq!(used(lines), [code], "{lines}");
    }
    // What another rule has to say of the view is said where it is used: with
    // no such value, `row` would be read from the page that uses the view.
    assert_eq!(used("let row = 3\n    <p>{row}</p>"), ["PW5020"]);
    assert_eq!(
        used("{\n        let row = 3\n        <p>{row}</p>\n    }"),
        ["PW5020"]
    );
}

/// **A line with a mistake of its own is told of that alone.**
#[test]
fn another_mistake_on_the_line_is_told_and_not_this() {
    for (line, code) in [
        ("name.nothing", "PW0610"),
        ("f(absent)", "PW0021"),
        ("absent(1)", "PW0021"),
        ("{absent}", "PW0021"),
        ("Hello, {absent}", "PW0021"),
    ] {
        let found = told(&view(&format!("<p>a</p>\n    {line}")));
        let codes: Vec<&str> = found.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(codes, [code], "{line}");
    }
}

/// **A warning is no mistake of the line's**, and hides none.
#[test]
fn a_line_that_is_warned_of_is_told_too() {
    let src = "module t\n\ntype Price = Price { item: Int }\n\nsource Ledger\n    \
               holds        Price\n    transactions serializable\n    reads        strong\n    \
               changes      none\n    sets         per_key\n\n\
               fn price(item: Int) -> Result<Price, String> !{ database.read<Price> }\n    \
               host \"t:data/prices#one\"\n    set  prices\n\n\
               fn prices(items: List<Int>) -> List<Price> !{ database.read<Price> }\n    \
               host \"t:data/prices#all\"\n\n\
               materialize Shown() !{ database.read<Price> } {\n    placement origin\n    \
               partition public\n    regenerate on_invalidation\n    stampede single_flight\n    \
               view {\n        <p>a</p>\n        prices([1, 2])\n    }\n}\n";
    let of_the_line = told(src).into_iter().filter(|t| t.1 == "prices([1, 2])");
    let codes: Vec<String> = of_the_line.map(|t| t.0).collect();
    assert_eq!(codes, ["PW0406", "PW5056"]);
}

/// **What a view may hold beside its markup**, and what is no view's.
#[test]
fn what_is_right_is_told_nothing() {
    clean("signal more: Bool = false\n    let day = name\n    <p>{day}</p>");
    clean("(<p>a</p>)");
    clean("{<p>a</p>}");
    clean("todo");
    let provides = "module t\n\nsignal shown: Bool\n\nview V() {\n    \
                    provide shown = false\n    <p>{shown}</p>\n}\n";
    assert_eq!(told(provides), Vec::<Told>::new());
    clean("()");
    // `view { .. }` is a page's, and shows its lines in a view too.
    clean("view { <p>{name}</p> }");
    clean("view { view { <p>{name}</p> } }");
    clean("<p>{if open { \"yes\" } else { \"no\" }}</p>");
    clean("<p title={if open { \"yes\" } else { \"no\" }}>a</p>");
    clean("<main>{#if open}<p>a</p>{/if}</main>\n    {#if open}<p>b</p>{/if}");
    // A page's own block holds what is not shown, and its `view { .. }` what is.
    let page = |line: &str| {
        format!(
            "module t\n\npage Home() {{\n    route \"/\"\n    view {{\n        \
             <title>Home</title>\n        {line}\n    }}\n}}\n"
        )
    };
    assert_eq!(told(&page("<p>a</p>")), Vec::<Told>::new());
    let codes: Vec<String> = (told(&page("\"Hello\"")).into_iter())
        .map(|t| t.0)
        .collect();
    assert_eq!(codes, ["PW5056"]);
    // A word there is a word, as in a view.
    let word = "module t\n\npage Home() {\n    route \"/\"\n    view { Hello }\n}\n";
    let codes: Vec<String> = told(word).into_iter().map(|t| t.0).collect();
    assert_eq!(codes, ["PW5029", "PW5056"]);
    let codes: Vec<String> = (told(&page("if 1 == 1 { <p>a</p> }")).into_iter())
        .map(|t| t.0)
        .collect();
    assert_eq!(codes, ["PW5055"]);
    // Markup in the page's own block is sent as it stands.
    let own =
        |lines: &str| format!("module t\n\npage Home() {{\n    route \"/\"\n    {lines}\n}}\n");
    let titled = "<title>Home</title>\n    <p>a</p>";
    assert_eq!(told(&own(titled)), Vec::<Told>::new());
    // Text beside it is not, and what a page does is not text.
    let beside = told(&own(&format!("{titled}\n    \"Hello\"\n    {{f(1)}}")));
    let beside: Vec<String> = beside.into_iter().map(|t| t.0).collect();
    assert_eq!(beside, ["PW5056", "PW0021"]);
    // Nor is a value, or a text beside the page's `view { .. }`.
    let shows = "component Shown(n: Int) {\n    <p>a</p>\n    {n}\n}\n";
    let shows: Vec<[String; 2]> = told(&format!("module t\n\n{shows}"))
        .into_iter()
        .map(|t| [t.0, t.1])
        .collect();
    assert_eq!(shows, [["PW5056", "n"]]);
    let before = told(&own("\"Hello\"\n    view { <title>a</title> }"));
    let before: Vec<[String; 2]> = before.into_iter().map(|t| [t.0, t.1]).collect();
    assert_eq!(before, [["PW5056", "\"Hello\""]]);
    // One that shows none gives what its block does.
    let gives = "materialize Twice(n: Int) -> Int {\n    placement origin\n    partition public\n    \
                 regenerate on_invalidation\n    stampede single_flight\n    \
                 {\n        let twice = n + n\n        twice\n    }\n}\n";
    let gives = told(&format!("module t\n\n{gives}"));
    assert_eq!(gives, Vec::<Told>::new());
    let gives = "task.spawn(scope = component) { <b>a</b> }\n    view { <title>a</title> }";
    let gives: Vec<[String; 2]> = (told(&own(gives)).into_iter())
        .map(|t| [t.0, t.1])
        .collect();
    assert_eq!(gives, [["PW5055", "<b>a</b>"]]);
    for runs in ["", "let run = "] {
        let runs = format!("{runs}task.spawn(scope = component) {{ g() }}");
        let page = own(&format!("{runs}\n    view {{ <title>a</title> }}"));
        let page = format!("{page}\nfn g() -> () !{{}} {{ todo }}\n");
        assert_eq!(told(&page), Vec::<Told>::new(), "{page}");
    }
    // One that returns it is told so, and not that it has no title.
    for page in [
        own("return <p>a</p>"),
        own("view {\n    return <p>a</p>\n    }"),
    ] {
        let all: Vec<[String; 2]> = told(&page).into_iter().map(|t| [t.0, t.1]).collect();
        assert_eq!(all, [["PW5056", "return"]], "{page}");
        assert!(told(&page)[0].3.ends_with("its `<title>` first"), "{page}");
    }
    // A function's lines are no view's.
    let f = "module t\n\nfn f() -> Int {\n    3\n}\n";
    assert_eq!(told(f), Vec::<Told>::new());
}
