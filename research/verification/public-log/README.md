# Public-log noninterference (research, #145)

This experiment follows [ADR-0129](../../../docs/DECISIONS/ADR-0129-a-values-label-follows-it.md) and the public logging obligation in charter §7.8. It is independent of short-circuit lowering (#194), runtime/asset work and operator authorization. No shipping rule or merge gate changes.

## Model and theorem

A two-observation-level projection of Pleris's restriction-set lattice: a value is public iff every contributing restriction set is empty. This is **not** a total ordering of actual Pleris labels; only the public observer is modeled. The private input abstracts one session-labelled equality, with arbitrary Boolean results. Expressions are literals, a public input, a private input and a conditional value. Commands are no-ops, logging a Boolean, conditional execution and sequencing; all terminate and have no effects except the log. The observable is the ordered list of log records, including how many are emitted.

The checker admits a log only where both its argument and its enclosing control context are public. Public input is held fixed and private input varies. The theorem `noninterference` states for **every** model command accepted at public control, and **all** pairs of private inputs, the observable trace is identical. `publicValue` proves the analogous statement for every expression with a public label. `quiet` covers a nonpublic control context. Concrete counterexamples demonstrate explicit content, implicit content and implicit presence leaks. No timing, resource, storage, termination, private audience, authorization, declassification, exceptions, arbitrary host calls, or compiled runtime semantics are modeled.

## Connecting to the implementation

The specification renders 119 distinct Pleris programs (60 accepted, 59 refused) with two session-labelled parameters and one public Boolean. The production checker must agree with the specification; a negative case must report PW5006 and no other diagnostic in the generated file. A positive case must check clean. The test intentionally does not require a maximally permissive checker; labels conservatively track all branches even when the result could be equal. A checked-in corpus permits ordinary workspace testing without Lean. The Lean job regenerates the fixture byte for byte, checks the theorem interfaces and requires no axioms.

Three faults in the actual checker are injected only into an archived scratch copy: admitting session-valued log arguments, dropping the condition's label from an if value, and dropping the sink's enclosing condition. Each control must cause a named false acceptance of an actual generated Pleris program, after evaluating the entire corpus. A broken build or unrelated rejection is not a kill. The model's matching finite decisions are evidence of **conformance**, not a proof of the implementation.

## Reproduce

Use the pinned Lean 4.22.0 and repo Rust toolchain (as in the independent short-circuit experiment).

```sh
bash research/verification/public-log/check.sh
cargo test --locked -p pw-core --test formal_public_log -- --nocapture
python3 research/verification/public-log/mutations.py
just preflight
```

The next link would be a proof or independently checked certificate connecting a checked production expression and enclosing control context to the model. This should explicitly fail on unsupported syntax, account for resolution (including declared effects), and distinguish rejection, acceptance and unsupported. The database-write sink remains explicitly untracked in ADR-0129; cache key binding, host authorization and runtime privacy require separate obligations and counterexamples. Do not treat this experiment as full compiler/whole-app noninterference or claim the storage gap is repaired.
