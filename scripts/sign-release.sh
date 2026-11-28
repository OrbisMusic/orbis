#!/usr/bin/env bash
# Packages target/release/bundle/Orbis Music.app as Orbis-Music-macos.zip and signs it with minisign.
# Upload BOTH files to the GitHub release; the in-app updater refuses archives without a valid .minisig.
# One-time setup: `brew install minisign && minisign -G` (keep ~/.minisign/minisign.key secret, back it up),
# then paste the `RW...` line of minisign.pub into UPDATE_PUBLIC_KEY in crates/orbis-mcp/src/updater.rs.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT_DIR/target/release/bundle/Orbis Music.app"
OUT="$ROOT_DIR/target/release/bundle/Orbis-Music-macos.zip"

command -v minisign >/dev/null || { echo "minisign not found: brew install minisign" >&2; exit 1; }
[ -d "$APP" ] || { echo "Missing $APP — run: make mac" >&2; exit 1; }

rm -f "$OUT" "$OUT.minisig"
ditto -c -k --keepParent "$APP" "$OUT"
minisign -Sm "$OUT"
echo "Upload to the release: $OUT and $OUT.minisig"
