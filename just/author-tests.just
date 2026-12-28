# Recipes for the tests an app's author writes (ADR-0465). The root justfile
# imports this file, and its settings and variables (`set shell`, `PATH`)
# apply here as there. An evidence recipe is `e14-<name>:`, writes
# `docs/evidence/E14/<name>.txt`, and is planned by the verification run like
# any other (scripts/ci_plan.py reads this file too).

# ADR-0465: `test "..." { expect a == b }` and `pw test`: what the parser and
# the checker hold a test to, what each run tells and how it ends, one run of
# the example app as an author makes it, and the mutation controls.
e14-author-tests:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0465 - the tests an app's author writes"; echo; \
       echo "produced by: just e14-author-tests"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== the words, read (compiler/pw-syntax/src/grammar.rs)"; echo; \
       cargo test --locked -p pw-syntax --lib test 2>&1 | grep -E '^(test .*(a_test|test_and_expect|named_test|named_expect|an_expect)|test result)|panicked at'; \
       echo; echo "== the rules, PW71xx (compiler/pw-core/tests/author_tests.rs)"; echo; \
       cargo test --locked -p pw-core --test author_tests 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the runner (runtime/pw-test)"; echo; \
       cargo test --locked -p pw-test 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the command, through the binaries (compiler/pw-cli/tests/author_tests.rs)"; echo; \
       cargo test --locked -p pw-cli --test author_tests 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== pw test examples/tested"; echo; \
       cargo build --quiet --locked -p pw-cli -p pw-test; \
       code=0; cargo run --quiet --locked -p pw-cli -- test --plain examples/tested || code=$?; echo "(exit $code)"; \
       echo; echo "== mutation controls (scripts/author_tests_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/author_tests_mutations.py; \
     } > docs/evidence/E14/author-tests.txt
    @grep -E "^test result|passed$|mutants killed|panicked at" docs/evidence/E14/author-tests.txt
