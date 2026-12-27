# ADR-0464: a `<style>` is CSS, as it is written

Status: accepted under the owner's delegation of 2026-10-02. Date: 2026-12-27.
Milestone: E14 (charter §7.8, §8.1). Amends ADR-0094, which refused a value in a
`<style>` and could not let a stylesheet in either.

## Context

No page could hold a stylesheet. A brace in any markup text opens a hole, so

    <style>p { color: red }</style>

was refused with "expected `}` to close an interpolation, found `:`", which says
nothing about CSS. ADR-0094 knew it ("a static stylesheet cannot be written in
one either"). Two more faults were behind it, each unseen because of it:

- the text of a `<style>` was sent escaped as any text is, and HTML reads no
  escape there: `ul > li` was sent as `ul &gt; li`, which is no selector;
- `@import "https://..."` in one was checked by nobody, though the page's policy
  refuses what it loads (ADR-0333).

## Decision

1. **A `<style>`'s text is one text, up to the first `</style`**, in any case, as
   HTML reads it. No hole opens in it, so no value of the program can be in a
   stylesheet: not by a rule that looks for one, but because nothing in it is
   read as the program's. `<style-guide>` is an element of its own, and `<Style>`
   a view. **An element's name holds its hyphens**, as HTML's does: it ended at the
   first, so `<pay-button>` was sent as `<pay button>`, and `<style-guide>{id}` would
   have been a stylesheet with a value in it. **And a name's parts touch**, an
   element's and an attribute's: a space ends it, as in HTML. `<script .x>` and
   `<button x- onclick={id}>` were read as names no rule asks about, and sent as code.
2. **A page is sent it byte for byte.** So the hash the page's policy allows it
   by is of the CSS as written, one hash wherever it is shown, in a loop's rows
   among them. A production build names the files a page's markup links at one
   version, and names none in a `<style>`, a comment's `href="/app.css"` among
   them. `pw fmt` leaves it as it is.
3. **What was written for a value is refused, and not sent as text** (PW5023).
   `{css}` and `{theme.color}` used to be refused for the value; sent as text, a
   browser would drop them and say nothing. The compiler reads the text as CSS to
   tell them apart (`pw_syntax::stylesheet`). A pair of braces is no CSS where
   nothing it can belong to stands before it, or where it holds something and
   neither a declaration, a rule nor an at-rule. `--x: {}` is CSS, and so is a
   nested rule.
4. **In a CSS string any text is CSS**, `"{x}"` among it, so it is refused there
   only where the braces read a name the page binds, or its module declares or
   imports: `"{id}"`, and `"{f(id)}"`. An expression that holds a text, `"{f("a")}"`,
   is two strings to CSS, so what follows a `{` that a string leaves open is read too.
   `"\{id}"` is that text, which CSS reads the same, and the refusal says so.
5. **A stylesheet that does not end is said once**, where it is wrong (PW0006): a
   `<style>` with no end, or one misspelt, `</stlye>`; markup in it, but for a type
   where CSS writes one, `@function --half(--x <length>)`; a brace that closes nothing
   or is not closed; and a `</style` in a string, a comment or an address, which ends
   the element whatever CSS makes of it.
6. **What it loads is this origin's** (PW5052): each `url(..)`, `@import` and
   `image-set(..)`, its escapes read as a browser reads them.
7. **An attribute that nothing here reads is told** (PW5023): `lang="scss"` and its
   like, a `type` other than CSS's, `scoped`, `src` and `href`. Each is what another
   framework's `<style>` takes, or HTML's once did, and a browser says nothing of it.
8. **Where HTML reads a `<style>` as markup** (inside an `<svg>`, a `<math>` or a
   `<select>`), one that holds a `<`, or a `&` that begins a character reference,
   is refused (PW6601): it would not be read as it is written.
9. **An attribute's value may be in either quotes**, as in HTML, and means the
   same. `title='two words'` ended at its space and was sent as `title="'two"
   words`. And each rule took the quotes off for itself, some the double ones
   alone: `<a href='/nowhere'>` was no link to the check of dead links, and
   `<set attributeName='href' to={id}>` gave a link an address a reader chose,
   which PW5024 refuses. One function takes them off now, for every rule. A value
   that opens a quote and does not close it on its line is refused (PW0006): HTML
   lets it go on over lines, where a forgotten quote takes the rest of the page.

What a value may choose is unchanged: an element's class, or its `style`, which is
escaped as a style.

## Why not

- **Keep refusing it.** A page would be styled from a file alone, and `<style>` is
  the first thing anyone writes.
- **Escape the braces** (`{{`, `\{`), or a raw block. The CSS would be no CSS, and
  one copied from anywhere would have to be edited.
- **Let a value in, and escape it.** There is no escaping of a value for every
  place in a stylesheet, and one a value writes into can read out what the page
  shows (ADR-0094).
- **Refuse every `{name}`, in a string too.** `content: "{name}"` is a string a
  page may want, and where the program has no such name nothing else was meant.
- **A `scoped` of our own, or a Sass.** Each is a decision of its own. CSS nests its
  rules now, and has variables.
- **Say it as a warning.** The page would build and look wrong.
- **A CSS parser from outside.** What is needed is where braces, strings and
  addresses begin and end, which is 530 lines, and no property is checked.

## Limits

- **A `<style>` is its page's, whoever writes it.** A view's rules apply to every
  element of the page, and nothing renames its classes. A view shown twice sends
  its stylesheet twice.
- **A custom property's value may be any braces, and what holds neither a
  declaration nor a rule is refused**: `--x: {word}`, `--gap: {1px}`,
  `--list: {1, 2, 3}` and `--x: a {b}` are CSS. Nothing tells the first from a
  value, and the rest are refused with it, as a `<` in one's braces is. No property
  of CSS's own reads one.
- **A string is told of a name it has by chance**: `content: "{the id of it}"`, on a
  page that binds `id`. `\{` says that it is text. In a `data:` address only
  `{name}` and `{a.b}` are, since a drawing there has braces of its own.
- **An expression that begins with a text is not told of in a string**:
  `content: "{"a" ++ id}"` is a string that ends at its brace.
- **`<STYLE>` is no `<style>`**: a name that begins with a capital is a view's
  (ADR-0072), and what it holds is read as any view's.
- **A `data:` image is refused in a `<style>`**, and allowed in a stylesheet file
  the build ships (ADR-0416), since the policy reads those files alone. ADR-0466
  says why it stays so.
- **The braces of a `<script>` still open holes**, so one written with any is
  told of its braces, and not that a template writes no code.
- **A production build gives a file's address its version**, `/logo.svg?b=...`, in
  the markup and not in CSS. A selector that reads the whole of one,
  `img[src="/logo.svg"]`, holds in development alone; `[src^="/logo.svg"]` holds in
  both.
- **No property, selector or at-rule is checked.** A misspelt one is a browser's
  to drop, as it is anywhere.
- **`docs/KNOWN_LIMITATIONS.md` still says that a stylesheet's braces open
  holes**, and is another change's to edit now.

## Acceptance

- `compiler/pw-syntax/tests/stylesheets.rs`: CSS that holds no value, and what
  holds one; what a stylesheet loads, and what it ends inside of; every text cut
  anywhere; ten thousand made of what is most likely to break it, in none of which
  the text is anything but one text; and the formatter.
- `compiler/pw-core/tests/stylesheets.rs`: what the renderer sends, read as the
  host reads it to hash it, is the CSS as it is written; each refusal, and that
  what it offers is accepted; the origins; and where HTML reads markup.
- `spikes/own-renderer/server/src/csp.rs`: the hash is of exactly that text; and
  in `main.rs`, a production build delivers it unchanged.
- Corpus C38: R-128 and A-065, and `code_in_markup`'s first generality cases.
- `e2e/styled.spec.mjs` over `examples/demo/styled.pw`, in three engines: a
  page's own stylesheet applies under its policy, in a loop's rows, and where a
  press shows it.
- `scripts/stylesheets_mutations.py`, and two of `page_policy_mutations.py`.

`just e14-stylesheets` records them.
