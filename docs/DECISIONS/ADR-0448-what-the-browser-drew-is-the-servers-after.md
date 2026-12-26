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

A page that keeps its rows has to know which is which, or what was typed for one
line is shown under another. ADR-0172 pairs a list's rows with the items of the
value the page holds, by their order, as a change and its value come together.
They did not always:

- **A page told late was sent its rows and not its cart**: one that had not
  asked for three seconds (ADR-0297), cut off or asleep. So was one told of a
  price. Its next press was shown over the value before.
- **A page's first value was read after the page was rendered**, and could be
  of a later cart than its markup.
- **A list that a page shows twice was changed in one place.** The host sent a
  change to the first loop over it, and another, a view's that is given the list,
  said what it had until the page was loaded again.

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
   shows; the server's nodes are dropped. Where the document has another number
   of the server's rows than the value has items, none is paired, and the page
   reads itself again (ADR-0443).
4. **A block's rows are known by what the browser renders of the value the
   server rendered.** The two renderings are the same bytes but for the rows'
   addresses (the renderers are held to each other), so the addresses pair off.
   The page keeps the pairs, and draws the block at the server's addresses.
   Where the bytes differ, as where the value beside a change is a later one,
   nothing is paired, however many rows there are, and a row whose address is
   not found is another: what was typed in it is lost, and not shown under one
   that it was not typed for. Until the page's first press there is nothing to
   render with, and the pairs are made at that press, of the last block the
   server sent, or else of the document where its text is what the browser
   renders. A view that is given the value is such a block, its own address
   among its rows'.
5. **The value a batch brings is held before its patches are applied**, since
   3 and 4 read it.
6. **A row that one change takes away and puts in again is one row.** It is moved
   to where it is put in, and read beside what is put in there.
7. **A row a press added is that press's**, and not whichever has its key. A key
   may be made of how many rows there are (`pending-3`, as the feed's and the
   guestbook's are), and is the next press's once one before it is refused or
   another tab adds a row. The row stays while the same press shows that key,
   over the version it was over with as many presses under it, or as the same
   item. Else it is drawn anew. In a block, its address says all three.
8. **What is typed next is for no other row.** Focus in a field stays in that
   field, or goes to what labels the list, and never to the next row's field.
   So does focus in a row that is only drawn anew, and in any row a press added:
   its press may be answered or refused as its reader is about to press a button
   in it. Where nothing labels the list, no control has focus. From a button of
   a row of the server's that is gone it goes to the next row's, as ADR-0172 has
   it.
9. **The host sends the cart with each change that finds it changed**, whatever
   the change was, in the same hold, a keyed read among them. A page's other
   values were sent so already (ADR-0222). **A page told late is sent each value
   it speculates on**, the cart or another, whether it changed or not, since a
   press may wait to hear of one that another tab has put back as it was. A page
   starts with the cart its markup was rendered from, at the version from before
   it was read.
10. **A list's change is sent to every loop over it** at the top of the page, a
   view's among them. One inside a block is sent with the block.

## Why not

- **Give the page the key its addresses are made with.** An address would then
  say what it was made from to whoever has a page's markup (pw-document).
- **Have the server take the browser's address.** The browser's is made from the
  row's key alone, and would have to be sent with each press and kept for each
  page.
- **Match rows by where they are.** What was typed for one line would be shown
  under another where both changed.
- **Put the text back after.** ADR-0443's first form, and why it went.
- **Pair rows by their text.** Two lines may say the same, and every row of a
  list would be rendered to compare it, after each batch.

## Limits

- **A row whose press gives it another key than the server does is another**: a
  post shown as pending is taken away, and the server's own is put in. What was
  typed in the pending one is lost.
- **A press that guesses a key the server makes** is taken at its word: where a
  program shows its new row as number 5 and the server gives 5 to another tab's,
  the two are one row.
- **The same item added by two presses** is the second's once the first is
  refused, and drawn anew: what was typed in it is lost.
- **A store's page that lists its menu twice** is read again at a change to the
  menu, whose rows are sent by one loop's part. No page here does.
- **A row a press added to a block** is drawn anew when the page is sent the
  block's value again before its answer, changed or not, or when a press before
  it is refused. What was typed in it is lost, as before.
- **A feed's or a guestbook's page that is cut off** takes its post away once the
  post is answered, and shows the server's when it hears again. The answer names
  the version the page was last sent, which it holds. A store's page does not:
  its cart has a version of its own.
- **What is typed in a `contenteditable`** is not kept as its row or block is
  drawn again. No page here has one.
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
  a view that is given the value; and a block's other arm. In a block or a list of
  another value than the page's, what is typed for one row is not shown under
  another: nor where a page is told late as two presses wait, nor in rows keyed by
  how many there are, as another tab adds one, as the press before is refused, or
  as the page's value changes under two rows of one press. What is typed as a
  press is refused or answered goes in no other row, in a list with a label and
  in one without, nor what is typed in a row as this tab or another takes it away. A page told late shows no press that another tab undid, and
  has the cart its rows are of where a keyed read changed them first.
  A spec whose page is read again without being meant to fails: it would show
  what it should, and not by this.
- **The host's tests**, `a_page_told_as_it_asks_is_sent_its_carts_value`,
  `a_page_told_late_is_sent_a_cart_that_is_as_it_was`, and a timeline,
  `a_keyed_read_is_sent_with_the_cart_it_finds`,
  `a_page_starts_with_the_cart_it_was_rendered_from` and
  `a_list_a_page_shows_twice_is_patched_in_both_places`, and their mutants in
  `scripts/page_speculation_mutations.py`.
- **`e2e/feed.spec.mjs`**: a post taken back in another tab, as its page hears
  nothing, is shown no more.
- **`e2e/resource-path.spec.mjs`**: a range that is another's is replaced.
- **`e2e/cart.spec.mjs`**, ADR-0172's own, as it was, and that a press makes no
  line again: read in place, a line made again would look the same.
- **`e2e/read-again.spec.mjs`**: a page told to be read shows what it did until
  it is. A press's rows are not put back meanwhile.
- **`scripts/redrawn_mutations.py`**, 34 mutants, each killed.

The first verify (51903945684) found four older mutants that no test failed any
more, as this change keeps what they lost, and one whose run never ended:

- a list's focus after a batch, now this change's to test (ADR-0172);
- a line made again, and a page drawn again before it is read, which have the
  two tests above;
- a block sent whole, whose status region is kept either way (ADR-0320);
- this change's own test of the feed pressed `Post` without expecting that it
  could be, so it waited where it should have failed.

`just e14-redrawn` records them.
