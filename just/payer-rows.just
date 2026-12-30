# ADR-0451: what a payment settles is written as the reader who began it, and an
# account names its handle. The compiler's rule, the host on memory (and on
# PostgreSQL where PW_TABLES_DATABASE_URL is set), and the mutation controls.
e14-payer-rows:
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0451 - what a payment settles is its payer's, and an account names its handle"; echo; \
       echo "produced by: just e14-payer-rows"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; \
       echo "PostgreSQL: $([ -n "${PW_TABLES_DATABASE_URL:-}" ] && echo asked || echo 'not asked: PW_TABLES_DATABASE_URL is not set')"; echo; \
       echo "== the rule (compiler/pw-core/tests/table_owners.rs)"; echo; \
       cargo test --locked -p pw-core --test table_owners -- pw6920 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the host (tests/owned_payer.rs, notifications.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::owned_payer:: notifications::tests:: tests::tables::a_run_on_a_readers 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/payer_rows_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/payer_rows_mutations.py; \
     } > docs/evidence/E14/payer-rows.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/payer-rows.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/payer-rows.txt
