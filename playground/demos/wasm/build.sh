#!/bin/sh
# Builds rust/ to journey.wasm, beside this file. Needs Rust with the wasm32-unknown-unknown target.
# (What Cargo makes on the way is kept out of the project: in CARGO_TARGET_DIR, or the system's temporary folder.)
set -e
here="$(cd "$(dirname "$0")" && pwd)"
out="${CARGO_TARGET_DIR:-${TMPDIR:-/tmp}/dotwork-journey-wasm}"
cargo build --manifest-path "$here/rust/Cargo.toml" --release --target wasm32-unknown-unknown --target-dir "$out"
cp "$out/wasm32-unknown-unknown/release/journey.wasm" "$here/journey.wasm"
ls -l "$here/journey.wasm"
