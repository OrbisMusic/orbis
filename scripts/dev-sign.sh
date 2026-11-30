#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-target/debug/orbis}"
DEV_APP="${2:-}"
ENTITLEMENTS="$(dirname "$0")/orbis.entitlements"
if [[ ! -f "$BIN" ]]; then
  echo "orbis binary not found at $BIN — build first with: cargo build -p orbis-cli" >&2
  exit 1
fi

codesign --force --options runtime --entitlements "$ENTITLEMENTS" --sign - --identifier "app.orbis.music" -- "$BIN"
echo "Signed $BIN with identifier app.orbis.music"

# Optional minimal dev bundle: a bare executable makes macOS title the app menu "orbis";
# launching from inside a .app makes it read CFBundleName ("Orbis") instead.
if [[ -n "$DEV_APP" ]]; then
  mkdir -p "$DEV_APP/Contents/MacOS"
  cp -c -f "$BIN" "$DEV_APP/Contents/MacOS/orbis" 2>/dev/null || cp -f "$BIN" "$DEV_APP/Contents/MacOS/orbis"
  cat > "$DEV_APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>orbis</string>
  <key>CFBundleIdentifier</key><string>app.orbis.music</string>
  <key>CFBundleName</key><string>Orbis</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
  codesign --force --options runtime --entitlements "$ENTITLEMENTS" --sign - --identifier "app.orbis.music" -- "$DEV_APP"
  echo "Wrapped $BIN in $DEV_APP"
fi
