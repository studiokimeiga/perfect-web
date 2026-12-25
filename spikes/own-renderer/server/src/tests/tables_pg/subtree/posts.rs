//! A reply is itself a post. Its author can delete the branch from
//! there, including another author's replies, but never its siblings.
use super::*;
use serde_json::Value;

const INSERT: &str = "pw:tables/roots#insert";
const GET: &str = "pw:tables/roots#get";

fn posts() -> (tempfile::TempDir, std::path::PathBuf) {
    tables::built(
        &[],
        &[
            (
                "Roots.pw",
                r#"module Roots
import capability.{ UserId }
type Post = Post { author: UserId, id: Int, parent: Option<UserId>, post: Option<Int> }
public table Roots
    row Post
    key author, id
    owned by author
    bounded 6
    dependents Roots
    lifetime parent, post in Roots
    sequence shared
"#,
            ),
            (
                "PostData.pw",
                r#"module PostData
import Roots
source PostData
    holds Roots
    transactions serializable
    reads strong
    changes none
    sets one_call
"#,
            ),
            (
                "app.pw",
                r#"module posts.app
import Roots
import capability.{ id_of }
import context.{ current_user }
event Deleted(post: Int)

predicate SignedIn
    says "Sign in first."

predicate Owns(id: Int)
    says "Only its author can remove a post."
{
    match Roots.get(id_of(current_user()), id) {
        Some(_) => true,
        None => false,
    }
}

command Remove(id: Int) -> Int
    requires SignedIn, Owns(id)
    transaction serializable
    emits Deleted(id)
{
    let removed = Roots.delete_subtree(current_user(), id)
    id
}
"#,
            ),
        ],
    )
}

fn post(author: &str, id: i64, parent: Option<(&str, i64)>) -> Value {
    json!({"author":author,"id":id,"parent":parent.map(|p|p.0),"post":parent.map(|p|p.1)})
}

fn tree() -> [(&'static str, Value); 6] {
    // Child-first writes. The table is at its full bound before deletion.
    [
        (INSERT, post("lin", -4, Some(("ada", -3)))),
        (INSERT, post("ada", -3, Some(("grace", -2)))),
        (INSERT, post("grace", -2, Some(("ada", -1)))),
        (INSERT, post("lin", -5, Some(("ada", -1)))),
        (INSERT, post("ada", -1, None)),
        (INSERT, post("grace", -6, None)),
    ]
}

fn invalid_trees() -> Vec<Vec<(&'static str, Value)>> {
    let root = (INSERT, post("ada", -1, None));
    let mut author_only = post("grace", -2, None);
    author_only["parent"] = json!("ada");
    let mut id_only = post("grace", -2, None);
    id_only["post"] = json!(-1);
    vec![
        vec![root.clone(), (INSERT, author_only)],
        vec![root.clone(), (INSERT, id_only)],
        vec![root, (INSERT, post("grace", -2, Some(("lin", -1))))],
        vec![(INSERT, post("ada", -1, Some(("ada", -1))))],
        vec![
            (INSERT, post("ada", -1, Some(("grace", -2)))),
            (INSERT, post("grace", -2, Some(("ada", -1)))),
        ],
    ]
}

fn verify(mut read: impl FnMut(&[Value]) -> Value, deleted: &[i64]) {
    for (_, row) in tree() {
        let id = row["id"].as_i64().ok_or("fixture").asserted("post id");
        let got = read(&[row["author"].clone(), json!(id)]);
        if deleted.contains(&id) {
            assert!(got.is_null(), "post {id} survived");
        } else {
            assert_eq!(got, row);
        }
    }
}

#[test]
fn memory_subtree_deletes_a_nested_reply_across_authors() {
    let (_dir, build) = posts();
    let mut host = MemoryHost::open(&build, &approve(&build), GRANTS).asserted("posts");
    for rows in invalid_trees() {
        assert!(host.tables().seed_once(&rows).is_err(), "{rows:?}");
    }
    assert_eq!(host.tables().seed_once(&tree()), Ok(true));
    host.server
        .identity
        .signed_in_for_test("owner", "grace", "Grace");
    host.server
        .identity
        .signed_in_for_test("other", "ada", "Ada");
    assert!(host.invoke("other", -2, |_| {}).is_err());
    verify(|args| host.tables().read(GET, args).asserted("before"), &[]);
    assert_eq!(host.invoke("owner", -2, |_| {}), Ok(-2));
    verify(
        |args| host.tables().read(GET, args).asserted("after"),
        &[-2, -3, -4],
    );
    assert_eq!(host.invoke("other", -1, |_| {}), Ok(-1));
    verify(
        |args| host.tables().read(GET, args).asserted("after root"),
        &[-1, -2, -3, -4, -5],
    );
    let mut bad = host.tables().begin().asserted("out-of-order insert");
    let earlier = bad.allocate_id().asserted("earlier");
    let later = bad.allocate_id().asserted("later");
    assert!(
        bad.write(INSERT, &[post("lin", earlier, Some(("ada", later)))])
            .is_err()
    );
    assert!(bad.commit().is_err());

    // Reserve parent first but write the new child before its parent.
    let mut tx = host.tables().begin().asserted("new replies");
    let parent = tx.allocate_id().asserted("parent");
    let child = tx.allocate_id().asserted("child");
    tx.write(INSERT, &[post("lin", child, Some(("ada", parent)))])
        .asserted("child first");
    tx.write(INSERT, &[post("ada", parent, Some(("grace", -6)))])
        .asserted("reply to seed");
    tx.commit().asserted("new branch");
    let key = [json!("lin"), json!(child)];
    assert_eq!(
        host.tables().read(GET, &key).asserted("new reply"),
        post("lin", child, Some(("ada", parent)))
    );
    assert_eq!(host.invoke("other", parent, |_| {}), Ok(parent));
    assert!(host.tables().read(GET, &key).asserted("removed").is_null());
    verify(
        |args| host.tables().read(GET, args).asserted("seed remains"),
        &[-1, -2, -3, -4, -5],
    );
}

#[test]
fn postgres_subtree_deletes_a_nested_reply_across_authors() {
    let Some(url) = database() else { return };
    let (_dir, build) = posts();
    let schema = Schema::new(&url, "posts");
    let open = || SubtreeHost::open(&build, &approve(&build), &schema.database()).asserted("posts");
    let host = open();
    let peer = open();
    for rows in invalid_trees() {
        assert!(host.tables.seed_once(&rows).is_err(), "{rows:?}");
    }
    assert_eq!(host.tables.seed_once(&tree()), Ok(true));
    assert_eq!(schema.texts("SELECT confmatchtype::text FROM pg_constraint WHERE conrelid = '\"Roots\"'::regclass AND contype='f'"), ["f"]);
    assert_eq!(schema.texts("SELECT count(*)::text FROM pg_indexes WHERE schemaname=current_schema() AND tablename='Roots' AND indexname='Roots__lifetime__children'"), ["1"]);
    let invoke = |session: &str, user: &str, press: &str, id| {
        host.server.identity.signed_in_for_test(session, user, user);
        let actor = host
            .server
            .identity
            .principals()
            .command_actor(session)
            .asserted("current user");
        host.invoke(&topology_for(GRANTS), &actor, press, id)
    };
    assert!(invoke("other", "ada", "wrong", -2).is_err());
    let read = |args: &[Value]| peer.tables.read(GET, args).asserted("peer");
    verify(read, &[]);
    assert_eq!(invoke("owner", "grace", "reply", -2), Ok(-2));
    verify(read, &[-2, -3, -4]);
    assert_eq!(invoke("root", "ada", "root", -1), Ok(-1));
    verify(read, &[-1, -2, -3, -4, -5]);
    assert_eq!(schema.count("pw_outbox"), "2");
    let mut bad = host.tables.begin().asserted("out-of-order insert");
    let earlier = bad.allocate_id().asserted("earlier");
    let later = bad.allocate_id().asserted("later");
    assert!(
        bad.write(INSERT, &[post("lin", earlier, Some(("ada", later)))])
            .is_err()
    );
    assert!(bad.commit().is_err());

    // Reserve parent first but write the new child before its parent.
    let mut tx = host.tables.begin().asserted("new replies");
    let parent = tx.allocate_id().asserted("parent");
    let child = tx.allocate_id().asserted("child");
    tx.write(INSERT, &[post("lin", child, Some(("ada", parent)))])
        .asserted("child first");
    tx.write(INSERT, &[post("ada", parent, Some(("grace", -6)))])
        .asserted("reply to seed");
    tx.commit().asserted("new branch");
    let key = [json!("lin"), json!(child)];
    assert_eq!(read(&key), post("lin", child, Some(("ada", parent))));
    assert_eq!(invoke("new", "ada", "new", parent), Ok(parent));
    assert!(read(&key).is_null());
    verify(read, &[-1, -2, -3, -4, -5]);
}

#[test]
fn postgres_subtree_rechecks_parent_links_after_deferred_seed_hooks() {
    let Some(url) = database() else { return };
    let (_dir, build) = posts();
    let schema = Schema::new(&url, "post_links");
    let host = SubtreeHost::open(&build, &approve(&build), &schema.database()).asserted("posts");
    for (change, reason) in [
        (
            "SET parent=author, post=id WHERE id=-1",
            "Roots__lifetime__order",
        ),
        (
            "SET parent=NULL, post=NULL WHERE id=-3",
            "actual lifetime link differs",
        ),
        (
            "SET parent=convert_to('ada', 'utf8'), post=-1 WHERE id=-3",
            "actual lifetime link differs",
        ),
    ] {
        schema
            .sql(&format!(
                r#"CREATE FUNCTION change_parent() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN UPDATE {}."Roots" {change}; RETURN NEW; END $$;
            CREATE CONSTRAINT TRIGGER reparent AFTER UPDATE ON pw_initial_rows
            DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION change_parent()"#,
                schema.name
            ))
            .asserted("deferred parent change");
        let result = host.tables.seed_once(&tree());
        assert!(
            matches!(&result, Err(e) if format!("{e:?}").contains(reason)),
            "{change}: {result:?}"
        );
        assert_eq!(schema.count(r#""Roots""#), "0");
        assert_eq!(
            schema.texts("SELECT completed::text FROM pw_initial_rows"),
            ["false"]
        );
        schema
            .sql("DROP TRIGGER reparent ON pw_initial_rows; DROP FUNCTION change_parent()")
            .asserted("unmodified seed");
    }
    assert_eq!(host.tables.seed_once(&tree()), Ok(true));
    verify(|args| host.tables.read(GET, args).asserted("post"), &[]);
}
