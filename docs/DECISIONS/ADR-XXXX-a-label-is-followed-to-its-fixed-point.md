# A label is followed to its fixed point, past an early return and through a function value

Status: proposed. Date: 2026-12-29. Milestone: E14. Corrects the checker
under [ADR-0129](ADR-0129-a-values-label-follows-it.md); extends
[ADR-0252](ADR-0252-a-value-returned-early-carries-its-label.md) from a
caller to what follows the `return`. Experiment for
[#145](https://github.com/studiokimeiga/perfect-web/issues/145).

## Context

ADR-0129 says a value's label follows it, and a sink is told by being
reached. At `7b6f9c17` each of these checked clean, with `token` a secret.
(`log.public` itself writes nothing yet: its body is `()`. A program's own
`host` function whose row says `log<Public>` writes, and is read alike.)

- **The rounds stopped at eight.** A binding's label is found in rounds, since
  one may read another. After eight the labels were taken as they were. A
  secret that took eight turns of a loop to reach the log was public.
- **A binding kept the first label it was given.** `"{s}{t}"` was a session's
  in the first round. That a later round found a secret in `t` was dropped, so
  PW5003 let the secret into the page.
- **A `return` told nothing.** `if token == token { return () }` and then
  `log.public("no")`: the line says which way the secret went. ADR-0252 joined
  what an early `return` tells into the value a caller gets, not into what
  follows it. Nor did a `?` on a public value, tried only where a secret
  says; nor either of them in a loop, to its next turn; nor before a page's
  `view`, whose absence the reader sees.
- **A function value's own `return` and `?` were not in what it makes.**
- **A sink was a call written to a declaration's name.** The same function
  bound (`let f = show`), handed on (`List.map(tokens, show)`), piped to
  (`"{token}" |> log.public`), held by a record, answered by a helper, read as
  a member (`note.tell`, a call by ADR-0048) or asked as a query was none.
  ADR-0078 leaves effects off function types on purpose, so nothing else said
  so.
- **What a callee gives a function was not asked.** `with_key(fn(k)
  log.public(k))`, where `with_key` reads the secret itself; and
  `List.fold`, which gives a function its own last answer.
- **Only the first effect with an argument was read, and only a written row.**
  A helper with `!{ log<Private>, log<Public> }`, or with no row, was no sink.
- **In module `t`, a binding `t` was the module.** `t.with_it(f)` gave `f`
  nothing that `t` held.
- **A page's canonical address** (`<link rel="canonical" href={Word(key)}>`)
  and the payload a `match` takes out of a case that declares a
  `Secret<..>` carried nothing.

## Decision

1. **Rounds run until one finds nothing**, and each joins. The restrictions
   a program can name are finite and a label only grows, so they end.
2. **What leaving early tells, everything after it carries**: the conditions
   of each `return`, and of each `?` with what was tried, in the rest of its
   block, in every block around it, in a later argument and in a loop's next
   turn (`labels::under`). A function value's own way out leaves it alone, and
   is in what it makes. PW5003 asks what decided that markup is rendered, as
   PW5006 asks it of a log.
3. **What calling a value may do is followed as labels are**
   (`labels::Function`): whether it may log publicly, what it gives a function
   it is given, whether it may give it one that logs, and what decided that it
   was the function called. One for each binding, for what calling each
   declaration does and for what it answers, found in the same rounds.
4. **Everything that is a call is read in one place** (`Labels::site`): a
   call, a bare pipe, a member read, a query or a command asked. So is
   everything a public log is told (`Labels::sinks`).
5. **A function's answer comes back to it where its callee could give it
   back.** A callee may read an answer of a type it names, so that decides
   whether the function is called again, and may be any argument of it. One of
   a type parameter it cannot read, and hands only to a parameter whose type
   mentions it: `List.fold`'s `fn(A, T) -> A` is given its answer as its
   first, and `List.map`'s `fn(T) -> U` never.
6. **A declaration logs publicly if its body does**, whatever its row says
   first or leaves out. A function whose *written* row says so is given
   nothing private, since its row is its promise to its callers. Where only
   the body says so, and for a query or a command, a caller is refused for an
   argument that reaches the log or decides it (`Summaries::reach`).
7. **A binding carries what its own type says** beside what it is given, and
   an address carries its arguments.
8. **A resource's clauses are followed as ADR-0251 has them.** What its
   `acquire` and its `release` do is its own work, a function that its
   `acquire` makes is its answer, and is what its `release` is given. A
   `return` in a clause of a resource that a component holds gives that
   clause's value, so it decides nothing after the clause; a `?` there does.

PW5006 and PW5003 report these as they report the rest. No code is new.

**Not chosen:** effects on function types, which ADR-0078 decided against. A
rule that refuses to bind a logging function at all, which would refuse
`List.map(names, show)` over public names. A summary of each argument's path
through every callee: 6 does it for a helper's own log and no further, so some
harmless calls are refused (below).

## Acceptance

- **`compiler/pw-core/tests/labels_fixed_point.rs`, 20 tests**, each
  with neighbours that must stay clean. The 18 of decisions 1 to 7 fail at
  `7b6f9c17`.
- **`scripts/label_fixed_point_mutations.py`, 70 mutants**, which
  `just e14-label-fixed-point` runs and writes to
  `docs/evidence/E14/label-fixed-point.txt`. That file is not committed yet:
  it is to be fetched from a run of CI's, and until then a merge cites the
  run (ADR-0281).
- **A theorem.** [`Labels.lean`](../../research/verification/labels/README.md)
  proves, with no axioms, that a program accepted by rules 1 and 2 logs the
  same whatever its secrets are, **if both runs come to an end**, for a
  language of bindings, assignments, branches, loops, `return`, `?` and logs.
- **The compiler answers as the proved checker does** on 8,192 generated
  programs (`labels_model.rs` in `pw-core`), and both backends log what the
  model says on 4,608 runs each (`labels_model.rs` in `pw-conformance`). At
  `7b6f9c17` the compiler accepted 496 of the 2,579 that are shown to leak.
- **No program of the repository is judged differently**: 529, checked by the
  compiler of `7b6f9c17` and by this one.
- Mutants of earlier scripts are anchored where their code now is.

An independent review of a first version found ten ways past it and three
harmless programs it refused. A second, of this one, generated 69,650
programs of functions, loops and function values, and ran each on four
secrets: all 32,022 that told one were refused. What either found is a test
here, or is listed below.

## Not claimed

- **That the compiler is proved.** The theorem is about the model, and the
  corpus ties the two on finite programs. Its programs have one restriction and
  three statements, so it does not see two of the defects above: a compiler
  that stops at eight rounds, or keeps a binding's first label, agrees with it
  everywhere. Those two, and decisions 3 to 8, are held by tests and mutants.
- **That every leak through a function value is found.** The cases tested are.
- **A run that stops.** An overflow, a division by zero or a recursion with no
  end that a secret decides stops the run, and a log after it is missing.
- **An assignment inside a function value** to a binding around it, and **a
  module's own `let`**. `pw check` accepts both and follows neither. No build
  runs them: it refuses the first (ADR-0051) and any function that reads the
  second. Whoever builds either must follow it here first.
- **What crosses from one view or handler to another.** Three programs build,
  here and at `7b6f9c17`, and log what is a user's own: a view whose handler
  logs what it was passed (`<V x={me} />`); a module's `signal` that one
  handler sets and another logs; and a handler written inside
  `{#if me == "x"}`, which can run only if it held. Labels are followed
  through a body and the functions it calls. These need the same of views.
- **A record that holds a secret, logged whole.** `log.public(load())` is
  accepted where `load` makes a `Creds { key: Secret<..> }`, and
  `log.public(load().key)` is not.
- **Storage and time**, as ADR-0129 has them.

## What it costs

- **Harmless programs refused.** No program of the repository is. Each of
  these is, and was not at `7b6f9c17`:
  - A callee given a private value beside two functions is taken to give the
    value to both, though it gives it only to the quiet one. One given a
    callback that takes nothing is taken to call it because of the value.
  - A record is taken to do what any function it holds does, and what a helper
    makes of a private value to have been chosen by it.
  - A logger handed to `List.map` over private values, though it logs only a
    constant; and one handed to `List.filter` whose answer a secret decides,
    though every item is asked.
  - A helper with a function nested in it is taken to log all it is given.
  - A function whose written row says `log<Public>` and logs only a constant
    is refused a secret. It was before, where that was its row's first effect
    with an argument.
- **Time.** `pw check` on the seven largest programs takes 1.00 to 1.14 times
  as long. A round reads the whole body, so a chain of 800 assignments, each
  read by the next turn, takes 800 rounds and 8 seconds.

## Questions for the integrator

- `KNOWN_LIMITATIONS.md` says of ADR-0129 that a function value called
  elsewhere does not carry "the conditions of where it is called". For a
  public log it now does. Proposed: "a function value's *writes* are not told
  where it is called", and a line for a run that stops.
- Which record of a proof should `just` hold? No recipe has Lean. This follows
  #194: a workflow of its own, which no merge waits for.
- #195 proves the same property for expressions and branches over session
  values, and adds its own corpus and controls. This passes its 119 programs
  and leaves its three anchors in place, so either may merge first. Should one
  model hold both?
