# ADR-0459: `pw check DIR` checks a whole app, which its project file names. Its
# tests, run against the binary, and the mutation controls.
e14-project-file:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0459 - which files are a program"; echo; \
       echo "produced by: just e14-project-file"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== a directory, and its project file (compiler/pw-cli/tests/project.rs)"; echo; \
       cargo test --locked -p pw-cli --test project 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/project_file_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/project_file_mutations.py; \
     } > docs/evidence/E14/project-file.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/project-file.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/project-file.txt
