# ADR-0443: a page read again stands where it was

Status: accepted under the owner's delegation of 2026-10-02 ("whatever is
globally optimal", 2026-12-24, on this question). Date: 2026-12-25.
Milestone: E14. Amends ADR-0145's refusal and the protocol's `reload`
recovery, which loaded the page whole; ADR-0168 left open what a reader loses
by that. ADR-0444's pacing stands.

## Context

- **A page's host stops knowing it** when the host starts again, which each
  deployment is, when the page asks for nothing for two minutes, as a tab in
  the background or a closed laptop does, or when the page falls too far
  behind. Its document can then not be told what changed.
- **It was loaded again.** What the reader was in the middle of went with the
  document: text not yet sent, an open dialog, a disclosure, focus, the caret,
  and the value of every signal. A deployment did that to every open page at
  once.
- **What the host holds is not what the reader loses.** A signal is the
  browser's; so is a box the reader ticked. Only what the host decides can be
  out of date.

## Decision

1. **The page asks for its own document, as a load would, and takes from it
   what the host decides**: each range of its markup, and each attribute of an
   element that has a part. It stays the document it was; its scripts go on;
   its signals keep their values.
2. **Nothing is emptied and put back.** The two documents are read side by
   side, as one template. What is the same is not touched. A list's rows are
   matched by key: kept, moved, put in or taken away. A block that shows the
   same arm keeps its nodes, and is read inside; one that shows another is
   replaced, and with it what was typed there, which was for something else.
3. **What a signal decides is not taken**, nor what the reader or the runtime
   set: `open`, a field's text and the size of its box, a box since pressed,
   what a press was told.
4. **Only where the document's mark is this page's.** The host writes one in
   each document that is one reader's. It is derived from the reader's
   partition and from all of the build that decides what the page does in the
   browser: its plan, its templates, its modules, its handlers and the runtime
   itself. It says neither who the reader is nor which build. So:
   - a reader who signed in or out elsewhere gets a page of their own, whole;
   - a deployment that changed this page's code loads it whole, and one that
     did not leaves its readers alone;
   - a document every reader is given has no mark, and is loaded whole.
5. **Anything else is loaded whole, as before**: a page sent on to another
   address, one that cannot be shown, which then says why, and any error as it
   is taken, which is reported.
6. **A host that is not there is asked again, and the page stays.** A load
   would have replaced it by the browser's error page. So is one whose document
   takes longer than 30 seconds. The wait is ADR-0444's, and grows as it does. So
   does its subscription's: one that is refused has failed. It had counted as one that
   ended, and was asked again at once, by every open page, for as long as a
   proxy answered for a host that was starting.
7. **A host that is there and could not read the page says whose it is**, by
   the mark, beside its 503. This reader's is asked for four times more, however
   long the host was away before, since what failed may be a moment's, and then
   loaded, which says so. A document cut short is counted with them: a streamed
   one's length cannot say that its host went as it sent it. What a proxy put
   after a document's end is none of it. Another reader's is loaded at once: a
   page is not left on the screen of someone it is no longer for. A 502, 503 or
   504 with no mark is a proxy's, or the host's own that could not say who asks,
   and is waited for as a host that is not there.
8. **A press under way is answered first**, and a command sent while the
   document is on its way has it asked for again, answered since or not: that
   document may be from before it.
9. **The page says which keys it is at** (ADR-0152), beside its request and
   not in the address, since a key may be what its reader typed. The host
   answers each query a signal keys for that key, in the document, so nothing
   goes back to its first key's answer to be read again, and what was typed in
   a row of one stays. A key that is not one of the page's is not read at. The
   document says which it was read at: one it was not, as where a proxy left the
   header out, is asked for, and so is one its reader went on to meanwhile.
10. **A keyed read that got no answer is asked again**, less and less often,
    while it is the one the page waits for. None is one that did not come, and a
    5xx, whatever it holds. It had been given up, and what the page showed was
    another key's until its reader typed again.
11. **From there the page is the new document**: it listens as that one, its
    presses name it, and a change is heard once.

## Why not

- **Keep what was typed, and put it back after a load.** It was this
  decision's first form (PR 165): the fields, their places and the signals
  were written to session storage before the load and given back after it.
  Eight independent reviews each found cases it got wrong: text given back in
  a field that meant something else, a field the page itself had set, a
  password that would have been stored, a page restored into another reader's.
  Each fix was a rule about a guess: which of two values is the reader's. Read
  in place, nothing leaves the page, so there is nothing to guess.
- **Have the host send everything again** to the page it forgot. It does not
  know what that page shows, so a list's rows would be put in twice, and a
  block replaced that had not changed.
- **Morph the whole body.** What a signal shows, a ticked box and an open
  disclosure are not in the host's document, and would be reset by it. The
  runtime's own morph (ADR-0366) does that by design: it is given what the
  browser itself rendered.
- **Tell the reader, and let them choose.** Nothing is lost, so there is
  nothing to choose.

## Limits

- **What is in the document's head is not taken**, but for its title: a
  description or a preload is as the page was loaded with.
- **An `open` the host decides is not taken**: a disclosure or a dialog whose
  `open` is a query's value stays as its reader left it. Nor is a text's box
  given a `style` the host decides, which is where a browser writes the size
  its reader dragged it to.
- **An attribute a browser extension wrote** on an element that has a part is
  taken away, as the host's document does not have it. On one that has none, it
  makes the block around it another, which is replaced, and what was typed in it
  is lost.
- **A key whose query fails has the whole page not shown**, where a read of it
  alone would have left the page as it was: it is loaded, after a few times.
- **Text typed in a row of a key its reader went on to while the document was on
  its way** is lost: the document's rows, the key's before it, are shown until
  that one is asked for again.
- **A row taken away takes the focus in it**, as when a change does it.
- An entry in the page's history is not added, and scroll stays, so what was
  put in above the reader moves what they read, unless the browser anchors it.
- A page whose code changed loses what was typed, as before.

## Acceptance

- **`e2e/read-again.spec.mjs`**, in three engines: a reader in the middle of
  everything the page has, a dialog, a list's rows gone, new and in another
  order, a block's other arm, a page that goes on being pressed and told, a
  change that cannot be applied, another reader, another build, a page that
  cannot be shown or is sent elsewhere, a host that is not there, that could
  not read the page, for its reader or for another, or that ended as it sent
  it, a proxy between them that adds to a document or leaves out what it was
  asked with, a press made and answered meanwhile, what a press was told, and what a
  query answers for what was typed.
- **`e2e/recovery.spec.mjs`, `e2e/resource-path.spec.mjs` and
  `e2e/keyed-list.spec.mjs`**, whose recoveries had asked for a load, ask that
  the page is the one it was. **`e2e/stream.spec.mjs`**: a page listens once,
  whatever it was read again for.
- **`e2e/reload-paced.spec.mjs`** holds the pacing for both ways.
- **`src/tests/page_mark.rs`**: whose a mark is, and of what code; a page read
  at its keys, and at none that are not its; and a page that could not be read
  saying whose it is.
- **`scripts/read_again_mutations.py`**, 66 mutants, each killed.

`just e14-read-again` records them.

## 2026-12-27: Chromium fills a region in a document it reads

Playwright 1.66.1's Chromium (161) fills a region that came after the body as it
reads the document, one this page asked for among them, so there `fillStreams`
finds nothing left to do (ADR-0148 has which engines do). The mutant "a region
that came after the body is not in its place" ran in Chromium alone and survived
in CI (run 52071255859). `scripts/read_again_mutations.py` now runs in Chromium
and Firefox, where the runtime fills it.
