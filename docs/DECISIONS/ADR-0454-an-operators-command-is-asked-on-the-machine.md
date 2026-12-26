# ADR-0454: an operator's command is asked on the machine, and never by a page

Status: proposed, 2026-12-26, for L7's G8 (`docs/NEXT.md`, item 7). Nothing of it
is built. Builds on ADR-0332 (a command the platform invokes), ADR-0396 (what a
production host serves) and ADR-0447 (one machine, and how it is released to).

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
   no page sends it, and a press that names it is answered as a command that is not
   there: the rules of ADR-0332 as they are.
2. **It is asked on the machine**, by a program beside the host:
   `pleris-operate COMMAND ARGUMENTS`, the arguments in JSON, checked against the
   command's parameters. The host takes it at a socket in its own directory that
   only its own user, and root, can open. It is on no port, so no proxy can pass it
   on by mistake, and there is no password to keep or to lose.
3. **The host runs it as it runs any other**: one transaction, its events with its
   writes, every open page told. It answers with what the command answered.
4. **Each asking has a name** that the asker may give, and the program makes one
   where they do not. Asked again under it, it is answered from its receipt.
5. **No reader acts.** `current_user()` in one is refused by the compiler. A row
   with an owner is written for the owner that an argument names. That is the
   operator's authority, and it is why no page may lead to it.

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

## To settle before it is built

- How a command names another's row in the types there are: `User<UserId>` is given
  to a reader's own command alone, and an argument is a `UserId`.
- What the log keeps of an asking: the command's name and its outcome, as for any,
  and never its arguments. Which of the machine's accounts asked, or not.
- A development server's way to it, so that the store's tests ask as an operator does
  and `/bench/stock`, `/bench/prep` and `/bench/order` go with the hand-written store.

## Limits

- Whoever may open the socket may ask for anything an operator's command does. There
  is one kind of operator.
- One machine, as ADR-0447 has it.
