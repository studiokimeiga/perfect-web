# ADR-0473: Every clause of a declaration is read

Date: 2026-12-27. Status: accepted. Follows ADR-0472 and ends two of its limits. Uses
ADR-0098's rule for a clause written twice, keeps ADR-0216's (a code body admits no
clause), and amends ADR-0303 (what a page with two layouts is told).

## Context

A declaration's clauses, `route "/x"`, `cache private`, `not_found_on Orders.Missing`,
may stand before its brace or in the braces. The compiler read the first list of them
it found, and the grammar made a list in the braces only before the first other line.
So two things were read by nothing, and nobody was told:

| Written | What became of it |
|---|---|
| `cache private` above the `{`, and `route "/d"` in it, on two pages | both checked clean |
| `cache banana` in the braces, below such a line | clean |
| `placement browser` above the `{` of a resource, `release(h) { .. }` in it | nothing in `release` was checked |
| `not_found_on Orders.Missing` after a page's `signal` | the page answered 200 where it means 404 |
| `redirect_on ..` and `fragment ..` there | no redirect, and no fragment |
| `cache private`, then a `signal`, then `cache shared` | the first counted, and the second was told nothing |

`route`, `placement`, `cache`, `partition` and `layout` after a line were read, because
five readers each put the words together again from the body. `layout Shell` there was
read and refused all the same, with words about a name (PW0021, PW0030).

A clause's word was also one where it was a value's name. `query Q(key: Int) -> Int {
key }` was refused, and `load.nothing`, first in a body, was a clause that nothing read.

## Decision

1. **A clause is read before the brace, first in it, and after any line of it.** All
   are one list, in the order they are written, and one set of rules judges them. The
   five readers are gone.
2. **On which lines depends on what is declared.** A `page`, `view`, `component`,
   `layout`, `materialize`, `resource`, `subscription`, `event`, `source`, `table`,
   `upload`, `predicate`, `replicated`, `paint`, `effect` and a `handler_policy` read
   them on every line of their block. A `query` and a `command` read them before their
   first other line, as before: what follows is code, and a word there is a name, and is
   told so (PW0021). A function reads its own before the brace alone. Both are ADR-0216's.
3. **A clause has its value on its line, or a block of its own.** In a block the same
   word is a value's name where an operator, a `.`, a call's `(`, a `=`, an `as` or a
   separator follows it, and where it stands alone. So a value may be named `key`,
   `load`, `cache`, `scope`, `order` or `window`, and be used first in a block or last.
   `affine` has no value, so alone it is the clause: first in the braces, and on any line
   of a `resource`, which is what is affine. What follows the word says only whether it is
   a clause. Whether the value is right is its rule's to say: `bounded lots` is no count
   (PW0335), and `order "x"` on a page is a table's (PW5105), in each place.
4. **After a line, only a clause that is there to be read is one.** A word that the
   compiler does not know is a name there, as before (PW0021), where at the head it is an
   unknown policy (PW0005). Two on one line with nothing between them are still two
   statements (PW0030). A `;` ends a clause, as it ends a statement: `route "/d"; cache
   private` was right after a line, and at the head was one route.
5. **A clause written twice is told once, at the second** (PW0028), wherever the two
   stand, and whether or not they say the same. This is ADR-0098's rule, which saw only
   the list that was read. An effect may still state several of `impact`, and a table of
   `index`. A page with two layouts was told by two rules (PW0028 and PW0352), and is told
   by the first alone.
6. **A clause in a block of its own is that block's.** The `scope`, `acquire` and
   `release` of a `resource widget { .. }` in a component are the statement's, and the
   names check reads them as it did.
7. **A clause's word that heads none is told.** `route; signal n: Int = 0` was told
   nothing: no list had it, and the names check took it for a clause with no value, which
   it did not judge. In a declaration's own block that check reads none now, since the
   list has them all, and the word is a name of nothing (PW0021). In a view, `order {n}`
   is told as the text it looks like (PW5056).
8. **`release handle`, a block's clause with no block, is told so** (PW0335). It was told
   nothing before the brace and first in it, and nothing read it.
9. **A call of nothing in a clause is told once.** `acquire { nowhere(1) }` was told as
   a name and as a call, at one place.
10. **The formatter lines up a `handler_policy`'s values**, as it does every other
    declaration's, since its lines are clauses now. `examples/accepted/A-014` is written
    so.

## Why not

- **Read the five words, and three more, from the body.** That is what there was: a
  reader for each word, and silence for a word that has none.
- **Refuse a clause after a line.** Pages with `route` after a `signal` are right today.
- **Read a query's clauses after its lines too.** The owner's ruling (ADR-0216) is that
  a code body admits none. It is no silence: `cache private` there is refused.
- **Let the later of two clauses win.** Then what a page does depends on a line that a
  reader of its head does not see.

## Limits

- **A clause in the `view { .. }` of a page, a component or a layout is read by nothing**,
  as before this. That block is not the declaration's own. One that the declaration does
  not take is told there (PW5105). One that it does take, `route "/x"` in a page's or
  `placement edge` in a component's, is told nothing: that silence is left.
- **A clause after a line of a query or a command is told as names**: `freshness
  30.seconds` is told that `freshness` is nothing, and to put a `;` between.
- **`placement edge` in a function's body is told once now, as two names.** One of the
  five readers found it there too, and held the function to the edge beside refusing the
  words. It is held to it when the clause stands where a function's is read. The pre-C8
  text of R-026 is the one program that was told so (`tests/corpus_history.rs`).
- **Some values are judged nowhere, and so not after a line either**: `privacy Nonsense`
  on a page, which no rule reads, and `depends_on 3` or `invalidates_on "x"`. All were
  silent at the head before this. After a line `Nonsense` was told as a name, and is not
  now, since `privacy Public` there was refused with the same words. The rule for a
  value of each is its own to write.
- **A value that begins with `-` is a sum to the grammar**: `freshness -1.seconds` in the
  braces is told that `freshness` is nothing, and above them that it is no duration.
- **`placement browser, edge` after a line was read as `browser`.** It is read as it is
  at the head now: two worlds, so it is placed in neither by that line.
- **A `because` stands with its `unsafe` line.** A clause written between the two parts
  them, and both are told, as before.

## Acceptance

- `compiler/pw-core/tests/every_clause.rs`: a clause in each place, of each kind of
  declaration; what a host is told of the page; a clause written twice; a value named as
  a clause is; and a page formatted twice.
- `compiler/pw-core/tests/markup_place.rs` and `block_clauses.rs`: a clause that is not
  read there, and one in a block of its own, are told as they were.
- `scripts/every_clause_mutations.py`: each planted bug must fail the first.
