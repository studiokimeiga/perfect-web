# ADR-0472: Markup is a line of its view

Date: 2026-12-27. Status: accepted. Follows ADR-0469. Uses ADR-0463's table, and
extends ADR-0243's amendment of 2026-10-09 (markup is no operand).

## Context

A view's markup is sent as it stands: the renderer gathers each region of it, in
order, and works out nothing around them. A view was free to write markup where a
value goes, and nothing said what became of it:

| Written | Sent |
|---|---|
| `<main>{if open { <p>a</p> } else { <p>b</p> }}</main>` | `<main></main><p>a</p><p>b</p>` |
| `if open { <p>a</p> }` | the paragraph, open or not |
| `match seen { New => <p>a</p>, Old => <p>b</p> }` | both |
| `let row = <p>a</p>` | the paragraph, where the `let` is |
| `<ul>{for n in names { <li>{n}</li> }}</ul>` | one item, after the list |
| `"Hello"`, `{name}` or `1 + 2`, on a line of its own | nothing |

Each checked clean in a view. In a page the ones in braces failed later, in the
build, with a message about something else (PW6601). The first is what a person who
knows React writes on the first day, and it shows both of two things of which one was
meant: the text for a reader who is signed in, beside the one for a reader who is not.

One of the repository's own programs, `examples/accepted/A-002`, was written so.

## Decision

1. **Markup is a line of its view, or stands in other markup.** Anywhere else it is
   refused (PW5055): in an `if`, a `match`, a `for`, a function given to `.map(..)`, a
   list, a `let`, a call, an attribute, a prop, and in the body of a function that is
   no view. A test (ADR-0465) holds none either, and is told to leave it out: a test
   runs functions, and no page.
2. **It is told once for each whole value**, at the word of the outermost `if`,
   `match`, loop or `.map` that holds it, or at the markup where none does. Where that
   choice is the whole of a line, or of an element's braces, it is told the block to
   write, with the program's own condition: `{#if open}..{:else}..{/if}`.
   - A `match` is told the case its first arm asks for, `{#match seen}{:New}..{/match}`.
     `{#match}` takes neither a text, a number nor a `Bool` apart, so one over those is
     told `{#if n == 1}` or `{#if !(open & more)}`, with each case of an arm that has
     two, `{#if n == 1 | n == 2}`. One whose first arm takes every value is told to go.
   - A `for` and a `.map(..)` over a list are told what ADR-0463's table says of a
     list, and one over an `Option` `{#match some}{:Some(value)}..{/match}`.
   - In a `let`, a prop, an attribute, a handler or a function no block can stand, so
     none is named: it is told what that place holds, and to write a view.
3. **A line of a view that is no markup is shown nowhere, and is refused** (PW5056),
   and told how that value is shown, by its type. A text, a number and a `Bool` go in an
   element: `<p>Hello</p>` for `"Hello"`, `<p>{1 + 2}</p>` for `1 + 2`. A list is told
   `{#each}`, an `Option` `{#match}`, a call that gives nothing a handler, and a record a
   field of it: an element would be refused round each.
   - A name that nothing declares is a word: `<p>Hello</p>`, or a value to declare.
   - Several on one line of the source are one text, each as an element writes it:
     `<p>Hello, {name}</p>` for `"Hello", {name}` and for `Hello, {name}`. Where one
     of them has no text form, as in `names, 3`, it is told how that one is shown.
   - `div { .. }`, as other languages write an element, is told `<div>..</div>`, once,
     whatever its block holds, and `br { }` is told `<br>`.
   - A `let`, a `signal`, what a view provides and a `todo` are lines that are right.
   - A call with a block, `task.spawn(work) { .. }`, is a page's or a component's own to
     make. In a view it is told so.
4. **`return <p>Hi</p>` is such a line**, and is told what the table says of it. It was
   told where the view was used, or as a page with no title: neither is where it is
   written. What told it there is taken out, and a page that returns its markup is not
   told also that it has no title.
5. **A clause is no line.** The compiler reads `placement edge` and a page's `route "/x"`
   after a line of the body as it does before the first, so neither is told. One that the
   declaration does not read, `cache private` in a view, was told so at the head alone
   (PW5105, ADR-0216), and is told so wherever it is written now, in a resource and an
   effect too. A hook, `on_mount`, was told nowhere, and read by nothing: it is told the
   `unsafe.lifecycle` statement it belongs to. `view { .. }`, which a page and a
   component have, shows its lines in a view too.
6. **One mistake is told once.** A value that holds markup is not told too that it has
   no text form or no `map`, a word on a line of its own that it is not declared, a prop
   that it is computed, or a signal that it is read once, since what is written in its
   place reads it as often as it changes. Nor is a name that a `let` gives markup told
   where it is used, or a row given to `.map(..)` that it has no type: `{#each}` gives it
   one. A line that has a mistake of its own, `name.nothing`, is told of that, and not
   of this. A view that is told here is not told where it is used that it cannot be
   composed; one that is right here still is.
7. **Markup in a page's own block is as it was.** `page Home() { route "/" <title>..`
   with no `view { }` is sent as it stands. A text or a `{value}` beside it, or beside a
   `view { .. }`, was sent nowhere, and is told point 3.

## Why not

- **Give it the meaning it looks to have.** `{if open { <p>a</p> } else { .. }}` could
  render as `{#if open}` does. Then each choice of markup has two spellings, and a
  reader has to know that they are the same. An `if` chooses a value, as it does in
  every function, and a block chooses markup.
- **Refuse it in the build alone**, as a page's was. A view is checked where it is
  written, by a person who may not have a page that uses it yet.
- **A warning.** Nothing that anyone means is sent this way.

## Limits

- **Text written with no element round it is told as the code it reads as.** One word
  is told right, and so is `Hello {name}`. `Hello world` is told that `Hello` is a
  policy nobody knows (PW0005), and `Hello, {name}!` to put a `;` between.
- **`{open && <p>a</p>}` and `{open ? <p>a</p> : <p>b</p>}`** do not reach this rule:
  the parser refuses them, and ADR-0463 tells each its block.
- **`<p>a</p> + 1` is PW5047**, as before, and says that the value goes in the markup.
- **What no rule checks is not told here either**: a module's own `let row = <p>a</p>`,
  and a function written in a page's `view { .. }`. Any other mistake in one is silent
  too.
- **Three of a page's clauses are read at its head alone**: `not_found_on`,
  `redirect_on` and `fragment`, written after a `signal`, are neither read nor told, as
  before this. A page that means to answer 404 answers 200. ADR-0473 ends this limit:
  they are read on every line of the page's block.
- **Nor is a clause read that is first in the braces where another stands before the
  brace**, as before this: with `cache private` above the `{`, two pages may both write
  `route "/d"` in it, and `cache banana` is told nothing. ADR-0473 ends this one too: all
  of a declaration's clauses are one list.
- **`return if open { <p>a</p> } ..` is told two things**, since it is two mistakes: the
  `return` goes, and the `if` is a block.
- **A function cannot return markup**, and there is no type for it. A view is what
  holds markup that is used twice.
- **The help is not a repair**: it names the block, and the markup is the reader's to
  move.

## Acceptance

- `compiler/pw-core/tests/markup_place.rs`: each form above, what it is told, once,
  and at which words; the blocks it names, right and built; and what is told nothing.
- `compiler/pw-core/tests/habits.rs`: `return <p>`, and a list of markup written with
  `.map(..)` and with `for`.
- `scripts/markup_place_mutations.py`: each planted bug must fail one of the two.
- The repository's 727 programs are told and sent what they were.

`just e14-markup-place` records them.
