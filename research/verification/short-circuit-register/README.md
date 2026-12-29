# Register-file SSA semantics for the short-circuit certificate

Stacked on #197, #196 and #194. The register interpreter retains values, reads
by numeric register ID without consuming it, gives each selected branch its
parent register file, discards branch-private assignments when it yields, and
propagates eager failure. It is a functional model of a register file, not
the production engine or a claim about its implementation complexity.

**Register soundness.** The proof invariant relates only the live symbolic
values and parameters to concrete register bindings. Arbitrary dead or parent
registers are permitted. A successful validator reservation implies freshness;
the monotonicity theorem shows that globally reserved IDs remain reserved
through both arms. Writes do not clobber live/parameter bindings. The
continuation proof handles a failed computed value using the already verified
linear interpreter. Admitted execution then equals source evaluation for
every modeled input, and agrees with the previously proved linear execution.

**Controls.** Nine Lean examples check computed-value reuse, branch capture,
scope escape, dead arithmetic traps, and selected/unselected branches. The
register semantics can execute some programs that the linear certificate
still conservatively rejects; this proof does **not** expand admission.
The existing actual Rust HIR/SSA export produces 44 certificates, whose exact
terms instantiate the new universal theorem. The checks accept only the
standard Lean axioms already audited in #197 (propext, Quot.sound, or a
subset explicitly listed by the audit); no custom axioms or admitted proofs.

**Boundary.** These are the projected structured short-circuit instructions,
not general backend IR. The Rust adapter remains trusted. No theorem yet
connects an actual JS or Wasm artifact to this semantics; no arbitrary CFG,
arithmetic or runtime correctness, security, or performance guarantee is
claimed. Source visit/trace equivalence remains the separate #194 model.
No changes to production code or existing gates.

```sh
bash research/verification/short-circuit-register/check.sh proof
bash research/verification/short-circuit-register/check.sh
```
