# The recipe for a declaration's clauses, read wherever they are written
# (ADR-0473). The root justfile imports this file, and its settings and variables
# (`set shell`, `PATH`) apply here as there. An evidence recipe is `e14-<name>:`,
# writes `docs/evidence/E14/<name>.txt`, and is planned by the verification run
# like any other (scripts/ci_plan.py reads this file too).

# ADR-0473: a clause before the brace, first in it, or after any line of it is
# read, and judged as one (compiler/pw-core/tests/every_clause.rs); and the
# mutation controls.
e14-every-clause:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0473 - every clause of a declaration is read"; echo; \
       echo "produced by: just e14-every-clause"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== a clause in each place, of each kind of declaration (compiler/pw-core/tests/every_clause.rs)"; echo; \
       cargo test --locked -p pw-core --test every_clause 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/every_clause_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/every_clause_mutations.py; \
     } > docs/evidence/E14/every-clause.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/every-clause.txt
