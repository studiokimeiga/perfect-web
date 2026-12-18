#!/usr/bin/env bash
# Install only into a disposable directory. No package scripts or repo manifests.
set -euo pipefail
cd "$(dirname "$0")"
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

# Recreate the pinned npm dependency tree, including the @typescript/old alias.
package() {
    local directory="$tools/node_modules/$1"
    fetch "https://registry.npmjs.org/$2" "$tools/package.tgz"
    test "$(openssl dgst -sha512 -binary "$tools/package.tgz" | openssl base64 -A)" = "$3" || {
        echo "Unexpected package digest for $1" >&2
        exit 1
    }
    mkdir -p "$directory"
    tar -xzf "$tools/package.tgz" --strip-components=1 -C "$directory"
}

package tla tla/-/tla-0.0.22.tgz \
    'uQfnqeSJRuQrx47RytYnSRiyPpDk0AaV0y92c1+YB8H1eFX+PufhAMy5bCsnuogHrEtKE10LThpQFSq4l+pRKg=='
package @typescript/typescript6 @typescript/typescript6/-/typescript6-6.0.2.tgz \
    'mbCddXd+jm7hfx7w2YU64/Av4/NqqeG3GoRZgxPcgoTxYjhrcfJRw9ULch71SS4G+Q3bOXFhRvPqjguN0Hyp5w=='
package @typescript/old typescript/-/typescript-6.0.3.tgz \
    'y2TvuxSZPDyQakkFRPZHKFm+KKVqIisdg9/CZwm9ftvKXLP8NRWj38/ODjNbr43SsoXqNuAisEf1GdCxqWcdBw=='

java -version
node --version
python3 compare.py "$tools/tla2tools.jar" "$tools/node_modules/tla/dist/cli.js" "$@"
