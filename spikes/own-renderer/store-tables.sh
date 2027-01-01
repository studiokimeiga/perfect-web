#!/usr/bin/env bash
# The store over tables it declares (`examples/store-tables`, ADR-0457), built into
# `dist-store-tables`: its pages are the store's own (`examples/store`), and what they
# read and write is its tables', with no Rust layer of its own.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$REPO_ROOT"
cargo run --quiet -p pw-cli --manifest-path "$REPO_ROOT/Cargo.toml" -- build --plain \
  --dist "${PW_OUT:-$REPO_ROOT/spikes/own-renderer/dist-store-tables}" \
  examples/domain.pw examples/lib/Events.pw examples/store/*.pw examples/store-tables/*.pw
