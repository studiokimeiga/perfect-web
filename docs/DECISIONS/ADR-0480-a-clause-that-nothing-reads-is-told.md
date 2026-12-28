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
| `release(h) { () }` in a function | checked clean, and nothing was released |
| `placement browser` in a component's `resource map { .. }` | checked clean |
| `scope page` in a component's `resource` or `observe` | checked clean, though a page outlives its components |
| `privacy Public` on a page that shows a session's cart | checked clean |
| `privacy Nonsense` on a page | checked clean |

The last two are the worst. `privacy` reads as a promise, an author who writes
`privacy Public` thinks that the compiler holds the page to it, and no rule read it.

## Decision

1. **A clause is told where its block reads none** (PW5105), at its line, with where it
   belongs: on a line of the declaration's own, outside the `view`, where this
   declaration takes it, and otherwise the declaration that does. Its value is not judged
   beside that, nor the names in it.
2. **One table says which block reads which** (`policy::read_in`): a component's
   `resource` reads `scope`, `acquire` and `release`; an `observe` and a `subscribe`,
   `scope`; a `subtree`, `intrinsic_height`; an `animate`, `respects`; an
   `unsafe.lifecycle`, its two hooks. Any other block reads none. A rule that reads a
   clause in a statement's block has its word there.
3. **`scope page` is the route's scope**, by the name an author has for it, so a
   subscription in a component that declares it outlives its owner (PW2004), as
   `scope session` does. A component's `resource` is held to the same: its scope was read
   by nothing. The help says what to write, `scope component`.
4. **A page shows nothing that is more private than its `privacy` says** (PW5057). What it
   holds is what the shared-cache rule already works out (PW5001): what it reads, what the
   views it uses show (ADR-0474), its parameters, and its layout. Each has a kind,
   `Session`, `User`, `Organization` or `Device`, and each must be the one that `privacy`
   names. The refusal says what is held and what it comes from, and what to write.
5. **A page may leave `privacy` out**, and most do. The compiler knows the answer. The
   clause is for an author who wants to be told when a page stops being what it was.
   Where a page holds two kinds, no one word says both, and the help is to leave it out.
6. **Its value is one of five words** (PW0335): `Public`, `Session`, `User`,
   `Organization` and `Device`. A secret is no page's to show, whatever it says (PW5003).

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

## Acceptance

- `compiler/pw-core/tests/clauses_read_by_nothing.rs`: a clause on each line of a `view`,
  in an `if`, in a clause's block and in a statement's; each statement that reads one, as
  the corpus writes it; a page's `privacy` against what it reads, its views, its layout
  and its parameters.
- `scripts/clauses_read_by_nothing_mutations.py`: each planted bug must fail it.
- `docs/evidence/E14/clauses-read-by-nothing.txt`, by `just
  e14-clauses-read-by-nothing`.
