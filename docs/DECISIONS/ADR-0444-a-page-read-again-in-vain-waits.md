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
5. **A page that waits asks its host nothing more.** Its subscription ends as
   the reload is decided. What it was told until then it shows, and it can be
   typed in, pressed and left. A page left meanwhile is not read again, and one
   whose next page is on its way in its layout waits for that.

## Why not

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

- **The reader is not told.** A page that waits looks as it did, and what
  others change does not reach it until it is read again.
- A page that fails each time after more than ten seconds is read again at once
  each time.
- A reload that the host redirects elsewhere begins its count again.
- A press, or a navigation in place that fails, keeps its own rule.
- What is typed in a page is lost as it is read again, as before. ADR-0443,
  not yet accepted, is about that.

## Acceptance

- **`e2e/reload-paced.spec.mjs`**, eight tests in three engines on a clock of
  their own: the first at once and each wait to the millisecond, its share of
  chance, two reasons at once, no request while waiting, ten seconds that count
  as recovered, a change that cannot be applied, a page left while waiting, and
  one whose next page is on its way. Before the change one page was read 138
  times where the first test expects two.
- **`scripts/reload_paced_mutations.py`**, ten mutants, each killed.

`just e14-reload-paced` records both.
