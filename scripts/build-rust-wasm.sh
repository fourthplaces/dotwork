#!/usr/bin/env bash
# Build libs/rust/dotwork-wasm into the two `runtime_wasm` packages libs/render-host loads:
#
#   libs/render-host/wasm/pkg-studio  default features: WasmRenderStudio, WasmStudioProject,
#                                     WasmRenderPlayer and the free functions
#   libs/render-host/wasm/pkg-reader  --no-default-features: WasmRenderPlayer and the free
#                                     functions only (no shader compiler, no studio)
#
# Each is a standard wasm-pack `--target web` package: runtime_wasm.js (ES module with `initSync`
# and a default async init), runtime_wasm_bg.wasm, runtime_wasm.d.ts and runtime_wasm_bg.wasm.d.ts.
# No bundler target, no inlined wasm.
#
# Both packages are built into a staging folder beside them and checked first: every file present
# and every method render-host calls still declared in runtime_wasm.d.ts. Only then are they moved
# into place, each by a rename on the same filesystem; a failure anywhere leaves the current
# packages untouched.
#
# Needs: Rust with the wasm32-unknown-unknown target, wasm-pack (0.13). wasm-pack runs the
# wasm-bindgen CLI that matches Cargo.lock's wasm-bindgen (0.2.130), installing it when missing.
#
# Environment:
#   DOTWORK_WASM_PROFILE=release|dev   wasm-pack profile (default release)
#   DOTWORK_WASM_OPT=0                 skip wasm-opt (wasm-pack --no-opt), e.g. offline
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE="$ROOT/libs/rust/dotwork-wasm"
LOCK="$ROOT/libs/rust/Cargo.lock"
WASM_DIR="$ROOT/libs/render-host/wasm"
OUT_NAME="runtime_wasm"
WASM_BINDGEN_VERSION="0.2.130"
PROFILE="${DOTWORK_WASM_PROFILE:-release}"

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

# The JS glue wasm-bindgen writes must match the macro that built the .wasm: one version, pinned in
# dotwork-wasm's Cargo.toml and locked in Cargo.lock.
grep -q "wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"" "$CRATE/Cargo.toml" \
  || die "libs/rust/dotwork-wasm/Cargo.toml must pin wasm-bindgen = \"=$WASM_BINDGEN_VERSION\"."
locked="$(awk '$0 == "name = \"wasm-bindgen\"" { getline; gsub(/version = |"/, ""); print; exit }' "$LOCK")"
[ "$locked" = "$WASM_BINDGEN_VERSION" ] \
  || die "Cargo.lock has wasm-bindgen ${locked:-(none)}, not $WASM_BINDGEN_VERSION."
if command -v wasm-bindgen >/dev/null 2>&1; then
  installed="$(wasm-bindgen --version | awk '{ print $2 }')"
  [ "$installed" = "$WASM_BINDGEN_VERSION" ] \
    || echo "build-rust-wasm: wasm-bindgen $installed is on PATH; wasm-pack uses $WASM_BINDGEN_VERSION." >&2
fi

case "$PROFILE" in
  release) profile_flag=(--release) ;;
  dev) profile_flag=(--dev) ;;
  *) die "DOTWORK_WASM_PROFILE is release or dev, not $PROFILE." ;;
esac
opt_flag=()
if [ "${DOTWORK_WASM_OPT:-1}" = "0" ]; then
  opt_flag=(--no-opt)
fi

mkdir -p "$WASM_DIR"
STAGE="$(mktemp -d "$WASM_DIR/.runtime-wasm-build.XXXXXX")"
cleanup() { rm -rf "$STAGE"; }
trap cleanup EXIT

echo "build-rust-wasm: $(wasm-pack --version), wasm-bindgen $WASM_BINDGEN_VERSION, $PROFILE"

# build <package> [cargo args...]
build() {
  local package="$1"
  shift
  echo "build-rust-wasm: building $package"
  wasm-pack build "$CRATE" \
    --target web \
    "${profile_flag[@]}" \
    ${opt_flag[@]+"${opt_flag[@]}"} \
    --no-pack \
    --out-dir "$STAGE/$package" \
    --out-name "$OUT_NAME" \
    -- "$@"
}

build pkg-studio
build pkg-reader --no-default-features

FILES=("$OUT_NAME.js" "${OUT_NAME}_bg.wasm" "$OUT_NAME.d.ts" "${OUT_NAME}_bg.wasm.d.ts")

# What render-host (and test/wasmContract.test.ts) calls, as runtime_wasm.d.ts declares it.
READER_API=(
  'export class WasmRenderPlayer {'
  'constructor(bundle_json: string);'
  'getInterfaceJson(): string;'
  'setPublicParamJson(id: string, raw_value_json: string): string;'
  'setRoleColorJson(role: string, hex: string): string;'
  'setInputJson(slot: string, input_json: string): string;'
  'fireCueJson(cue_id: string, clock_json: string): string;'
  'setCueBeatsJson(beats_json: string): void;'
  'setDriverJson(driver: string, value_json: string, clock_json: string): string;'
  'goToSceneJson(scene_id: string, transition_json: string | null | undefined, clock_json: string): string;'
  'rollJson(seed: string, mode_json: string, policy_json: string, locked_json: string): string;'
  'resetSim(): void;'
  'tickJson(viewport_json: string, clock_json: string): string;'
  'export function evaluateProjectTimelineJson(entries_json: string, t_secs: number): string;'
  'export function seedToVec4(seed: string): Float32Array;'
  'export function upgradeLegacyModuleJson(raw_json: string): string;'
  'export function upgradeProjectJson(raw_json: string): string;'
  'readonly wasmrenderplayer_from_bundle_json:'
  'export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;'
  'export default function __wbg_init'
)
ARTWORK_API=(
  'export class WasmDotworkPlayer {'
  'constructor(bundle_json: string, options_json?: string | null)'
  'static preflightJson(bundle_json: string, capabilities_json?: string | null): string;'
  'static memory(): any;'
  'static fromBytes(bytes: Uint8Array | number[], options_json?: string | null): WasmDotworkPlayer;'
  'openFramePlan(y_sign: number, offset_alignment: number): number;'
  'framePlanJson(): string;'
  'evalFrame(): number;'
  'arenaPtr(): number;'
  'arenaLen(): number;'
  'statusPtr(): number;'
  'statusLen(): number;'
  'advance(dt_secs: number): void;'
  'setSurface(width_pts: number, height_pts: number, scale: number, mm_per_point?: number | null): void;'
  'interfaceJson(): string;'
  'drawableSize(): Uint32Array;'
  'frameJson(): string;'
  'renderFrameAtJson(secs: number): string;'
  'rollJson(seed: string | null | undefined, mode: string): string;'
  'takeEventsJson(): string;'
)
STUDIO_API=(
  'export class WasmRenderStudio {'
  'constructor(studio_doc_json: string, modules_array_json: string);'
  'registerCompiledShaderJson(module_id: string, shader_json: string): void;'
  'registerBundledAssetJson(hash_str: string, asset_json: string, bind_slot?: string | null): void;'
  'getDocumentJson(): string;'
  'executeJson(actor: string, origin_json: string, command_json: string): string;'
  'commandCatalogJson(): string;'
  'invokeCommandJson(actor: string, origin_json: string, name: string, args_json: string): string;'
  'evaluateLiveJson(viewport_json: string, clock_json: string): string;'
  'exportBundleJson(): string;'
  'export class WasmStudioProject {'
  'constructor(project_json: string);'
  'snapshotJson(): string;'
  'executeJson(cmd_json: string): string;'
  'evaluateTimelineJson(t_secs: number): string;'
)

# check <package> <must declare: yes|no studio API>
check() {
  local package="$1" studio="$2" dts="$STAGE/$1/$OUT_NAME.d.ts" js="$STAGE/$1/$OUT_NAME.js" line file
  for file in "${FILES[@]}"; do
    [ -s "$STAGE/$package/$file" ] || die "$package: wasm-pack wrote no $file."
  done
  for line in "${READER_API[@]}"; do
    grep -qF -- "$line" "$dts" || die "$package: $OUT_NAME.d.ts lost \`$line\`."
  done
  for line in "${ARTWORK_API[@]}"; do
    grep -qF -- "$line" "$dts" || die "$package: $OUT_NAME.d.ts lost \`$line\`."
  done
  for line in "${STUDIO_API[@]}"; do
    if [ "$studio" = yes ]; then
      grep -qF -- "$line" "$dts" || die "$package: $OUT_NAME.d.ts lost \`$line\`."
    fi
  done
  if [ "$studio" = no ] && grep -qE 'class (WasmRenderStudio|WasmStudioProject)' "$dts"; then
    die "$package: the reader exports studio classes; it must be built with --no-default-features."
  fi
  # A web-target module: it fetches or is handed its .wasm, never inlines it.
  # wasm-bindgen ≤0.2.99 writes `export function initSync(…)`;
  # 0.2.130 writes `export { initSync, __wbg_init as default };`.
  grep -qF "export function initSync" "$js" \
    || grep -qF "export { initSync" "$js" \
    || die "$package: $OUT_NAME.js is not a --target web module."
  grep -qF "${OUT_NAME}_bg.wasm" "$js" || die "$package: $OUT_NAME.js doesn't load ${OUT_NAME}_bg.wasm."
}

check pkg-studio yes
check pkg-reader no

# Swap each package in: the old one moves aside, the new one renames into place, the old one goes.
# The two renames are on one filesystem; if the second fails the old package comes back.
install_package() {
  local package="$1" file
  mkdir -p "$STAGE/next-$package"
  for file in "${FILES[@]}"; do
    mv "$STAGE/$package/$file" "$STAGE/next-$package/$file"
  done
  if [ -e "$WASM_DIR/$package" ]; then
    mv "$WASM_DIR/$package" "$STAGE/old-$package"
  fi
  if ! mv "$STAGE/next-$package" "$WASM_DIR/$package"; then
    [ -e "$STAGE/old-$package" ] && mv "$STAGE/old-$package" "$WASM_DIR/$package"
    die "couldn't move $package into place; the previous package is back."
  fi
  echo "build-rust-wasm: wrote libs/render-host/wasm/$package ($(wc -c < "$WASM_DIR/$package/${OUT_NAME}_bg.wasm" | tr -d ' ') bytes of wasm)"
}

install_package pkg-studio
install_package pkg-reader
