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
    s.let_go_of_readers();
    assert_eq!(kept(&s, "left"), (1, 1, 1), "it may be sent again");
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go_of_readers();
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
    s.let_go_of_readers();
    assert_eq!(kept(&s, "reader"), (1, 1, 1));
}

/// **A command under way keeps its session**, however long it takes.
#[test]
fn a_command_under_way_keeps_its_session() {
    let s = rendering_server();
    adds(&s, "slow", "press-1");
    let under_way = s.visiting("slow");
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go_of_readers();
    assert_eq!(kept(&s, "slow"), (1, 1, 1));
    drop(under_way);
    s.visits.lock().expect("visits").age(KEPT_FOR);
    s.let_go_of_readers();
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
    assert!(first.starts_with("sha256:") && first.len() == 71, "{first}");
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

/// **What the documents of pages that do not ask show is bounded in bytes too**,
/// the oldest let go of first. The latest stays, however large; so does each
/// whose page asks.
#[test]
fn what_documents_show_is_bounded_in_bytes() {
    let now = std::time::Instant::now();
    let ago = |seconds| now - std::time::Duration::from_secs(seconds);
    let left = |shows: &[usize], asked: bool, named: usize| {
        let mut queue: BTreeMap<Doc, Subscriber> = BTreeMap::new();
        for (i, shows) in (1..).zip(shows) {
            let one = Subscriber {
                seen: ago(100 - i),
                served: true,
                asked,
                shows: *shows,
                named,
                ..Subscriber::at(i)
            };
            queue.insert(("s".to_string(), i), one);
            let asks = Subscriber {
                seen: now,
                served: true,
                asked: true,
                shows: DOCUMENT_BYTES,
                ..Subscriber::at(100 + i)
            };
            queue.insert(("asks".to_string(), i), asks);
        }
        forget_past(&mut queue, now, 100);
        let asks = documents_of(&queue, "asks").len();
        assert_eq!(asks, shows.len());
        (documents_of(&queue, "s").iter())
            .map(|(_, i)| *i)
            .collect::<Vec<_>>()
    };
    let half = DOCUMENT_BYTES / 2;
    for asked in [false, true] {
        assert_eq!(left(&[half, half], asked, 0), [1, 2]);
        assert_eq!(left(&[half, half], asked, 1), [2]);
        assert_eq!(left(&[half, 1, half], asked, 0), [2, 3]);
        assert_eq!(left(&[1, DOCUMENT_BYTES, 1], asked, 0), [3]);
        assert_eq!(left(&[1, 1, DOCUMENT_BYTES + 1], asked, 0), [3]);
    }
}

/// **What a document shows is weighed as it is served, and as it is told of a
/// change**, with what its address says.
#[test]
fn a_document_is_weighed_with_what_it_shows() {
    let s = rendering_server();
    let (_, read) = s.serve_document("reader");
    let doc = ("reader".to_string(), read);
    let weighed = || s.pending.lock().expect("pending")[&doc].shows;
    let shows = || s.shown.lock().expect("shown")[&doc].weight();
    let texts = || -> usize {
        let shown = s.shown.lock().expect("shown");
        shown[&doc].texts.values().map(String::len).sum()
    };
    let first = weighed();
    assert!(first == shows() && first > texts(), "{first}");
    let named: usize = (s.params_of(&doc).iter())
        .map(|(k, v)| 96 + k.len() + v.len())
        .sum();
    assert_eq!(s.pending.lock().expect("pending")[&doc].named, named);
    let added = adds(&s, "reader", "press-1");
    assert!(added.starts_with("HTTP/1.1 202"), "{added}");
    assert!(shows() != first, "its cart is another");
    assert_eq!(weighed(), shows());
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

/// `key`, read by no page and kept.
fn keep(s: &Server, key: &pw_resource::Key, answer: Val) {
    let manifest = pw_resource::Manifest::new(&key.resource).freshness(600_000);
    let read = s
        .queries
        .fetch(&manifest, key, |_| Ok(Arc::new(answer.clone())));
    assert!(matches!(read, pw_resource::Fetched::Fresh(_)), "{key:?}");
}

fn a_row(i: usize) -> pw_resource::Key {
    pw_resource::Key::new("rows", &i.to_string())
}

/// **As many answers are kept as may be, and as many bytes of them**, whatever
/// they are asked for.
#[test]
fn as_many_answers_are_kept_as_may_be() {
    let s = rendering_server();
    for i in 0..ANSWERS_AT_MOST.entries + 100 {
        keep(&s, &a_row(i), Val::Bool(true));
    }
    let stored = s.queries.stored();
    assert!(stored <= ANSWERS_AT_MOST.entries, "{stored} are kept");
    let long = Val::List(vec![Val::String("x".repeat(1 << 20))]);
    for i in 0..70 {
        keep(
            &s,
            &pw_resource::Key::new("long", &i.to_string()),
            long.clone(),
        );
    }
    let longest = ANSWERS_AT_MOST.bytes >> 20;
    let stored = s.queries.stored();
    assert!(stored < longest, "{stored}, of a megabyte or less");
    assert!(stored > longest / 2, "{stored} of {longest}");
}

/// **A page is told of a change to what it read, whether or not that is still
/// kept**, and reads what is so now.
#[test]
fn a_page_whose_answers_went_is_told_of_a_change() {
    let mut s = rendering_server();
    let few = pw_resource::Most {
        entries: 8,
        bytes: 1 << 20,
    };
    s.queries = pw_resource::Resources::bounded(s.query_clock.0.clone(), few, |answer| {
        crate::materializations::weight(answer)
    });
    let (_, document) = s.serve_document("reader");
    for i in 0..50 {
        keep(&s, &a_row(i), Val::Bool(true));
    }
    assert!(s.queries.stored() <= 8, "{} are kept", s.queries.stored());
    let told = || {
        let table = s.pending.lock().expect("pending");
        table[&("reader".to_string(), document)].frames.len()
    };
    let before = told();
    let sent = adds(&s, "reader", "press-1");
    assert!(sent.contains("\"committed\":true"), "{sent}");
    assert!(told() > before, "its page is not told");
    assert_eq!(s.cart_value("reader"), 1);
}

/// **A private answer goes with its session**: one of a session with no page,
/// that sent no command, is kept for a minute after its last use. A reader's
/// stays as long as they do, and so does what is every reader's.
#[test]
fn a_private_answer_is_kept_while_its_session_is_here() {
    let s = rendering_server();
    let _ = s.serve_document("reader");
    adds(&s, "sends", "press-1");
    let of = |session: &str| {
        let key = format!("session={session}\u{1f}1");
        pw_resource::Key::new("rows", &key)
    };
    let all = [of("reader"), of("sends"), of("left"), a_row(1)];
    for key in &all {
        keep(&s, key, Val::Bool(true));
        // And the instant it holds until.
        s.held.lock().expect("held").insert(key.clone(), i64::MAX);
    }
    let kept = || {
        let held = s.held.lock().expect("held");
        all.each_ref()
            .map(|key| (s.queries.is_kept(key), held.contains_key(key)))
    };
    s.let_go_of_readers();
    assert_eq!(kept(), [(true, true); 4]);
    s.query_clock.0.advance(UNCLAIMED_FOR_MS);
    s.let_go_of_readers();
    let (stays, goes) = ((true, true), (false, false));
    assert_eq!(kept(), [stays, stays, goes, stays]);
}

/// The line the store's page says of its menu.
const LINE: &str = "store.page.MenuLine";

/// **As many materializations are kept as may be**, and each that an open page
/// reads, which is told of a change by its being kept. Another is made again
/// where it is asked for.
#[test]
fn as_many_materializations_are_kept_as_may_be() {
    let mut s = served_from_patches_in("examples", |app| app.to_string(), &[]);
    let few = pw_resource::Most {
        entries: 8,
        bytes: 1 << 20,
    };
    s.kept = Mutex::new(crate::materializations::Kept::new(few));
    let (_, document) = s.serve_store_document("reader", STORE_ID).expect("served");
    let line = |id: &str| s.materialized(LINE, &[Val::String(id.to_string())]);
    let is_made = |id: &str| {
        let key = Server::kept_key(LINE, &[Val::String(id.to_string())]);
        s.materializer.entry(&key).is_some()
    };
    let first = line("48").expect("another store's");
    assert!(is_made("48"));
    for i in 0..20 {
        // Of no store, and so of nothing.
        let _ = line(&format!("none-{i}"));
    }
    s.let_go_of_kept();
    let kept = s.kept.lock().expect("kept").iter().count();
    assert!(kept <= 8, "{kept} are kept");
    assert!(is_made(STORE_ID), "a page shows it");
    assert!(!is_made("48"));
    assert_eq!(line("48"), Ok(first), "and is made again");
    s.broadcast_menu(MenuOp::Insert {
        id: "flat-white".to_string(),
        name: "Flat White".to_string(),
        at: Some("cortado".to_string()),
        before: true,
    })
    .expect("the menu changes");
    let told = operations_for(&s, "reader", document);
    let text = "4 items in 1 section".to_string();
    assert!(
        told.iter()
            .any(|o| o.operation == PatchOp::ReplaceText { text: text.clone() }),
        "{told:?}"
    );
}

/// An outcome that is not known, of an interaction whose record would be `key`.
fn unknown(s: &Server, session: &str, key: &str) {
    let lost = || Err(pw_resource::CommandError::OutcomeUnknown);
    let _ = s.commands.try_command_result(key, lost);
    s.unsettled.lock().expect("unsettled").push_back(Unsettled {
        outcome: key.to_string(),
        session: session.to_string(),
        record: key.to_string(),
        kept_nothing: false,
    });
}

/// The record a commit writes of `key`, where the layer under test keeps them.
fn recorded(s: &Server, key: &str) {
    let at = u64::try_from(s.now()).expect("after the epoch");
    if s.data.keeps_interactions() {
        let row = format!(
            "INSERT INTO interactions (key, sent, answer, at_ms) \
             VALUES ($key${key}$key$, '[]', '{{}}', {at})"
        );
        let kept = s.data.execute_for_test(&row);
        assert!(kept.is_ok(), "{kept:?}");
        return;
    }
    let kept = s.materializer.command(|tx| {
        pw_materialize::Materializer::record_interaction(tx, key, "[]", "{}", at)?;
        Ok::<_, String>(Vec::new())
    });
    assert!(kept.is_ok(), "{kept:?}");
}

/// Whether `key`'s outcome is one that is not known.
fn is_unknown(s: &Server, key: &str) -> bool {
    matches!(s.commands.command_result(key), Some(Err(_)))
}

/// **An outcome that is not known is kept until its record is read**, and never
/// let go of while its session sends a command, which may be the same.
#[test]
fn an_unknown_outcome_is_kept_until_its_record_is_read() {
    let s = rendering_server();
    unknown(&s, "lost", "one");
    unknown(&s, "lost", "other");
    s.let_go_of_readers();
    s.let_go_of_readers();
    assert!(is_unknown(&s, "one") && is_unknown(&s, "other"));
    recorded(&s, "one");
    let under_way = s.visiting("lost");
    s.let_go_of_readers();
    assert!(is_unknown(&s, "one"), "its session sends one");
    drop(under_way);
    s.let_go_of_readers();
    assert!(!is_unknown(&s, "one"));
    // The other has no record: nothing says that it did not commit.
    assert!(is_unknown(&s, "other"));
    let left = s.unsettled.lock().expect("unsettled").len();
    assert_eq!(left, 1);
}

/// **A command whose outcome was not known runs once**, before it is settled
/// and after.
#[test]
fn a_command_whose_outcome_is_settled_is_not_run_again() {
    let s = rendering_server();
    let key = identity::interaction_key("lost", ADD, "press-1");
    // Its interaction is recorded as it commits, by another host's word of it.
    *s.before_commit.lock().expect("the hook") =
        Some(Box::new(move |s: &Server| recorded(s, &key)));
    let sent = adds(&s, "lost", "press-1");
    assert!(!sent.contains("\"committed\":true"), "{sent}");
    assert_eq!(s.unsettled.lock().expect("unsettled").len(), 1);
    s.let_go_of_readers();
    assert_eq!(s.unsettled.lock().expect("unsettled").len(), 0);
    assert_eq!((s.commands.commands_held(), kept(&s, "lost").0), (0, 0));
    let again = adds(&s, "lost", "press-1");
    assert!(!again.contains("\"committed\":true"), "{again}");
    assert_eq!(s.cart_value("lost"), 0);
    // And another is no one's but its own.
    let next = adds(&s, "lost", "press-2");
    assert!(next.contains("\"committed\":true"), "{next}");
    assert_eq!(s.cart_value("lost"), 1);
}
