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

/// How many documents are held, and what each keeps of its page.
fn documents(s: &Server) -> (usize, usize, usize) {
    let shown = s.shown.lock().expect("shown").len();
    let pages = s.pages.lock().expect("pages").len();
    (s.pending.lock().expect("pending").len(), shown, pages)
}

/// What `session`'s page is told, subscribing to `document` for the first time.
fn subscribes(s: &Server, session: &str, document: u64) -> String {
    let query = format!("doc={document}&since={document}");
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let at = listener.local_addr().expect("address");
    let mut page = TcpStream::connect(at).expect("connect");
    let mut held = Conn::of(listener.accept().expect("accept").0);
    stream_frames(s, &mut held, session, false, &query);
    drop(held);
    let mut told = String::new();
    page.read_to_string(&mut told).expect("an answer");
    told
}

/// **As many documents wait for their page as the host takes connections**: the
/// oldest goes, and its page is told to read it again. One whose page subscribed
/// is not counted with them.
#[test]
fn as_many_documents_wait_for_their_page_as_may() {
    let mut s = rendering_server();
    s.connections = Arc::new(connections::Connections::new(8));
    s.poll_hold = std::time::Duration::ZERO;
    let (_, read) = s.serve_document("reader");
    let told = subscribes(&s, "reader", read);
    assert!(told.contains("\"frames\":[]"), "{told}");
    let served: Vec<u64> = (0..30)
        .map(|i| s.serve_document(&format!("passes-{i}")).1)
        .collect();
    // The reader's, those that may wait, and the one served last.
    assert_eq!(documents(&s), (10, 10, 10));
    let told = subscribes(&s, "reader", read);
    assert!(told.contains("\"frames\":[]"), "{told}");
    let told = subscribes(&s, "passes-29", served[29]);
    assert!(told.contains("\"frames\":[]"), "{told}");
    let told = subscribes(&s, "passes-0", served[0]);
    assert!(told.contains("reload"), "{told}");
}

/// **A page that left is one of as many**, and one that asks now is not.
#[test]
fn as_many_documents_are_kept_for_pages_that_left_as_may_be() {
    let now = std::time::Instant::now();
    let ago = |seconds| now - std::time::Duration::from_secs(seconds);
    let mut queue: BTreeMap<Doc, Subscriber> = BTreeMap::new();
    let mut add = |name: &str, number: u64, seen, served, asked| {
        let one = Subscriber {
            seen,
            served,
            asked,
            ..Subscriber::at(number)
        };
        queue.insert((name.to_string(), number), one);
    };
    for i in 1..=5 {
        add("left", i, ago(10 * i), true, true);
        add("asks", i, now, true, true);
        add("rendered", i, ago(10 * i), false, false);
    }
    let (forgotten, gone) = forget_past(&mut queue, now, 3);
    let left = |n: u64| ("left".to_string(), n);
    assert_eq!(forgotten, [left(5), left(4)]);
    assert!(gone.is_empty(), "{gone:?}");
    let (forgotten, gone) = forget_past(&mut queue, now, 0);
    assert_eq!(forgotten, [left(3), left(2), left(1)]);
    assert_eq!(gone, ["left"]);
    assert_eq!(queue.len(), 10);
}

/// **A document waits a minute for its page**, and two for one that subscribed
/// and stopped, or for its rendering.
#[test]
fn a_document_waits_a_minute_for_its_page() {
    let now = std::time::Instant::now();
    let after = |waits, served, asked| {
        let mut queue: BTreeMap<Doc, Subscriber> = BTreeMap::new();
        let one = Subscriber {
            seen: now,
            served,
            asked,
            ..Subscriber::at(1)
        };
        queue.insert(("s".to_string(), 1), one);
        let then = now + std::time::Duration::from_secs(waits);
        forget_idle(&mut queue, then).0.len()
    };
    assert_eq!((after(59, true, false), after(60, true, false)), (0, 1));
    assert_eq!((after(119, true, true), after(120, true, true)), (0, 1));
    assert_eq!((after(119, false, false), after(120, false, false)), (0, 1));
}

/// **A page that changes at each reading of it keeps no other page waiting**:
/// the table is free while each is read. The last is read in its session's turn,
/// so that what comes then comes after it, and is told.
#[test]
fn a_page_read_again_keeps_no_other_waiting() {
    let s = Arc::new(served_feed());
    let (reading, begun) = std::sync::mpsc::channel::<()>();
    let (changed, came) = std::sync::mpsc::channel::<()>();
    let (came, reading) = (Mutex::new(came), Mutex::new(reading));
    let kept_waiting = Arc::new(Mutex::new(Vec::new()));
    let (noted, server) = (kept_waiting.clone(), s.clone());
    // As each of the page's values is read.
    *s.while_reading.lock().expect("while reading") = Some(Arc::new(move |_: &Server| {
        // Another reader asks for the table. No one waits for it to end: where
        // this reading holds the table, it has it once this has ended.
        let (has_it, answered) = std::sync::mpsc::channel();
        let server = server.clone();
        std::thread::spawn(move || {
            drop(server.pending.lock().expect("pending"));
            let _ = has_it.send(());
        });
        let answer = answered.recv_timeout(std::time::Duration::from_secs(2));
        noted.lock().expect("noted").push(answer.is_err());
        // And the session is sent a change, where it may be by now.
        let _ = reading.lock().expect("reading").send(());
        let wait = std::time::Duration::from_millis(200);
        let _ = came.lock().expect("came").recv_timeout(wait);
    }));
    let served = std::thread::scope(|scope| {
        let s = &s;
        scope.spawn(move || {
            while begun.recv().is_ok() {
                let turn = s.one_at_a_time("a");
                let _one = turn.lock().expect("its turn");
                for waiting in s.pending.lock().expect("pending").values_mut() {
                    waiting.push(StreamFrame::Recovery {
                        protocol: CURRENT,
                        recovery: Recovery::Reload,
                    });
                }
                let _ = changed.send(());
            }
        });
        let served = s.serve_document_settled("a", "feed.app.Home~ui", &Params::new(), &[]);
        // Which ends who changes it.
        *s.while_reading.lock().expect("while reading") = None;
        served
    });
    let (_, doc, _, _) = served.expect("a page");
    let kept_waiting = kept_waiting.lock().expect("noted");
    assert!(!kept_waiting.is_empty() && !kept_waiting.contains(&true));
    let table = s.pending.lock().expect("pending");
    let waiting = &table[&("a".to_string(), doc)];
    assert!(!waiting.frames.is_empty(), "what came as it was read last");
}
