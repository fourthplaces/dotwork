#!/usr/bin/env node
/**
 * Deterministic freshness gate for `libs/render-host/wasm/pkg-player`.
 *
 * Usage:
 *   node scripts/check-player-wasm.mjs          # verify freshness (exits 1 if stale)
 *   node scripts/check-player-wasm.mjs --write  # update .source-hash after rebuilding WASM
 */
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runWasmStampCheck } from './lib/wasm-stamp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

runWasmStampCheck({
  rootDir: ROOT,
  label: 'check-player-wasm',
  pkgRelDir: 'libs/render-host/wasm/pkg-player',
  wasmFile: 'player_wasm_bg.wasm',
  rootCrate: 'dotwork-wasm',
  inputs: [
    'libs/rust/Cargo.toml',
    'libs/rust/dotwork-runtime/Cargo.toml',
    'libs/rust/dotwork-runtime/src',
    'libs/rust/dotwork-wasm/Cargo.toml',
    'libs/rust/dotwork-wasm/src',
  ],
  rebuildCmd: "RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh",
  staleSubject: 'Rust runtime/wasm sources or binary',
});
