//! ADR-0460: **as many values are kept as may be**, the least recently used go
//! first, and one that is gone is asked of its origin again, never served stale.

use pw_resource::*;
use std::sync::mpsc;
use std::time::Duration;

/// As many as eight, whatever they come to.
const FEW: Most = Most {
    entries: 8,
    bytes: 1_000_000,
};

fn keeping(most: Most) -> (Resources, Clock) {
    let clock = Clock::new();
    (Resources::bounded(clock.clone(), most, String::len), clock)
}

fn row(n: usize) -> Key {
    Key::new("rows", &n.to_string())
}

fn rows() -> Manifest {
    Manifest::new("rows")
}

/// `key` read: whether its origin was asked.
fn asks(rt: &Resources, key: &Key) -> bool {
    match rt.fetch(&rows(), key, |_| Ok(key.key.clone())) {
        Fetched::Fresh(value) => value == key.key,
        Fetched::FromCache(value) if value == key.key => false,
        other => panic!("{other:?}"),
    }
}

fn is_stored(rt: &Resources, key: &Key) -> bool {
    rt.public_cache_contents().iter().any(|(k, _)| k == key)
}

#[test]
fn past_the_most_the_least_recently_used_go() {
    let (rt, _) = keeping(FEW);
    for n in 0..8 {
        assert!(asks(&rt, &row(n)));
    }
    // As many as may be are all kept, and the first is used again.
    assert_eq!(rt.stored(), 8);
    assert!(!asks(&rt, &row(0)));
    assert!(asks(&rt, &row(8)));
    let left: Vec<usize> = (0..9).filter(|n| is_stored(&rt, &row(*n))).collect();
    assert_eq!(left, [0, 3, 4, 5, 6, 7, 8], "an eighth is free");
    // One that went is asked of its origin again, and is kept again.
    assert!(asks(&rt, &row(1)));
    assert!(!asks(&rt, &row(1)));
}

#[test]
fn what_the_values_come_to_is_held_to_the_most_too() {
    let (rt, _) = keeping(Most {
        entries: 1_000,
        bytes: 8_000,
    });
    let long = |n: usize, bytes: usize| {
        let read = rt.fetch(&rows(), &row(n), |_| Ok("x".repeat(bytes)));
        assert!(matches!(read, Fetched::Fresh(v) if v.len() == bytes));
    };
    for n in 0..100 {
        long(n, 700);
        assert!(
            rt.stored_bytes() <= 8_000,
            "{} after {n}",
            rt.stored_bytes()
        );
    }
    assert!((5..=9).contains(&rt.stored()), "{} are kept", rt.stored());
    // A value too large to keep is given to its reader, and nothing goes for it.
    let before = rt.stored();
    long(100, 1_001);
    assert_eq!(rt.stored(), before);
    // What goes, however it goes, is counted no longer.
    rt.invalidate_key(&row(99));
    rt.invalidate_where("rows", |key| key == "98");
    assert_eq!(rt.stored(), before - 2);
    rt.evict_where(|key| key.key == "97");
    rt.invalidate("rows");
    assert_eq!((rt.stored(), rt.stored_bytes()), (0, 0));
    // And one kept again is counted once.
    long(1, 700);
    let once = rt.stored_bytes();
    rt.expire("rows");
    long(1, 700);
    assert_eq!(rt.stored_bytes(), once);
}

#[test]
fn a_value_that_is_read_stays() {
    let (rt, _) = keeping(FEW);
    asks(&rt, &row(0));
    let reader = rt.subscribe(&row(0));
    for n in 1..50 {
        asks(&rt, &row(n));
    }
    assert!(is_stored(&rt, &row(0)));
    assert!(rt.stored() <= 8);
    drop(reader);
    for n in 50..60 {
        asks(&rt, &row(n));
    }
    assert!(!is_stored(&rt, &row(0)));
}

/// **One that is being computed is computed once**, for all who wait for it,
/// however many others are asked for meanwhile.
#[test]
fn a_value_that_is_awaited_is_computed_once() {
    let (rt, _) = keeping(FEW);
    let slow = Key::new("rows", "slow");
    let (started, begun) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    // Nothing is asserted until both have ended: the first waits for a word.
    let (is_known, one, two) = std::thread::scope(|scope| {
        let (rt, slow) = (&rt, &slow);
        let first = scope.spawn(move || {
            rt.fetch(&rows(), slow, |_| {
                started.send(()).unwrap();
                resume.recv().unwrap();
                Ok("computed".into())
            })
        });
        begun.recv_timeout(Duration::from_secs(5)).unwrap();
        for n in 0..50 {
            asks(rt, &row(n));
        }
        let is_known = rt.is_kept(slow);
        let second = scope.spawn(move || rt.fetch(&rows(), slow, |_| Ok("again".into())));
        let joined = Trace::RequestDeduplicated { key: slow.clone() };
        while !second.is_finished() && !rt.trace().contains(&joined) {
            std::thread::yield_now();
        }
        release.send(()).unwrap();
        (is_known, first.join().unwrap(), second.join().unwrap())
    });
    assert!(is_known, "it is asked for");
    assert!(matches!(one, Fetched::Fresh(ref v) if v == "computed"));
    assert!(matches!(two, Fetched::Deduplicated(ref v) if v == "computed"));
}

/// **A change is known of a value that went before it**: a reader whose
/// snapshot is older reads alone, and fills nothing.
#[test]
fn a_change_is_known_of_a_value_that_is_gone() {
    let (rt, _) = keeping(FEW);
    asks(&rt, &row(0));
    let before = rt.epoch();
    for n in 1..20 {
        asks(&rt, &row(n));
    }
    assert!(!rt.is_kept(&row(0)));
    rt.invalidate_key(&row(0));
    let old = rt.fetch_cancellable_as_of(&rows(), &row(0), before, |_, _| Ok("old".into()));
    assert!(matches!(old, Fetched::Fresh(ref v) if v == "old"));
    assert!(!rt.is_kept(&row(0)), "what may be older is not kept");
    let new = rt.fetch_cancellable_as_of(&rows(), &row(0), rt.epoch(), |_, _| Ok("new".into()));
    assert!(matches!(new, Fetched::Fresh(ref v) if v == "new"));
    assert!(is_stored(&rt, &row(0)));
}

#[test]
fn what_no_one_was_given_lately_is_forgotten_where_it_is_named() {
    let (rt, clock) = keeping(FEW);
    for n in 0..4 {
        asks(&rt, &row(n));
    }
    let reader = rt.subscribe(&row(3));
    clock.advance(59);
    assert!(!asks(&rt, &row(2)));
    let forget = || rt.forget_unused(60, |key| key.key != "1");
    forget();
    assert_eq!(rt.stored(), 4);
    clock.advance(1);
    forget();
    let left: Vec<usize> = (0..4).filter(|n| is_stored(&rt, &row(*n))).collect();
    // 1 is not named, 2 was given since, and 3 has a reader.
    assert_eq!(left, [1, 2, 3]);
    drop(reader);
}

/// **An unknown outcome goes once its caller knows it**, and nothing else does
/// by that way.
#[test]
fn only_an_unknown_outcome_is_settled() {
    let rt = Resources::new(Clock::new());
    let _ = rt.try_command_result("lost", || Err(CommandError::OutcomeUnknown));
    assert_eq!(rt.command("known", || "answer".into()), "answer");
    assert!(!rt.settle_command("known") && !rt.settle_command("never"));
    let under_way = rt.command("under-way", || {
        assert!(!rt.settle_command("under-way"));
        "answer".into()
    });
    assert_eq!((under_way.as_str(), rt.commands_held()), ("answer", 3));
    assert!(rt.settle_command("lost"));
    assert_eq!(rt.commands_held(), 2);
}
