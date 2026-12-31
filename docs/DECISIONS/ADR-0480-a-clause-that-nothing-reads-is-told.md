# ADR-0480: a clause that nothing reads is told, and a page's `privacy` is kept

Date: 2026-12-28. Status: accepted. Follows ADR-0473, and ends two of its limits: a
clause in a page's `view { .. }`, and `privacy` on a page. Amends ADR-0216 (where
PW5105 is told). Milestone: E14 (charter §7.8).

## Context

ADR-0473 has every clause of a declaration read, on any line of the declaration's own
block. Three kinds of line were left that say something and do nothing, and nobody was
told:

| Written | What became of it |
|---|---|
| `route "/x"` in a page's `view { .. }` | checked clean, and the page had no route |
| `cache private` in an `if`, or in a resource's `acquire { .. }` | checked clean |
| `placement browser` in a component's `resource map { .. }` | checked clean |
| `scope component` and then `scope page` in one `resource` | checked clean, and the first was read |
| `scope page` in a component's `resource` or `observe` | checked clean, though a page outlives its components |
| `privacy Public` on a page that shows a session's cart | checked clean |
| `privacy Nonsense` on a page | checked clean |

The last two are the worst. `privacy` reads as a promise, an author who writes
`privacy Public` thinks that the compiler holds the page to it, and no rule read it.

## Decision

1. **A clause is told where its block reads none** (PW5105), at its line, with where it
   belongs: on a line of the declaration's own, outside the `view`, where this
   declaration takes it, and otherwise the declaration that does. `requires`,
   `not_found_on` and `redirect_on`, which other rules place at a declaration's own line,
   are placed in a block by this one. One written another way, `placement: browser`, is
   told of its place first (ADR-0473 has its form). In the code of a function, a query or
   a command such a line is told as the code that it is there (PW0021), as ADR-0473 has it.
   **Nothing else is told of it, or because of it.** The program is checked again with
   the clause left blank, and the block beside it, and of what was told before, what is
   told then is what is told. `invalidates Cart("a")` in a page's `view` had made the page
   hold a session's cart, by each rule that reads what a body calls. An error that was told
   once, where it stood first, in such a clause, is told where it stands next.
   The rule for markup had a list of its own of the clauses in a view, so as not to
   tell one as a line shown nowhere, and has none now: a line with an error of its own is
   told that alone.
2. **One table says which block reads which** (`policy::read_in`): a component's
   `resource` reads `scope`, `acquire` and `release`; an `observe` and a `subscribe`,
   `scope`; a `subtree`, `intrinsic_height`; an `animate`, `respects`; an
   `unsafe.lifecycle`, its two hooks. Any other block reads none. A rule that reads a
   clause in a statement's block has its word there. **And each is written once there**
   (PW0028), as in a declaration (ADR-0098).
3. **`scope page` is the route's scope**, by the name an author has for it, so a
   subscription in a component that declares it outlives its owner (PW2004), as
   `scope session` does. A component's `resource` is held to the same: its scope was read
   by nothing. The help names the scope of what creates it: `scope component` in a
   component, and `scope page` in a page or its layout.
4. **A page shows nothing that is more private than its `privacy` says** (PW5057). What it
   holds is what the shared-cache rule already works out (PW5001): its own keyword,
   `session page`, what it reads, what the views it uses show (ADR-0474), its parameters,
   and its layout. Each has a kind, `Session`, `User` or `Organization`, and each must be
   the one that `privacy` names. The refusal says what is held and what it comes from, and
   what to write, or whose nothing may be held. It does not say to leave out the one thing
   it names: another may bring the same.
5. **A page may leave `privacy` out**, and most do. The compiler knows the answer. The
   clause is for an author who wants to be told when a page stops being what it was.
   Where a page holds two kinds, no one word says both, and the help is to leave it out.
6. **Its value is one of four words** (PW0335): `Public`, `Session`, `User` and
   `Organization`. A secret is no page's to show, whatever it says (PW5003). What a device
   keeps, `storage device`, is never sent to the server (ADR-0366), so no page that is
   sent holds it, and `Device` would promise nothing.

## Why not

- **Read `route` in a `view` too.** Then a page's address is found by reading its markup,
  and a view's own lines would be either.
- **Refuse `privacy` on a page.** It is the one clause that states what an author means a
  page to be, and the compiler has the answer to hold it to.
- **Let `privacy Session` allow a user's data, as the wider of two.** Neither is wider: a
  session may have no user, and a user has several sessions.

## Limits

- **A replicated value's `privacy User(consumer)` is judged by nothing**, as before
  (`docs/KNOWN_LIMITATIONS.md`).
- **A page that says more than it holds is told nothing**: `privacy User` on a page that
  anybody may be shown. It keeps its promise.
- **A labelled line that is no clause's**, `title: "x"`, is still told nothing (ADR-0473).
  Nor is one that is, `route: "/x"`, in an `if`, a function or a test: there a label may be
  a name's. Nor is `key => id` or `acquire => 1` there, which is a function.
- **`intrinsic_height`, `respects`, `on_mount` and `on_unmount`** are taken in the block
  that is theirs, and nothing acts on them yet (`docs/KNOWN_LIMITATIONS.md`).
- **A `resource` or a `subscription` declared on its own** may say `scope page`, and nothing
  holds that to who creates it. `scope session` and `scope application` are refused there
  (PW2004), as before.
- **A page declared for anyone, that says `privacy Public` and is shown in a user's layout, is
  told twice** (PW5046, PW5057). Another layout answers both, and either of the other two
  changes leaves the other told.
- **What is told only once the clause is gone** is told then, and not beside it. A module's
  `signal s: String = nope` with a `cache private` below it is told of the `cache` first, and
  that it has a value of its own (PW5306) when that is removed.
- **`privacy Session` beside `cache shared`** is told by the shared-cache rule where the page
  holds a session's data, and by nothing where it holds none.
- **A module's `let`** is not walked, for clauses or for names, and carries no label:
  `let me: String = Cart()`, read by `title={me}` in a page that says `privacy Public`, is told
  nothing, by this rule or the shared-cache rule. Such a page is built with a
  place for the attribute, and nothing to fill it.
- **A query whose first line is its own function `release`, `acquire` or `draw`**, with a
  block after it, on that line or the next, is told of a clause: the two are how one is
  written.

## Acceptance

- `compiler/pw-core/tests/clauses_read_by_nothing.rs`: a clause on each line of a `view`,
  in an `if`, in a clause's block and in a statement's; one of another declaration's, and
  one written twice; each statement that reads one, as the corpus writes it; a page's
  `privacy` against its keyword, what it reads, its views, its layout and its parameters.
- `scripts/clauses_read_by_nothing_mutations.py`: each planted bug must fail it.
- `docs/evidence/E14/clauses-read-by-nothing.txt`, by `just
  e14-clauses-read-by-nothing`.
