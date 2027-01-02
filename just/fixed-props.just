# The recipe for a view given a value the source fixes (ADR-0482). The root justfile
# imports this file, and its settings and variables (`set shell`, `PATH`) apply here as
# there. An evidence recipe is `e14-<name>:`, writes `docs/evidence/E14/<name>.txt`, and
# is planned by the verification run like any other (scripts/ci_plan.py reads this file
# too).

# ADR-0482: `<Stepper label="Tea" from={2} wide />`. What is built is the view's markup
# with each value written in it (compiler/pw-core/tests/fixed_props.rs); both renderers
# give a handler what it captures of them (runtime/pw-render/tests/properties.rs,
# spikes/own-renderer/renderer-agreement.test.mjs); a page of such views in three engines
# (spikes/own-renderer/e2e/stepper.spec.mjs); and the mutation controls.
e14-fixed-props:
    @BUILD_ONLY=1 bash spikes/own-renderer/run.sh > /dev/null
    @bash spikes/own-renderer/rows.sh > /dev/null
    @bash spikes/own-renderer/row-events.sh > /dev/null
    @cargo build --quiet --locked -p pw-dev-server -p pw-render-oracle
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0482 - a view may be given a value the source fixes"; echo; \
       echo "produced by: just e14-fixed-props"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo "node: $(node --version)"; \
       echo "playwright: $(cd spikes/own-renderer && pnpm exec playwright --version)"; echo; \
       echo "== what is built, and what is refused (compiler/pw-core/tests/fixed_props.rs)"; echo; \
       cargo test --locked -p pw-core --test fixed_props 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== what the server writes for a handler (runtime/pw-render/tests/properties.rs)"; echo; \
       cargo test --locked -p pw-render --test properties what_the_source_fixes 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the two renderers, asked the same (renderer-agreement.test.mjs)"; echo; \
       node --test --test-reporter=spec spikes/own-renderer/renderer-agreement.test.mjs; \
       echo; echo "== a page of steppers, in three engines (e2e/stepper.spec.mjs)"; echo; \
       bash scripts/run_suite.sh -- pnpm exec playwright test e2e/stepper.spec.mjs --reporter=line; \
       echo; echo "== mutation controls (scripts/fixed_props_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/fixed_props_mutations.py; \
     } > docs/evidence/E14/fixed-props.txt
    @grep -E "^test result|mutants killed|panicked at|^ℹ (pass|fail)|^ +[0-9]+ (passed|failed)" docs/evidence/E14/fixed-props.txt
