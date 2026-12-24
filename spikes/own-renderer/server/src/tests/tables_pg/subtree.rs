//! Trusted deployments only. No HTTP handler accepts the approval.
use super::*;
use crate::tables_pg::subtree::{SubtreeHost, artifacts};
use pw_table_postgres::SubtreeApproval;
use serde_json::json;

const COMMAND: &str = "posts.app.Remove";
const EVENT: &str = "posts.app.Deleted";
const GRANTS: &[&str] = &[
    "database.read<Roots>",
    "database.write<Roots>",
    "database.cascade<Roots>",
];

fn program() -> (tempfile::TempDir, std::path::PathBuf) {
    tables::built(
        &[],
        &[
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
"#,
            ),
            (
                "PostData.pw",
                r#"module PostData
import Roots
import Replies
source PostData
    holds Roots, Replies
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

fn approve(build: &std::path::Path) -> SubtreeApproval {
    artifacts(build)
        .asserted("independent snapshot")
        .approve(COMMAND, EVENT)
}

#[test]
fn subtree_approves_the_executable_bytes_not_just_the_published_build_name() {
    let (_dir, build) = program();
    let approval = approve(&build);
    let load = || artifacts(&build).asserted("deployment").bind(&approval);
    assert!(load().is_ok());
    for file in [
        "components/posts.app.Remove.wasm",
        "components/posts.app.Owns.wasm",
        "tables.json",
        "contracts.json",
        "build-id",
    ] {
        let path = build.join(file);
        let original = std::fs::read(&path).asserted(file);
        let mut changed = original.clone();
        changed.push(b' ');
        std::fs::write(&path, changed).asserted("change bytes");
        assert!(
            matches!(load(), Err(e) if e.contains("unapproved")),
            "{file}"
        );
        std::fs::write(&path, original).asserted("restore");
        assert!(load().is_ok());
    }
}

#[test]
fn subtree_fences_the_server_account_recovers_a_lost_answer_and_emits_once() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let approval = approve(&build);
    let s = Schema::new(&url, "root");
    let proxy = LosingProxy::start(&url);
    let mut via = s.database();
    via.url = proxy.url(&via.url);
    assert_ne!(via.url, s.database().url);
    assert!(crate::tables_pg::TablesPg::for_build(&build, &via).is_err());
    let host = SubtreeHost::open(&build, &approval, &via).asserted("open");
    let peer = SubtreeHost::open(&build, &approval, &s.database()).asserted("second host");
    host.tables
        .seed_once(&[
            ("pw:tables/roots#insert", json!({"author":"ada","id":-1})),
            ("pw:tables/roots#insert", json!({"author":"ada","id":-2})),
            (
                "pw:tables/replies#insert",
                json!({"author":"grace","id":-3,"parent":"ada","post":-1}),
            ),
        ])
        .asserted("tree");
    let topology = topology_for(GRANTS);
    let actor = |h: &SubtreeHost| {
        h.identity
            .principals()
            .command_actor("ada-session")
            .asserted("reader")
    };
    let invoke = |h: &SubtreeHost, a: &identity::CommandActor, key: &str, id| {
        h.invoke(&topology, a, key, id)
    };
    assert!(invoke(&host, &actor(&host), "press", -1).is_err());
    host.identity
        .signed_in_for_test("ada-session", "ada", "Ada");
    peer.identity.signed_in_for_test("other", "grace", "Grace");
    let ada = actor(&host);
    let grace = peer
        .identity
        .principals()
        .command_actor("other")
        .asserted("grace");
    assert!(invoke(&peer, &grace, "press", -1).is_err());
    assert!(invoke(&peer, &ada, "press", -1).is_err());
    assert!(invoke(&host, &ada, "bad key", -1).is_err());
    let mut without_event = topology_for(GRANTS);
    without_event.nodes[0]
        .grants
        .retain(|g| g != "outbox.write");
    assert!(host.invoke(&without_event, &ada, "press", -1).is_err());
    assert!(
        host.invoke(&topology_for(&GRANTS[..2]), &ada, "press", -1)
            .is_err()
    );
    assert!(
        host.invoke(&topology_for(&GRANTS[1..]), &ada, "press", -1)
            .is_err()
    );
    assert_eq!(s.count("pw_interactions"), "0");
    assert_eq!(s.count("pw_outbox"), "0");
    proxy.arm_on_receipt.store(true, Ordering::SeqCst);
    let applied = invoke(&host, &ada, "press", -1);
    assert_eq!(proxy.lost.load(Ordering::SeqCst), 1);
    assert_eq!(applied, Ok(-1));
    assert_eq!(s.count(r#""Roots""#), "1");
    assert_eq!(s.count(r#""Replies""#), "0");
    for reader in [&host.tail, &peer.tail] {
        let heard = reader.heard().asserted("committed event");
        assert!(!heard.missed && !heard.more);
        assert_eq!(heard.commits.len(), 1);
        let (events, invalidations) = &heard.commits[0].1;
        assert!(invalidations.is_empty());
        assert!(
            matches!(events.as_slice(), [(name, values)] if name == EVENT && matches!(values.as_slice(),[Val::S64(-1)]))
        );
        reader.passed(heard.through);
    }
    let again = actor(&peer);
    assert_eq!(invoke(&peer, &again, "press", -1), Ok(-1));
    assert!(peer.invoke(&without_event, &again, "press", -1).is_err());
    assert!(invoke(&peer, &again, "press", -2).is_err());
    assert!(
        peer.invoke(&topology_for(&GRANTS[1..]), &again, "press", -1)
            .is_err()
    );
    proxy.before_forward.store(true, Ordering::SeqCst);
    proxy.arm_on_receipt.store(true, Ordering::SeqCst);
    let unknown = invoke(&host, &ada, "missing", -2);
    assert_eq!(proxy.lost.load(Ordering::SeqCst), 2);
    assert!(
        matches!(unknown, Err(ref e) if e.contains("unknown")),
        "{unknown:?}"
    );
    assert_eq!(s.count(r#""Roots""#), "1");
    for reader in [&host.tail, &peer.tail] {
        assert!(reader.heard().asserted("no duplicate").commits.is_empty());
    }
    peer.identity.signed_out_for_test("ada-session");
    assert!(invoke(&host, &ada, "press", -1).is_err());
    assert!(invoke(&host, &ada, "missing", -2).is_err());
    host.identity
        .signed_in_for_test("ada-session", "ada", "Ada");
    assert!(invoke(&host, &actor(&host), "press", -1).is_err());
    assert_eq!(s.count("pw_interactions"), "1");
    assert_eq!(
        s.texts("SELECT name || '/' || args::text FROM pw_outbox"),
        ["posts.app.Deleted/[-1]"]
    );
}

#[test]
fn subtree_revocation_between_commit_and_delivery_withholds_the_answer() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let approval = approve(&build);
    let schema = Schema::new(&url, "delivery");
    let host = SubtreeHost::open(&build, &approval, &schema.database()).asserted("deployment");
    host.identity.signed_in_for_test("session", "ada", "Ada");
    let actor = host
        .identity
        .principals()
        .command_actor("session")
        .asserted("account");
    host.tables
        .seed_once(&[("pw:tables/roots#insert", json!({"author":"ada","id":-1}))])
        .asserted("root");
    let answer = host.invoke_before_delivery(&topology_for(GRANTS), &actor, "press", -1, || {
        assert_eq!(schema.count(r#""Roots""#), "0");
        host.identity.signed_out_for_test("session");
    });
    assert!(answer.is_err(), "{answer:?}");
    assert_eq!(schema.count("pw_interactions"), "1");
    assert_eq!(schema.count("pw_outbox"), "1");
}
