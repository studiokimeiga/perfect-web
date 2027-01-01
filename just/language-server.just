# ADR-0459: `pw lsp` says in an editor what `pw check` says. The server spoken to
# as an editor speaks to it, its parts, one server beside a first check of every
# program of the guide and the corpus, and the mutation controls.
e14-language-server:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0459 - what an editor is told"; echo; \
       echo "produced by: just e14-language-server"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== the server, as an editor speaks to it (compiler/pw-cli/tests/lsp.rs)"; echo; \
       cargo test --locked -p pw-cli --test lsp 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== its parts, and beside a first check (compiler/pw-cli/src/lsp)"; echo; \
       cargo test --locked -p pw-cli --bin pw -- lsp:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/language_server_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/language_server_mutations.py; \
     } > docs/evidence/E14/language-server.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/language-server.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/language-server.txt
