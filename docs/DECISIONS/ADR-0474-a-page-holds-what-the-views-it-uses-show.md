# ADR-0474: a page holds what the views it uses show

Status: accepted. Date: 2026-12-28. Amends ADR-0118, ADR-0129, ADR-0282,
ADR-0303, ADR-0307 and ADR-0409. Milestone: E14 (charter §7.8).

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

The first repair followed the tag, and its independent review found the gap open
in four more places, each of them on master as well:

- **A tag was looked up among all names.** Beside `type Panel`, `query Panel` or
  `fn Panel`, `<Panel />` resolved to that, which is no view, so the page read no
  view and the leak was back. The template looks a tag up among views alone
  (ADR-0373). The same slip was in the rule that a view's signal is provided
  (PW5305), in what a view renders at its top (PW5012), and in what a view's
  handler keeps of a prop (PW5007, PW5018), a reader's value again.
- **A page's contract did not read its layout.** The cache and placement rules
  each joined the layout's label for themselves (ADR-0303). The contract did not,
  and allowed `build` for a page whose layout shows the reader's name. PW5004 did
  not either.
- **A predicate was looked for in the page's own markup.** `{#if SignedIn}` in a
  page served to everyone is refused (PW5049, ADR-0307), and was accepted in its
  view or its layout.
- **A command was a read by its keyword.** ADR-0118 leaves a command's reads to
  the command, and its label still reached the page: a button that sends a
  `session command` made its page the session's.

Reading a page's secrets as what its markup shows (decision 3) then opened three
more, which the second and the third review found. None was open on master.

- **A tenant's value beside a secret that is used.** PW5001 no longer refused the
  page for the secret. PW5004 still read what is *observed*, saw the secret, and
  left the page to PW5001. A page of an organization's value with a query that signs
  with a key was told by neither.
- **A secret in a record that a materialization makes.** The label of what a call
  gives (ADR-0129) left a materialization's body out, a limit that ADR-0282 states.
  `Held { key: secrets.payments(), .. }`, made there, was public to the page that
  read it. PW5001 had caught it only by reading every secret that is used.
- **The first of these, where `cache shared` is not the page's first line.** PW5004
  read the clause at the page's head, and PW5001 on any line of its body. So a
  tenant's value under a `let` or a `signal` was told by neither. Alone, it was not
  told on master either.

What was at stake is what the build says, and not what the host in this
repository did with it. The page's contract allowed `build` for a user's
data, so a host that follows contracts could have written one user's page into
a file. This host does not: a page that streams or asks a predicate is never
prerendered, and `cache shared` on a page reaches no host. (`cache private` does:
it makes the page's scope private, ADR-0300.) Neither is a reason to accept it.
An author who writes `cache shared` is told what it may hold.

## Decision

1. **A body reads the views its markup uses**, as it reads what it calls, and a
   tag names a view: it is looked up among views in every rule, as the template
   looks it up.
2. **A page reads its layout**, in the same derivation (`check::Reads`), where it
   was joined by two rules of the five. What a cache keeps is asked in one place,
   by PW5001 and by PW5004, and so is whether it is shared, wherever the page says
   so: all that a query observes, and of a page its markup. PW5001 refuses a
   reader's value and a secret. PW5004 refuses a tenant's that the key does not
   name. PW5002 and the contract's placements ask what is held where it runs
   (ADR-0282).
3. **What markup holds is what it shows.** A page, a view or a layout holds a
   secret that something it shows *answers*, and not one that a query *uses* to
   fetch what anybody may see (ADR-0282). PW5001 had refused `cache shared` to a
   page over such a query, where a shared fragment of the same query was accepted
   (PW5101), and told its author to "cache what the secret fetched", which the page
   does. What a materialization's body makes is labelled as a query's is, so a
   secret that it keeps is answered. A page that shows such a value is refused
   whether it is cached or not (PW5003), as one over a query is.
4. **A command is no read, by its keyword either** (ADR-0118, decision 3). Only a
   page's handler sends one (PW0339), and what it answers is the press's.
5. **A page is asked what it asks in all that it shows** (PW5049): its own
   markup, then its layout's and its views'.
6. **A refusal names what brings the label it is about**, with that label and not
   all that the page holds: "`Home` materializes what `<Panel>` shows, which is
   labeled `User<UserId>`". A page whose layout shows the session's and whose view
   shows the user's names the layout with the session's. PW5002 says of each label
   what brings it, and PW5049 says where the predicate is. A query in the markup is named itself:
   it had been named by the `let` above it, which is another query's. What brings
   no label is not named: a command that a button sends, or a query that uses a
   secret beside a view that shows the user's.

## Limits

- The refusal names the tag the page wrote and not the query inside it. For a
  view in a view that is the outer one. PW5004 names neither.
- **What a materialization's own body keeps is not asked of its entry.** One that is
  `partition public` and makes `Who { who: current_user(), .. }`, or a record holding
  a key, is accepted, as it was before: PW5101 reads what a materialization depends
  on. A page that shows the key is now refused. One that shows the user is refused
  `cache shared` and `placement build`, and nothing else. It is the first follow-up.
  *(Ended by ADR-0481, 2026-12-30.)*
- A host's function that takes a key and answers a record whose type has a secret
  field gives a page nothing it is refused for, unless it shows that field. PW5001
  had refused such a page for the key, and not one whose function takes no key.
- A page's own signal, `let` or parameter with a predicate's name is the page's to
  PW5049 and the predicate's to its template. That was so before. Such a page is
  not prerendered, since the document decides that. A follow-up.
- A query that uses a secret may still not say `cache shared` itself: PW5001 reads
  every secret that a query's body touches. That was so before. A follow-up.
- **Effects are not followed through a view.** A page placed at `build` that
  streams a query which reads a database is refused (PW5005), and its view with
  the same markup is not. The contract is as it was: it reads no effect there.
  A follow-up.
- A `cache shared` page that shows an organization's value is asked for the
  organization in its `key` (PW5004), and a page takes no `key` (PW5105). That
  was so before, and it is so for a view's and a layout's value now. The other
  repair PW5004 names, making the cache private, is the one that works.

## Acceptance

- `compiler/pw-core/tests/reads_through_calls.rs`: the five ways a page shows a
  query (its own markup, a view, a view in a view, its layout, a view in its
  layout), for a user's, a session's and one that only its body says is the
  session's, are refused `cache shared` and `placement build` in the same words;
  the same five are accepted `cache private`, at `origin`, and for a public query.
  The same five ways for an organization's value (PW5004), for the contract's
  `build`, for a button that sends a session's command, for a secret used and a
  secret answered, and for a predicate. An organization's value and a user's, with
  `cache shared` under a `let`, a `signal`, a query and the view. A tag beside a type, a query and a
  function of its name. An organization's value beside a query that signs with a
  key, and in that query. A record holding a key, made by a materialization's body,
  by a function it calls, and read through a second one, told as the same body in a
  query is; and one that only signs with a key, accepted. What each refusal names,
  beside a view that shows nothing of a reader's, a command and a query that uses a
  secret.
- `scripts/reads_through_calls_mutations.py`: 30 planted bugs, five of them
  ADR-0118's. `scripts/layouts_mutations.py`, `scripts/shared_cache_mutations.py`,
  `scripts/name_binding_mutations.py` and `scripts/holds_mutations.py` plant theirs
  in the new places.
- `docs/evidence/E10/reads-through-calls.txt`, by `just
  e10-reads-through-calls`.
- No program of this repository is told another code, alone or with its folder.
  Two messages name what they had not: R-062's `MyCart`, and the `payments` of
  R-026 as it was in `examples/history`.
