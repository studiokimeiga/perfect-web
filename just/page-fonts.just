# The page fonts' recipe (a page may load a font its own build ships, ADR-0466).
# The root justfile imports this file, and its settings and variables
# (`set shell`, `PATH`) apply here as there.

# ADR-0466: a page may load a font its own build ships. The font is what its
# script makes; what the policy allows, with one and without; a page shown in
# it, in three engines, and its controls; and the mutation controls.
e14-page-fonts:
    @python3 scripts/make_blocks_font.py --check
    @BUILD_ONLY=1 bash spikes/own-renderer/run.sh > /dev/null
    @bash spikes/own-renderer/lettering.sh > /dev/null
    @cargo build --quiet --locked -p pw-dev-server
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0466 - a page may load a font its own build ships"; echo; \
       echo "produced by: just e14-page-fonts"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo "node: $(node --version)"; \
       echo "playwright: $(cd spikes/own-renderer && pnpm exec playwright --version)"; echo; \
       echo "== what a page's policy allows (csp::, tests::page_policy::)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- csp:: tests::page_policy:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== a page in its build's font, in three engines (e2e/lettering.spec.mjs)"; echo; \
       bash scripts/run_suite.sh -- pnpm exec playwright test e2e/lettering.spec.mjs --reporter=line; \
       echo; echo "== mutation controls (scripts/page_fonts_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/page_fonts_mutations.py; \
     } > docs/evidence/E14/page-fonts.txt
    @grep -E "^test result|passed|mutants killed|panicked at" docs/evidence/E14/page-fonts.txt
