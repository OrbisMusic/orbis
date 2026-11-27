#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-target/debug/orbis}"
if [[ ! -f "$BIN" ]]; then
  echo "orbis binary not found at $BIN — build first with: cargo build -p orbis-cli" >&2
  exit 1
fi

codesign --force --options runtime --sign - --identifier "app.orbis.music" -- "$BIN"
echo "Signed $BIN with identifier app.orbis.music"
