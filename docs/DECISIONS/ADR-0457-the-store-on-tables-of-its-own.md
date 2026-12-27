# ADR-0457: the store on tables of its own

Status: proposed 2026-12-27. L7 of `docs/NEXT.md`: the store's port, after the feed's
(ADR-0456).

The store's data is some 4,400 lines of Rust in the host, in memory and again in
PostgreSQL. `examples/store-tables` is that data as twenty tables and the functions
over them.

## Decided

1. **There is one set of pages.** The feed's port copied its pages. The store's are
   `examples/store`, as they are, in both programs: only the modules that hold data are
   others, of the same names, with the same functions. So the pages may name a function
   and not a table: five functions of theirs that say what they read said it of the host's
   rows, and now say nothing, which has the compiler infer it. Three sets of declarations
   that pages held go to modules of data (`Hours`, `Checkouts`, `Searches`).
2. **Who may rate is the store's to say.** `MayRate` was the deployment's, in Rust, over
   what the host's own operation answered. It has a body now, in both programs, and the
   host knows nothing of it.
3. **The store's people ask at the desk** (`store.desk`, ADR-0454): a dish sold out, listed,
   renamed or taken off, the hours of a store, an order moved along. They were test
   controls of the host. A command names the store it is about, and refuses a dish that is
   another's.
4. **An order is its reader's row, numbered from 1**, with its lines and what each store
   was charged beside it. Everything of theirs is about the latest, as it was. What was
   ordered before stays stored; no page shows it.
5. **An address chosen has a table of its own**, apart from what is chosen at checkout.
   Together, a tip would have had every estimate read again (PW5106).
6. **A store's rating is a count and a sum**, kept as each is given, so that a list of
   stores reads one row for each.
7. **How far a store is from a place is a row** (ADR-0455), in metres. A test holds the 22
   to what the hand-written layer reckons, whom they reach and in how many minutes.
8. **A guest's cart joins their account's as they sign in**, by a command that the sign-in
   itself asks (ADR-0453).
9. **A text costs a search less.** One in ASCII is put in another case eight letters at a
   time: each was searched for in two tables of Unicode's, which was most of what a search
   of a menu cost. The first range of each table is all that it says of ASCII, and a test
   holds it so. And a text is looked for in another by its first byte, so that a place
   without it costs a few instructions and not thirty.

10. **A test that sets the host's clock on ends no read under way.** A query's time limit
   was counted by the same clock, so an hour's jump had every read then in flight count
   as an hour late, and its page read itself again. The hand-written layer answered too
   soon to be caught at it. What is kept is still an hour older.

11. **The host's own cart is told as its own only where the host keeps it.** It knew the
   cart by the name of the query. Of a cart in the program's tables, the answer to a press
   then named no version, so the page let go of the line it had shown, and showed it again
   when the update came. Whoever was on that line lost their place.

12. **What a helper that leaves early uses is built.** A function with a `return` or a `?`
   is compiled beside the export that calls it (ADR-0051). A table that it alone read, or
   a type that it alone built, was declared by no one, and the build refused the program.

13. **An order is settled by the payment it awaits, and by no other.** The provider can hold
   one that the host was never told of, begun for a press whose answer was lost or that
   kept nothing. Given up there, it took back the order that its reader was paying by
   another. Paid, it placed that order: an order's reference is given again after a press
   that kept nothing, so one begun for $7 could place one of $100. Both stores hold every
   outcome to the payment's own name now (`is_awaited`).

14. **A payment that is paid and that no order awaits is not lost.** Someone has paid, and
   has no order for it. This store keeps it, with the reference it was begun for
   (`StrayPayments`), until its people say that they gave it back (`payment_returned`,
   which tells them which there are when it is asked for one that there is not). The
   program cannot give it back itself: a host begins and cancels payments, and refunds
   none. The hand-written store has nowhere to keep it, so its command refuses, and the
   host's log names the payment. An order keeps the name of the payment that paid for it,
   so that the same one told again is no stray.

15. **An order's reference is still its number**, `o-{reader}-{number}`. A table can issue
   numbers that are never given twice, but only one table of a program may, a public one.
   With decision 13 a reference given again settles nothing that it should not.

16. **The desk moves the order it names, and forward alone.** It moved the reader's latest:
   with one on its way and another placed since, `Delivered` meant for the first was the
   second's, and the first could be moved no more. It takes the order's reference now,
   and refuses, each by name, one that the reader does not have, one that awaits its
   payment or its time or was taken back, and a step that is not further on. A step may be
   passed over. Asked for an order that there is not, it says the reader's last ten, as a
   command's `Ok` tells an operator nothing and no page shows a reference. The clock's two
   steps (`expire_order`, `send_to_store`) named their order already.

17. **A dish's price is not below nothing.** Nothing is a price. No other command of the
   desk takes an amount.

## Measured

2026-12-27, a debug build in memory, 200 stores, a search that each dish answers. With 290
characters said of each, 500 dishes were refused one word, out of the instructions one
call is given. By decision 9, 1,000 are answered six, each in the last thing that is said,
and 1,200 are not. So a store may hold 1,000 (`Dishes`, `bounded 1000`), the first six
words of a search are looked for, and a test asks that much of that many on both layers.

That was text in ASCII alone. In another script decision 9 may be little help:
letters that are not ASCII are mapped one at a time, and most begin with one of a few
bytes. `a_full_menu_in_another_script_is_searched` asks the same of 1,000 dishes in
Russian. It has not been run, so what a menu in another script may hold is not known.

An order takes as long after a hundred as the first.

## What differs

- A search looks for its first six words, and not for one that is part of another.
- A dish taken off the menu while it is in a cart can still be ordered from there, at the
  price that the cart shows: the line keeps its name, its price and its store. So can one
  sold out since, in both stores. The hand-written one refused the first, whose store it
  no longer knew, unless no address was chosen.
- A reader's order that was placed before their latest can still be moved along.
- The desk moves an order to being prepared, on its way or delivered, and to nothing else:
  the rest goes with a payment or a time, which it does not name.
- An estimate says the day it was made, not the instant. A program does not read the
  clock, and no page shows it.
- Of two that match as well and have one name, the one listed first comes first. It was
  the one of the lower id.
- Every open page is told of a dish sold out at the desk. The host's test control could
  leave them untold, which one browser test needs, so it is not asked of this store.

## Held by

`just e14-store-tables`: the host's tests on memory and on PostgreSQL, the store's ten
browser specs on both, and planted faults. The specs are the hand-written store's, and ask
what the store's people do through one helper (`e2e/store-desk.mjs`): the host's control
there, the operator's command here.

The tests of decisions 13 to 17, of an order taken back, swept or for a time, and of two
hosts on one database were written on 2026-12-27 and have not been run, and nor have
their planted faults.

## Not yet

- **Two hosts that rate one store at once meet at its one `RatingTotals` row**, and
  PostgreSQL refuses one of them as a conflict. Its reader is told that it did not work,
  and to try again. Nothing asks again for them on this branch. `wip/page-repairs` has a
  host run a conflicted command again, four times at most.
- The fees, codes, special dates and delivery range of a store are first rows, which
  nothing changes later: the desk has no command for them.
- The removal of the hand-written layers and of the test controls that go with them. Many
  specs that are not of the store's data use those.
