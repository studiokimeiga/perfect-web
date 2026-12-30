# ADR-0455: what a test makes one operation meet, by its key and for one
# session, on memory (and on PostgreSQL where PW_TABLES_DATABASE_URL is set),
# and the mutation controls.
e14-operation-faults:
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0455 - what a test makes one operation meet"; echo; \
       echo "produced by: just e14-operation-faults"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; \
       echo "PostgreSQL: $([ -n "${PW_TABLES_DATABASE_URL:-}" ] && echo asked || echo 'not asked: PW_TABLES_DATABASE_URL is not set')"; echo; \
       echo "== the host (tests/operation_faults.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::operation_faults:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/operation_faults_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/operation_faults_mutations.py; \
     } > docs/evidence/E14/operation-faults.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/operation-faults.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/operation-faults.txt
