# Translation validation at the actual SSA boundary (#145)

This follow-up is stacked on #194 so it uses its specification and preservation theorems unchanged. It adds no shipping rules or required checks.

## Why this is different

#194 proves the modeled lowering preserves results and evaluation visits and compares 2,100 executed calls per backend. Here the actual Rust compiler supplies *both* the checked HIR (from the same `Checked` context, by resolved declaration/binder identity) and the emitted Backend IR. The Rust adapter serializes a strict allowlist of typed instructions, preserving their real SSA value IDs, lexical regions, order, block return and parameter positions. It does **not** normalize the instructions, use backend lowering helpers to reconstruct the HIR, or use the source oracle's answers.

Lean checks the emitted values and instruction structure directly. A stack-based projection refuses unknown IDs, reused non-parameter values, duplicate destinations, unused instructions, malformed returns, and region captures. A proof of admission means the projected region is exactly the proved canonical region from #194. The other two theorems then give equal modeled result/trap and equal modeled evaluation visits for **every** model input, not merely for 50 input tuples per function. For each actual compiler output, a kernel-checked `by decide` certificate establishes the premise. Renumbering SSA values is allowed; changing instruction dependencies or evaluation region is not.

This admits a deliberately conservative subset, not every equivalent optimized IR. For instance, CSE, nontrivial captures, other arithmetic, function calls, other source control flow and arbitrary CFGs require new validators. Unrecognized source or target constructs produce an explicit unsupported response. The two source signatures have the same resolved primitive parameter types, but one uses renamed parameters to ensure the bridge uses binder positions, not spelling.

## Evidence

- 42 expressions reused from #194 plus an expression with separately computed left/right operands and a renamed-parameter expression. Every one of these 44 declarations must produce a checked HIR/IR pair and a positive kernel-checked certificate.
- One valid source `if` outside the source fragment and one IR instruction outside the target fragment must be explicitly unsupported.
- Seven otherwise serializable corruptions of real lowered functions must each obtain a **negative** kernel-checked certificate: hoisted right-side arithmetic, swapped branches, wrong input, wrong return, duplicate result/parameter overwrite, reordered arithmetic, unused instruction.
- In a disposable archive of committed HEAD, swap the real compiler's AND arms. It must still build and export 44 HIR/SSA candidates. Lean checks that the designated AND output is rejected and the unaffected OR neighbor is still accepted. A failure to build or an unrelated Lean error is not evidence of detection.

## Exact proof boundary

The theorem is about Lean's normalized SSA projection and the original model semantics. It is **not yet** a theorem relating that normalization to an independent instruction-by-instruction raw SSA interpreter, proving the Rust HIR/IR serializer faithful, establishing production checker soundness, or proving the Wasm/JS encoders correct. #194 supplies finite independent execution evidence for the last boundary, not a universal encoder theorem. The Rust adapter and the upstream parser, binder/type resolution and declaration identity are trusted boundaries of this experiment. Source names can never be interpolated into Lean terms; only controlled constructor names, typed literals and IDs are serialized.

Next: prove normalization preserves an independently specified raw SSA interpreter's result and instruction trace, then validate more HIR/IR nodes (with explicit unsupported coverage) and finally connect to backend artifacts. Do not claim full compiler verification or globally optimal code from this result.

## Reproduce

With the same pinned Lean version as #194 and the repo Rust toolchain:

```sh
bash research/verification/short-circuit-ssa/check.sh proof
bash research/verification/short-circuit-ssa/check.sh
just preflight
```

Ordinary Cargo workspace tests check the actual exporter and its unsupported boundaries, without requiring Lean; only the targeted workflow checks the generated certificates.
