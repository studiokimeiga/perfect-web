# ADR-0453: what a guest set going follows them to their account

Status: accepted 2026-12-26 under the owner's delegation. Milestone: E14, L7's
G13 (`docs/NEXT.md`). Amends ADR-0440 (the Identity lifecycle), ADR-0332 (whose
a payment is) and ADR-0334 (whose a run is). Ends the first limit of ADR-0451.

## Context

A reader may use a program as a guest and then sign in. The program's command
that is `invoked_by Identity` moves the rows they made as a guest to their
account, in one transaction (ADR-0440). Two things the platform does later were
not moved, because the program holds neither:

- **A payment.** Whose it is was kept by the provider alone, with the payment.
  A guest who began one, signed in, and then paid, paid for an order that was
  their account's by then. The payment's command ran as the guest, found no such
  order, and answered so. The provider was told that all was well, and the order
  asked to be paid still. The account could not cancel it either.
- **A run.** A command that the guest scheduled ran as the guest, whose rows
  were gone: a reminder reminded no one, an order was never prepared. The
  account could not cancel it either, as a run is found by its user.

## Decision

1. **The platform keeps whose a payment is**, by the provider's name for it, in
   the transaction of the command that began it. The provider is still told the
   owner, and is believed where nothing is kept: a payment begun before this, or
   by a command that did not commit.
2. **A guest's payments and pending runs become their account's in the sign-in
   command's own transaction**, with its rows, its receipt and its events. They
   move together or not at all. A program with no such command keeps a guest's
   rows the guest's, and these with them.
3. **A payment is settled as whose it is now.** The command that answers it is
   held to that in its own transaction, before it runs: on PostgreSQL the
   payment's row is locked, and in memory one command runs at a time. Where the
   guest signs in between, it is asked again and settled as the account. A
   sign-in holds the guest's payments before it writes anything, in the order a
   settlement does, so that neither waits for what the other holds. One that
   waited too long for them is a conflict, and is run again as one: four times
   in all, of five seconds each at most, for which the reader waits.
4. **An outcome heard again is the same outcome, whoever it is of by now.** A
   payment's receipt is of the payment and what became of it, and no longer of
   the user it was settled as. Paid as a guest and heard again after the
   sign-in, it was another request under one name, refused for as long as the
   provider sent it. **One that kept nothing is run again.** The host shared a
   settlement's outcome in memory as it does a press's (ADR-0121), its failure
   too: a payment that met one conflict in the database was answered as failed,
   each time the provider said it again, until the host was started again. A
   settlement is held once by its receipt alone, as a run is: for the day a
   receipt is kept, and only where the command committed. One that answers a
   declared error runs again each time the provider says it.
5. **Of two runs that would be one, the later scheduled stays.** A guest and
   their account may each have the same command pending with the same arguments.
   To schedule one again replaces it (ADR-0334), and this is no different. One
   still to run stays over one that failed for good, whichever was the later:
   a sign-in never leaves none to run.
6. **A payment is canceled by whose it is**: the account once it has signed in,
   and the sign-in's command itself, for the guest whose rows it holds.

## Alternatives

- **Which account a guest became, kept for good**, and asked wherever something
  runs on a guest's behalf. Refused: it is a record of who someone was before
  they said so, kept with no end, for work that has one. And a run held by its
  row alone would need a lock of its own against the sign-in.
- **The payment's owner changed at the provider.** Refused: another system,
  outside the transaction, so a sign-in could commit and that not.
- **Left to the program**, with an operation to hand over a payment. Refused: a
  program would have to keep every payment and run to name it, and one that
  forgot would lose an order as before.

## Limits

- What a guest set going stays theirs where a program declares no command
  `invoked_by Identity`.
- The hand-written feed and store keep their runs and payments as they did.
  They go with L7.
- A file a guest chose and has not sent is its session's (ADR-0440), and stays so.
- What a command begins at the provider and does not commit is the provider's word
  alone, and stays the one's who began it.
- A payment's row is kept for as long as its database: the payment's name at the
  provider, and its owner's id.

- **Hosts of an earlier build are replaced at once, not run beside this one.**
  One that signs a guest in leaves their payments and runs the guest's, and a
  host of this build then settles as the guest. The deployment there is runs one
  host, and stops it before the next starts (ADR-0447). **Nor is one gone back to
  and then left again safe**: a guest who signed in meanwhile has their order in
  their account and its payment still as the guest's, and it is settled as the
  guest. `pleris-switch` goes back so.
- **An outcome that an earlier build settled, heard again by this one within a
  day**, is refused as another request, as its receipt named the user. Heard
  after that day, it runs the command again, as any outcome does once its receipt
  is gone: a program looks at whether the order is paid already.
- A sign-in's command that fails, or that conflicts each time it is tried, leaves
  the guest's payments and runs with the guest, as it does their rows. So does a
  command of the guest's own that commits after the sign-in.
- A sign-in that waits too long for the guest's own rows, and not for their
  payments, is not run again, as before.
- Two hearings of one outcome at once may both run the command. One commits.
  What it does outside its transaction may be done twice.
- No test signs a guest in between a run's last check and its removal. Both
  compare the run's user, and a run that is another's by then commits nothing.

## Acceptance

- `tests/guests_work.rs`: eleven witnesses, ten of them on memory and on PostgreSQL.
  One is of two hosts on one PostgreSQL database, a sign-in at one while the other
  settles.
- `scripts/guests_work_mutations.py`: 30 planted faults, each killed. It refuses to
  run without a database.
- `just e14-guests-work` makes `docs/evidence/E14/guests-work.txt`.
