# The recipe for markup that is a value, and a line of a view that is no markup
# (ADR-0472). The root justfile imports this file, and its settings and variables
# (`set shell`, `PATH`) apply here as there. An evidence recipe is `e14-<name>:`,
# writes `docs/evidence/E14/<name>.txt`, and is planned by the verification run
# like any other (scripts/ci_plan.py reads this file too).

# ADR-0472: markup in an `if`, a `match`, a list or a `let` is refused and told
# its block, and so is a line of a view that is shown nowhere (compiler/pw-core/
# tests/markup_place.rs); and the mutation controls.
e14-markup-place:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0472 - markup is a line of its view"; echo; \
       echo "produced by: just e14-markup-place"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== where markup may stand, and what is told of it elsewhere (compiler/pw-core/tests/markup_place.rs)"; echo; \
       cargo test --locked -p pw-core --test markup_place 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/markup_place_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/markup_place_mutations.py; \
     } > docs/evidence/E14/markup-place.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/markup-place.txt
