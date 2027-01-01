# ADR-0463: a habit is told what it is written as

Status: proposed. Date: 2026-12-27.
Milestone: E14. Adds to ADR-0009's diagnostics; amends none.

## Context

Someone who writes React or Svelte writes `const x = 1`, `fetch(..)`,
`onClick={..}` and `{open && <p>}` first. Pleris refuses each, and should. What
the refusal said to do next was often of no use, and sometimes wrong:

- `const x = 1` in a function was told "write `;` between them", since `const`
  read as one value and `x` as the next;
- `{open && <p>Hi</p>}` was told that Pleris writes `&`, which does not compile
  before markup either;
- `fetch(..)` was told to declare `fetch` or import the module that does, and no
  module does;
- `===`, a template literal and `count++` were told nothing.

pleris.dev lets a reader change a program and answers in the compiler's words
(ADR-0452), so these are the first words of the language that many will read.

## Decision

1. **One table says what each habit is written as**:
   `compiler/pw-syntax/src/habits.rs`. A row is where the habit is written (a
   word, a shape, a name, a type, a member, an event, a value, a mark in a tag),
   its spellings, and one sentence that says what to write. An event is one row,
   however it is spelled: `onClick`, `on:click`, `@click`, `(click)`, `{onclick}`.
2. **It changes a refusal's help, and nothing else.** Which programs are refused,
   each code, each message and each place stay the parser's and the checks'. One
   habit asked the grammar for more: `a === b` was refused at its last `=`, and what
   followed was read as another statement, with a refusal of its own. It is read as
   the right side now.
   No check calls on the table but ADR-0472's, which says what a list and a `return`
   of markup are written as in its words: it is read once the checks have answered, from
   each refusal's reason, its message and its place. So **it depends on the words
   of some messages**: which `+` is refused, which member a type lacks, and the
   four in which the build refuses a member function read through its value
   (PW6601). A message reworded no longer matches, and its habit is told what it
   was before. The compiler does not notice; the tests do, since each is proved
   there.
3. **A habit's help takes the place of the one there was**, which was written for
   someone who knew the language and mistyped it. Two would leave the reader to
   choose. But what a test's own rules tell (PW71, ADR-0465) keeps its help, which
   says how a test is written.
4. **A name the program declares is never a habit.** A program may have a
   function `fetch`, a type `string` or a module `axios`, and is then told to
   import it, as before. The checks ask the whole program. **The parser asks the
   current file alone**, which is all it reads: `await fetch(1)`, which it
   refuses, is answered as JavaScript's `fetch` where another file declares one
   and this one does not import it. What `import { useState } from "react"` names
   is not the program's.
5. **A row is proved, or it is not there.** For each spelling,
   `compiler/pw-core/tests/habits.rs` holds a program with the habit, which must
   print the help, and programs written as the help says, which must check clean,
   their handlers and pages compiled. Each piece of code the help shows must be
   in those programs, word for word. They show what the help says, and need not be
   the first program made over. That something compiles does not say it does the
   same, and no test says so: a row's writer has to.
6. **A line is answered once**, and a comment or an import once in all. One
   template literal is three errors, and the first says what to write.
7. **A wrong hint is worse than none.** What is a habit in one program is a typo,
   a noun or a page's text in another. So each is read only where it is written as
   JavaScript writes it: `document.querySelector` and not a record's
   `document.title`, `names[0]` and not `prices[name]`, `open ? 1 : 2` and not
   `half(a)? let m: Int = 2`, `"Hello " + count` and not `count + name`. A word is
   one where it begins its statement, the file names nothing by it, and its line
   goes on as code does, with a `=`, a `{` or a call: "new things, export them" is
   text let out of its page by a `}` too many. What cannot be told apart, or has
   no example that is true of each case, keeps the help it had.
   `compiler/pw-core/tests/habits_before.txt` holds what the compiler before this
   record said of such programs, and they are told that still.
   A hint is as exact as its page: `e.target.value` is told `e.value` for an event
   that has one, and not for a key's, whose value is `e.key`; and `new X(..)` is
   told how a record is written where the file declares `X`, and not for
   `new Date()`.
8. **What it costs does not grow with the errors.** The file's names, its brackets
   and its lines are read once, not once for each error. A first form read them
   for each, and 400 lines that began with `const` took nine seconds.
9. **The commonest habits, and not every one.** Each row has to be proved, read
   and kept true. A first form of this had twice the code, for `unshift`, `??`,
   `Math.floor`, `{@html}` and their like, and three of its hints were wrong.

## Limits

- **What compiles is not answered**, since nothing refuses it. `className`, `key=`,
  `v-if` and `v-model` were attributes like any other until ADR-0471, which refuses
  them and gives each a row here.
- **A type another file declares is not known to the parser.** `new Dog(..)` is told
  how a record is written only where this file declares `Dog`.
- **What has no row is told what it was**: `Date`, `JSON`, `parseInt`,
  `setTimeout` and `{#await}`, for which nothing true fits in one sentence, and
  the rarer habits of point 9.
- **Some are told what they were where the example is not true of them**: text
  joined in an attribute or a prop, where a string holds no signal's value
  (PW6601, PW5020); text joined to a `Float` or a list, which have no text form;
  a list as an attribute.
- **A member function called through its value** is told to be called by its name,
  with the value in the brackets, and shown one of `List`'s, one of `String`'s and
  one of the program's own: not the reader's, which the refusal names where it is
  read, `who.length`, and not where it is called, `who.trim()`. Only the build
  refuses these, so a program is told so once nothing else is wrong with it.
- **Inside a string's hole and a block's marker**, only punctuation is read as a
  habit. Each is parsed alone, so what the file declares is not known there.
- **A comment's line that lost its `//`, inside a body**, is prose read as code: a
  name in backticks there is told of strings. Between declarations it is not.
- **`{names.map(..)}` outside every element**, at the top of a view, was told what a
  signal read there is told (PW5301). Since ADR-0472 it is told to write `{#each}`,
  there and in an element.

## Why not

- **Accept them.** `const` as `let`, or `===` as `==`. A second spelling of one
  thing is what a reader then has to learn, and `fetch` has no equivalent to
  accept.
- **Give each its own code.** The rule broken is the same rule: a name that
  nothing declares is PW0021, whichever name it is.
- **Let each check say it.** The words for one habit would be in as many places
  as refuse it: `fetch` is refused by the parser after `await`, and by the names
  check without it.
- **An automatic repair.** The help is an example with its own names, not the
  reader's. A replacement would have to be right for their program.

## Acceptance

- `compiler/pw-core/tests/habits.rs`: every row, both ways; a name the program
  declares, in this file or another; what is no habit, told what the compiler
  before this record said, help and all; a file cut at each character is still
  read, and checked at some.
- `docs/guide/errors.md` shows one such refusal, which the guide's test compares
  with what `pw check` prints, and a table of the commonest: the test above holds
  each row to that habit's help.
- `scripts/habits_mutations.py`.

`just e14-habits` records them.
