//! Trusted deployments only. No HTTP handler accepts the approval.
use super::*;
use crate::tables_pg::subtree::{SubtreeHost, artifacts};
use pw_resource::{Fetched, Key, Manifest, StopReason};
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
import Replies
import capability.{ id_of, UserId }
import context.{ current_user }
event Deleted(post: Int)

query HasPost(author: UserId, id: Int) -> Bool
    consistency strong
    invalidates_on Deleted(_)
{
    match Roots.get(author, id) {
        Some(_) => true,
        None => false,
    }
}

query HasReply(author: UserId, id: Int) -> Bool
    consistency strong
    invalidates_on Deleted(_)
{
    match Replies.get(author, id) {
        Some(_) => true,
        None => false,
    }
}

materialize ReplySummary(author: UserId, id: Int) -> Bool {
    placement origin
    partition private
    regenerate on_invalidation
    stampede single_flight
    fallback last_known_good

    let present = query HasReply(author, id)
    present
}

materialize ReplyBadge(author: UserId, id: Int) -> Bool {
    placement origin
    partition private
    regenerate on_invalidation
    stampede single_flight
    fallback last_known_good

    let present = query ReplySummary(author, id)
    present
}

query Unrelated(id: Int) -> Bool
    consistency strong
{
    id == 1
}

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
    let files = artifacts(&build).asserted("reviewed graph");
    let graph = pw_materialize::Graph::from_json(&files.graph).asserted("materializer graph");
    let deployment = files.bind(&approval).asserted("reviewed plan");
    assert!(deployment.invalidations(Some("other.Deleted")).is_empty());
    let affected = deployment.invalidations(Some(EVENT));
    assert_eq!(
        affected,
        [
            "posts.app.HasPost",
            "posts.app.HasReply",
            "posts.app.ReplyBadge",
            "posts.app.ReplySummary"
        ]
    );
    for path in affected {
        assert!(
            graph.reaches(path, EVENT, &["-1".into()], &["grace".into(), "-3".into()]),
            "{path}"
        );
    }
    assert!(!graph.reaches("posts.app.Unrelated", EVENT, &["-1".into()], &["1".into()]));
    for file in [
        "components/posts.app.Remove.wasm",
        "components/posts.app.Owns.wasm",
        "tables.json",
        "contracts.json",
        "graph.json",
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

// Keep each partition in the server's resource cache. Load presence
// from the real tables so a missed invalidation returns the old answer.
fn check_cache(host: &SubtreeHost, present: bool, cached: bool, unrelated_cached: bool) {
    for (resource, table, author, id, partition) in [
        ("posts.app.HasPost", "roots", "ada", -1, "public"),
        ("posts.app.HasReply", "replies", "grace", -3, "alice"),
        ("posts.app.HasReply", "replies", "grace", -3, "bob"),
    ] {
        let manifest = Manifest::new(resource);
        let manifest = if partition == "public" {
            manifest
        } else {
            manifest.private()
        };
        let key = Key::new(resource, &format!("{partition}/{author}/{id}"));
        let answer = host.server.queries.fetch(&manifest, &key, |_| {
            let row = host
                .tables
                .read(
                    &format!("pw:tables/{table}#get"),
                    &[json!(author), json!(id)],
                )
                .map_err(|e| format!("{e:?}"))?;
            Ok(Arc::new(Val::Bool(!row.is_null())))
        });
        assert_eq!(matches!(answer, Fetched::FromCache(_)), cached, "{key:?}");
        assert!(
            matches!(answer, Fetched::FromCache(v) | Fetched::Fresh(v) if matches!(&*v, Val::Bool(b) if *b == present)),
            "{key:?}"
        );
    }
    let other = "posts.app.Unrelated";
    let answer = host
        .server
        .queries
        .fetch(&Manifest::new(other), &Key::new(other, "1"), |_| {
            Ok(Arc::new(Val::Bool(true)))
        });
    assert!(matches!(answer, Fetched::Fresh(_) | Fetched::FromCache(_)));
    assert_eq!(matches!(answer, Fetched::FromCache(_)), unrelated_cached);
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
    for reader in [&host, &peer] {
        check_cache(reader, true, false, false);
        fragments(&reader.server, true);
    }
    let topology = topology_for(GRANTS);
    let actor = |h: &SubtreeHost| {
        h.server
            .identity
            .principals()
            .command_actor("ada-session")
            .asserted("reader")
    };
    let invoke = |h: &SubtreeHost, a: &identity::CommandActor, key: &str, id| {
        h.invoke(&topology, a, key, id)
    };
    assert!(invoke(&host, &actor(&host), "press", -1).is_err());
    host.server
        .identity
        .signed_in_for_test("ada-session", "ada", "Ada");
    peer.server
        .identity
        .signed_in_for_test("other", "grace", "Grace");
    let ada = actor(&host);
    let grace = peer
        .server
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
    for reader in [&host, &peer] {
        assert!(reader.hear().asserted("no publication").commits.is_empty());
        check_cache(reader, true, true, true);
    }
    proxy.arm_on_receipt.store(true, Ordering::SeqCst);
    let applied = invoke(&host, &ada, "press", -1);
    assert_eq!(proxy.lost.load(Ordering::SeqCst), 1);
    assert_eq!(applied, Ok(-1));
    assert_eq!(s.count(r#""Roots""#), "1");
    assert_eq!(s.count(r#""Replies""#), "0");
    for reader in [&host, &peer] {
        check_cache(reader, true, true, true);
        let heard = reader.hear().asserted("committed event");
        assert!(!heard.missed && !heard.more);
        assert_eq!(heard.commits.len(), 1);
        let (events, invalidations) = &heard.commits[0].1;
        assert!(invalidations.is_empty());
        assert!(
            matches!(events.as_slice(), [(name, values)] if name == EVENT && matches!(values.as_slice(),[Val::S64(-1)]))
        );
        check_cache(reader, false, false, true);
        refreshed(&reader.server);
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
    for reader in [&host, &peer] {
        assert!(reader.hear().asserted("no duplicate").commits.is_empty());
        check_cache(reader, false, true, true);
    }
    peer.server
        .identity
        .try_signed_out_for_test("ada-session")
        .asserted("peer can revoke the session after replay");
    assert!(invoke(&host, &ada, "press", -1).is_err());
    assert!(invoke(&host, &ada, "missing", -2).is_err());
    host.server
        .identity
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
    host.server
        .identity
        .signed_in_for_test("session", "ada", "Ada");
    let actor = host
        .server
        .identity
        .principals()
        .command_actor("session")
        .asserted("account");
    host.tables
        .seed_once(&[("pw:tables/roots#insert", json!({"author":"ada","id":-1}))])
        .asserted("root");
    let answer = host.invoke_before_delivery(&topology_for(GRANTS), &actor, "press", -1, || {
        assert_eq!(schema.count(r#""Roots""#), "0");
        host.server
            .identity
            .try_signed_out_for_test("session")
            .asserted("commit releases the session lock before delivery");
    });
    assert!(answer.is_err(), "{answer:?}");
    assert_eq!(schema.count("pw_interactions"), "1");
    assert_eq!(schema.count("pw_outbox"), "1");
}

#[test]
fn subtree_rechecks_reader_coverage_even_when_the_operator_approved_the_files() {
    let (_dir, build) = program();
    let bind = || {
        let files = artifacts(&build).asserted("snapshot");
        let approval = files.approve(COMMAND, EVENT);
        files.bind(&approval)
    };
    assert!(bind().is_ok());
    let change = |file: &str, edit: fn(&mut serde_json::Value), reason: &str| {
        let path = build.join(file);
        let original = std::fs::read(&path).asserted(file);
        let mut data = serde_json::from_slice(&original).asserted("parsed");
        edit(&mut data);
        std::fs::write(&path, data.to_string()).asserted("change");
        assert!(matches!(bind(), Err(e) if e.contains(reason)), "{reason}");
        std::fs::write(&path, original).asserted("restore");
    };
    change(
        "graph.json",
        |g| {
            for edge in g["edges"].as_array_mut().into_iter().flatten() {
                if edge["from"] == "posts.app.HasReply" {
                    edge["key"] = json!(["id"]);
                }
            }
        },
        "broad invalidation for posts.app.HasReply",
    );
    change(
        "contracts.json",
        |contracts| {
            for c in contracts.as_array_mut().into_iter().flatten() {
                if c["component_id"] == "posts.app.HasReply" {
                    c["imports"] = json!([]);
                }
            }
        },
        "unlisted cascade import in posts.app.HasReply",
    );
    change(
        "graph.json",
        |g| {
            if let Some(edges) = g["edges"].as_array_mut() {
                edges.retain(|edge| edge["from"] != "posts.app.ReplyBadge");
            }
        },
        "broad invalidation for posts.app.ReplyBadge",
    );
    change(
        "tables.json",
        |p| {
            assert_eq!(
                p["commands"][0]["readers"],
                json!([
                    "posts.app.HasPost",
                    "posts.app.HasReply",
                    "posts.app.ReplyBadge",
                    "posts.app.ReplySummary"
                ])
            );
            p["commands"][0]["readers"] = json!(["posts.app.HasPost"]);
        },
        "incomplete cascade reader list",
    );
    assert!(bind().is_ok());
}

#[test]
fn subtree_a_peer_checks_the_full_write_set_before_its_first_command() {
    let (_dir, build) = program();
    let mut files = artifacts(&build).asserted("snapshot");
    let mut plan: serde_json::Value = serde_json::from_str(&files.tables).asserted("plan");
    plan["commands"][0]["writes"] = json!(["Roots"]);
    plan["commands"][0]["rows"] = json!(3);
    plan["commands"][0]["readers"] = json!(["posts.app.HasPost"]);
    files.tables = plan.to_string();
    let approval = files.approve(COMMAND, EVENT);
    assert!(
        matches!(files.bind(&approval), Err(e) if e.contains("incorrect cascade write set or bound"))
    );
}

#[test]
fn subtree_reading_an_event_does_not_subscribe_a_fragment_to_it() {
    let (_dir, build) = program();
    let mut files = artifacts(&build).asserted("snapshot");
    let mut graph = pw_materialize::Graph::from_json(&files.graph).asserted("graph");
    let badge = "posts.app.ReplyBadge";
    let reached = |g: &pw_materialize::Graph| {
        g.reaches(badge, EVENT, &["-1".into()], &["grace".into(), "-3".into()])
    };
    assert!(reached(&graph));
    for edge in &mut graph.edges {
        if edge.from == badge && edge.kind == pw_materialize::EdgeKind::Reads {
            edge.to = EVENT.into();
        }
    }
    assert!(!reached(&graph));
    files.graph = serde_json::to_string(&graph).asserted("altered graph");
    let approval = files.approve(COMMAND, EVENT);
    assert!(
        matches!(files.bind(&approval), Err(e) if e.contains("broad invalidation for posts.app.ReplyBadge"))
    );
}

#[test]
fn subtree_cancels_a_stale_fetch_even_when_the_event_was_trimmed() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let approval = approve(&build);
    let schema = Schema::new(&url, "trimmed");
    let writer = SubtreeHost::open(&build, &approval, &schema.database()).asserted("deployment");
    let peer = SubtreeHost::open(&build, &approval, &schema.database()).asserted("second host");
    writer.server.identity.signed_in_for_test("s", "ada", "Ada");
    let actor = writer
        .server
        .identity
        .principals()
        .command_actor("s")
        .asserted("author");
    writer
        .tables
        .seed_once(&[
            ("pw:tables/roots#insert", json!({"author":"ada","id":-1})),
            (
                "pw:tables/replies#insert",
                json!({"author":"grace","id":-3,"parent":"ada","post":-1}),
            ),
        ])
        .asserted("root");
    fragments(&peer.server, true);
    let query = "posts.app.HasPost";
    let key = Key::new(query, "ada/-1");
    let manifest = Manifest::new(query).last_known_good();
    let answer = peer.server.queries.fetch(&manifest, &key, |_| {
        let row = peer
            .tables
            .read("pw:tables/roots#get", &[json!("ada"), json!(-1)])
            .asserted("pre-commit read");
        assert!(!row.is_null());
        assert_eq!(
            writer.invoke(&topology_for(GRANTS), &actor, "delete", -1),
            Ok(-1)
        );
        writer
            .tail()
            .trim_older_than("0 seconds")
            .asserted("trim before delivery");
        let m = &peer.server.materializer;
        let summary = Server::kept_key(SUMMARY, &reply_args());
        let old = m
            .entry(&summary)
            .ok_or("no summary")
            .asserted("pre-delete fragment");
        m.invalidate(&summary, 0);
        let late = m.regenerate(&summary, None, || {
            let heard = peer.hear().asserted("detect gap");
            assert!(heard.missed && heard.commits.is_empty());
            Ok(old.body)
        });
        assert_ne!(late, pw_materialize::Regenerated::Fresh);
        Ok(Arc::new(Val::Bool(true)))
    });
    assert!(matches!(
        answer,
        Fetched::Cancelled(StopReason::Invalidated)
    ));
    fragments(&peer.server, false);
    assert!(!peer.hear().asserted("cursor advanced").missed);
    assert!(matches!(
        peer.server
            .queries
            .fetch(&manifest, &key, |_| Err("offline".into())),
        Fetched::Failed(_)
    ));
}

use crate::tables::subtree::MemoryHost;

const SUMMARY: &str = "posts.app.ReplySummary";
const BADGE: &str = "posts.app.ReplyBadge";

fn memory_tree() -> (tempfile::TempDir, MemoryHost) {
    let (_dir, build) = program();
    let approval = approve(&build);
    assert!(Server::from_build(build.clone(), build.clone()).is_err());
    let grants = [GRANTS, &["database.read<Replies>"]].concat();
    let host = MemoryHost::open(&build, &approval, &grants).asserted("trusted memory host");
    host.tables()
        .seed_once(&[
            ("pw:tables/roots#insert", json!({"author":"ada","id":-1})),
            ("pw:tables/roots#insert", json!({"author":"ada","id":-2})),
            (
                "pw:tables/replies#insert",
                json!({"author":"grace","id":-3,"parent":"ada","post":-1}),
            ),
        ])
        .asserted("seed");
    (_dir, host)
}

fn reply_args() -> [Val; 2] {
    [Val::String("grace".into()), Val::S64(-3)]
}

fn fragments(s: &Server, present: bool) {
    for path in [BADGE, SUMMARY] {
        assert_eq!(
            s.materialized(path, &reply_args())
                .asserted("compiled fragment"),
            Val::Bool(present)
        );
    }
}

fn refreshed(server: &Server) {
    let args = reply_args();
    // Check the actual kept values before a read could repair either.
    let changed = server.made.lock().asserted("changed entries");
    assert_eq!(
        changed.as_slice(),
        [
            (SUMMARY.to_owned(), args.to_vec()),
            (BADGE.to_owned(), args.to_vec())
        ]
    );
    let reads = server.data.statements();
    fragments(server, false);
    assert_eq!(server.data.statements(), reads);
}

#[test]
fn memory_subtree_refreshes_both_compiled_fragments_before_delivery() {
    let (_dir, mut host) = memory_tree();
    fragments(&host.server, true);
    assert!(host.invoke("visitor", -1, |_| {}).is_err());
    host.server
        .identity
        .signed_in_for_test("other", "grace", "Grace");
    assert!(host.invoke("other", -1, |_| {}).is_err());
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    assert_eq!(host.server.materializer.retained_events(), 0);
    assert!(
        host.server
            .made
            .lock()
            .asserted("changed entries")
            .is_empty()
    );
    let result = host.invoke("owner", -1, |server| {
        refreshed(server);
        server
            .identity
            .try_signed_out_for_test("owner")
            .asserted("revoked before delivery");
    });
    assert_eq!(result, Err(identity::AuthorityError::Changed.into()));
    assert_eq!(host.server.materializer.retained_events(), 0);
    assert_eq!(
        host.tables()
            .read("pw:tables/replies#get", &[json!("grace"), json!(-3)])
            .asserted("reply"),
        json!(null)
    );
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    assert_eq!(host.invoke("owner", -2, |_| {}), Ok(-2));
}

#[test]
fn memory_subtree_failed_refresh_cannot_serve_deleted_data_through_a_fallback() {
    let (_dir, mut host) = memory_tree();
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    fragments(&host.server, true);
    host.server
        .materializer_faults
        .lock()
        .asserted("faults")
        .insert(SUMMARY.into());
    assert_eq!(host.invoke("owner", -1, |_| {}), Ok(-1));
    for path in [SUMMARY, BADGE] {
        assert!(
            host.server.materialized(path, &reply_args()).is_err(),
            "{path}"
        );
    }
    host.server
        .materializer_faults
        .lock()
        .asserted("remove fault")
        .clear();
    fragments(&host.server, false);
}

#[test]
fn memory_subtree_unknown_outcome_blocks_even_an_unrelated_cache_hit() {
    let (_dir, mut host) = memory_tree();
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    fragments(&host.server, true);
    let binding = json!({"resource":"posts.app.Unrelated",
        "policy":{"freshness_ms":60000,"cache":"shared","privacy":"public","key":[0]}});
    let other = |s: &Server| s.fetch_answer("other", &binding, &[Val::S64(1)]);
    assert_eq!(
        other(&host.server).asserted("warm unrelated"),
        Val::Bool(true)
    );
    host.server
        .materializer
        .command(|tx| {
            tx.execute_batch(
                "COMMIT; PRAGMA foreign_keys=ON; BEGIN;
            CREATE TABLE missing(event TEXT PRIMARY KEY);
            DROP TABLE outbox;
            CREATE TABLE outbox(id INTEGER PRIMARY KEY AUTOINCREMENT,
              event TEXT REFERENCES missing(event) DEFERRABLE INITIALLY DEFERRED,
              args TEXT NOT NULL);",
            )
            .map_err(|e| e.to_string())?;
            Ok::<_, String>(Vec::new())
        })
        .asserted("deferred constraint");
    assert_eq!(
        host.invoke("owner", -1, |_| {}),
        Err("commit outcome unknown".into())
    );
    assert_eq!(host.server.materializer.retained_events(), 0);
    assert!(host.server.materialized(BADGE, &reply_args()).is_err());
    assert!(other(&host.server).is_err());
    assert!(host.server.made.lock().asserted("no refresh").is_empty());
    assert!(host.invoke("owner", -1, |_| {}).is_err());
}
