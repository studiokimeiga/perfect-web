# An organization in a key stands for itself alone

Status: proposed. Date: 2027-01-02. Milestone: E14. Amends
[ADR-0128](ADR-0128-a-shared-cache-holds-no-one-readers-value.md)'s fourth
decision, and "A value given whole gives what is in it", whose sixth it extends.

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

1. **A parameter in the key covers what it gives, and nothing else**, whatever its
   type. `organization` in the key is the reader's own, and covers that.
2. **What a function answers of an organization it was given, it was given**
   (`Reads::ungiven`). `Menus.for_store_in_org(store, org)` is made of `org`, and
   `key store, org` covers it, as ADR-0128 has it. So is an `Invoice` with its
   organization in it, which `bill(org)` answers.
3. **What it answers of one it was not given may be the reader's.** So may
   whatever it answers, if only a number, where it is given one and its row says
   `session.read`. Either needs `organization` in the key. A function is read
   through those it calls, by name or as a value.

The code is the same, PW5004, and so is its repair: add `organization` to the
key, or make the cache private.

## Evidence

- `compiler/pw-core/tests/a_value_given_whole.rs`:
  `an_organization_in_a_key_stands_for_itself_alone` has eight queries that `x` in
  the key covers and ten that it does not. Each is told with `x` left out of the
  key, and none with `organization` in it.
- `a_shared_key_covers_what_it_gives_and_nothing_else` asks the same of a bare
  organization as of a record that has one.
- `shared_cache_holds_no_readers_value.rs` holds ADR-0128's own example, `key
  store, org`, which a first version of this refused.
- `scripts/a_value_given_whole_mutations.py` and
  `scripts/shared_cache_mutations.py` undo each part.

## Not claimed

- **That a `host` function's row is true.** One that reads the session and does
  not say `session.read` is taken at its word, as everywhere.
- **Whether a reader may ask of an organization at all.** That is for a page's
  `requires` and an owned table to say. A key only tells two answers apart.

## What it costs

- **A query that is told `organization` is missing has an entry for each
  organization that reads it.** Where its answer is the same for all of them, as
  that of a `featured() -> Bill` may be, that is more entries than it needs.
