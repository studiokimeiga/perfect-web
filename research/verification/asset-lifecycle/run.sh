#!/usr/bin/env bash
# Build only in a disposable directory, with no production dependency changes.
set -euo pipefail
cd "$(dirname "$0")"
experiment="$PWD"
tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT

fetch() {
    curl --proto '=https' --proto-redir '=https' --fail --silent --show-error \
        --location --retry 2 --max-time 90 "$1" -o "$2"
}

fetch https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar "$tools/tla2tools.jar"
digest=b6cd3c359d6b9f5ee8af6699fb8e0e87606cbbff644954fbe79fd8f4b68da6f7
if [[ $(openssl dgst -sha256 -r "$tools/tla2tools.jar" | cut -d' ' -f1) != "$digest" ]]; then
    echo "Unexpected TLC jar" >&2
    exit 1
fi

# Latest upstream GitHub release on 2026-12-19 was still tla@0.0.22.
# Fetch the full immutable commit that closes #2114, including the lockfile.
revision=9f854231847081260d692e3e407ce68eb5159cdd
src="$tools/tla-ts"
git init -q "$src"
git -C "$src" -c fetch.fsckObjects=true fetch --depth=1 \
    https://github.com/aidenybai/tla-ts.git "$revision"
git -C "$src" checkout --detach FETCH_HEAD
test "$(git -C "$src" rev-parse HEAD)" = "$revision"
git -C "$src" fsck --full
test -z "$(git -C "$src" status --porcelain)"
echo "TLA-ts source $revision"
openssl dgst -sha256 "$src/pnpm-lock.yaml" "$experiment/instrument_typed.py"
java -version
node --version
bun --version
test "$(node --version)" = v26.15.1
test "$(bun --version)" = 1.5.0
uname -a

# Verify the locked dependency graph and tarball integrity via pnpm; do not
# execute arbitrary dependency lifecycle scripts. The explicit build is the
# command from the pinned upstream package.json.
(
    cd "$src"
    # pnpm can select a version from the current packageManager field.
    # Check inside the pinned upstream checkout, never the Pleris workspace.
    export npm_config_manage_package_manager_versions=false
    pnpm --version
    test "$(pnpm --version)" = 10.12.1
    pnpm install --frozen-lockfile --ignore-scripts --verify-store-integrity
    git diff --exit-code
    python3 "$experiment/instrument_typed.py" "$src"
    git diff --check
    git diff --stat
    pnpm --filter tla run build
    test -f packages/tla-ts/dist/cli.js
    openssl dgst -sha256 packages/tla-ts/dist/cli.js
)

python3 compare.py "$tools/tla2tools.jar" "$src/packages/tla-ts/dist/cli.js" "$@"
