#!/usr/bin/env bash
# Build Apple XCFrameworks for the Dotwork Swift Package (`libs/swift/Artifacts/`):
#   - DotworkPlayerFFI.xcframework   (macos-arm64 + ios-arm64 + ios-arm64-sim; or macos-arm64 only with --macos)
#   - DotworkCompilerFFI.xcframework (macos-arm64 only — never linked on iOS)
#
# Usage:
#   scripts/build-swift-xcframeworks.sh           # Full 3-slice Player + macOS Compiler (release)
#   scripts/build-swift-xcframeworks.sh --macos   # Fast incremental macOS-only dev loop (debug)
#   scripts/build-swift-xcframeworks.sh --release # Full release build (default)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/libs/rust/Cargo.toml"
OUT_DIR="$ROOT/libs/swift/Artifacts"
PLAYER_HEADERS="$ROOT/libs/rust/dotwork-player-ffi/include"
COMPILER_HEADERS="$ROOT/libs/rust/dotwork-compiler-ffi/include"
DESIGNER_HEADERS="$ROOT/libs/rust/dotwork-designer-ffi/include"

MACOS_ONLY=0
PROFILE="release"
CARGO_FLAGS=(--release)

for arg in "$@"; do
  case "$arg" in
    --macos)
      MACOS_ONLY=1
      PROFILE="debug"
      CARGO_FLAGS=()
      ;;
    --release)
      PROFILE="release"
      CARGO_FLAGS=(--release)
      ;;
    --debug)
      PROFILE="debug"
      CARGO_FLAGS=()
      ;;
    *)
      echo "Unknown flag: $arg" >&2
      exit 2
      ;;
  esac
done

export RUSTC_WRAPPER=""
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"

mkdir -p "$OUT_DIR"

# Stage headers under module-named subdirectories so Xcode's ProcessXCFramework never
# collides on `include/module.modulemap` when a target links both static XCFrameworks.
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
mkdir -p "$STAGE_DIR/player/CDotworkPlayerFFI" "$STAGE_DIR/compiler/CDotworkCompilerFFI" "$STAGE_DIR/designer/CDotworkDesignerFFI"
cp "$PLAYER_HEADERS/dotwork_player_ffi.h" "$PLAYER_HEADERS/module.modulemap" "$STAGE_DIR/player/CDotworkPlayerFFI/"
cp "$COMPILER_HEADERS/dotwork_compiler_ffi.h" "$COMPILER_HEADERS/module.modulemap" "$STAGE_DIR/compiler/CDotworkCompilerFFI/"
cp "$DESIGNER_HEADERS/dotwork_designer_ffi.h" "$DESIGNER_HEADERS/module.modulemap" "$STAGE_DIR/designer/CDotworkDesignerFFI/"

echo "build-swift-xcframeworks: building dotwork-player-ffi & dotwork-designer-ffi (aarch64-apple-darwin, $PROFILE)"
cargo build --manifest-path "$MANIFEST" -p dotwork-player-ffi -p dotwork-designer-ffi --target aarch64-apple-darwin ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}

PLAYER_ARGS=(
  -library "$ROOT/libs/rust/target/aarch64-apple-darwin/$PROFILE/libdotwork_player_ffi.a"
  -headers "$STAGE_DIR/player"
)
DESIGNER_ARGS=(
  -library "$ROOT/libs/rust/target/aarch64-apple-darwin/$PROFILE/libdotwork_designer_ffi.a"
  -headers "$STAGE_DIR/designer"
)

if [ "$MACOS_ONLY" -eq 0 ]; then
  echo "build-swift-xcframeworks: building dotwork-player-ffi & dotwork-designer-ffi (aarch64-apple-ios, $PROFILE)"
  cargo build --manifest-path "$MANIFEST" -p dotwork-player-ffi -p dotwork-designer-ffi --target aarch64-apple-ios ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}

  echo "build-swift-xcframeworks: building dotwork-player-ffi & dotwork-designer-ffi (aarch64-apple-ios-sim, $PROFILE)"
  cargo build --manifest-path "$MANIFEST" -p dotwork-player-ffi -p dotwork-designer-ffi --target aarch64-apple-ios-sim ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}

  PLAYER_ARGS+=(
    -library "$ROOT/libs/rust/target/aarch64-apple-ios/$PROFILE/libdotwork_player_ffi.a"
    -headers "$STAGE_DIR/player"
    -library "$ROOT/libs/rust/target/aarch64-apple-ios-sim/$PROFILE/libdotwork_player_ffi.a"
    -headers "$STAGE_DIR/player"
  )
  DESIGNER_ARGS+=(
    -library "$ROOT/libs/rust/target/aarch64-apple-ios/$PROFILE/libdotwork_designer_ffi.a"
    -headers "$STAGE_DIR/designer"
    -library "$ROOT/libs/rust/target/aarch64-apple-ios-sim/$PROFILE/libdotwork_designer_ffi.a"
    -headers "$STAGE_DIR/designer"
  )
fi

echo "build-swift-xcframeworks: building dotwork-compiler-ffi (aarch64-apple-darwin, $PROFILE)"
cargo build --manifest-path "$MANIFEST" -p dotwork-compiler-ffi --target aarch64-apple-darwin ${CARGO_FLAGS[@]+"${CARGO_FLAGS[@]}"}

rm -rf "$OUT_DIR/DotworkPlayerFFI.xcframework" "$OUT_DIR/DotworkCompilerFFI.xcframework" "$OUT_DIR/DotworkDesignerFFI.xcframework"

DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}" \
  xcodebuild -create-xcframework \
    "${PLAYER_ARGS[@]}" \
    -output "$OUT_DIR/DotworkPlayerFFI.xcframework"

DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}" \
  xcodebuild -create-xcframework \
    "${DESIGNER_ARGS[@]}" \
    -output "$OUT_DIR/DotworkDesignerFFI.xcframework"

DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}" \
  xcodebuild -create-xcframework \
    -library "$ROOT/libs/rust/target/aarch64-apple-darwin/$PROFILE/libdotwork_compiler_ffi.a" \
    -headers "$STAGE_DIR/compiler" \
    -output "$OUT_DIR/DotworkCompilerFFI.xcframework"

echo "build-swift-xcframeworks: wrote DotworkPlayerFFI, DotworkDesignerFFI, and DotworkCompilerFFI xcframeworks"
