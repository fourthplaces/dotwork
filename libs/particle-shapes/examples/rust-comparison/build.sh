#!/usr/bin/env bash
# The two Rust Brushwork builds the comparison page loads. Runs from any directory.
#
#   bash libs/particle-shapes/examples/rust-comparison/build.sh
#
#   dist/brushwork-comparison/rust-before   libs/rust as committed at BASE
#   dist/brushwork-comparison/rust-after    libs/rust in this working tree, with `stroke-motion`
#   dist/brushwork-comparison/voyage.json   the Paperclip voyage passage, compiled by this tree
#
# BASE is read with `git archive` into a temporary directory. Nothing is checked out.
set -euo pipefail
unset CDPATH

BASE=30f00d1dfad293b0d531dcc6e348d3057bf10094
HERE="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
ROOT="$(cd -- "$HERE/../../../.." && pwd -P)"
OUT="$ROOT/dist/brushwork-comparison"
CACHE="$OUT/.cargo-target"
SHADERS=dotwork-compiler/src/shader

for tool in git tar wasm-pack; do
  command -v "$tool" >/dev/null || { echo "build.sh: $tool is not installed" >&2; exit 1; }
done
git -C "$ROOT" cat-file -e "$BASE^{commit}" 2>/dev/null || {
  echo "build.sh: commit $BASE is not in this clone (a shallow clone needs its history fetched)" >&2
  exit 1
}

scratch="$(mktemp -d "${TMPDIR:-/tmp}/brushwork-before.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT

git -C "$ROOT" archive --format=tar "$BASE" libs/rust | tar -xf - -C "$scratch"
# One compiler for both builds: the temporary directory is outside this tree's toolchain pin.
cp "$ROOT/rust-toolchain.toml" "$scratch/"

export CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_OPT_LEVEL=3

# build NAME CRATE_DIR [wasm-pack arguments...]
build() {
  local name="$1" crate="$2" rust="$3" out="$OUT/$1"
  shift 3
  mkdir -p "$out"
  # (a failed build must not leave an old engine beside new shaders)
  rm -f "$out/brushwork.js" "$out/brushwork_bg.wasm" \
    "$out/brushwork_strokes.wgsl" "$out/brushwork_present.wgsl"
  RUSTC_WRAPPER='' CARGO_TARGET_DIR="$CACHE/$name" wasm-pack build "$crate" \
    --target web --release --no-opt --no-pack --out-dir "$out" --out-name brushwork "$@"
  cp "$rust/$SHADERS/brushwork_strokes.wgsl" "$rust/$SHADERS/brushwork_present.wgsl" "$out/"
}

build rust-before "$scratch/libs/rust/dotwork-wasm" "$scratch/libs/rust"
build rust-after "$ROOT/libs/rust/dotwork-brushwork-wasm" "$ROOT/libs/rust"

# The multi-file Paperclip voyage (examples/paperclip/boat-voyage/pc/passage.pc), compiled to
# plain Book JSON. Written beside its final name and moved into place, so a failed compile
# never leaves a truncated or stale voyage.json.
voyage_tmp="$(mktemp "$OUT/.voyage.json.XXXXXX")"
trap 'rm -rf -- "$scratch"; rm -f -- "$voyage_tmp"' EXIT
RUSTC_WRAPPER='' CARGO_TARGET_DIR="$CACHE/voyage" cargo run --quiet --release \
  --manifest-path "$ROOT/libs/rust/Cargo.toml" -p dotwork-paperclip --example voyage_layers >"$voyage_tmp"
mv -f -- "$voyage_tmp" "$OUT/voyage.json"

echo "Built $OUT/rust-before, $OUT/rust-after and $OUT/voyage.json"
