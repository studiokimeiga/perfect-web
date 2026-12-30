# ADR-0453: what a guest set going follows them to their account. The host on
# memory and on PostgreSQL (PW_TABLES_DATABASE_URL, a throwaway database), and
# the mutation controls, which refuse to run without one.
e14-guests-work:
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0453 - what a guest set going follows them to their account"; echo; \
       echo "produced by: just e14-guests-work"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; \
       echo "PostgreSQL: $([ -n "${PW_TABLES_DATABASE_URL:-}" ] && echo asked || echo 'not asked: PW_TABLES_DATABASE_URL is not set')"; echo; \
       echo "== the host (tests/guests_work.rs, owned_payer.rs, owned_clock.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::guests_work:: tests::owned_payer:: tests::owned_clock:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/guests_work_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/guests_work_mutations.py; \
     } > docs/evidence/E14/guests-work.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/guests-work.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/guests-work.txt
