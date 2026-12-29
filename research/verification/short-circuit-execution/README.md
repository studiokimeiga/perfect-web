# Execution soundness of admitted linear SSA

Follow-up to #196 (itself stacked on #194). This experiment proposes a universal simulation theorem, not additional shipping language behavior.

- `Raw.execute` is a concrete eager interpreter of the **projected linear SSA subset**, using typed values, actual value IDs, checked signed arithmetic, and branch-local register frames. It does not consult the source, lower, normalize, project or validate. It consumes computed registers in stack order; parameters may be read repeatedly. This is a restriction to the validator's linear fragment, not a general register-map interpreter.
- `normalizationSound` relates an arbitrary successful symbolic normalization to the concrete interpreter result, including traps in intermediate values, general input environments and nested branches. `projectSound` specializes the invariant to initial execution. `admittedExecution` composes that result with the validator and the existing source-lowering correctness theorem.
- The Rust exporter in #196 supplies actual checked HIR and emitted SSA certificates; the Python instantiator preserves those exact three arguments and generates 44 universally quantified execution theorems. No sample input environments or expected Boolean values appear in their premises. The workflow checks the theorem interfaces and an exact axiom allowlist: no axiom dependencies, or precisely Lean's standard propositional extensionality (`propext`) and quotient soundness (`Quot.sound`). These two were observed in the proof's simplification lemmas. The gate rejects `sorryAx`, custom axioms, `Classical.choice`, and any other dependencies. Unlike #194 and #196, this is **not** an axiom-free proof.
- Eight kernel-checked concrete result and attempted-instruction-trace examples distinguish both short-circuit directions and actual overflow. The raw trace is **not** the modeled source observation trace, and there is no universal theorem about it yet.

## Remaining trust

The statement concerns the independently defined concrete semantics of the admitted projected linear SSA fragment. Raw execution is not the production engine. The Rust HIR/SSA adapter, actual Pleris language semantics outside this model, the full register/CFG execution semantics, browser and Wasm backends, and runtime are still unproved. Structural consumption and failed reads are restricted to the admitted subset. No claim of complete compiler verification, safe arbitrary PRs, or optimal performance follows. The next proof should relate the concrete fragment to ordinary register-map SSA execution (including actual branch-region and trap semantics), then validate backend artifacts.

## Reproduce

Use Lean 4.22.0 and the pinned repository Rust toolchain.

```sh
bash research/verification/short-circuit-execution/check.sh proof
bash research/verification/short-circuit-execution/check.sh
```
