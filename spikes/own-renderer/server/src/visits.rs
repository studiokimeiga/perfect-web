//! **What is kept of the sessions that send commands** (ADR-0460): how long,
//! and how much of it at most.
//!
//! A command leaves something behind for its page to ask for again: its
//! outcome (ADR-0121), its place in its page's order (ADR-0305), and that it
//! is in what the page is shown (ADR-0172). A session that had a page open was
//! let go of with its last page. One that sent a command and had none was kept
//! for as long as the host ran.
//!
//! This says which sessions to let go of. What is kept of each is where it
//! was, and `Server::let_go_of_commands` lets go of it.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// **How long after its last command a session with no page is kept**: longer
/// than a page goes on sending one again (ADR-0173). A send has ten seconds,
/// and at most thirty pass before the next, so the store's two resends are
/// done within 33, and seventeen would be done within these ten minutes.
pub(crate) const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

/// **How many sessions, and how many bytes of their commands, are kept.**
/// A session is a few hundred bytes for each of its last 64 commands, and
/// what they answered.
pub(crate) const AT_MOST: Most = Most {
    sessions: 16_384,
    bytes: 64 << 20,
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Most {
    pub sessions: usize,
    pub bytes: usize,
}

struct Visit {
    /// When it last began or ended a command.
    last: Instant,
    /// Its commands that are not answered yet.
    under_way: usize,
    bytes: usize,
}

/// The sessions that sent a command and are not let go of yet.
pub(crate) struct Visits {
    sessions: BTreeMap<String, Visit>,
    bytes: usize,
    most: Most,
}

impl Visits {
    pub(crate) fn new(most: Most) -> Visits {
        Visits {
            sessions: BTreeMap::new(),
            bytes: 0,
            most,
        }
    }

    /// `session` has one more command under way.
    pub(crate) fn begin(&mut self, session: &str, now: Instant) {
        let visit = self.sessions.entry(session.to_string()).or_insert(Visit {
            last: now,
            under_way: 0,
            bytes: 0,
        });
        visit.last = now;
        visit.under_way += 1;
    }

    /// One of them ended, and `bytes` are kept of the session now.
    pub(crate) fn end(&mut self, session: &str, now: Instant, bytes: usize) {
        let Some(visit) = self.sessions.get_mut(session) else {
            return;
        };
        visit.last = now;
        visit.under_way -= 1;
        self.bytes = self.bytes - visit.bytes + bytes;
        visit.bytes = bytes;
    }

    pub(crate) fn holds(&self, session: &str) -> bool {
        self.sessions.contains_key(session)
    }

    /// Whether `session` has a command that is not answered yet.
    pub(crate) fn is_under_way(&self, session: &str) -> bool {
        let visit = self.sessions.get(session);
        visit.is_some_and(|visit| visit.under_way != 0)
    }

    pub(crate) fn sessions(&self) -> impl Iterator<Item = String> + '_ {
        self.sessions.keys().cloned()
    }

    /// Whether more is kept than may be.
    pub(crate) fn is_full(&self) -> bool {
        self.is_past(self.most)
    }

    fn is_past(&self, most: Most) -> bool {
        self.sessions.len() > most.sessions || self.bytes > most.bytes
    }

    /// **The sessions to let go of now**, which are no longer held here:
    /// - each that sent nothing for [`KEPT_FOR`] and has no page open;
    /// - where more is kept than may be, those whose last command is the
    ///   longest ago, the ones with no page open first, until an eighth is
    ///   free, so that the next few thousand need not look again.
    ///
    /// Never one with a command under way.
    pub(crate) fn let_go(&mut self, now: Instant, is_open: impl Fn(&str) -> bool) -> Vec<String> {
        let at_rest = |visit: &Visit| visit.under_way == 0;
        let mut gone: Vec<String> = (self.sessions.iter())
            .filter(|(_, visit)| at_rest(visit))
            .filter(|(_, visit)| now.saturating_duration_since(visit.last) >= KEPT_FOR)
            .filter(|(session, _)| !is_open(session))
            .map(|(session, _)| session.clone())
            .collect();
        for session in &gone {
            self.remove(session);
        }
        if self.is_full() {
            let mut oldest: Vec<(bool, Instant, String)> = (self.sessions.iter())
                .filter(|(_, visit)| at_rest(visit))
                .map(|(session, visit)| (is_open(session), visit.last, session.clone()))
                .collect();
            oldest.sort();
            let enough = Most {
                sessions: self.most.sessions - self.most.sessions / 8,
                bytes: self.most.bytes - self.most.bytes / 8,
            };
            for (_, _, session) in oldest {
                if !self.is_past(enough) {
                    break;
                }
                self.remove(&session);
                gone.push(session);
            }
        }
        gone
    }

    fn remove(&mut self, session: &str) {
        if let Some(visit) = self.sessions.remove(session) {
            self.bytes -= visit.bytes;
        }
    }

    /// **A test's: every session's last command, `by` longer ago.**
    #[cfg(test)]
    pub(crate) fn age(&mut self, by: Duration) {
        for visit in self.sessions.values_mut() {
            visit.last = visit.last.checked_sub(by).expect("a time before now");
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.sessions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEW: Most = Most {
        sessions: 8,
        bytes: 8_000,
    };

    fn sent(visits: &mut Visits, session: &str, at: Instant, bytes: usize) {
        visits.begin(session, at);
        visits.end(session, at, bytes);
    }

    #[test]
    fn a_session_is_kept_while_its_page_may_ask_again_and_no_longer() {
        let mut visits = Visits::new(FEW);
        let then = Instant::now();
        sent(&mut visits, "s", then, 100);
        let nearly = then + KEPT_FOR - Duration::from_secs(1);
        assert!(visits.let_go(nearly, |_| false).is_empty());
        // With a page open it is kept as long as the page is.
        assert!(visits.let_go(then + KEPT_FOR, |_| true).is_empty());
        assert_eq!(visits.let_go(then + KEPT_FOR, |_| false), ["s"]);
        assert_eq!((visits.len(), visits.bytes), (0, 0));
    }

    #[test]
    fn a_session_with_a_command_under_way_is_never_let_go_of() {
        let mut visits = Visits::new(FEW);
        let then = Instant::now();
        visits.begin("s", then);
        visits.begin("s", then);
        visits.end("s", then, 9_000);
        assert!(visits.is_full());
        let later = then + KEPT_FOR * 2;
        assert!(visits.let_go(later, |_| false).is_empty());
        visits.end("s", later, 9_000);
        assert_eq!(visits.let_go(later, |_| false), ["s"]);
    }

    #[test]
    fn past_the_most_the_oldest_without_a_page_go_first() {
        let mut visits = Visits::new(FEW);
        let then = Instant::now();
        for i in 0..9u64 {
            let session = format!("s{i}");
            assert!(!visits.is_full(), "{i} are not too many");
            sent(&mut visits, &session, then + Duration::from_secs(i), 1);
        }
        assert!(visits.is_full());
        // The oldest of all has a page open, and stays; an eighth is free.
        let now = then + Duration::from_secs(9);
        assert_eq!(visits.let_go(now, |s| s == "s0"), ["s1", "s2"]);
        assert!(visits.holds("s0") && visits.holds("s8"));
        // And goes where there is no other.
        let mut visits = Visits::new(FEW);
        for i in 0..9u64 {
            sent(&mut visits, &format!("s{i}"), then, 1);
        }
        assert_eq!(visits.let_go(now, |_| true).len(), 2);
    }

    #[test]
    fn what_a_few_sessions_keep_is_counted_too() {
        let mut visits = Visits::new(FEW);
        let then = Instant::now();
        for i in 0..4u64 {
            let session = format!("s{i}");
            // Counted as it is now, and not again for each command.
            sent(&mut visits, &session, then + Duration::from_secs(i), 1_900);
            sent(&mut visits, &session, then + Duration::from_secs(i), 2_000);
        }
        assert!(!visits.is_full());
        sent(&mut visits, "s4", then + Duration::from_secs(4), 1);
        assert!(visits.is_full());
        let now = then + Duration::from_secs(5);
        assert_eq!(visits.let_go(now, |_| false), ["s0"]);
    }
}
