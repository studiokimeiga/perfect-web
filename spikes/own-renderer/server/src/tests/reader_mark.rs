//! **The mark a document names its reader by** (ADR-0443): the browser makes a
//! page as the one before its own reload was left for the same reader alone.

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
    manifest["reader"].as_str().map(str::to_string)
}

#[test]
fn a_reader_has_one_mark_on_every_page_and_no_other_reader_has_it() {
    let s = served(APP);
    // A page a query fills and one of signals alone, which are written by
    // two functions.
    let a = mark(&s, "a", "/bound").expect("a page a query fills names its reader");
    assert_eq!(mark(&s, "a", "/sends"), Some(a.clone()));
    assert_eq!(mark(&s, "a", "/bound"), Some(a.clone()), "read again");
    let b = mark(&s, "b", "/bound").expect("another session's");
    assert_ne!(a, b);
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

/// Most reloads that keep text follow a deployment.
#[test]
fn another_build_names_the_same_reader_by_the_same_mark() {
    let (one, next) = (served(APP), served(&APP.replace("hello", "good day")));
    assert_ne!(one.build_id, next.build_id, "control: two builds");
    let marked = mark(&one, "a", "/bound");
    assert!(marked.is_some());
    assert_eq!(marked, mark(&next, "a", "/bound"));
}

/// A page whose body is `view`, with a query's answer `kind` and a signal
/// `shown` to decide by.
fn asking(view: &str) -> Option<String> {
    let app = format!(
        "module t\n\n\
         public query Kind() -> String !{{}} {{\n    \"text\"\n}}\n\n\
         view Secret() {{\n    <input id=\"secret\" type=\"password\" aria-label=\"Secret\" />\n}}\n\n\
         page Asks() {{\n    route \"/asks\"\n\n    let kind = query Kind()\n    \
         signal shown: Bool = false\n    signal how: String = \"text\"\n\n    \
         view {{\n        <title>Asks</title>\n        <p>{{kind}}</p>\n        \
         <button type=\"button\" on:press={{() => shown = !shown}}>Show</button>\n        \
         <button type=\"button\" on:press={{() => how = \"password\"}}>Hide</button>\n        \
         {view}\n    }}\n}}\n"
    );
    mark(&served(&app), "a", "/asks")
}

#[test]
fn a_page_that_can_show_a_password_names_no_reader() {
    for view in [
        "<input id=\"p\" type=\"password\" aria-label=\"P\" />",
        // Not there at first, and whoever decides it.
        "{#if shown}<input id=\"p\" type=\"password\" aria-label=\"P\" />{/if}",
        "{#if kind == \"secret\"}<input id=\"p\" type=\"password\" aria-label=\"P\" />{/if}",
        "<input id=\"p\" type={how} aria-label=\"P\" />",
        "<input id=\"p\" type={kind} aria-label=\"P\" />",
        "<Secret />",
    ] {
        assert_eq!(asking(view), None, "{view}");
    }
    // Control: the same page, asking for something else.
    for view in [
        "<input id=\"p\" type=\"text\" aria-label=\"P\" />",
        "<p>Forgot your password?</p>",
    ] {
        assert!(asking(view).is_some(), "{view}");
    }
}

#[test]
fn a_page_rendered_for_every_reader_names_none() {
    let s = served(APP);
    assert_eq!(mark(&s, "a", "/"), None, "rendered for a request");
    s.prerender().expect("prerendered");
    assert_eq!(mark(&s, "a", "/"), None);
    // Control: the same host's other pages do.
    assert!(mark(&s, "a", "/bound").is_some());
}
