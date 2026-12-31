# ADR-0481: a shared fragment keeps no one reader's value

Date: 2026-12-30. Status: accepted. Follows ADR-0474, and ends its first limit. Amends
ADR-0118 (what PW5101 asks). Milestone: E14 (charter §7.8, §14 M6).

## Context

A materialization that is `partition public` is made for whoever asks first, kept, and
served to everyone after. PW5101 holds what it says that it depends on to that, and, where
it makes a value, the queries that value reads. It did not read the rest of what its body
does, so none of these was told of it. All but the fourth were built, and that one stops
where the backend takes no `Secret` in a record:

| Written in a `partition public` materialization | What it would keep |
|---|---|
| `view { <p>{query Cart(1)}</p> }` | one shopper's cart |
| `view { <CartBadge /> }`, a view that shows it | the same |
| `Who { who: current_user() }` | one user |
| `Kept { key: secrets.payments() }` | the secret |
| a parameter, `session: Session<SessionId>` | a value for each session, where all are held |

A page with the same markup is refused `cache shared` (PW5001, ADR-0474). ADR-0474 left
this as it was and said so.

## Decision

1. **What a shared materialization's body makes is asked what its dependencies are**
   (PW5101). What it holds is what the compiler already works out for every declaration
   (`Reads::answers`): what it reads through what it calls, the views its markup uses, its
   parameters, and what its value carries.
2. **It is told at `partition public`**, with what brings the value, by the name that the
   author wrote, and whose it is: "`M` is materialized into a shared entry and keeps
   `Cart`, which is Session<SessionId>".
3. **The help is what helps.** `partition private`, or leave that out and read it in the
   page. For a parameter, one that is no reader's. For a secret, neither: a private entry
   would keep it too, so it is to keep what the secret fetched.
4. **Once.** Where its `depends_on`, or a query that its value reads, is told already, this
   is not told as well.
5. **An organization's value is refused too**, as it is of a dependency (ADR-0118). A
   shared cache may keep one by a `key` that names the organization (ADR-0128), and a
   materialization has no such clause.

## Why not

- **Accept a parameter, since each entry is found by it.** ADR-0128 answers this for a
  cache: an entry that only one reader can find gains nothing from being shared, and puts
  that reader's value where every reader's is held.
- **Write what it reads into the resource graph.** An edge there is also what makes a
  fragment again when what it reads changes, and markup asks for its own queries.

## Limits

- **A fragment that states no `partition` is told nothing.** No page may read one that
  makes a value (ADR-0277).
- **A secret that is used and not kept is right**, as for a query (ADR-0085).
- **One thing is told at a time.** With the cart gone, another reader's value that the body
  keeps is told next.

## Acceptance

- `compiler/pw-core/tests/shared_fragment.rs`: each way in the table, by its message, its
  place and its help; what anybody may see, and `partition private`, which are right; a
  secret that is only used; and one that its `depends_on` names, told once.
- `scripts/shared_fragment_mutations.py`: each planted bug must fail it.
- `docs/evidence/E14/shared-fragment.txt`, by `just e14-shared-fragment`.
