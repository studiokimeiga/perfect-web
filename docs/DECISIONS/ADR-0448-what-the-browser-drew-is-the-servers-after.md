# ADR-0448: what the browser drew after a press is the server's after

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-25.
Milestone: E14. Amends ADR-0172, which drew a speculated block or row anew each
time, and lifts the first limit of ADR-0443.

## Context

A press is shown before it is answered: its page draws the rows and blocks
that read the value it changes (ADR-0172). What was typed in one of them was
lost, on a page that otherwise keeps it:

- **A block was replaced whole** each time what it renders changed, and again
  by the server's own when it came. The server does not tell such a block part
  by part (ADR-0320), as it does not know what the browser made of it.
- **A row was drawn again whole** where more than its text and its attributes
  changed: a line of a cart that shows one more word at two than at one.
- **A row a press added was taken away before each batch from the server** and
  drawn anew after it, or replaced by the server's row, which has another
  address: the server makes them with a key that no page holds.
- **A row the server gives another shape** comes as one taken away and one put
  in, at the same address, in one change. So another tab's press took what was
  typed in it.

Focus was given back, to the same control of another node, and the caret and
the text were not.

## Decision

1. **A range is read, not replaced.** What the browser or the server rendered of
   a block or a row is read beside what the document has, as a page read again
   is (ADR-0443): the same markup is kept and only what differs is set, a
   list's rows are matched by their addresses, and another arm is replaced. So
   is a range that is another instance's, as its address says.
2. **A row a press added stays where it is as a batch is applied.** No patch
   names its address, and none counts rows, so the rest are found as if it were
   not there. The rows are put in order after.
3. **The row the server inserted for the same key takes its place in the page,
   not its nodes.** The value beside the patches names each row's key, in the
   order of the document's rows (ADR-0172), so the page knows which is which.
   The browser's row is given the server's address and what the server's row
   shows; the server's nodes are dropped.
4. **A block's rows are known by what the browser renders of the value the
   server rendered.** The two renderings are the same bytes but for the rows'
   addresses (the renderers are held to each other), so the addresses pair off.
   The page keeps the pairs, and draws the block at the server's addresses.
   Where the bytes differ, as where the value beside a change is a later one,
   nothing is paired, however many rows there are, and a row whose address is
   not found is another: what was typed in it is lost, and not shown under one
   that it was not typed for. Until the page's first press there is nothing to
   render with, and the pairs are made at that press, of the last block the
   server sent or else of the document.
5. **The value a batch brings is held before its patches are applied**, since
   3 and 4 read it.
6. **A row that one change takes away and puts in again is one row.** It is moved
   to where it is put in, and read beside what is put in there.

## Why not

- **Give the page the key its addresses are made with.** An address would then
  say what it was made from to whoever has a page's markup (pw-document).
- **Have the server take the browser's address.** The browser's is made from the
  row's key alone, and would have to be sent with each press and kept for each
  page.
- **Match rows by where they are.** What was typed for one line would be shown
  under another where both changed.
- **Put the text back after.** ADR-0443's first form, and why it went.

## Limits

- **A row whose press gives it another key than the server does is another**: a
  post shown as pending is taken away, and the server's own is put in. What was
  typed in the pending one is lost.
- **A list inside a row** that is drawn again whole has its rows replaced: their
  addresses are not paired.
- **Text typed in a block that then shows its other arm** is lost, as ADR-0443
  has it: it was for something else.

## Acceptance

- **`e2e/redrawn.spec.mjs`**, in three engines, on `/demo/redrawn/47`: a row a
  press adds, pressed again before its answer; a row and a block the server
  drew; a block's list, a new row among its others, and rows that came before
  the page's first press; another tab's change meanwhile, of another row, and
  of this one's shape and place; a press refused, the first or the next, and
  one that guessed wrong; a list the server renders whole; a page read again;
  and a block's other arm. In a block of another value than the page's, what is
  typed for one row is not shown under another.
- **`e2e/resource-path.spec.mjs`**: a range that is another's is replaced.
- **`e2e/cart.spec.mjs`**, ADR-0172's own, as it was.
- **`scripts/redrawn_mutations.py`**, 18 mutants, each killed.

`just e14-redrawn` records them.
