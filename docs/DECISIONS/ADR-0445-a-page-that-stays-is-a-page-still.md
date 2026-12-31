# ADR-0445: a page that was to be left, and was not, is a page still

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-26.
Milestone: E14. Amends ADR-0306 (a navigation keeps the layout), ADR-0280 (a
navigation after a commit) and ADR-0444 (a page read again), whose page took
itself for one that is leaving as soon as a load began.

## Context

- **A load does not always end in another page.** A link's answer may be a file
  to keep, or nothing (204). The browser then stays where it was.
- **No browser says so to the page.** `beforeunload` has fired, and nothing
  comes after it (measured in Chromium 145, Firefox 146 and WebKit 26.0). The
  Navigation API, which Firefox has not, says nothing either: its signal is not
  aborted for a file or a 204.
- **What the page did from then on**, in all three:
  - after a link to a file in a page with a layout, such as "Export CSV", it
    took no press at all. The runtime had read the whole file to see whether it
    was a page, and then taken itself for one that was leaving;
  - after a link the browser followed itself, the next link in place began and
    never ended, and the page took no press after it;
  - it was never read again to recover (ADR-0444).

## Decision

**The page goes on where the runtime's own request says that it stays, or where
its reader does something in it.** That a load began says neither.

1. **A link's answer is known by its head.** The runtime asks for a link's page
   itself (ADR-0306). An answer is no page where it is empty (204, 205), or where its
   `content-disposition` says any word but `inline`: a file to keep (RFC 6266). One of
   another type than `text/html` may be shown or kept, as the browser likes. None of
   these is read. The browser is sent to the link, unless the answer was empty, and the
   page goes on.
2. **Where the runtime may not read the answer**, as that of another origin that a
   link was sent on to, the browser is sent there and the page goes on too.
3. **To go on** is to take presses again, and to ask for what the page was told
   since it was held: that was dropped as it came.
4. **A page of another build or layout holds this one**, as before: it is certain to
   come.
5. **The page a handler goes to after its commit is owed** (ADR-0280), and holds this
   one until it is shown, or another that its reader chose since. Let go, this one
   would take the same order twice. So it is owed too where a link was followed while
   the command was in flight, which may be to no page. This is so on a page with no
   layout as well.
   - Where the browser began to load something else since, which may be a page, the one
     owed waits a minute for that and is then loaded.
   - **Its own load is never ended by the page that waits for it.** That it was asked
     for is known as the runtime asks, and not by `beforeunload` alone, which Safari on
     an iPhone does not send (MDN's compatibility data, 2026-12-26). Until a review
     found it, such a page was asked for again each second, and never came where it
     took longer.
   - Where the runtime read its answer and it is a page, it is waited for however long
     it takes.
   - Where the answer says that it is nothing, or a file to keep, that is what the
     handler went to: it is given to the browser once, and the page goes on.
   - Where only the browser will know, it has two minutes, longer than a proxy waits for
     its host (nginx's default is one). If nothing came then, it is taken for no page,
     and this one goes on. That ends no load either.
6. **The later choice is the one shown.** A link followed in a page that another is to
   replace is taken, whatever that is. Where the browser may be loading another, less
   than a minute ago, it is the browser that is given the link, since only a load
   ends a load. One gone back to is a choice too.
7. **A press says that its reader is still here**, whatever the browser began to load
   before.
8. **A page is read again in place whatever the browser is loading** (ADR-0444
   amended): that stops no load. How often it was read in vain is written in its
   history entry only as it is loaded again, for the page it is then. One that has to
   be loaded again waits, as the page owed does.
9. **A load that is stopped, and one that a place in the page overtook, are told
   apart** (ADR-0280 amended). Of a page that is loading, Chromium's `navigate` event
   says the same of both: its signal aborts. But a place, or a link with `download`,
   has a `navigate` of its own, and there the load goes on. WebKit aborts no signal,
   and has let the load go: it is asked for again. Of a place gone back to it is the
   other way about: Chromium ends the load, and its signal says so; WebKit goes on.
10. **A command's deadline ends the wait for it, not only its request.** WebKit
    settles no request kept alive past a page it has begun to leave, aborted or not:
    the press never ended.
11. **The interactive route's activation is bounded at 76 KiB** (ADR-0188's gate item
    7b, as ADR-0439 amended it). The development host sends the runtime as it is
    written, its comments in it: 75,627 bytes with Brotli, of which this decision is
    2,081. Minified and without its reports it went from 28,883 to 29,502 (`esbuild`,
    2026-12-27). A page that talks to no server (ADR-0413) is owed nothing, and does
    not hear its own leaving: its runtime has none of this but a mark.

## Not chosen

- **To take a time, a `pageshow` or an aborted signal for a sign that the page
  stayed**: three forms of this did. It needed a rule for each pair of loads, and
  three reviews each found an order that was sent twice, or a file that was lost.
- **To give a file to the browser by a link with `download`.** A second answer that is
  refused, as a session that ended, would be saved as a file and not shown.
- **A `download` attribute asked of the author.** It is the right thing to write, and
  the runtime leaves such a link alone. A page should not stop where it is missing.

## Limits

- **Where the browser sends no `beforeunload`**, as on an iPhone, the page does not
  know that the browser is loading a link of its own. So one owed, or one read again,
  may be loaded over it. Not tried on an iPhone: the tests keep the event from the page.
- **What a browser does that is none of the three measured** is not known. One that says a
  load was stopped, as its reader goes back to a place in the page, is not believed unless
  it is a Chromium: the page is held, as where nothing is said.
- **A page may be held for up to a minute** before it goes to an order's page: where
  its reader had the browser load something else as that page came, and it was no page.
  And for two, where what its press went to was no page and only the browser knows that:
  one of another origin, one of a page with no layout, or one kept for its type alone.
- **An order's page that only the browser knows, and that takes longer than two
  minutes**, is let go of: a press before it comes is a second order.
- **A load that ends in no page, where neither the runtime nor the browser could say
  so**, holds the page for good. Links are followed in it, and it may be loaded again.
  - In WebKit, and in a Firefox with no Navigation API, one that its reader stopped.
  - In Firefox and WebKit, one that its reader stayed for at a "Leave site?" dialog.
  - In Firefox, one ended by its Back button, to a place in the page.
  - In Chromium and Firefox, one stopped after a place in the page was followed.
  - In all, one that was a page as the runtime read it, and none as the browser did.
- **Something else that the browser loads for longer than a minute** may be ended by the
  page owed, by one read again, or by a link followed since.
- **What is shown in place after a press may be replaced**, a handler's page or a link's,
  by one that its reader asked the browser for before that press, where it was slow. A
  press says that its reader is still here, and to show a page in place ends no load.
- **A file not yet begun is lost where its reader follows another link.** So it is of
  two links to files, one after another, with no runtime at all: a browser has one load
  under way at a time (measured in the three, 2026-12-26).
- **A place in the page gone back to while another is on its way** gives this one back in
  Chromium, whose load that ends. In WebKit the page on its way comes. In Firefox it comes
  where a script went back, and not where the browser's own Back did; this one is held.
- **In Chromium, a load that the page begins in the same task as a script's
  `history.back()`**, or in a timer of 0 ms after it, goes on though its signal aborts: a
  press made after that is taken, and may be a second order (12 of 12 times). Not seen from
  1 ms on, nor with the browser's own Back (12 tries, 2026-12-30). It is so with and
  without the amendment below.
- **Back or forward, and then a file before that page came**, leaves this page at the
  other's address.
- **A page loaded again to recover that ends in no page** is not loaded once more.
- **A press made while the runtime asks for a link's page is not taken**, as before, a
  file's or not.
- **As it begins to load a page, WebKit tells the page nothing more of a command in
  flight**, which is given up at its deadline, and loads no handler's code until it is
  done, a file's or not (measured, 2026-12-24). Firefox and WebKit end at once a command
  not sent with `keepalive`: one that comes, with the page's others sent with it and not
  yet answered, to more than 64 KiB (measured, 2026-12-30). Such a press says that it did not work.
- A link to a file is asked for twice, once by the runtime and once by the browser, as
  before.
- **What a browser does with a file it is given is its own.** The WebKit of Playwright
  1.58 on Linux showed a type that it could, such as a page or a table, though its
  `content-disposition` said to keep it. There the page was left, as after any link. That
  of 1.66.1 keeps it, as on a Mac, and a test holds each to that. WebKit shows a page to
  keep by another word than `attachment`, on both.

## Acceptance

- **`e2e/page-stays.spec.mjs`**, 59 tests, one of them for Chromium alone, one for
  WebKit, one not for Chromium, and three not for WebKit: a
  file, a page to keep by either word, and nothing, each leaving the page as it was;
  what the browser alone knows to be a file; a text, which is shown; links of the
  browser's own; another origin's file; one that is there but once, and one with no
  end; an order sent once, whatever its page's answer and whatever is followed as it
  comes or before it is answered; a page that owes an order's and goes there, with a
  layout or none, and waits for a slow one; a press that goes to no page; one its
  reader came back to, which does not; the later of two choices, just
  before the page owed is gone to among them; a browser that does not say that it leaves; a press that the
  page's leaving cut off; what the page is told on its way out, over both transports;
  a page read again to recover, in place or whole; and a layout's link that has a
  press, before, while and after the next page's runtime loads.
- **`scripts/page_stays_mutations.py`**, 55 mutants, each killed.

A host of the test's own answers for the links: Chromium and WebKit ask for a file to
keep past `page.route`.

`just e14-page-stays` records both.

## Amended, 2026-12-30: Firefox says that a load was stopped, and may go on

Firefox had no Navigation API when this was measured (146). Playwright 1.66.1's (162)
has it. A place in the page is gone back to while the next page is on its way:

| | Chromium 161 | Firefox 162 | WebKit 27.2 |
|---|---|---|---|
| `navigate`'s signal aborts | yes | yes | no |
| the load, where a script goes back (`history.back()`) | is dropped | goes on, and its page is shown | goes on, and its page is shown |
| the load, where the browser's own Back does (Playwright's `goBack()`) | is dropped | is dropped | goes on, and its page is shown |

So the page was taken for one that stays, and took a press: an order was sent twice, by a
test that had been here since this decision, as soon as it ran in that Firefox. The page
cannot tell the two rows apart there: the signal, its reason and the `navigate` of going
back come in one task, in one order, in both. **So Firefox is not believed of either**, and
Chromium is, by its `navigator.userAgentData`, which no other engine has, and which it has
where the page is served securely. Anywhere else the page is held until the next is shown,
or, where none is, until a link is followed in it.

Of the two mistakes this is the smaller. A reader of Firefox who goes back by its button
finds that the page takes no press, as with an older Firefox. After an order it takes one
again in two minutes, or, where the runtime had read the answer and it is a page, once a
link is followed. The other mistake was a second order. It is the same after Forward, and
where a script goes back and the load is then stopped.

A load that is stopped is the same in Chromium and Firefox now, and the page takes presses.
Firefox also answers a command in flight as it begins to load a page, where the command is
sent with `keepalive`, as each is while it and the page's others sent so, and not yet
answered, come to no more than 64 KiB. One more test runs in it for that.

An independent review measured this in 225 runs: 25 things done meanwhile, for a link, an
order's page and a page read again, in the three, with the runtime's own functions in a
page of the review's. No press was taken in them while a load went on.
