# An organization in a key stands for itself alone

Status: proposed. Date: 2027-01-02. Milestone: E14. Amends
[ADR-0128](ADR-0128-a-shared-cache-holds-no-one-readers-value.md)'s fourth
decision, [ADR-0481](ADR-0481-a-shared-fragment-keeps-no-one-readers-value.md), and
"A value given whole gives what is in it", whose sixth it extends.

## Context

A shared cache may hold an organization's value where its key tells one
organization from another (ADR-0128). A parameter in the key counted as that:
`key store, org`, with `org: Organization<OrganizationId>`, was read as `key
store, organization`, whatever the query read beside `org`. So this checked clean:

```pleris
query Price(supplier: Organization<OrganizationId>, item: Int) -> Int !{ session.read }
    cache shared
    key   supplier, item
{ Prices.agreed(supplier, context.current_organization(), item) }
```

The first buyer's own price was served to every other buyer of that supplier. Of
a parameter that only has an organization in it, `t: Tenant`, it was already told.

## Decision

1. **A parameter in the key covers what it gives, and nothing else**, whatever it is
   called. `organization` is the reader's own, and covers that, where no parameter
   has the name.
2. **What a function answers of an organization it was given, it was given**
   (`Reads::ungiven`). `Menus.for_store_in_org(store, org)` is made of `org`, and
   `key store, org` covers it, as ADR-0128 has it. So is an `Invoice` with its
   organization in it, which `bill(org)` answers.
3. **What it answers of one it was not given may be the reader's**, and needs
   `organization` in the key. So does whatever a `host` function answers, if only a
   number, where it is given one and its row says that it reads the session.
   A function with a body is read through those it calls, by name or as a value.
4. **A record in the key that only has an organization in it covers less**, as it
   did: no function that answers an organization, or is given one, may be read beside
   it, but to be given the record. That tells some of what this does not follow, and
   not all ("Not claimed"). An opaque type made of an organization is such a record.
   A `List<Organization<OrganizationId>>` is not, nor is an organization of another
   kind: each is read as an organization itself. And with an organization in the key
   beside the record, this is not asked.
5. **`!{ session }` reads the session as `!{ session.read }` does**, here and for
   ADR-0481, which a `host` function with the first passed by.

6. **A parameter called `organization` is to have another name** before the key can
   name the reader's own, and the repair says so.

The codes are the same: PW5004, and for decision 5 those that ask what a host reads,
PW5001, PW5057 and PW5101.

## Evidence

- `compiler/pw-core/tests/a_value_given_whole.rs`:
  `an_organization_in_a_key_stands_for_itself_alone` has nine queries that `x` in
  the key covers and eleven that it does not. Each is told with `x` left out of the
  key, and none with `organization` in it. Beside it are a parameter called
  `organization`, a record in the key, and `!{ session }`.
- `a_shared_key_covers_what_it_gives_and_nothing_else` asks the same of a bare
  organization as of a record that has one.
- `shared_cache_holds_no_readers_value.rs` holds ADR-0128's own example, `key
  store, org`, which a first version of this refused.
- `scripts/a_value_given_whole_mutations.py`, `shared_cache_mutations.py`,
  `shared_fragment_mutations.py` and `policy_value_mutations.py` undo each part.
- A reviewer that had not written it ran about 150 programs on an earlier version
  and found decisions 1 (the name), 4 and 5, and that a function that answers
  nothing, or has a body, was told too much. Another reading, of what came of that,
  compared this with what was before it on those, on some 60 more, on 6,600 that were
  generated and on the repository's own: none that was refused is accepted now. It
  found what decision 4 said of itself to be too much, and decision 6.

## Not claimed

None of these is told where an organization itself is in the key, nor always where a
record with one is. Each was so before.

- **A module's `let`**, as ADR-0480 has it: `let ours = context.current_organization()`
  outside the query, and `rate(ours)` in it. With a record in the key that is told,
  for `rate` is given an organization. `ours` put in a record, compared, or answered
  is not, nor is a `let` that is a function.
- **What only a type argument says is an organization's**: `let b: Option<Bill> =
  find("b")`, where `fn find<T>(id: String) -> Option<T>`.
- **A function kept in a record or a case**, where it is called from there.
- **A program's own effect that stands for `session.read`**, in a `host` function's
  row. Nor is it for ADR-0481.
- **PW5057 and PW5101 for `!{ session }`** are changed by decision 5 and held by no
  test of their own.
- **`!{ session }` for an operator's function and in a predicate**: PW6406 and PW6905
  have their own reading of a row, and it is not this one.
- **That a `host` function's row is true.** One that reads the session and does not
  say so is taken at its word, as everywhere.
- **Whose a value is that a `host` function finds by the session and an
  organization it is given.** ADR-0481 takes it for the organization's, so
  `organization` in the key is enough.
- **Whether a reader may ask of an organization at all.** That is for a page's
  `requires` and an owned table to say. A key only tells two answers apart.

## What it costs

- **A query that is told `organization` is missing has an entry for each
  organization that reads it.** Where its answer is the same for all of them, as
  that of a `featured() -> Bill` may be, that is more entries than it needs.
- **With a record in the key, `rate(x.to)` is told**, though it is made of `x` alone,
  and so is a helper with a body that is given the record and calls `rate` of what is
  in it. Have the query take the organization too, and name both in the key.
- **What only names an organization in its type is told**: a `Ref` of one, which a
  function answers that was given none, holds nobody's value.
- **A helper whose type does not show that it was given one is told**, as
  `attempt(f: fn() -> Bill) -> Bill` is, called with `fn() { bill(x) }`. So is a
  function that answers one that takes an organization. Take the organization as a
  parameter, or answer the value.
