#!/usr/bin/env python3
"""ADR-0453: what a guest set going follows them to their account.

Each control undoes one rule. The payments a guest began and the runs their
commands scheduled are their account's from the transaction that signs them in;
a payment is settled, and canceled, as whose it is; an outcome heard again is
the same outcome, run again only where it kept nothing. Memory keeps them in the
host's materializer and PostgreSQL in the tables' schema, so each layer's own
statements have controls of their own.

They need a database: `PW_TABLES_DATABASE_URL` (or `PW_STORE_DATABASE_URL`,
`PW_FEED_DATABASE_URL`), a throwaway one, which each test uses in a schema of
its own. Without one the PostgreSQL half of each test passes doing nothing, so
the script refuses to run.

Strict, as the other controls of this kind: the shared native assertion
validator (each failing test fails at one `assert` in the named sources), the
exact test inventory on the baseline and every control, every source restored
and checked by digest. A build, timeout or other panic is an invalid run, never
a kill; the first invalid or surviving control stops it. Run from the
repository root, whole.
"""
import hashlib
import os
from pathlib import Path
import subprocess
import sys

import cargo_assertion_results
import mutation_source
import producer_process

ROOT = Path(__file__).resolve().parent.parent
SERVER = ROOT / "spikes/own-renderer/server/src"
MAIN = SERVER / "main.rs"
PAYMENTS = SERVER / "payments.rs"
LAYER = SERVER / "tables_pg.rs"
MEMORY = ROOT / "runtime/pw-materialize/src/lib.rs"
POSTGRES = ROOT / "runtime/pw-table-postgres/src/platform.rs"

NAMES = [f"tests::guests_work::{name}" for name in (
    "a_payment_a_guest_began_is_settled_as_the_account_they_signed_in_to",
    "a_payment_settled_as_a_guest_is_the_same_outcome_heard_again_as_their_account",
    "a_guest_who_signs_in_as_their_payment_is_settled_has_it_settled_as_their_account",
    "a_settlement_that_failed_is_run_again_when_the_provider_says_it_again",
    "a_payment_a_guest_began_is_canceled_by_their_account_alone",
    "the_command_that_signs_a_guest_in_may_cancel_their_payment",
    "a_run_a_guest_scheduled_is_run_as_the_account_they_signed_in_to",
    "of_a_guests_run_and_their_accounts_the_later_scheduled_stays",
    "the_command_that_signs_a_guest_in_may_cancel_their_run",
    "a_guests_or_their_accounts_run_still_to_run_stays_over_a_failed_one",
    "a_guest_who_signs_in_at_another_host_waits_for_their_payment_to_be_settled",
)]
COMMAND = ["cargo", "test", "--quiet", "--locked", "-p", "pw-dev-server", "--bin", "pw-dev-server",
           "--", *NAMES, "--exact", "--test-threads=4", "--format=pretty"]
SOURCES = [SERVER / "tests" / name
           for name in ("guests_work.rs", "store_payments.rs", "tables.rs", "sign_in.rs")]

OWN = ('                        for (payment, user) in &follows.begun {\n'
       '                            Materializer::keep_payment(tx, payment, user)?;\n'
       '                        }\n'
       '                        if let Some((guest, user)) = &follows.joined {\n'
       '                            Materializer::follow(tx, guest, user)?;\n'
       '                        }\n')

MUTANTS = [
    # 1. what a command's commit keeps
    ("the payments a command began are not kept", MAIN,
     "                    .map(|payment| (payment, scheduler.clone()))\n",
     "                    .filter(|_| false)\n"
     "                    .map(|payment| (payment, scheduler.clone()))\n"),
    ("nothing follows a guest who signs in", MAIN,
     "                    .map(|guest| (guest, scheduler.clone())),\n",
     "                    .filter(|_| false)\n"
     "                    .map(|guest| (guest, scheduler.clone())),\n"),
    ("a command that wrote nothing keeps nothing of it", MAIN,
     "            None if !follows.is_empty() => Vec::new(),\n", ""),
    ("what follows a guest is written after the command's own schedulings", MAIN,
     OWN, OWN.split("                        if let")[0]
     + "                        schedules::write(tx, scheduled)?;\n"
     + "                        if let" + OWN.split("                        if let")[1]
     + "                        let scheduled: &[schedules::Scheduled] = &[];\n"),
    # 2. whose a payment is as it is settled
    ("the provider is believed over the host", MAIN,
     "                .map(|kept| kept.unwrap_or_else(|| settled.owner.clone()))\n",
     "                .map(|_| settled.owner.clone())\n"),
    ("a payment is not held to whose it is", MAIN,
     "            Some(payer) if payer != self.identity.principals().user_of(session) => {\n",
     "            Some(payer) if payer.is_empty() => {\n"),
    ("one given to another meanwhile is not settled as theirs", MAIN,
     "                Some(now) if now != payer => payer = now,\n",
     "                Some(now) if now.is_empty() => payer = now,\n"),
    ("an outcome is of the user it was settled as", MAIN,
     '"session":identity::session_field(identity::PARTITION_DOMAIN, session)})\n        } else {\n',
     '"session":identity::session_field(identity::PARTITION_DOMAIN, session),'
     '"user":principals.user_of(session)})\n        } else {\n'),
    ("a settlement that failed is answered as it was", MAIN,
     "        if identity::settling(session).is_some() || identity::operating(session) {\n",
     "        if identity::operating(session) {\n"),
    # 3. who cancels one
    ("a payment is the provider's word's to cancel", PAYMENTS,
     "        let owner = match payers(payment)? {\n",
     "        let owner = match payers(payment)?.filter(|_| false) {\n"),
    ("any reader cancels a payment", PAYMENTS,
     "        if owner.is_none() || (owner.as_ref() != Some(&reader) && owner != guest) {\n",
     "        if owner.is_none() {\n"),
    ("the command that signs a guest in is not the guest's", MAIN,
     "            guest: principals.transition_previous(session, component_id),\n",
     "            guest: None,\n"),
    ("a cancel on PostgreSQL asks the host's memory whose it is", MAIN,
     "            true => staging.payers().transpose()?,\n",
     "            true => staging.payers().transpose()?.filter(|_| false),\n"),
    # 4. in memory
    ("memory: a guest's payments stay theirs", MEMORY,
     '            "UPDATE payments SET user_id = ?2 WHERE user_id = ?1",\n',
     '            "UPDATE payments SET user_id = ?2 WHERE user_id = ?1 AND false",\n'),
    ("memory: a guest's runs stay theirs", MEMORY,
     '                 WHERE user_id = ?1",\n            "UPDATE payments',
     '                 WHERE user_id = ?1 AND false",\n            "UPDATE payments'),
    ("memory: a run keeps its guest's key", MEMORY,
     "key = ?2 || substr(key, length(?1) + 1)", "key = ?1 || substr(key, length(?1) + 1)"),
    ("memory: of two runs the earlier scheduled stays", MEMORY,
     "(o.failed IS NULL, o.id) < (n.failed IS NULL, n.id)",
     "(o.failed IS NULL, n.id) < (n.failed IS NULL, o.id)"),
    ("memory: a run that failed for good stays over one still to run", MEMORY,
     "(o.failed IS NULL, o.id) < (n.failed IS NULL, n.id)", "o.id < n.id"),
    ("memory: a payment begun twice is refused", MEMORY,
     "VALUES (?1, ?2) ON CONFLICT DO NOTHING", "VALUES (?1, ?2)"),
    # 5. on PostgreSQL
    ("PostgreSQL: a guest's payments stay theirs", POSTGRES,
     "UPDATE {payments} SET user_id = $2 WHERE user_id = $1",
     "UPDATE {payments} SET user_id = $2 WHERE user_id = $1 AND false"),
    ("PostgreSQL: a guest's runs stay theirs", POSTGRES,
     "length($1::text) + 1) WHERE user_id = $1", "length($1::text) + 1) WHERE user_id = $1 AND false"),
    ("PostgreSQL: a run keeps its guest's key", POSTGRES,
     "key = $2::text || substr(key", "key = $1::text || substr(key"),
    ("PostgreSQL: of two runs the earlier scheduled stays", POSTGRES,
     "(o.failed IS NULL, o.id) < (n.failed IS NULL, n.id)",
     "(o.failed IS NULL, n.id) < (n.failed IS NULL, o.id)"),
    ("PostgreSQL: a run that failed for good stays over one still to run", POSTGRES,
     "(o.failed IS NULL, o.id) < (n.failed IS NULL, n.id)", "o.id < n.id"),
    ("PostgreSQL: a payment begun twice is refused", POSTGRES,
     "(payment, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
     "(payment, user_id) VALUES ($1, $2)"),
    ("PostgreSQL: a payment is read and not held", POSTGRES,
     "WHERE payment = $1 FOR UPDATE", "WHERE payment = $1"),
    ("PostgreSQL: a sign-in writes the guest's rows before it holds their payments", LAYER,
     "        self.command()?\n            .hold_payments(user)\n",
     "        self.command()?\n            .hold_payments(&format!(\"not {user}\"))\n"),
    ("PostgreSQL: a sign-in that waited too long for a payment is not run again", POSTGRES,
     "        Some(code) if *code == postgres::error::SqlState::LOCK_NOT_AVAILABLE => {\n",
     "        Some(code) if code.code().is_empty() => {\n"),
    ("PostgreSQL: whose a payment is, is not the layer's to say", LAYER,
     "    fn hold_payer(&mut self, payment: &str) -> Option<data::Kept> {\n",
     "    fn hold_payer(&mut self, payment: &str) -> Option<data::Kept> {\n"
     "        if !payment.is_empty() {\n            return None;\n        }\n"),
    ("PostgreSQL: what follows a guest is written after the command's own schedulings", LAYER,
     "        let followed = (follows.begun.iter())\n",
     "        if let Err(e) = command.schedule(&schedulings) {\n"
     "            return self.refused_by(&e, format!(\"{e:?}\"));\n        }\n"
     "        let schedulings: Vec<pw_table_postgres::Scheduling> = Vec::new();\n"
     "        let followed = (follows.begun.iter())\n"),
]

# How long one run of the tests may take. Past it the run is invalid.
TIMEOUT = 1200


def database():
    return any(os.environ.get(name) for name in
               ("PW_TABLES_DATABASE_URL", "PW_STORE_DATABASE_URL", "PW_FEED_DATABASE_URL"))


def run_tests():
    try:
        child = producer_process.run(COMMAND, cwd=ROOT, timeout=TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"INVALID test producer: {type(error).__name__}", flush=True)
        return None
    print(child.stdout, flush=True)
    return cargo_assertion_results.validate(child.returncode, child.stdout, root=ROOT,
                                            sources=SOURCES, expected=NAMES)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    import mutation_baseline  # keeps what each command says, for a red baseline
    if not database():
        print("FAIL: no database is named (PW_TABLES_DATABASE_URL, PW_STORE_DATABASE_URL or")
        print("PW_FEED_DATABASE_URL); without one half of each test does nothing")
        return 2
    baseline = run_tests()
    if (not baseline or not baseline.valid or baseline.failed
            or baseline.passed != len(NAMES)):
        print("FAIL: the unmutated baseline is not green; no control can mean anything")
        mutation_baseline.explain()
        return 1
    killed = 0
    for name, path, anchor, replacement in MUTANTS:
        original, before = path.read_text(), digest(path)
        if original.count(anchor) != 1 or anchor == replacement:
            print(f"INVALID anchor: {name}")
            break
        with mutation_source.changed(path, original, original.replace(anchor, replacement, 1)):
            result = run_tests()
        if digest(path) != before or not result or not result.valid or not result.failed:
            print(f"{name}: INVALID OR SURVIVED", flush=True)
            break
        killed += 1
        print(f"{name}: KILLED ({result.failed} of {result.passed + result.failed} tests fail)",
              flush=True)
    print(f"{killed} of {len(MUTANTS)} mutants killed", flush=True)
    return 0 if killed == len(MUTANTS) else 1


if __name__ == "__main__":
    sys.exit(main())
