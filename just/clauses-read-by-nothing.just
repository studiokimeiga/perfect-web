# The recipe for a clause that nothing reads, and for what a page says of itself
# (ADR-0480). The root justfile imports this file, and its settings and variables
# (`set shell`, `PATH`) apply here as there. An evidence recipe is `e14-<name>:`,
# writes `docs/evidence/E14/<name>.txt`, and is planned by the verification run
# like any other (scripts/ci_plan.py reads this file too).

# ADR-0480: a clause in a block that reads none is told whose it is, and a page
# shows nothing more private than its `privacy` says
# (compiler/pw-core/tests/clauses_read_by_nothing.rs); and the mutation controls.
e14-clauses-read-by-nothing:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0480 - a clause that nothing reads is told"; echo; \
       echo "produced by: just e14-clauses-read-by-nothing"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== a clause in each block that reads none, and what a page says of itself (compiler/pw-core/tests/clauses_read_by_nothing.rs)"; echo; \
       cargo test --locked -p pw-core --test clauses_read_by_nothing 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/clauses_read_by_nothing_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/clauses_read_by_nothing_mutations.py; \
     } > docs/evidence/E14/clauses-read-by-nothing.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/clauses-read-by-nothing.txt
