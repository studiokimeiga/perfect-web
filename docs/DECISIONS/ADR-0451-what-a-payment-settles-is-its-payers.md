# ADR-0451: what a payment settles is its payer's, and an account names its handle

Status: accepted 2026-12-26 under the owner's delegation. Milestone: E14, L7's
G6 (`docs/NEXT.md`). Amends ADR-0395 (who may write a table's rows),
ADR-0332 (a payment's command) and ADR-0394 (`Account`). Amended the same day by
its review: decisions 1, 3 and 5, and the Limits.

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
   `invoked_by Payments` writes, or leads to a write of, says who may write its
   rows (PW6920). The refusal points at where that reader's command begins the
   payment, or schedules what does, and names the command that writes. Where no
   reader's command begins one, the rule says nothing.
2. **The host is as it was.** It holds the payer's user with the payment, at the
   provider, and never their session. So the command runs as them after their
   browser signed out, and for one who signed in to no account.
3. **`Account` has a `handle`**, as `@ada`: what the sign-in provider gives as
   the reader's username (`preferred_username`), or one made of their id where
   it gives none. An address or a telephone number is not taken for one: some
   providers give either there (Microsoft Entra's may be both), and a handle is
   what other readers are shown. So is the name, which is held to the same. A run
   on a reader's behalf is answered the same account as their own call.
4. **A handle names no one for good.** Two accounts may have one handle, one made
   here from an id among them, and it is shown as the provider wrote it; and a
   provider may give it to another (OpenID Connect Core, 5.7: only the issuer
   and the subject are to be relied on). A program keeps the id, and shows the
   handle.
5. **A command that runs as a reader signs in is a reader's** (`invoked_by
   Identity`, ADR-0440): PW6920 holds what it writes, itself or through what it
   schedules or begins. It reads what they wrote as a guest, so a row that a
   guest's request named is named by it. The review wrote a stranger's row this
   way, with nothing said.

## Alternatives

- **The payer given to the command as an argument** (`Settled` with a `payer`).
  Refused: `current_user()` is already them, as it is for the clock's, and a
  second way to say one thing could disagree with it.
- **A rule for payments of its own.** Refused: it is PW6920's own reason, and a
  program is told once.
- **A handle that is one reader's alone, kept by the platform.** Not here. It
  is a table's `unique` where a program wants one.

## Limits

- **A payment a guest began does not follow them to their account.** It is
  settled as the one who began it. A guest who begins one, signs in, and then
  pays has paid for an order that is their account's by then (where the program
  moves it there), and that order is not told so: the payment's command finds no
  such order of the guest's. What the command answers is its own word, so the
  provider does not send the outcome again. `tests/owned_payer.rs` holds this as
  it is. Nor does **a command they scheduled** (ADR-0334): the clock runs it as
  the guest, by the same reading of the host, which no test here holds. To end
  both, what a guest set going must become their account's in the sign-in
  command's own transaction: G13 in `docs/NEXT.md`, before the store is moved to
  tables.
- **On more than one host, a handle may be an earlier one.** An account is
  answered as this host last saw it signed in to, over what a session opened at
  another host holds. A name was so before this.
- **An account answered on a reader's behalf is one this host saw signed in.**
  After a restart, or on another host, a payment's command and a clock's are
  answered `None` until the reader signs in there. The rows are still the
  payer's, as those are by their id.
- **A program whose writes no request names is refused too**: a sign-in's command
  that writes one row whoever signs in, or a payment's that is keyed by the
  payment's own id. The compiler reads which table is written, and not by what
  key. Such a table says `written by anyone`.
- A payment is begun with the development provider alone (ADR-0332).

## Acceptance

- `tests/owned_payer.rs`, on memory and on PostgreSQL, a card paid at the
  development provider: two readers place an order of one id; the one who pays
  has signed out; their row says that it is paid, and by whom, and the other's
  awaits its own payment; one who signed in to no account pays for theirs; a
  payment heard twice is settled once; no request runs the command.
- `compiler/pw-core/tests/table_owners.rs`: the rule in the three ways a payment
  is begun, where its command schedules the one that writes, itself or through one that
  schedules itself too, and in the three ways a sign-in's command writes: each with the words and the place it is told at,
  and beside the same program with its table `written by anyone`; and one where
  no payment is begun.
- `tests/sign_in.rs`: an email and a telephone number given as a username or a name
  are neither.
- `scripts/payer_rows_mutations.py`: 20 mutants, each killed.
- `just e14-payer-rows` makes `docs/evidence/E14/payer-rows.txt`.
