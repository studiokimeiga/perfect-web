#!/usr/bin/env bash
# The app the guide's lessons end with: the notes in `examples/notes`, which
# `docs/guide/learn.md` builds a step at a time, built for the browser suite
# into `dist-notes`, as `guestbook.sh` builds the tutorial's app. One file: a
# table, a query, two commands and a page, no data layer of its own.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cargo run --quiet -p pw-cli --manifest-path "$REPO_ROOT/Cargo.toml" -- build --plain \
  --dist "${PW_OUT:-$REPO_ROOT/spikes/own-renderer/dist-notes}" "$REPO_ROOT/examples/notes"
