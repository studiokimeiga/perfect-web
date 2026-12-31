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

And `true` was read as a name. `<Card wide={true} />`, `<button disabled={true}>`,
`{#if true}` and `{true}` checked clean, were built, and asked the page for a value named
`true`, which no page has.

## Decision

1. **A text, a whole number, `true` and `false` may be written wherever a template reads a
   value**, and given to a view: `label="Add"`, `from={3}`, `from={-3}`, `wide={true}`, and
   `wide` alone, which is `true` as it is on an element.
2. **It is written into the template when the program is built.** A view is composed where it
   is used (ADR-0136), so what is built is the same, part for part, as the view's markup
   written there with the value in it: a text is escaped for where it stands, a truth is
   there or not as `disabled`, and `{#if wide}` is the branch it chooses, with nothing of the
   others. Nothing of it is read when a page is asked for.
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
   gives the prop to; and one that contains itself, which is made when the page runs.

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
- **A `Float` and a record are not fixed yet**: `at={1.5}` is refused as computed (PW5020).
- **Nor is a type's case, and nothing says so**: `<V n={None} />` and `<V size={Large} />`
  check clean, are built, and ask the page for a value named `None`, as `{true}` did. So
  does `{#match None}`. It was so before this, and is the next thing to end: a template's
  every read held to what its page has, not a text hole's alone.
- **Nor is a module's constant**: `from={limit}`, where `let limit: Int = 3` stands outside
  the page. Shown as text it is refused as a value that no query binds (PW6601).
- **An opaque type's value is not**: `<Row id="a" />` where `id: ItemId` is given as text.

## Acceptance

- `compiler/pw-core/tests/fixed_props.rs`: each kind of value in each place, held to the same
  markup written by hand; each way three branches can be fixed or left to the page; what is
  escaped, held to what the page's own value of the same text renders; what a handler
  captures; what a signal begins at; and each refusal.
- `runtime/pw-render/tests/properties.rs` and `renderer-agreement.test.mjs`: the host and the
  browser write the same captures, over generated templates.
- `spikes/own-renderer/e2e/stepper.spec.mjs`, in three engines, over
  `examples/demo/stepper.pw`: three uses of one view, each with its own; one in a block the
  browser renders; and one in a list's rows, beside a value of its row.
- `scripts/fixed_props_mutations.py`: each planted bug must fail them.
- `docs/evidence/E14/fixed-props.txt`, by `just e14-fixed-props`.
