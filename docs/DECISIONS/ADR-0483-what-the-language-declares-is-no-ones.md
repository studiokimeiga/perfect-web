# ADR-0483: what the language declares is no one's

Date: 2026-12-30. Status: accepted. Amends ADR-0318 §3 (a record's scope is its scoped
producers'). Milestone: E14 (charter §7.8, §8.5).

## Context

A handler's captures are written into the page, so whose they are is asked before they are.
Two things answer: the value's own label, which follows it from where it was read, and the
scope of its type. ADR-0318 gives a record the scope of the queries that answer it: a `Cart`
is a session's, since a `session query` answers one.

That was asked of every type, and a text is one. One line in a program,

```pw
user query CartHours(reader: User<UserId>) -> String
```

made each `String` in it a user's. A page with a list of days of its own was refused where a
button's handler read one (PW5018, "`Days` is private but does not say to whom, so `d` cannot
be checked against it"), and a view with a parameter `label: String` was refused in its own
file (PW5007). Neither has anything to do with the query. It was found by a demo page that
checked clean alone and was refused beside the store.

Two more things were wrong beside it:

- **Only the first type inside what a query answers was given an owner.** With `->
  Result<List<Cart>, CartError>` the *list* was the user's, and a `Cart` of it was no one's: a
  view's handler that captured one was told nothing.
- **A query's own keyword was not part of its answer's label.** What `user query Note() ->
  String` answers was held to be the user's by its type alone. Said to a public log, where
  the type is not asked, it was told nothing.

## Decision

1. **A scope is given to a type that the program declares, and to no other.** `String`,
   `Int`, `Bool`, `Float`, and a `List`, an `Option` or a `Map` as such, are the language's,
   and no one's for who answers them.
2. **Every declared type in what a query answers is given it**, however deep: `Cart` in
   `Result<Map<String, List<Cart>>, CartError>`. Not the error of a `Result`: many queries
   fail with the same one, and it says why, not whose.
3. **What a `session`, `user` or `organization` query answers is labelled as that reader's**
   where it is read, whatever its type (`check::summaries`). So a text it answers is refused
   in a public page's handler, in a view that is given it, where it is given, and in
   `log.public`.

A view with a parameter of a text is right in every page, and the page that gives it a user's
text is told, at the prop.

## Why not

- **Leave a text to its label, and change nothing of labels.** Then what `user query Note()`
  answers would be anyone's once its type said nothing (3).
- **No scope for any type.** A view's parameter has no value to follow, and ADR-0318's R-064
  and R-065 are such views: `cart: Cart` in a public page.

## Limits

- **A type the platform's packages declare is given a scope as the program's own are**:
  after `user query Closes() -> Instant`, each `Instant` is a user's. Write the query's
  answer as a type of its own.
- **A declared type is scoped wherever it is made** (ADR-0318): `Cart { .. }` written in a
  page is the session's, as the ones its query answers are.

## Acceptance

- `compiler/pw-core/tests/boundary_matrix.rs`: rows of each of three types, in a program where
  a query of each of three readers answers each of nine types; a text that a user's query
  answers, captured by the page, by a view and by a view inside one, and logged; and a record
  at each of seven depths.
- `scripts/type_owners_mutations.py`: each planted bug must fail it.
- `docs/evidence/E14/type-owners.txt`, by `just e14-type-owners`.
