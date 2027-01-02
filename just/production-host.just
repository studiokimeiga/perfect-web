# The production host's recipes (ADR-0396). The root justfile imports this file,
# and its settings and variables (`set shell`, `PATH`) apply here as there. An
# evidence recipe is `e14-<name>:`, writes `docs/evidence/E14/<name>.txt`, and is
# planned by the verification run like any other (scripts/ci_plan.py reads this
# file too).

# What a production deployment refuses, and what it serves: the routes no
# program may declare (the compiler's tests); each refusal and each route (the
# server's), with a command where no one signs in on each database layer; the
# binary as a process, given a deployment's environment; and the mutation
# controls. Refused without a throwaway database, where each test uses a schema
# of its own and drops it.
e14-production-host:
    @if [ -z "${PW_TABLES_DATABASE_URL:-${PW_STORE_DATABASE_URL:-${PW_FEED_DATABASE_URL:-}}}" ]; then \
       echo "e14-production-host: refused, it needs PW_TABLES_DATABASE_URL (or PW_STORE_DATABASE_URL), a throwaway PostgreSQL database"; \
       exit 1; \
     fi
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0396 - what a production deployment refuses, and what it serves"; echo; \
       echo "produced by: just e14-production-host"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== routes no program may declare (compiler/pw-core/tests/reserved_routes.rs)"; echo; \
       cargo test --locked -p pw-core --test reserved_routes 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== what it refuses and serves (tests::production_host::)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::production_host:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the binary as a process (spikes/own-renderer/server/tests/production.rs)"; echo; \
       cargo test --locked -p pw-dev-server --test production 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/production_host_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/production_host_mutations.py; \
     } > docs/evidence/E14/production-host.txt
    @# A test's words may hold where this checkout is, which is nobody's business.
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/production-host.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/production-host.txt

# A host takes what it can hold, and ends when it is told (ADR-0446): how many
# connections, what each kind leaves to the others, a reader who takes nothing;
# the binary as a process, full, told to stop with a page, a poll and a press
# open, and told twice; what its log says of a request; and the mutation
# controls.
e14-host-stays-up:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0446 - a host takes what it can hold, and ends when it is told"; echo; \
       echo "produced by: just e14-host-stays-up"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== what it counts and waits for (tests::host_stays_up::)"; echo; \
       cargo test --locked -p pw-dev-server --bin pw-dev-server -- tests::host_stays_up:: 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== the binary as a process (spikes/own-renderer/server/tests/production.rs)"; echo; \
       cargo test --locked -p pw-dev-server --test production 2>&1 | grep -E '^(test |test result)|panicked at'; \
       echo; echo "== mutation controls (scripts/host_stays_up_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/host_stays_up_mutations.py; \
     } > docs/evidence/E14/host-stays-up.txt
    @grep -E "^test result|mutants killed|panicked at" docs/evidence/E14/host-stays-up.txt

# What a host keeps for its readers has an end (ADR-0460): of its sessions'
# commands, its documents and its uploads; a trace's events; what one reader may
# ask of the proxy; and the mutation controls of both.
e14-kept-bounded:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0460 - what a host keeps for its readers has an end"; echo; \
       echo "produced by: just e14-kept-bounded"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== what the host keeps, and the mutation controls (scripts/kept_bounded_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/kept_bounded_mutations.py; \
       echo; echo "== what one reader may ask of the proxy (scripts/machine_limits_mutations.py)"; echo; \
       python3 scripts/machine_limits_mutations.py; \
     } > docs/evidence/E14/kept-bounded.txt
    @grep -E "^test result|mutants killed|panicked at|SURVIVED" docs/evidence/E14/kept-bounded.txt

# A machine set up, and released to (ADR-0447), but for the machine itself, which
# `.github/workflows/machine.yml` tries on one of GitHub's: its scripts, with
# the machine's programs played; what the host does for it; and the mutation
# controls.
e14-host-packaging:
    @mkdir -p docs/evidence/E14
    @{ echo "ADR-0447 - a release put on a machine, and taken back"; echo; \
       echo "produced by: just e14-host-packaging"; \
       echo "commit: $(git rev-parse HEAD)$(git diff --quiet HEAD -- . ':(exclude)docs/evidence' ':(exclude)spikes/own-renderer/store-ir.json' || echo ' + uncommitted changes')"; \
       echo "rust: $(rustc --version)"; echo; \
       echo "== the machine's scripts (scripts/tests/test_machine_scripts.py)"; echo; \
       python3 -m unittest -v scripts/tests/test_machine_scripts.py 2>&1 | grep -E ' \.\.\. |^Ran |^OK|^FAILED'; \
       echo; echo "== what the host does for it, and the mutation controls (scripts/host_packaging_mutations.py)"; echo; \
       CARGO_INCREMENTAL=0 python3 scripts/host_packaging_mutations.py; \
     } > docs/evidence/E14/host-packaging.txt
    @perl -pi -e 's{\Q$ENV{PWD}\E}{.}g' docs/evidence/E14/host-packaging.txt
    @grep -E "^Ran |^OK|^FAILED|mutants killed|panicked at" docs/evidence/E14/host-packaging.txt
