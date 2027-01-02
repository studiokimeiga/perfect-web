//! **A page's commands run in the order the page sent them** (ADR-0305).
//!
//! Each command a page sends names the one it sent before it and has not
//! been answered (`pw-after`, that one's interaction). The network brings
//! the two in either order: under load, "Clear", pressed after "Place
//! order", arrived first, the cart was emptied, and the order was refused as
//! nothing to order. A command runs here only once the one it names has:
//! Bayou's monotonic writes, "If Write W1 precedes Write W2 in a session,
//! then, for any server S2, if W2 in DB(S2) then W1 is also in DB(S2) and
//! WriteOrder(W1,W2)" (Terry et al., PDIS 1994).
//!
//! One that names a command not yet here waits for it, a while ([`WAIT`]);
//! past that it is answered early and runs nothing, and its page sends it
//! again once the one before it is answered. One that names a command
//! answered early is answered early too: what follows a command never runs
//! before it.
//!
//! **Every wait ends** (ADR-0460). One whose names lead back to it would wait
//! for itself, and is answered early at once; one that waits for a command
//! that runs is answered early after [`RUNS`]; and past so many of the host's
//! that wait ([`Order::among`]), the next is answered [`Turn::Busy`] rather than
//! hold its connection.
//!
//! **And so many are under way at a time** ([`Order::under_way`]), of one session
//! and of the host, whatever they wait for: the one before them, their
//! session's turn, or the tables'. A command is run though its page has gone, so
//! one whose client hung up holds its connection until its turn has come.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long a command waits for the one it names to arrive: as long as a
/// page's first resend of a request that found no server may take (a second,
/// ADR-0173), and as long again for its way. A request sent before another
/// and later than this behind it was lost, not overtaken.
pub const WAIT: Duration = Duration::from_secs(2);

/// How many commands' fates one session keeps, as many as it keeps outcomes
/// (ADR-0121). One still here is never let go: it is a request in flight. Nor
/// is one that a command waits for (ADR-0460).
const KEPT: usize = 64;

/// **How long a command waits for the one it names once that one is here**
/// (ADR-0460), from when it began to wait: as long as its page waits for an
/// answer (`sendDeadline`, ADR-0381). Past it the page has given this send up,
/// and sends the command again once those before it are answered, naming none:
/// nobody is left to hear what a longer wait would end in.
pub const RUNS: Duration = Duration::from_secs(10);

/// **How many commands of one session are under way at a time** (ADR-0460):
/// more than a page has unanswered, and a sixteenth of all.
const OF_A_SESSION: usize = 16;

/// What became of a command the server was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Here: waiting for the one before it, or running.
    Here,
    /// Answered: it ran, or was refused for good. What follows it may run.
    Answered,
    /// Answered early: the one before it did not come, and its page sends it
    /// again.
    Early,
}

/// Whether a command may run, the one it names having run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Run,
    Early,
    /// As many wait as may (ADR-0460): it is not waited for, and runs nothing.
    Busy,
}

/// **A command that waits for the one it names** (ADR-0460).
struct Waits {
    number: u64,
    /// Its own interaction, where it has one: what another may name.
    interaction: Option<String>,
    after: String,
}

/// What the commands are known by.
#[derive(Default)]
struct Commands {
    /// Each session's commands, by interaction, the latest change last.
    fates: BTreeMap<String, VecDeque<(String, Fate)>>,
    /// Each session's that wait, and how many they are of all sessions.
    waiting: BTreeMap<String, Vec<Waits>>,
    waiting_in_all: usize,
    next: u64,
    /// How many of each session's are under way, and of all sessions'.
    under_way: BTreeMap<String, usize>,
    under_way_in_all: usize,
}

impl Commands {
    fn fate(&self, session: &str, interaction: &str) -> Option<Fate> {
        (self.fates.get(session))
            .and_then(|kept| kept.iter().find(|(i, _)| i == interaction))
            .map(|(_, fate)| *fate)
    }

    /// **Would `interaction`, waiting for `after`, wait for itself?** It does
    /// where `after` is itself, or waits for one that leads to it. A request
    /// closes a ring only as it begins to wait, so it is asked once, then.
    fn leads_back(&self, session: &str, interaction: &str, after: &str) -> bool {
        let waiting = self.waiting.get(session).map_or(&[][..], Vec::as_slice);
        let mut seen = BTreeSet::from([after]);
        let mut next = vec![after];
        while let Some(one) = next.pop() {
            if one == interaction {
                return true;
            }
            let named = waiting
                .iter()
                .filter(|w| w.interaction.as_deref() == Some(one))
                .map(|w| w.after.as_str());
            next.extend(named.filter(|name| seen.insert(name)));
        }
        false
    }

    fn begins_to_wait(&mut self, session: &str, interaction: Option<&str>, after: &str) -> u64 {
        let number = self.next;
        self.next += 1;
        self.waiting_in_all += 1;
        let waiting = self.waiting.entry(session.to_string()).or_default();
        waiting.push(Waits {
            number,
            interaction: interaction.map(str::to_string),
            after: after.to_string(),
        });
        number
    }

    fn waits_no_more(&mut self, session: &str, number: u64) {
        self.waiting_in_all -= 1;
        if let Some(waiting) = self.waiting.get_mut(session) {
            waiting.retain(|w| w.number != number);
            if waiting.is_empty() {
                self.waiting.remove(session);
            }
        }
    }
}

/// Each session's commands, and which of them wait.
pub struct Order {
    commands: Mutex<Commands>,
    changed: Condvar,
    /// How long one waits for a command that is not here, and in all.
    wait: Duration,
    runs: Duration,
    /// How many are under way at a time, and how many wait, of all sessions.
    host_commands: usize,
    host_waits: usize,
    /// How many times a command has begun to wait for the one it names: a
    /// test hears that one waits (and that another does not) from this, where
    /// "has not returned yet" is a silence a slow machine makes too.
    #[cfg(test)]
    waits: std::sync::atomic::AtomicUsize,
    /// Of those, how many were for a command not here at all (not one in
    /// flight): a command let go of while it ran is waited for as missing.
    #[cfg(test)]
    waits_for_arrival: std::sync::atomic::AtomicUsize,
}

impl Default for Order {
    fn default() -> Order {
        Order::waiting(WAIT)
    }
}

impl Order {
    /// An order whose commands wait `wait` for the one they name to arrive.
    pub fn waiting(wait: Duration) -> Order {
        Order {
            commands: Mutex::default(),
            changed: Condvar::new(),
            wait,
            runs: wait.max(RUNS),
            host_commands: commands_among(crate::connections::AT_MOST),
            host_waits: commands_among(crate::connections::AT_MOST) / 2,
            #[cfg(test)]
            waits: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            waits_for_arrival: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// **In a host that holds `connections`** (ADR-0460), an eighth of them may
    /// hold commands, and half of those wait here: the ones they wait for need
    /// the other half.
    pub fn among(self, connections: usize) -> Order {
        Order {
            host_commands: commands_among(connections),
            host_waits: commands_among(connections) / 2,
            ..self
        }
    }

    /// **One more of `session`'s commands under way, until what is answered here
    /// is dropped** (ADR-0460); none where as many are as may be, of its session
    /// or of the host. Asked before the command waits for anything.
    pub fn under_way(&self, session: &str) -> Option<UnderWay<'_>> {
        let mut commands = self.commands.lock().expect("order");
        let of_session = commands.under_way.get(session).map_or(0, |n| *n);
        if of_session >= OF_A_SESSION || commands.under_way_in_all >= self.host_commands {
            return None;
        }
        commands
            .under_way
            .insert(session.to_string(), of_session + 1);
        commands.under_way_in_all += 1;
        Some(UnderWay {
            order: self,
            session: session.to_string(),
        })
    }

    /// **A test's: how many commands are under way.**
    #[cfg(test)]
    pub fn under_way_in_all(&self) -> usize {
        self.commands.lock().expect("order").under_way_in_all
    }

    /// **A test's: how many times a command has begun to wait** for the one
    /// it names, for the wait to end or the one named to answer.
    #[cfg(test)]
    pub fn waits(&self) -> usize {
        self.waits.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// **A test's: how many of those waits were for a command that was not
    /// here at all**, as opposed to one here and running.
    #[cfg(test)]
    pub fn waits_for_arrival(&self) -> usize {
        self.waits_for_arrival
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// `interaction` is here for `session`. What became of it is told when
    /// the [`Arrival`] ends: answered, unless it says otherwise.
    pub fn arrive<'a>(&'a self, session: &str, interaction: &str) -> Arrival<'a> {
        self.set(session, interaction, Some(Fate::Here));
        Arrival {
            order: self,
            session: session.to_string(),
            interaction: interaction.to_string(),
            fate: Some(Fate::Answered),
        }
    }

    /// Once `after`, the command `session`'s page sent before this one, has
    /// run: [`Turn::Run`]. [`Turn::Early`] where it was answered early, did not
    /// arrive within the wait or end within [`RUNS`], or waits for this one
    /// itself, `interaction`. [`Turn::Busy`] where as many wait as may.
    pub fn follow(&self, session: &str, interaction: Option<&str>, after: &str) -> Turn {
        let began = Instant::now();
        let deadline = began + self.wait;
        let mut commands = self.commands.lock().expect("order");
        match commands.fate(session, after) {
            Some(Fate::Answered) => return Turn::Run,
            Some(Fate::Early) => return Turn::Early,
            Some(Fate::Here) | None => {}
        }
        if interaction.is_some_and(|own| commands.leads_back(session, own, after)) {
            return Turn::Early;
        }
        if commands.waiting_in_all >= self.host_waits {
            return Turn::Busy;
        }
        let number = commands.begins_to_wait(session, interaction, after);
        let turn = loop {
            let now = Instant::now();
            // Running, or waiting for its own; or not here.
            let until = match commands.fate(session, after) {
                Some(Fate::Answered) => break Turn::Run,
                Some(Fate::Early) => break Turn::Early,
                Some(Fate::Here) => began + self.runs,
                None => deadline,
            };
            if now >= until {
                break Turn::Early;
            }
            // Told first, so that a test which has heard the wait begin hears
            // what it is for too.
            #[cfg(test)]
            {
                let missing = usize::from(commands.fate(session, after).is_none());
                self.waits_for_arrival
                    .fetch_add(missing, std::sync::atomic::Ordering::SeqCst);
                self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            commands = self
                .changed
                .wait_timeout(commands, until - now)
                .expect("order")
                .0;
        };
        commands.waits_no_more(session, number);
        turn
    }

    /// How many of `session`'s commands it keeps.
    pub fn kept(&self, session: &str) -> usize {
        let commands = self.commands.lock().expect("order");
        commands.fates.get(session).map_or(0, VecDeque::len)
    }

    /// A session forgotten, its commands' fates with it.
    pub fn forget(&self, session: &str) {
        let mut commands = self.commands.lock().expect("order");
        commands.fates.remove(session);
    }

    fn set(&self, session: &str, interaction: &str, fate: Option<Fate>) {
        {
            let mut commands = self.commands.lock().expect("order");
            let Commands { fates, waiting, .. } = &mut *commands;
            // One that a command waits for stays too, until it was heard.
            let named = |i: &String| {
                (waiting.get(session)).is_some_and(|all| all.iter().any(|w| w.after == *i))
            };
            let kept = fates.entry(session.to_string()).or_default();
            kept.retain(|(i, _)| i != interaction);
            if let Some(fate) = fate {
                kept.push_back((interaction.to_string(), fate));
            }
            while kept.len() > KEPT {
                match kept
                    .iter()
                    .position(|(i, fate)| *fate != Fate::Here && !named(i))
                {
                    Some(oldest) => {
                        kept.remove(oldest);
                    }
                    None => break,
                }
            }
            if kept.is_empty() {
                fates.remove(session);
            }
        }
        self.changed.notify_all();
    }
}

/// How many commands may be under way in a host that holds `connections`: an
/// eighth of them, and one at least, or none could ever run.
fn commands_among(connections: usize) -> usize {
    (connections / 8).max(1)
}

/// A command under way, while this lives.
pub struct UnderWay<'a> {
    order: &'a Order,
    session: String,
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        let mut commands = self.order.commands.lock().expect("order");
        commands.under_way_in_all -= 1;
        if let Some(left) = commands.under_way.get_mut(&self.session) {
            *left -= 1;
            if *left == 0 {
                commands.under_way.remove(&self.session);
            }
        }
    }
}

/// A command that is here, until it is answered.
pub struct Arrival<'a> {
    order: &'a Order,
    session: String,
    interaction: String,
    fate: Option<Fate>,
}

impl Arrival<'_> {
    /// Answered early: its page sends it again.
    pub fn early(mut self) {
        self.fate = Some(Fate::Early);
    }

    /// Gone unanswered before it ran, as a connection closed: as if it never
    /// came, so what follows it waits for its page to send it again.
    pub fn vanish(mut self) {
        self.fate = None;
    }
}

impl Drop for Arrival<'_> {
    /// Answered as it ends, a panic included: what follows is never held for
    /// a command that will not answer.
    fn drop(&mut self) {
        self.order.set(&self.session, &self.interaction, self.fate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const SHORT: Duration = Duration::from_millis(200);

    /// The most a test waits for an event that must come: a bound on a
    /// hang, never on the speed of the machine.
    const MUST_HAPPEN: Duration = Duration::from_secs(10);

    /// Until `order` has seen `n` waits begin, however long that takes (and
    /// no longer than `MUST_HAPPEN`): the event a sleep guessed at.
    fn until_waits(order: &Order, n: usize) {
        let deadline = Instant::now() + MUST_HAPPEN;
        while order.waits() < n {
            assert!(Instant::now() < deadline, "{n} wait(s) never began");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_command_whose_named_one_was_answered_runs() {
        let order = Order::waiting(SHORT);
        drop(order.arrive("s", "one"));
        assert_eq!(order.follow("s", None, "one"), Turn::Run);
    }

    #[test]
    fn a_command_waits_for_the_one_it_names_to_arrive_and_run() {
        let order = Arc::new(Order::waiting(Duration::from_secs(5)));
        let ran = Arc::new(Mutex::new(Vec::new()));
        // The second is here first, and waits.
        let second = {
            let (order, ran) = (order.clone(), ran.clone());
            std::thread::spawn(move || {
                let arrival = order.arrive("s", "two");
                assert_eq!(order.follow("s", None, "one"), Turn::Run);
                ran.lock().unwrap().push("two");
                drop(arrival);
            })
        };
        until_waits(&order, 1);
        let arrival = order.arrive("s", "one");
        // Here and running: the second still waits (it began to wait again
        // for it).
        until_waits(&order, 2);
        ran.lock().unwrap().push("one");
        drop(arrival);
        second.join().unwrap();
        assert_eq!(*ran.lock().unwrap(), ["one", "two"]);
    }

    #[test]
    fn a_command_whose_named_one_never_comes_is_answered_early_after_the_wait() {
        let order = Arc::new(Order::waiting(SHORT));
        let started = Instant::now();
        let (told, answer) = std::sync::mpsc::channel();
        {
            let order = order.clone();
            std::thread::spawn(move || told.send(order.follow("s", None, "lost")));
        }
        // Watched from here: a wait with no end fails, and does not hang
        // (for as long as a hang is told by, not for as long as the wait
        // is: a cap of five waits was a speed bound a slow machine outran).
        let turn = answer
            .recv_timeout(MUST_HAPPEN)
            .expect("answered within the wait");
        assert_eq!(turn, Turn::Early);
        let waited = started.elapsed();
        assert!(waited >= SHORT, "answered early after {waited:?}");
        assert!(order.waits() >= 1, "it waited");
    }

    #[test]
    fn a_command_whose_named_one_was_answered_early_is_answered_early() {
        let order = Order::waiting(Duration::from_secs(5));
        order.arrive("s", "one").early();
        assert_eq!(order.follow("s", None, "one"), Turn::Early);
        assert_eq!(order.waits(), 0, "answered at once, without waiting");
    }

    #[test]
    fn a_command_that_vanished_is_waited_for_again() {
        let order = Arc::new(Order::waiting(Duration::from_secs(5)));
        order.arrive("s", "one").vanish();
        let follower = {
            let order = order.clone();
            std::thread::spawn(move || order.follow("s", None, "one"))
        };
        // Its page sends it again, and it runs.
        until_waits(&order, 1);
        drop(order.arrive("s", "one"));
        assert_eq!(follower.join().unwrap(), Turn::Run);
    }

    #[test]
    fn another_sessions_command_of_the_same_name_is_not_the_one_named() {
        let order = Order::waiting(SHORT);
        drop(order.arrive("other", "one"));
        assert_eq!(order.follow("s", None, "one"), Turn::Early);
    }

    #[test]
    fn a_command_still_here_is_kept_past_the_bound() {
        let order = Order::waiting(SHORT);
        let here = order.arrive("s", "first");
        for i in 0..KEPT * 2 {
            drop(order.arrive("s", &format!("i{i}")));
        }
        // The oldest answered went; the one in flight stayed, and is waited for.
        assert_eq!(order.follow("s", None, "i0"), Turn::Early);
        assert_eq!(
            order.follow("s", None, &format!("i{}", KEPT * 2 - 1)),
            Turn::Run
        );
        let waited = order.waits();
        let missing = order.waits_for_arrival();
        let waiting = std::thread::scope(|scope| {
            let follower = scope.spawn(|| order.follow("s", None, "first"));
            until_waits(&order, waited + 1);
            // It found the command in flight, and waits for it as long as it
            // runs. One let go of while it ran would be waited for as one
            // missing (until the window ends) and answered all the same once
            // it ended: only what the wait is for tells the two apart, with
            // no sleep to see the window end by.
            assert_eq!(
                order.waits_for_arrival(),
                missing,
                "the command in flight was let go of: its follower waits for it as for one missing"
            );
            let finished = follower.is_finished();
            drop(here);
            (finished, follower.join().unwrap())
        });
        assert_eq!(waiting, (false, Turn::Run));
    }

    /// **What became of one that a command waits for is kept until that one has
    /// heard it**, however many are answered meanwhile, and then goes as any.
    #[test]
    fn a_fate_that_is_waited_for_is_kept_past_the_bound() {
        let order = Order::waiting(SHORT);
        let first = order.arrive("s", "first");
        let commands = || order.commands.lock().unwrap();
        let number = commands().begins_to_wait("s", Some("second"), "first");
        drop(first);
        let many_more = |of: &str| {
            for i in 0..KEPT * 2 {
                drop(order.arrive("s", &format!("{of}{i}")));
            }
        };
        many_more("a");
        assert_eq!(commands().fate("s", "first"), Some(Fate::Answered));
        commands().waits_no_more("s", number);
        many_more("b");
        assert_eq!(commands().fate("s", "first"), None);
    }

    #[test]
    fn a_session_forgotten_takes_its_fates() {
        let order = Order::waiting(SHORT);
        drop(order.arrive("s", "one"));
        order.forget("s");
        assert_eq!(order.follow("s", None, "one"), Turn::Early);
    }

    /// What `ask` answers, watched from here: a wait with no end fails its
    /// test, and does not hang it.
    fn told(order: &Arc<Order>, ask: impl FnOnce(&Order) -> Turn + Send + 'static) -> Told {
        let (told, answer) = std::sync::mpsc::channel();
        let order = order.clone();
        std::thread::spawn(move || told.send(ask(&order)));
        Told(answer)
    }

    struct Told(std::sync::mpsc::Receiver<Turn>);

    impl Told {
        fn turn(&self) -> Turn {
            (self.0.recv_timeout(MUST_HAPPEN)).expect("a wait that ends")
        }
    }

    /// `own`, here and waiting for `after`, as its request does it.
    fn sent(order: &Arc<Order>, own: &str, after: &str) -> Told {
        let (own, after) = (own.to_string(), after.to_string());
        told(order, move |order| {
            let arrival = order.arrive("s", &own);
            let turn = order.follow("s", Some(&own), &after);
            if turn != Turn::Run {
                arrival.early();
            }
            turn
        })
    }

    /// An order none of whose deadlines a test reaches.
    fn patient() -> Arc<Order> {
        Arc::new(Order::waiting(Duration::from_secs(60)))
    }

    /// **A command that names itself is answered early at once.**
    #[test]
    fn a_command_that_names_itself_is_answered_early() {
        let order = patient();
        assert_eq!(sent(&order, "one", "one").turn(), Turn::Early);
        assert_eq!(order.waits(), 0, "it never waits");
    }

    /// **So is one whose names lead back to it**, and those that waited for it
    /// with it, however many they are and whichever came first.
    #[test]
    fn commands_that_wait_for_each_other_are_answered_early() {
        for many in [2, 3, 7] {
            let order = patient();
            let name = |i: usize| format!("i{}", i % many);
            let mut ring = Vec::new();
            for i in 0..many - 1 {
                ring.push(sent(&order, &name(i), &name(i + 1)));
                until_waits(&order, i + 1);
            }
            ring.push(sent(&order, &name(many - 1), &name(0)));
            for one in &ring {
                assert_eq!(one.turn(), Turn::Early, "a ring of {many}");
            }
            // And one of no ring that waits for one of it.
            assert_eq!(sent(&order, "after", "i0").turn(), Turn::Early);
        }
    }

    /// **A line is no ring**, the last here first, nor is a command sent twice:
    /// each runs, after the one it names.
    #[test]
    fn a_line_of_commands_runs_in_its_order() {
        let order = patient();
        let ran = Arc::new(Mutex::new(Vec::new()));
        let mut line = Vec::new();
        for i in (1..20).rev() {
            let ran = ran.clone();
            line.push(told(&order, move |order| {
                let arrival = order.arrive("s", &format!("i{i}"));
                let turn = order.follow("s", Some(&format!("i{i}")), &format!("i{}", i - 1));
                ran.lock().unwrap().push(i);
                drop(arrival);
                turn
            }));
            until_waits(&order, line.len());
        }
        let again = told(&order, |order| order.follow("s", Some("i19"), "i18"));
        until_waits(&order, 20);
        drop(order.arrive("s", "i0"));
        for one in line.iter().chain([&again]) {
            assert_eq!(one.turn(), Turn::Run);
        }
        assert_eq!(*ran.lock().unwrap(), (1..20).collect::<Vec<_>>());
        let commands = order.commands.lock().unwrap();
        assert!(commands.waiting.is_empty() && commands.waiting_in_all == 0);
    }

    /// **The wait for one that runs ends too**, later than the wait for one
    /// that is not here.
    #[test]
    fn a_command_does_not_wait_for_ever_for_one_that_runs() {
        assert_eq!(Order::default().runs, RUNS);
        let order = Arc::new(Order {
            runs: SHORT * 2,
            ..Order::waiting(SHORT)
        });
        let _runs = order.arrive("s", "one");
        let started = Instant::now();
        assert_eq!(sent(&order, "two", "one").turn(), Turn::Early);
        let waited = started.elapsed();
        assert!(waited >= SHORT * 2, "answered early after {waited:?}");
    }

    /// **As many of a session are under way as may be**, and the next is told so
    /// at once; another session's are meanwhile, and a place is free again once
    /// its command is answered.
    #[test]
    fn as_many_commands_of_a_session_are_under_way_as_may_be() {
        let order = Order::default();
        let mut here: Vec<_> = (0..OF_A_SESSION)
            .map(|_| order.under_way("s").expect("a place"))
            .collect();
        assert!(order.under_way("s").is_none());
        assert!(order.under_way("other").is_some());
        here.pop();
        here.push(order.under_way("s").expect("its place, free again"));
        assert!(order.under_way("s").is_none());
        drop(here);
        let commands = order.commands.lock().unwrap();
        assert!(commands.under_way.is_empty() && commands.under_way_in_all == 0);
    }

    /// **As many of the host's are as may be**: an eighth of its connections,
    /// and one at least.
    #[test]
    fn as_many_commands_of_all_are_under_way_as_may_be() {
        assert_eq!(Order::default().host_commands, 256);
        assert!(Order::default().among(4).under_way("s").is_some());
        let order = Order::default().among(24);
        let mut here: Vec<_> = (0..3)
            .map(|i| order.under_way(&format!("s{i}")).expect("a place"))
            .collect();
        assert!(order.under_way("over").is_none());
        here.pop();
        assert!(order.under_way("over").is_some());
    }

    /// **As many of the host's wait as may**, half of those under way; one that
    /// need not wait runs meanwhile.
    #[test]
    fn as_many_commands_of_all_wait_as_may() {
        assert_eq!(Order::default().host_waits, 128);
        let order = Arc::new(Order::waiting(Duration::from_secs(60)).among(48));
        let waiting: Vec<Told> = (0..3)
            .map(|i| {
                told(&order, move |order| {
                    order.follow(&format!("s{i}"), None, "one")
                })
            })
            .collect();
        until_waits(&order, 3);
        let over = told(&order, |order| order.follow("s", None, "one"));
        assert_eq!(over.turn(), Turn::Busy);
        drop(order.arrive("s", "one"));
        let runs = told(&order, |order| order.follow("s", None, "one"));
        assert_eq!(runs.turn(), Turn::Run);
        drop(order.arrive("s0", "one"));
        assert_eq!(waiting[0].turn(), Turn::Run);
        let _in_its_place = told(&order, |order| order.follow("s", None, "two"));
        until_waits(&order, 4);
    }
}
