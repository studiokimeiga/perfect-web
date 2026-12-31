# ADR-0471: An attribute is one its element has

Date: 2026-12-27. Status: accepted. Follows ADR-0469 and adds rows to ADR-0463's
table. Amends ADR-0142 (a `bind:` in a view with no signal).

## Context

ADR-0469 refuses what stands in a tag and is no attribute. An attribute that HTML
does not have still checked clean, was sent, and did nothing:

| Written | Where it comes from |
|---|---|
| `<p className="big">`, `<label htmlFor="x">` | React |
| `<p v-if="open">`, `<input v-model="name">` | Vue |
| `<p clas="big">`, `<img scr="/a.png">` | a slip of the hand |
| `<button href="/x">` | HTML has it, on another element |
| `<p align="center">` | HTML had it, and took it out |

The language's promise is that such a mistake is found before anyone meets it.

## Decision

1. **An attribute its element does not have is refused** (PW5054), at its name.
   One with a value in braces is refused as one in quotes is.
2. **Which attributes an element has is the standard's to say.** The table is
   `compiler/pw-core/src/html_attributes.rs`: 113 elements and 146 attributes, from
   the index of <https://html.spec.whatwg.org/multipage/indices.html> as it was on
   2026-12-27. `scripts/html_attributes.py` makes it from the saved page, and with
   `--check` says whether it is current. The page has two lists, one of elements and
   one of attributes, and they differ in two places: only the first has `rel` on
   `<form>`, and only the second `closedby` on `<dialog>`. The table is both.
3. **Beside it, an element takes**:
   - what the language writes in a tag: `on:`, `style:`, `bind:`, a `<textarea>`'s
     `value`, and `animation={pulse}` where the declaration animates `pulse`;
   - `data-*`, `role` and `aria-*`, whose names PW5033 knows;
   - RDFa's `property`, `typeof` and the rest, and `content`, `rel` and `rev` beside
     one of them;
   - fifteen names that others add and a browser reads, `capture`, `controlslist` and
     `webkitdirectory` among them, each written with the page that says so. One browser
     is enough: there, "it does nothing" would be false.
4. **A name is read as HTML reads it, whatever its case.** `tabIndex`, `readOnly`,
   `autoComplete` and `srcSet` are sent as they are written and work, so they are no
   error. One did not work: `readOnly={false}` was sent as `readOnly="false"`, which
   HTML reads as true. A boolean attribute is one in any case now, and which are is
   the index's to say too: `<input switch={on}>` was sent as text. What HTML gives one or
   two elements is, on a custom element, its author's, and stays the text it is given:
   `alpha`, `credentialless` and nine more. What a component of anyone's means by being
   there, `open` or `disabled`, and what every element has are read as HTML reads them.
5. **It is told what to write**, the first of these that is true of it:
   - a name of another framework's is told HTML's, or the block that does the same,
     from the one table of ADR-0463: `className` is `class`, `v-if` is
     `{#if open} .. {/if}`, `key` belongs in the `{#each}`;
   - what HTML left to CSS is told so, or to choose a class where the page computes
     it, since no style holds a computed value; and what HTML replaced is told by what:
     `<a name>` is `id`;
   - a name that other elements have is told which;
   - a name mistyped is told the nearest its element has;
   - any other is told that a name of one's own begins with `data-`.
6. **Nothing is guessed.** A name is near when it is one slip away: a letter left
   out, added, changed, or changed places with the next; or two slips in a name of
   eight letters or more. In a name of four letters or fewer a changed letter makes
   another word, and is no slip: `row` is not told `rel`. Nor is a word of its own,
   such as `ref`, `lat` or `tile`, an opposite, `validate` for `novalidate` or
   `unchecked` for `checked`, or anything near `id`, as `idx` and `uid` are. Where
   more than three names are as near, none is told.
7. **One mistake is one error.** Where a rule that knows more answers the attribute,
   PW5054 says nothing: an event (`onclick`) and `<style scoped>` are PW5023's, a
   value on a `<select>` PW5036's, `bind:title` PW5304's, one given twice PW0028's.
   What any other rule says of an attribute no element has goes with PW5054. And a
   rule that asks for an `alt`, an `aria-label`, a `rel`, a `role`, a `tabindex`, a
   label's `for`, a `type`, a `method` or an `open` does not ask for one that is there,
   mistyped: `<img atl="A cat">` is told to write `alt`, and not that it has none. It
   does ask where this rule says nothing, as in a drawing.
8. **`bind:title={name}` in a view that has no signal is refused by PW5304**, which
   says what to write. It had said so only where the declaration had a signal, a
   handler or a dialog, and the backend refused the rest as "a directive" (PW6601).
9. **In a drawing, a name of React's or Vue's is refused**, and no other: `className`,
   `v-if`, and SVG's own names as React writes them. An icon copied from a React
   program has `strokeWidth`, which no browser knows, and was drawn without it.
   `viewBox` is SVG's, and taken. A view may hold a part of a drawing alone, `<g>` or
   an `<a>` round a `<rect>`, and it is read as one. What a component, a custom
   element and one that holds a resource are given there is theirs: `strokeWidth` may
   be a view's own prop.

Of the 727 `.pw` files in this repository and the 86 blocks of `pw` in its documents,
none is told or sent anything else.

## Why not

- **Accept what a browser accepts.** A browser accepts every name, and says nothing.
- **A list written by hand.** It would be what one person remembers. The test that
  holds the table reads the standard's other list.
- **Refuse `tabIndex` too, for one spelling of each thing.** It works, and a refusal
  that says otherwise would be false.
- **Refuse only a name near a real one.** `v-if` and `foo` are near none, and do as
  little.
- **Let `align` and `bgcolor` pass**, since a browser still reads most of them. The
  standard says no page may use them, and each has a line of CSS that does the same.
- **A new place in the table of habits.** An attribute stands where `*ngIf` and
  `@click` do, in a tag, and the row is the same: a spelling, and one sentence. The
  check asks the table for one thing: which names are React's or Vue's, in a drawing.

## Limits

- **What is in a drawing is not judged**, but for names of React's and Vue's. What
  `<svg>` and `<math>` are given and hold is other standards', an HTML element in a
  `<foreignObject>` with it: `<path strok="red">` checks clean.
- **An `<a>` that a view holds alone is HTML's**, unless an element only SVG has
  stands in it, or in a block in it. `<a fill="red">Home</a>`, used in a drawing, is
  refused, and so is one that holds a component alone.
- **An element only SVG has makes a drawing of what it holds**, wherever it is written:
  `<view><p clas="y">` checks clean.
- **`<label form="a">`, for `for`, is told the elements that have `form`**, and not
  that the label names nothing until that is done.
- **Nor is a component**, whose props PW0619 and its like answer, though it is named
  as an element is: `<Header text={t} />` is the program's own. Nor is **a custom
  element**, whose attributes are its author's, or an element HTML does not list,
  such as `<center>`: nothing refuses the element itself.
- **Nor are `<embed>`**, which the standard gives any attribute, an element that
  holds a resource, whose other attributes are its arguments, or `<script>`, `<base>`,
  `<meta>` and a canonical `<link>`, which have rules of their own.
- **The table is the standard's on one day.** An attribute it gains is refused until
  the table is made again. So is one that another document proposes and that is not
  among the fifteen, such as `webkit-playsinline`.
- **Some of the fifteen are one browser's**, `focusgroup` and `interestfor` among
  them, and nothing says that the others ignore it.
- **An attribute is judged by its element alone.** `<source srcset>` in a `<video>`
  is taken, though it is for a `<picture>`; `<input checked>` is, whatever its `type`.
- **RDFa's `rel` alone is refused** on an element that HTML gives none, though RDFa
  allows it: without another of its attributes beside it, it is read as HTML's.
- **A mistyped `id` is told as three mistakes** in `<label for="a">A</label><input
  idd="a">`: the name, the label that names nothing, and the field nothing names.
- **Some rules still read a name only as it is written**, in lower case, such as the
  one that reads an upload form's `enctype`.
- **Of other frameworks' names, the commonest have a row.** `ref`, `v-html` and
  `dangerouslySetInnerHTML` are refused, and told what any unknown name is.

## Acceptance

- `compiler/pw-core/tests/attribute_names.rs`: every attribute of the standard's list
  of elements, on each of its elements; one of each on an element that has it not;
  each kind of name above, what it is told, and what is told nothing.
- `compiler/pw-core/tests/habits.rs`: each new row, both ways.
- `scripts/attribute_names_mutations.py`: each planted bug must fail one of the two.

`just e14-attribute-names` records them.
