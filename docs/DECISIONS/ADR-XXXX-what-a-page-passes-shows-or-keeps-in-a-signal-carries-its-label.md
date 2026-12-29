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
   view it came by.
2. **PW5003 and PW5007 do not.** A page that passes a secret is refused where
   it passes it, and what a resume manifest may hold is asked of the page.
3. **A module's signal carries what is put in it**, by an assignment or a
   `provide`, and what decided that it was, for every body that reads the same
   one: what a page or a layout shows, as far as a view that provides its own,
   which is what that view shows (ADR-0144, `labels::Markup::whose`). Another
   page's signal is another signal.
4. **A block tells what it holds what it asked**: an `{#if}` its condition, an
   `{:else if}` its own and each before it, a `{#match}` its subject, an
   `{#each}` its list, a `<stream>` its query, its `<placeholder>` aside. So do
   `disabled`, `hidden`, `inert` and `open` on an element, for its handlers and
   all in it, but the first `<legend>` of a `<fieldset>` and the `<summary>` of
   a `<details>`. A layout's `<slot />` tells each page shown in it the same.
5. **An event tells what decided that it could be raised, and what it hands
   back** (`controls.rs`). A control inside the handler's element raises it: a
   `submit`, a button that submits, or an `<input>` where there is none; a
   `change` or an `input`, a control that can be changed; a key, whatever may
   have the focus. The handler is told what each such control is under and what
   its own attributes say of its use (`disabled`, `readonly`, `type`,
   `maxlength` and the like, and for a `<select>` its options), unless one is
   always there: then that the event was raised says nothing. A `press`, a
   `blur` and the `close` of a modal dialog, which Escape closes (ADR-0141), ask
   nothing of what is inside.

   `e.value` carries the `value` of each control that may have raised it, an
   option's text where it states none, what an `<input>`'s `<datalist>`
   suggests, and what decides which of them there were. Which events have one
   is what `packages/pw-platform-web/events.pw` declares. A view's controls
   count for whatever is around it, in the page or the layout that shows it,
   and a button that names a form by `form=` counts for that form.
6. **A function or a command named as a handler is the call it stands for**,
   given its event, under what its element is under (`Labels::named_handlers`).
7. **A control is in a form where any use of its view is in one**, or where it
   names one (`form="f"`).

These are found with what each function does, to one fixed point, so a value
may go through any number of views and signals. A body is read again only once
something it is given, or a signal it reads, has grown.

## Evidence

- `compiler/pw-core/tests/labels_across_views.rs`: 111 programs, each told
  at the places named and nothing else, and 65 neighbours told nothing.
  Among those: a public prop beside a private one, a private log, another
  page's signal, a view's own, a handler beside a block, an attribute that
  decides nothing, a key and a press on an element that shows a private value,
  a form with a private button and one that is always there, and a handler that
  logs none of what it is given.
- `scripts/labels_across_views_mutations.py`: 106 mutants, all killed.
  `just e14-labels-across-views` records both.
- `pw check` says the same of all 529 programs of the repository as at
  `7b6f9c17`.
- Two reviews read the code and wrote programs of their own. The first
  generated views, props, signals, provides, blocks and layouts, and decided
  each by an interpreter it wrote; it found by hand what an event hands back,
  `disabled`, a form around a view, and a view that provides its own signal.
  The second found that a layout, an option, and a button inside a form told
  nothing: 54 programs that leaked. All 54 are refused, and 21 harmless ones
  beside them are not.
- A second generator writes forms, selects, dialogs, views and layouts with one
  handler each, and an interpreter of the HTML decides whether the log can
  differ between two readers. Of 3,000 programs 1,352 leak: none is missed,
  where `7b6f9c17` missed all 664 in the first 1,500. Its first run found
  that a `<select>` with one option, which can never change, was taken for one
  that always can. **409 of the 1,648 that do not leak are refused**: "A value
  is taken for each it may be", below, says how.

## Not claimed

- **That these are all the ways.** Each was found by looking. A proof over a
  model of the markup would say so; the model that the change under this one
  proves has no views.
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
  same: `{#if kept == "a"}<a href="/q?z=yes">`. Both rules were so.
- **What only makes a control harder to use**: a class or a style that hides
  it.
- **What a control's value says of its being changed.** `change` comes only
  where the reader chose other than what was shown, and a form with a shown
  value that its `pattern` refuses is not sent. The attribute is counted, and
  the value is not, unless the handler reads it.
- **Which of several controls raised an event**, where its handler does not
  read `e.value`, where a press landed, and what had the focus first
  (`autofocus`).
- **A record that holds a secret**, **storage**, **time** and **a run that
  stops**, as the change under this one has them.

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
- **What a reader types over a private value is taken for the private one.** A
  form that shows a reader's name and logs publicly what they changed it to is
  refused, though they may have changed it.
- **A value is taken for each it may be, and a condition for each way it may
  go.** `<button>` in an `{#if me == "x"}` and another in its `{:else}` always
  leave one, and the form around them is refused all the same. So is a public
  `<select>` that a private `{#if}` shows, though it has one option.
- **Time.** `pw check` takes 4% to 21% longer than at `7b6f9c17` on six of
  the repository's largest programs, with the change under this one counted:
  the most on `examples/store`, 374 ms for 309.

## Questions for the integrator

- Is the second cost what ADR-0366 means? It refuses `if kept { place() }` in a
  handler for the same reason. If a block is to be let through, both should be,
  and PW6801 narrowed to a command's arguments.
