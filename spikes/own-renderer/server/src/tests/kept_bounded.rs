//! ADR-0460: **what a host keeps for its readers has an end**, and none of it is
//! let go of while a reader who is there may ask for it. Which sessions go, and in
//! what order, is `visits`' own; here is what goes with them.

use super::*;
use crate::visits::{KEPT_FOR, Most, Visits};

/// One more espresso in `session`'s cart, sent as `interaction`.
fn adds(s: &Server, session: &str, interaction: &str) -> String {
    let body = serde_json::json!([shown("espresso"), 1]).to_string();
    let path = format!("/command/{ADD}");
    posted(s, &path, session, interaction, &body)
}

/// How much is kept of `session`'s commands: its outcomes, its order and what
/// its pages were shown to include.
fn kept(s: &Server, session: &str) -> (usize, usize, usize) {
    let outcomes = s.interactions.lock().expect("interactions");
    let applied = s.applied.lock().expect("applied");
    (
        outcomes.get(session).map_or(0, |queue| queue.len()),
        s.order.kept(session),
        applied
            .keys()
            .filter(|(cookie, _)| cookie == session)
            .count(),
    )
}

/// **One who sent a command and has no page is let go of**, once no page would
/// send it again. Sent again even so, it is answered by its record.
#[test]
fn a_session_with_no_page_is_let_go_of() {
    let s = rendering_server();
    let sent = adds(&s, "left", "press-1");
    assert!(sent.contains("\"committed\":true"), "{sent}");
    s.let_go();
    assert_eq!(kept(&s, "left"), (1, 1, 1), "it may be sent again");
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go();
    assert_eq!(kept(&s, "left"), (0, 0, 0));
    assert_eq!(
        (s.commands.commands_held(), s.visits.lock().unwrap().len()),
        (0, 0)
    );
    let again = adds(&s, "left", "press-1");
    assert!(again.contains("\"committed\":true"), "{again}");
    assert_eq!(s.cart_value("left"), 1, "and ran once");
}

/// **A reader whose page is open keeps what it left**, however long ago that
/// was.
#[test]
fn a_reader_with_a_page_is_not_let_go_of() {
    let s = rendering_server();
    let _ = s.serve_document("reader");
    adds(&s, "reader", "press-1");
    s.visits.lock().expect("visits").age(KEPT_FOR * 2);
    s.let_go();
    assert_eq!(kept(&s, "reader"), (1, 1, 1));
}

/// **A command under way keeps its session**, however long it takes.
#[test]
fn a_command_under_way_keeps_its_session() {
    let s = rendering_server();
    adds(&s, "slow", "press-1");
    let under_way = s.visiting("slow");
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go();
    assert_eq!(kept(&s, "slow"), (1, 1, 1));
    drop(under_way);
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go();
    assert_eq!(kept(&s, "slow"), (0, 0, 0));
}

/// **Many who sent a command and left take no more than their share**, and
/// nothing of a reader whose page is open.
#[test]
fn as_many_sessions_are_kept_as_may_be() {
    let mut s = rendering_server();
    let bytes = 1 << 20;
    s.visits = Mutex::new(Visits::new(Most { sessions: 8, bytes }));
    let _ = s.serve_document("reader");
    adds(&s, "reader", "press-1");
    for i in 0..30 {
        let sent = adds(&s, &format!("passes-{i}"), "press-1");
        assert!(sent.contains("\"committed\":true"), "{sent}");
        let sessions = s.interactions.lock().expect("interactions").len();
        assert!(sessions <= 9, "{sessions} are kept after {i}");
    }
    assert_eq!(kept(&s, "reader"), (1, 1, 1));
    assert_eq!(kept(&s, "passes-29"), (1, 1, 1), "nor of the latest");
    assert!(s.commands.commands_held() <= 9);
}

/// **What commands were sent with is not what is kept**, but its digest; and how
/// much is kept of a session is counted.
#[test]
fn a_commands_arguments_are_not_kept() {
    let s = rendering_server();
    adds(&s, "long", "press-1");
    let first = s.interactions.lock().expect("interactions")["long"][0]
        .1
        .clone();
    assert_eq!(first.len(), 64, "a digest's: {first}");
    let one = s.kept_of("long");
    adds(&s, "long", "press-2");
    let two = s.kept_of("long");
    assert!(one > 500 && two > one + 500, "{one}, and then {two}");
}

/// **A session's turns are kept while one is held or waited for**, and are the
/// same for all who wait.
#[test]
fn a_sessions_turns_are_kept_while_they_are_taken() {
    let s = rendering_server();
    let held = s.one_at_a_time("held");
    for i in 0..100 {
        s.one_at_a_time(&format!("passes-{i}"));
    }
    assert!(Arc::ptr_eq(&held, &s.one_at_a_time("held")));
    assert!(s.sessions.lock().expect("sessions").len() <= 2);
}

/// **Every command's interaction is held to one form**, whether or not the
/// command is idempotent by it: its page's order keeps it.
#[test]
fn an_interaction_is_held_to_its_form() {
    let mut s = rendering_server();
    for contract in s.contracts.iter_mut().filter(|c| c.component_id == ADD) {
        let export = contract.exports[0].component.as_mut();
        export.expect("its export").idempotent_by = None;
    }
    for not_one in ["a".repeat(129), "a b".to_string(), "é".to_string()] {
        let refused = adds(&s, "forms", &not_one);
        assert!(refused.starts_with("HTTP/1.1 400"), "{refused}");
        assert_eq!(kept(&s, "forms").1, 0, "nothing of it is kept");
    }
    let longest = adds(&s, "forms", &"a".repeat(128));
    assert!(longest.starts_with("HTTP/1.1 202"), "{longest}");
    assert_eq!(kept(&s, "forms").1, 1);
}
