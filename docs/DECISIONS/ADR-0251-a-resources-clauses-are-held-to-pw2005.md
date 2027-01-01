# ADR-0251: a resource's clauses are held to PW2005

Status: accepted under the owner's delegation of 2026-10-02; a correction
ADR-0250's tests found. Date: 2026-10-07. Milestone: E14.

## Context

- **A `resource` declaration's clauses were walked by no affine rule.**
  Its `acquire { .. }` and `release(h) { .. }` are terms, lowered into the
  declaration's arena but reached from no statement (`lower::policy_blocks`),
  as a policy's terms are, so that the declaration's effect row does not
  absorb them. PW2005 walked the body from its root, and A-007's body is an
  empty block: its clauses were never looked at.
- **So a `release` that never ended its handle passed**, in either form.
  A-007 promises "Acquire and release are paired by the compiler"; nothing
  held `release(handle) { () }` to it, as a declaration's clause or as a
  component's `resource` statement (A-019), whose clauses are statements
  the check did walk but whose `release` it never asked anything of.
- **The pieces were there.** A clause's binder is bound (`lexical`:
  `Binder::Term` for a declaration's, `Binder::Clause` for a statement's,
  with the `acquire` block it names), and typed as what `acquire` makes, its
  success where it can fail (ADR-0047; `values::term_binders`).

## Decision

1. **PW2005 walks every term root**, a declaration's clauses among them
   (`affine::reach`), for acquisitions, bindings and releases, as it walks
   the body.
2. **What an `acquire` clause makes, the resource holds**: an acquisition
   that is the clause's value, through blocks, branches, `?`, `Ok(..)` and
   `Some(..)` (ADR-0250), and a name bound in the clause that is its value,
   which moves to the resource. Another clause's value, a `release` clause's
   or a key's (`emits CartChanged(..)`), nothing reads: an acquisition there
   is refused, "acquired, and its clause drops it".
3. **What a `release` clause is given, it ends exactly once on every
   path** (`affine::released_clauses`), where its resource's `acquire`
   acquires it: `T` of `resource.acquire<T>` in a row the `acquire` clause
   calls. A resource whose `acquire` acquires nothing (A-024's
   `VendorSdk.mount`) owes nothing. The faults are PW2005's: not on every
   path, twice, in a loop or a function value, given to a function value.
   The diagnostic says "`handle` is what its resource's `acquire` made, and
   this `release` must end it".
4. **An alias in a clause is read** (`affine::alias_of`), `let end =
   Maps.destroy` then `end(handle)`, as in a body (ADR-0080).
5. **What a `release` clause is given is what its `acquire` made, whose it is and its
   type** (added 2026-12-31), in either order. A component's `resource` had it so where
   its `acquire` stood first (ADR-0066). A declared one's `h` had no label, so `release(h)
   { log.public(h) }` wrote a secret to a public log and was told nothing; and where the
   resource declares no answer, no type, so `sized(h)` was not held to what `sized` takes.
   One account says both now (`Lexical::released`). An early `return` in the `acquire`
   makes it too, and what decides which value comes back decides whose `h` is, as for a
   function's caller (ADR-0252). Where a resource's declared answer is not what its
   `acquire` makes, `h` has the declared type (ADR-0473's limits).
6. **A clause's block is work as a function's is** (added 2026-12-31). A rule that goes
   down through a body begins at its statements and at each clause's block (`Body::work`).
   Three began at the statements alone, so in a `draw`, an `acquire` or a `release` no one
   was told of a failure dropped (PW0618), of a log that a secret decides (PW5006), or of a
   read for each element (PW0405). And a resource that declares no row had what its
   clauses perform told to no one who called it. Each was told where a line of the
   declaration stood above the clause, since the clause was then read as a statement.
   ADR-0473 reads one alike wherever it stands, and had made both silent.
   A `return` in an `acquire` gives its value to the resource too: it was refused as
   dropped. One in a `release` gives it to no one, whatever the clause stands in, and nor
   does one in a component's `resource` that stands in no clause of it. Which
   `return`s give back a block's value is asked in one place, by whose a value is, what
   moves out of it and what a read is keyed by (`Body::returns`). What a
   `release` reads by `h`, it reads by what its `acquire` made, so a resource made for each
   element is told of that read as of any other.
7. **Whose a resource is is whose its `acquire` makes, and whose its own lines answer**
   (`Decl::acquired`, added 2026-12-31): a `return` above the clauses, a failure passed on
   with `?`, or a last line below them. It was whose the body's last statement is, so
   `log.public(Key(1))` was told nothing where `Key`'s `acquire` reads a secret, and was
   refused where only its `release` does.
8. **A resource an element mounts works in its own scope, in the browser**
   (`Context::Mounted`, added 2026-12-31), as a query that a page binds works in its own.
   A-007's view writes `<map-container resource={StoreMap} />` and declares that it performs
   nothing. What `StoreMap` does in the browser was charged to that view where the resource
   declares its row, and by decision 6 would have been where it does not. What it does is
   held to what the browser grants, as a handler's work is (PW5005, ADR-0113), so one that
   reads a secret is refused where it is mounted; one whose row says a family, `database`,
   is told what it performs. That is a resource named there, and nothing else: a call of
   one, or of a function, is the view's own work, and so is a resource named as a value
   anywhere else.

## Acceptance

- **`compiler/pw-core/tests/resource_clauses.rs`, 15 tests**, each in both
  forms (A-007's declaration and A-019's statement) where it applies, with
  its control: a `release` that ends its handle, and one that ends nothing;
  ended twice, and on one branch; a `release` owing nothing where its
  `acquire` acquires nothing; an acquisition a `release` clause's statement
  drops, and one that is its value; an acquisition in a command's `emits`
  key; an alias in a `release` clause; a name an `acquire` clause binds,
  moved to its resource, and one not its value; and what a `release` is given, by six
  ways to write the two clauses and by an early `return`, logged, and given to a function. Eleven kinds of
  mistake in a function, and in an `acquire`, a `release` and a `draw`, alone and below a
  line: each is told what the function is. What a clause performs, by who calls it; whose
  a resource is, by what its `acquire`, its `release` and its own lines make; a `return` in
  a clause; and what an element mounts, by what else it may be given and by what the
  browser grants.
- **The whole workspace's tests**, the accepted corpus among them: A-007,
  A-019 and A-024 check clean.
- **`scripts/resource_clauses_mutations.py`: 46 mutants**, recorded by `just
  e14-resource-clauses`: 46 of 46 killed.
- **The chain runs on the push** (ADR-0245).

## Not claimed

- **A clause's own value beyond its resource.** A `draw` clause's or a
  transition's value is read by its runtime; an acquisition there is
  refused, not followed into it. A failure that a `release` ends in, `release(h) {
  tried(h) }`, is told to no one.
- **A resource that the server calls runs its own lines and neither clause.** One with a
  last line of its own, called by a query, is compiled as a function of those lines, so its
  `acquire` never runs. One of clauses alone is refused (PW6601). As it was before.
- **Whose `h` is, is asked as a function's caller asks it**, so a failure that the `acquire`
  may end in counts, though a `release` runs only where there was none; and so does each
  `?` in a function value or a held resource. A right program may be refused for it.
- **What ADR-0250 does not claim**: a resource matched where it is made, kept
  in a value, or acquired in a keyword's block without a name.
- **A name the author gives a function that is also a clause's.** In a component's
  `resource`, `release(h) { .. }` is checked as a call too where the module has a
  function `release`: of its arguments (PW0604), of its failure (PW0618), and `acquire`
  as a query's name (PW0629). As it was before; a `resource` declaration's is not.
- **A second name in `release(h, j)`** has no type and no label, and no one is told.
- **A component's own `resource map { .. }` gives `map` no type and no label.** What is
  read of `map` in its view is told nothing. And where the module declares a `resource map`
  too, `resource={map}` in that view is taken for the module's. As it was before.
