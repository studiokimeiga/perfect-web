# Does short-circuit lowering preserve values and overflow?

Experiment for [#145](https://github.com/studiokimeiga/perfect-web/issues/145).
[ADR-0039](../../../docs/DECISIONS/ADR-0039-pure-computation.md) defines logical
operators. [ADR-0044](../../../docs/DECISIONS/ADR-0044-pure-computation-in-javascript.md)
makes both encoders share one lowering. Move an addition above the wrong
branch and both encoders can give the same wrong answer.

At `x = 9223372036854775807`, let the right operand be `(x + 1) > x`.

| Source | flag false | flag true |
|---|---|---|
| flag & right | false | Int overflow |
| flag \| right | Int overflow | true |
| right & flag | Int overflow | Int overflow |
| right \| flag | Int overflow | Int overflow |

At one less than that maximum, the right operand is true.

## Reproduce from the repository root

```sh
bash research/verification/short-circuit/check.sh
cargo test --locked -p pw-conformance --test javascript short_circuit -- --nocapture
python3 research/verification/short-circuit/eager.py
```

The first command needs Lean 4.22.0 ([Apache-2.0](https://github.com/leanprover/lean4/blob/v4.22.0/LICENSE))
without extra packages. The [workflow](../../../.github/workflows/short-circuit.yml)
checks the [Linux release archive](https://github.com/leanprover/lean4/releases/tag/v4.22.0)
against its SHA-256. The regular Cargo test uses only the fixture, Rust
and Node. The last command uses **committed HEAD** even in a dirty checkout.
It needs Git, tar, Python 3 and room for a temporary Cargo build.

## Which question each check answers

1. **Model.** [ShortCircuit.lean](ShortCircuit.lean) defines typed expressions,
   a source interpreter and a translation into conditional regions. For
   every expression in the grammar and every environment, the translated
   model returns the same Boolean or trap. The proof is by induction on
   logical expressions. Both sides share integer and comparison semantics.
   A second theorem preserves the ordered sequence of flag reads and
   comparisons, including repeated and skipped operands. Boolean literals
   cost zero. This cost model says nothing about elapsed time or machine
   instructions. The audit checks both statements and their axiom dependencies
   in a clean directory.
2. **Source oracle.** The interpreter emits [cases.tsv](cases.tsv). The
   first 50 rows are both flags crossed with five values for each integer
   (minimum, −1, 0, maximum − 1, maximum). The next 42 rows each give an
   expression and its answers in input order. T and F are values, ! is
   Int overflow. Regeneration must match byte for byte. Review changes
   to both the specification and the answers together.
3. **Execution.** The [test](../../../compiler/pw-conformance/tests/javascript/short_circuit.rs)
   compiles each expression as a Pleris query. Wasmtime and Node must agree
   with each other and the source oracle on 2,100 calls each, including 418
   named overflows. A missing output, a different trap or an engine error fails.
4. **Sensitivity.** [eager.py](eager.py) requires a passing baseline, then
   mutates [the real lowering](../../../compiler/pw-core/src/backend/lower.rs)
   separately for each operator. A kill requires a failed assertion after
   both engines agree, plus the predicted spurious overflow on a skipped
   branch. A missing anchor, build error, skipped test or unrelated panic
   fails the experiment.

## Trust and remaining work

The proof assumes Lean's kernel and the build environment. It covers the
modeled transformation. The printer, parser, Rust lowering, SSA use, encoders,
argument and result conversions, Wasmtime and Node are exercised on finite
examples and remain outside the theorem. Effects, optimizations, cache keys
and database behavior are outside this model. The experiment changes no
shipping dependencies or merge requirements.

Next, compare the checked source tree with the actual emitted regions on
this fragment. Reject moved computations, swapped branches and wrong value
references. Report unsupported nodes separately. Measure what that checker
catches beyond the corpus and what it costs before making it required.
