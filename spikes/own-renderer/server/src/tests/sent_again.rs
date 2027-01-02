//! **A press sent again is run once** (ADR-0121, ADR-0381, ADR-0460),
//! whatever its command declares.
//!
//! A page sends a command again under its interaction where no answer came in
//! time: as the command's `retry` says, which a program may write beside
//! `idempotent_by` alone, and, whatever it declares, where it had waited for
//! the page's command before it. The host then answers what the first did:
//! while that one still runs, and once it has committed; in memory, and on
//! PostgreSQL, by the host that ran it and by another. Until ADR-0460 a
//! command that declares no `idempotent_by` ran each time it was sent.

use super::tables::Asserted;
use super::tables_pg::{Schema, database, serve};
use super::*;
use std::sync::mpsc::channel;

const TALLIES: &str = "\
module Tallies

type Tally = Tally { id: String, count: Int }

table Tallies
    row     Tally
    key     id
    bounded 100
    written by anyone
";

/// Two commands that count how often they ran: one says what it is idempotent
/// by, one does not.
const APP: &str = r#"
module tally.app

import List
import Tallies.{ Tally }
import Tallies

source Counts
    holds        Tallies
    transactions serializable
    reads        strong
    changes      none

query Every() -> List<Tally>
    consistency strong
{
    Tallies.all()
}

opaque type InteractionId = String

command keyed(id: String) -> ()
    requires      Anyone
    idempotent_by InteractionId
    transaction   serializable
    invalidates   Every()
{
    let count = match Tallies.get(id) {
        Some(tally) => tally.count + 1,
        None => 1,
    }
    Tallies.put(Tally { id: id, count: count })
}

command plain(id: String) -> ()
    requires    Anyone
    transaction serializable
    invalidates Every()
{
    let count = match Tallies.get(id) {
        Some(tally) => tally.count + 1,
        None => 1,
    }
    Tallies.put(Tally { id: id, count: count })
}

page Home() {
    route "/"

    let tallies = query Every()

    view {
        <title>Tallies</title>
        <ul>{#each tallies as tally (tally.id)}<li>{tally.id} ran {tally.count}.</li>{/each}</ul>
    }
}
"#;

const COMMANDS: [&str; 2] = ["tally.app.keyed", "tally.app.plain"];

pub(super) fn program() -> (tempfile::TempDir, std::path::PathBuf) {
    super::tables::built(&[], &[("Tallies.pw", TALLIES), ("app.pw", APP)])
}

/// `command`, sent to count its own runs, and answered as one that committed.
pub(super) fn sent(s: &Server, command: &str, interaction: Option<&str>) {
    let answer = s
        .command_answer(
            command,
            "reader",
            &[serde_json::json!(command)],
            interaction,
        )
        .asserted("the command is answered");
    assert!(answer.committed, "{command}: {:?}", answer.why);
}

/// Whether `command` has run so many times, as the page says it.
pub(super) fn ran(s: &Server, command: &str, times: usize) {
    let page: String = fetched_as(s, "/", Some("reader"))
        .into_iter()
        .map(|(_, part)| part)
        .collect();
    let page = visible(&page);
    let says = format!("{command} ran {times}.");
    assert!(page.contains(&says), "not `{says}`: {page}");
}

/// Sent again while the first still runs, and once it has committed; and the
/// next press, which is another.
fn sent_again(s: &Server) {
    for command in COMMANDS {
        let (runs, is_running) = channel();
        let (goes_on, may_go_on) = channel::<()>();
        *s.before_command_authority.lock().expect("hook") = Some(Box::new(move |_| {
            let _ = runs.send(());
            let _ = may_go_on.recv_timeout(MUST_HAPPEN);
        }));
        std::thread::scope(|scope| {
            let first = scope.spawn(|| sent(s, command, Some("press-1")));
            is_running
                .recv_timeout(MUST_HAPPEN)
                .asserted("the first runs");
            let again = scope.spawn(|| sent(s, command, Some("press-1")));
            // Time for it to come as far as it does; one that is slow is sent
            // after the first's commit, which must answer it too.
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert!(!again.is_finished(), "{command}: the first still runs");
            let _ = goes_on.send(());
            first.join().asserted("the first");
            again.join().asserted("the second");
        });
        ran(s, command, 1);
        // Once it has committed.
        sent(s, command, Some("press-1"));
        ran(s, command, 1);
        sent(s, command, Some("press-2"));
        ran(s, command, 2);
    }
}

#[test]
fn a_press_sent_again_runs_once() {
    let (_dir, out) = program();
    let s = Server::from_build(out.clone(), out).asserted("served");
    sent_again(&s);
    // Sent by no page, it has no name to be known by, and runs as written.
    for times in 3..5 {
        sent(&s, "tally.app.plain", None);
        ran(&s, "tally.app.plain", times);
    }
    // One name, and something else asked: no press of a page's.
    for command in COMMANDS {
        let other = [serde_json::json!("two")];
        let answer = s.command_answer(command, "reader", &other, Some("press-1"));
        assert!(answer.is_err(), "{command}: {answer:?}");
    }
}

#[test]
fn a_press_sent_again_runs_once_on_postgresql() {
    let Some(url) = database() else { return };
    let (_dir, out) = program();
    let schema = Schema::new(&url, "again");
    let (a, b) = (serve(&out, &schema), serve(&out, &schema));
    sent_again(&a);
    // Another host of the deployment, or this one after a new release.
    for command in COMMANDS {
        sent(&b, command, Some("press-1"));
        ran(&b, command, 2);
        sent(&b, command, Some("press-3"));
        ran(&b, command, 3);
    }
}
