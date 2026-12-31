# The Pleris guide

Pleris is a language for web apps, with a compiler that refuses whole
classes of bugs before they ship. This guide is for a developer who knows
TypeScript and React, Next.js or Svelte, and for an AI agent given these
pages to write a Pleris app.

Read it in this order:

1. [Learn Pleris](learn.md): one small app, a step at a time. Each step adds
   one idea, and nearly all then break it, to see what the compiler says.
2. [Why Pleris](why.md): what the compiler refuses that other frameworks
   let through, and what Pleris does not do yet. [Questions](questions.md)
   answers what people ask before they try it.
3. A tour of the language, in three parts:
   - [the language](tour.md): modules, types, records, sum types,
     functions, effects, results, money and tests;
   - [data on the server](tour-server.md): host bindings, tables, sources,
     queries and live updates, commands, predicates, privacy and time;
   - [pages](tour-pages.md): routes and query parameters, markup, signals
     and handlers, forms, layouts and navigation.
4. [Errors and diagnostics](errors.md): reading what the compiler says,
   and the first mistakes a TypeScript developer makes.
5. [Tutorial: a guestbook](tutorial.md): one small app with sign-in, built
   end to end and run on the development server.
6. [The diagnostic codes](diagnostics.md): every code, its rule and its
   ADR.

A word you do not know, in these pages or in the ADRs (*track*, *evidence*,
*set read*, *the seam*)? [The glossary](../GLOSSARY.md) maps the project's
terms to standard ones and says where each is defined.

## Every example compiles

Each Pleris example in this guide is a whole program, and a test,
`compiler/pw-cli/tests/guide.rs`, runs every one through the real compiler
with the standard packages:

- an example meant to compile must check with no diagnostic, be formatted
  as `pw fmt` writes it, and build with `pw build`;
- an example meant to fail must fail with exactly the codes it names, and
  where the page shows the compiler's output, the compiler must print
  exactly that;
- a mistake in the lessons is written as an edit (a `diff`) to the program
  before it. The edit must fit that program in one place, and the program it
  makes must fail with exactly the codes it names and print exactly the
  output under it;
- an example that shows a gap in the checks (`pw check` passes a program
  `pw build` refuses, or one the page says it should refuse) must still be
  one: when the compiler closes the gap, the test fails and the page is
  updated;
- the tutorial's code, reassembled from its page, must be byte for byte
  the app in `examples/guestbook/`, and the lessons' last program the app in
  `examples/notes/`. A browser test drives each in Chromium, Firefox and
  WebKit;
- the list of codes is generated from the compiler's registry.

So `just ci` fails when the language changes under an example. The design
is ADR-0343, "a guide whose examples compile"
(`docs/DECISIONS/ADR-0343-a-guide-whose-examples-compile.md`). The lessons'
is ADR-0452 (`docs/DECISIONS/ADR-0452-pleris-dev-teaches-with-the-compiler.md`).

## What the guide does not cover yet

Streamed regions (`<stream>`), materializations, uploads, payments,
resources and tasks, the frame phases of layout code, and WIT components
are in the ADRs and the reference apps (`examples/feed`, `examples/store`,
`examples/kiokun-site`), not here yet.

`pw new` writes an app to start from, and `pw lsp` is a language server for
an editor ([Editors](../EDITORS.md), ADR-0459). It completes nothing yet.
