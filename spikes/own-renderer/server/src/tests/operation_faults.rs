//! **One operation, failing, slow or held** (ADR-0455): for the session a test
//! asks as, on memory and on PostgreSQL alike, with nothing in either adapter.
use std::time::{Duration, Instant};

use super::tables::Asserted;
use super::*;

/// What is left of each thing, which anyone may read and buy; and a list each
/// reader keeps.
const APP: &str = r#"module stall
import capability.{ User, UserId, id_of }
import context.{ current_user }
import Stock.{ Thing }
import Stock
import Wants.{ Want }
import Wants
import Goods
opaque type InteractionId = String
event StockChanged(item: String)
event WantChanged(owner: UserId)
public query Left(item: String) -> Int
    freshness      60.seconds
    consistency    snapshot
    cache          shared
    key            item
    invalidates_on StockChanged(item)
{
    match Stock.get(item) { Some(thing) => thing.left, None => 0 }
}
public query Kept(item: String) -> Int
    freshness      60.seconds
    consistency    snapshot
    cache          shared
    key            item
    fallback       last_known_good
    invalidates_on StockChanged(item)
{
    match Stock.get(item) { Some(thing) => thing.left, None => 0 }
}
user query Wanted(reader: User<UserId>) -> String
    freshness      60.seconds
    consistency    read_your_writes
    cache          private
    key            reader
    invalidates_on WantChanged(reader)
{
    match Wants.get(reader) { Some(want) => want.item, None => "nothing" }
}
command stock(item: String, left: Int) -> Result<Int, String>
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    emits         StockChanged(item)
{
    Stock.put(Thing { item: item, left: left })
    Ok(left)
}
predicate Tradable(item: String)
    says "No one trades in that."
{
    Goods.count_by_kind(item) == 0
}
command want(item: String) -> Result<Int, String>
    requires      Tradable(item)
    idempotent_by InteractionId
    transaction   serializable
    emits         WantChanged(id_of(current_user()))
{
    Wants.put(current_user(), Want { owner: id_of(current_user()), item: item })
    Ok(1)
}
public page Shelf(item: String) {
    route     "/shelf/{item}"
    placement origin
    let left = query Left(item)
    view { <title>Shelf</title><main><p id="left">{left}</p></main> }
}
public page Always(item: String) {
    route     "/always/{item}"
    placement origin
    let left = query Kept(item)
    view { <title>Always</title><main><p id="left">{left}</p></main> }
}
user page Mine() {
    route     "/"
    placement origin
    cache     private
    let wanted = query Wanted(current_user())
    view { <title>Mine</title><main><p id="wanted">{wanted}</p></main> }
}
"#;

const TABLES: [(&str, &str); 4] = [
    (
        "Goods.pw",
        r#"module Goods
type Good = Good { item: String, kind: String }
table Goods
    row     Good
    key     item
    index   by_kind on kind
"#,
    ),
    (
        "Stock.pw",
        r#"module Stock
type Thing = Thing { item: String, left: Int }
table Stock
    row     Thing
    key     item
    written by anyone
"#,
    ),
    (
        "Wants.pw",
        r#"module Wants
import capability.{ UserId }
type Want = Want { owner: UserId, item: String }
table Wants
    row     Want
    key     owner
    owned   by owner
"#,
    ),
    (
        "StallData.pw",
        r#"module StallData
import Stock
import Wants
import Goods
source StallData
    holds        Stock, Wants, Goods
    transactions serializable
    reads        strong
    changes      none
    sets         one_call
"#,
    ),
];

const STOCK_READ: &str = "pw:tables/stock#get";
const STOCK_WRITE: &str = "pw:tables/stock#put";
/// What a predicate alone reads, which no component's own call meets.
const ASKED_ONLY: &str = "pw:tables/goods#count_by_kind";
const WANTS_READ: &str = "pw:tables/wants#get";

fn built() -> (tempfile::TempDir, std::path::PathBuf) {
    let mut sources = TABLES.to_vec();
    sources.push(("stall.pw", APP));
    super::tables::built(&[], &sources)
}

/// Runs `witness` on each layer: in memory, and on PostgreSQL where a database
/// is named.
fn on_each(schema: &str, witness: fn(&Server)) {
    let (_dir, out) = built();
    witness(&Server::from_build(out.clone(), out.clone()).asserted("served"));
    if let Some(url) = super::tables_pg::database() {
        let schema = super::tables_pg::Schema::new(&url, schema);
        witness(&super::tables_pg::serve(&out, &schema));
    }
}

/// `session` asks for a fault; the answer, whole.
fn planted(s: &Server, session: &str, operation: &str, how: &str) -> String {
    let operation = operation.replace('#', "%23");
    let path = format!("/bench/fault?operation={operation}&how={how}");
    posted(s, &path, session, "", "")
}

fn plants(s: &Server, session: &str, operation: &str, how: &str) {
    let said = planted(s, session, operation, how);
    assert!(said.starts_with("HTTP/1.1 200"), "{how}: {said}");
}

fn shows(s: &Server, path: &str, session: &str) -> String {
    super::operators::shows(s, path, session)
}

fn stocks(s: &Server, session: &str, left: i64, interaction: &str) -> Result<Answered, String> {
    let of = [serde_json::json!("tea"), serde_json::json!(left)];
    s.command_answer("stall.stock", session, &of, Some(interaction))
}

fn commits(ran: &Result<Answered, String>) -> bool {
    ran.as_ref().is_ok_and(|answered| answered.committed)
}

/// **A read that fails, fails for who asked, and as often as was asked.**
#[test]
fn a_read_fails_for_the_session_that_asked_and_as_often() {
    on_each("faultread", |s| {
        assert!(commits(&stocks(s, "a", 3, "i-1")));
        assert_eq!(shows(s, "/shelf/tea", "a"), "3");
        // The value kept of it is fresh for a minute; the fault is met at once.
        plants(s, "a", STOCK_READ, "fail");
        assert_eq!(shows(s, "/shelf/tea", "b"), "3", "another session's");
        plants(s, "a", STOCK_READ, "fail");
        assert_ne!(shows(s, "/shelf/tea", "a"), "3", "it failed");
        assert_eq!(shows(s, "/shelf/tea", "a"), "3", "once");
        // Another operation of the same session's is as it was.
        plants(s, "a", STOCK_READ, "fail&times=every");
        assert_eq!(shows(s, "/", "a"), "nothing");
        for _ in 0..3 {
            assert_ne!(shows(s, "/shelf/tea", "a"), "3", "every one");
        }
        plants(s, "a", STOCK_READ, "release");
        assert_eq!(shows(s, "/shelf/tea", "a"), "3", "until it is taken away");
        // A reader's own, kept for them alone.
        plants(s, "a", WANTS_READ, "fail");
        assert_ne!(shows(s, "/", "a"), "nothing");
        assert_eq!(shows(s, "/", "a"), "nothing");
    });
}

/// **A last known good value is what is shown for it**: what is kept is read
/// again, and not forgotten.
#[test]
fn what_is_kept_is_still_there_to_fall_back_to() {
    on_each("faultkept", |s| {
        assert!(commits(&stocks(s, "a", 5, "i-1")));
        assert_eq!(shows(s, "/always/tea", "a"), "5");
        plants(s, "a", STOCK_READ, "fail");
        assert_eq!(shows(s, "/always/tea", "a"), "5", "the last value");
        assert!(
            (s.queries.trace().iter())
                .any(|t| matches!(t, pw_resource::Trace::ServedLastKnownGood { .. })),
            "its origin was asked, and failed"
        );
    });
}

/// **A write that fails commits nothing**, and the press after it commits.
#[test]
fn a_write_that_fails_commits_nothing() {
    on_each("faultwrite", |s| {
        assert!(commits(&stocks(s, "a", 3, "i-1")));
        plants(s, "a", STOCK_WRITE, "fail");
        assert!(commits(&stocks(s, "b", 4, "i-2")), "another session's");
        let failed = stocks(s, "a", 9, "i-3");
        assert!(!commits(&failed), "{failed:?}");
        assert_eq!(shows(s, "/shelf/tea", "a"), "4", "nothing of it");
        assert!(commits(&stocks(s, "a", 9, "i-4")));
        assert_eq!(shows(s, "/shelf/tea", "a"), "9");
    });
}

/// **What the host itself supplies is met too**, not a table's alone.
#[test]
fn an_operation_of_the_hosts_fails_as_a_tables_does() {
    on_each("faulthost", |s| {
        let wants = |interaction: &str| {
            let of = [serde_json::json!("tea")];
            s.command_answer("stall.want", "a", &of, Some(interaction))
        };
        plants(s, "a", crate::notifications::PRINCIPAL_READ, "fail");
        let failed = wants("i-1");
        assert!(!commits(&failed), "{failed:?}");
        assert_eq!(shows(s, "/", "a"), "nothing");
        assert!(commits(&wants("i-2")));
        assert_eq!(shows(s, "/", "a"), "tea");
    });
}

/// **A slow operation answers, late; a held one when it is let go**, and not
/// before.
#[test]
fn an_operation_is_slow_or_held_until_it_is_let_go() {
    on_each("faultslow", |s| {
        assert!(commits(&stocks(s, "a", 3, "i-1")));
        plants(s, "a", STOCK_READ, "delay=300");
        let at = Instant::now();
        assert_eq!(shows(s, "/shelf/tea", "a"), "3");
        assert!(at.elapsed() >= Duration::from_millis(300), "it waited");
        plants(s, "a", STOCK_READ, "hold");
        std::thread::scope(|scope| {
            let (sent, answered) = std::sync::mpsc::channel();
            scope.spawn(move || sent.send(shows(s, "/shelf/tea", "a")));
            let early = answered.recv_timeout(Duration::from_millis(400));
            assert!(early.is_err(), "it is held: {early:?}");
            plants(s, "a", STOCK_READ, "release");
            let late = answered.recv_timeout(Duration::from_secs(5));
            assert_eq!(late.as_deref(), Ok("3"), "and let go");
        });
    });
}

/// **What nothing could meet is refused**, so that no test passes for it.
#[test]
fn a_fault_that_nothing_could_meet_is_refused() {
    let (_dir, out) = built();
    let s = Server::from_build(out.clone(), out).asserted("served");
    for (operation, how, why) in [
        ("pw:tables/stock#gte", "fail", "no component of this build"),
        ("", "fail", "no component of this build"),
        (STOCK_READ, "break", "`how` is"),
        (STOCK_READ, "delay=soon", "milliseconds"),
        (STOCK_READ, "delay=10001", "at most"),
        (STOCK_READ, "fail&times=some", "`times` is"),
        (STOCK_READ, "fail&times=0", "`times` is"),
        (ASKED_ONLY, "fail", "no component of this build"),
    ] {
        let said = planted(&s, "a", operation, how);
        assert!(
            said.starts_with("HTTP/1.1 400"),
            "{operation} {how}: {said}"
        );
        assert!(said.contains(why), "{operation} {how}: {said}");
    }
    assert!(!s.faults.any("a"), "nothing was planted");
}

/// **A command that is held holds its turn**: another session's waits behind it, and
/// goes on once it is let go. Neither is lost.
#[test]
fn a_held_command_holds_its_turn() {
    on_each("faultturn", |s| {
        plants(s, "a", STOCK_WRITE, "hold");
        std::thread::scope(|scope| {
            let held = scope.spawn(|| stocks(s, "a", 3, "i-1"));
            std::thread::sleep(Duration::from_millis(300));
            let (sent, answered) = std::sync::mpsc::channel();
            scope.spawn(move || sent.send(commits(&stocks(s, "b", 5, "i-2"))));
            let early = answered.recv_timeout(Duration::from_millis(400));
            assert!(early.is_err(), "it waits its turn: {early:?}");
            plants(s, "a", STOCK_WRITE, "release");
            assert!(held.join().is_ok_and(|ran| commits(&ran)));
            let late = answered.recv_timeout(Duration::from_secs(5));
            assert_eq!(late, Ok(true), "and has it");
        });
        assert_eq!(shows(s, "/shelf/tea", "c"), "5");
    });
}
