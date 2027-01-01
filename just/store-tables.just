# ADR-0457: the store over tables it declares, its pages the store's own: its rules on
# memory and on PostgreSQL, what a text is in another case, the store's ten browser
# specs on it in memory and on PostgreSQL, and the mutation controls. It needs a
# throwaway PostgreSQL database.
e14-store-tables:
    @if [ -z "${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}" ]; then \
       echo "e14-store-tables: refused, it needs PW_TABLES_DATABASE_URL, a throwaway PostgreSQL database"; \
       exit 1; \
     fi
    @most="$(psql "${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}" -Atc 'SHOW max_connections' 2>/dev/null || true)"; \
     if [ -n "$most" ] && [ "$most" -lt 300 ]; then \
       echo "e14-store-tables: refused, its hosts need a PostgreSQL of max_connections = 300, and this one takes $most"; \
       exit 1; \
     fi
    @BUILD_ONLY=1 bash spikes/own-renderer/run.sh > /dev/null
    @bash spikes/own-renderer/store-tables.sh > /dev/null
    @cargo build --quiet --locked -p pw-dev-server
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0457 - the store over tables it declares"; echo; \
       echo "produced by: just e14-store-tables"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo "node: $(node --version)"; \
       echo "playwright: $(cd spikes/own-renderer && pnpm exec playwright --version)"; \
       echo "postgres: $(psql "$PW_TABLES_DATABASE_URL" -Atc 'SHOW server_version' 2>/dev/null || echo 'unknown (psql is not on PATH)')"; echo; \
       echo "== the host, on memory and on PostgreSQL (tests/store_tables.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::store_tables:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== a text in another case (case_mapping.rs, of the compiler and of what it builds)"; echo; \
       cargo test --locked -p pw-core --test case_mapping 2>&1 | grep -E '^(test |test result)|panicked at'; \
       cargo test --locked -p pw-conformance --test case_mapping 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== a clock set on by a test (pw-resource)"; echo; \
       cargo test --locked -p pw-resource --test concurrency_regressions 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the store's specs in three engines on PostgreSQL (playwright.tables.config.mjs)"; echo; \
       PW_E2E_TABLES_APP=store bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs --reporter=line; \
       echo; echo "== and in memory"; echo; \
       PW_E2E_TABLES_APP=store PW_TABLES_DATABASE_URL= bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs --reporter=line; \
       echo; echo "== mutation controls (scripts/store_tables_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/store_tables_mutations.py; \
     } > docs/evidence/E14/store-tables.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/store-tables.txt
    @grep -E "^test result|passed|failed|mutants killed|panicked at" docs/evidence/E14/store-tables.txt
