// ADR-0441, first compiled fixture. Only this test driver binds the three
// tables together. The production host cannot issue a cross-owner delete.
// Both adapters use their own command for predicate reads, discovery, writes
// and publication. No application component receives a child's handle.
use pw_host::tables::cascade::{Bounds, deletion_order};
use serde_json::Value;

const ADA: &str = "ada";
const GRACE: &str = "grace";
const POSTS: &str = "pw:tables/posts";
const REPLIES: &str = "pw:tables/replies";
const PHOTOS: &str = "pw:tables/photos";

fn program() -> Program {
    built_from(&[
        (
            "PostImage.pw",
            r#"module PostImage
upload PostImage
    route "/uploads/post-image"
    serves "/images"
    max_bytes 5_000_000
    types png, jpeg
    max_width 4096
    max_height 4096
"#,
        ),
        (
            "Posts.pw",
            r#"module Posts
import capability.{ UserId }
type Post = Post { author: UserId, id: Int }
public table Posts
    row Post
    key author, id
    unique by_id on id
    bounded 4
    owned by author
"#,
        ),
        // Only replies have a parent. Link and image keys are the corresponding
        // post's complete key, never just its numeric ID.
        (
            "Replies.pw",
            r#"module Replies
import capability.{ UserId }
type Reply = Reply { author: UserId, id: Int, parent: UserId, post: Int }
public table Replies
    row Reply
    key author, id
    index by_parent on parent, post
    bounded 3
    owned by author
"#,
        ),
        (
            "Photos.pw",
            r#"module Photos
import capability.{ UserId }
import PostImage
type Photo = Photo { author: UserId, id: Int, image: Option<PostImage.Ref> }
public table Photos
    row Photo
    key author, id
    bounded 4
    owned by author
    asset image from PostImage
"#,
        ),
        (
            "FeedData.pw",
            r#"module FeedData
import Posts
import Replies
import Photos
import PostImage
source FeedData
    holds Posts, Replies, Photos, PostImage
    transactions serializable
    reads strong
    changes none
    sets one_call
"#,
        ),
        (
            "app.pw",
            r#"module owned.app
import Posts
import context.{ current_user }
import capability.{ id_of }

predicate SignedIn
    says "Sign in first."

predicate OwnsPost(id: Int)
    says "Only its author can delete a post."
{
    match Posts.get(id_of(current_user()), id) {
        Some(_) => true,
        None => false,
    }
}

command Remove(id: Int) -> Int
    requires SignedIn, OwnsPost(id)
    transaction serializable
{
    let removed = Posts.delete(current_user(), id)
    id
}
"#,
        ),
    ])
}

fn seed(tx: &mut Tx, image: &Reference) {
    for (author, id) in [(ADA, 1), (GRACE, 2), (ADA, 3), (ADA, 4)] {
        tx.write(
            "pw:tables/posts#insert",
            &[json!({"author": author, "id": id})],
        )
        .assert_ok("insert post");
    }
    for (author, id, parent, post) in [(GRACE, 2, ADA, 1), (ADA, 3, GRACE, 2), (ADA, 4, ADA, 1)] {
        tx.write(
            "pw:tables/replies#insert",
            &[json!({"author": author, "id": id, "parent": parent, "post": post})],
        )
        .assert_ok("insert parent link");
    }
    for id in [1, 3] {
        tx.write(
            "pw:tables/photos#insert",
            &[json!({"author": ADA, "id": id, "image": image})],
        )
        .assert_ok("insert shared image");
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key(&'static str, String, i64);

impl Key {
    fn args(&self) -> [Value; 2] {
        [json!(self.1), json!(self.2)]
    }
}

// All keys belong to FeedData. A missing post for a link is a corrupt
// fixture, never permission to proceed with a partial set of descendants.
fn children(tx: &Tx, key: &Key) -> Result<Vec<Key>, String> {
    let mut out = vec![];
    if key.0 != POSTS {
        return Ok(out);
    }
    let read = |name: &str| tx.read(name, &key.args()).map_err(|e| format!("{e:?}"));
    if read("pw:tables/posts#get")?.is_null() {
        return Err("missing post".into());
    }
    for table in [REPLIES, PHOTOS] {
        if !read(&format!("{table}#get"))?.is_null() {
            out.push(Key(table, key.1.clone(), key.2));
        }
    }
    let replies = read("pw:tables/replies#by-parent")?;
    for row in replies.as_array().ok_or("missing reply list")? {
        if row["parent"] != key.1 || row["post"] != key.2 {
            return Err("wrong parent".into());
        }
        out.push(Key(
            POSTS,
            row["author"].as_str().ok_or("author")?.into(),
            row["id"].as_i64().ok_or("id")?,
        ));
    }
    Ok(out)
}

fn remove(p: &Program, tx: &Tx, user: &str, id: i64) -> Result<Vec<Val>, String> {
    authorized(
        p,
        "Remove",
        user,
        tx,
        &pw_host::Limits::unbounded(),
        &[Val::S64(id)],
        true,
        &AtomicUsize::new(0),
    )
}

// This fixture has one explicit signed-in check at deployment, followed
// by the compiled ownership predicate. No child lookup precedes either.
fn discover(
    p: &Program,
    tx: &Tx,
    caller: Caller,
    signed_in: bool,
    id: i64,
) -> Result<Vec<Key>, String> {
    let Caller::User(author) = &caller else {
        return Err("not an ordinary caller".into());
    };
    let command = p.component("Remove");
    let prepared = pw_host::engine::Prepared::compile(&command.bytes)?;
    let mut checked = false;
    prepared
        .authorize_with_tables_as(
            &command.contract,
            &command.granted(),
            &pw_host::Limits::unbounded(),
            &p.platform(author),
            tx,
            &p.predicates(),
            &caller,
            &command.export(),
            &[Val::S64(id)],
            |name, args| {
                assert_eq!(name, "SignedIn");
                assert!(args.is_empty());
                checked = true;
                Ok(signed_in)
            },
        )
        .map_err(|e| e.to_string())?;
    assert!(checked, "the deployment must authenticate the caller");
    // At most four posts, three reply links and four photos. No production
    // capacity decision follows from the limits of this one fixture.
    let bounds = Bounds {
        rows: 11,
        depth: 4,
        children: 5,
    };
    deletion_order(Key(POSTS, author.clone(), id), bounds, |key| {
        children(tx, key)
    })
}

// Expected committed rows written out independently of the traversal.
fn check_rows(db: &Db, image: &Reference, deleted: bool) {
    let all = |table: &str| {
        let rows = db
            .read(&format!("{table}#all"), &[])
            .assert_ok("read the committed table");
        let mut rows = rows.as_array().assert_ok("list of rows").clone();
        rows.sort_by_key(|v| v["id"].as_i64().assert_ok("integer ID"));
        rows
    };
    let mut posts = vec![json!({"author": ADA, "id": 1})];
    let mut links = vec![];
    let mut photos = vec![json!({"author": ADA, "id": 1, "image": image})];
    if !deleted {
        posts.extend([
            json!({"author": GRACE, "id": 2}),
            json!({"author": ADA, "id": 3}),
        ]);
        links.extend([
            json!({"author": GRACE, "id": 2, "parent": ADA, "post": 1}),
            json!({"author": ADA, "id": 3, "parent": GRACE, "post": 2}),
        ]);
        photos.push(json!({"author": ADA, "id": 3, "image": image}));
    }
    posts.push(json!({"author": ADA, "id": 4}));
    links.push(json!({"author": ADA, "id": 4, "parent": ADA, "post": 1}));
    assert_eq!(all(POSTS), posts);
    assert_eq!(all(REPLIES), links);
    assert_eq!(all(PHOTOS), photos);
}

fn exercise(p: &Program, db: &Db, image: &Reference) {
    check_rows(db, image, false);
    let bound = p
        .manifest
        .clone()
        .with_uploads(&p.uploads)
        .assert_ok("bind uploads");
    let direct = p.component("Remove").imports.iter().map(String::as_str);
    assert_eq!(bound.work(direct.clone()), Work::Tables);
    // Supply the two indirect deletes explicitly until the compiler emits
    // the lifetime plan. Lock selection happens before any row is observed.
    let work = bound.work(direct.chain(["pw:tables/replies#delete", "pw:tables/photos#delete"]));
    assert_eq!(work, Work::Uploads);

    let tx = db.begin_for(work).assert_ok("begin denial checks");
    let denied = |caller, signed_in, id| {
        discover(p, &tx, caller, signed_in, id).assert_err("deny this caller or missing root")
    };
    let foreign = denied(as_user(ADA), true, 2);
    assert!(foreign.contains("`OwnsPost` denied"), "{foreign}");
    assert_eq!(foreign, denied(as_user(ADA), true, 99));
    assert!(denied(as_user(GRACE), false, 2).contains("`SignedIn` denied"));
    for (previous_guest, current) in [(GRACE, ADA), (ADA, GRACE)] {
        let transition = Caller::IdentityTransition {
            previous_guest: previous_guest.into(),
            current: current.into(),
        };
        assert_eq!(denied(transition, true, 2), "not an ordinary caller");
    }
    tx.commit().assert_ok("commit after denials");
    check_rows(db, image, false);

    // Corrupt the staged graph by making p2 point at p3, which already
    // points at p2. Check the actual reverse index, then roll back the probe.
    let mut tx = db.begin_for(work).assert_ok("begin cycle probe");
    tx.write(
        "pw:tables/replies#put",
        &[json!({"author": GRACE, "id": 2, "parent": ADA, "post": 3})],
    )
    .assert_ok("stage a back edge");
    assert_eq!(
        discover(p, &tx, as_user(GRACE), true, 2),
        Err("repeated cascade key".into())
    );
    drop(tx);
    check_rows(db, image, false);

    // A normal delete must never acquire permission to cascade.
    let tx = db
        .begin_for(Work::Tables)
        .assert_ok("begin ordinary delete");
    assert_eq!(remove(p, &tx, GRACE, 2), Ok(vec![Val::S64(2)]));
    assert!(
        tx.read("pw:tables/posts#get", &[json!(GRACE), json!(2)])
            .assert_ok("read root")
            .is_null()
    );
    assert!(
        !tx.read("pw:tables/posts#get", &[json!(ADA), json!(3)])
            .assert_ok("read nested reply")
            .is_null()
    );
    drop(tx);

    // Stop after the first staged delete, then after preparing every
    // change. Each attempt must leave the original committed state intact.
    #[derive(PartialEq)]
    enum End {
        FirstWrite,
        Prepared,
        Publish,
    }
    for end in [End::FirstWrite, End::Prepared, End::Publish] {
        let mut tx = db.begin_for(work).assert_ok("begin cascade");
        let mut keys =
            discover(p, &tx, as_user(GRACE), true, 2).assert_ok("discover the approved subtree");
        assert_eq!(keys.pop(), Some(Key(POSTS, GRACE.into(), 2)));
        assert_eq!(keys.len(), 4);
        for key in &keys {
            let get = format!("{}#get", key.0);
            assert!(
                !tx.read(&get, &key.args())
                    .assert_ok("read before deletion")
                    .is_null()
            );
            tx.write(&format!("{}#delete", key.0), &key.args())
                .assert_ok("stage one child delete");
            assert!(
                tx.read(&get, &key.args())
                    .assert_ok("read after deletion")
                    .is_null()
            );
            if end == End::FirstWrite {
                break;
            }
        }
        if end == End::FirstWrite {
            drop(tx);
        } else {
            // The root still passes through the compiled command and its
            // own handle check. No ordinary delete runs for another caller.
            assert_eq!(remove(p, &tx, GRACE, 2), Ok(vec![Val::S64(2)]));
            let prepared = tx.prepare().assert_ok("prepare subtree removal");
            let plans = prepared.asset_plans().assert_ok("reference plans");
            assert_eq!(plans.len(), 1);
            assert_eq!(&plans[0].generation.descriptor.reference, image);
            assert_eq!(plans[0].generation.references.get("PostImage"), Some(&1));
            assert!(!plans[0].collect);
            if end == End::Publish {
                prepared.publish().assert_ok("publish subtree removal");
            } else {
                drop(prepared);
            }
        }
        check_rows(db, image, end == End::Publish);
    }

    // Probe the *published* count independently of the first plan. Removing
    // the sole survivor must now retire this generation. Never publish that
    // probe or let it schedule cleanup.
    let mut tx = db.begin_for(work).assert_ok("begin last-use probe");
    tx.write("pw:tables/photos#delete", &[json!(ADA), json!(1)])
        .assert_ok("stage removal of the remaining photo");
    let prepared = tx.prepare().assert_ok("prepare last-use probe");
    let plans = prepared.asset_plans().assert_ok("last-use plans");
    assert_eq!(plans.len(), 1);
    assert_eq!(&plans[0].generation.descriptor.reference, image);
    assert!(plans[0].collect);
    drop(prepared);
    check_rows(db, image, true);
}
