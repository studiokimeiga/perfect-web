# ADR-0459: `pw new NAME` writes an app that checks, is formatted and builds,
# outside the repository, and writes over nothing. Its tests, run against the
# binary, and the mutation controls.
e14-new-app:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0459 - an app to start from"; echo; \
       echo "produced by: just e14-new-app"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== pw new (compiler/pw-cli/tests/new.rs)"; echo; \
       cargo test --locked -p pw-cli --test new 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/new_app_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/new_app_mutations.py; \
     } > docs/evidence/E14/new-app.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/new-app.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/new-app.txt

# The app that `pw new` writes, served by the development server: the one test of
# them that needs `pw-dev-server`, which this builds.
e14-new-app-served:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0459 - an app to start from, served"; echo; \
       echo "produced by: just e14-new-app-served"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       cargo build --quiet --locked -p pw-dev-server; \
       cargo test --locked -p pw-cli --test new -- --ignored 2>&1 | grep -E '^(test |test result)|panicked at'; \
     } > docs/evidence/E14/new-app-served.txt
    @grep -E "^test result|panicked at" docs/evidence/E14/new-app-served.txt
