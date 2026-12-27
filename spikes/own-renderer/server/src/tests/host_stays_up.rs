//! ADR-0446: **a host takes what it can hold**. What it counts, what it waits
//! for, and what it says of a thread that panicked. The host as a process, its
//! end among the rest, is `tests/production.rs`'s.

use super::*;
use crate::connections::{Connections, at_most};
use std::time::{Duration, Instant};

/// The last place is given once, whoever asks for it at the same time, and
/// again when it is given back.
#[test]
fn a_host_takes_as_many_as_it_says() {
    let connections = Arc::new(Connections::new(4));
    let start = std::sync::Barrier::new(16);
    let entered: Vec<_> = std::thread::scope(|scope| {
        let asks: Vec<_> = (0..16)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    connections.enter()
                })
            })
            .collect();
        let answers = asks.into_iter().map(|ask| ask.join().expect("asked"));
        answers.flatten().collect()
    });
    assert_eq!((entered.len(), connections.open()), (4, 4));
    // Said at once, all of those before it, and then not for a minute.
    assert_eq!(connections.turned_away(), Some(12));
    assert!(connections.enter().is_none());
    assert_eq!(connections.turned_away(), None);
    drop(entered);
    assert_eq!(connections.open(), 0);
    assert!(connections.enter().is_some());
}

/// What a page holds for its subscription leaves a quarter to everything else.
#[test]
fn subscriptions_leave_room_for_a_press() {
    let connections = Connections::new(8);
    let mut held: Vec<_> = (0..6).map(|_| connections.hold().expect("held")).collect();
    assert!(connections.hold().is_none());
    held.pop();
    assert!(connections.hold().is_some());
}

/// One kept for its next request has a place for as long as it asks nothing.
#[test]
fn kept_connections_leave_room_for_a_press() {
    let connections = Arc::new(Connections::new(32));
    let mut open: Vec<_> = (0..4).map(|_| connections.enter()).collect();
    assert!(connections.may_keep(256), "an eighth of them");
    assert!(!connections.may_keep(3), "as few as its caller says");
    open.push(connections.enter());
    assert!(!connections.may_keep(256), "one more than an eighth");
}

/// A host waits for what is open to close, and no longer than it says.
#[test]
fn a_host_waits_for_what_it_is_answering() {
    let connections = Arc::new(Connections::new(4));
    let entered = connections.enter().expect("a place");
    let began = Instant::now();
    assert_eq!(connections.closed_within(Duration::from_millis(50)), 1);
    assert!(began.elapsed() >= Duration::from_millis(50));
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(entered);
        });
        let began = Instant::now();
        assert_eq!(connections.closed_within(Duration::from_secs(60)), 0);
        assert!(began.elapsed() < Duration::from_secs(30), "told at once");
    });
}

#[test]
fn how_many_it_takes_is_a_number_a_process_can_hold() {
    assert_eq!(at_most(None), Ok(2048));
    for (said, takes) in [("4", 4), ("65536", 65_536)] {
        assert_eq!(at_most(Some(said.to_string())), Ok(takes));
    }
    for said in ["3", "65537", "-4", "many"] {
        let takes = at_most(Some(said.to_string()));
        assert!(
            matches!(&takes, Err(why) if why.contains("PW_CONNECTIONS")),
            "{said}: {takes:?}"
        );
    }
}

/// **One who takes nothing of its answer holds a thread no longer than a
/// write may wait.**
#[test]
fn an_answer_nobody_takes_ends() {
    let mut s = served_feed();
    s.server.write_at_most = Duration::from_millis(100);
    // More than the sockets between them hold.
    let large = vec![b'x'; 64 << 20];
    std::fs::write(s.dist.join("large.css"), large).expect("a large file");
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let at = listener.local_addr().expect("address");
    let mut client = TcpStream::connect(at).expect("connect");
    client
        .write_all(b"GET /large.css HTTP/1.1\r\nHost: a\r\n\r\n")
        .expect("asked");
    let (stream, _) = listener.accept().expect("accept");
    let answered = std::thread::spawn(move || handle(&s, stream));
    let until = Instant::now() + Duration::from_secs(10);
    while !answered.is_finished() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let ended = answered.is_finished();
    // It had begun: what the sockets held is there.
    let mut some = [0; 12];
    client.read_exact(&mut some).expect("an answer begun");
    assert_eq!(&some, b"HTTP/1.1 200");
    drop(client);
    assert!(ended, "it waited for a reader who takes nothing");
}

/// **A page that is waited with is let go of at once**: no look of its own
/// would end it before its hold does.
#[test]
fn a_host_that_stops_wakes_what_waits() {
    let mut s = rendering_server();
    s.wake_at_least = Duration::from_secs(60);
    let (_, document) = s.serve_document("waits");
    let s = &s;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let at = listener.local_addr().expect("address");
    let _page = TcpStream::connect(at).expect("connect");
    let mut held = Conn::of(listener.accept().expect("accept").0);
    let ended_after = std::thread::scope(|scope| {
        let open =
            scope.spawn(move || stream_open(s, &mut held, "waits", false, document, document));
        until("the stream waiting on the table", || {
            s.pending.waiters() == 1
        });
        let told = Instant::now();
        s.stop(at.port());
        open.join().expect("ended");
        told.elapsed()
    });
    // Its hold is two seconds here.
    assert!(ended_after < Duration::from_secs(1), "{ended_after:?}");
}

/// A host told to stop begins no scheduled run more.
#[test]
fn a_host_that_stops_begins_no_scheduled_run() {
    let s = served_feed();
    s.connections.stop();
    let runs = std::thread::spawn(move || s.run_when_due());
    let until = Instant::now() + Duration::from_secs(10);
    while !runs.is_finished() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(runs.is_finished(), "it goes on running what is due");
}

/// The panic [`a_panic_says_where_it_was_and_not_what_it_said`] looks at, in
/// a process of its own: how a process says one is the whole process's.
#[test]
#[ignore = "run by a_panic_says_where_it_was_and_not_what_it_said"]
fn a_thread_that_panics() {
    production::hide_panics();
    let _ = std::thread::spawn(|| panic!("canary, whose words are a reader's")).join();
}

#[test]
fn a_panic_says_where_it_was_and_not_what_it_said() {
    let ran = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "tests::host_stays_up::a_thread_that_panics"])
        .args(["--ignored", "--nocapture"])
        .output()
        .expect("it runs");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
    let line = said.lines().find(|line| line.contains("a thread panicked"));
    assert!(
        line.is_some_and(|line| line.contains("host_stays_up.rs:")),
        "{said:?}"
    );
    // Its words are not in this one's either.
    assert!(!said.contains("canary"), "it says what the panic said");
}
