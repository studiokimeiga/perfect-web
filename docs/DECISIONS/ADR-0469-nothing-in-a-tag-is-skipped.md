# ADR-0469: Nothing in a tag is skipped

Date: 2026-12-27. Status: accepted. Amends ADR-0167 (point 3).

## Context

The parser passed over what stood in a tag and was no attribute, and said nothing.
So each of these checked clean, and was sent as something else:

| Written | Sent |
|---|---|
| `<button @click="go()">` | `<button click="go()">`, which does nothing |
| `<button (click)="go()">` | `<button click>` |
| `<img {src}>` | `<img src>` |
| `<b {...props}>` | `<b props>` |
| `<b title='it's mine'>` | `<b title="it" s mine>` |
| `<a href=="/nowhere">` | `<a href>`, no link to the check of dead links |
| `<b data-1="a">` | `<b data>`, its value lost |
| `<b title=>x</b>` | `<b title>` |

A closing tag was not compared with what was open. `<b><i>x</b></i>` closed each
with the other's, and a misspelt `</dvi>` closed the `<div>`. And a `"` in a
paragraph began a string that ran to the next one, over any tags and values between.

The first four rows are how Vue, Angular and Svelte write it: what someone who comes
from one of them types first. The language's promise is that such a mistake is
found before anyone meets it.

## Decision

1. **What is in a tag and is no attribute is refused** (PW0001), where it stands,
   with how it is written here: `{src}` is told `src={src}`, `@click` is told
   `on:press={() => ..}`, and `*ngIf` is told `{#if open} .. {/if}`. Those that are
   another framework's are rows of ADR-0463's table.
2. **It is said once.** The rest of the tag is not read, up to its `>`, past what
   is in quotes or braces. What follows the tag is read as it is. Where a value
   went wrong, `on:press={a ++ 1}`, the rest is its rest, and nothing more is said.
   What is in a `{ }` between tags is told once in the same way, and one whose `}`
   was left out ends at the tag that closes what is around it, and is told so.
3. **A name that touches a value's closing quote is refused too.** HTML calls it an
   error and reads an attribute; it is where `'it's mine'` first goes wrong.
4. **An attribute's name is read whole**: letters, digits, `-`, `_`, `:`, `.` and
   `|`. `data-1`, `data--x` and `data-x.y` are names, as in HTML.
5. **A tag ends at its `>`**, whatever stands after it. `<b>= 3</b>` was refused,
   since `>=` is one mark in code. One with no `>` ends where the next tag begins,
   and is refused once (PW0006): `<b <i>x</i>` took `i` for an attribute.
6. **A closing tag closes the element it names**, in either case, and what is left
   open inside it is told where it begins: "`<b>` is not closed" (PW0006). One that
   names nothing open is a slip, `<b>x</bb>`, and closes the innermost; or, where
   the innermost has its own end after it, one too many, and closes nothing.
   Either is told once. A closing tag holds its name alone.
7. **An element that nothing closes ends with the block it is in**: at a `}` that
   begins its line, to the left of the markup. The rest of the file is then read as
   it is, where it had all been text. **Markup that is right is never ended so**: at
   such a `}` the markup is read once more, by the same grammar, with the `}` as
   text, and where that finds no mistake it is what the `}` is. Of markup that is
   wrong, the closing tags after the `}` say whether one names what is open.
8. **A value is all of one kind, and is there.** `title=` with none, `title={}`,
   `title={#if a}` and `title="a"b` are refused. **So is an unquoted value with
   `/>` after it**, `<a href=/p/1/>`: HTML gives the `/` to the value, and
   ADR-0167 gave it to the tag's end. It is told to be written in quotes.
   **And so is one that holds a quote, or a `}`, that nothing in it opens**:
   `id=cart"` was sent with its quote. HTML has a value in no quotes hold none.
9. **A quote in text is text.** `the 5" pipe and the 6" one` holds no string, and
   a `{count}` between two quotes is a value.
10. **A `<` in text is text, where HTML begins no tag with it**: `a < b` and `<3`
    are shown as they are written. Before a letter or a `/` it begins one. `<>` is
    told that a view needs nothing around its elements, and `<!doctype html>` that
    a page's is written for it.
11. **What is read again costs no more than itself.** A tag's end, a comment and a
    quote are each read again as what they are in markup, and the file after them
    was too, each time. It is read again now up to the first place where a token
    begins that was there. The first form of this record's change made a list of
    1,600 rows take 36 seconds to check; it takes one, as it did before. Which
    mistake a closing tag is depends on the tags after it, and where each of those
    ends is looked for once.

## Why not

- **Take `{src}` for `src={src}`**, as Svelte does. It would be a second way to
  write one thing, and a prop's name would have to be its value's.
- **Close what is left open, as a browser does.** `<p><b>x</p>` shows a page, and
  shows it wrong from there on: the `<b>` goes on into what follows.
- **A warning.** Nothing that is sent as something else than it says is right.

Of the 727 `.pw` files in this repository, one is told something else, and is sent
nothing else: `examples/history/C8/R-019-invalid-HTML-nesting.pw` is refused where
its `<div>` begins, and not at the file's end.

## Limits

- **HTML has names that are refused here**: one with a letter that is not ASCII;
  one that begins with a digit, a `-` or a `.`; a `_` with no letter after it; and
  one whose last `-` or `|` touches the tag's `>`.
- **A value whose last character is a `\` is refused where another quote follows
  on its line**, `<a title="C:\" lang="en">`, though HTML has it: a `\"` does not
  end a value here.
- A mistake that is itself a tag is told as the tag it is: `<b>x<b>`, meant to end
  with `</b>`, is an element that is not closed, and `<h1Notes</h1>` is two
  mistakes. So is a string in a `{ }` that nothing ends, `{"a</p>`.
- **What follows a mistake in a `{ }`, on its line, is told once the first is
  mended**: it is mostly what the first makes of it, and may be a second.
- **A name that HTML does not have was an attribute like any other**: `className`,
  `clas` and `v-if` checked clean, were sent, and did nothing. ADR-0471 refuses them.
- **A value that stood at the top of a view and is no markup was not refused**, and
  was shown nowhere: `"Hello"` on a line of its own, or the `3` of `<p>x</p>, 3`.
  ADR-0472 refuses it, as PW5047 does an operator after markup (ADR-0243).
- **Point 7 costs one more reading of the markup it is asked of**, and of the file
  after it where that is wrong. In the unoptimized build, one file of 800 right views
  that each hold such a `}` takes three seconds to check, and one of 800 views that
  each leave a `<p>` open, with a `</p>` in a later view, twenty. With no later `</p>`
  it takes one. One with neither takes as long as before.
- Point 7 reads the lines as they are indented. An element left open in a file with
  no indentation still takes the rest of it, and is told where it begins.

## Acceptance

`compiler/pw-syntax/tests/tags.rs`: each spelling above, what is said of it, once,
and that the page after it is read; each name with each way to write its value; and
text that begins with `=` or `>`; each closing tag, what it closes and what is said;
quotes and `<` in text; and a list sixteen times as long, read in less than eighty
times the time. The planted bugs in the tag section of
`scripts/markup_comments_mutations.py` must each fail it.
