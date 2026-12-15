#!/usr/bin/env bash
# Build `libs/rust/dotwork-brushwork-wasm` into the dedicated Brushwork WASM package:
#
#   libs/particle-host/wasm/pkg-brushwork (`brushwork_wasm.js` + `brushwork_wasm_bg.wasm`)
#                                        `WasmBrushworkEngine` ONLY over pure `dotwork-runtime`.
#
# Kept strictly separate from lean `pkg-player` (< 1 MB) so shader-only players never carry
# Brushwork bytes, while Web Brushwork players and Studio get full Rust simulation + `.dwpt`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE="$ROOT/libs/rust/dotwork-brushwork-wasm"
LOCK="$ROOT/libs/rust/Cargo.lock"
WASM_DIR="$ROOT/libs/particle-host/wasm"
OUT_NAME="brushwork_wasm"
WASM_BINDGEN_VERSION="0.2.130"
PROFILE="${DOTWORK_WASM_PROFILE:-release}"

die() {
  echo "build-brushwork-wasm: $*" >&2
  exit 1
}

command -v cargo >/dev/null 2>&1 || die "cargo is not installed."
command -v wasm-pack >/dev/null 2>&1 || die "wasm-pack is not installed."
if command -v rustup >/dev/null 2>&1; then
  rustup target list --installed | grep -qx 'wasm32-unknown-unknown' \
    || die "wasm32-unknown-unknown target is missing (rustup target add wasm32-unknown-unknown)."
fi

grep -q "wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"" "$CRATE/Cargo.toml" \
  || die "libs/rust/dotwork-brushwork-wasm/Cargo.toml must pin wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"."

case "$PROFILE" in
  release)
    profile_flag=(--release)
    export CARGO_PROFILE_RELEASE_OPT_LEVEL="${CARGO_PROFILE_RELEASE_OPT_LEVEL:-z}"
    export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-fat}"
    export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"
    export CARGO_PROFILE_RELEASE_PANIC="${CARGO_PROFILE_RELEASE_PANIC:-abort}"
    export CARGO_PROFILE_RELEASE_STRIP="none"
    ;;
  dev) profile_flag=(--dev) ;;
  *) die "DOTWORK_WASM_PROFILE is release or dev, not $PROFILE." ;;
esac
opt_flag=()
if [ "${DOTWORK_WASM_OPT:-1}" = "0" ]; then
  opt_flag=(--no-opt)
fi

mkdir -p "$WASM_DIR"
STAGE="$(mktemp -d "$WASM_DIR/.brushwork-wasm-build.XXXXXX")"
cleanup() { rm -rf "$STAGE"; }
trap cleanup EXIT

echo "build-brushwork-wasm: $(wasm-pack --version), wasm-bindgen $WASM_BINDGEN_VERSION, $PROFILE"

RUSTC_WRAPPER='' wasm-pack build "$CRATE" \
  --target web \
  "${profile_flag[@]}" \
  ${opt_flag[@]+"${opt_flag[@]}"} \
  --no-pack \
  --out-dir "$STAGE/pkg-brushwork" \
  --out-name "$OUT_NAME"

DTS="$STAGE/pkg-brushwork/$OUT_NAME.d.ts"
JS="$STAGE/pkg-brushwork/$OUT_NAME.js"
WASM="$STAGE/pkg-brushwork/${OUT_NAME}_bg.wasm"
PKG_FILES=("$OUT_NAME.js" "${OUT_NAME}_bg.wasm" "$OUT_NAME.d.ts" "${OUT_NAME}_bg.wasm.d.ts")

for file in "${PKG_FILES[@]}"; do
  [ -s "$STAGE/pkg-brushwork/$file" ] || die "pkg-brushwork: wasm-pack wrote no $file."
done
grep -qF 'export class WasmBrushworkEngine {' "$DTS" || die "pkg-brushwork: missing WasmBrushworkEngine."
grep -qF 'static memory(): any;' "$DTS" || die "pkg-brushwork: missing static memory()."
grep -qF 'static fromBookWithAssets(' "$DTS" || die "pkg-brushwork: missing static fromBookWithAssets()."
grep -qF 'pickEntity(' "$DTS" || die "pkg-brushwork: missing pickEntity()."

raw_bytes="$(wc -c < "$WASM" | tr -d ' ')"
gzip_bytes="$(gzip -c "$WASM" | wc -c | tr -d ' ')"
echo "build-brushwork-wasm: pkg-brushwork size: ${raw_bytes} bytes raw, ${gzip_bytes} bytes gzip"

mkdir -p "$STAGE/next-pkg-brushwork"
for file in "${PKG_FILES[@]}"; do
  mv "$STAGE/pkg-brushwork/$file" "$STAGE/next-pkg-brushwork/$file"
done
if [ -e "$WASM_DIR/pkg-brushwork" ]; then
  mv "$WASM_DIR/pkg-brushwork" "$STAGE/old-pkg-brushwork"
fi
if ! mv "$STAGE/next-pkg-brushwork" "$WASM_DIR/pkg-brushwork"; then
  [ -e "$STAGE/old-pkg-brushwork" ] && mv "$STAGE/old-pkg-brushwork" "$WASM_DIR/pkg-brushwork"
  die "couldn't move pkg-brushwork into place; the previous package is back."
fi
node "$ROOT/scripts/check-brushwork-wasm.mjs" --write
echo "build-brushwork-wasm: wrote libs/particle-host/wasm/pkg-brushwork (${raw_bytes} bytes raw / ${gzip_bytes} bytes gzip)"
