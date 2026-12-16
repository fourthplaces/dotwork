#!/usr/bin/env bash
# Build `libs/rust/dotwork-wasm` into the single lean consumer WASM package:
#
#   libs/render-host/wasm/pkg-player  (`player_wasm.js` + `player_wasm_bg.wasm`)
#                                     `WasmDotworkPlayer` ONLY over pure `dotwork-runtime`
#                                     (`default-features = false`, zero legacy codecs, zero studio).
#
# Built into a staging folder and contract-checked before atomic rename into place.
#
# Environment:
#   DOTWORK_WASM_PROFILE=release|dev   wasm-pack profile (default release)
#   DOTWORK_WASM_OPT=0                 skip wasm-opt (wasm-pack --no-opt), e.g. offline
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE="$ROOT/libs/rust/dotwork-wasm"
LOCK="$ROOT/libs/rust/Cargo.lock"
WASM_DIR="$ROOT/libs/render-host/wasm"
OUT_NAME="player_wasm"
WASM_BINDGEN_VERSION="0.2.130"
PROFILE="${DOTWORK_WASM_PROFILE:-release}"
MAX_RAW_BYTES="${DOTWORK_WASM_MAX_RAW_BYTES:-1048576}"
MAX_GZIP_BYTES="${DOTWORK_WASM_MAX_GZIP_BYTES:-409600}"

die() {
  echo "build-rust-wasm: $*" >&2
  exit 1
}

command -v cargo >/dev/null 2>&1 || die "cargo is not installed (https://rustup.rs)."
command -v wasm-pack >/dev/null 2>&1 || die "wasm-pack is not installed (cargo install wasm-pack)."
if command -v rustup >/dev/null 2>&1; then
  rustup target list --installed | grep -qx 'wasm32-unknown-unknown' \
    || die "the wasm32-unknown-unknown target is missing (rustup target add wasm32-unknown-unknown)."
fi

grep -q "wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"" "$CRATE/Cargo.toml" \
  || die "libs/rust/dotwork-wasm/Cargo.toml must pin wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"."
locked="$(awk '$0 == "name = \"wasm-bindgen\"" { getline; gsub(/version = |"/, ""); print; exit }' "$LOCK")"
[ "$locked" = "$WASM_BINDGEN_VERSION" ] \
  || die "Cargo.lock has wasm-bindgen ${locked:-(none)}, not $WASM_BINDGEN_VERSION."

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
STAGE="$(mktemp -d "$WASM_DIR/.player-wasm-build.XXXXXX")"
cleanup() { rm -rf "$STAGE"; }
trap cleanup EXIT

echo "build-rust-wasm: $(wasm-pack --version), wasm-bindgen $WASM_BINDGEN_VERSION, $PROFILE"

wasm-pack build "$CRATE" \
  --target web \
  "${profile_flag[@]}" \
  ${opt_flag[@]+"${opt_flag[@]}"} \
  --no-pack \
  --out-dir "$STAGE/pkg-player" \
  --out-name "$OUT_NAME"

ARTWORK_API=(
  'export class WasmDotworkPlayer {'
  'static preflightJson(bundle_json: string, capabilities_json?: string | null): string;'
  'static fromBytes(bytes: Uint8Array | number[], options_json?: string | null): WasmDotworkPlayer;'
  'static memory(): any;'
  'constructor(bundle_json: string, options_json?: string | null);'
  'setParamJson(id: string, value_json: string): string;'
  'setParamNumber(id: string, value: number): number;'
  'clearParam(id: string): void;'
  'setRole(role: string, colour: string): string;'
  'setSlotJson(id: string, input_json: string): void;'
  'goToScene(id: string, transition_json?: string | null): void;'
  'setStatesJson(states_json: string): void;'
  'fireCue(id: string): boolean;'
  'setDriver(id: string, value: number): void;'
  'rollJson(seed: string | null | undefined, mode: string): string;'
  'takeEventsJson(): string;'
  'advance(dt_secs: number): void;'
  'setTime(secs: number): void;'
  'play(): void;'
  'pause(): void;'
  'setCalm(calm: boolean): void;'
  'setSurface(width_pts: number, height_pts: number, scale: number, mm_per_point?: number | null): void;'
  'frameRate(): number;'
  'openFramePlan(y_sign: number, offset_alignment: number): number;'
  'framePlanJson(): string;'
  'evalFrame(): number;'
  'arenaPtr(): number;'
  'arenaLen(): number;'
  'statusPtr(): number;'
  'statusLen(): number;'
)

DTS="$STAGE/pkg-player/$OUT_NAME.d.ts"
JS="$STAGE/pkg-player/$OUT_NAME.js"
WASM="$STAGE/pkg-player/${OUT_NAME}_bg.wasm"
PKG_FILES=("$OUT_NAME.js" "${OUT_NAME}_bg.wasm" "$OUT_NAME.d.ts" "${OUT_NAME}_bg.wasm.d.ts")

for file in "${PKG_FILES[@]}"; do
  [ -s "$STAGE/pkg-player/$file" ] || die "pkg-player: wasm-pack wrote no $file."
done
for line in "${ARTWORK_API[@]}"; do
  grep -qF -- "$line" "$DTS" || die "pkg-player: $OUT_NAME.d.ts lost \`$line\`."
done
if grep -qE 'class (WasmRenderStudio|WasmStudioProject|WasmRenderPlayer)' "$DTS"; then
  die "pkg-player: exports legacy studio/reader classes; it must export WasmDotworkPlayer only."
fi
if grep -qE '\bdotwork_player_[a-z_]+\b' "$DTS" "$STAGE/pkg-player/${OUT_NAME}_bg.wasm.d.ts"; then
  die "pkg-player: leaks C-ABI dotwork_player_* symbols into WASM exports."
fi
grep -qF "export function initSync" "$JS" \
  || grep -qF "export { initSync" "$JS" \
  || die "pkg-player: $OUT_NAME.js is not a --target web module."
grep -qF "${OUT_NAME}_bg.wasm" "$JS" || die "pkg-player: $OUT_NAME.js doesn't load ${OUT_NAME}_bg.wasm."

raw_bytes="$(wc -c < "$WASM" | tr -d ' ')"
gzip_bytes="$(gzip -c "$WASM" | wc -c | tr -d ' ')"
echo "build-rust-wasm: pkg-player size: ${raw_bytes} bytes raw, ${gzip_bytes} bytes gzip"
if [ "$PROFILE" = "release" ] && [ "${DOTWORK_WASM_OPT:-1}" != "0" ]; then
  if [ "$raw_bytes" -gt "$MAX_RAW_BYTES" ]; then
    die "pkg-player raw size ${raw_bytes} exceeds budget ${MAX_RAW_BYTES} (< 1 MB)."
  fi
  if [ "$gzip_bytes" -gt "$MAX_GZIP_BYTES" ]; then
    die "pkg-player gzip size ${gzip_bytes} exceeds budget ${MAX_GZIP_BYTES} (< 400 KB)."
  fi
fi

mkdir -p "$STAGE/next-pkg-player"
for file in "${PKG_FILES[@]}"; do
  mv "$STAGE/pkg-player/$file" "$STAGE/next-pkg-player/$file"
done
if [ -e "$WASM_DIR/pkg-player" ]; then
  mv "$WASM_DIR/pkg-player" "$STAGE/old-pkg-player"
fi
if ! mv "$STAGE/next-pkg-player" "$WASM_DIR/pkg-player"; then
  [ -e "$STAGE/old-pkg-player" ] && mv "$STAGE/old-pkg-player" "$WASM_DIR/pkg-player"
  die "couldn't move pkg-player into place; the previous package is back."
fi
echo "build-rust-wasm: wrote libs/render-host/wasm/pkg-player (${raw_bytes} bytes raw / ${gzip_bytes} bytes gzip)"
node "$ROOT/scripts/check-player-wasm.mjs" --write
