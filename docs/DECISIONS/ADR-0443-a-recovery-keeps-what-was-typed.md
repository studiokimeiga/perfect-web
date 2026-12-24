# ADR-0443: A page read again to recover keeps what its reader typed

Status: Accepted, 2026-12-24. Revisits [ADR-0130](ADR-0130-ui-state-is-a-signal-provided-where-it-lives.md)
ruling 3, whose condition for it ("state that survives a reload and must not
be shared, such as a draft") is this case.

## The problem

The runtime reads a page again by itself in three cases: a change it cannot
apply (ADR-0145), a `reload` recovery the server sends, and a press of an
element whose handler it refused, as after a deployment. The reader asked for
none of them. Measured in Chromium, Firefox and WebKit on 2026-12-24:

- `/cart`: `HALF` typed in the promo code's field is gone after it.
- `/StorePage.html`: a page scrolled to 150 is at 0 after it.

`pw-resume` already says what typed text is: `Construct::UnsavedInput`,
"preserved separately when its own schema still matches; otherwise the user is
asked before anything is discarded". Nothing preserved it.

## Decision

1. **A recovery's reload keeps the text typed in the page's fields, the
   reader's place in the one they were typing in, and the page's scroll.**
   Only those three reloads. The reader's own reload, and a load that follows
   a navigation, keep what they kept before.
2. **It is carried in the page's own history entry**, written just before the
   reload, and again as the reader types on while the next document is on its
   way. That document removes it, whether or not it uses it (10, below). Not
   session storage: an entry belongs to one place in one tab, and nothing has
   to be found and expired later.
3. **It is shown to the same reader alone.** Each document names its reader by
   an opaque mark: the keyed derivation resource entries use, over the
   reader's private partition, which moves at a sign-in and a sign-out. It
   names no build, so it holds across a deployment. Text kept under another
   mark is dropped, and a document that carries none keeps no text. This is
   how the label ruling 3 was concerned about follows the value.
4. **A field is the same field** where everything that says which it is agrees:
   its `id`, its `name`, its element and type, the rows and uses of a view it is
   in, each by the token its key gives it, and its address in the template where
   the new document has that address. One element alone may match, and one with
   neither `id` nor `name` is known by its address only. A `name` or an `id` by
   itself is not enough: each row of a list has a field of the same `name`, and
   what was written to one person would be shown beside another. A field whose
   first value the server changed since is left with the newer one.
5. **What is never written down:**
   - anything on a page that can show a password field, whoever decides it: a
     signal, a query, a view it uses. A shown password is a text field, and
     nothing in the document says otherwise, so the server, which holds the
     whole template, names no reader on such a page. A field with a computed
     `type` counts. The browser also looks for one that something else put in
     the page;
   - a field whose `autocomplete`, or its form's, is `off`, `one-time-code`,
     `current-password`, `new-password` or any `cc-` token. This is how a page
     says it of a field that is not a password;
   - any control that is not typed in: hidden, file, checkbox, radio, select.
6. **Typed text is what came by an `input` event and is still what the field
   holds**, or what the field's own handler made of it. A value that a button,
   a signal or the server put there was not typed, and is not kept, even over
   text that was.
7. **A field and the signals that follow it change together, or neither does.**
   A field no handler of typing hears is shown at once. For any other, the code
   of each of its own handlers that had run for that text (`input`; `change` and
   `blur` where the field had been left, in that order) is asked for as the page
   starts, all of them at once. Each then runs once against a context that
   records what it sets, one field after another in the order they were typed
   in; and the text and those signals are set in one step. Until then the field
   is as the server rendered it, and stays so where a handler:
   - sends a command or navigates;
   - would change a value the device keeps (ADR-0366);
   - is on an element around the field, which hears other fields too;
   - is a `change` yet to run, since no `change` comes for text no one typed in
     this document;
   - has code that does not come.

   No event is dispatched. A reload still never replays a press.
8. **A press sends what the page showed as it was made.** Text is shown only
   once every press made before it has finished, and no press waits for it.
9. **The reader's hands win.** A field typed in since the document loaded is not
   written over, and a page already scrolled is not moved: one at its top, or
   where its address's fragment put it, was not. Focus is taken only where the
   reader has put it nowhere: on the page, or in the field the page's own
   `autofocus` chose, with nothing typed there.
10. **It is used once, and by a reload alone.** It leaves the history entry as
    the next document has started, not before, so one that could not start leaves
    it for the one after. Where that document was come back to and not read
    again, a stopped reload left it, and it is dropped.
11. **None of it can stop a recovery.** What cannot be written down, or read by
    another build, is dropped, and the page reloads and starts as before.

## Why not

- **Ask before every such reload.** It stops the reader for something they did
  not cause, on a page that can no longer be trusted, to save what can be
  saved without asking.
- **Dispatch an `input` event.** It runs a program's own handler for typing,
  which may send a command. A search that saves each key would save again.
- **Have the compiler mark a field `bind:value` wrote.** It would leave out
  `on:input={|e| { draft = e.value }}`, which is the same thing written by
  hand. A handler reaches nothing but its context, so what it does can be seen.
- **A `persist session` for signals.** A program would have to ask for it, and
  this loss is the platform's own doing.

- **Show the text at once, and let its signals follow.** The second form of
  this did. The field and the signal it is bound to disagreed until the code
  came, a press then sent the old value under the new text, and presses waited
  for each field in turn.

## Found in review

Two independent reviews, each before it landed.

The first form focused the field before its text was back, so the next key
replaced it; ran the fields' handlers at once, so two that set one signal lost
one; ran `change` and `blur` for a field still being typed in; missed a handler
on an element around the field; and looked for password fields in the browser,
which cannot see one a query decides.

The second form showed the reply typed to one person in another's box, and sent
it there, since a `name` alone made a field the same one; took a value a signal
had set for typing; and sent the old value for a press made while a field was
being followed. It also set the signals of a field that had been replaced, held
each press for as long as each field's code took, ran handlers in the order
they are written, never asked again for code that had failed to come, left a
page at its fragment, took `autofocus` for the reader's, and lost the text for
good where the next document could not start. Rules 4 and 6 to 10 are the
answer, and each finding has a test.

## Acceptance

- `e2e/recovery-keeps.spec.mjs`, three engines.
- The development server's tests (`tests/reader_mark.rs`): a reader's mark is
  the same on each page and in another build, differs between sessions, moves
  at a sign-in and a sign-out, is no session's cookie or handle, and is on no
  page rendered for every reader or able to show a password.
- `scripts/recovery_keeps_mutations.py`, recorded by `just e14-recovery-keeps`.

## Not claimed

- **Signals no field follows are not kept**: an open tab or a disclosure is as
  the server renders it, and a field inside a block that is not shown at first
  is not put back.
- **A field in a list's row is found only in the same build, and only where
  the server rendered the row.** Its token is made of the build and the key; a
  row the browser made has one of the browser's own. Elsewhere it is left empty.
- **A field that another field's handler had set** before the reader typed over
  it: it is found holding what that handler sets again, and left with it.
- **A field in a stream's part** that has not arrived when the page starts, or
  the scroll of a page still too short then.
- **In Firefox, what is typed after the reload began.** It gives the next
  document the entry as it was then; Chromium and WebKit give it the latest
  (measured, 2026-12-24).
- **Handlers' work beyond the text.** A handler that counted keys counts one.
- **A control chosen rather than typed in** (a select, a checkbox), and
  `contenteditable`.
- **A payment field the page does not mark.** Nothing else says what it is.
- **A page rendered once for every reader** (ADR-0409) names none, so keeps no
  text.
- **A `require-user-confirmation` recovery** still says that what was typed is
  not kept, and is as it was. No document presents a construct that asks it.
