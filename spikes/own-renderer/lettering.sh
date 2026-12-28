#!/usr/bin/env bash
# A page in a font of its own (ADR-0466), built for the browser suite into
# `dist-lettering`: `examples/lettering/app.pw`, its stylesheet and the font it
# names, shipped as any app ships them (`pw build --dist --asset`, ADR-0429).
# The browser suite serves it on hosts of its own, one per engine
# (LETTERING_PORTS): no other build of the suite's ships a font, and each keeps
# the policy it has.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$REPO_ROOT/examples/lettering"
cargo run --quiet -p pw-cli --manifest-path "$REPO_ROOT/Cargo.toml" -- build --plain \
  --dist "${PW_OUT:-$REPO_ROOT/spikes/own-renderer/dist-lettering}" "$APP" \
  --asset "$APP/lettering.css=lettering.css" --asset "$APP/blocks.woff=blocks.woff" \
  $([ "${PW_PRODUCTION_ASSETS:-0}" = 1 ] && echo --production)
