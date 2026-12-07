#!/bin/sh
# Wrap the built binary in a minimal .app: a bare cargo binary never becomes the key window,
# so native controls don't take focus. Usage: scripts/bundle.sh [debug|release]
set -eu
profile="${1:-debug}"
here="$(cd "$(dirname "$0")/.." && pwd)"
app="$here/target/Dotwork Native.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$here/target/$profile/dotwork-native" "$app/Contents/MacOS/dotwork-native"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>xyz.fourthplaces.dotwork-native</string>
  <key>CFBundleName</key><string>Dotwork Native</string>
  <key>CFBundleExecutable</key><string>dotwork-native</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.0</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
echo "$app"
