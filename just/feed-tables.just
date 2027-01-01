# ADR-0456: the feed over tables it declares: a deployment's first rows and the
# feed's own rules on memory and on PostgreSQL, a record literal held to its
# type, the feed's five browser specs on it in memory and on PostgreSQL, then its own
# two on hosts that no other spec counts the events of, and the mutation controls. It needs a throwaway PostgreSQL database.
e14-feed-tables:
    @if [ -z "${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}" ]; then \
       echo "e14-feed-tables: refused, it needs PW_TABLES_DATABASE_URL, a throwaway PostgreSQL database"; \
       exit 1; \
     fi
    @most="$(psql "${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}" -Atc 'SHOW max_connections' 2>/dev/null || true)"; \
     if [ -n "$most" ] && [ "$most" -lt 300 ]; then \
       echo "e14-feed-tables: refused, its fifteen hosts need a PostgreSQL of max_connections = 300, and this one takes $most"; \
       exit 1; \
     fi
    @BUILD_ONLY=1 bash spikes/own-renderer/run.sh > /dev/null
    @bash spikes/own-renderer/feed-tables.sh > /dev/null
    @cargo build --quiet --locked -p pw-dev-server
    @mkdir -p docs/evidence/E14
    @export PW_TABLES_DATABASE_URL="${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}"; \
     { echo "ADR-0456 - the feed over tables it declares"; echo; \
       echo "produced by: just e14-feed-tables"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo "node: $(node --version)"; \
       echo "playwright: $(cd spikes/own-renderer && pnpm exec playwright --version)"; \
       echo "postgres: $(psql "$PW_TABLES_DATABASE_URL" -Atc 'SHOW server_version' 2>/dev/null || echo 'unknown (psql is not on PATH)')"; echo; \
       echo "== the host, on memory and on PostgreSQL (tests/first_rows.rs, tests/feed_tables.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::first_rows:: tests::feed_tables:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== a record literal is held to its type (compiler/pw-core/tests/qualified_records.rs)"; echo; \
       cargo test --locked -p pw-core --test qualified_records 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the feed's specs in three engines on PostgreSQL (playwright.tables.config.mjs)"; echo; \
       PW_E2E_TABLES_APP=feed bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs e2e/ --reporter=line; \
       PW_E2E_TABLES_APP=feed bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs e2e-tables/feed --reporter=line; \
       echo; echo "== and in memory"; echo; \
       PW_E2E_TABLES_APP=feed PW_TABLES_DATABASE_URL= bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs e2e/ --reporter=line; \
       PW_E2E_TABLES_APP=feed PW_TABLES_DATABASE_URL= bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.tables.config.mjs e2e-tables/feed --reporter=line; \
       echo; echo "== mutation controls (scripts/feed_tables_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/feed_tables_mutations.py; \
     } > docs/evidence/E14/feed-tables.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/feed-tables.txt
    @grep -E "^test result|passed|failed|mutants killed|panicked at" docs/evidence/E14/feed-tables.txt
