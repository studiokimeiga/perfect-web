# ADR-0474: a page holds what the views it uses show

Status: accepted. Date: 2026-12-28. Amends ADR-0118 and ADR-0303. Milestone:
E14 (charter §7.8).

## Context

A page may not say `cache shared` over a user's or a session's value
(PW5001), nor be placed at `build`, before there is a reader (PW5002). Both
read what the page's body *reads* (ADR-0118), and its layout's (ADR-0303).

A view's markup is composed into the page that uses it: the page's template
holds it, and the page's plan names the queries it streams. A tag was no
read. So the same page, its markup its own and then a view's:

```
page Home() {                              view Panel() {
    route "/home"                              <stream query={Mine()}> .. </stream>
    cache shared                           }
    view {                                 page Home() {
        <stream query={Mine()}> .. </stream>       route "/home"
    }                                          cache shared
}                                              view { <Panel /> }
                                           }
```

The left was refused, and the right passed `pw check` and `pw build`. Every
form of it did: a view in a view, a view in a layout, `placement build`. Moving
markup into a view is what an author is told to do as a page grows, and doing
it took the check away.

What was at stake is what the build says, and not what the host in this
repository did with it. The page's contract allowed `build` for a user's
data, so a host that follows contracts could have written one user's page into
a file. This host does not: a page that streams is never prerendered, and a
page's own `cache` reaches no host. Neither is a reason to accept it. An author
who writes `cache shared` is told what it may hold.

## Decision

1. **A body reads the views its markup uses**, as it reads what it calls: the
   tag is resolved as its own unit resolves it, and the view's reads are
   followed to the same fixed point. PW5001, PW5002, PW5004 and the contract's
   placements all read that one derivation, so each of them follows a view now
   and none was changed.
2. **The refusal names the tag.** "`Home` materializes what `<Panel>` shows",
   the first view that shows a reader's value, where the page itself names no
   such query. A page's layout is still named as the layout.

## Limits

- The refusal names the tag the page wrote and not the query inside it. For a
  view in a view that is the outer one.
- A `cache shared` page that shows an organization's value is asked for the
  organization in its `key` (PW5004), and a page takes no `key` (PW5105). That
  was so before, and it is so for a view's value now. The other repair PW5004
  names, making the cache private, is the one that works.

## Acceptance

- `compiler/pw-core/tests/reads_through_calls.rs`: the five ways a page shows a
  query (its own markup, a view, a view in a view, its layout, a view in its
  layout), for a user's and a session's, are refused `cache shared` and
  `placement build` in the same words; the same five are accepted `cache
  private`, at `origin`, and for a public query. The tag is named, beside a
  view that shows nothing of a reader's. The contract allows no `build`.
- `scripts/reads_through_calls_mutations.py`: four planted bugs for this, with
  ADR-0118's.
- `docs/evidence/E10/reads-through-calls.txt`, by `just
  e10-reads-through-calls`.
- No program of this repository is told otherwise.
