# The recipe for what a habit from JavaScript is written as (ADR-0463). The
# root justfile imports this file, and its settings and variables (`set shell`,
# `PATH`) apply here as there. An evidence recipe is `e14-<name>:`, writes
# `docs/evidence/E14/<name>.txt`, and is planned by the verification run like
# any other (scripts/ci_plan.py reads this file too).

# ADR-0463: what a refusal says to write instead of `const`, `fetch(..)` or
# `onClick={..}`. Each habit prints its help, and what the help says compiles
# (compiler/pw-core/tests/habits.rs); and the mutation controls.
e14-habits:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0463 - a habit is told what it is written as"; echo; \
       echo "produced by: just e14-habits"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== every habit, and what its help says to write (compiler/pw-core/tests/habits.rs)"; echo; \
       cargo test --locked -p pw-core --test habits 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/habits_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/habits_mutations.py; \
     } > docs/evidence/E14/habits.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/habits.txt
