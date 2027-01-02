# A value given whole gives what is in it, and `subscribe` is a read

Status: proposed. Date: 2026-12-30. Milestone: E14. Extends
[ADR-0129](ADR-0129-a-values-label-follows-it.md) and "A label is followed to
its fixed point, past an early return and through a function value", whose "Not
claimed" named the first of these.

## Context

**A record with a secret in it is no secret.** Of a `Creds { key:
Secret<Payments>, name: String }`, `c.name` may be logged, so the record's own
label is public. A public log given `c` writes both, and at `7b6f9c17` each of
these checked clean:

- `log.public(c)`, for a parameter `c: Creds`; and a record that holds one, an
  `Option`, a `List`, a case's payload, and `Pair<Creds>`.
- `for x in xs { log.public(x) }`, `List.map(xs, log.public)`, and `show(c)`,
  where `fn show<T>(x: T)` logs what it is given.
- `if a == b { log.public("same") }`, which tells whether two keys are one.
- `opaque type Tok = Secret<Payments>`, logged whole, or as text.
- `cache shared` on a query that answers a `Mine { s: Session<SessionId>, n: Int
  }` or is given one, and a page's handler that sends a `c: Creds` it was given:
  a resume manifest holds all of it. Where the program made the record, the
  label of what it was made of came with it; where only its type says, nothing
  asked.

**`subscribe X(..)` and `subscription X(..)` are one read**, spelled two ways,
and rules on reads knew one or the other. `subscribe Nothing(n)` checked, as did
one of a query, one with too few arguments and one with an argument of another
type. A shared cache could hold what `subscription Mine(n)` read of a session.

## Decision

1. **An opaque type is what it is made of** (`Signatures::label`). `Tok` is a
   payments secret wherever it goes, under every rule that asks.
2. **What is in a value is asked where all of it is given away**
   (`Signatures::inside`): its fields, its cases' payloads, what those are made
   of and what they are applied to, at any depth. Each is read under what its type
   is applied to: a `Scoped<SessionId>` whose field is a `Session<S>` has a
   `Session<SessionId>` in it, which the page of a session may leave its handlers.
   A type made of itself at another type has no end of those. What is in it is found
   all the same, and then it may not be said whose. Its label stays what the value
   is, so `c.name`, `List.length(xs)` and `note(c)` are as they were. A function
   in a record tells nothing: writing it does not call it. Nor does a `T` that no
   part of a record or a case is: a `type Ref<T> = Ref { id: String }` is its
   text. An opaque type holds what it is applied to, whatever it is made of: a
   `Stream<Post>` is a `String`, and a sequence of `Post`s.
   What is known of a type is asked where the whole of it is not: `Ok(c)` holds a
   `Creds`, whatever error it might have been.
3. **Whoever's text says what a value is answers for it.** `fn note(c: Creds)`
   is read with `c` a `Creds`, and what of it `note` logs is refused there. `fn
   show<T>(x: T)` cannot say what `x` holds, so its caller is told, by what `T`
   stands for in that call. `log.public` is one such. A `host` function has no
   text here to answer for it, so its caller is told of all that it is given.
4. **A function value is told what it may be given** where its own text does not
   say: what the callee says it calls it with (`fn(Creds)`), what stands for `T`
   in `fn(T)`, and what another function given there gives one it is given.
5. **`==` and its like tell what is in both sides**, and so does a call whose
   callee compares values of a type it does not say: what its `K` stands for
   there, where it compares `K`s, and everything it is given where that is not
   known. What is the same as `None`, `[]` or `State.Empty` has nothing in it,
   so a `==` with one tells nothing of it.
6. **A shared cache keeps all of a value**, so PW5001, PW5004, PW5101 and PW5002
   ask what is in it. A secret in a query's parameter is still a key it uses
   (ADR-0118). Whose session a `host` function reads, a parameter may say by what it
   is (ADR-0481), and not by who is in it: an order has its buyer. **A parameter in the key covers what it gives, and nothing
   else.** Two readers who give `key t` two tenants have two keys, so what `t:
   Tenant` holds is told apart. Whose value is read beside it is not: with `key
   supplier`, a buyer's own price is served to the next buyer, and the key has to
   say `organization`. An `org: Organization<OrganizationId>` in the key still
   stands for that, as ADR-0128 has it.
7. **A resume manifest holds what a handler reads** of what it captures
   (`resume::capture_paths`), so PW5007 asks what that is and what is in it:
   `c.name` is left for the browser, and `c` is not, nor `c.who`, where `who` is a
   function that reads the key. It names the path, `c.key`.
8. **A read is `query`, `subscription` or `subscribe`**
   (`hir::reads_a_declaration`), for every rule that asks for one; and, for what
   fills a cache, a function named and not called, `List.map(ids, load)`, and one
   read from a value of the type it takes, `cart.total`. One account says what a body
   reads (`check::named_reads`): what a declaration is labelled, what its cache keeps,
   a shared fragment's entry included (ADR-0481), and the cause that a message names.
   `scope` is read in the block of each, as ADR-0480 has it of `subscribe`.

Two types were wrong, and the rules above read them: `x |> f` had the type of
`f`, and `r.load()`, where a field holds `load`, the type of the field.

PW5006 says which type was given whole and where in it the private value is:
"cannot log a whole `Outer` at privacy level `Public`: it holds a
`Secret<Payments>` value in `inner.key`".

## Evidence

- `compiler/pw-core/tests/a_value_given_whole.rs` and
  `subscribe_reads_what_it_names.rs`: each program that is told something has
  beside it one as near as can be that is told nothing.
- `scripts/a_value_given_whole_mutations.py`: 91 mutants.
  `just e14-a-value-given-whole` records both.
- `pw check` says the same of 527 of the repository's 529 programs. The other
  two are R-028 and its old text, which subscribe to an `OrderTracking` that
  nothing declares. R-028 declares it since corpus C41 (`docs/CORPUS.md`).

## Not claimed

- **Every way out.** A public log, a shared cache, a materialization, placement
  and a resume manifest are asked. What an address, a form or a device's store
  may hold of a record is asked by the rules on those, as before.
- **A value whose type the checker does not know** is told nothing of: the
  answer of a local function that does not state one, `fn get(d: Creds) { d }`,
  logged as `log.public(get(c))`.
- **What a `session query` answers in a plain type**, `-> String`, is a session's
  to a cache, and is not to a log, as before.
- **What a `host` function's answer tells** of what is in the values it is given.
  `List.length(xs)` tells nothing of it, and nothing here says which do.
- **Whose tenant a key names.** `key org` of an `Organization<OrganizationId>`
  stands for any tenant's value, the reader's own among them, as before
  (ADR-0128). Only the same of a record that holds one is asked here.
- **What a function that is stored or answered gives away**, beyond what the
  change under this one follows through a function value.

## What it costs

- **A generic function that says it logs is given no private record**, whatever
  it logs. `fn on<A>(a: A, g: fn(A) -> ()) !{ log<Public> } { g(a) }` refuses
  `on(c, fn(x) { log.public(x.name) })`: its row is its promise, as ADR-0129 has
  it for a secret itself. Say `a: Creds`, or leave the log to the caller. So is a
  function written inside another that says no types, where what it logs is made
  of what it is given, if only its length.
- **A comparison of two records is private where any field is**, though the
  first public field may differ. So is one made by a generic function, `same(o,
  None)`, where `o == None` is not.
- **A shared query is judged by everything it reads**, as before (ADR-0118), and
  that now has what is in a record. One that answers the titles of a `List<Post>`
  is refused where a `Post` has its `author: User<UserId>`, though no title is
  anyone's. Read the titles with a query that answers only those. And one that
  reads an `Invoice` with its tenant in it needs `organization` in its key, though
  the tenant it was asked for is there. So does one that is given a tenant's
  record its key leaves out, though it never uses it.
- **So is a shared page.** One that reads a `Row` with a secret in it, and shows
  only the row's name, is refused (PW5001), though the query's own cache is
  private. Have the page read a query that answers only the name.
- **What a handler is told of a page's read** is what calling it makes: of a
  query whose body makes the secret, every field is one, as ADR-0129 has it.
