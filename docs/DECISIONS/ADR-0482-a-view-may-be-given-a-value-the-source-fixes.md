# ADR-0482: a view may be given a value the source fixes

Date: 2026-12-31. Status: accepted. Amends ADR-0073 (what a template reads), ADR-0130 (a
signal's first value) and ADR-0136 (what a view is given). Milestone: E14 (charter §8.1).

## Context

A view was given names, and fields read from one. So the first thing that a person writes
with a view of their own was refused:

```pw
<Button label="Add" />        // PW0619: a prop is a value, `label={..}`
<Button label={"Add"} />      // PW5020: computed
<Stepper from={3} />          // PW5020
```

Each was refused after it had been read rightly, since a template reads what it shows by a
path, and `"Add"` has none. What a page did instead was a view for each label, or a signal
that nothing changes.

And `true` was read as a name. `<Card wide={true} />`, `<button disabled={true}>` and
`{#if true}` checked clean, were built, and asked the page for a value named `true`, which
no page has. `{true}` as text was refused as such a value (PW6601).

## Decision

1. **A text, a whole number, `true` and `false` may be written where a template shows a
   value**, as text, as an attribute's value or as the condition of an `{#if}`, and given to
   a view: `label="Add"`, `from={3}`, `from={-3}`, `wide={true}`, and `wide` alone, which is
   `true` as it is on an element.
2. **It is written into the template when the program is built.** A view is composed where it
   is used (ADR-0136), so what is built is the same, part for part, as the view's markup
   written there with the value in it: a text is escaped for where it stands, a truth is
   there or not as `disabled`, and `{#if wide}` is the branch it chooses, with nothing of the
   others. Nothing of it is read when a page is asked for. `title={"Add"}` on an element is
   `title="Add"`, to each rule on what an attribute says as well. The line break that a value
   begins a `<pre>` with is kept: HTML drops the one that a `<pre>` opens with, so one more is
   written.
3. **A handler that captures one is given it by the document**, as it is given what it
   captures of the page (`Part::Event::fixed`). A handler's module is one, whoever uses the
   view, so the value goes with the element. The host and the browser's renderer write it
   alike.
4. **A view's signal may begin at one**: `signal count: Int = from`, `Some(from)`, or a list
   it stands in. A signal's first value is written when the page is built, and a prop that
   the page has only when it is asked for is refused there by name, as before.
5. **A prop is held to its type as a value is**: `from="3"` is given as text and takes `Int`,
   and `label` alone is no `Bool` (PW0619).
6. **What the build does not do yet is refused where the view is used** (PW5020): a view whose
   markup computes with the prop, `{n + 1}` or `{#if n > 1}`, itself or in a view that it
   gives the prop to; and one that contains itself, which is made when the page runs, or that
   gives the prop to one that does.
7. **An address is held to what a written one is, however it comes to its element.** `to` in
   `<Go to="/nope" />`, where the view writes `<a href={to}>`, or gives it to a view that
   does, is told what `<a href="/nope">` is: that it names no route (PW5009), that the page
   loads from another origin (PW5052), that nothing answers the form it is the `action` of
   (PW5041), that the form's fields are none its route takes (PW5050), that the form is no
   upload's (PW5603), or that it runs code (PW5023). It is told where it is written, at the
   use of the view, once however many elements of the view hold it. A form is asked with all
   that the same use gives it, its method and its fields too. One whose method only the page
   knows was read as a `get`; it is told where neither a `get` nor a `post` is answered, and
   of its fields where only a `get` is.
8. **A view's parameter hides a signal of its module that has its name**, as it hides one in
   a function. Until now the view's markup read the signal, whatever the prop was given.

## Why not

- **Compute with it at build.** The backend runs an initializer at build (4), and could run
  `n + 1`. A page computes its other values when it is asked for, and which of the two a
  view's expression is would depend on each use of it. It is worth its own decision.
- **Make it a value the page has**, bound under a name. Every page would then carry and send
  values that never change, and the browser would render again what cannot differ.

## Limits

- **A text with a hole is computed**: `<Card title="Hello {name}" />` is refused, as before.
- **A text says what is written, a `{` apart**: `label="a { b"` is told that its `{` opens no
  expression, as an element's attribute is, and `label="AT&amp;T"` is those eight characters,
  as it is there.
- **A whole number past 2^53** is told so (PW5020): a browser counts exactly up to that.
- **`hidden={"until-found"}` writes `hidden`**, as it does for a page's value; in quotes,
  `hidden="until-found"` is written as it stands.
- **A `Float` and a record are not fixed yet**: `at={1.5}` is refused as computed (PW5020).
- **Some places take no value written in braces**, and each says so, as before: the text of a
  `<title>` (PW5029, PW6601) and of a `<textarea>` (PW5036), and a `<stream>`'s query, whose
  arguments a template reads by path (PW6601). A `<meta>`'s `content` and a `<textarea>`'s
  `value` take a text there, but for one that holds a `{` or both kinds of quote (PW5034,
  PW5036).
- **An upload's form writes where it is sent and how in itself** (PW5603): a view whose form
  sends a file and takes its `action`, `method` or `enctype` is refused, whatever each use of
  it gives. It was refused before too, as one that states none.
- **An address is asked where it is given, whether or not the view shows it there**: in a
  branch that a use does not choose, as in one that a page never shows. And a link to a part
  of a page (`#top`) is not asked for that part through a view (PW6106).
- **Of a text given to a view, only an address is asked what it says.** `<V kind="maybe" />`,
  where the view writes `<p aria-hidden={kind}>`, is told nothing, where
  `aria-hidden="maybe"` is (PW5033); nor is an `id` that two uses of a view are both given
  (PW5031). A value that a page reads is not asked either.
- **A form that sends a file is counted as its view writes it.** Where a use gives the
  input's `type`, `<Attach kind="file" />` over a form with `<input type={kind}>`, the form
  is told that it sends no file (PW5603). So is a form whose input stands in a view of its
  own, given or written, as before this.
- **Nor is a type's case, and nothing says so**: `<V n={None} />` and `<V size={Large} />`
  check clean, are built, and ask the page for a value named `None`, as `{true}` did. So
  does `{#match None}`. It was so before this, and is the next thing to end: a template's
  every read held to what its page has, not a text hole's alone.
- **Nor is a module's constant**, and only its text says so: `from={limit}`, where
  `let limit: Int = 3` stands outside the page, is refused as a value that no query binds
  (PW6601) where the view shows it as text. Where it is an attribute's value or an `{#if}`'s
  condition it checks clean and is asked of the page, as a type's case is.
- **An opaque type's value is not**: `<Row id="a" />` where `id: ItemId` is given as text.

## Acceptance

- `compiler/pw-core/tests/fixed_props.rs`: each kind of value in each place, held to the same
  markup written by hand; each way three branches can be fixed or left to the page; what is
  escaped, held to what the page's own value of the same text renders; what a handler
  captures; what a signal begins at; an address in each element that has a rule on it,
  written, in braces, given to a view and given on by one; a form's method and fields given
  with it or apart from it; and each refusal.
- `runtime/pw-render/tests/properties.rs` and `renderer-agreement.test.mjs`: the host and the
  browser write the same captures, over generated templates. The host's own test asks its
  handler table for them, which a press is held to.
- `spikes/own-renderer/e2e/stepper.spec.mjs`, in three engines, over
  `examples/demo/stepper.pw`: three uses of one view, each with its own; one in a block the
  browser renders; and one in a list's rows, beside a value of its row.
- `scripts/fixed_props_mutations.py`: each planted bug must fail them.
- `docs/evidence/E14/fixed-props.txt`, by `just e14-fixed-props`.
