# Recipes for pleris.dev. What it says is measured is the head-to-head's
# record, as the instrument wrote and judged it (ADR-0408); what its lessons
# show is the compiler's own answer, which a reader's browser gives again
# (ADR-0452). The root justfile imports this file, and its settings and
# variables (`set shell`, `PATH`) apply here as there. An evidence recipe is
# `e14-<name>:`, writes `docs/evidence/E14/<name>.txt`, and is planned by the
# verification run like any other (scripts/ci_plan.py reads this file too).

# The compiler as a browser runs it, which the site's build runs and serves.
site-compiler:
    @cargo build --quiet --locked -p pw-playground --target wasm32-unknown-unknown --profile browser

# The site, built into site/dist and served on this machine with the headers
# Cloudflare will send.
site: site-compiler
    @node site/build.mjs
    @node site/serve.mjs

# The compiler a browser runs, held to `pw check`'s words; the site's tests,
# the whole site built from the committed record among them; the lessons in
# three engines; and the mutation controls.
e14-site:
    @mkdir -p docs/evidence/E14
    @cargo build --quiet --locked -p pw-playground --target wasm32-unknown-unknown --profile browser
    @{ echo "pleris.dev - its measured rows are the head-to-head's record, and its lessons the compiler's own answers"; echo; \
       echo "produced by: just e14-site"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "node: $(node --version)"; echo; \
       echo "== the compiler a browser runs (compiler/pw-playground)"; echo; \
       cargo test --locked -p pw-playground 2>&1 | grep -E '^test ' || echo "FAIL: pw-playground's tests"; \
       echo; echo "== the site's tests (site/build.test.mjs)"; echo; \
       node --test site/build.test.mjs > "${TMPDIR:-/tmp}/e14-site-tests.txt" 2>&1 \
         || echo "FAIL: the site's tests"; \
       grep -E '^(# (tests|pass|fail) |not ok )' "${TMPDIR:-/tmp}/e14-site-tests.txt"; \
       echo; echo "== the lessons in three engines (spikes/own-renderer/e2e-site)"; echo; \
       node site/build.mjs | sed 's| in /.*||'; \
       bash scripts/run_suite.sh -- pnpm exec playwright test --config playwright.site.config.mjs --reporter=line; \
       echo; echo "== mutation controls (scripts/site_mutations.py)"; echo; \
       python3 scripts/site_mutations.py || echo "FAIL: the mutation controls"; \
     } > docs/evidence/E14/site.txt
    @grep -E "^# (pass|fail) |passed|mutants killed|^FAIL|^not ok|FAILED" docs/evidence/E14/site.txt
    @! grep -qE "^FAIL|^not ok|FAILED" docs/evidence/E14/site.txt
