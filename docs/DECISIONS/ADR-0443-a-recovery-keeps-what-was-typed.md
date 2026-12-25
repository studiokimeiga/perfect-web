# ADR-0443: A page read again to recover is as its reader left it, or as it is rendered

Status: Accepted, 2026-12-24. Revisits [ADR-0130](ADR-0130-ui-state-is-a-signal-provided-where-it-lives.md)
ruling 3, whose condition for it ("state that survives a reload and must not
be shared, such as a draft") is this case.

## The problem

The runtime reads a page again by itself where it cannot go on: a change it
cannot apply (ADR-0145), and a `reload` the server sends (ADR-0444 says when).
The reader asked for neither. Measured in Chromium, Firefox and WebKit on
2026-12-24:

- `/cart`: `HALF` typed in the promo code's field is gone after it.
- `/StorePage.html`: a page scrolled to 150 is at 0 after it.

`pw-resume` already says what typed text is: `Construct::UnsavedInput`,
"preserved separately when its own schema still matches; otherwise the user is
asked before anything is discarded". Nothing preserved it.

## Decision

1. **All of it, or none but the scroll.** After such a reload the page is as
   its reader left it: each signal, what is typed or chosen in each control,
   the reader's place in the one they were in, and the scroll. Where any of the
   first three cannot be so, none of them is, and the page is as the server
   renders it. Text without what says who it is for could be sent to someone
   else: a note marked private would come back public.
2. **It is put back, not done again.** Values are set, before any handler is
   bound. No handler is loaded or run, no event dispatched, no command sent.
3. **Only for the same page.** The next document is to have
   - the same reader: each names its own by an opaque mark, the keyed
     derivation resource entries use, over the reader's private partition,
     which moves at a sign-in and a sign-out;
   - the same template, by its schema: the same markup, the same choices of
     what to show, and the same code of each handler. After a deployment that
     changed the page, only the scroll is kept;
   - the same first value of each signal that is kept, and of each control. The
     server's newer value wins, and with it the rest is as rendered.
4. **A control is the same control** where everything that says which it is
   agrees: its address in the template, its `id`, `name`, element and type, and
   the rows and uses of a view it is in, each by the token its key gives it. One
   alone may match. Each row of a list has a field of the same `name`, and what
   was written to one person would be shown beside another.
5. **Where it cannot be made the same once begun, the page is read once more**,
   without it: a control is gone, does not take what it held, or a signal does
   not stay. Meanwhile it takes no press.
6. **What the device keeps is the device's** (ADR-0366). Such a signal is not
   written down. It is read from the device first, with what another tab has
   put there since. One the device had no room for is the page's.
7. **It is carried in the page's own history entry**, for the next document
   alone, which takes it out before it does anything else with it. One come
   back to, or at another address, drops it. Not session storage: an entry
   belongs to one place in one tab, and nothing has to be found and expired.
8. **The page is the reader's until it is replaced.** What they type as the
   next document comes goes with it. What they press then is answered, and the
   page is written down again after it; where a browser gives the next document
   the entry of before the press, none of it is used, since what was sent would
   be shown as not sent.
9. **The reader's hands win in the next page too.** One already typed in, or
   scrolled, is left as it is, and so is a focus the reader has moved. The
   page's own `autofocus` is not the reader's.
10. **Nothing is written down**
    - of a page that names no reader: one rendered for every reader
      (ADR-0409), or one whose template can show a password field, whoever
      decides it. A shown password is a text field, and nothing in the document
      says otherwise, so the server decides that, by the whole template. A
      field with a computed `type` counts. The browser looks for one that
      something else put in the page;
    - once something is typed where it is not to be kept: a field whose
      `autocomplete`, or its form's, is `off`, `one-time-code`,
      `current-password`, `new-password` or any `cc-` token, a file, or a
      `contenteditable`. A signal may hold what was typed there;
    - where a control that is changed has nothing to tell it from another;
    - where a field being typed in has a `change` handler, which has yet to
      hear the text. It would never hear it: no `change` comes for text no one
      typed in that document.
11. **None of it can stop a recovery.** What cannot be written down, or read by
    another build, is dropped.

## Why not

- **Keep the text, and run its handlers again for the signals they set.** It
  was this decision's first three forms. Three independent reviews found new
  ways for each to be wrong (below), and each answer was another rule. The
  signals are plain values and none may hold a secret (ADR-0130, rulings 7 and
  8), so they are kept themselves.
- **Keep the text alone, or what can be kept of a page.** The third review's
  first finding: the text came back and the choice of whom it was for did not.
- **Ask before every such reload.** It stops the reader for something they did
  not cause, on a page that can no longer be trusted, to save what can be
  saved without asking.
- **A `persist session` for signals.** A program would have to ask for it, and
  this loss is the platform's own doing.
- **Keep it for the press of a refused handler too**, the third reload the
  runtime makes. A handler is refused where the deployment changed it, so the
  next document's template is another.

## Found in review

Three independent reviews, each of a form that kept the text and ran its
handlers again.

1. The field was focused before its text was back, so the next key replaced it;
   two handlers that set one signal lost one; `change` ran for a field still
   being typed in; a password field that a query decides was not seen.
2. A reply typed to one person was shown in another's box and sent there, by a
   `name` alone; a press sent the old value under the new text; presses waited
   for each field in turn; a field's text was lost where the next document could
   not start.
3. What a text was for went back to its first value while the text came back; a
   draft the device keeps was written over; a message just sent was shown as
   not sent; putting the focus back ran another field's handler of `blur`,
   which sent a command; and text was shown on another page of the same layout.

Each finding has a test, or a rule under which it cannot arise.

## Acceptance

- `e2e/recovery-keeps.spec.mjs`, three engines.
- The development server's tests (`tests/reader_mark.rs`): a reader's mark is
  the same on each page and in another build, differs between sessions, moves
  at a sign-in and a sign-out, is no session's cookie or handle, and is on no
  page rendered for every reader or able to show a password.
- `scripts/recovery_keeps_mutations.py`, recorded by `just e14-recovery-keeps`.

## Limits

- **After a deployment that changed the page**, nothing but the scroll is kept,
  and a draft typed in it is lost, as it was.
- **A row's token is made of the build and its key.** Text in a row's field is
  kept in the same build only, and where the server rendered the row.
- **A page is as rendered where the server's own value has moved** under a
  signal or a control the reader had changed, all of it.
- **A draft in a field, where the device holds an older one and had no room for
  this**: the next page starts with the older one in it, so it is as rendered.
  The reader was told there was no room.
- **In Firefox, what is typed after the reload began** is not kept. It gives
  the next document the entry as it was then; Chromium and WebKit give it the
  latest (measured, 2026-12-24).
- **A field in a stream's part** that has not arrived when the page starts is a
  control that is gone, so the page is as rendered.
- **What a program holds outside its signals and controls**, such as an open
  `<details>` or a scrolled box within the page.
- **A payment field the page does not mark.** Nothing else says what it is.
- **A page that waits for WebKit's `autofocus`** takes its first press a frame
  later, where it has one.
- **A `require-user-confirmation` recovery** still says that what was typed is
  not kept, and is as it was. No document presents a construct that asks it.
