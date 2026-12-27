//! **A record built by its qualified name is that type's** (ADR-0456).
//!
//! `Posts.Post { .. }` parses as a record literal whose name is a path. Until
//! 2026-12-26 the name was dropped where it was lowered, so the checker took
//! it for a labelled statement: its fields were held to nothing, its value had
//! no type, and only the build refused it, as "a record with no type name".
//! Each test states one case, with a control.

use pw_core::check::{check_program_sources, check_sources};

const POSTS: &str = "module Posts\n\ntype Post = Post { id: Int, text: String }\n";

fn files(body: &str) -> Vec<(String, String)> {
    vec![
        ("Posts.pw".to_string(), POSTS.to_string()),
        (
            "app.pw".to_string(),
            format!("module app\nimport Posts\n\n{body}\n"),
        ),
    ]
}

fn reported(body: &str) -> Vec<String> {
    check_sources(&files(body))
        .into_iter()
        .flat_map(|(_, ds)| ds.into_iter().map(|d| format!("{} {}", d.code, d.message)))
        .collect()
}

#[test]
fn its_fields_are_held_to_its_type() {
    let made = |fields: &str| {
        reported(&format!(
            "fn made() -> Posts.Post !{{}} {{ Posts.Post {{ {fields} }} }}"
        ))
    };
    assert_eq!(made("id: 1, text: \"a\""), Vec::<String>::new());
    for (fields, says) in [
        ("id: \"1\", text: \"a\"", "Int"),
        ("id: 1", "text"),
        ("id: 1, text: \"a\", more: 2", "more"),
    ] {
        let found = made(fields);
        assert_eq!(found.len(), 1, "{fields}: {found:#?}");
        assert!(found[0].contains(says), "{fields}: {found:#?}");
    }
}

#[test]
fn its_value_has_its_type() {
    let found = reported("fn made() -> Int !{} { Posts.Post { id: 1, text: \"a\" } }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Post"), "{found:#?}");
}

#[test]
fn a_name_no_type_has_is_refused() {
    let found = reported("fn made() -> Int !{} {\n    let p = Posts.Note { id: 1 }\n    1\n}");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Posts.Note"), "{found:#?}");
    // Nor by its own name, which was accepted wherever nothing read the value.
    let found = reported("fn made() -> Int !{} {\n    let p = Note { id: 1 }\n    1\n}");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("PW0021 `Note`"), "{found:#?}");
    // A path names a type whatever it opens with: no clause is written by one.
    let found = reported("fn made() -> Int !{} {\n    let p = Posts.post { id: 1 }\n    1\n}");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Posts.post"), "{found:#?}");
}

#[test]
fn a_clause_whose_block_is_empty_names_no_type() {
    let found = reported("fn made() -> Int !{} {\n    cleanup { }\n    1\n}");
    assert!(!found.iter().any(|d| d.contains("cleanup")), "{found:#?}");
}

#[test]
fn it_is_compiled() {
    let body = "public query Made(n: Int) -> Posts.Post { Posts.Post { id: n, text: \"a\" } }";
    let found: Vec<_> = check_program_sources(&files(body))
        .into_iter()
        .flat_map(|(_, ds)| ds)
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}
