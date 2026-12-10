#!/usr/bin/env bash
set -euo pipefail

# One-command iOS Simulator launcher for `examples/prism-phone`.
# Rebuilds Paperclip SwiftUI 6 output, regenerates the Xcode project if needed,
# compiles for an iOS Simulator, installs, and launches `art.dotwork.PrismPhoneIOS`.
#
# Usage:
#   ./examples/prism-phone/ios-app/run-simulator.sh
#   SIMULATOR_DEVICE="iPhone 16 Pro" ./examples/prism-phone/ios-app/run-simulator.sh

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXAMPLE_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${EXAMPLE_DIR}/../.." && pwd)"

export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export RUSTC_WRAPPER=""

echo "==> 1/4 Building Paperclip SwiftUI 6 sources (authentic Prism OKLCH tokens)..."
cargo run --quiet --manifest-path "${REPO_ROOT}/libs/rust/Cargo.toml" \
  -p dotwork-cli --bin dotwork -- \
  build --target ios "${EXAMPLE_DIR}"

if command -v xcodegen >/dev/null 2>&1; then
  if [[ ! -d "${SCRIPT_DIR}/PrismPhoneIOS.xcodeproj" || "${SCRIPT_DIR}/project.yml" -nt "${SCRIPT_DIR}/PrismPhoneIOS.xcodeproj/project.pbxproj" ]]; then
    echo "==> 2/4 Generating PrismPhoneIOS.xcodeproj via xcodegen..."
    (cd "${SCRIPT_DIR}" && xcodegen generate --spec project.yml)
  else
    echo "==> 2/4 PrismPhoneIOS.xcodeproj is up to date."
  fi
else
  echo "==> 2/4 xcodegen not found; using existing PrismPhoneIOS.xcodeproj."
fi

echo "==> 3/4 Selecting iOS Simulator..."
BOOTED_UDID="$(xcrun simctl list devices booted -j | python3 -c '
import json, sys
data = json.load(sys.stdin)
for runtime, devices in data.get("devices", {}).items():
    if "iOS" not in runtime:
        continue
    for d in devices:
        if d.get("state") == "Booted" and d.get("isAvailable"):
            print(d["udid"])
            sys.exit(0)
' || true)"

TARGET_UDID="${BOOTED_UDID}"
if [[ -z "${TARGET_UDID}" ]]; then
  PREFERRED_NAME="${SIMULATOR_DEVICE:-iPhone}"
  TARGET_UDID="$(xcrun simctl list devices available -j | PREFERRED_NAME="${PREFERRED_NAME}" python3 -c '
import json, os, sys
data = json.load(sys.stdin)
pref = os.environ.get("PREFERRED_NAME", "iPhone").lower()
candidates = []
for runtime, devices in sorted(data.get("devices", {}).items(), reverse=True):
    if "iOS" not in runtime:
        continue
    for d in devices:
        if d.get("isAvailable") and pref in d.get("name", "").lower():
            candidates.append(d["udid"])
if candidates:
    print(candidates[0])
' || true)"
  if [[ -z "${TARGET_UDID}" ]]; then
    echo "Error: No available iOS Simulator found. Install an iOS Simulator runtime in Xcode." >&2
    exit 1
  fi
  echo "    Booting simulator ${TARGET_UDID}..."
  xcrun simctl boot "${TARGET_UDID}" || true
fi

open -a Simulator || true

DERIVED_DIR="${SCRIPT_DIR}/.derived-data"
echo "==> 4/4 Building, installing, and launching PrismPhoneIOS on ${TARGET_UDID}..."
xcodebuild \
  -project "${SCRIPT_DIR}/PrismPhoneIOS.xcodeproj" \
  -scheme PrismPhoneIOS \
  -configuration Debug \
  -destination "id=${TARGET_UDID}" \
  -derivedDataPath "${DERIVED_DIR}" \
  build

APP_PATH="${DERIVED_DIR}/Build/Products/Debug-iphonesimulator/PrismPhoneIOS.app"
xcrun simctl install "${TARGET_UDID}" "${APP_PATH}"
xcrun simctl launch "${TARGET_UDID}" art.dotwork.PrismPhoneIOS
echo "Launched art.dotwork.PrismPhoneIOS in Simulator (${TARGET_UDID})."
