# ADR-0485: a result with nothing in it is built, shown, sent and tested

**Date:** 2026-12-31. **Status:** accepted. Amends ADR-0042 and ADR-0465; completes ADR-0058's
list of what a handler sends.

## Question

A command that answers only whether it was done returns `Result<Unit, E>`, and says so with
`Ok(())`. What does that compile to?

## What it was

Nothing. WIT writes such a side with no payload, `result<_, string>`, and the backend took `()`
for a payload the case does not have:

```text
error: [PW6601] `t.cc`: blocked upstream: `cc` builds `Ok` with a payload its type does not
have, or without one it does
```

The checker accepted the program, and the guide's own examples match on `Result<Unit, E>`.
There is no other way to write the value, so a program had to answer an `Int` it did not mean.
Each place past the component had a refusal of its own:

| where | what it said |
|---|---|
| `{#match sent}{:Ok(_)}` in a page | 503, "`ok` has no payload to bind" |
| `save(Ok(()))` in a handler | PW6601, "a command parameter a browser cannot send" |
| `expect done() == Ok(())` in a test | `NOT RUN`, "a `()` has no form a component can hand its host" |

## Decision

**`()` in a result is no payload, everywhere a result is.**

1. **In a component**, `Ok(())` and `Err(())` are their cases alone. `Ok(x)` in a `match` binds
   `x` to `()`, so `Ok(x)` can be written again.
2. **In the browser**, the case is `{ "$case": "ok" }`, with no `value`: in a signal and its first
   value, in what a page computes, in what a handler captures, and in what it sends. The host
   already read one so, and still refuses a `value` the case has no place for.
3. **In a page**, `{:Ok(_)}` and `{:Ok(x)}` show their arm. `x` is `()`, which has no text form
   and no truth, and PW0609 says so where it is shown or tested.
4. **A handler that captures such an `x` is refused by the build**: "`x`, which is `()`: write
   `()` in its place". A page has no value to carry for it.
5. **A test compares one.** `()` alone, or anywhere else in what is compared, is still `NOT RUN`.

## Not claimed

- **`Option<Unit>` does not compile.** WIT has no form for it, and a `Bool` says the same. The
  refusal's words, "an `if` whose component type nothing fixes", do not say so yet.
- **`()` in a list, a record or a declared case** has no component form, as before.
- **`==` on a result in a function** does not compile, for any result (ADR-0043).

## Evidence

- `a_result_with_nothing_in_it_is_built_and_matched` (`pw-conformance`): five queries over `n` from
  -2 to 5, against a model: built, returned through `?`, matched, in a record and in a list, on
  either side.
- Four queries of the same kind in the differential between a component and its JavaScript module.
- `a_result_with_nothing_in_it_is_read_by_its_case`: what a browser sends, read by the host.
- `a_case_with_nothing_in_it_is_read_and_sent`, `a_first_value_with_nothing_in_it_is_its_case`,
  `a_case_with_no_payload_binds_nothing`, and the two renderers' agreement over generated values.
- `a_result_with_nothing_in_it_is_compared`, through `pw test`.
- Planted bugs in `sum_type_mutations.py`, `handler_mutations.py`, `signals_mutations.py`,
  `template_match_mutations.py`, `author_tests_mutations.py` and `browser_renderer_mutations.py`.
