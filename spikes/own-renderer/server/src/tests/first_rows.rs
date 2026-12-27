//! **A program's first rows** (ADR-0456): once in a database's life, in memory
//! and on PostgreSQL alike, and refused whole where one is.
use super::tables::Asserted;
use super::*;
use crate::first_rows::{FirstRows, layer};

const APP: &str = r#"module shelf
import Stock.{ Thing }
import Stock
opaque type InteractionId = String
public query Left(item: String) -> Int
    freshness   0.seconds
    consistency strong
    key         item
{
    match Stock.get(item) { Some(thing) => thing.left, None => 0 }
}
command stock(item: String, left: Int) -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    invalidates   Left(item)
{
    Stock.put(Thing { item: item, left: left })
    Ok(left)
}
public page Shelf(item: String) {
    route     "/shelf/{item}"
    placement origin
    let left = query Left(item)
    view { <title>Shelf</title><main><p id="left">{left}</p></main> }
}
"#;

const STOCK: &str = r#"module Stock
type Thing = Thing { item: String, left: Int }
table Stock
    row     Thing
    key     item
    written by anyone
"#;

const DATA: &str = r#"module ShelfData
import Stock
source ShelfData
    holds        Stock
    transactions serializable
    reads        strong
    changes      none
    sets         one_call
"#;

const TEA: &str = r#"[{"into": "Stock", "row": {"item": "tea", "left": 3}}]"#;

fn built() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(
        &[],
        &[
            ("Stock.pw", STOCK),
            ("ShelfData.pw", DATA),
            ("shelf.pw", APP),
        ],
    )
}

fn read(text: &str) -> FirstRows {
    FirstRows::read(text).asserted("read")
}

/// Where its hosts keep the tables: a schema of the test's own, or memory.
type Kept<'a> = Option<&'a super::tables_pg::Schema>;

fn started(out: &std::path::Path, kept: Kept<'_>, first: &str) -> Result<Server, String> {
    let database = kept.map(|schema| schema.database());
    let tables = layer(out, database.as_ref(), Some(&read(first)))?;
    let out = out.to_path_buf();
    Server::from_build_served(out.clone(), out, None, None, tables)
}

fn on_each(schema: &str, witness: impl Fn(&std::path::Path, Kept<'_>)) {
    let (_dir, out) = built();
    witness(&out, None);
    if let Some(url) = super::tables_pg::database() {
        let schema = super::tables_pg::Schema::new(&url, schema);
        witness(&out, Some(&schema));
    }
}

fn left(s: &Server) -> String {
    super::operators::shows(s, "/shelf/tea", "a")
}

#[test]
fn a_store_starts_with_them() {
    on_each("firstrows", |out, kept| {
        let s = started(out, kept, TEA).asserted("started");
        assert_eq!(left(&s), "3");
    });
}

/// **Once in a database's life**: what was written since is not undone by a
/// host that starts again, nor by a file that has changed.
#[test]
fn a_host_that_starts_again_puts_none_back() {
    let (_dir, out) = built();
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "firstonce");
    let s = started(&out, Some(&schema), TEA).asserted("started");
    let of = [serde_json::json!("tea"), serde_json::json!(1)];
    let ran = s.command_answer("shelf.stock", "a", &of, Some("i-1"));
    assert!(ran.is_ok_and(|answered| answered.committed));
    drop(s);
    for first in [TEA, &TEA.replace("3", "9")] {
        let s = started(&out, Some(&schema), first).asserted("started again");
        assert_eq!(left(&s), "1");
    }
}

/// **One that is refused stops the start, and none goes in.**
#[test]
fn one_that_is_refused_refuses_them_all() {
    on_each("firstrefused", |out, kept| {
        let row = |into: &str, row: &str| format!(r#"{{"into": "{into}", "row": {row}}}"#);
        let tea = row("Stock", r#"{"item": "tea", "left": 3}"#);
        for (second, says) in [
            (row("Till", r#"{"item": "tea"}"#), "no table `Till`"),
            (
                row("Stock", r#"{"item": "tea", "left": 4}"#),
                "a row by one's key already",
            ),
            (row("Stock", r#"{"item": "cup"}"#), ""),
        ] {
            let Err(why) = started(out, kept, &format!("[{tea}, {second}]")) else {
                panic!("{second} went in");
            };
            assert!(why.starts_with("PW_TABLES_FIRST_ROWS: "), "{why}");
            assert!(why.contains(says), "{why}");
            assert!(!why.contains("tea"), "it holds no row: {why}");
        }
        // Nothing went in, so these are the first.
        let s = started(out, kept, TEA).asserted("started");
        assert_eq!(left(&s), "3");
    });
}

#[test]
fn a_file_that_says_nothing_or_too_much_is_refused() {
    for text in [
        "[]",
        "{}",
        r#"[{"into": "Stock"}]"#,
        r#"[{"into": "Stock", "row": {}, "when": 1}]"#,
    ] {
        assert!(FirstRows::read(text).is_err(), "{text}");
    }
    let missing = FirstRows::at(std::path::Path::new("/nowhere/first.json"));
    assert!(missing.is_err_and(|why| why.contains("/nowhere/first.json")));
}

/// **A program with no tables has no first rows**: a file that names some is a
/// deployment's mistake, said at the start.
#[test]
fn a_program_with_no_tables_refuses_them() {
    let page = "module plain\npublic page Plain {\n    route     \"/\"\n    placement origin\n    view { <title>Plain</title><main><p>Plain</p></main> }\n}\n";
    let (_dir, out) = super::tables::built(&[], &[("plain.pw", page)]);
    let said = layer(&out, None, Some(&read(TEA)));
    assert!(said.is_err_and(|why| why.contains("declares no tables")));
    let schema = super::tables_pg::database()
        .map(|url| super::tables_pg::Schema::new(&url, "firstnone").database());
    if schema.is_some() {
        let said = layer(&out, schema.as_ref(), Some(&read(TEA)));
        assert!(said.is_err_and(|why| why.contains("declares no tables")));
    }
}
