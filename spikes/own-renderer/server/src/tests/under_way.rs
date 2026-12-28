//! **As many commands are under way as may be** (ADR-0460), of a session and of
//! the host, whatever each waits for, and though its client has hung up. One
//! past them is told that it did not run; pages are served meanwhile, and once
//! those before it are answered the next runs.

use super::*;

/// `session`'s add, sent by a client that hangs up at once: its thread goes on.
fn abandoned<'s>(
    scope: &'s std::thread::Scope<'s, '_>,
    s: &'s Server,
    session: &str,
    interaction: &str,
) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let at = listener.local_addr().expect("address");
    scope.spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        handle(s, stream);
    });
    let body = add();
    let mut client = TcpStream::connect(at).expect("connect");
    let request = format!(
        "POST /command/{ADD} HTTP/1.1\r\nHost: t\r\nCookie: pw-session={session}\r\n\
         Sec-Fetch-Site: same-origin\r\npw-interaction: {interaction}\r\n\
         content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    client.write_all(request.as_bytes()).expect("sent");
}

fn add() -> String {
    serde_json::json!([shown("espresso"), 1]).to_string()
}

fn press(s: &Server, session: &str, interaction: &str) -> String {
    posted(s, &format!("/command/{ADD}"), session, interaction, &add())
}

fn is_busy(said: &str) -> bool {
    said.starts_with("HTTP/1.1 409")
        && ["\"committed\":false", "\"early\":true", "\"busy\":true"]
            .iter()
            .all(|word| said.contains(word))
}

#[test]
fn a_session_has_so_many_commands_under_way() {
    let s = rendering_server();
    let turns = s.one_at_a_time("many");
    std::thread::scope(|scope| {
        let turn = turns.lock().expect("the session's turn");
        for i in 0..16 {
            abandoned(scope, &s, "many", &format!("press-{i}"));
        }
        until("sixteen under way", || s.order.under_way_in_all() == 16);
        let over = press(&s, "many", "over");
        assert!(is_busy(&over), "{over}");
        assert_eq!(quantities(&s, "many"), [], "nothing ran");
        let another = press(&s, "another", "press-1");
        assert!(another.contains("\"committed\":true"), "{another}");
        drop(turn);
    });
    // Each ran, though its client had gone; and the one refused, sent again.
    assert_eq!(quantities(&s, "many"), [("espresso".to_string(), 16)]);
    assert_eq!(s.order.under_way_in_all(), 0);
    let again = press(&s, "many", "over");
    assert!(again.contains("\"committed\":true"), "{again}");
    assert_eq!(quantities(&s, "many"), [("espresso".to_string(), 17)]);
}

#[test]
fn a_host_has_so_many_commands_under_way_and_serves_its_pages() {
    let mut s = served_from_patches_in("examples", |app| app.to_string(), &[]);
    s.order = order::Order::default().among(24);
    let sessions = ["one", "two", "three"];
    let turns = sessions.map(|session| s.one_at_a_time(session));
    std::thread::scope(|scope| {
        let held = turns.each_ref().map(|t| t.lock().expect("its turn"));
        for session in sessions {
            abandoned(scope, &s, session, "press-1");
        }
        until("three under way", || s.order.under_way_in_all() == 3);
        let over = press(&s, "four", "press-1");
        assert!(is_busy(&over), "{over}");
        let page: String = fetched_as(&s, "/stores/47", Some("four"))
            .into_iter()
            .map(|(_, part)| part)
            .collect();
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        drop(held);
    });
    let again = press(&s, "four", "press-1");
    assert!(again.contains("\"committed\":true"), "{again}");
}
