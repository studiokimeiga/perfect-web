# ADR-0444: a page read again to recover, and told to again at once, waits

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-24.
Milestone: E14. Amends ADR-0145's refusal and the protocol's `reload`
recovery, which were made at once however often they came.

## Context

- **The runtime reads its page again by itself** where it cannot go on: a
  change the document cannot apply (ADR-0145), and a `reload` the host asks
  for, as when it has forgotten the document.
- **A reload that does not help was made again as fast as the host answered.**
  A host that answered every document with `reload` was asked for 438
  documents in three seconds by one open page (ADR-0220, amended 2026-12-24).
  That cause is gone. Others give the same loop: a host behind a balancer that
  sends a page's stream to one that never served it, a host that forgets as
  fast as it serves, or a change that no document can take.
- **Every open page does it together**, against a host that is already failing.
- **A press of a refused handler is bounded already**: a second within ten
  seconds is not made, and says so. The reader pressed, and can press again. A
  page that no one presses cannot give up: it would show old content for good.

## Decision

1. **The first is made at once**, as before.
2. **Each after it waits, while documents go on failing within ten seconds of
   the reload that asked for them**: about a second, then twice the last, to a
   minute. A document that goes on for ten seconds has recovered, and the next
   is made at once.
3. **Half of each wait is chance**, so that the pages of a host that fails do
   not come back together.
4. **How many have been, and when, is in the page's history entry**: it
   belongs to one place in one tab, and holds nothing of the reader's.
5. **What is under way ends first**, the first time too. A press is answered,
   so that it is not cut off between its command and what follows from it, as
   going to the order it placed; and a page whose next page is on its way
   waits for that, looking again each second.
6. **A page is a page until it is replaced.** While it waits it hears its host
   and shows what it can, as any page does. A host that answered `reload` has
   nothing for this document, so it is asked again as one that fails is: after
   a quarter of a second, then twice the last, to five seconds.

## Why not

- **End the subscription as the reload is decided.** It was this decision's
  first form. An independent review found that where the reload is then not
  made, as after a link to a file that the browser downloads, the page heard
  nothing for good, which it did not do before.
- **Give up after some number.** A host that is back after ten minutes would
  leave each page as it was, looking current and hearing nothing.
- **Bound it on the host.** The host that causes it is the one that fails, or
  one that never saw the document before.
- **Session storage**, which the press's bound uses. It can be refused, and
  then nothing would be bounded; and it outlives the place it is about.
- **`Retry-After`, or a wait the host names in the frame.** A host that knows
  it is failing could ask for longer. Nothing sends one today, and this bound
  must hold without it.

## Limits

- **The reader is not told.** A page that waits does not say so, and shows
  nothing from a host that has forgotten it, a press of its own among it.
- **A change it could not apply may be there in part.** A set of changes is
  applied one at a time, and those before the one refused stay: a cart was
  seen with one item in its count, and called empty below it. Before, that was
  so until a reload began; now it is until the wait ends. Later changes are
  shown over it.
- What a press's answer says on the page itself is lost as it is read again.
- **A page that the browser said was unloading, and was not, is not read
  again**: after a link to a file it downloads, or a load that was stopped. It
  hears its host, as before. (The mark that says so is not the pacing's, and
  only a page shown again takes it away.)
- A press holds a reload until it is answered or given up: about half a minute
  at most, by the deadlines commands have (ADR-0382).
- A page that fails each time after more than ten seconds is read again at once
  each time.
- A reload that the host redirects elsewhere begins its count again.
- A press of a refused handler, or a navigation in place that fails, keeps its
  own rule.
- What is typed in a page that is loaded again is lost with it. Most are not
  since ADR-0443: they take what their document shows, and wait by this rule.

## Acceptance

- **`e2e/reload-paced.spec.mjs`**, fourteen tests in three engines on a clock of
  their own: the first at once and each wait to the millisecond, its share of
  chance, two reasons at once, ten seconds that count as recovered and one
  millisecond less that does not, a clock set back, a change that cannot be
  applied, how often a host with nothing to say is asked, then one that has
  something again, a page hidden and shown as it waits, a reload that cannot
  be made, a press under way and one made meanwhile, a page left while waiting,
  and one whose next page is on its way. Before the change one page was read 138 times where the
  first test expects two.
- **`scripts/reload_paced_mutations.py`**, twenty mutants, each killed.

`just e14-reload-paced` records both.
