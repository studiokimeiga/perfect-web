// One compiled, bounded program and one contract for both adapters.
const ROOT: &str = "pw:tables/roots#insert";
const REPLY: &str = "pw:tables/replies#insert";
const COPY: &str = "pw:tables/extensions#insert";

fn tables() -> pw_core::tables::TablesJson {
    built_from_lifetime(&[
        (
            "Roots.pw",
            r#"module Roots
import capability.{ UserId }
type Root = Root { author: UserId, id: Int }
public table Roots
    row Root
    key author, id
    owned by author
    bounded 3
    dependents Replies
    sequence shared
"#,
        ),
        (
            "Replies.pw",
            r#"module Replies
import capability.{ UserId }
type Reply = Reply { author: UserId, id: Int, parent: UserId, post: Int }
public table Replies
    row Reply
    key author, id
    owned by author
    bounded 4
    index by_parent on parent, post
    lifetime parent, post in Roots
    dependents Extensions
"#,
        ),
        (
            "Extensions.pw",
            r#"module Extensions
import capability.{ UserId }
type Extra = Extra { author: UserId, id: Int }
public table Extensions
    row Extra
    key author, id
    owned by author
    bounded 4
    lifetime author, id in Replies
"#,
        ),
        (
            "FeedData.pw",
            r#"module FeedData
import Roots
import Replies
import Extensions
source FeedData
    holds Roots, Replies, Extensions
    transactions serializable
    reads strong
    changes none
    sets one_call
"#,
        ),
    ])
}

fn built_from_lifetime(files: &[(&str, &str)]) -> pw_core::tables::TablesJson {
    let units = units_of(
        files
            .iter()
            .map(|(n, s)| (n.to_string(), s.to_string()))
            .collect(),
    );
    let build = pw_core::build::build(&units).assert_ok("compile lifetime tables");
    assert!(build.refusals().is_empty(), "{:?}", build.refusals());
    build.tables
}

fn row(owner: &str, id: i64) -> serde_json::Value {
    json!({"author":owner,"id":id})
}

fn reply(id: i64, owner: &str, post: i64) -> serde_json::Value {
    json!({"author":"grace","id":id,"parent":owner,"post":post})
}

fn contract(db: &Db) {
    let read = |table: &str, owner: &str, id: i64| {
        db.read(
            &format!("pw:tables/{table}#get"),
            &[json!(owner), json!(id)],
        )
        .assert_ok("read committed key")
    };
    let empty = || assert!(read("roots", "ada", -1).is_null());
    // A duplicate identity across authors, a forged seed and an orphan
    // must all roll back the initial rows and their completion flag.
    for invalid in [row("grace", -1), row("grace", 1), row("grace", 0)] {
        assert!(
            db.seed_once(&[(ROOT, row("ada", -1)), (ROOT, invalid)])
                .is_err()
        );
        empty();
    }
    let strict = db.seed_once(&[(ROOT, row("ada", -1)), (REPLY, reply(-2, "other", -1))]);
    assert!(
        format!("{:?}", strict.assert_err("wrong parent owner"))
            .contains("references a missing Roots")
    );
    empty();
    let seed = [
        (COPY, row("grace", -2)),
        (REPLY, reply(-2, "ada", -1)),
        (ROOT, row("ada", -1)),
    ];
    assert!(db.seed_once(&seed).assert_ok("forward references"));
    assert!(!db.seed_once(&seed).assert_ok("seeded once"));
    assert_eq!(read("extensions", "grace", -2), row("grace", -2));

    let mut tx = db.begin().assert_ok("begin");
    let spent = tx.allocate_id().assert_ok("reserve");
    assert_eq!(spent, 1);
    tx.write(ROOT, &[row("ada", spent)])
        .assert_ok("bind fresh id");
    assert!(tx.write(ROOT, &[row("grace", spent)]).is_err());
    assert!(tx.commit().is_err());
    assert!(read("roots", "ada", spent).is_null());
    for forged in [spent, 0, -3, 999] {
        let mut tx = db.begin().assert_ok("forgery");
        assert!(tx.write(ROOT, &[row("grace", forged)]).is_err());
        assert!(tx.commit().is_err());
    }

    let mut tx = db.begin().assert_ok("insert");
    let id = tx.allocate_id().assert_ok("reserve parent");
    let child = tx.allocate_id().assert_ok("reserve child");
    tx.write(REPLY, &[reply(child, "ada", id)])
        .assert_ok("reply first");
    tx.write(ROOT, &[row("ada", id)]).assert_ok("insert parent");
    tx.commit().assert_ok("publish both");
    assert_eq!(read("replies", "grace", child), reply(child, "ada", id));
    let mut tx = db.begin().assert_ok("wrong extension owner");
    tx.write(COPY, &[row("ada", child)])
        .assert_ok("deferred check");
    assert!(tx.prepare().is_err());
    assert!(read("extensions", "ada", child).is_null());
    let mut tx = db.begin().assert_ok("new extension");
    tx.write(COPY, &[row("grace", child)])
        .assert_ok("inherited identity");
    tx.commit().assert_ok("extension published");

    for (op, args) in [
        ("pw:tables/replies#put", vec![reply(child, "ada", -1)]),
        ("pw:tables/roots#delete", vec![json!("ada"), json!(id)]),
        ("pw:tables/roots#delete-of-author", vec![json!("ada")]),
        (
            "pw:tables/roots#delete-subtree",
            vec![json!("ada"), json!(id)],
        ),
    ] {
        let mut tx = db.begin().assert_ok("no bypass");
        assert!(tx.write(op, &args).is_err(), "{op}");
    }
    assert_eq!(read("replies", "grace", child), reply(child, "ada", id));
    let mut tx = db.begin().assert_ok("fill bound");
    let third = tx.allocate_id().assert_ok("reserve third");
    tx.write(ROOT, &[row("lin", third)]).assert_ok("third root");
    tx.commit().assert_ok("at capacity");
    let mut tx = db.begin().assert_ok("over bound");
    let fourth = tx.allocate_id().assert_ok("reserve fourth");
    if tx.write(ROOT, &[row("lin", fourth)]).is_ok() {
        assert!(tx.commit().is_err());
    }
    assert!(read("roots", "lin", fourth).is_null());
}
