# ADR-0481: a shared fragment keeps no one reader's value

Date: 2026-12-30. Status: accepted. Follows ADR-0474, and ends the limit it calls its first
follow-up. Amends ADR-0118 (what PW5101 asks) and ADR-0128 (what a shared cache is told of).
Amended by
[An organization in a key stands for itself alone](ADR-XXXX-an-organization-in-a-key-stands-for-itself-alone.md):
a host's `!{ session }` is read as `!{ session.read }`.
Milestone: E14 (charter §7.8, §14 M6).

## Context

A materialization that is `partition public` is made for whoever asks first, kept, and
served to everyone after. PW5101 holds what it says that it depends on to that, and, where
it makes a value, the queries that value reads. It did not read the rest of what its body
does, so each of these checked clean, and was built:

| Written in a `partition public` materialization | What it would keep |
|---|---|
| `view { <p>{query Cart(1)}</p> }` | one shopper's cart |
| `view { <CartBadge /> }`, a view that shows it | the same |
| `Who { who: current_user() }` | one user |
| `Kept { key: key() }`, from a host's function that answers a secret | the secret |
| `basket(1)`, from a host's function whose row says `session.read`, and that answers an `Int` | what it read of one session |
| a parameter, `session: Session<SessionId>` | a value for each session, where all are held |

A page with the same markup is refused `cache shared` (PW5001, ADR-0474), and ADR-0474 left
this as it was and said so. What such a host's function reads of the session was told
nowhere: a query that says `cache shared` and calls one checked clean too, and so did a page
that is made at build.

## Decision

1. **What a shared materialization's body makes is asked what its dependencies are**
   (PW5101). What it holds is what the compiler already works out for every declaration
   (`Reads::answers`): what it reads through what it calls, the views its markup uses, its
   parameters, and what its value carries.
2. **What the host reads of the session is the session's.** A function that the host answers
   has no body to follow, so its signature is all that says whose its answer is. Where its
   row says `session.read`, and neither its keyword, its result nor its parameters name a
   reader or an organization, what it answers is `Session<SessionId>`. A secret names none:
   `fn token() -> Secret<Payments> !{ session.read }` answers a reader's own key, and what
   is fetched with it is theirs. A host's function that answers nothing keeps nothing.
   Until one that reads it says whose it is, it is the session's. The host finds a user by
   the session, so what a `user query` makes of it is the user's, and its page may say
   `privacy User`.
   This is read by every rule that asks what a declaration reads: the shared cache's
   (PW5001), where a page may be made (PW5002), since no session is there to read at build,
   and what a page says of itself (PW5057).
3. **It is told at `partition public`**, with what brings the value, by the name that the
   author wrote, and whose it is: "`M` is materialized into a shared entry and keeps
   `Cart`, which is Session<SessionId>".
4. **The help is what helps.** For markup, `partition private`, or leave that out and read it
   in the page. For one that makes a value, the second alone: no page reads a private one
   yet (ADR-0277), and what is told of its `depends_on`, or of a query that its value reads,
   says so too. For a parameter, one that is no reader's. For a secret, none of these: a
   private entry would keep it too, so it is to keep what the secret fetched, and a secret
   is told before a reader's value beside it.
5. **Once.** Where its `depends_on`, or a query that its value reads, is told already, this
   is not told as well.
6. **An organization's value is refused too**, as it is of a dependency (ADR-0118). A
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
- **A secret that is used and not kept is right**, as for a query (ADR-0085). A reader's
  value that is only used is refused: `let c = Cart(1)` with nothing made of it, or a
  handler that reads `current_user()`. PW5001 reads both so.
- **What a declared record or union holds is not read from its type** (ADR-0474): a
  parameter `u: Who`, where `type Who = Who { who: User<UserId> }`, or a host's function
  that answers one and whose row does not say `session.read`, is told nothing.
- **A function held by a name is not followed**: `let f = mine`, and `{f(1)}` in the markup.
  Nor is a module's `let` (ADR-0480). In one that makes a value the backend stopped each form
  tried.
- **A keyword that brings the value is not named.** `user materialize M`, with
  `partition public`, is told that it keeps "what it answers", which is the user's.
- **The help for a shared cache that a reader's own key fills is half of it** (PW5001): it
  says to cache what the secret fetched, and that is the reader's too.
- **One thing is told at a time.** With the cart gone, another reader's value that the body
  keeps is told next.

## Acceptance

- `compiler/pw-core/tests/shared_fragment.rs`: each way in the table, by its message, its
  place and its help; what anybody may see, and `partition private`, which are right; a
  secret that is only used; one that its `depends_on` or its value names, told once; and a
  shared cache, a page made at build, and a page's `privacy`, of what the host reads of the
  session.
- `scripts/shared_fragment_mutations.py`: each planted bug must fail it.
- `docs/evidence/E14/shared-fragment.txt`, by `just e14-shared-fragment`.
