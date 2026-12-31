#!/usr/bin/env bash
# The feed over tables it declares (`examples/feed-tables`, ADR-0456), built into
# `dist-feed-tables` as `feed.sh` builds the feed: its pages are the feed's, and its
# data is its tables', with no Rust layer of its own. `playwright.tables.config.mjs`
# serves it, in memory and on PostgreSQL, for the feed's own specs.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cargo run --quiet -p pw-cli --manifest-path "$REPO_ROOT/Cargo.toml" -- build --plain \
  --dist "${PW_OUT:-$REPO_ROOT/spikes/own-renderer/dist-feed-tables}" "$REPO_ROOT/examples/feed-tables"
