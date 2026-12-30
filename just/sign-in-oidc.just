# Sign-in through an OpenID provider at its own origin (ADR-0450): the
# adapter's tests against the standards' examples and a provider of the tests'
# own, the flow in three engines, and the mutation controls.
e14-sign-in-oidc:
    @BUILD_ONLY=1 bash spikes/own-renderer/run.sh > /dev/null
    @bash spikes/own-renderer/feed.sh > /dev/null
    @cargo build --quiet --locked -p pw-dev-server -p kiokun-server
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0450 - a deployment signs its readers in through its OpenID provider"; echo; \
       echo "produced by: just e14-sign-in-oidc"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo "node: $(node --version)"; \
       echo "playwright: $(cd spikes/own-renderer && pnpm exec playwright --version)"; echo; \
       echo "== the server (oidc.rs, tests/sign_in_oidc.rs)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- oidc:: sign_in_oidc:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the flow in three engines (e2e/sign-in-oidc.spec.mjs)"; echo; \
       bash scripts/run_suite.sh -- pnpm exec playwright test e2e/sign-in-oidc.spec.mjs --reporter=line; \
       echo; echo "== mutation controls (scripts/sign_in_oidc_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/sign_in_oidc_mutations.py; \
     } > docs/evidence/E14/sign-in-oidc.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/sign-in-oidc.txt
    @grep -E "^test result|passed|mutants killed|panicked at" docs/evidence/E14/sign-in-oidc.txt
