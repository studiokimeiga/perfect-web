//! **The mark a document has for its reader and its code** (ADR-0443): a page
//! goes on as a later document of its own where the two marks are one.

use super::device_store::served;
use super::*;

/// `Home`, which no reader decides; `Bound`, which a query fills; and
/// `Sends`, whose press sends a command.
const APP: &str = "module t\n\n\
opaque type InteractionId = String\n\n\
public query Greeting() -> String !{} {\n    \"hello\"\n}\n\n\
command send(text: String) -> Result<Int, String>\n    requires Anyone\n    \
idempotent_by InteractionId\n{\n    Ok(1)\n}\n\n\
page Home() {\n    route \"/\"\n\n    signal count: Int = 0\n\n    view {\n        \
<title>Home</title>\n        \
<button type=\"button\" on:press={() => count = count + 1}>{count}</button>\n    }\n}\n\n\
page Bound() {\n    route \"/bound\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Bound</title>\n        <p>{greeting}</p>\n    }\n}\n\n\
page Sends() {\n    route \"/sends\"\n\n    view {\n        <title>Sends</title>\n        \
<button type=\"button\" on:press={() => match send(\"a\") { Ok(_) => (), Err(_) => () }}>\
Send</button>\n    }\n}\n";

/// `request` over a connection of its own, answered.
fn sent(s: &Server, request: &str) -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let at = listener.local_addr().expect("address");
    std::thread::scope(|scope| {
        scope.spawn(|| handle(s, listener.accept().expect("accept").0));
        let mut client = TcpStream::connect(at).expect("connect");
        client.write_all(request.as_bytes()).expect("the request");
        let mut answer = String::new();
        client.read_to_string(&mut answer).expect("the answer");
        answer
    })
}

fn mark(s: &Server, session: &str, path: &str) -> Option<String> {
    let page = get_as(s, session, path);
    assert!(page.starts_with("HTTP/1.1 200"), "{path}: {page}");
    let manifest = manifest_of(page.split_once("\r\n\r\n").expect("a body").1);
    manifest["mark"].as_str().map(str::to_string)
}

#[test]
fn a_page_has_one_mark_for_a_reader_and_another_for_each_other() {
    let s = served(APP);
    // A page a query fills and one of signals alone, which are written by
    // two functions.
    for path in ["/bound", "/sends"] {
        let a = mark(&s, "a", path).expect("a page of a reader's own has a mark");
        assert_eq!(mark(&s, "a", path), Some(a.clone()), "read again");
        assert_ne!(mark(&s, "b", path), Some(a), "another session's");
    }
    assert_ne!(mark(&s, "a", "/bound"), mark(&s, "a", "/sends"));
}

#[test]
fn a_mark_moves_at_a_sign_in_and_says_neither_session_nor_account() {
    let s = served_feed();
    let as_guest = mark(&s, "the-cookie", "/").expect("before the sign-in");
    s.identity
        .signed_in_for_test("the-cookie", "alice", "alice");
    let as_alice = mark(&s, "the-cookie", "/").expect("signed in");
    assert_ne!(as_guest, as_alice, "one session, two readers");
    // Signed in again is another sitting: the account's own, on what may be
    // a shared device.
    s.identity
        .signed_in_for_test("the-cookie", "alice", "alice");
    assert_ne!(mark(&s, "the-cookie", "/"), Some(as_alice.clone()));
    for said in ["the-cookie", "alice"] {
        assert!(!as_alice.contains(said), "{as_alice}");
    }
    assert_ne!(as_alice, identity::session_handle("the-cookie"));
}

#[test]
fn a_mark_moves_at_a_sign_out() {
    let s = served_feed();
    s.identity
        .signed_in_for_test("the-cookie", "alice", "alice");
    let as_alice = mark(&s, "the-cookie", "/").expect("signed in");
    let out = sent(
        &s,
        "POST /sign-out HTTP/1.1\r\nHost: t\r\nCookie: pw-session=the-cookie\r\n\
         Sec-Fetch-Site: same-origin\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(out.starts_with("HTTP/1.1 303"), "{out}");
    let after = mark(&s, "the-cookie", "/").expect("the same browser, signed out");
    assert_ne!(as_alice, after);
}

/// `Shares`, whose signals decide by a computed value, and whose press calls a
/// function; and `Other`, which has nothing of it.
const SHARES: &str = "module t\n\n\
fn next(n: Int) -> Int !{} {\n    n + 1\n}\n\n\
public query Greeting() -> String !{} {\n    \"hello\"\n}\n\n\
type Line = Line { text: String, under: List<Line> }\n\n\
opaque type InteractionId = String\n\n\
fn loud(n: Int) -> Int !{} {\n    n + 5\n}\n\n\
fn seen_by(said: String) -> String !{} {\n    \"only {said}\"\n}\n\n\
fn is_long(said: String) -> Bool !{} {\n    said == \"a long line\"\n}\n\n\
command answer(n: Int) -> Result<Int, String>\n    requires Anyone\n    \
idempotent_by InteractionId\n{\n    Ok(n)\n}\n\n\
public query Lines() -> List<Line> !{} {\n    \
[Line { text: \"one\", under: [Line { text: \"two\", under: [] }] }]\n}\n\n\
view Thread(line: Line) {\n    <li>{line.text}\
<button type=\"button\" on:press={() => match answer(loud(1)) { Ok(_) => (), Err(_) => () }}>\
Answer</button><ul>\
{#each line.under as next (next.text)}<Thread line={next} />{/each}</ul></li>\n}\n\n\
view Row(says: String) {\n    signal open: Bool = false\n\n    \
<button type=\"button\" on:press={() => open = !open}>{says}</button>\n}\n\n\
view Said(what: String) {\n    <p>{#if is_long(what)}Long{:else}Short{/if}</p>\n}\n\n\
page Shares() {\n    route \"/shares\"\n\n    let greeting = query Greeting()\n    let lines = query Lines()\n\n    \
signal audience: String = \"only me\"\n    signal count: Int = 0\n\n    \
view {\n        <title>Shares</title>\n        <p>{greeting}</p>\n        <p>{seen_by(greeting)}</p>\n        <Said what={greeting} />\n        \
<p>{audience}</p>\n        \
<ul>{#each lines as line (line.text)}<Thread line={line} />{/each}</ul>\n        <Row says={audience} />\n        \
<button type=\"button\" on:press={() => count = next(count)}>Count</button>\n        \
{#if count > 1}<p>Everyone</p>{:else}<p>Only you</p>{/if}\n    }\n}\n\n\
page Other() {\n    route \"/other\"\n\n    let greeting = query Greeting()\n\n    \
view {\n        <title>Other</title>\n        <p>{greeting}</p>\n    }\n}\n";

/// A deployment is what most pages are read again for.
#[test]
fn another_build_of_the_same_page_has_the_same_mark() {
    let one = served(SHARES);
    let marked = mark(&one, "a", "/shares");
    assert!(marked.is_some());
    for (was, is) in [
        ("\"hello\"", "\"good day\""),
        ("<title>Other", "<title>Another"),
    ] {
        let next = served(&SHARES.replace(was, is));
        assert_ne!(one.build_id, next.build_id, "control: two builds");
        assert_eq!(mark(&next, "a", "/shares"), marked, "{is}");
    }
}

/// A page that went on would run the code it has over what the other renders.
/// The template's schema is the same in the first three.
#[test]
fn a_page_whose_code_changed_has_another_mark() {
    let one = served(SHARES);
    let marked = mark(&one, "a", "/shares");
    let other = mark(&one, "a", "/other");
    for (was, is) in [
        ("\"only me\"", "\"everyone\""),
        ("count > 1", "count > 0"),
        ("n + 1", "n + 2"),
        ("open = !open", "open = true"),
        ("<p>Everyone</p>", "<p>All</p>"),
        // Of the view it shows, and of the one that contains itself.
        ("{says}</button>", "<b>{says}</b></button>"),
        ("<li>{line.text}", "<li>not {line.text}"),
        ("n + 5", "n + 6"),
        // What the host computes of an answer for each.
        ("only {said}", "not only {said}"),
        ("a long line", "hello"),
    ] {
        assert_eq!(SHARES.matches(was).count(), 1, "{was}");
        let next = served(&SHARES.replace(was, is));
        assert_ne!(mark(&next, "a", "/shares"), marked, "{is}");
        assert_eq!(mark(&next, "a", "/other"), other, "{is}: a page without it");
    }
}

/// `Guesses`, whose press is shown before it is answered, by a function that
/// is in no handler.
const GUESSES: &str = "module t\n\n\
import context.{ current_session }\nimport capability.{ Session, SessionId }\n\n\
opaque type InteractionId = String\n\nevent Counted(n: Int)\n\n\
fn guessed(n: Int) -> Int !{} {\n    n + 1\n}\n\n\
session query Count(session: Session<SessionId>) -> Int\n    freshness 0.seconds\n    \
consistency read_your_writes\n    cache private\n    key session\n    \
invalidates_on Counted(_)\n    concurrency one_per_key\n    on_key_change cancel\n    \
timeout 2.seconds\n{\n    1\n}\n\n\
command more() -> Int\n    requires Anyone\n    idempotent_by InteractionId\n    \
emits Counted(1)\n    optimistic Count(current_session()) as n => guessed(n)\n{\n    2\n}\n\n\
session page Guesses() {\n    route \"/guesses\"\n    placement origin\n    cache private\n\n    \
let n = query Count(current_session())\n\n    \
view {\n        <title>Guesses</title>\n        <p>{n}</p>\n        \
<button type=\"button\" on:press|refusable={() => more()}>More</button>\n    }\n}\n";

#[test]
fn a_page_that_guesses_otherwise_has_another_mark() {
    let marked = mark(&served(GUESSES), "a", "/guesses");
    assert!(marked.is_some());
    let next = served(&GUESSES.replace("n + 1", "n + 2"));
    assert_ne!(mark(&next, "a", "/guesses"), marked);
    // Control: what it is served with alone is another.
    let next = served(&GUESSES.replace("{\n    1\n}", "{\n    3\n}"));
    assert_eq!(mark(&next, "a", "/guesses"), marked);
}

/// A page goes on with the runtime it started with.
#[test]
fn a_page_of_another_runtime_has_another_mark() {
    let with = |runtime: &str| {
        let s = served(APP);
        std::fs::write(s.dist.join("pw-runtime.mjs"), runtime).expect("written");
        mark(&s, "a", "/bound")
    };
    assert_eq!(with("export {}"), with("export {}"));
    assert_ne!(with("export {}"), with("export { }"));
}

#[test]
fn a_page_rendered_for_every_reader_has_none() {
    let s = served(APP);
    assert_eq!(mark(&s, "a", "/"), None, "rendered for a request");
    s.prerender().expect("prerendered");
    assert_eq!(mark(&s, "a", "/"), None);
    // Control: the same host's other pages do.
    assert!(mark(&s, "a", "/bound").is_some());
}

/// `Echoes`, whose signal keys a query; and `Fails`, whose query a database
/// answers.
const ECHOES: &str = "module t\n\n\
import context.{ current_session }\nimport capability.{ Session, SessionId }\n\n\
session query Echo(session: Session<SessionId>, word: String, times: Int) -> String\n    \
freshness 0.seconds\n    consistency read_your_writes\n    cache private\n    \
key session, word, times\n    concurrency one_per_key\n    on_key_change cancel\n    \
timeout 2.seconds\n{\n    \"{word}, {times} times\"\n}\n\n\
session page Echoes() {\n    route \"/echoes\"\n    placement origin\n    cache private\n\n    \
signal word: String = \"nothing\"\n    signal times: Int = 1\n    \
let echo = query Echo(current_session(), word, times)\n\n    \
view {\n        <title>Echoes</title>\n        <p>{echo}</p>\n        \
<input type=\"text\" aria-label=\"A word\" bind:value={word} />\n        \
<button type=\"button\" on:press={() => times = times + 1}>More</button>\n    }\n}\n";

/// `/echoes` as a page that is read again asks for it, at `keys`.
fn echoes_at(s: &Server, keys: &str) -> String {
    let answer = sent(
        s,
        &format!(
            "GET /echoes HTTP/1.1\r\nHost: t\r\nCookie: pw-session=a\r\nPW-Keys: {keys}\r\n\r\n"
        ),
    );
    assert!(answer.starts_with("HTTP/1.1 200"), "{keys}: {answer}");
    answer
}

/// `{"echo":{"word":"héllo","times":3}}`, as a browser sends it.
const AT_HELLO: &str = "%7B%22echo%22%3A%7B%22word%22%3A%22h%C3%A9llo%22%2C%22times%22%3A3%7D%7D";

#[test]
fn a_page_is_read_again_at_its_keys() {
    let s = served(ECHOES);
    assert!(get_as(&s, "a", "/echoes").contains("nothing, 1 times"));
    let again = echoes_at(&s, AT_HELLO);
    assert!(again.contains("h\u{e9}llo, 3 times"), "{again}");
    assert!(!again.contains("nothing, 1 times"), "{again}");
    // What changes from here is read for the key the document shows.
    let document = manifest_of(&again)["cursor"].as_u64().expect("a cursor");
    let keyed = s.keyed.lock().expect("keyed");
    let read = keyed[&("a".to_string(), document)].reads.get("echo");
    let shown = read.map(|read| &read.shown);
    assert_eq!(manifest_of(&again)["at"], serde_json::json!(["echo"]));
    assert_eq!(
        serde_json::json!(shown),
        serde_json::json!({ "word": "h\u{e9}llo", "times": 3 })
    );
}

#[test]
fn keys_that_are_none_of_a_pages_are_not_read_at() {
    let s = served(ECHOES);
    let coded = |keys: &str| -> String { keys.bytes().map(|b| format!("%{b:02X}")).collect() };
    for keys in [
        "not json",
        "[]",
        r#"{"echo":7}"#,
        // Another binding's; not each signal's; one more; and no value a key
        // holds.
        r#"{"other":{"word":"hello","times":3}}"#,
        r#"{"echo":{"word":"hello"}}"#,
        r#"{"echo":{"word":"hello","times":3,"more":1}}"#,
        r#"{"echo":{"word":"hello","times":[3]}}"#,
    ] {
        let again = echoes_at(&s, &coded(keys));
        assert!(again.contains("nothing, 1 times"), "{keys}: {again}");
        // Nor kept with its document: whoever asks names them.
        let document = manifest_of(&again)["cursor"].as_u64().expect("a cursor");
        let keyed = s.keyed.lock().expect("keyed");
        let kept = &keyed[&("a".to_string(), document)].reads;
        assert!(kept.is_empty(), "{keys}: {:?}", kept.keys());
        assert!(manifest_of(&again)["at"].is_null(), "{keys}");
    }
    assert!(echoes_at(&s, "%zz").contains("nothing, 1 times"));
    // Control: written so, the page's own are.
    let own = r#"{"echo":{"word":"hello","times":3}}"#;
    assert!(echoes_at(&s, &coded(own)).contains("hello, 3 times"));
}

const STORE: &str = "/StorePage.html";

/// A page may ask again for what its host could not read: its reader's, and
/// no other's.
#[test]
fn a_page_that_could_not_be_read_says_whose_it_is() {
    let s = served_from_patches(|app| app.to_string(), &[]);
    let marked = mark(&s, "a", STORE).expect("a mark");
    let another = mark(&s, "b", STORE).expect("a mark");
    let documents = s.keyed.lock().expect("keyed").len();
    for (session, said, not) in [("a", &marked, &another), ("b", &another, &marked)] {
        let faults = s.store.faults();
        let mut faults = faults.cart_faults.lock().expect("faults");
        faults.entry(session.into()).or_default().fail_read = true;
        drop(faults);
        let failed = get_as(&s, session, STORE);
        assert!(failed.starts_with("HTTP/1.1 503"), "{failed}");
        let head = failed.split_once("\r\n\r\n").expect("a head").0;
        assert!(head.contains(&format!("\r\npw-mark: {said}")), "{head}");
        assert!(!head.contains(not.as_str()), "{head}");
        // As any answer to a reader is.
        assert!(head.contains("cache-control: private"), "{head}");
    }
    // No document was sent, so none is kept.
    assert_eq!(s.keyed.lock().expect("keyed").len(), documents);
}
