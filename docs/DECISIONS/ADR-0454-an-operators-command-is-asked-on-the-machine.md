# ADR-0454: an operator's command is asked on the machine, and never by a page

Status: accepted, 2026-12-26, for L7's G8 (`docs/NEXT.md`, item 7). Builds on
ADR-0332 (a command the platform invokes), ADR-0396 (what a production host serves),
ADR-0407 (whose rows are whose) and ADR-0447 (one machine, and how it is released to).

## Context

Someone runs a store: an item sells out, the kitchen is slow, an order is ready.
Today those writes are the host's own. They are made through `/bench/stock`,
`/bench/prep` and `/bench/order`, controls that exist for tests and that anyone may
send to a development server. A production host answers none of them (ADR-0396), and
is right to. So in production no one can make them.

No program can say them either. A command is a reader's, or one that a payment, the
clock or a sign-in invokes. One that a reader may press and that changes the stock
is every reader's.

## Decision

1. **`invoked_by Operator`** is a fourth invoker. Such a command has no `requires`,
   declares `idempotent_by`, and no page sends it. A press that names it is answered
   as a command that is not there: the rules of ADR-0332 as they are. It takes the
   parameters it declares, and a program has as many as it needs.
2. **It is asked on the machine**, by a program beside the host:
   `pleris-operate [--name NAME] COMMAND [ARGUMENT]...`, each argument in JSON. The
   host takes it at a socket that `PW_OPERATOR_SOCKET` names, whose directory must be
   its own user's and closed to everyone else: a host does not start where it is not.
   It is on no port, so no proxy can pass it on by mistake, and there is no password
   to keep or to lose. Where nothing is named, nothing is taken.
3. **The host runs it as it runs any other**: its arguments checked against its
   parameters, one transaction, its events with its writes, every open page told. It
   answers as a press is answered: `ok`, or the error that the command declares.
   Askings are taken one at a time, and by a host that is full of readers too. Whoever
   asks is answered before any page is told.
4. **Each asking has a name** that the asker may give, and the program makes one
   where they do not. One that committed, asked again under it, is answered from its
   receipt, and refused with other arguments. One that did not commit runs again.
   Where the host does not know which it was, as where the database did not answer the
   commit, it says that, and never that it failed.
5. **No reader acts.** What only a reader's command may do, this one may not, itself
   or through what it calls: read the session, begin or cancel a payment, schedule a
   run (PW6406).
6. **It names whose rows it writes**, with `context.user_named(id)`: the handle that a
   reader's own command has from `current_user()`. Only an operator's command may
   reach it (PW6407), as its effect `operator.act` says in every signature on the way.
   The engine holds this again, by itself: it runs a command as the operator only
   where the contract says `invoked_by Operator`, runs that one as no one else, and
   each owned table's function then serves the one reader whose handle it was given.
   The host gives the operation to that command alone, in the operator's session.
7. **The log says each command that ran and whether it committed**, never its arguments
   or the asking's name.
8. **A development server takes them the same way**, so a program's tests ask as its
   operator does.

## Alternatives

- **An operator who signs in, and `requires Operator`.** It is what a store with
  staff needs in the end: a page to press on, and who did what. It needs roles, who
  gives them, and who gave the first. The command stays as this record has it, and a
  reader's command with such a predicate can do the same work beside it. Later.
- **A route with a secret.** Refused: one more secret to keep, on a port that the
  public reaches, for what the machine's own accounts already say.
- **SQL by hand.** Refused: it tells no open page, and passes every rule that the
  program states of its rows.
- **The test controls, allowed by a setting.** Refused by ADR-0396.

- **An operator's writes through a table function of their own**, which take an id in
  place of a handle. Refused: a second way into each owned table, to be held to every
  rule that the first is.

## Limits

- Whoever may open the socket may ask for anything an operator's command does. There
  is one kind of operator, and the log does not say which of the machine's accounts
  asked.
- An id is not checked: `user_named` answers a handle for one that no account has, and
  the command finds no rows of theirs, or writes some.
- What a command answers in `Ok` is not told, as a press is not told it.
- A name is an asking's for as long as its receipt is kept, a day, as an interaction's.
- One that opens the socket and does not ask holds up the next for five seconds.
- A command that answers `Ok` and writes nothing leaves no receipt: asked again under
  its name, it runs again. The receipt is of one command: another under the same name
  is another asking.
- One that met another writer in the database is not run again by itself. It is told
  that it may be asked again.
- PW6407 reads effects as they are declared. A program that binds the platform's own
  `pw:host/operator#user` under a signature with no effect passes it, and is then
  given no such operation when it runs. No rule yet keeps `pw:host` to the platform.
- One machine, as ADR-0447 has it.
- `/bench/stock`, `/bench/prep` and `/bench/order` stay on development servers until
  the hand-written store goes (L7).

## Acceptance

- `compiler/pw-core/tests/invoked_by.rs`: PW6406 and PW6407, directly and through a
  function, and what each allows.
- `runtime/pw-host`: the engine's part, on its own.
- `tests/operators.rs`: a shop's operator asks at the socket, on memory and on
  PostgreSQL.
- `tests/production.rs`: the same through `pleris-operate`, a process of its own.
- `scripts/operator_mutations.py`: planted faults, each killed.
- `just e14-operator` makes `docs/evidence/E14/operator.txt`.
- `deploy/try-machine.sh` asks on a real machine, as root and as another user.
