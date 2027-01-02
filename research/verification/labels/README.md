# Does an accepted program keep a secret out of its public log?

Experiment for [#145](https://github.com/studiokimeiga/perfect-web/issues/145).
[ADR-0129](../../../docs/DECISIONS/ADR-0129-a-values-label-follows-it.md)
gives the label rules. The ADR titled
[A label is followed to its fixed point](../../../docs/DECISIONS/ADR-XXXX-a-label-is-followed-to-its-fixed-point.md)
corrects them.

```
if k == 0 { return () }     // k is a secret
log.public("7")             // the reader learns whether k is 0
```

On master at `7b6f9c17` this program was accepted.

## Reproduce from the repository root

```sh
bash research/verification/labels/check.sh
cargo test --locked -p pw-core --test labels_model -- --nocapture
cargo test --locked -p pw-conformance --test labels_model -- --nocapture
```

The first command needs Lean 4.22.0 without extra packages. The other two use
the committed corpus, Rust and Node.

## Which question each check answers

1. **Theorem.** [Labels.lean](Labels.lean) defines a small language, what its
   programs do, and a checker with the compiler's label rules. `accepted`
   says: take a program the checker accepts, and two starting stores that
   agree on everything but the inputs whose labels keep them from a reader.
   If both runs come to an end, that reader's log is the same in both. It
   holds for every program of the language and every set of restrictions, and
   its proof uses no axioms.
2. **What the old rules missed.** Two examples in the same file, decided by
   Lean's kernel: a checker that stops after eight rounds and looks at the
   logs alone accepts a loop that logs a secret, and the program above logs
   differently for two secrets. The checker refuses both.
3. **Is the compiler's checker the proved one?** The model writes
   [cases.tsv](cases.tsv): each program of three statements from a list of
   16, alone and in a loop, 8,192 in all, with its answer. The
   [checker's test](../../../compiler/pw-core/tests/labels_model.rs) asks the
   compiler of each.
4. **Is the language's meaning the compiler's?** The
   [conformance test](../../../compiler/pw-conformance/tests/labels_model.rs)
   compiles each program of two statements to a component and to a JavaScript
   module, and runs both on nine pairs of inputs: 4,608 runs on each. What a
   program would log, it answers as a `String`.

| | accepted | refused |
|---|---|---|
| The model, of 8,192 programs | 4,919 | 3,273: 2,579 shown to leak on three secrets, 694 not |
| The compiler | the same 4,919 | the same 3,273 |
| The compiler at `7b6f9c17` | 5,448: 496 of them shown to leak | 2,744 |

The 694 are the price of deciding without running. In some the assignment
that carries the secret is overwritten before the log.

## What this does not say

- **A run that stops tells.** `let m = k + 1` overflows for one secret and
  not for others, and a log after it is then missing. So may a division by
  zero, or a recursion with no end. The theorem speaks of two runs that come
  to an end. `overflows` in the model is accepted, and the compiler accepts
  the same program.
- **How long a run takes** is not in the model.
- **Not in the model:** calls and their summaries, function values, `match`,
  markup, queries, tables, handlers. The compiler's rules for them are held
  by tests, not by this theorem.
- **The corpus is small.** Its programs have one restriction and three
  statements. A compiler that stops after eight rounds, or keeps the first
  label a binding was given, still agrees with every row; the compiler's own
  tests hold those two.
- **The corpus is finite.** The parser, name resolution, the Rust checker,
  both backends, Wasmtime and Node agree with the model on these programs.
  Nothing is proved about them.
