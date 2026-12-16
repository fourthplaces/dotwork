#!/usr/bin/env node
/**
 * Deterministic freshness gate for `libs/render-host/wasm/pkg-player`.
 *
 * Hashes every Rust source and manifest file that feeds `pkg-player` (`dotwork-runtime`,
 * `dotwork-wasm`, workspace `Cargo.toml`, and `Cargo.lock` transitive closure of `dotwork-wasm`)
 * and compares against `libs/render-host/wasm/pkg-player/.source-hash`.
 *
 * Usage:
 *   node scripts/check-player-wasm.mjs          # verify freshness (exits 1 if stale)
 *   node scripts/check-player-wasm.mjs --write  # update .source-hash after rebuilding WASM
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const PKG_DIR = path.join(ROOT, 'libs/render-host/wasm/pkg-player');
const WASM_PATH = path.join(PKG_DIR, 'player_wasm_bg.wasm');
const STAMP_PATH = path.join(PKG_DIR, '.source-hash');

const INPUTS = [
  'libs/rust/Cargo.toml',
  'libs/rust/dotwork-runtime/Cargo.toml',
  'libs/rust/dotwork-runtime/src',
  'libs/rust/dotwork-wasm/Cargo.toml',
  'libs/rust/dotwork-wasm/src',
];

const CARGO_LOCK_PATH = path.join(ROOT, 'libs/rust/Cargo.lock');

function computePlayerLockClosure() {
  if (!fs.existsSync(CARGO_LOCK_PATH)) return '';
  const text = fs.readFileSync(CARGO_LOCK_PATH, 'utf8');
  const blocks = text.split(/\n\[\[package\]\]\n/).slice(1);
  const byName = new Map();
  for (const block of blocks) {
    const nameMatch = /^name\s*=\s*"([^"]+)"/m.exec(block);
    const verMatch = /^version\s*=\s*"([^"]+)"/m.exec(block);
    if (!nameMatch || !verMatch) continue;
    const sourceMatch = /^source\s*=\s*"([^"]+)"/m.exec(block);
    const checksumMatch = /^checksum\s*=\s*"([^"]+)"/m.exec(block);
    const depsBlock = /^dependencies\s*=\s*\[([\s\S]*?)\]/m.exec(block);
    const deps = [];
    if (depsBlock) {
      for (const m of depsBlock[1].matchAll(/"([^"\s]+)/g)) {
        deps.push(m[1]);
      }
    }
    const entry = {
      name: nameMatch[1],
      version: verMatch[1],
      source: sourceMatch?.[1] ?? '',
      checksum: checksumMatch?.[1] ?? '',
      deps,
    };
    if (!byName.has(entry.name)) byName.set(entry.name, []);
    byName.get(entry.name).push(entry);
  }
  const visited = new Set();
  const queue = ['dotwork-wasm'];
  const lines = [];
  while (queue.length > 0) {
    const name = queue.shift();
    if (visited.has(name)) continue;
    visited.add(name);
    for (const pkg of byName.get(name) ?? []) {
      lines.push(`${pkg.name}@${pkg.version}|${pkg.source}|${pkg.checksum}`);
      for (const dep of pkg.deps) {
        if (!visited.has(dep)) queue.push(dep);
      }
    }
  }
  return lines.sort().join('\n');
}

function collectFiles(relPath, out) {
  const full = path.join(ROOT, relPath);
  if (!fs.existsSync(full)) return;
  const st = fs.statSync(full);
  if (st.isFile()) {
    out.push(relPath);
    return;
  }
  if (st.isDirectory()) {
    const entries = fs.readdirSync(full).sort();
    for (const entry of entries) {
      collectFiles(path.join(relPath, entry), out);
    }
  }
}

function computeSourceHash() {
  const files = [];
  for (const input of INPUTS) collectFiles(input, files);
  files.sort();
  const hash = crypto.createHash('sha256');
  for (const rel of files) {
    hash.update(rel);
    hash.update('\0');
    hash.update(fs.readFileSync(path.join(ROOT, rel)));
    hash.update('\0');
  }
  hash.update('Cargo.lock#dotwork-wasm\0');
  hash.update(computePlayerLockClosure());
  hash.update('\0');
  return hash.digest('hex');
}

function computeWasmHash() {
  return crypto.createHash('sha256').update(fs.readFileSync(WASM_PATH)).digest('hex');
}

const writeMode = process.argv.includes('--write');

if (!fs.existsSync(WASM_PATH) || fs.statSync(WASM_PATH).size === 0) {
  console.error('check-player-wasm: missing libs/render-host/wasm/pkg-player/player_wasm_bg.wasm');
  console.error("Run: RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh");
  process.exit(1);
}

const actualSource = computeSourceHash();
const actualWasm = computeWasmHash();
const actualStamp = `source=${actualSource}\nwasm=${actualWasm}`;

if (writeMode) {
  fs.writeFileSync(STAMP_PATH, `${actualStamp}\n`, 'utf8');
  console.log(`check-player-wasm: stamped source=${actualSource.slice(0, 12)} wasm=${actualWasm.slice(0, 12)} -> .source-hash`);
  process.exit(0);
}

if (!fs.existsSync(STAMP_PATH)) {
  console.error('check-player-wasm: missing .source-hash stamp in pkg-player.');
  console.error("Run: RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh");
  process.exit(1);
}

const recorded = fs.readFileSync(STAMP_PATH, 'utf8').trim();
if (recorded !== actualStamp) {
  console.error('check-player-wasm: pkg-player WASM is STALE relative to Rust runtime/wasm sources or binary!');
  console.error(`  recorded:\n    ${recorded.replace(/\n/g, '\n    ')}`);
  console.error(`  current:\n    ${actualStamp.replace(/\n/g, '\n    ')}`);
  console.error("Run: RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh");
  process.exit(1);
}

console.log(`check-player-wasm: fresh (source=${actualSource.slice(0, 12)} wasm=${actualWasm.slice(0, 12)})`);
