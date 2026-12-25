//! **A program's declared uploads, claimed by its own commands through the
//! server** (ADR-0440, L5b): an image a reader attaches over HTTP is claimed
//! and published by a compiled command, committed with the row that names it
//! in the command's own transaction, and served from the layer's generation
//! storage; a command that discards ends its lease; a commit that keeps
//! nothing gives the lease back; a row's last removal stops the image being
//! served. Each on memory and on PostgreSQL, through the same contract.

use super::tables::Asserted;
use super::uploads::{attach, exchange, get, split};
use super::*;

pub(super) const IMAGE: &str = r#"module PostImage
upload PostImage
    route "/uploads/post-image"
    serves "/images"
    max_bytes 5_000_000
    types png, jpeg
    max_width 4096
    max_height 4096
"#;

const ASSETS: &str = r#"module Assets
import PostImage
type Item = Item { id: Int, image: Option<PostImage.Ref>, alt: String }
table Assets
    row Item
    key id
    bounded 100
    asset image from PostImage
    written by anyone
"#;

const DATA: &str = r#"module AssetData
import PostImage
import Assets
source AssetData
    holds PostImage, Assets
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;

const APP: &str = r#"module photos.app
import PostImage
import Assets
import Assets.{ Item }
import context.{ current_session }
import capability.{ Session, SessionId }
opaque type InteractionId = String
command Keep(id: Int, alt: String) -> Result<Int,PostImage.Error>
    requires Anyone
    idempotent_by InteractionId
    invalidates Attached(current_session()), Image(id)
    transaction serializable
{
    let claim = PostImage.claim(current_session())?
    let image = PostImage.publish(current_session(),claim)?
    let saved = Assets.put(Item { id: id, image: Some(image), alt: alt })
    Ok(id)
}
command Drop() -> Result<PostImage.Attached,PostImage.Error>
    requires Anyone
    idempotent_by InteractionId
    invalidates Attached(current_session())
    transaction serializable
{
    let claim = PostImage.claim(current_session())?
    PostImage.discard(current_session(),claim)
}
command Remove(id: Int) -> ()
    requires Anyone
    idempotent_by InteractionId
    invalidates Image(id)
    transaction serializable
{
    Assets.delete(id)
}
session query Attached(session: Session<SessionId>) -> List<PostImage.Attached>
    freshness 0.seconds
    consistency read_your_writes
    cache private
    key session
    concurrency one_per_key
    on_key_change cancel
    timeout 2.seconds
{
    PostImage.attached(session)
}
public query Image(id: Int) -> Option<PostImage.Ref>
    freshness 0.seconds
    consistency snapshot
    cache shared
    key id
    concurrency one_per_key
    on_key_change cancel
    timeout 2.seconds
{
    match Assets.get(id) { Some(item) => item.image, None => None }
}
"#;

pub(super) fn built() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(
        &[],
        &[
            ("PostImage.pw", IMAGE),
            ("Assets.pw", ASSETS),
            ("AssetData.pw", DATA),
            ("app.pw", APP),
        ],
    )
}

/// The program served from memory.
fn on_memory(out: &std::path::Path) -> Server {
    Server::from_build(out.to_path_buf(), out.to_path_buf()).asserted("served from memory")
}

/// A reader's image, as a camera wrote it.
pub(super) fn png() -> Vec<u8> {
    crate::uploads::tests::png(6, 4)
}

fn keep(s: &Server, session: &str, id: i64, interaction: &str) -> Answered {
    s.command_answer(
        "photos.app.Keep",
        session,
        &[serde_json::json!(id), serde_json::json!("a picture")],
        Some(interaction),
    )
    .asserted("Keep answered")
}

/// The reference row `id` keeps, as the program reads it. A read of
/// another shape fails at an assertion here, as the strict producer counts
/// a kill (G4's review, L4: a `panic!` arm was no kill's site).
fn image_of(s: &Server, id: i64) -> Option<(String, String)> {
    let read = read_image(s, id);
    assert!(read.is_ok(), "{read:?}");
    read.ok().flatten()
}

fn read_image(s: &Server, id: i64) -> Result<Option<(String, String)>, String> {
    match s.query("photos.app.Image", "anyone", &[Val::S64(id)]) {
        Ok(Val::Option(Some(found))) => match *found {
            Val::Record(fields) => {
                let field = |name: &str| {
                    fields
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, v)| v.clone())
                };
                let key = match field("key") {
                    Some(Val::String(key)) => key,
                    other => return Err(format!("a reference's key: {other:?}")),
                };
                let kind = match field("kind") {
                    Some(Val::Variant(kind, None)) => kind,
                    other => return Err(format!("a reference's kind: {other:?}")),
                };
                Ok(Some((key, kind)))
            }
            other => Err(format!("a reference: {other:?}")),
        },
        Ok(Val::Option(None)) => Ok(None),
        other => Err(format!("the Image query: {other:?}")),
    }
}

/// A `GET` of `path` with `extra` headers, its head and body.
pub(super) fn get_with(s: &Server, path: &str, extra: &str) -> (String, Vec<u8>) {
    split(&exchange(
        s,
        format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:1\r\nCookie: pw-session=anyone\r\n{extra}\r\n"
        )
        .as_bytes(),
    ))
}

pub(super) fn etag(head: &str) -> Option<String> {
    head.lines()
        .find_map(|line| line.strip_prefix("etag: "))
        .map(str::to_string)
}

/// **A claimed image is committed with its row, and served**: attached over
/// HTTP, claimed and published by `Keep`, its row naming it; served whole
/// as the layer keeps it, its `ETag` answered `304`; the lease taken, so a
/// second `Keep` claims nothing; the interaction sent again answered as it
/// was, and nothing run again.
fn claimed_image_is_committed_and_served(s: &Server) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let kept = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-1"),
    );
    // Committed, said here (the review of a7c3377b: a helper's `asserted`
    // caught a refused commit first, which is no rule of this test's).
    assert!(matches!(&kept, Ok(answer) if answer.committed), "{kept:?}");
    let Ok(kept) = kept else {
        unreachable!("asserted above")
    };
    // Its claim applied: the lease taken, nothing left pending.
    let leases = s.uploads.leases().expect("staged leases");
    assert!(
        leases.pending_attempts(10).expect("pending").is_empty(),
        "applied"
    );
    let (key, kind) = image_of(s, 1).asserted_some("the row names its image");
    let (head, body) = get(s, &format!("/images/{key}.{kind}"));
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert_eq!(
        crate::blob::BlobKey::of(&body).hex(),
        key,
        "the image whole"
    );
    let tag = etag(&head).expect("an ETag");
    let (again, _) = get_with(
        s,
        &format!("/images/{key}.{kind}"),
        &format!("If-None-Match: {tag}\r\n"),
    );
    assert!(again.starts_with("http/1.1 304"), "{again}");
    // Its lease is taken: no second image to claim.
    let second = keep(s, "reader", 2, "keep-2");
    assert!(!second.committed, "{second:?}");
    assert!(image_of(s, 2).is_none());
    // The first interaction, sent again, is answered as it was.
    let retried = keep(s, "reader", 1, "keep-1");
    assert_eq!(retried, kept);
    assert_eq!(image_of(s, 1).map(|(k, _)| k), Some(key));
    // And its durable record answers so, not this host's cache of it: what
    // another host, or this one restarted, is answered from (the review of
    // a7c3377b: a retry on one host is its cache's).
    let args = [serde_json::json!(1), serde_json::json!("a picture")];
    let (record, _, sent) = s.receipt_keys("reader", "photos.app.Keep", "keep-1", &args);
    let recorded = s.recalled_interaction(&record).asserted("the record read");
    assert!(
        matches!(&recorded, Some((first, _)) if *first == sent),
        "{recorded:?}"
    );
    let answer = recorded.map(|(_, answer)| answer).unwrap_or_default();
    assert_eq!(Answered::from_browser_receipt(&answer).ok(), Some(kept));
}

/// **A discard ends the lease, and its command's record is kept**: `Drop`
/// claims and discards, writing no row, and commits all the same, so its
/// lease is gone and the interaction sent again is answered from its record.
fn a_discard_ends_the_lease_and_keeps_its_record(s: &Server) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let dropped = s
        .command_answer("photos.app.Drop", "reader", &[], Some("drop-1"))
        .asserted("Drop answered");
    assert!(dropped.committed, "{dropped:?}");
    // Ended, neither held nor pending.
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert!(
        leases.pending_attempts(10).asserted("pending").is_empty(),
        "ended, not held"
    );
    // Nothing left to claim.
    let kept = keep(s, "reader", 1, "keep-after-drop");
    assert!(!kept.committed, "{kept:?}");
    let again = s
        .command_answer("photos.app.Drop", "reader", &[], Some("drop-1"))
        .asserted("Drop answered again");
    assert_eq!(again, dropped);
    // Its lease ended, the session stages another image.
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "another image staged"
    );
}

/// **An image no row names any more is not served**: its row removed, the
/// image's address answers `404`.
fn a_removed_rows_image_is_not_served(s: &Server) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    assert!(keep(s, "reader", 1, "keep-1").committed);
    let (key, kind) = image_of(s, 1).asserted_some("the row names its image");
    let removed = s
        .command_answer(
            "photos.app.Remove",
            "reader",
            &[serde_json::json!(1)],
            Some("remove-1"),
        )
        .asserted("Remove answered");
    assert!(removed.committed, "{removed:?}");
    assert!(image_of(s, 1).is_none());
    let (head, _) = get(s, &format!("/images/{key}.{kind}"));
    assert!(head.starts_with("http/1.1 404"), "{head}");
}

/// **A commit that keeps nothing gives its claim back**: `fail` makes the
/// next commit refuse; the lease is the reader's again, and the next `Keep`
/// commits it.
fn a_refused_commit_gives_its_claim_back(s: &Server, fail: impl FnOnce(&Server)) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    fail(s);
    let refused = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-refused"),
    );
    // Refused, on either layer: its rows were never published, so it kept
    // nothing, and its claim is given back (memory answered "unknown" until
    // ADR-0440's asset contract suite, 2026-11-17, though a commit that
    // fails before its publication rolls back whole).
    assert!(
        matches!(&refused, Ok(answer) if !answer.committed),
        "{refused:?}"
    );
    assert!(image_of(s, 1).is_none());
    let kept = keep(s, "reader", 1, "keep-again");
    assert!(kept.committed, "the lease was given back: {kept:?}");
    assert!(image_of(s, 1).is_some());
}

#[test]
fn a_claimed_image_is_committed_and_served_in_memory() {
    let (_dir, out) = built();
    claimed_image_is_committed_and_served(&on_memory(&out));
}

#[test]
fn a_claimed_image_is_committed_and_served_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_served");
    let (_dir, out) = built();
    claimed_image_is_committed_and_served(&super::tables_pg::serve(&out, &schema));
}

#[test]
fn a_discard_ends_the_lease_and_keeps_its_record_in_memory() {
    let (_dir, out) = built();
    a_discard_ends_the_lease_and_keeps_its_record(&on_memory(&out));
}

#[test]
fn a_discard_ends_the_lease_and_keeps_its_record_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_discard");
    let (_dir, out) = built();
    a_discard_ends_the_lease_and_keeps_its_record(&super::tables_pg::serve(&out, &schema));
}

#[test]
fn a_removed_rows_image_is_not_served_in_memory() {
    let (_dir, out) = built();
    a_removed_rows_image_is_not_served(&on_memory(&out));
}

#[test]
fn a_removed_rows_image_is_not_served_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_removed");
    let (_dir, out) = built();
    a_removed_rows_image_is_not_served(&super::tables_pg::serve(&out, &schema));
}

#[test]
fn a_refused_commit_gives_its_claim_back_in_memory() {
    let (_dir, out) = built();
    a_refused_commit_gives_its_claim_back(&on_memory(&out), |s| {
        *s.before_commit.lock().unwrap() = Some(Box::new(|_| {
            crate::tables::FAIL_NEXT_PUBLISH.with(|fail| fail.set(true));
        }));
    });
}

#[test]
fn a_refused_commit_gives_its_claim_back_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_refused");
    let (_dir, out) = built();
    let served = super::tables_pg::serve(&out, &schema);
    a_refused_commit_gives_its_claim_back(&served, |_| {
        // The next insert refused at its commit, once: counted by a
        // sequence, which no rollback takes back.
        schema.sql("CREATE SEQUENCE refusals; CREATE FUNCTION refuse_once() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF nextval(quote_ident(TG_TABLE_SCHEMA) || '.refusals') = 1 THEN RAISE EXCEPTION 'fixture refuses commit'; END IF; RETURN NULL; END $$; CREATE CONSTRAINT TRIGGER refuse_once AFTER INSERT ON \"Assets\" DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION refuse_once()").asserted("refusal installed");
    });
}

/// The program on PostgreSQL behind a proxy that loses the next COMMIT's
/// answer once armed (`before_forward`: before the database sees it).
fn behind_a_losing_proxy(
    schema: &super::tables_pg::Schema,
    out: &std::path::Path,
    before_forward: bool,
) -> (super::tables_pg::LosingProxy, Server) {
    let url = super::tables_pg::database().asserted_some("a database");
    let proxy = super::tables_pg::LosingProxy::start(&url);
    let mut database = schema.database();
    database.url = proxy.url(&database.url);
    let s = super::tables_pg::served_on(out, &database);
    proxy
        .before_forward
        .store(before_forward, std::sync::atomic::Ordering::SeqCst);
    let armed = proxy.armed.clone();
    *s.before_commit.lock().unwrap() = Some(Box::new(move |_| {
        armed.store(true, std::sync::atomic::Ordering::SeqCst);
    }));
    (proxy, s)
}

trait AssertedSome<T> {
    fn asserted_some(self, why: &str) -> T;
}
impl<T> AssertedSome<T> for Option<T> {
    fn asserted_some(self, why: &str) -> T {
        assert!(self.is_some(), "{why}");
        match self {
            Some(value) => value,
            None => unreachable!(),
        }
    }
}

/// **A commit whose answer was lost settles its claim from its own
/// receipt** (ADR-0440, L5b): the COMMIT landed and its answer was lost;
/// once the command holds nothing, the host reads the attempt's raw receipt
/// under the reacquired namespace lock, finds its own nonce and applies the
/// claim. The command is answered committed, the image served, the lease
/// taken, and nothing left pending.
#[test]
fn a_lost_commit_answer_settles_its_claim_from_its_receipt_on_postgresql() {
    if super::tables_pg::database().is_none() {
        return;
    }
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(
        &super::tables_pg::database().asserted_some("a database"),
        "bridge_lost",
    );
    let (proxy, s) = behind_a_losing_proxy(&schema, &out, false);
    assert!(
        attach(&s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let landed = keep(&s, "reader", 1, "keep-lost");
    assert_eq!(
        proxy.lost.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the answer lost"
    );
    assert!(landed.committed, "{landed:?}");
    let (key, kind) = image_of(&s, 1).asserted_some("the row names its image");
    let (head, _) = get(&s, &format!("/images/{key}.{kind}"));
    assert!(head.starts_with("http/1.1 200"), "{head}");
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert!(
        leases.pending_attempts(10).asserted("pending").is_empty(),
        "applied"
    );
    assert!(
        !keep(&s, "reader", 2, "keep-after").committed,
        "the lease was taken"
    );
}

/// **A commit that never reached the database holds its claim** (ADR-0440,
/// L5b: absence is never rollback): its COMMIT dropped before the database
/// saw it, the attempt's receipt is absent, which proves nothing (another
/// host may have pruned a committed one), so the claim stays held and
/// pending, and the lease is neither given back nor taken.
#[test]
fn a_commit_that_never_arrived_holds_its_claim_on_postgresql() {
    if super::tables_pg::database().is_none() {
        return;
    }
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(
        &super::tables_pg::database().asserted_some("a database"),
        "bridge_never",
    );
    let (_proxy, s) = behind_a_losing_proxy(&schema, &out, true);
    assert!(
        attach(&s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let unknown = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-never"),
    );
    assert!(
        !matches!(&unknown, Ok(answer) if answer.committed),
        "{unknown:?}"
    );
    assert!(image_of(&s, 1).is_none(), "nothing committed");
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert_eq!(
        leases.pending_attempts(10).asserted("pending").len(),
        1,
        "held"
    );
    assert!(
        leases.due_attempts(10).asserted("due").is_empty(),
        "inspected once, for good"
    );
    // Held, not given back: a second Keep claims nothing.
    assert!(!keep(&s, "reader", 2, "keep-held").committed);
}

// ---------------------------------------------------------------------------
// The tests owed before L5b's landing (ADR-0440): another attempt's record
// first, an equal-clock retry by another host, a reconcile the namespace lock
// delayed, a rotated reader, a foreign declaration and a keep that fails. A
// live generation's corrupt bytes are the asset contract suite's since
// 2026-11-17, on each layer (`changed_bytes_are_answered_503_before_any_304`).

/// A second image, other than [`png`]'s, so two leases are told apart by
/// what their rows name.
fn other_png() -> Vec<u8> {
    crate::uploads::tests::png(5, 3)
}

/// The program on PostgreSQL on two hosts of one schema, the second shared
/// so that a hook of the first's can run it.
fn two_hosts(
    schema: &super::tables_pg::Schema,
    out: &std::path::Path,
) -> (Server, std::sync::Arc<Server>) {
    (
        super::tables_pg::serve(out, schema),
        std::sync::Arc::new(super::tables_pg::serve(out, schema)),
    )
}

/// **A commit another attempt's record answered first gives its claim
/// back** (ADR-0440, L5b: `Recorded` before the `COMMIT` is a known
/// non-commit of this transaction). Host A's `Keep` finds no record of its
/// interaction; before its authority, host B commits the same interaction
/// with its own lease. A claims and publishes its own, finds B's record at
/// its commit and keeps nothing, and is answered from B's record. A's lease
/// is the reader's again; B's is taken.
#[test]
fn a_commit_another_attempt_recorded_first_gives_its_claim_back_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(&url, "bridge_recorded");
    let (a, b) = two_hosts(&schema, &out);
    assert!(
        attach(&a, "reader", &png()).contains(" 303 "),
        "staged on A"
    );
    assert!(
        attach(&b, "reader", &other_png()).contains(" 303 "),
        "staged on B"
    );
    let first: std::sync::Arc<std::sync::Mutex<Option<Answered>>> = Default::default();
    let (into, other) = (std::sync::Arc::clone(&first), std::sync::Arc::clone(&b));
    *a.before_command_authority.lock().unwrap() = Some(Box::new(move |_| {
        *into.lock().unwrap() = Some(keep(&other, "reader", 1, "keep-1"));
    }));
    let answered = keep(&a, "reader", 1, "keep-1");
    let first = first
        .lock()
        .unwrap()
        .take()
        .asserted_some("B committed first");
    assert!(first.committed, "{first:?}");
    assert_eq!(answered, first, "A is answered from B's record");
    let leases = a.uploads.leases().asserted_some("A's leases");
    assert!(
        leases.pending_attempts(10).asserted("pending").is_empty(),
        "A's claim settled"
    );
    let (theirs, _) = image_of(&a, 1).asserted_some("row 1 names B's image");
    assert!(
        keep(&a, "reader", 2, "keep-2").committed,
        "A's lease given back"
    );
    let (ours, _) = image_of(&a, 2).asserted_some("row 2 names A's image");
    assert_ne!(ours, theirs, "each host's own image");
    assert!(
        !keep(&b, "reader", 3, "keep-3").committed,
        "B's lease taken"
    );
}

/// **Another attempt's receipt, this attempt's own but for its nonce,
/// settles nothing** (ADR-0440, L5b: a key, a sent body, a deterministic
/// answer and a millisecond name the interaction, never the attempt). Both
/// hosts read one instant. Host A's `Keep` loses its `COMMIT` before the
/// database sees it, so A rolled back. Before A inspects its own receipt,
/// host B retries the interaction with its own lease and commits: B's
/// receipt is what A's would have been in all but its nonce. A holds its
/// claim for good, neither applied nor given back, and answers the
/// interaction from B's receipt.
#[test]
fn another_attempts_receipt_alike_but_for_its_nonce_settles_nothing_on_postgresql() {
    if super::tables_pg::database().is_none() {
        return;
    }
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(
        &super::tables_pg::database().asserted_some("a database"),
        "bridge_equal_clock",
    );
    let (proxy, a) = behind_a_losing_proxy(&schema, &out, true);
    let b = std::sync::Arc::new(super::tables_pg::serve(&out, &schema));
    let instant = a.now();
    *a.frozen_now.lock().unwrap() = Some(instant);
    *b.frozen_now.lock().unwrap() = Some(instant);
    assert!(
        attach(&a, "reader", &png()).contains(" 303 "),
        "staged on A"
    );
    assert!(
        attach(&b, "reader", &other_png()).contains(" 303 "),
        "staged on B"
    );
    let retried: std::sync::Arc<std::sync::Mutex<Option<Answered>>> = Default::default();
    let (into, other) = (std::sync::Arc::clone(&retried), std::sync::Arc::clone(&b));
    *a.before_upload_inspection.lock().unwrap() = Some(Box::new(move |_| {
        *into.lock().unwrap() = Some(keep(&other, "reader", 1, "keep-1"));
    }));
    let answered = a.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-1"),
    );
    assert_eq!(
        proxy.lost.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "A's COMMIT dropped"
    );
    let retried = retried.lock().unwrap().take().asserted_some("B retried");
    assert!(retried.committed, "{retried:?}");
    assert_eq!(
        answered.as_ref().ok(),
        Some(&retried),
        "A answers the interaction from B's receipt: {answered:?}"
    );
    let leases = a.uploads.leases().asserted_some("A's leases");
    let pending = leases.pending_attempts(10).asserted("pending");
    assert_eq!(pending.len(), 1, "A's claim held");
    assert!(
        leases.due_attempts(10).asserted("due").is_empty(),
        "for good: its inspection was made"
    );
    // B's receipt is what A's own would have been, but for its nonce.
    let proof = pending[0].proof();
    let kept = a
        .data
        .upload_receipt(&proof.key)
        .asserted("the receipt read")
        .asserted_some("B's receipt");
    assert_eq!(
        (&kept.sent, kept.at_ms),
        (&proof.sent, proof.at_ms),
        "one sent body, one millisecond"
    );
    assert_ne!(kept.answer, proof.answer, "two nonces");
    assert_eq!(
        Answered::from_kept(&kept.answer),
        Answered::from_kept(&proof.answer),
        "one answer"
    );
    // Held, neither given back nor taken twice.
    assert!(!keep(&a, "reader", 2, "keep-2").committed, "A's lease held");
    assert!(image_of(&a, 1).is_some(), "row 1, B's");
    assert!(
        !keep(&b, "reader", 3, "keep-3").committed,
        "B's lease taken"
    );
}

/// The advisory lock an upload namespace's lifetime is held by, as
/// `pw_table_postgres` derives it: FNV-1a of `pw_upload_lifetime:<hex>`.
fn namespace_lock(schema: &super::tables_pg::Schema) -> i64 {
    let recorded = schema.texts("SELECT namespace FROM pw_asset_namespace");
    assert_eq!(recorded.len(), 1, "one recorded namespace: {recorded:?}");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("pw_upload_lifetime:{}", recorded[0]).as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    i64::from_ne_bytes(h.to_ne_bytes())
}

/// **The upload namespace's lock, held by a session of the test's own** from
/// the host's first inspection of its own receipt until [`Self::given_back`].
struct NamespaceLock {
    key: i64,
    holder: std::sync::Arc<std::sync::Mutex<Option<postgres::Client>>>,
}

impl NamespaceLock {
    fn held_at_inspection(s: &Server, schema: &super::tables_pg::Schema) -> NamespaceLock {
        let key = namespace_lock(schema);
        let holder: std::sync::Arc<std::sync::Mutex<Option<postgres::Client>>> = Default::default();
        let (into, at) = (std::sync::Arc::clone(&holder), schema.database().url);
        *s.before_upload_inspection.lock().unwrap() = Some(Box::new(move |_| {
            let mut held =
                postgres::Client::connect(&at, postgres::NoTls).asserted("a session of the test's");
            held.query_one("SELECT pg_advisory_lock($1)", &[&key])
                .asserted("the namespace's lock held");
            *into.lock().unwrap() = Some(held);
        }));
        NamespaceLock { key, holder }
    }

    fn given_back(&self) {
        let mut held = self
            .holder
            .lock()
            .unwrap()
            .take()
            .asserted_some("the lock held");
        held.query_one("SELECT pg_advisory_unlock($1)", &[&self.key])
            .asserted("the lock given back");
    }
}

/// **A reconcile the namespace lock delayed is made at the next pass**
/// (ADR-0440, L5b). A's `COMMIT` lands and its answer is lost. While A
/// inspects its own receipt another session holds the upload namespace's
/// lock, so the inspection waits out its five seconds and is not made: the
/// claim stays held and due, though the command is answered from its own
/// receipt. The lock given back, the host's periodic pass reads the
/// receipt, finds its own nonce and applies the claim.
#[test]
fn a_reconcile_the_namespace_lock_delayed_is_made_at_the_next_pass_on_postgresql() {
    if super::tables_pg::database().is_none() {
        return;
    }
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(
        &super::tables_pg::database().asserted_some("a database"),
        "bridge_delayed",
    );
    let (proxy, s) = behind_a_losing_proxy(&schema, &out, false);
    assert!(
        attach(&s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let lock = NamespaceLock::held_at_inspection(&s, &schema);
    let landed = keep(&s, "reader", 1, "keep-delayed");
    assert_eq!(
        proxy.lost.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the answer lost"
    );
    assert!(
        landed.committed,
        "answered from its own receipt: {landed:?}"
    );
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert_eq!(
        leases.pending_attempts(10).asserted("pending").len(),
        1,
        "held while the lock is"
    );
    assert_eq!(
        leases.due_attempts(10).asserted("due").len(),
        1,
        "and due again"
    );
    lock.given_back();
    s.run_due();
    assert!(
        leases.pending_attempts(10).asserted("pending").is_empty(),
        "applied at the next pass"
    );
    let (image, kind) = image_of(&s, 1).asserted_some("the row names its image");
    let (head, _) = get(&s, &format!("/images/{image}.{kind}"));
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert!(
        !keep(&s, "reader", 2, "keep-after").committed,
        "the lease taken"
    );
}

/// What `session`'s page is shown of its PostImage lease: how many.
fn attached(s: &Server, session: &str) -> usize {
    match s.query(
        "photos.app.Attached",
        session,
        &[Val::String(crate::identity::session_handle(session))],
    ) {
        Ok(Val::List(shown)) => shown.len(),
        other => panic!("the Attached query: {other:?}"),
    }
}

/// **A lease is its reader's: a reader rotated since staging claims
/// nothing** (ADR-0440, L5b: a claim keeps its declaration's, its reader's
/// and its lease's identity). Staged as the session's guest; the session
/// then signs in, and its reader is the account: the page is shown none,
/// and `Keep` finds no lease of its reader's and commits nothing. Staged
/// again, as the account, the lease is the account's.
fn a_rotated_reader_claims_nothing_staged_before_it(s: &Server) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "staged as the guest"
    );
    assert_eq!(attached(s, "reader"), 1, "shown to the guest");
    s.identity.signed_in_for_test("reader", "u-ada", "Ada");
    assert_eq!(attached(s, "reader"), 0, "the account is shown none");
    let rotated = keep(s, "reader", 1, "keep-rotated");
    assert!(!rotated.committed, "{rotated:?}");
    assert!(image_of(s, 1).is_none());
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "staged as the account"
    );
    assert_eq!(attached(s, "reader"), 1, "shown to the account");
    assert!(
        keep(s, "reader", 2, "keep-account").committed,
        "its own lease"
    );
    assert!(image_of(s, 2).is_some());
}

#[test]
fn a_rotated_reader_claims_nothing_staged_before_it_in_memory() {
    let (_dir, out) = built();
    a_rotated_reader_claims_nothing_staged_before_it(&on_memory(&out));
}

#[test]
fn a_rotated_reader_claims_nothing_staged_before_it_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_rotated");
    let (_dir, out) = built();
    a_rotated_reader_claims_nothing_staged_before_it(&super::tables_pg::serve(&out, &schema));
}

const AVATAR: &str = r#"module Avatar
upload Avatar
    route "/uploads/avatar"
    serves "/avatars"
    max_bytes 5_000_000
    types png, jpeg
    max_width 4096
    max_height 4096
"#;

const PROFILES: &str = r#"module Profiles
import Avatar
type Profile = Profile { id: Int, avatar: Option<Avatar.Ref> }
table Profiles
    row Profile
    key id
    bounded 100
    asset avatar from Avatar
    written by anyone
"#;

const BOTH_DATA: &str = r#"module AssetData
import PostImage
import Avatar
import Assets
import Profiles
source AssetData
    holds PostImage, Avatar, Assets, Profiles
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;

const AVATARS: &str = r#"module photos.avatars
import Avatar
import Profiles
import Profiles.{ Profile }
import context.{ current_session }
opaque type InteractionId = String
command SetAvatar(id: Int) -> Result<Int,Avatar.Error>
    requires Anyone
    idempotent_by InteractionId
    transaction serializable
{
    let claim = Avatar.claim(current_session())?
    let avatar = Avatar.publish(current_session(),claim)?
    let saved = Profiles.put(Profile { id: id, avatar: Some(avatar) })
    Ok(id)
}
"#;

/// The program with a second upload, Avatar, kept by its own table.
fn built_with_avatars() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(
        &[],
        &[
            ("PostImage.pw", IMAGE),
            ("Avatar.pw", AVATAR),
            ("Assets.pw", ASSETS),
            ("Profiles.pw", PROFILES),
            ("AssetData.pw", BOTH_DATA),
            ("app.pw", APP),
            ("avatars.pw", AVATARS),
        ],
    )
}

/// A form attaching `file` at `route`, as [`attach`] posts one at
/// PostImage's.
fn attach_at(s: &Server, session: &str, route: &str, file: &[u8]) -> String {
    let (content_type, body) = crate::uploads::tests::form(file, "photo.png", "image/png");
    let mut request = format!(
        "POST {route} HTTP/1.1\r\nHost: 127.0.0.1:1\r\nCookie: pw-session={session}\r\n\
         Origin: http://127.0.0.1:1\r\nSec-Fetch-Site: same-origin\r\nReferer: http://127.0.0.1:1/\r\n\
         Content-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend(body);
    split(&exchange(s, &request)).0
}

/// **A claim through one declaration finds no other's lease** (ADR-0440,
/// L5b: staging keys a lease by its session and its declaration). An avatar
/// staged at Avatar's route; `Keep` claims through PostImage, finds none
/// and commits nothing; the avatar's lease is untouched, and `SetAvatar`
/// claims it through its own declaration.
fn a_claim_through_one_declaration_finds_no_others_lease(s: &Server) {
    assert!(
        attach_at(s, "reader", "/uploads/avatar", &png()).contains(" 303 "),
        "an avatar staged"
    );
    let foreign = keep(s, "reader", 1, "keep-foreign");
    assert!(!foreign.committed, "{foreign:?}");
    assert!(image_of(s, 1).is_none());
    let set = s
        .command_answer(
            "photos.avatars.SetAvatar",
            "reader",
            &[serde_json::json!(1)],
            Some("avatar-1"),
        )
        .asserted("SetAvatar answered");
    assert!(set.committed, "its own declaration claims it: {set:?}");
}

#[test]
fn a_claim_through_one_declaration_finds_no_others_lease_in_memory() {
    let (_dir, out) = built_with_avatars();
    a_claim_through_one_declaration_finds_no_others_lease(&on_memory(&out));
}

#[test]
fn a_claim_through_one_declaration_finds_no_others_lease_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_foreign");
    let (_dir, out) = built_with_avatars();
    a_claim_through_one_declaration_finds_no_others_lease(&super::tables_pg::serve(&out, &schema));
}

/// The files under `root` named `key`: a generation's bytes, where
/// LocalBlobs keeps them (`.generic/<namespace>/generations/<generation>`).
pub(super) fn generation_files(root: &std::path::Path, key: &str) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.file_name().is_some_and(|name| name == key) {
                found.push(path);
            }
        }
    }
    found
}

/// **A keep that fails keeps nothing and gives its claim back** (ADR-0440,
/// L5b): `fail` makes the next keep of a new generation's bytes fail, so the
/// commit keeps nothing; `mend` lets bytes be kept again. The lease is the
/// reader's again, and the next `Keep` commits it.
fn a_failed_keep_gives_its_claim_back(s: &Server, fail: impl FnOnce(&Server), mend: impl FnOnce()) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    fail(s);
    let failed = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-failed"),
    );
    mend();
    // Refused, on either layer: the keep failed before its rows were
    // published, so nothing was kept (ADR-0440's asset contract suite).
    assert!(
        matches!(&failed, Ok(answer) if !answer.committed),
        "{failed:?}"
    );
    assert!(image_of(s, 1).is_none(), "nothing kept");
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert!(
        leases.pending_attempts(10).asserted("pending").is_empty(),
        "nothing pending"
    );
    let kept = keep(s, "reader", 1, "keep-again");
    assert!(kept.committed, "the lease was given back: {kept:?}");
    assert!(image_of(s, 1).is_some());
}

#[test]
fn a_keep_that_fails_gives_its_claim_back_in_memory() {
    let (_dir, out) = built();
    a_failed_keep_gives_its_claim_back(
        &on_memory(&out),
        |s| {
            *s.before_commit.lock().unwrap() = Some(Box::new(|_| {
                crate::tables::FAIL_NEXT_KEEP.with(|fail| fail.set(true));
            }));
        },
        || (),
    );
}

/// The keep fails as a deployment's storage would: its generations
/// directory, where each new generation's own is made, takes no new one, its
/// mode made read-only. The namespace is still whole, so nothing before the
/// keep fails; a probe holds that the mode binds whoever runs the tests (not
/// root).
#[test]
fn a_keep_that_fails_gives_its_claim_back_on_postgresql() {
    use std::os::unix::fs::PermissionsExt;
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(&url, "bridge_keep_fails");
    let s = super::tables_pg::serve(&out, &schema);
    let namespaces: Vec<std::path::PathBuf> =
        std::fs::read_dir(schema.database().blobs.join(".generic"))
            .asserted("the deployment's namespaces")
            .flatten()
            .map(|entry| entry.path())
            .collect();
    assert_eq!(namespaces.len(), 1, "one namespace: {namespaces:?}");
    let generations = namespaces[0].join("generations");
    let (shut, open) = (generations.clone(), generations);
    a_failed_keep_gives_its_claim_back(
        &s,
        move |_| {
            std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o555))
                .asserted("the generations made read-only");
            let probe = shut.join("probe");
            let refused = std::fs::create_dir(&probe).is_err();
            let _ = std::fs::remove_dir(&probe);
            assert!(
                refused,
                "the generations take no new directory: the tests run as a user their mode binds, not root"
            );
        },
        move || {
            std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755))
                .asserted("the generations writable again");
        },
    );
}

/// **A claiming commit its ledger refuses before its `COMMIT` is answered
/// refused** (ADR-0440, L5b; the review of a7c3377b). The host's ledger is
/// as full as its proof budget, so `begin_commit` refuses to hold another
/// attempt and no `COMMIT` is sent. Until then the host answered such a
/// command unknown, and kept that answer for its interaction. Its lease is
/// the reader's again, and once the ledger has room, the next `Keep`
/// commits it. The ledger's other refusal, a claim left with no
/// disposition, is the compiler's (PW2005: an affine claim not consumed on
/// every path).
fn a_commit_its_ledger_refuses_is_answered_refused(s: &Server) {
    assert!(
        attach(s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let leases = s.uploads.leases().asserted_some("staged leases");
    leases.proofs_full_for_test(true);
    let refused = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-full"),
    );
    leases.proofs_full_for_test(false);
    assert!(
        matches!(&refused, Ok(answer) if !answer.committed
            && answer.why.as_deref().is_some_and(|why| why.contains("waiting for commit confirmation"))),
        "refused, not unknown: {refused:?}"
    );
    assert!(image_of(s, 1).is_none(), "nothing committed");
    assert!(
        keep(s, "reader", 1, "keep-with-room").committed,
        "the lease was given back"
    );
}

#[test]
fn a_commit_its_ledger_refuses_is_answered_refused_in_memory() {
    let (_dir, out) = built();
    a_commit_its_ledger_refuses_is_answered_refused(&on_memory(&out));
}

#[test]
fn a_commit_its_ledger_refuses_is_answered_refused_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_full");
    let (_dir, out) = built();
    a_commit_its_ledger_refuses_is_answered_refused(&super::tables_pg::serve(&out, &schema));
}

/// **The periodic pass holds for good a claim whose receipt it finds
/// absent** (ADR-0440, L5b: absence is never rollback; the review of
/// a7c3377b, which found the pass's conclusion held by nothing). A's
/// `COMMIT` is dropped before the database sees it. Its own inspection is
/// delayed by the namespace lock, so the claim stays due. The lock given
/// back, the pass finds no receipt and holds the claim for good: pending
/// still, due no more, neither given back nor taken.
#[test]
fn the_periodic_pass_holds_an_absent_receipts_claim_for_good_on_postgresql() {
    if super::tables_pg::database().is_none() {
        return;
    }
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(
        &super::tables_pg::database().asserted_some("a database"),
        "bridge_absent_pass",
    );
    let (_proxy, s) = behind_a_losing_proxy(&schema, &out, true);
    assert!(
        attach(&s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    let lock = NamespaceLock::held_at_inspection(&s, &schema);
    let unknown = s.command_answer(
        "photos.app.Keep",
        "reader",
        &[serde_json::json!(1), serde_json::json!("a picture")],
        Some("keep-absent"),
    );
    assert!(
        !matches!(&unknown, Ok(answer) if answer.committed),
        "{unknown:?}"
    );
    let leases = s.uploads.leases().asserted_some("staged leases");
    assert_eq!(
        leases.due_attempts(10).asserted("due").len(),
        1,
        "due, its own inspection not made"
    );
    lock.given_back();
    s.run_due();
    assert_eq!(
        leases.pending_attempts(10).asserted("pending").len(),
        1,
        "held"
    );
    assert!(
        leases.due_attempts(10).asserted("due").is_empty(),
        "for good: the pass's inspection was made"
    );
    assert!(image_of(&s, 1).is_none(), "nothing committed");
    assert!(
        !keep(&s, "reader", 2, "keep-after").committed,
        "neither given back nor taken"
    );
}

/// The directory a generation's bytes are kept in, by its key.
pub(super) fn generation_dir(root: &std::path::Path, key: &str) -> std::path::PathBuf {
    let files = generation_files(root, key);
    assert_eq!(files.len(), 1, "one file keeps the image: {files:?}");
    files[0]
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default()
}

/// **An image is served while the upload namespace's lock is held**
/// (ADR-0440, L5; L5a's review: a read held to the lifetime lock waited for
/// every command, a pool connection held through its file and its hash, and
/// failed after five seconds). Another session holds the namespace's lock, as
/// a long command does, and the image a row names is served all the same, at
/// once.
#[test]
fn an_image_is_served_while_the_namespace_lock_is_held_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(&url, "bridge_read_unlocked");
    let s = super::tables_pg::serve(&out, &schema);
    assert!(
        attach(&s, "reader", &png()).contains(" 303 "),
        "the upload staged"
    );
    assert!(keep(&s, "reader", 1, "keep-1").committed);
    let (key, kind) = image_of(&s, 1).asserted_some("the row names its image");
    let lock = namespace_lock(&schema);
    let mut held = postgres::Client::connect(&schema.database().url, postgres::NoTls)
        .asserted("a session of the test's");
    held.query_one("SELECT pg_advisory_lock($1)", &[&lock])
        .asserted("the namespace's lock held");
    let started = std::time::Instant::now();
    let (head, _) = get(&s, &format!("/images/{key}.{kind}"));
    let waited = started.elapsed();
    held.query_one("SELECT pg_advisory_unlock($1)", &[&lock])
        .asserted("the lock given back");
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert!(
        waited < std::time::Duration::from_secs(3),
        "served at once, not after the lock: {waited:?}"
    );
}

/// **A copy of a database that shares its original's blob root is refused**
/// (ADR-0440, L5; L5a's review: a staging copy restored from production,
/// both pointed at one `PW_BLOB_DIR`, would collect what production still
/// serves). Schema A enrolls its namespace under its blob root. Schema B is
/// made a copy of A, A's recorded namespace its own, and pointed at A's
/// root. B is refused, naming whose the namespace is, while A is served on
/// it still.
#[test]
fn a_database_copy_sharing_its_originals_blob_root_is_refused_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built();
    let original = super::tables_pg::Schema::new(&url, "bridge_owner_original");
    drop(super::tables_pg::serve(&out, &original));
    let recorded = original.texts("SELECT namespace FROM pw_asset_namespace");
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    let copy = super::tables_pg::Schema::new(&url, "bridge_owner_copy");
    drop(super::tables_pg::serve(&out, &copy));
    copy.sql(&format!(
        "UPDATE pw_asset_namespace SET namespace = '{}'",
        recorded[0]
    ))
    .asserted("the copy holds the original's namespace");
    let mut shared = copy.database();
    shared.blobs = original.database().blobs;
    let refused = crate::tables_pg::TablesPg::for_build(&out, &shared);
    let why = refused.err().unwrap_or_default();
    assert!(why.contains("belongs to another database"), "{why}");
    let again = crate::tables_pg::TablesPg::for_build(&out, &original.database());
    assert!(
        again.is_ok(),
        "the original on its own root: {:?}",
        again.err()
    );
}

/// **A collection that keeps failing keeps no other from its turn**
/// (ADR-0440, L5; L5a's review: a pass stopped at its first failing job, the
/// same one first each time, so the rest were never collected). Two removed
/// images, each one's collection failing at its commit. The first by its
/// generation stays read-only; the other is writable again. The next
/// housekeeping collects the other, and the stuck one stays, said.
#[test]
fn a_collection_that_keeps_failing_keeps_no_other_from_its_turn_on_postgresql() {
    use std::os::unix::fs::PermissionsExt;
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built();
    let schema = super::tables_pg::Schema::new(&url, "bridge_collect_turn");
    let s = super::tables_pg::serve(&out, &schema);
    let blobs = schema.database().blobs;
    let mut kept = Vec::new();
    for (id, image) in [(1, png()), (2, other_png())] {
        assert!(
            attach(&s, "reader", &image).contains(" 303 "),
            "image {id} staged"
        );
        assert!(keep(&s, "reader", id, &format!("keep-{id}")).committed);
        let (key, _) = image_of(&s, id).asserted_some("the row names its image");
        kept.push((id, key.clone(), generation_dir(&blobs, &key)));
    }
    for (_, _, dir) in &kept {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555))
            .asserted("a generation's directory made read-only");
    }
    for (id, _, _) in &kept {
        let removed = s
            .command_answer(
                "photos.app.Remove",
                "reader",
                &[serde_json::json!(id)],
                Some(&format!("remove-{id}")),
            )
            .asserted("Remove answered");
        assert!(removed.committed, "{removed:?}");
    }
    // The stuck one is the first by its generation, which a pass took first.
    kept.sort_by(|a, b| a.2.file_name().cmp(&b.2.file_name()));
    let (stuck, freed) = (&kept[0], &kept[1]);
    std::fs::set_permissions(&freed.2, std::fs::Permissions::from_mode(0o755))
        .asserted("the other's directory writable again");
    assert_eq!(
        generation_files(&blobs, &freed.1).len(),
        1,
        "both still kept"
    );
    s.run_due();
    std::fs::set_permissions(&stuck.2, std::fs::Permissions::from_mode(0o755))
        .asserted("the stuck one's directory writable again");
    assert!(
        generation_files(&blobs, &freed.1).is_empty(),
        "the other collected, past the stuck one"
    );
    assert_eq!(
        generation_files(&blobs, &stuck.1).len(),
        1,
        "the stuck one stays"
    );
}

/// Notes that keep no asset, beside the photos (L7's G10).
const NOTES: &str = r#"module Notes
type Note = Note { id: Int, text: String }
table Notes
    row Note
    key id
    written by anyone
"#;

const NOTES_DATA: &str = r#"module AssetData
import PostImage
import Assets
import Notes
source AssetData
    holds PostImage, Assets, Notes
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;

/// **The photos beside notes** (L7's G10): `Note` writes the notes alone,
/// and works on its tables alone; `Keep`, `Drop` and `Remove` work on the
/// uploads, as before.
fn built_with_notes() -> (tempfile::TempDir, std::path::PathBuf) {
    let app = APP.replacen(
        "import Assets.{ Item }\n",
        "import Assets.{ Item }\nimport Notes\n",
        1,
    ) + "command Note(note: Notes.Note) -> ()\n    requires Anyone\n    idempotent_by InteractionId\n    transaction serializable\n{ Notes.put(note) }\n";
    super::tables::built(
        &[],
        &[
            ("PostImage.pw", IMAGE),
            ("Assets.pw", ASSETS),
            ("Notes.pw", NOTES),
            ("AssetData.pw", NOTES_DATA),
            ("app.pw", &app),
        ],
    )
}

/// **A command working on no upload is not held up by the namespace's
/// lock** (L7's G10, ADR-0440 amended 2026-11-17; before it, every command
/// of a program declaring uploads took that lock, and waited five seconds
/// for it, then failed: PostgreSQL's 55P03, as this test fails where every
/// command holds it). Another session holds the upload namespace's lock, as
/// a long command working on the uploads does. An anonymous reader's `Note`
/// and a signed-in reader's, which write notes alone, commit at once, each
/// fenced on its session (the unfenced path, a command begun at its first
/// need, is the staging tests' below). `Remove`, which deletes an asset's
/// row, still waits for the lock, and is not committed once its five
/// seconds are out.
#[test]
fn a_command_working_on_no_upload_is_not_held_up_by_the_namespace_lock_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let (_dir, out) = built_with_notes();
    let schema = super::tables_pg::Schema::new(&url, "bridge_notes_unlocked");
    let s = super::tables_pg::serve(&out, &schema);
    let provider = std::sync::Arc::new(super::sign_in::TestProvider::default());
    s.identity
        .use_provider(provider.clone(), super::sign_in::REDIRECT);
    let ada = super::sign_in::signed_in(&s, &provider, "s-came-with-notes", "ada");
    let lock = namespace_lock(&schema);
    let mut held = postgres::Client::connect(&schema.database().url, postgres::NoTls)
        .asserted("a session of the test's");
    held.query_one("SELECT pg_advisory_lock($1)", &[&lock])
        .asserted("the namespace's lock held");
    for (session, id) in [("reader", 1), (ada.as_str(), 2)] {
        let started = std::time::Instant::now();
        let answer = s
            .command_answer(
                "photos.app.Note",
                session,
                &[serde_json::json!({"id": id, "text": "beside the lock"})],
                Some(&format!("note-{id}")),
            )
            .asserted("Note answered");
        let waited = started.elapsed();
        assert!(answer.committed, "note {id}: {answer:?}");
        assert!(
            waited < std::time::Duration::from_secs(3),
            "note {id} committed at once, not after the lock: {waited:?}"
        );
    }
    let started = std::time::Instant::now();
    let removed = s.command_answer(
        "photos.app.Remove",
        "reader",
        &[serde_json::json!(1)],
        Some("remove-1"),
    );
    let waited = started.elapsed();
    held.query_one("SELECT pg_advisory_unlock($1)", &[&lock])
        .asserted("the lock given back");
    assert!(
        waited >= std::time::Duration::from_secs(4),
        "Remove waits for the namespace: {waited:?}, {removed:?}"
    );
    assert!(
        !removed.as_ref().is_ok_and(|a| a.committed),
        "Remove is not committed while the namespace is held: {removed:?}"
    );
    assert_eq!(schema.count("\"Notes\""), "2");
}

/// **A staging begun for its tables alone is refused asset work, on both
/// layers** (L7's G10): its write of a table keeping an asset is refused,
/// whatever it was linked to, so a command whose imports were answered
/// wrongly fails closed and never writes an asset unlocked. Its transaction
/// is begun at its first need, unfenced, as a scheduled run's is.
fn a_staging_for_its_tables_alone_is_refused_asset_work(s: &Server) {
    let id = "photos.app.Remove";
    let granted = s.authorise(id).asserted("Remove's grants");
    let contract = s
        .contracts
        .iter()
        .find(|c| c.component_id == id)
        .asserted_some("Remove's contract");
    let staging = s.data.begin_for("reader", pw_host::tables::Work::Tables);
    let ops = staging
        .table_ops(contract, &granted)
        .asserted("Remove's table functions, through the gate");
    let delete = ops
        .get("pw:tables/assets#delete")
        .asserted_some("the asset table's delete");
    let answer = delete(&[pw_host::engine::Val::S64(1)]);
    assert!(
        answer
            .as_ref()
            .is_err_and(|why| why.contains("which keeps an asset")),
        "{answer:?}"
    );
}

#[test]
fn a_staging_for_its_tables_alone_is_refused_asset_work_in_memory() {
    let (_dir, out) = built();
    a_staging_for_its_tables_alone_is_refused_asset_work(&on_memory(&out));
}

#[test]
fn a_staging_for_its_tables_alone_is_refused_asset_work_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_tables_alone");
    let (_dir, out) = built();
    a_staging_for_its_tables_alone_is_refused_asset_work(&super::tables_pg::serve(&out, &schema));
}

/// **Photos owned by their author** (L7's G4, ADR-0440 amended 2026-11-17):
/// the feed's shape, a `public table` its author alone writes and every
/// reader reads, keeping its image.
const OWNED_PHOTOS: &str = r#"module Photos
import PostImage
import capability.{ UserId }
type Photo = Photo { author: UserId, id: Int, image: Option<PostImage.Ref>, alt: String }
public table Photos
    row Photo
    key author, id
    bounded 100
    owned by author
    asset image from PostImage
"#;

const OWNED_DATA: &str = r#"module AssetData
import PostImage
import Photos
source AssetData
    holds PostImage, Photos
    transactions serializable
    reads strong
    changes none
    sets one_call
"#;

/// `Post` claims the image its reader attached and keeps it in their own
/// photo; `Keep` puts a photo given whole, as a forged request would give
/// it, the reader's handle beside it; `TakeDown` deletes the reader's own
/// photo of an id; `Image` reads anyone's photo's image.
const OWNED_APP: &str = r#"module photos.app
import PostImage
import Photos
import Photos.{ Photo }
import context.{ current_session, current_user }
import capability.{ Session, SessionId, UserId, id_of }
opaque type InteractionId = String
command Post(id: Int, alt: String) -> Result<Int,PostImage.Error>
    requires Anyone
    idempotent_by InteractionId
    invalidates Attached(current_session()), Image(_, _), Alt(_, _)
    transaction serializable
{
    let me = current_user()
    let claim = PostImage.claim(current_session())?
    let image = PostImage.publish(current_session(),claim)?
    let saved = Photos.put(me, Photo { author: id_of(me), id: id, image: Some(image), alt: alt })
    Ok(id)
}
command Keep(photo: Photo) -> ()
    requires Anyone
    idempotent_by InteractionId
    invalidates Image(_, _), Alt(_, _)
    transaction serializable
{
    Photos.put(current_user(), photo)
}
command TakeDown(id: Int) -> ()
    requires Anyone
    idempotent_by InteractionId
    invalidates Image(_, _), Alt(_, _)
    transaction serializable
{
    Photos.delete(current_user(), id)
}
session query Attached(session: Session<SessionId>) -> List<PostImage.Attached>
    freshness 0.seconds
    consistency read_your_writes
    cache private
    key session
    concurrency one_per_key
    on_key_change cancel
    timeout 2.seconds
{
    PostImage.attached(session)
}
public query Image(author: UserId, id: Int) -> Option<PostImage.Ref>
    freshness 0.seconds
    consistency snapshot
    cache shared
    key author, id
    concurrency one_per_key
    on_key_change cancel
    timeout 2.seconds
{
    match Photos.get(author, id) { Some(photo) => photo.image, None => None }
}public query Alt(author: UserId, id: Int) -> Option<String>
    freshness 0.seconds
    consistency snapshot
    cache shared
    key author, id
    concurrency one_per_key
    on_key_change cancel
    timeout 2.seconds
{
    match Photos.get(author, id) { Some(photo) => Some(photo.alt), None => None }
}
"#;

fn built_owned() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(
        &[],
        &[
            ("PostImage.pw", IMAGE),
            ("Photos.pw", OWNED_PHOTOS),
            ("AssetData.pw", OWNED_DATA),
            ("app.pw", OWNED_APP),
        ],
    )
}

/// The reference `author`'s photo `id` keeps, as a command is sent one; a
/// read of another shape fails at an assertion here, as [`image_of`].
fn reference_of(s: &Server, author: &str, id: i64) -> Option<serde_json::Value> {
    let read = read_reference(s, author, id);
    assert!(read.is_ok(), "{read:?}");
    read.ok().flatten()
}

fn read_reference(s: &Server, author: &str, id: i64) -> Result<Option<serde_json::Value>, String> {
    let read = s.query(
        "photos.app.Image",
        "anyone",
        &[Val::String(author.into()), Val::S64(id)],
    );
    match read {
        Ok(Val::Option(Some(found))) => match *found {
            Val::Record(fields) => fields
                .into_iter()
                .map(|(name, value)| match value {
                    Val::String(text) => Ok((name, serde_json::json!(text))),
                    Val::S64(n) => Ok((name, serde_json::json!(n))),
                    Val::Variant(kind, None) => Ok((name, serde_json::json!({ "$case": kind }))),
                    other => Err(format!("a reference's `{name}`: {other:?}")),
                })
                .collect::<Result<serde_json::Map<_, _>, _>>()
                .map(|fields| Some(serde_json::Value::Object(fields))),
            other => Err(format!("a reference: {other:?}")),
        },
        Ok(Val::Option(None)) => Ok(None),
        other => Err(format!("the Image query: {other:?}")),
    }
}

/// The words `author`'s photo `id` keeps, where it is kept: a forgery
/// written over it would be told apart from it (G4's review, L1, where
/// its image alone was read, the forgery's the same).
fn alt_of(s: &Server, author: &str, id: i64) -> Option<String> {
    let read = s.query(
        "photos.app.Alt",
        "anyone",
        &[Val::String(author.into()), Val::S64(id)],
    );
    assert!(
        match &read {
            Ok(Val::Option(None)) => true,
            Ok(Val::Option(Some(alt))) => matches!(**alt, Val::String(_)),
            _ => false,
        },
        "the Alt query: {read:?}"
    );
    match read {
        Ok(Val::Option(Some(alt))) => match *alt {
            Val::String(alt) => Some(alt),
            _ => None,
        },
        _ => None,
    }
}

/// **An owned photo's image is every reader's, and its copy keeps it**
/// (L7's G4, ADR-0440 amended 2026-11-17). Ada attaches an image and `Post`
/// keeps it in her own photo; a reader signed in as no one is served it,
/// cached immutably. Bob's `Keep` of a photo naming Ada its author is
/// refused, and hers is as it was; his own photo, copying her image's
/// reference, is kept. Her `TakeDown` leaves the image served, his photo
/// naming it, which a delete does not erase; his ends its last use, and
/// it is answered `404`.
fn an_owned_photos_image_is_every_readers_and_kept_by_its_copy(s: &Server) {
    s.identity.signed_in_for_test("a", "u-ada", "Ada");
    s.identity.signed_in_for_test("b", "u-bob", "Bob");
    assert!(
        attach(s, "a", &png()).contains(" 303 "),
        "Ada's upload staged"
    );
    let posted = s
        .command_answer(
            "photos.app.Post",
            "a",
            &[serde_json::json!(1), serde_json::json!("Ada's")],
            Some("post-1"),
        )
        .asserted("Post answered");
    assert!(posted.committed, "{posted:?}");
    let reference = reference_of(s, "u-ada", 1).asserted_some("her photo names its image");
    let key = reference["key"]
        .as_str()
        .asserted_some("its key")
        .to_string();
    let kind = reference["kind"]["$case"]
        .as_str()
        .asserted_some("its kind")
        .to_string();
    let path = format!("/images/{key}.{kind}");
    let (head, body) = get(s, &path);
    assert!(head.starts_with("http/1.1 200"), "served to anyone: {head}");
    assert!(
        head.contains("cache-control: public, max-age=31536000, immutable"),
        "{head}"
    );
    assert_eq!(
        crate::blob::BlobKey::of(&body).hex(),
        key,
        "the image whole"
    );
    let photo = |author: &str, id: i64, alt: &str| {
        serde_json::json!({
            "author": author,
            "id": id,
            "image": {"$case": "some", "value": reference.clone()},
            "alt": alt,
        })
    };
    let forged = s
        .command_answer(
            "photos.app.Keep",
            "b",
            &[photo("u-ada", 1, "Bob's, as Ada's")],
            Some("keep-forged"),
        )
        .asserted("Keep answered");
    assert!(!forged.committed, "{forged:?}");
    assert!(
        forged
            .why
            .as_deref()
            .is_some_and(|why| why.contains("whose `author` is not its writer")),
        "refused as another's: {forged:?}"
    );
    assert_eq!(reference_of(s, "u-ada", 1), Some(reference.clone()));
    assert_eq!(
        alt_of(s, "u-ada", 1).as_deref(),
        Some("Ada's"),
        "hers as she wrote it, not the forgery's words"
    );
    let copied = s
        .command_answer(
            "photos.app.Keep",
            "b",
            &[photo("u-bob", 7, "Bob's copy")],
            Some("keep-copy"),
        )
        .asserted("Keep answered");
    assert!(
        copied.committed,
        "his own photo, her image's copy: {copied:?}"
    );
    assert_eq!(reference_of(s, "u-bob", 7), Some(reference.clone()));
    assert_eq!(alt_of(s, "u-bob", 7).as_deref(), Some("Bob's copy"));
    let down = |session: &str, id: i64| {
        s.command_answer(
            "photos.app.TakeDown",
            session,
            &[serde_json::json!(id)],
            Some(&format!("down-{id}")),
        )
        .asserted("TakeDown answered")
    };
    assert!(down("a", 1).committed);
    assert!(reference_of(s, "u-ada", 1).is_none());
    let (head, _) = get(s, &path);
    assert!(
        head.starts_with("http/1.1 200"),
        "his photo names it still: {head}"
    );
    assert!(down("b", 7).committed);
    let (head, _) = get(s, &path);
    assert!(
        head.starts_with("http/1.1 404"),
        "its last use ended: {head}"
    );
}

#[test]
fn an_owned_photos_image_is_every_readers_and_kept_by_its_copy_in_memory() {
    let (_dir, out) = built_owned();
    an_owned_photos_image_is_every_readers_and_kept_by_its_copy(&on_memory(&out));
}

#[test]
fn an_owned_photos_image_is_every_readers_and_kept_by_its_copy_on_postgresql() {
    let Some(url) = super::tables_pg::database() else {
        return;
    };
    let schema = super::tables_pg::Schema::new(&url, "bridge_owned_photos");
    let (_dir, out) = built_owned();
    an_owned_photos_image_is_every_readers_and_kept_by_its_copy(&super::tables_pg::serve(
        &out, &schema,
    ));
}
