# The recipe for a fragment that is kept for everyone (ADR-0481). The root justfile
# imports this file, and its settings and variables (`set shell`, `PATH`) apply here
# as there. An evidence recipe is `e14-<name>:`, writes `docs/evidence/E14/<name>.txt`,
# and is planned by the verification run like any other (scripts/ci_plan.py reads this
# file too).

# ADR-0481: a materialization that is `partition public` keeps no one reader's value,
# whatever its body reads it by (compiler/pw-core/tests/shared_fragment.rs); and the
# mutation controls.
e14-shared-fragment:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0481 - a shared fragment keeps no one reader's value"; echo; \
       echo "produced by: just e14-shared-fragment"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== what a shared fragment is told that it keeps (compiler/pw-core/tests/shared_fragment.rs)"; echo; \
       cargo test --locked -p pw-core --test shared_fragment 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/shared_fragment_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/shared_fragment_mutations.py; \
     } > docs/evidence/E14/shared-fragment.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/shared-fragment.txt
