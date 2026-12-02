#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="Orbis Music"
MENU_NAME="Orbis" # CFBundleName: the bold app menu title in the macOS menu bar
BUNDLE_ID="app.orbis.music"
BIN_NAME="orbis"
VERSION="$(sed -n 's/^## \[\{0,1\}v\{0,1\}\([0-9][0-9]*\.[0-9][0-9]*\.[0-9A-Za-z.-]*\)\].*/\1/p; s/^## v\{0,1\}\([0-9][0-9]*\.[0-9][0-9]*\.[0-9A-Za-z.-]*\).*/\1/p' "$ROOT_DIR/CHANGELOG.md" 2>/dev/null | head -n1)"
VERSION="${VERSION:-$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' "$ROOT_DIR/Cargo.toml" | head -n1)}"
VERSION="${VERSION:-0.1.0}"

for arg in "$@"; do
  case "$arg" in
    --build) ;; # kept for compatibility: we always build now
    *) echo "Usage: $0 [--build]" >&2; exit 1 ;;
  esac
done

PROFILE="${ORBIS_PROFILE:-release}" # CI sets ORBIS_PROFILE=dist for the smallest binary
TARGET="${ORBIS_TARGET:-}"
CARGO_ARGS=(--profile "$PROFILE" -p orbis-cli --manifest-path "$ROOT_DIR/Cargo.toml")
if [[ -n "$TARGET" ]]; then
  BIN_PATH="$ROOT_DIR/target/$TARGET/$PROFILE/$BIN_NAME"
  OUT_DIR="$ROOT_DIR/target/$TARGET/release/bundle"
  CARGO_ARGS+=(--target "$TARGET")
else
  BIN_PATH="$ROOT_DIR/target/$PROFILE/$BIN_NAME"
  OUT_DIR="$ROOT_DIR/target/release/bundle"
fi
# Always build (no-op when up to date) so the binary matches the Info.plist version.
echo "Building ${TARGET:-native} ($PROFILE) binary..."
cargo build "${CARGO_ARGS[@]}"

APP_DIR="$OUT_DIR/$APP_NAME.app"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RES_DIR="$CONTENTS/Resources"

rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RES_DIR"

cp "$BIN_PATH" "$MACOS_DIR/$BIN_NAME"
chmod +x "$MACOS_DIR/$BIN_NAME"
printf 'APPL????' > "$CONTENTS/PkgInfo"

# Generate macOS AppIcon.icns from the official Orbis triple-orbit mark
generate_icon() {
  local work_dir iconset svg_file
  work_dir="$(mktemp -d)"
  trap 'rm -rf "$work_dir"' RETURN
  iconset="$work_dir/AppIcon.iconset"
  svg_file="$work_dir/icon.svg"
  mkdir -p "$iconset"

  cat > "$svg_file" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <linearGradient id="bg" x1="120" y1="96" x2="904" y2="928" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#1e1a2b"/>
      <stop offset="55%" stop-color="#121118"/>
      <stop offset="100%" stop-color="#0b0a10"/>
    </linearGradient>
    <radialGradient id="glow" cx="50%" cy="46%" r="48%">
      <stop offset="0%" stop-color="#cbb5ff" stop-opacity="0.30"/>
      <stop offset="55%" stop-color="#7c5ce6" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="#101014" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="ring" x1="220" y1="260" x2="804" y2="764" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#f3ecff"/>
      <stop offset="50%" stop-color="#cbb5ff"/>
      <stop offset="100%" stop-color="#9b7bf7"/>
    </linearGradient>
    <linearGradient id="rim" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="#ffffff" stop-opacity="0.03"/>
    </linearGradient>
    <filter id="shadow" x="-10%" y="-10%" width="120%" height="125%">
      <feDropShadow dx="0" dy="18" stdDeviation="24" flood-color="#000000" flood-opacity="0.45"/>
    </filter>
  </defs>
  <rect x="100" y="100" width="824" height="824" rx="185" fill="url(#bg)" filter="url(#shadow)"/>
  <rect x="100" y="100" width="824" height="824" rx="185" fill="url(#glow)"/>
  <rect x="103" y="103" width="818" height="818" rx="182" fill="none" stroke="url(#rim)" stroke-width="6"/>
  <g transform="translate(512 512) rotate(-33) scale(13.8)" fill="none" stroke="url(#ring)" stroke-width="2.2">
    <ellipse cx="0" cy="0" rx="20.5" ry="11.5"/>
    <ellipse cx="0" cy="0" rx="15.2" ry="11.5" stroke-opacity="0.88"/>
    <ellipse cx="0" cy="0" rx="9.2" ry="11.5" stroke-opacity="0.76"/>
  </g>
</svg>
SVG

  if command -v rsvg-convert >/dev/null 2>&1; then
    for sz in 16 32 128 256 512; do
      rsvg-convert -w "$sz" -h "$sz" "$svg_file" -o "$iconset/icon_${sz}x${sz}.png"
      rsvg-convert -w "$((sz * 2))" -h "$((sz * 2))" "$svg_file" -o "$iconset/icon_${sz}x${sz}@2x.png"
    done
    iconutil -c icns "$iconset" -o "$RES_DIR/AppIcon.icns"
  else
    echo "Warning: rsvg-convert not found; skipping AppIcon.icns generation" >&2
  fi
}

generate_icon

cat > "$CONTENTS/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleExecutable</key>
  <string>${BIN_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${MENU_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.music</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Orbis Music uses the microphone for isolated Push-to-Talk voice commands.</string>
  <key>NSLocalNetworkUsageDescription</key>
  <string>Orbis Music uses the local network to discover and pair with Orbis Remote devices via Bonjour.</string>
  <key>NSBonjourServices</key>
  <array>
    <string>_orbis-remote._tcp</string>
  </array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Audio File</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>flac</string>
        <string>wav</string>
        <string>aiff</string>
        <string>aif</string>
        <string>mp3</string>
        <string>m4a</string>
        <string>aac</string>
        <string>ogg</string>
        <string>dsf</string>
        <string>dff</string>
        <string>cue</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
PLIST

plutil -lint "$CONTENTS/Info.plist" >/dev/null

SIGN_ID="${ORBIS_SIGN_IDENTITY:--}"
codesign --force --deep --options runtime --entitlements "$ROOT_DIR/scripts/orbis.entitlements" --sign "$SIGN_ID" --identifier "$BUNDLE_ID" "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

echo "Built: $APP_DIR ($(du -sh "$APP_DIR" | awk '{print $1}'))"
