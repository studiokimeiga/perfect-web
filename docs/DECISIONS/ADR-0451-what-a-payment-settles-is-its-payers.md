# ADR-0451: what a payment settles is its payer's, and an account names its handle

Status: accepted 2026-12-26 under the owner's delegation. Milestone: E14, L7's
G6 (`docs/NEXT.md`). Amends ADR-0395 (who may write a table's rows) and
ADR-0332 (a payment's command).

## Context

The feed and the store are to be written over declared tables, with no data
layer of their own (L7). Two things stood in the way.

- **A payment's command and the rows its payer owns.** The host has run the
  command that is `invoked_by Payments` as the reader who began the payment
  since ADR-0332. No test showed it reading or writing a table that is `owned
  by` its reader, and the compiler took its writes for no reader's: PW6920, by
  which a table a reader's command writes says who may write its rows, passed
  over a table that such a command alone writes. But a reader's request names
  the order the payment is begun for, and that name is what the command is
  given. So a request could write any row of such a table, with no word of it
  in the program. A command that the clock runs was held to the rule already.
- **A reader's handle.** The feed shows its readers by theirs, `@ada`, which
  it asks of its own layer (`users#viewer`). The platform's `Account` gave a
  program the id and the name.

## Decision

1. **A payment's command writes for the reader who began it.** Where a command
   a reader can run begins a payment, itself, through what it calls, or
   through a command that the clock runs for it, each table that the command
   `invoked_by Payments` writes says who may write its rows (PW6920). It is
   told where the payment is begun. Where no reader's command begins one, the
   rule says nothing.
2. **The host is as it was.** It holds the payer's user with the payment, at the
   provider, and never their session. So the command runs as them after their
   browser signed out, and for one who signed in to no account.
3. **`Account` has a `handle`**, as `@ada`: what the sign-in provider gives as
   the reader's username (`preferred_username`), or one made of their id where
   it gives none. A run on a reader's behalf is answered the same account as
   their own call.
4. **A handle names no one for good.** Two accounts may have one handle, and a
   provider may give it to another (OpenID Connect Core, 5.7: only the issuer
   and the subject are to be relied on). A program keeps the id, and shows the
   handle.

## Alternatives

- **The payer given to the command as an argument** (`Settled` with a `payer`).
  Refused: `current_user()` is already them, as it is for the clock's, and a
  second way to say one thing could disagree with it.
- **A rule for payments of its own.** Refused: it is PW6920's own reason, and a
  program is told once.
- **A handle that is one reader's alone, kept by the platform.** Not here. It
  is a table's `unique` where a program wants one.

## Limits

- **An account answered on a reader's behalf is one this host saw signed in.**
  After a restart, or on another host, a payment's command and a clock's are
  answered `None` until the reader signs in there. The rows are still the
  payer's, as those are by their id.
- A payment is begun with the development provider alone (ADR-0332).

## Acceptance

- `tests/owned_payer.rs`, on memory and on PostgreSQL, a card paid at the
  development provider: two readers place an order of one id; the one who pays
  has signed out; their row says that it is paid, and by whom, and the other's
  awaits its own payment; one who signed in to no account pays for theirs; a
  payment heard twice is settled once; no request runs the command.
- `compiler/pw-core/tests/table_owners.rs`: the rule in the three ways a payment
  is begun, each beside the same program with its table `written by anyone`,
  and one where none is begun.
- `scripts/payer_rows_mutations.py`: 10 mutants, each killed.
- `just e14-payer-rows` makes `docs/evidence/E14/payer-rows.txt`.
