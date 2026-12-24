//! Trusted deployments only. No HTTP handler accepts the approval.
mod posts;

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
    build_program("")
}

fn page_program() -> (tempfile::TempDir, std::path::PathBuf) {
    build_program(
        r#"
query Visible(author: UserId) -> String
    consistency strong
    invalidates_on Deleted(_)
{
    match Replies.get(author, -3) {
        Some(_) => "Reply visible",
        None => "Reply removed",
    }
}

materialize Caption(author: UserId) -> String {
    placement origin
    partition public
    regenerate on_invalidation
    stampede single_flight
    fallback last_known_good

    let text = query Visible(author)
    text
}

session page Badge(author: UserId) {
    route "/badge/{author}"
    placement origin
    cache private
    let text = query Caption(author)
    view {
        <title>Replies</title><main><p>{text}</p></main>
    }
}

session page Direct(author: UserId) {
    route "/direct/{author}"
    placement origin
    cache private
    let text = query Visible(author)
    view {
        <title>Replies</title><main><p>{text}</p></main>
    }
}

session page Both(author: UserId) {
    route "/both/{author}"
    placement origin
    cache private
    let caption = query Caption(author)
    let direct = query Visible(author)
    view {
        <title>Replies</title><main><p>{caption}</p><p>{direct}</p></main>
    }
}

session page Region(author: UserId) {
    route "/region/{author}"
    placement origin
    cache private
    signal id: Int = 1
    let ok = query Unrelated(id)
    view {
        <title>Replies</title>
        <main>
            {#if ok}<p>Still here</p>{/if}
            <stream query={Visible(author)}>
                <ready as={text}><p>{text}</p></ready>
                <failed><p>Unavailable</p></failed>
            </stream>
        </main>
    }
}

session page Other() {
    route "/other"
    placement origin
    cache private
    signal id: Int = 1
    let ok = query Unrelated(id)
    view {
        <title>Replies</title><main>{#if ok}<p>Still here</p>{/if}</main>
    }
}

"#,
    )
}

fn build_program(pages: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    compile_program(pages, false)
}

fn compile_program(pages: &str, images: bool) -> (tempfile::TempDir, std::path::PathBuf) {
    let roots = r#"module Roots
import capability.{ UserId }
type Root = Root { author: UserId, id: Int }
public table Roots
    row Root
    key author, id
    owned by author
    bounded 3
    dependents Replies
    sequence shared
"#;
    let replies = r#"module Replies
import capability.{ UserId }
type Reply = Reply { author: UserId, id: Int, parent: UserId, post: Int }
public table Replies
    row Reply
    key author, id
    owned by author
    bounded 4
    index by_parent on parent, post
    lifetime parent, post in Roots
"#;
    let data = r#"module PostData
import Roots
import Replies
source PostData
    holds Roots, Replies
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;
    let app = r#"module posts.app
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
    on_key_change cancel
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
"#
    .to_owned()
        + pages;
    let mut files = vec![("Roots.pw", roots), ("app.pw", &app)];
    let with_image;
    let with_declaration;
    if images {
        with_image = replies
            .replace("type Reply", "import PostImage\ntype Reply")
            .replace("post: Int }", "post: Int, image: Option<PostImage.Ref> }")
            .replace(
                "    lifetime",
                "    asset image from PostImage\n    lifetime",
            );
        with_declaration = data
            .replace("source PostData", "import PostImage\nsource PostData")
            .replace("holds Roots, Replies", "holds Roots, Replies, PostImage");
        files.push(("PostImage.pw", crate::tests::upload_bridge::IMAGE));
        files.push(("Replies.pw", &with_image));
        files.push(("PostData.pw", &with_declaration));
    } else {
        files.push(("Replies.pw", replies));
        files.push(("PostData.pw", data));
    }
    tables::built(&[], &files)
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
}

#[test]
fn subtree_approves_templates_and_page_plans_with_the_executable_bytes() {
    let (_dir, build) = page_program();
    let approval = approve(&build);
    let load = || artifacts(&build).asserted("deployment").bind(&approval);
    assert!(load().is_ok());
    for file in [
        "components/posts.app.Remove.wasm",
        "components/posts.app.Owns.wasm",
        "tables.json",
        "contracts.json",
        "graph.json",
        "templates.json",
        "pages/posts.app.Badge~ui.json",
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
    let (_dir, build) = page_program();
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
    let doc = document(&peer.server, "reader", "Badge", "grace", "Reply visible");
    let other = document(&peer.server, "reader", "Other", "", "Still here");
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
    current_reload(&peer.server, "reader", doc);
    quiet(&peer.server, "reader", other);
    document(&peer.server, "reader", "Badge", "grace", "Reply removed");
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

fn memory_tree(
    (_dir, build): (tempfile::TempDir, std::path::PathBuf),
) -> (tempfile::TempDir, MemoryHost) {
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

fn regenerated(server: &Server) -> Vec<&'static str> {
    server
        .materializer
        .trace()
        .into_iter()
        .filter_map(|event| {
            let pw_materialize::Trace::Regenerated { entry, .. } = event else {
                return None;
            };
            [SUMMARY, BADGE]
                .into_iter()
                .find(|path| entry.contains(&format!("{path}(grace,-3)")))
        })
        .collect()
}

fn refreshed(server: &Server) {
    // First read, then the committed refresh, before another read could
    // repair an absent fragment. Delivery consumes the changes immediately.
    assert_eq!(regenerated(server), [SUMMARY, BADGE, SUMMARY, BADGE]);
    let reads = server.data.statements();
    fragments(server, false);
    assert_eq!(server.data.statements(), reads);
}

#[test]
fn memory_subtree_refreshes_both_compiled_fragments_before_delivery() {
    let (_dir, mut host) = memory_tree(program());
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
    assert_eq!(regenerated(&host.server), [SUMMARY, BADGE]);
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
    let (_dir, mut host) = memory_tree(page_program());
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    host.server
        .identity
        .signed_in_for_test("reader", "grace", "Grace");
    let doc = document(&host.server, "reader", "Both", "grace", "Reply visible");
    // Leave the previous batch unacknowledged. Recovery supersedes it.
    assert_eq!(host.invoke("owner", -2, |_| {}), Ok(-2));
    let prior = host
        .server
        .pending
        .lock()
        .asserted("pending")
        .get(&("reader".to_string(), doc))
        .is_some_and(|waiting| !waiting.frames.is_empty());
    assert!(prior);
    fragments(&host.server, true);
    host.server
        .materializer_faults
        .lock()
        .asserted("faults")
        .extend([SUMMARY.into(), "posts.app.Caption".into()]);
    assert_eq!(host.invoke("owner", -1, |_| {}), Ok(-1));
    current_reload(&host.server, "reader", doc);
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
    let (_dir, mut host) = memory_tree(page_program());
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    host.server
        .identity
        .signed_in_for_test("reader", "grace", "Grace");
    let doc = document(&host.server, "reader", "Badge", "grace", "Reply visible");
    fragments(&host.server, true);
    let unrelated = document(&host.server, "reader", "Other", "", "Still here");
    let binding = json!({"resource":"posts.app.Unrelated",
        "policy":{"freshness_ms":60000,"cache":"shared","privacy":"public","key":[0]}});
    let other = |s: &Server| s.fetch_answer("other", &binding, &[Val::S64(1)]);
    assert_eq!(
        other(&host.server).asserted("warm unrelated"),
        Val::Bool(true)
    );
    fail_commit(&host);
    assert_eq!(
        host.invoke("owner", -1, |_| {}),
        Err("commit outcome unknown".into())
    );
    assert_eq!(host.server.materializer.retained_events(), 0);
    current_reload(&host.server, "reader", doc);
    current_reload(&host.server, "reader", unrelated);
    assert!(host.server.materialized(BADGE, &reply_args()).is_err());
    assert!(other(&host.server).is_err());
    assert_eq!(regenerated(&host.server), [SUMMARY, BADGE]);
    assert!(host.invoke("owner", -1, |_| {}).is_err());
}

fn document(s: &Server, session: &str, page: &str, author: &str, expected: &str) -> u64 {
    let params = Params::from([("author".to_string(), author.to_string())]);
    let (html, doc, _, _) = s
        .serve_document_settled(session, &format!("posts.app.{page}~ui"), &params, &[])
        .asserted("serve document");
    assert!(visible(&html).contains(expected), "{html}");
    doc
}

fn poll(s: &Server, session: &str, doc: u64) -> Vec<StreamFrame> {
    let response = get_as(s, session, &format!("/stream?doc={doc}&since={doc}"));
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let (_, body) = response
        .split_once("\r\n\r\n")
        .ok_or("no body")
        .asserted("subscription");
    let mut batch: serde_json::Value = serde_json::from_str(body).asserted("batch");
    serde_json::from_value(batch["frames"].take()).asserted("frames")
}

fn current_reload(s: &Server, session: &str, doc: u64) {
    let key = (session.to_string(), doc);
    let (reader, frames) = {
        let queue = s.pending.lock().asserted("pending");
        let waiting = queue.get(&key).ok_or("forgotten").asserted("live");
        (waiting.reader.clone(), waiting.frames.clone())
    };
    assert!(
        s.delivery_allowed(&key, reader.as_ref()),
        "reader must still be current"
    );
    assert!(matches!(
        frames.as_slice(),
        [(
            _,
            StreamFrame::Recovery {
                recovery: Recovery::Reload,
                ..
            }
        )]
    ));
    reload(s, session, doc);
}

fn reload(s: &Server, session: &str, doc: u64) {
    assert_eq!(
        poll(s, session, doc),
        [StreamFrame::Recovery {
            protocol: CURRENT,
            recovery: Recovery::Reload
        }]
    );
}

fn quiet(s: &Server, session: &str, doc: u64) {
    let queue = s.pending.lock().asserted("pending");
    let subscriber = queue
        .get(&(session.to_string(), doc))
        .ok_or("forgotten")
        .asserted("subscribed");
    assert!(subscriber.frames.is_empty());
    assert!(!subscriber.stale);
}

fn updated(s: &Server, session: &str, doc: u64, texts: usize) {
    let frames = poll(s, session, doc);
    assert!(
        matches!(frames.as_slice(), [StreamFrame::ResourceChanged { .. }, StreamFrame::PatchSet(set)]
        if set.patches.len() == texts && set.patches.iter().all(|p| p.operation == PatchOp::ReplaceText { text: "Reply removed".into() })),
        "{frames:?}"
    );
}

#[test]
fn memory_subtree_tells_live_readers_only_after_commit() {
    let (_dir, mut host) = memory_tree(page_program());
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    let doc = document(&host.server, "owner", "Badge", "grace", "Reply visible");
    let direct = document(&host.server, "reader", "Direct", "grace", "Reply visible");
    let both = document(&host.server, "reader", "Both", "grace", "Reply visible");
    let unchanged = document(&host.server, "owner", "Badge", "ada", "Reply removed");
    let other = document(&host.server, "owner", "Other", "", "Still here");
    assert!(host.invoke("guest", -1, |_| {}).is_err());
    quiet(&host.server, "owner", doc);
    quiet(&host.server, "reader", direct);
    assert_eq!(host.invoke("owner", -1, |_| {}), Ok(-1));
    updated(&host.server, "owner", doc, 1);
    updated(&host.server, "reader", direct, 1);
    updated(&host.server, "reader", both, 2);
    quiet(&host.server, "owner", unchanged);
    quiet(&host.server, "owner", other);
}

fn page_hosts(
    build: &std::path::Path,
    schema: &Schema,
) -> (SubtreeHost, SubtreeHost, identity::CommandActor) {
    let approval = approve(build);
    let writer = SubtreeHost::open(build, &approval, &schema.database()).asserted("writer");
    let peer = SubtreeHost::open(build, &approval, &schema.database()).asserted("reader");
    writer
        .tables
        .seed_once(&[
            ("pw:tables/roots#insert", json!({"author":"ada","id":-1})),
            (
                "pw:tables/replies#insert",
                json!({"author":"grace","id":-3,"parent":"ada","post":-1}),
            ),
        ])
        .asserted("tree");
    writer
        .server
        .identity
        .signed_in_for_test("writer", "ada", "Ada");
    let actor = writer
        .server
        .identity
        .principals()
        .command_actor("writer")
        .asserted("author");
    (writer, peer, actor)
}

#[test]
fn subtree_writer_and_peer_deliver_only_to_current_readers() {
    let Some(url) = database() else { return };
    let (_dir, build) = page_program();
    let schema = Schema::new(&url, "documents");
    let (writer, peer, actor) = page_hosts(&build, &schema);
    let a = &writer.server;
    let b = &peer.server;
    let local = document(a, "writer", "Badge", "grace", "Reply visible");
    for session in ["reader", "early", "late"] {
        b.identity.signed_in_for_test(session, "grace", "Grace");
    }
    let remote = document(b, "reader", "Badge", "grace", "Reply visible");
    let direct = document(b, "reader", "Direct", "grace", "Reply visible");
    let early = document(b, "early", "Badge", "grace", "Reply visible");
    let late = document(b, "late", "Badge", "grace", "Reply visible");
    assert_eq!(
        writer.invoke(&topology_for(GRANTS), &actor, "delete", -1),
        Ok(-1)
    );
    quiet(a, "writer", local);
    quiet(b, "reader", remote);
    a.identity
        .try_signed_out_for_test("early")
        .asserted("sign out before refresh");
    assert_eq!(writer.hear().asserted("local").commits.len(), 1);
    updated(a, "writer", local, 1);
    quiet(b, "reader", remote);
    assert_eq!(peer.hear().asserted("peer").commits.len(), 1);
    let queued = |session: &str, doc| {
        let queue = b.pending.lock().asserted("pending");
        let waiting = queue
            .get(&(session.to_string(), doc))
            .ok_or("forgotten")
            .asserted("subscribed");
        waiting.frames.iter().any(
            |(_, frame)| matches!(frame, StreamFrame::PatchSet(set) if !set.patches.is_empty()),
        )
    };
    assert!(!queued("early", early));
    assert!(queued("late", late));
    a.identity
        .try_signed_out_for_test("late")
        .asserted("sign out after refresh");
    reload(b, "early", early);
    reload(b, "late", late);
    updated(b, "reader", remote, 1);
    updated(b, "reader", direct, 1);
}

#[test]
fn subtree_first_render_cannot_install_a_deleted_reply_after_a_failed_refresh() {
    let Some(url) = database() else { return };
    let (_dir, build) = page_program();
    let schema = Schema::new(&url, "install");
    let (writer, peer, actor) = page_hosts(&build, &schema);
    let s = &peer.server;
    s.identity.signed_in_for_test("reader", "grace", "Grace");
    let reader = s.identity.principals().bound_reader("reader");
    // Pause serve_document_settled after rendering, before installation.
    let doc = (
        "reader".to_string(),
        s.documents.fetch_add(1, Ordering::SeqCst),
    );
    s.pages
        .lock()
        .asserted("pages")
        .insert(doc.clone(), "posts.app.Badge~ui".into());
    s.params.lock().asserted("params").insert(
        doc.clone(),
        Params::from([("author".into(), "grace".into())]),
    );
    let pushed = s.subscribed_for(&doc, &reader);
    let first = s.render_document(&doc, &[]).asserted("first render");
    assert!(visible(&first.0).contains("Reply visible"));
    s.materializer_faults
        .lock()
        .asserted("faults")
        .insert("posts.app.Caption".into());
    assert_eq!(
        writer.invoke(&topology_for(GRANTS), &actor, "delete", -1),
        Ok(-1)
    );
    assert_eq!(peer.hear().asserted("peer").commits.len(), 1);
    assert!(s.delivery_allowed(&doc, Some(&reader)));
    let install = |read, at| {
        s.installed(
            &mut s.pending.lock().asserted("pending"),
            &doc,
            read,
            Some(at),
            &reader,
        )
    };
    assert!(install(first, pushed).is_none());
    s.materializer_faults.lock().asserted("faults").clear();
    let pushed = s.subscribed_for(&doc, &reader);
    let fresh = s.render_document(&doc, &[]).asserted("retry");
    assert!(visible(&fresh.0).contains("Reply removed"));
    assert!(install(fresh, pushed).is_some());
    quiet(s, "reader", doc.1);
}

#[test]
fn memory_subtree_reloads_a_settled_region_that_would_retain_the_reply() {
    let (_dir, mut host) = memory_tree(page_program());
    let s = &host.server;
    s.identity.signed_in_for_test("owner", "ada", "Ada");
    let page = "posts.app.Region~ui";
    let params = Params::from([("author".into(), "grace".into())]);
    let streams = stream_runs(s.plan_of(page), "reader", "", &params).asserted("streams");
    assert_eq!(streams.len(), 1);
    let run = &streams[0];
    let as_of = s.queries.epoch();
    let value = settled_of(s.fetch_answer("reader", &run.stream, &run.args));
    let settled = [(run.part, value)];
    let (html, doc, _, _) = s
        .serve_document_as_of("reader", page, &params, &settled, as_of)
        .asserted("settled region");
    assert!(visible(&html).contains("Reply visible"));
    assert_eq!(host.invoke("owner", -1, |_| {}), Ok(-1));
    current_reload(&host.server, "reader", doc);
    let late = host
        .server
        .serve_document_as_of("reader", page, &params, &settled, as_of);
    assert!(matches!(late,Err(Unread::Failed(why)) if why.contains("stream changed")));
}

#[test]
fn subtree_an_old_render_cannot_start_a_new_producer_after_eviction() {
    let Some(url) = database() else { return };
    let (_dir, build) = page_program();
    let schema = Schema::new(&url, "old_render");
    let (writer, peer, actor) = page_hosts(&build, &schema);
    let s = &peer.server;
    let args = [Val::String("grace".into())];
    let caption = "posts.app.Caption";
    let key = Server::kept_key(caption, &args);
    let render = crate::render_merge::begin(&*s.data, s.queries.epoch());
    assert_eq!(
        s.answer("posts.app.Visible", "reader", &args)
            .asserted("pinned snapshot"),
        Val::String("Reply visible".into())
    );
    assert!(s.materializer.entry(&key).is_none());
    assert_eq!(
        writer.invoke(&topology_for(GRANTS), &actor, "delete", -1),
        Ok(-1)
    );
    std::thread::scope(|scope| {
        scope.spawn(|| {
            assert_eq!(peer.hear().asserted("delete").commits.len(), 1);
        });
    });
    assert!(s.materialized(caption, &args).is_err());
    drop(render);
    assert!(s.materializer.entry(&key).is_none());
    document(s, "reader", "Badge", "grace", "Reply removed");
}

#[test]
fn memory_subtree_a_failed_query_supersedes_an_earlier_batch() {
    let (_dir, mut host) = memory_tree(page_program());
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    let doc = document(&host.server, "reader", "Direct", "grace", "Reply visible");
    assert_eq!(host.invoke("owner", -2, |_| {}), Ok(-2));
    let prior = host
        .server
        .pending
        .lock()
        .asserted("pending")
        .get(&("reader".to_string(), doc))
        .is_some_and(|waiting| !waiting.frames.is_empty());
    assert!(prior);
    // Simulate a query that becomes unavailable on the next render.
    assert!(host.server.components.remove("posts.app.Visible").is_some());
    assert_eq!(host.invoke("owner", -1, |_| {}), Ok(-1));
    current_reload(&host.server, "reader", doc);
}

#[test]
fn subtree_a_stream_without_a_subscription_cannot_follow_deletion() {
    let (_dir, build) = page_program();
    let path = build.join("pages/posts.app.Region~ui.json");
    let mut plan: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).asserted("region")).asserted("plan");
    plan["bindings"] = json!([]);
    std::fs::write(path, plan.to_string()).asserted("no subscription");
    let approval = approve(&build);
    let grants = [GRANTS, &["database.read<Replies>"]].concat();
    assert!(
        matches!(MemoryHost::open(&build,&approval,&grants),Err(e) if e.contains("requires a live subscription"))
    );
}

fn fail_commit(host: &MemoryHost) {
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
}

use crate::tests::upload_bridge::{etag, get_with, png};
use pw_host::assets::{Descriptor, Reference, Storage};

fn image_host(grants: &[&'static str]) -> MemoryHost {
    let (_dir, build) = compile_program("", true);
    let approval = approve(&build);
    assert!(Server::from_build(build.clone(), build.clone()).is_err());
    let host = MemoryHost::open(&build, &approval, grants).asserted("trusted images");
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    host.server
        .identity
        .signed_in_for_test("reader", "grace", "Grace");
    host
}

fn image_descriptor(generation: &str) -> Descriptor {
    let bytes = png();
    Descriptor {
        reference: Reference {
            key: crate::blob::BlobKey::of(&bytes).hex().to_string(),
            generation: generation.repeat(32),
            kind: "png".into(),
            width: 6,
            height: 4,
        },
        bytes: bytes.len() as u64,
    }
}

fn image_rows(id: i64, reply: i64, image: &Reference) -> [(&'static str, serde_json::Value); 2] {
    [
        ("pw:tables/roots#insert", json!({"author":"ada","id":id})),
        (
            "pw:tables/replies#insert",
            json!({
                "author":"grace","id":reply,"parent":"ada","post":id,"image":image
            }),
        ),
    ]
}

fn seed_image<const N: usize>(host: &MemoryHost, descriptor: &Descriptor) -> [i64; N] {
    let (storage, namespace) = host.uploads().ok_or("unbound").asserted("image storage");
    let mut tx = host.tables().begin().asserted("image turn");
    let image = tx
        .propose_asset("PostImage", descriptor.clone())
        .asserted("proposal");
    let mut ids = [0; N];
    for id in &mut ids {
        *id = tx.allocate_id().asserted("root id");
        let reply = tx.allocate_id().asserted("reply id");
        for (op, row) in image_rows(*id, reply, &image) {
            tx.write(op, &[row]).asserted("insert image fixture");
        }
    }
    storage
        .keep_new(namespace, descriptor, &png())
        .asserted("keep image");
    tx.commit().asserted("rows and registry");
    ids
}

fn kept(host: &MemoryHost, descriptor: &Descriptor) -> Option<Vec<u8>> {
    let (storage, namespace) = host.uploads().ok_or("unbound").asserted("image storage");
    storage
        .get_generation(namespace, descriptor)
        .asserted("physical image")
}

fn pending_images(host: &MemoryHost) -> Vec<Descriptor> {
    host.tables()
        .pending_asset_collections(10)
        .asserted("pending collection")
}

fn served_image(server: &Server, path: &str) -> String {
    let (head, body) = get_with(server, path, "");
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert_eq!(body, png());
    let tag = etag(&head)
        .ok_or("missing validator")
        .asserted("image ETag");
    format!("If-None-Match: {tag}\r\n")
}

#[test]
fn memory_subtree_collects_only_the_last_image_generation_even_after_reuse() {
    let mut host = image_host(GRANTS);
    let old = image_descriptor("b");
    let [first, second] = seed_image(&host, &old);
    let path = format!("/images/{}.png", old.reference.key);
    let conditional = served_image(&host.server, &path);
    assert!(!host.server.uploads.claims("POST", "/uploads/post-image"));
    assert!(
        !host
            .server
            .uploads
            .claims("GET", "/uploads/post-image/lease")
    );
    assert!(host.server.uploads.leases().is_none());
    assert!(host.invoke("reader", first, |_| {}).is_err());
    assert_eq!(host.invoke("owner", first, |_| {}), Ok(first));
    host.server.run_due();
    assert!(pending_images(&host).is_empty());
    assert_eq!(kept(&host, &old), Some(png()));
    assert_eq!(served_image(&host.server, &path), conditional);
    let (head, _) = get_with(&host.server, &path, &conditional);
    assert!(head.starts_with("http/1.1 304"), "{head}");

    assert_eq!(host.invoke("owner", second, |_| {}), Ok(second));
    let (head, _) = get_with(&host.server, &path, &conditional);
    assert!(head.starts_with("http/1.1 404"), "{head}");
    crate::tables::FAIL_NEXT_COLLECT.with(|fail| fail.set(true));
    host.server.run_due();
    assert_eq!(pending_images(&host), std::slice::from_ref(&old));
    assert_eq!(kept(&host, &old), Some(png()));
    let (head, _) = get_with(&host.server, &path, "");
    assert!(head.starts_with("http/1.1 404"), "{head}");

    let fresh = image_descriptor("c");
    let [_third] = seed_image(&host, &fresh);
    host.server.run_due();
    host.server.run_due();
    assert!(pending_images(&host).is_empty());
    assert_eq!(kept(&host, &old), None);
    assert_eq!(kept(&host, &fresh), Some(png()));
    assert_eq!(served_image(&host.server, &path), conditional);
    let (storage, namespace) = host.uploads().ok_or("unbound").asserted("image storage");
    assert!(storage.keep_new(namespace, &old, &png()).is_err());
}

#[test]
fn memory_subtree_keeps_images_when_cascade_authority_is_missing() {
    let mut host = image_host(&GRANTS[..2]);
    let old = image_descriptor("b");
    let [id] = seed_image(&host, &old);
    assert!(host.invoke("owner", id, |_| {}).is_err());
    host.server.run_due();
    assert!(pending_images(&host).is_empty());
    assert_eq!(kept(&host, &old), Some(png()));
    served_image(&host.server, &format!("/images/{}.png", old.reference.key));
}

#[test]
fn memory_subtree_unknown_commit_blocks_image_reads_and_collection() {
    let mut host = image_host(GRANTS);
    let old = image_descriptor("b");
    let [id] = seed_image(&host, &old);
    let path = format!("/images/{}.png", old.reference.key);
    let conditional = served_image(&host.server, &path);
    fail_commit(&host);
    assert_eq!(
        host.invoke("owner", id, |_| {}),
        Err("commit outcome unknown".into())
    );
    host.server.run_due();
    assert!(host.tables().pending_asset_collections(10).is_err());
    assert_eq!(kept(&host, &old), Some(png()));
    let (head, _) = get_with(&host.server, &path, &conditional);
    assert!(head.starts_with("http/1.1 503"), "{head}");
}

#[test]
fn subtree_pin_includes_the_approved_upload_routes() {
    let (_dir, build) = compile_program("", true);
    let approval = approve(&build);
    let file = build.join("uploads.json");
    let before = std::fs::read_to_string(&file).asserted("approved routes");
    let after = before.replace("/images", "/other");
    assert_ne!(before, after);
    std::fs::write(&file, after).asserted("change image route");
    assert!(
        matches!(MemoryHost::open(&build, &approval, GRANTS), Err(e) if e.contains("unapproved"))
    );
}

#[test]
fn subtree_peer_serves_a_shared_image_only_while_a_reply_names_it() {
    use pw_table_postgres::{Interaction, Records};
    let Some(url) = database() else { return };
    let (_dir, build) = compile_program("", true);
    let approval = approve(&build);
    let schema = Schema::new(&url, "images");
    let open =
        || SubtreeHost::open(&build, &approval, &schema.database()).asserted("trusted images");
    let host = open();
    let peer = open();
    let old = image_descriptor("b");
    let path = format!("/images/{}.png", old.reference.key);
    let mut tx = host.tables.begin().asserted("turn");
    let image = tx
        .propose_asset("PostImage", old, Arc::from(png()))
        .asserted("image");
    let mut ids = [0; 2];
    for id in &mut ids {
        *id = tx.allocate_id().asserted("root id");
        let reply = tx.allocate_id().asserted("reply id");
        for (op, row) in image_rows(*id, reply, &image) {
            tx.write(op, &[row]).asserted("insert image fixture");
        }
    }
    tx.prepare()
        .asserted("prepared")
        .publish_with(Records {
            interaction: Some(Interaction {
                key: "initial",
                sent: "keep",
                answer: "kept",
                at_ms: 1000,
                forget_before_ms: 0,
            }),
            outbox: &[],
        })
        .asserted("publish image");
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    let ada = host
        .server
        .identity
        .principals()
        .command_actor("owner")
        .asserted("owner");
    let [first, second] = ids;
    let conditional = served_image(&peer.server, &path);
    assert_eq!(
        host.invoke(&topology_for(GRANTS), &ada, "first", first),
        Ok(first)
    );
    assert_eq!(served_image(&peer.server, &path), conditional);
    schema
        .sql(
            "CREATE FUNCTION postpone() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RETURN NULL; END $$;
            CREATE TRIGGER postpone BEFORE DELETE ON pw_asset_collections
            FOR EACH ROW EXECUTE FUNCTION postpone()",
        )
        .asserted("delay completion");
    assert_eq!(
        host.invoke(&topology_for(GRANTS), &ada, "second", second),
        Ok(second)
    );
    // An image read must consult current rows even before the peer
    // consumes the deletion event and before cleanup is acknowledged.
    assert_eq!(schema.count("pw_asset_collections"), "1");
    for server in [&host.server, &peer.server] {
        let (head, _) = get_with(server, &path, &conditional);
        assert!(head.starts_with("http/1.1 404"), "{head}");
    }
    schema
        .sql("DROP TRIGGER postpone ON pw_asset_collections")
        .asserted("allow completion");
    peer.server.run_due();
    assert_eq!(schema.count("pw_asset_collections"), "0");
    drop((host, peer));
    let (head, _) = get_with(&open().server, &path, "");
    assert!(head.starts_with("http/1.1 404"), "{head}");
}

#[test]
fn subtree_peers_cannot_mix_separately_approved_releases_even_after_restart() {
    let Some(url) = database() else { return };
    let (_one, first) = program();
    let (_two, next) = page_program();
    let original = approve(&first);
    let changed = approve(&next);
    let schema = Schema::new(&url, "release");
    let open = || SubtreeHost::open(&first, &original, &schema.database());
    let other = || SubtreeHost::open(&next, &changed, &schema.database());
    let host = open().asserted("first release");
    let peer = open().asserted("matching peer");
    assert!(matches!(other(), Err(e) if e.contains("subtree release")));
    drop((host, peer));
    assert!(matches!(other(), Err(e) if e.contains("subtree release")));
    assert!(open().is_ok());
    let fresh = Schema::new(&url, "new_release");
    assert!(SubtreeHost::open(&next, &changed, &fresh.database()).is_ok());
}

#[test]
fn subtree_release_cannot_adopt_a_fixture_or_be_reopened_unbound() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let approval = approve(&build);
    let deployment = artifacts(&build)
        .asserted("snapshot")
        .bind(&approval)
        .asserted("bound");
    let unbound = |schema: &Schema| {
        pw_table_postgres::PgTables::open_for_lifetime_tables(
            &url,
            Some(&schema.name),
            deployment.manifest().asserted("plan"),
            Default::default(),
            None,
        )
    };
    let fixture = Schema::new(&url, "unbound");
    assert!(unbound(&fixture).is_ok());
    assert!(
        matches!(SubtreeHost::open(&build, &approval, &fixture.database()),
        Err(e) if e.contains("subtree release"))
    );
    let approved = Schema::new(&url, "bound");
    let host = SubtreeHost::open(&build, &approval, &approved.database()).asserted("trusted host");
    assert!(matches!(unbound(&approved),
        Err(pw_table_postgres::Error::Schema(e)) if e.contains("subtree release")));
    assert_eq!(approved.count("pw_schema"), "1");
    drop(host);
}

#[test]
fn subtree_release_serializes_competing_approvals_on_a_fresh_schema() {
    let Some(url) = database() else { return };
    crate::tests::pg_places::hold(&url);
    let schema = Schema::new(&url, "admit");
    let (_dir, build) = program();
    let mut first = artifacts(&build).asserted("snapshot");
    let mut second = first.clone();
    first.build = "first".into();
    second.build = "second".into();
    let [first, second] = [first, second].map(|files| {
        let approval = files.approve(COMMAND, EVENT);
        files.bind(&approval).asserted("approved")
    });
    let start = std::sync::Barrier::new(2);
    let attempt = |release: pw_table_postgres::SubtreeDeployment| {
        start.wait();
        release
            .open_postgres(&url, Some(&schema.name), Default::default(), None)
            .map(|_| ())
    };
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| attempt(first));
        let right = attempt(second);
        (left.join().asserted("first participant"), right)
    });
    assert!(
        matches!((&left, &right),
            (Ok(()), Err(pw_table_postgres::Error::Schema(e))) |
            (Err(pw_table_postgres::Error::Schema(e)), Ok(())) if e.contains("subtree release")
        ),
        "{left:?}, {right:?}"
    );
    assert_eq!(schema.count("pw_schema"), "1");
}

#[test]
fn subtree_release_must_survive_a_deferred_rewrite_on_catalog_refresh() {
    let Some(url) = database() else { return };
    let schema = Schema::new(&url, "catalog");
    let (_dir, build) = program();
    let approval = approve(&build);
    let open = || SubtreeHost::open(&build, &approval, &schema.database());
    assert!(open().is_ok());
    // Force the adapter to record the same catalog on a new major version.
    schema
        .sql(&format!(
            "UPDATE pw_schema SET server_version = 100000;
        CREATE FUNCTION rewrite_release() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN UPDATE {}.pw_schema SET subtree_release = NULL WHERE applied = NEW.applied;
        RETURN NEW; END $$;
        CREATE CONSTRAINT TRIGGER rewrite AFTER INSERT ON pw_schema
        DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION rewrite_release()",
            schema.name
        ))
        .asserted("deferred rewrite");
    assert!(matches!(open(), Err(e) if e.contains("subtree release was not recorded")));
    assert_eq!(schema.count("pw_schema"), "1");
    schema
        .sql("DROP TRIGGER rewrite ON pw_schema")
        .asserted("remove fault");
    assert!(open().is_ok());
    assert_eq!(schema.count("pw_schema"), "2");
    assert_eq!(
        schema.texts("SELECT count(DISTINCT subtree_release)::text FROM pw_schema"),
        ["1"]
    );
}

#[test]
fn subtree_release_cannot_be_added_by_a_deferred_hook_to_an_unbound_adapter() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let approval = approve(&build);
    let approved = Schema::new(&url, "trusted");
    let host = SubtreeHost::open(&build, &approval, &approved.database()).asserted("approved");
    let fixture = Schema::new(&url, "fixture");
    let deployment = artifacts(&build)
        .asserted("snapshot")
        .bind(&approval)
        .asserted("bound");
    let unbound = || {
        pw_table_postgres::PgTables::open_for_lifetime_tables(
            &url,
            Some(&fixture.name),
            deployment.manifest().asserted("plan"),
            Default::default(),
            None,
        )
    };
    assert!(unbound().is_ok());
    fixture
        .sql(&format!(
            "UPDATE pw_schema SET server_version = 100000;
        CREATE FUNCTION adopt() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN UPDATE {}.pw_schema SET subtree_release = (SELECT subtree_release FROM {}.pw_schema)
        WHERE applied = NEW.applied; RETURN NEW; END $$;
        CREATE CONSTRAINT TRIGGER adopt AFTER INSERT ON pw_schema
        DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION adopt()",
            fixture.name, approved.name
        ))
        .asserted("deferred adoption");
    assert!(
        matches!(unbound(), Err(pw_table_postgres::Error::Schema(e)) if e.contains("subtree release was not recorded"))
    );
    assert_eq!(fixture.count("pw_schema"), "1");
    assert!(
        matches!(SubtreeHost::open(&build, &approval, &fixture.database()),
        Err(e) if e.contains("subtree release"))
    );
    drop(host);
}

#[test]
fn subtree_release_rechecks_the_command_on_an_already_open_adapter() {
    let Some(url) = database() else { return };
    let (_dir, build) = program();
    let schema = Schema::new(&url, "dispatch");
    let host = SubtreeHost::open(&build, &approve(&build), &schema.database()).asserted("approved");
    let mut files = artifacts(&build).asserted("other release");
    files.build.push_str("-changed");
    let approval = files.approve(COMMAND, EVENT);
    let other = files.bind(&approval).asserted("independently approved");
    host.tables
        .seed_once(&[("pw:tables/roots#insert", json!({"author":"ada","id":-1}))])
        .asserted("root");
    host.server
        .identity
        .signed_in_for_test("owner", "ada", "Ada");
    let actor = host
        .server
        .identity
        .principals()
        .command_actor("owner")
        .asserted("owner");
    let attempt = || {
        other.execute(
            &host.tables,
            pw_table_postgres::SubtreeInvocation {
                topology: &topology_for(GRANTS),
                node: "dev-origin",
                limits: &Server::invocation_limits(),
                fence: host.fence(&actor).asserted("current session"),
                interaction: "press",
                id: -1,
                retention_ms: INTERACTIONS_KEPT_MS,
                now_ms: &|| u64::try_from(wall_millis()).asserted("clock"),
            },
        )
    };
    assert!(
        matches!(attempt(), Err(pw_table_postgres::Error::Refused(e)) if e.contains("subtree release"))
    );
    assert_eq!(schema.count(r#""Roots""#), "1");
    assert_eq!(schema.count("pw_interactions"), "0");
    assert_eq!(
        host.invoke(&topology_for(GRANTS), &actor, "press", -1),
        Ok(-1)
    );
    assert!(
        matches!(attempt(), Err(pw_table_postgres::Error::Refused(e)) if e.contains("subtree release"))
    );
    assert_eq!(schema.count("pw_outbox"), "1");
}

#[test]
fn subtree_deferred_reparenting_rolls_back_a_live_image_publication() {
    use pw_table_postgres::{Interaction, Records};
    let Some(url) = database() else { return };
    let (_dir, build) = compile_program("", true);
    let schema = Schema::new(&url, "move_image");
    let host =
        SubtreeHost::open(&build, &approve(&build), &schema.database()).asserted("deployment");
    host.tables
        .seed_once(&[("pw:tables/roots#insert", json!({"author":"ada","id":-1}))])
        .asserted("other post");
    schema
        .sql(&format!(
            r#"CREATE FUNCTION move_reply() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN UPDATE {}."Replies" SET post=-1; RETURN NEW; END $$;
        CREATE CONSTRAINT TRIGGER move_reply AFTER INSERT ON pw_interactions
        DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION move_reply()"#,
            schema.name
        ))
        .asserted("late movement to a different post");
    let publish = |descriptor: Descriptor| {
        let mut tx = host.tables.begin().asserted("new image");
        let image = tx
            .propose_asset("PostImage", descriptor, Arc::from(png()))
            .asserted("proposal");
        let parent = tx.allocate_id().asserted("parent");
        let child = tx.allocate_id().asserted("reply");
        for (op, row) in image_rows(parent, child, &image) {
            tx.write(op, &[row]).asserted("stage post and reply");
        }
        tx.prepare().asserted("prepared").publish_with(Records {
            interaction: Some(Interaction {
                key: "photo",
                sent: "keep",
                answer: "done",
                at_ms: 1000,
                forget_before_ms: 0,
            }),
            outbox: &[],
        })
    };
    let first = image_descriptor("c");
    let path = format!("/images/{}.png", first.reference.key);
    let result = publish(first);
    assert!(
        matches!(&result, Err(pw_table_postgres::Error::Refused(e)) if e.contains("lifetime link")),
        "{result:?}"
    );
    assert_eq!(schema.count(r#""Roots""#), "1");
    assert_eq!(schema.count(r#""Replies""#), "0");
    assert_eq!(schema.count("pw_asset_references"), "0");
    assert_eq!(schema.count("pw_interactions"), "0");
    let (head, _) = get_with(&host.server, &path, "");
    assert!(head.starts_with("http/1.1 404"), "{head}");
    schema
        .sql("DROP TRIGGER move_reply ON pw_interactions")
        .asserted("remove fault");
    assert!(publish(image_descriptor("d")).is_ok());
    served_image(&host.server, &path);
}
