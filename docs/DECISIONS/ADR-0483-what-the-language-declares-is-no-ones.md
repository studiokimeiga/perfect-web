# ADR-0483: what the language declares is no one's

Date: 2026-12-30. Status: accepted. Amends ADR-0318 §3 (a record's scope is its scoped
producers'), ADR-0366 (what a device keeps is asked at a view's prop too) and ADR-0303 (a
page's contract holds what its layout makes). Milestone: E14 (charter §7.8, §8.5).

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

1. **A scope is given to a declared type, and to no other.** `String`, `Int`, `Bool`,
   `Float`, and a `List`, an `Option` or a `Map` as such, are the language's, and no one's
   for who answers them.
2. **Every declared type written in what a scoped declaration answers is given it**, at
   whatever depth: `Cart` in `Result<Map<String, List<Cart>>, CartError>`. Not the error of a
   `Result`: many queries fail with the same one, and it says why, not whose.
3. **But not a type that a declaration with `cache shared` answers too.** Beside `query
   Stores() -> List<Store>` with that clause, `user query Favourites() -> List<Store>` makes
   no `Store` a user's, nor what a `Store` is made of: its fields' types, its cases', and
   theirs. So `cache shared` is what to write where one list of favourites has made each view
   of a `Store` a user's. That what is kept so holds no one reader's value is itself asked
   (PW5001).
4. **What a `session` or `user` declaration answers is labelled as that reader's** where it
   is read, whatever its type and whatever it is: a query, a subscription, a function or a
   resource, with a body or a host's (`check::summaries`). So a text it answers is refused in
   a public page's handler, in a view that is given it, where it is given, and in
   `log.public`; and so is one of the user's own favourites.
5. **A contract says whose an answer is** by that label as well as by its type: `user query
   CartHours(..) -> String` has its user to preserve (`binding::remote_support`). So has what
   a page or its layout computes, where either reads a user's value, what a materialization
   makes of one, and what a predicate answers. And a page's contract holds what its layout
   does: one whose layout alone read the session was said to be placed at build.
6. **A view that keeps on the device what it is given is asked at the prop** (PW6804), as one
   whose handler captures it is: `kept = t` in a view is told where a page gives `t` a user's
   text, through any view between them. It was the text's type that refused it.

A view with a parameter of a text is right in every page, and the page that gives it a user's
text is told, at the prop. One keyword says both whose a type is and whose an answer is
(`check::label_of`), so no kind of declaration gives one without the other.

## Why not

- **Leave a text to its label, and change nothing of labels.** Then what `user query Note()`
  answers would be anyone's once its type said nothing (4). The first version of this change
  labelled a query's and a subscription's answer alone, and a `user fn note() -> String` then
  wrote its text into a public page, which was refused before. Its review found that.
- **No scope for any type.** A view's parameter has no value to follow, and ADR-0318's R-064
  and R-065 are such views: `cart: Cart` in a public page.
- **Leave a type that everyone's query answers scoped.** It is what ADR-0318 did for
  `List<Store>`, and 2 alone would have widened it to `Result<List<Store>, StoreError>`: one
  list of favourites, and each view of a `Store` with a handler is refused.

## Limits

- **A type the platform's packages declare is given a scope as the program's own are**:
  after `user query Closes() -> Instant`, each `Instant` is a user's. Write the query's
  answer as a type of its own.
- **A declared type is scoped wherever it is made** (ADR-0318): `Cart { .. }` written in a
  page is the session's, as the ones its query answers are.
- **A type in a record's field is given no scope** by a query that answers the record: with
  `Cart { lines: List<Line> }`, a view's parameter of a `Line` is told nothing in its own
  file. The page that gives it one is told, by the label.
- **A label is of the whole of an answer**, a `Result` in one of its fields included: the
  error there is held to be the reader's where it is read, though its type is not. It refuses
  more than it must.
- **What a page computes is the readers' of the whole page** in its contract, though the one
  value it computes from may be anyone's.
- **A contract says whose an argument is by its type alone**: `query Loud(t: String)` owes no
  reader for `t`, whoever a caller gives it a text of. The caller's own rules ask that.
- **A signal of a module carries no label**: `mine = note` in one place and `kept = mine` in
  another keeps a user's text on the device, untold. So it was where the page gives the
  signal its value; where a view does, the text's type refused it.
- **PW6804 does not ask what decides an assignment**: `if t == "vegan" { kept = "vegan" }`
  keeps on the device what a user's text answered, untold, where `kept = if t == "vegan"
  { .. }` is told. So it was where a page writes it; a view was refused by the text's type.
  It is to be decided with the signal of a module, above.
- **More is refused than was**: a view with a handler that captures an `Order`, where a `user
  query` answers a `Result<List<Order>, OrderError>`, is told so in its own file, as it was
  where the query answered a `List<Order>`. It is a `user view`.

## Acceptance

- `compiler/pw-core/tests/boundary_matrix.rs`: rows of each of three types, in a program where
  a query of each of two readers answers each of nine types; what each of nine declarations of
  each reader answers, captured by a page and by a view it is given to, with the same
  declaration of no reader as the control; a type that everyone's query answers too, in five
  shapes; what a user's query answers, logged; and a record at each of seven depths. A row
  told anything else fails them, so one that does not parse does.
- `compiler/pw-core/src/binding.rs` and `tests/component_contract.rs`: the contract of a
  reader's text, of one that a function passes on, of what a page and its layout compute of
  it, of a materialization and of a predicate; and where a page is placed with its layout.
- `compiler/pw-core/tests/device_store.rs`: a view that keeps what it is given, itself, made
  into another text, a field of it, and through a view between.
- `scripts/type_owners_mutations.py`: each planted bug must fail one of them.
- `docs/evidence/E14/type-owners.txt`, by `just e14-type-owners`.
