# The recipe for an attribute its element does not have (ADR-0471). The root
# justfile imports this file, and its settings and variables (`set shell`,
# `PATH`) apply here as there. An evidence recipe is `e14-<name>:`, writes
# `docs/evidence/E14/<name>.txt`, and is planned by the verification run like
# any other (scripts/ci_plan.py reads this file too).

# ADR-0471: every attribute the standard gives an element is taken on it, and
# any other is refused and told what to write (compiler/pw-core/tests/
# attribute_names.rs); and the mutation controls.
e14-attribute-names:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0471 - an attribute is one its element has"; echo; \
       echo "produced by: just e14-attribute-names"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== every attribute, and what one its element does not have is told (compiler/pw-core/tests/attribute_names.rs)"; echo; \
       cargo test --locked -p pw-core --test attribute_names 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/attribute_names_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/attribute_names_mutations.py; \
     } > docs/evidence/E14/attribute-names.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/attribute-names.txt
