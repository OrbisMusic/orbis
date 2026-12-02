#!/usr/bin/env bash
# Packages target/release/bundle/Orbis Music.app as Orbis-Music-macos.zip and signs it with minisign.
# Upload BOTH files to the GitHub release; the in-app updater refuses archives without a valid .minisig.
# One-time setup: `brew install minisign && minisign -G` (keep ~/.minisign/minisign.key secret, back it up),
# then paste the `RW...` line of minisign.pub into UPDATE_PUBLIC_KEY in crates/orbis-mcp/src/updater.rs.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT_DIR/target/release/bundle/Orbis Music.app"
OUT="$ROOT_DIR/target/release/bundle/Orbis-Music-macos.zip"
# Same version source as bundle-macos.sh; the updater checks this trusted comment so a signature can't be replayed on another version.
VERSION="$(sed -n 's/^## \[\{0,1\}v\{0,1\}\([0-9][0-9]*\.[0-9][0-9]*\.[0-9A-Za-z.-]*\)\].*/\1/p; s/^## v\{0,1\}\([0-9][0-9]*\.[0-9][0-9]*\.[0-9A-Za-z.-]*\).*/\1/p' "$ROOT_DIR/CHANGELOG.md" | head -n1)"
[ -n "$VERSION" ] || { echo "No version heading in CHANGELOG.md" >&2; exit 1; }

command -v minisign >/dev/null || { echo "minisign not found: brew install minisign" >&2; exit 1; }
[ -d "$APP" ] || { echo "Missing $APP — run: just mac" >&2; exit 1; }

rm -f "$OUT" "$OUT.minisig"
ditto -c -k --keepParent "$APP" "$OUT"
minisign -Sm "$OUT" -t "orbis-music $VERSION"
echo "Upload to the release: $OUT and $OUT.minisig"
