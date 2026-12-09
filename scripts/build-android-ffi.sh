#!/usr/bin/env bash
# Build Android static libraries for `dotwork-player-ffi` (`libs/android/src/main/jniLibs/<abi>/`).
# Uses the exact same single-source Rust C ABI (`dotwork_player_ffi.h`) shared with Apple Metal.
#
# Prerequisites:
#   - Android NDK (`ANDROID_NDK_HOME` set)
#   - `cargo-ndk` (`cargo install cargo-ndk`)
#   - Rust Android targets:
#       rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT/libs/rust/Cargo.toml"
OUT_DIR="$ROOT/libs/android/src/main/jniLibs"

export RUSTC_WRAPPER=""

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "build-android-ffi: cargo-ndk is required (install with: cargo install cargo-ndk)" >&2
  exit 1
fi

mkdir -p "$OUT_DIR/arm64-v8a" "$OUT_DIR/armeabi-v7a" "$OUT_DIR/x86_64"

echo "build-android-ffi: building dotwork-player-ffi (arm64-v8a, armeabi-v7a, x86_64)"
cargo ndk \
  -t arm64-v8a \
  -t armeabi-v7a \
  -t x86_64 \
  --platform 26 \
  -- build --manifest-path "$MANIFEST" -p dotwork-player-ffi --release

cp "$ROOT/libs/rust/target/aarch64-linux-android/release/libdotwork_player_ffi.a" "$OUT_DIR/arm64-v8a/"
cp "$ROOT/libs/rust/target/armv7-linux-androideabi/release/libdotwork_player_ffi.a" "$OUT_DIR/armeabi-v7a/"
cp "$ROOT/libs/rust/target/x86_64-linux-android/release/libdotwork_player_ffi.a" "$OUT_DIR/x86_64/"

echo "build-android-ffi: wrote Android static libraries under $OUT_DIR"
