#!/usr/bin/env bash
# Package `dotwork-native-designer` as a signed macOS `Dotwork Designer.app`.
#
# Usage:
#   CODE_SIGN_IDENTITY="Developer ID Application: …" scripts/build-native-designer-app.sh
#   scripts/build-native-designer-app.sh            # no identity → LOCAL ad-hoc signature
#   scripts/build-native-designer-app.sh --debug    # debug build configuration
#
# Prerequisite: Apple XCFrameworks in libs/swift/Artifacts
#   (scripts/build-swift-xcframeworks.sh). This script never touches the keychain
#   and never downloads anything; it only reads the identity you supply.
set -euo pipefail

export RUSTC_WRAPPER=''
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PACKAGE="$ROOT/libs/swift"
PRODUCT="dotwork-native-designer"
APP_NAME="Dotwork Designer"
BUNDLE_ID="art.dotwork.DotworkDesigner"
VERSION="${DOTWORK_DESIGNER_VERSION:-1.0}"
BUILD_NUMBER="${DOTWORK_DESIGNER_BUILD:-1}"
OUT_DIR="${OUT_DIR:-$ROOT/target/native-designer}"
CONFIG="release"

for arg in "$@"; do
  case "$arg" in
    --debug) CONFIG="debug" ;;
    --release) CONFIG="release" ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: build-native-designer-app.sh requires macOS" >&2
  exit 1
fi

echo "==> pc-swift: regenerate StudioUI.pc.swift (strict)"
(
  cd "$ROOT"
  cargo run --offline --manifest-path "$ROOT/libs/rust/Cargo.toml" --bin pc-swift -- \
    "libs/ui/src/studio-ui.dotproj/swift/studio-workspace.pc" \
    -o "$PACKAGE/Sources/DotworkDesigner/StudioUI.pc.swift"
)

echo "==> swift build ($CONFIG) $PRODUCT"
swift build -c "$CONFIG" --package-path "$PACKAGE" --product "$PRODUCT"
BIN_DIR="$(swift build -c "$CONFIG" --package-path "$PACKAGE" --show-bin-path)"

APP="$OUT_DIR/$APP_NAME.app"
echo "==> assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/$PRODUCT" "$APP/Contents/MacOS/$PRODUCT"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>$PRODUCT</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundleDisplayName</key><string>$APP_NAME</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD_NUMBER</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSAppTransportSecurity</key>
  <dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict>
</plist>
PLIST
printf 'APPL????' > "$APP/Contents/PkgInfo"
plutil -lint "$APP/Contents/Info.plist"

if [[ -n "${CODE_SIGN_IDENTITY:-}" ]]; then
  echo "==> codesign: identity \"$CODE_SIGN_IDENTITY\" (hardened runtime)"
  codesign --force --options runtime --timestamp --sign "$CODE_SIGN_IDENTITY" "$APP"
  SIGN_MODE="identity"
else
  echo "warning: CODE_SIGN_IDENTITY is not set — falling back to LOCAL AD-HOC signing (-)." >&2
  echo "warning: this .app runs only on this Mac; it is not distributable or notarizable." >&2
  codesign --force --sign - "$APP"
  SIGN_MODE="ad-hoc (local only)"
fi

echo "==> codesign --verify"
codesign --verify --deep --strict --verbose=2 "$APP"
codesign -dv "$APP" 2>&1 | grep -E '^(Identifier|Authority|Signature)=' || true

echo "OK: $APP"
echo "    bundle id: $BUNDLE_ID  version: $VERSION ($BUILD_NUMBER)  signing: $SIGN_MODE"
echo "    run: open \"$APP\" --args --server http://127.0.0.1:<port> --project <path>"
