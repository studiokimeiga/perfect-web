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
   of and what they are applied to, at any depth. Its label stays what the value
   is, so `c.name`, `List.length(xs)` and `note(c)` are as they were. A function
   in a record tells nothing: writing it does not call it.
3. **Whoever's text says what a value is answers for it.** `fn note(c: Creds)`
   is read with `c` a `Creds`, and what of it `note` logs is refused there. `fn
   show<T>(x: T)` cannot say what `x` holds, so its caller is told, by what `T`
   stands for in that call. `log.public` is one such.
4. **A function value is told what it may be given** where its own text does not
   say: what the callee says it calls it with (`fn(Creds)`), what stands for `T`
   in `fn(T)`, and what another function given there gives one it is given.
5. **`==` and its like tell what is in both sides**, and so does a call whose
   callee, or a function it is given, compares values of a type it does not say.
6. **A shared cache keeps, and a resume manifest holds, all of a value**, so
   PW5001, PW5004, PW5101, PW5002 and PW5007 ask what is in it. A secret in a
   query's parameter is still a key it uses (ADR-0118).
7. **A read is `query`, `subscription` or `subscribe`**
   (`hir::reads_a_declaration`), for every rule that asks for one.

PW5006 says which type was given whole and where in it the private value is:
"cannot log a whole `Outer` at privacy level `Public`: it holds a
`Secret<Payments>` value in `inner.key`".

## Evidence

- `compiler/pw-core/tests/a_value_given_whole.rs` and
  `subscribe_reads_what_it_names.rs`: each program that is told something has
  beside it one as near as can be that is told nothing.
- `scripts/a_value_given_whole_mutations.py`: 42 mutants.
  `just e14-a-value-given-whole` records both.
- `pw check` says the same of 527 of the repository's 529 programs. The other
  two are R-028 and its old text, which subscribe to an `OrderTracking` that
  nothing declares. R-028 declares it since corpus C41 (`docs/CORPUS.md`).

## Not claimed

- **Every way out.** A public log, a shared cache, a materialization, placement
  and a resume manifest are asked. What an address, a form or a device's store
  may hold of a record is asked by the rules on those, as before.
- **A value whose type the checker does not know** is told nothing of.
- **What a function that is stored or answered gives away**, beyond what the
  change under this one follows through a function value.

## What it costs

- **A generic function that says it logs is given no private record**, whatever
  it logs. `fn on<A>(a: A, g: fn(A) -> ()) !{ log<Public> } { g(a) }` refuses
  `on(c, fn(x) { log.public(x.name) })`: its row is its promise, as ADR-0129 has
  it for a secret itself. Say `a: Creds`, or leave the log to the caller.
- **A comparison of two records is private where any field is**, though the
  first public field may differ.
