//! What the site's compiler answers (ADR-0452), part by part.

use std::cell::RefCell;

use pw_playground::{Call, Kind, Lesson, check, file_name};
use serde_json::{Value as Json, json};

const NOTES: &str = include_str!("../../../examples/notes/Notes.pw");

/// The lesson whose program is `program`, and what only its server has.
fn lesson(program: &str, given: Json) -> Lesson {
    serde_json::from_value(json!({ "program": program, "given": given })).expect("a lesson")
}

/// Runs nothing, for a program whose page works nothing out.
fn nothing(call: &Call) -> Option<Json> {
    panic!("asked to run {call:?}")
}

/// A page with a field, and what it works out of the field's first value.
fn counted(first: &str, count: &str) -> String {
    format!(
        "module Notes\n\nimport String\n\npage Home() {{\n    route \"/\"\n\n    \
         signal draft: String = \"{first}\"\n\n    view {{\n        <title>Notes</title>\n        \
         <main>\n            <input aria-label=\"New\" bind:value={{draft}} />\n            \
         <p>{{{count}}} of 80</p>\n        </main>\n    }}\n}}\n"
    )
}

/// The text a range of UTF-16 units covers.
fn at(source: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = source.encode_utf16().collect();
    String::from_utf16(&units[start..end]).expect("whole characters")
}

#[test]
fn a_program_that_holds_has_nothing_said_of_it() {
    let answer = check(NOTES, None, &nothing);
    assert!(answer.ok);
    assert_eq!(answer.printed, "");
    assert!(answer.findings.is_empty());
    assert!(answer.page.is_none(), "no page was asked for");
}

#[test]
fn a_finding_is_placed_as_a_browser_counts_a_string() {
    // Characters of two and four bytes before the finding: bytes, characters
    // and UTF-16 units each count them apart.
    let source = NOTES
        .replace(
            "module Notes\n",
            "module Notes\n\n// Les \u{e9}t\u{e9}s \u{1f600}\n",
        )
        .replace("cache private\n    key", "cache shared\n    key");
    let answer = check(&source, None, &nothing);
    assert!(!answer.ok);
    let [f] = &answer.findings[..] else {
        panic!("one finding: {:#?}", answer.findings);
    };
    assert_eq!(f.code, "PW5001");
    assert!(f.error);
    assert_eq!(at(&source, f.start, f.end), "cache shared");
    assert_eq!(
        at(&source, f.related[0].start, f.related[0].end),
        "me: User<UserId>"
    );
    assert!(
        f.why
            .as_deref()
            .is_some_and(|w| w.starts_with("A shared cache"))
    );
    assert_eq!(f.help, ["make the cache private, which stores per session"]);
}

#[test]
fn a_program_that_does_not_parse_says_where() {
    let source = "module Notes\n\npage Home() {\n    route \"/\"\n";
    let answer = check(source, Some(&lesson(source, json!({}))), &nothing);
    assert!(!answer.ok);
    assert!(
        answer.printed.starts_with("error: [PW0"),
        "{}",
        answer.printed
    );
    assert!(!answer.findings.is_empty());
    assert!(answer.page.is_none());
}

#[test]
fn a_page_is_drawn_with_the_programs_first_values() {
    let source = "module Notes\n\npage Home() {\n    route \"/\"\n    cache private\n\n    \
                  signal draft: String = \"<b>\"\n\n    view {\n        <title>Notes</title>\n        \
                  <main>\n            <h1>Notes</h1>\n            <p>{draft}</p>\n        </main>\n    }\n}\n";
    // The first value is the program's, whatever is given by its name.
    for given in [json!({}), json!({ "draft": "Milk" })] {
        let page = check(source, Some(&lesson(source, given)), &nothing);
        let page = page.page.expect("a page");
        assert_eq!(page.path, "Notes.Home~ui");
        assert_eq!(page.given, [""; 0], "it reads nothing it was given");
        assert!(page.html.contains("<h1>Notes</h1>"), "{}", page.html);
        assert!(
            page.html.contains("<p>&lt;b&gt;</p>"),
            "no comment is left in it: {}",
            page.html
        );
    }
}

/// What the notes' own server has, for a reader who is signed in.
fn notes() -> Lesson {
    lesson(
        NOTES,
        json!({ "notes": ["Buy milk"], "SignedIn~holds": true }),
    )
}

/// `NOTES` with `what`, which it holds once, as `by`.
fn notes_with(what: &str, by: &str) -> String {
    assert_eq!(NOTES.matches(what).count(), 1, "{what}");
    NOTES.replace(what, by)
}

#[test]
fn a_page_says_what_it_was_given_and_one_not_drawn_what_it_needs() {
    let run = |_: &Call| Some(json!(false));
    let drawn = check(NOTES, Some(&notes()), &run);
    assert_eq!(
        drawn.page.expect("a page").given,
        ["notes", "SignedIn~holds"]
    );
    assert_eq!(drawn.needs, None);
    for (given, needs) in [
        (json!({ "notes": ["Buy milk"] }), "SignedIn"),
        (json!({ "SignedIn~holds": true }), "notes"),
    ] {
        let said = check(NOTES, Some(&lesson(NOTES, given)), &run);
        assert!(said.ok && said.page.is_none());
        assert_eq!(said.needs.as_deref(), Some(needs));
    }
    // One that asks nothing of a server is not said to.
    let source = counted("Milk", "String.length(draft)");
    let said = check(&source, Some(&lesson(&source, json!({}))), &|_| None);
    assert!(said.page.is_none() && said.needs.is_none());
}

#[test]
fn a_querys_answer_is_given_only_while_it_is_the_lessons_own() {
    let run = |_: &Call| Some(json!(false));
    let drawn = |source: &str| {
        let said = check(source, Some(&notes()), &run);
        assert!(said.ok, "{}", said.printed);
        (said.page.is_some(), said.needs)
    };
    // What the query does not read may change.
    for (what, by) in [
        ("<h1>My notes</h1>", "<h1>Mine</h1>"),
        (
            "signal said: String = \"\"",
            "signal said: String = \"Hello\"",
        ),
        ("You already have that one.", "Twice."),
        ("Sign in to keep notes.", "Sign in."),
    ] {
        assert_eq!(drawn(&notes_with(what, by)), (true, None), "{by}");
    }
    // What it answers may not.
    let fewer = notes_with(
        "List.map(Notes.of_author(me), note => note.text)",
        "List.take(List.map(Notes.of_author(me), note => note.text), 1)",
    );
    assert_eq!(drawn(&fewer), (false, Some("notes".to_string())));
}

#[test]
fn what_a_page_works_out_is_the_answer_of_its_own_function() {
    let asked = RefCell::new(Vec::new());
    let run = |call: &Call| {
        assert_eq!(&call.module[..4], b"\0asm");
        asked
            .borrow_mut()
            .push((call.module.clone(), call.args.clone(), call.result));
        Some(json!("41"))
    };
    // A value given by the part's own name is not asked for, nor shown.
    let given = json!({ "#Notes.Home~ui~1": 7, "#Notes.Home~ui~2": 7 });
    let drawn = |source: &str| {
        let said = check(source, Some(&lesson(source, given.clone())), &run);
        said.page.expect("a page").html
    };
    let first = drawn(&counted("Milk", "String.length(draft)"));
    assert!(first.contains("<p>41 of 80</p>"), "{first}");
    let more = drawn(&counted("Milk", "String.length(draft) + 1"));
    assert!(more.contains("<p>41 of 80</p>"), "{more}");
    let asked = asked.into_inner();
    let [a, b] = &asked[..] else {
        panic!("one function each: {}", asked.len());
    };
    assert_eq!((&a.1, a.2), (&vec![(Kind::Text, json!("Milk"))], Kind::Int));
    assert_ne!(a.0, b.0, "another expression is another function");
}

#[test]
fn a_function_that_stops_or_answers_another_type_draws_no_page() {
    let source = counted("Milk", "String.length(draft)");
    for answer in [None, Some(json!(true)), Some(json!("many"))] {
        let said = check(&source, Some(&lesson(&source, json!({}))), &|_| {
            answer.clone()
        });
        assert!(said.ok, "the program still holds");
        assert!(said.page.is_none(), "{answer:?}");
    }
}

#[test]
fn a_program_is_named_by_its_module() {
    assert_eq!(file_name("module shop.cart\n"), "cart.pw");
    assert_eq!(file_name("// first\n\nmodule Notes\n"), "Notes.pw");
    assert_eq!(file_name("page Home() {}\n"), "app.pw");
    assert_eq!(file_name("module ../etc\n"), "app.pw");
}
