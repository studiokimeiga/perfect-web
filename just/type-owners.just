# The recipe for whose a type is (ADR-0483). The root justfile imports this file, and its
# settings and variables (`set shell`, `PATH`) apply here as there. An evidence recipe is
# `e14-<name>:`, writes `docs/evidence/E14/<name>.txt`, and is planned by the verification
# run like any other (scripts/ci_plan.py reads this file too).

# ADR-0483: a text is no one's, whatever query answers one, and what a reader's query
# answers is that reader's, whatever its type (compiler/pw-core/tests/boundary_matrix.rs);
# and the mutation controls.
e14-type-owners:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0483 - what the language declares is no one's"; echo; \
       echo "produced by: just e14-type-owners"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== whose a value is, by its type and by who answers it (compiler/pw-core/tests/boundary_matrix.rs)"; echo; \
       cargo test --locked -p pw-core --test boundary_matrix 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/type_owners_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/type_owners_mutations.py; \
     } > docs/evidence/E14/type-owners.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/type-owners.txt
