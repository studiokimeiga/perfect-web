# Actual JavaScript artifact translation validation

Stacked on #198, #197, #196, #194 (#145). The Rust test exports the actual
pure ES modules from the same checked input units as the HIR/SSA certificates.
The production encoder is not changed. There is no new shipping dependency or
mandatory gate.

**What is checked.** Lean consumes the complete module as an explicit list of ASCII bytes, including its
component header, parameter IDs, exact reviewed arithmetic prelude, every
statement and region yield, return, and EOF. The decoder refuses imports,
extra code, malformed names, unknown operators, wrong helper code and
unsupported formatting. It cannot use expected HIR or SSA to generate code.
The admission check requires equality of the decoded parameters and ordered
structured instructions with the real compiler SSA certificate. The theorem
composes with #198: for every modeled environment, the decoded program's
register execution equals the source result or overflow trap. The 44 actual
modules instantiate this theorem individually. The audit admits only the
previously audited standard Lean logical axioms; no custom or admitted ones.

**Independent evidence.** Eight mutations of actual module bytes check wrong
operand, return, condition, comparison, region yield, modified arithmetic
helper, extra statement and missing helper. Some must decode successfully yet
fail equality; malformed or unsupported modules must fail decoding. Node
runs precisely the certified module bytes (SHA-256 bound), using 338 inputs
per module, crossing both signed-i64 and Number/BigInt boundaries. Expected
results are generated from the source interpreter in Lean. A separate real
JS-encoder mutant emits the left addition operand twice. It must compile,
emit all modules, leave actual HIR/SSA certificates byte-identical, produce
a decodable changed Case1 that Lean rejects, and preserve an accepted Case0.
A failed build or missing artifact cannot pass this control.

**Remaining trust boundary.** This is NOT a formal ECMAScript implementation.
The decoder gives the closed JS syntax an abstract register semantics, under
the assumptions that its checked helper, Number/BigInt operations, lexical
scopes and the JavaScript engine behave accordingly. The exact helper is
pinned and exercised at the numeric boundaries, but its floating-point
rounding and ECMAScript semantics are not proved. The Rust HIR/SSA projection
and Python byte-list transport remain trusted (the latter uses ASCII byte
identity and no normalizing transformations); component identity and linkage
beyond these standalone pure modules, all other JS syntax, actual Wasm bytes
and production runtime guarantees remain outside the theorem. A valid change
to helper text or formatting may require a reviewed decoder update. No claims
of complete compiler correctness or globally optimal code follow.

```sh
bash research/verification/short-circuit-js-artifact/check.sh proof
bash research/verification/short-circuit-js-artifact/check.sh
```
