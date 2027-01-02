//! **What is kept of a press once it is answered** (ADR-0325, ADR-0460): its
//! answer, readable, and a digest of what it was sent with; for a day, whether
//! or not another press comes; and counted, for the operator.

use super::tables_pg::{Schema, database, guestbook, serve, signed_in_on_postgresql};
use super::*;

const SIGN: &str = "guestbook.book.sign";
const REMOVE: &str = "guestbook.book.remove";

/// `text` signed by `session`, over HTTP, and its answer.
fn signed(s: &Server, session: &str, interaction: &str, text: &str) -> String {
    let body = serde_json::json!([text]).to_string();
    super::sign_in::command(s, SIGN, session, interaction, &body)
}

/// Every record, each as PostgreSQL writes a row.
fn rows(schema: &Schema) -> String {
    let rows = schema.texts("SELECT t::text FROM pw_interactions t ORDER BY key");
    rows.join("\n")
}

/// **No record says what was sent, or who sent it**: a reader of the table, or
/// of a copy of it, is told neither. Two presses with one text are told apart.
#[test]
fn a_record_says_neither_what_was_sent_nor_who_sent_it_on_postgresql() {
    let Some(url) = database() else { return };
    let (_dir, out) = guestbook();
    let schema = Schema::new(&url, "digests");
    let s = serve(&out, &schema);
    let ada = signed_in_on_postgresql(&s, "s-came-with-digests");
    let whose = s.identity.principals().receipt_reader(&ada);
    for interaction in ["i-1", "i-2"] {
        let answer = signed(&s, &ada, interaction, "Something private");
        assert!(answer.contains("\"committed\":true"), "{answer}");
    }
    let gone = super::sign_in::command(&s, REMOVE, &ada, "i-3", "[2]");
    assert!(gone.contains("\"committed\":true"), "{gone}");
    let kept = rows(&schema);
    assert_eq!(kept.lines().count(), 3, "{kept}");
    let who = ["user", "handle", "name", "issuer"].map(|field| {
        let of = &whose["principal"][field];
        of.as_str().unwrap_or_default().to_string()
    });
    assert!(!who[0].is_empty() && who[2] == "Name of ada", "{who:?}");
    let told = who.iter().filter(|text| !text.is_empty());
    for text in told.map(String::as_str).chain(["Something private"]) {
        assert!(!kept.contains(text), "a record says `{text}`: {kept}");
    }
    let sent = schema.texts("SELECT DISTINCT sent FROM pw_interactions");
    assert_eq!(sent.len(), 3, "each its own: {sent:?}");
    // Sent again, it is still known.
    let again = signed(&s, &ada, "i-1", "Something private");
    assert!(again.contains("\"committed\":true"), "{again}");
    assert_eq!(schema.count("pw_interactions"), "3");
    let other = signed(&s, &ada, "i-1", "Something else");
    assert!(!other.contains("\"committed\":true"), "{other}");
}

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// **A record that holds the text itself**, as a host of before ADR-0460 wrote
/// it: its press is neither run again nor refused, and the text is taken out,
/// whether or not a press comes.
#[test]
fn a_record_that_holds_the_text_answers_and_is_rid_of_it_on_postgresql() {
    let Some(url) = database() else { return };
    let (_dir, out) = guestbook();
    let schema = Schema::new(&url, "texts");
    let s = serve(&out, &schema);
    let ada = signed_in_on_postgresql(&s, "s-came-with-texts");
    let first = signed(&s, &ada, "i-1", "Something private");
    assert!(first.contains("\"committed\":true"), "{first}");
    let digest = schema.texts("SELECT sent FROM pw_interactions");
    let reader = s.identity.principals().receipt_reader(&ada);
    let text = serde_json::json!({"v":1,"reader":reader,"args":["Something private"]});
    let written = format!("UPDATE pw_interactions SET sent = $t${text}$t$");
    assert_eq!(schema.sql(&written), Ok(()));
    // By a host that did not see the first, as one of a new release.
    let host = || {
        let host = serve(&out, &schema);
        let provider = Arc::new(super::sign_in::TestProvider::default());
        (host.identity).use_provider(provider, super::sign_in::REDIRECT);
        host
    };
    let next = host();
    let again = signed(&next, &ada, "i-1", "Something private");
    assert!(again.contains("\"committed\":true"), "{again}");
    assert_eq!(schema.count("\"Entries\""), "1", "it ran once");
    let other = signed(&next, &ada, "i-1", "Something else");
    assert!(!other.contains("\"committed\":true"), "{other}");
    assert!(rows(&schema).contains("Something private"));
    next.let_go_of_readers();
    assert_eq!(schema.texts("SELECT sent FROM pw_interactions"), digest);
    let last = signed(&host(), &ada, "i-1", "Something private");
    assert!(last.contains("\"committed\":true"), "{last}");
    assert_eq!(schema.count("\"Entries\""), "1", "and once still");
}

/// What `/metrics` says of how many records there are.
fn told(s: &Server) -> serde_json::Value {
    let answer = super::sign_in::get(s, "/metrics", "");
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    serde_json::from_str::<serde_json::Value>(body).unwrap_or_default()["records"].clone()
}

/// **A record is forgotten a day after its press with no other press coming**,
/// and not before; and the operator is told how many there are.
#[test]
fn a_record_is_forgotten_after_its_day_though_no_press_comes_on_postgresql() {
    let Some(url) = database() else { return };
    let (_dir, out) = guestbook();
    let schema = Schema::new(&url, "quiet");
    let s = serve(&out, &schema);
    let ada = signed_in_on_postgresql(&s, "s-came-with-quiet");
    let first = signed(&s, &ada, "i-1", "Once");
    assert!(first.contains("\"committed\":true"), "{first}");
    // More than one statement forgets, of a day ago.
    let old = "INSERT INTO pw_interactions SELECT 'old-' || n, 'sha256:', '{}', n \
               FROM generate_series(1, 2500) n";
    assert_eq!(schema.sql(old), Ok(()));
    s.let_go_of_readers();
    assert_eq!(schema.count("pw_interactions"), "1", "none within its day");
    assert_eq!(told(&s), 1);
    s.query_clock.0.advance(DAY_MS as u64 + 1000);
    s.let_go_of_readers();
    assert_eq!(schema.count("pw_interactions"), "0");
    assert_eq!(told(&s), 0);
}

/// **All of them are looked through each hour, in parts that go on from where
/// the last ended**: more than one pass takes, each with its text.
#[test]
fn the_records_are_looked_through_each_hour_in_parts_on_postgresql() {
    let Some(url) = database() else { return };
    let (_dir, out) = guestbook();
    let schema = Schema::new(&url, "laps");
    let s = serve(&out, &schema);
    let write = |what: &str, some: usize| {
        let row = format!("'{what}' || n, '[' || n || ']', '{{}}', {}", s.now());
        let rows =
            format!("INSERT INTO pw_interactions SELECT {row} FROM generate_series(1, {some}) n");
        assert_eq!(schema.sql(&rows), Ok(()));
    };
    let texts = || schema.texts("SELECT count(*)::text FROM pw_interactions WHERE sent LIKE '[%'");
    write("first-", 12_500);
    s.let_go_of_readers();
    assert_eq!(texts(), ["2500"], "as many as one pass takes");
    s.let_go_of_readers();
    assert_eq!(texts(), ["0"], "and the rest by the next");
    assert_eq!(told(&s), 12_500);
    // The next minutes' passes leave them be; the next hour's does not.
    // By their keys they are the first that a lap comes to.
    write("a-later-", 5);
    s.query_clock.0.advance(2 * 60 * 1000);
    s.let_go_of_readers();
    assert_eq!(texts(), ["5"]);
    s.query_clock.0.advance(60 * 60 * 1000);
    s.let_go_of_readers();
    s.let_go_of_readers();
    assert_eq!(texts(), ["0"]);
    assert_eq!(told(&s), 12_505);
}

/// The same of a host in memory.
#[test]
fn a_record_in_memory_is_forgotten_after_its_day_though_no_press_comes() {
    let s = super::guestbook::served_guestbook();
    s.identity.signed_in_for_test("a", "u-ada", "Ada");
    let args = [serde_json::json!("Something private")];
    let answer = s.command_answer(SIGN, "a", &args, Some("i-1"));
    assert!(answer.is_ok_and(|a| a.committed));
    let key = identity::interaction_key("a", SIGN, "i-1");
    let kept = s.materializer.recalled(&key, 0);
    let (sent, _) = kept.unwrap_or_default().unwrap_or_default();
    assert!(sent.starts_with("sha256:"), "{sent}");
    s.let_go_of_readers();
    assert_eq!(told(&s), 1);
    s.query_clock.0.advance(DAY_MS as u64 + 1000);
    s.let_go_of_readers();
    assert_eq!(told(&s), 0);
    assert_eq!(s.materializer.recalled(&key, 0), Ok(None));
}
