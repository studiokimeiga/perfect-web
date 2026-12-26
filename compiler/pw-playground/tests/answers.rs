//! What the site's compiler answers (ADR-0448), part by part.

use pw_playground::{check, file_name};
use serde_json::json;

const NOTES: &str = include_str!("../../../examples/notes/Notes.pw");

/// The text a range of UTF-16 units covers.
fn at(source: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = source.encode_utf16().collect();
    String::from_utf16(&units[start..end]).expect("whole characters")
}

#[test]
fn a_program_that_holds_has_nothing_said_of_it() {
    let answer = check(NOTES, None);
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
    let answer = check(&source, None);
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
    let answer = check(source, Some(&json!({})));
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
fn a_page_is_rendered_with_what_it_is_shown() {
    let source = "module Notes\n\npage Home() {\n    route \"/\"\n    cache private\n\n    \
                  signal draft: String = \"Milk\"\n\n    view {\n        <title>Notes</title>\n        \
                  <main>\n            <h1>Notes</h1>\n            <p>{draft}</p>\n        </main>\n    }\n}\n";
    let page = check(source, Some(&json!({}))).page.expect("a page");
    assert_eq!(page.path, "Notes.Home~ui");
    assert!(page.html.contains("<h1>Notes</h1>"), "{}", page.html);
    assert!(
        page.html.contains("<p>Milk</p>"),
        "no comment is left in it: {}",
        page.html
    );
    // Another value for a name replaces its first.
    let page = check(source, Some(&json!({ "draft": "<b>" })))
        .page
        .expect("a page");
    assert!(page.html.contains("<p>&lt;b&gt;</p>"), "{}", page.html);
    // A page the program does not have, and a value nothing gives, is none.
    assert!(
        check(source, Some(&json!({ "page": "Other" })))
            .page
            .is_none()
    );
    assert!(check(NOTES, Some(&json!({}))).page.is_none());
}

#[test]
fn a_program_is_named_by_its_module() {
    assert_eq!(file_name("module shop.cart\n"), "cart.pw");
    assert_eq!(file_name("// first\n\nmodule Notes\n"), "Notes.pw");
    assert_eq!(file_name("page Home() {}\n"), "app.pw");
    assert_eq!(file_name("module ../etc\n"), "app.pw");
}
