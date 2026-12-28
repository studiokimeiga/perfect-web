# ADR-0454: an operator's command is asked for on the host's own machine. The
# compiler's rule, the engine's, the host on memory (and on PostgreSQL where
# PW_TABLES_DATABASE_URL is set), two processes, and the mutation controls.
e14-operator:
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0454 - an operator's command is asked for on the host's own machine"; echo; \
       echo "produced by: just e14-operator"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; \
       echo "PostgreSQL: $([ -n "${PW_TABLES_DATABASE_URL:-}" ] && echo asked || echo 'not asked: PW_TABLES_DATABASE_URL is not set')"; echo; \
       echo "== the rule (compiler/pw-core/tests/invoked_by.rs)"; echo; \
       cargo test --locked -p pw-core --test invoked_by 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the engine (runtime/pw-host)"; echo; \
       cargo test --locked -p pw-host --features engine --lib -- identity_role_tests table_owners::tests 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the host (tests/operators.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::operators:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== two processes (tests/production.rs)"; echo; \
       cargo test --locked -p pw-dev-server --test production -- operator 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/operator_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/operator_mutations.py; \
     } > docs/evidence/E14/operator.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/operator.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/operator.txt
