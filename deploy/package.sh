#!/usr/bin/env bash
# **One release of a Pleris program** (ADR-0447): the host, the program built
# for production, and what sets a machine up for them, in one file.
#
#   deploy/package.sh OUT.tar.gz SOURCE...      each a `.pw` file or a folder
#
# It is built from a commit, on the kind of machine it will run on (Ubuntu
# 26.04, x86_64): a release says which commit, and nothing else built it.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${1:?usage: deploy/package.sh OUT.tar.gz SOURCE...}"
shift
[ "$#" -gt 0 ] || { echo "package.sh: no sources" >&2; exit 2; }
if [ -n "$(git -C "$ROOT" status --porcelain)" ]; then
  echo "package.sh: the tree has changes no commit holds; a release is a commit" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
RELEASE="$WORK/release"
mkdir "$RELEASE"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
cargo build --quiet --locked --release --manifest-path "$ROOT/Cargo.toml" -p pw-dev-server -p pw-cli
"$TARGET/release/pw" build --plain --production --dist "$RELEASE/site" "$@"
install -m 0755 "$TARGET/release/pw-dev-server" "$RELEASE/pleris-host"
install -m 0755 "$TARGET/release/pleris-operate" "$RELEASE/pleris-operate"
cp -R "$ROOT/deploy/machine" "$RELEASE/machine"
git -C "$ROOT" rev-parse HEAD > "$RELEASE/commit"
# The same commit packs to the same bytes, in the same folder of the same kind
# of machine: the host's binary holds the folder it was compiled in.
WHEN="$(git -C "$ROOT" log -1 --format=%ct)"
tar -C "$RELEASE" --sort=name --mtime="@$WHEN" --owner=0 --group=0 --numeric-owner \
  --mode='u+rwX,go+rX,go-w' -cf - . | gzip -n > "$OUT"
echo "package.sh: $OUT, of $(cat "$RELEASE/commit")"
