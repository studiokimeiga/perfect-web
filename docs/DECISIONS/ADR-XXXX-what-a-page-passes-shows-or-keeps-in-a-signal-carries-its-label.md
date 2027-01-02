# What a page passes, shows or keeps in a signal carries its label

Status: proposed. Date: 2026-12-29. Milestone: E14. Extends
[ADR-0129](ADR-0129-a-values-label-follows-it.md) and "A label is followed to
its fixed point, past an early return and through a function value" from one
body, and the functions it calls, to the views a page shows; and
[ADR-0366](ADR-0366-device-local-storage.md) with them.

## Context

A label was followed through a body and through calls. A page also gives a
value to a view, puts one in a module's signal, decides what is shown, and is
handed back what it showed. At `7b6f9c17` each of these checked clean and
built, where `place` is a command whose public log a host keeps and `me` is the
reader's own:

- **A prop.** `<V x={me} />`, where a handler of `V` calls `place(x)`. `V` says
  that `x` is a `String`, and nothing said whose.
- **A module's signal.** One handler does `shared = me` and another, in the
  page or in a view it shows, `place(shared)`. A signal the device keeps was
  labelled by its declaration; any other was public.
- **A block.** `{#if me == "x"}<button on:press={() => place("k")}>`. The line
  is logged only where `me` was `"x"`. The same handler with the `if` written
  inside it was refused. `<button disabled={me == "x"} ..>` says it too.
- **An event.** `<input value={me} on:blur={e => place(e.value)}>`. The event
  hands back what the page showed until the reader changes it.
- **What raises one.** `<form on:submit={() => place("k")}>` around
  `{#if me == "x"}<button>..{/if}`, or around a view that shows the button so,
  or in the layout of a page that does. The form is sent only where the button
  was there.
- **A handler named and not written.** `on:blur={save}` is `e => save(e)`
  (ADR-0199). No call is written, so no rule on calls asked about it.

What the device keeps was sent to the server by the same ways. `{#if kept}`
around a button that calls a command built, though ADR-0366 refuses a command
that a device value decides (PW6801), and so did `copied = kept` with
`place(copied)`. A view's `<input value={kept}>` was sent by the page's
`<form>` around it (PW6803). And a reader's own value reached a signal the
device keeps (PW6804) through a prop, another signal or an event, to be there
for whoever uses the computer next.

## Decision

1. **A view's parameters carry what its uses give them**, and all it holds is
   under what decides that it is shown (`labels::Summaries::uses`). Every use
   in the program counts, through views that show views. PW5006 and the device
   rules read a view so. It is reported once, in the view, where the log or
   the command is, and the message names the page that gives the value and the
   view it came by. PW6804 is told at the prop instead, where a view keeps on the
   device what it is given (ADR-0483), and in the view where the value came to it
   otherwise, as by a signal. A tag names a view as the page is rendered: whatever a type,
   a query or a function of the same name is, `<Member />` is the view.
2. **PW5003 and PW5007 do not.** A page that passes a secret is refused where
   it passes it, and what a resume manifest may hold is asked of the page.
3. **A module's signal carries what is put in it**, by an assignment or a
   `provide`, and what decided that it was, for every body that reads the same
   one: what a page or a layout shows, as far as a view that provides its own,
   which is what that view shows (ADR-0144, `labels::Markup::whose`). Another
   page's signal is another signal.
4. **A block tells what it holds what it asked**: an `{#if}` its condition, an
   `{:else if}` its own and each before it, a `{#match}` its subject, an
   `{#each}` its list, a `<stream>` its query, its `<placeholder>` aside. So
   does an attribute on an element, for its handlers and all in it, unless it is
   one of those listed as saying nothing of whether a control can be used
   (`controls::idle`) or as bearing on some controls alone (`bears_on`). The
   first `<legend>` of a `disabled` `<fieldset>` is left on, a view's too where
   that is what the view starts with. What decides which that is tells what is in a
   `<legend>`, and nothing beside one. Anyone can open a `<details>`, so whether it
   is `open` tells nothing, unless something decides that its first `<summary>` can
   be used, or which is the first: that tells all it holds. So does what decides that
   a key, its own or one of a letter in it, opens it by a `<summary>` that nobody
   sees. What is in a popover or a dialog is told what decided each thing
   that opens it, unless one button that does is always there, or a `<label>` of
   one that is not. A button that submits its form opens nothing. A layout's `<slot />` tells each page shown in
   it the same.
5. **An event tells what decided that it could be raised, and what it hands
   back** (`controls.rs`). What raises it is what HTML says does:
   - a `submit`, a button that submits, and Enter in an `<input>`, which presses
     the form's first such button, one that is `hidden` too, so that what decides
     which is the first decides it. Where the first is `disabled` Enter does
     nothing, but in a checkbox, where it presses the next. Where there is none,
     Enter submits a form of one such field and not of two, so another field
     decides it. A field that the browser may refuse, whatever a reader does,
     decides it too, unless the form is `novalidate`, and so does a button with
     `formnovalidate` beside one. One that nobody can reach, as in a `hidden`
     section, says what it holds: its `value`, or whether it is `checked`;
   - a `change` or an `input`, a control that can be changed. A radio button that
     is `checked` changes only once another of its group is chosen, so that there
     is one decides it, unless one can be chosen wherever it can, itself, by its
     `<label>` or by a key. A group has a name, and is of one form. Which option was chosen
     says what `e.value` was, and not that another could be, unless one of them is
     an option that nobody can choose (`disabled`, `hidden`), from which any other
     is a change, or it offers one alone. Where anyone can choose either of two, a
     change is always there to make, unless an option has an `accesskey`, which
     chooses it where the rest cannot be used;
   - a `press`, whatever is there to press: an element with nothing in it is
     not, nor is a text that may be empty. A button and a link are pressed
     whatever they say, or a view in them. Enter in a field presses the button of
     its own form that nobody can see;
   - of any control that cannot be used where it is, a `<label>` of it, around it
     or by its name. A label around several is of the first, and one in a
     `disabled` `<fieldset>` is pressed as any other. Pressing a button in a
     `<label>` is no press of the label, and pressing the line beside the button
     is;
   - a key, whatever may have the focus. What Tab passes by (`tabindex="-1"`)
     has it only once it is pressed, and so may be `blur`red only then;
   - the `close` of a `<dialog>`, what submits a form in it and what commands it
     from outside, unless Escape closes it, which an element around it may keep
     from it. A form's `method` decides whether sending it closes one.

   **While all of it is shut, what is outside it is all there is**: a form in a
   closed panel is submitted by a button elsewhere that names it, or by Enter in
   such a field, but for a colour's, and a box in it is checked, or a file chosen,
   by a `<label>` elsewhere. So those tell, whatever is always there in it. A
   `<label>` gives any other field the focus, where that can have it, and changes
   nothing. What is beside it in the same panel is shut with it, and does not
   tell: each element has what must hold for it to be used (`controls::Placed`),
   and one is outside where it needs less. What nobody can see and fill in is then
   submitted as it is, so what it holds tells, and that the form asks anything of
   it (`required={..}`, `readonly={..}`). Of what is `disabled` a form asks
   nothing. But a radio button that is off and `required` has its group asked for
   one where another of that may be on: whoever has it tells, and whether it is
   `checked`, unless anyone who sees the form can choose one of them, itself or by
   its `<label>`. An `accesskey` works on what is hidden: what has one tells too, and
   may submit what nobody can see. One on something in a button, a link or a
   `<label>`, in a view too, presses that, less where a button, a field or a link in
   it has the key, which that keeps (`Kind::Key`). It tells so where nobody sees what
   it presses, or where the button is `disabled`, which Enter on a link in it presses
   as well. What hears a press of all that is in it may hear any key there
   (`Kind::AnyKey`), and is told of each where there may be nothing in it to press, or
   only what a `disabled` `<fieldset>` may shut, less one in a button or a link that
   whoever has the key can press too.
   **That a key may press is one thing, and that it does another.** One for all is
   enough only where it is known to press: one on a date gives it the focus, one on
   a `<label>` presses another, one in a `<details>` or in a `<label>` of its own
   presses that and not the `<label>` or the button around it, and one on a button
   that is off does nothing. No key makes a double press. A key is one letter, which
   `"t 1"` is not.

   The handler is told what each is under and what its attributes say of its
   use, unless one is always there: then that the event was raised says nothing.
   **Nor does one tell where another can be used whenever it can**, of what is
   changed or sent (`Labels::firm`, `Firm::covers`). Of a public box and a
   private one in the same tab, or in the same `<fieldset>` that waits, whoever
   has the private one could have used the public one. That is so where all that
   may keep the public one from use may keep the private one from it, and the
   public one always raises that event. Neither is taken for granted:
   - a list of one option raises none, a radio button that is alone in what the
     handler is on raises one and no more, and what is stopped on its way (`|stop`)
     is not heard. A list that is shut is not open because its `<label>` is;
   - a `disabled` `<fieldset>` leaves a text that can be edited on, and what may be
     its first `<legend>`; a `<label>` is of the first control in it, which may be
     another's; and an `accesskey` works on what is hidden, so what may have one, or
     a `<label>` that may, needs less than what is beside it, and another stands for it
     there only by a key that all have, its own or its `<label>`'s;
   - of a view, what is around a use of it is asked too (`controls::leaves_alike`,
     `Markup::loose`), and where that is not known nothing stands for another.

   Of a press, a key and the focus each is told, for a link waits for nothing that
   a button does. Where a form's button can be pressed whenever any of its fields
   can be used, that Enter in one submits it too tells nothing. What an
   element says of itself for all it holds, as `hidden` and `inert`, its handler
   is told once, and what is in it need not be. An event stopped on its way
   (`|stop`) is not raised by what is inside, nor is a `submit` by a press whose
   default is prevented.

   `e.value` carries the `value` of each control that may have raised it, an
   `<output>`'s, a `<textarea>`'s or an option's text, what an `<input>`'s
   `<datalist>` suggests, the `value` of the button that closed a dialog, and
   what decides which of them there were. A view's controls count for whatever is
   around it, in the page or the layout that shows it. **What names an element
   acts on it**: `form=`, `commandfor=`, `popovertarget=`, `interestfor=`, a
   `<label for=>` and `list=`, in this body or in another that some page shows
   with it, by a name written or computed. A name that is computed tells which
   element it is, and two that are computed by what is written the same are one.

   **What is not known to leave a control as it was tells.** The lists in
   `controls.rs` are of what does: the containers whose content is always shown,
   the attributes that say nothing, the buttons that are always there. An
   element, an attribute or an event that is in none is taken to decide. Names
   and types are read as HTML reads them, in any case.
6. **A function or a command named as a handler is the call it stands for**,
   given its event, under what its element is under (`Labels::named_handlers`).
7. **A control is in a form where any use of its view is in one**, or where it
   names one (`form="f"`), for the device rules as for these.

These are found with what each function does, to one fixed point, so a value
may go through any number of views and signals. A body is read again only once
something it is given, or a signal it reads, has grown.

## Evidence

- `compiler/pw-core/tests/labels_across_views.rs`: 1,426 programs, 816
  told at the places named and nothing else, and 610 neighbours told nothing.
  Among the neighbours: a public prop beside a private one, a private log,
  another page's signal, a view's own, a handler beside a block, an attribute
  that decides nothing, a key and a press on an element that shows a private
  value, a button that says a reader's name and waits on a public signal, a form
  with a private button and one that is always there, a form beside another, and
  a handler that logs none of what it is given.
- `scripts/labels_across_views_mutations.py`: 717 mutants, all killed.
  `just e14-labels-across-views` records both.
- `pw check` says the same as at `7b6f9c17` of all 529 programs that
  `scripts/check_build_programs.py` makes of the repository's `.pw` files, some
  of several files.
- **Reviews**, each by a reader that wrote programs of its own and, from the
  fourth on, had Chromium decide which of them leak. None of them passed this at
  first, and what each found is a test case here, less what "Not claimed" and
  "What it costs" list. What they taught, in order:
  - what an event hands back, `disabled`, a form around a view, a view that
    provides its own signal, a layout, an option, a button inside a form;
  - that the lists have to be of what is known to tell nothing. They were of what
    decides, and what nobody had thought of (`DISABLED`, `commandfor`, a popover,
    `<noscript>`) told nothing. That is "What is not known" in decision 5;
  - what HTML does that this did not know of: groups of radio buttons, `<summary>`
    and `<label>`, `formnovalidate`, the hidden button that Enter presses, Escape
    in a dialog, an `id` that is computed. The checker also ran out of stack on
    two buttons that named each other;
  - that whether a control is shut is not to be asked of one element at a time.
    What must hold for each is written down and compared (`controls::Placed`),
    which is the paragraph on what is shut in decision 5;
  - that ordinary pages were refused: tabs in one form, a form that is busy, radio
    buttons that are hidden and chosen by their labels, an edit form that is
    `hidden` until it is asked for. "Nor does one tell where another can be used"
    answers those. It was too wide at first, and let a private control by where
    the two are not kept from use by the same: it is asked only of what is changed
    or sent, and what may keep each from use is asked one way of the public one
    and the other of the private one;
  - that a form with `required` radio buttons that wait was refused, that an
    `accesskey` submits what nobody can see, and that an option with one is chosen
    in a list that is `disabled`;
  - and last, that what was told in a page was not always told once part of it was
    in a view, or in a view of a view: a field that one view hides in another, a
    button that is off, a `<label>` around several, a group of radio buttons. Each
    program that is told here has since had the content of each of its elements put
    in a view, one at a time, and what came of that once more. Those that were then
    told nothing were judged, and what leaked is told now, less what "Not claimed"
    has;
  - that a rule may answer for another part of the program. That two radio buttons
    wait together was taken from each being in something that may shut, so that
    another page decided it, and that a `<label>` is there was no news where it told
    nothing itself, so that the order of the views did. And that a `<label>` chooses
    the other button of a group, that a button is one though a view is in it, that
    Enter in a field presses a button that nobody sees though a view has one that
    waits, and that an `accesskey` on a letter presses the button around it;
  - that such a key is a thing of its own. It was looked for with the text that a
    view shows, so that one beside a text was not seen, one for all was told, and one
    in a view did not keep a public button from standing for a private one. What is
    no key was taken for one. And random pages found that it presses a button that is
    `disabled`, that a radio button that is off says whether it is `checked`, and that
    a `<details>` whose `<summary>` is `hidden` is nothing to press;
  - and that a rule for one page may refuse another. That nothing stood for another
    where there was a key anywhere in the form refused a form with a shortcut on its
    "Save" or its "Help". Each control is asked for its own key now. That review found
    too that a radio button is chosen by its key where the others of its group are not
    seen, and that a key for all was taken to press where it does not;
  - and that what may be and what is are to be asked apart. Once a key was taken to
    press all that might be around it, one for all in a `<details>` in a `<label>` was
    enough for that, though it presses nothing but the `<details>`. And two radio
    buttons with a letter on each `<label>` were refused in a tab: a `<label>`'s key was
    asked of the one, and not of the other. What came of that review was not reviewed
    again. Pages made of each thing that has a key in each that may shut found one more:
    a button in a `<fieldset>` that is `disabled` was taken to be there to press.
- **A review at the pull request found one that is not about what is told.** A view
  that shows itself inside what may shut it, written below the page that shows it,
  was followed for ever, and took memory as it went, wherever a radio button that is
  `required` and off was asked what shuts it. A valid page did it. Each body is asked
  of once now, and a second way to one answers as two places in a page do. The view
  written first gave the same answer before. The repository's own mutant of two
  places in a page was not held by any test once that stood before it: one showed it
  twice in a page, and now there is one in a page and in the layout around it.
- **A browser as the judge.** The second review's generator had its programs
  decided by an interpreter of HTML written for it, which held what this code
  held: neither knew what the later reviews found, and "none is missed" said only
  that the two agreed. A new generator writes forms, selects, dialogs, popovers
  and views, and Chromium 159 decides: a page is rendered as each of two readers
  has it, all that a reader can do is tried in both, and it leaks where what the
  handler can log in one is not what it can in the other.
  - Of the 5,918 valid programs of seeds 0-2999 and 10000-13499, an early version
    missed 200 that leak. Of 1,429 that do, none is missed now.
  - Seeds 60000-61999 were not looked at until that was so. Of their 1,781 valid
    programs 425 leak, and none is missed.
  - **431 of those 1,356 that do not leak are refused**: "What it costs" says why.
    The generator leans to what is odd, as `<button type={me}>`.
  - Four more of some 13,100 in all were judged to leak, and accepted. The search
    had not tried for one reader what it had for the other, and by hand Chromium
    gives both the same. It may have been wrong the other way too.
  - It is one browser, two readers, one handler to a page and a search that stops
    after so many steps, with no style sheet, no layout, no `{#match}` and no
    `<stream>`. **It missed what the reviews found**: what is not generated is not
    judged.
  - It has been given what they found since. Of 1,843
    valid programs of two sets that were new to the final code, it accepts 690. Chromium
    has none of those leak, whichever of the two values the page's signal starts with.
  - That an `accesskey` works on what is hidden was seen there, with the key sent
    as a keyboard sends it.
    Neither the generator nor the judge is in this change.

## Not claimed

- **That these are all the ways.** Each was found by looking, and each review
  found some that the one before had not. A proof over a model of the markup
  would say so; the model that the change under this one proves has no views.
- **What a predicate says of its reader** (ADR-0307). `{#if IsAdmin}` around a
  button that logs is accepted, as it was: a predicate is public wherever it is
  asked, though it says who the reader is. The integrator is asked below.
- **One `id` in two bodies.** Where a view and the page that shows it each hold
  `id="m"`, a button opens the first of them. PW5031 refuses it in one body
  alone, and the rules here take each for the one that is named.
- **What HTML's parser makes of tags it does not nest**: a `<form>` in a
  `<form>` is dropped with its end, which ends the outer one, and a `<div>` ends
  the `<p>` it is in. `pw check` refuses neither.
- **What a modal dialog keeps from the page behind it.** One that a private value
  opened, and that nothing closes, leaves nothing else to be used.
- **The room a picture takes**, by its `alt`, its `width` or whether it loads.
- **Two elements with one `accesskey`.** Chromium presses the last of them, and
  nothing where that is off, so where some have a second, the first does nothing for
  them.
- **Two `<details>` of one `name`.** A browser leaves one of them open. Where some
  have another that is `open`, this one starts shut for them, and stays so where
  nobody sees its `<summary>`.
- **That an `id` that is computed is not empty.** `id={x}` and `for={x}` are
  taken for one name, and where `x` is `""` neither names anything.
- **How often an event is raised.** A radio button that is alone in its group
  changes once, and a box beside it that some have changes as often as they like.
  Where the button is in a view, it is still taken to stand for the box.
- **A `<progress>`, a `<meter>` or an `<output>` that a view shows to some**, in a
  `<label>` before a box that is `hidden`: for them the `<label>` is of that.
- **A `required` radio button in a second `<legend>`** of a `<fieldset>` that is
  `disabled`, where a block decides whether there is a first: that it may be off
  is not seen, nor where any of them is in a view.
- **That a field may be left as it is shown.** A `required` field that a reader
  can reach is taken for one that they can always fill in, so that a form has one
  tells nothing.
- **A second press.** `on:dblclick` on an element is told what is there to press
  and not what is there to press twice: an empty link may have nothing.
- **That a use is followed on its own.** A view shown by two pages is read
  once, with what either gives it. If one passes `me` and another shows it
  beside a view that logs `shared`, and the first view puts its prop there, the
  second page is refused too.
- **What goes to another page**: by its address, a navigation, a form's `GET`
  or a fragment. The page that reads it takes it for the address's.
- **What `optimistic` puts in a query's value** until the server answers. A
  public query may show a private argument of the command.
- **What decides that a value is kept or sent.** PW6804 asks whose the value
  is, and not whose decided it: `{#if me == "x"}` around `kept = "b"` builds,
  and another page that reads `kept` is told nothing of `me`. PW6803 is the
  same: `{#if kept == "a"}<a href="/q?z=yes">`, and a block in an `<option>`.
  Both rules were so. What an `<option>` says, itself or by a view, is its value
  where it states none, which PW6803 now asks about. What a `<datalist>`'s says
  is not sent, and is not asked about; its `value` is, as before.
- **What only makes a control harder to use**: a class or a style that hides
  it.
- **What a control's value says of its being changed.** `change` comes only
  where the reader chose other than what was shown.
- **Which of several controls raised an event**, where its handler does not
  read `e.value`, where a press landed, and what had the focus first
  (`autofocus`).
- **Storage**, **time** and **a run that stops**, as the change under this one
  has them. "A value given whole gives what is in it" follows a record that
  holds a secret.

## What it costs

- **A handler inside a private block may not log, whatever it logs.** A list
  of the reader's own orders, each with a button that logs `"opened"`, is
  refused: the line says that there was an order. This is what ADR-0129 says
  of a `for` over the same list. Log privately, or put the button outside.
- **A button that sends a command may not be shown by what the device keeps**,
  by PW6801. A program that did so was accepted, and is not now.
- **A step after a private command is private.** `match pay(me) { Ok(_) =>
  { step = "done" }, .. }` decides `step` by an answer that carries `me`, and a
  button shown at `step == "done"` may not log publicly.
- **A signal set by a private handler is private wherever it is read.** "Remove"
  in a list of the reader's own sets `toast = "Removed"`, and the toast's own
  button may not log publicly: that it is there says that something was removed.
  So with a menu that a button for administrators closes. Give what a private
  part sets a signal of its own.
- **A `<select>` whose placeholder is chosen for some** (`<option value=""
  disabled selected={me == "x"}>`), where the other options are a view's or an
  `{#each}`'s, whether or not any may be `disabled`. That one can always be chosen
  is not seen. So with a list box (`size="3"`) whose options are a view's.
- **A public `<select>` whose options a view shows**, or an `<optgroup>` of one,
  beside a control that some have: that it can always be changed is not seen, so
  it stands for no other.
- **A form in a panel that is opened**, with a field that is `required` and holds
  a private value: a button elsewhere that names the form may submit it before
  the panel is opened, and whether it does tells whether the field was empty.
  One whose field and button are in the same tab is refused as well, though they
  are shut together.
- **A hidden form with two buttons**, one of them off for some, and a field
  outside it. Which of them Enter presses is the first, and either is told.
- **What a reader types over a private value is taken for the private one.** A
  form that shows a reader's name and logs publicly what they changed it to is
  refused, though they may have changed it.
- **A value is taken for each it may be, and a condition for each way it may
  go.** `<button>` in an `{#if me == "x"}` and another in its `{:else}` always
  leave one, and the form around them is refused all the same. So is a public
  `<select>` that a private `{#if}` shows, though it has one option.
- **Two buttons of one form.** "Save", which waits on `busy`, and a "Publish"
  that some readers have: the form may not log publicly that it was sent. While
  it is busy, those readers alone can send it.
- **What is not known is refused.** An element or an attribute that is in no
  list of `controls.rs` is taken to decide, and so is what is around it. A form
  whose button is hidden is told what decided each of the form's fields.
- **A radio button whose others are written elsewhere**: in another view, one in
  each, or by an `{#each}`. That there is another is not seen, and the handler
  is told which was checked. Two that are written in one view are seen, by a name
  that is written or by one that is computed the same way, unless an element that
  is not known is around the view.
- **`required` radio buttons that wait in one `<fieldset>`**, with one that is
  checked for some. That all wait together is seen, whichever view each is in, where
  each has one place in a page: not in two such forms of one page. One in the
  `<legend>` of that set, or in a set of its own there, is told as one that waits on
  something else, though a reader who sees it can choose it. So is one in such a set
  and another beside it, where either is in a view, or the form's button is in the
  set. So is one that is written `disabled` and is checked for some, in such a set.
- **A press on what is no button**, as `<li role="button">`, in a `<fieldset>` that
  waits, with something in it that some have.
- **A form with a button that is hidden at times and another that is off then**, and
  a field that some have: that all have another field is not seen.
- **An `accesskey` that is another letter for some** (`accesskey={if me == "x" { "p" }
  else { "s" }}`), on a form's one button too, whoever sees that: what it is may be
  no key, and that both are is not seen.
- **An `accesskey` that some have on a second `<label>`**, where nobody sees what it
  presses: that all have one is not seen. So with one for all on a `<label>` in a
  button or on a letter of one, beside a button that some have, and with one that
  some have in a button in a popover, though all who open that see the button. Nor
  is it of two buttons, each with a key of its own, where the form itself is `hidden`
  and not a part of it. And where some have one in a button that nobody sees, that
  all can press Enter in a field of its form is not seen.
- **An `accesskey` on one of two radio buttons in a popover or a dialog**, where one
  is checked for some: that a reader can open that and choose either is not seen.
  With one on each it is.
- **An `accesskey` for all on a button, a box or a text** in a panel that hears a
  press and is `hidden` at times, beside one that some have: a button may be off, and
  that this one is not is not asked.
- **A box that is `hidden`, `required` and checked for some**, though its
  `<label>` is always there to check it.
- **A private field that is somewhere else than what could stand for it.** A tab
  with a public box, and a box for some outside the tab: while the tab is shut,
  the second is all there is.
- **A private control beside a public one that waits with it**, whatever either is,
  where an element around both hears a press, a key or the focus: nothing stands
  for another there.
- **An event that is stopped on its way** (`|stop`), where what stops it is around
  both the public control and the private one, or stops an `input` and the handler
  is told of a `change`: nothing stands for another there either.
- **A private link that a view shows**, in a `<label>` before a box that is
  `hidden` or waits: it is taken for what the `<label>` is of. A private button
  there is what it is of, for those who have it, and is told though the box is
  only off.
- **A `<details>` in an element that hears a press**, with a button that some have
  beside it, where a view or a block shows its `<summary>`, or nothing written does:
  that there is always one to press is not seen.
- **A `<details>` whose `<summary>` is `hidden`** and has a key that some have, for
  what in it has a key that all have.
- **A key that some have, in a `<fieldset>` that is `disabled` at times**, on an element
  that hears a press and shows a text by a view, or holds the `<fieldset>`. The text can
  be pressed then, and only one in the same body is taken to say so.
- **A form whose one button is outside it and waits** (`<button form="f"
  disabled={busy}>`), with a box in it that some have.
- **An empty element is told what may fill it.** `<div on:press={..}>` around a
  private list alone, or around `{me.name}` alone, may not log publicly: a name
  may be empty. Text of its own in it is enough where nothing else decides that
  it is there. A button or a link needs none. So with a `<label>` around a file
  that is `hidden`: a picture and a name in it may be nothing to press.
- **Time.** `pw check` takes 1.04 to 1.31 times what it did of the repository's seven
  largest programs: 376 ms for `store`, where it took 302. What it does for an element
  with a handler grows with what is in that, and with what is around it. Of 50 such
  elements, each in the one before, it takes 0.4 s; of 100, 2.3 s, where it took 0.06;
  and of 200, 20 s.

## Questions for the integrator

- Is the second cost what ADR-0366 means? It refuses `if kept { place() }` in a
  handler for the same reason. If a block is to be let through, both should be,
  and PW6801 narrowed to a command's arguments.
- Is what a predicate says private? ADR-0307 would have every command that
  requires `IsAdmin` shown under `{#if IsAdmin}` (PW5048). Were that a reader's
  own, none could be logged publicly as used, and an administrator's use of one
  is what an audit log is for. It is left public here.
