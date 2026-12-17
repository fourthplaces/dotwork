import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

function computeCargoLockClosure(cargoLockPath, rootCrate) {
  if (!fs.existsSync(cargoLockPath)) return '';
  const text = fs.readFileSync(cargoLockPath, 'utf8');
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
  const queue = [rootCrate];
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

function collectFiles(rootDir, relPath, out) {
  const full = path.join(rootDir, relPath);
  if (!fs.existsSync(full)) return;
  const st = fs.statSync(full);
  if (st.isFile()) {
    out.push(relPath);
    return;
  }
  if (st.isDirectory()) {
    for (const entry of fs.readdirSync(full).sort()) {
      collectFiles(rootDir, path.join(relPath, entry), out);
    }
  }
}

/**
 * Shared deterministic freshness checker/writer for compiled Rust WASM packages.
 */
export function runWasmStampCheck({
  rootDir,
  label,
  pkgRelDir,
  wasmFile,
  rootCrate,
  inputs,
  rebuildCmd,
  staleSubject,
}) {
  const pkgDir = path.join(rootDir, pkgRelDir);
  const wasmPath = path.join(pkgDir, wasmFile);
  const stampPath = path.join(pkgDir, '.source-hash');
  const cargoLockPath = path.join(rootDir, 'libs/rust/Cargo.lock');
  const writeMode = process.argv.includes('--write');

  if (!fs.existsSync(wasmPath) || fs.statSync(wasmPath).size === 0) {
    console.error(`${label}: missing ${pkgRelDir}/${wasmFile}`);
    console.error(`Run: ${rebuildCmd}`);
    process.exit(1);
  }

  const files = [];
  for (const input of inputs) collectFiles(rootDir, input, files);
  files.sort();
  const hash = crypto.createHash('sha256');
  for (const rel of files) {
    hash.update(rel);
    hash.update('\0');
    hash.update(fs.readFileSync(path.join(rootDir, rel)));
    hash.update('\0');
  }
  hash.update(`Cargo.lock#${rootCrate}\0`);
  hash.update(computeCargoLockClosure(cargoLockPath, rootCrate));
  hash.update('\0');

  const actualSource = hash.digest('hex');
  const actualWasm = crypto.createHash('sha256').update(fs.readFileSync(wasmPath)).digest('hex');
  const actualStamp = `source=${actualSource}\nwasm=${actualWasm}`;

  if (writeMode) {
    fs.writeFileSync(stampPath, `${actualStamp}\n`, 'utf8');
    console.log(`${label}: stamped source=${actualSource.slice(0, 12)} wasm=${actualWasm.slice(0, 12)} -> .source-hash`);
    process.exit(0);
  }

  if (!fs.existsSync(stampPath)) {
    console.error(`${label}: missing .source-hash stamp in ${path.basename(pkgRelDir)}.`);
    console.error(`Run: ${rebuildCmd}`);
    process.exit(1);
  }

  const recorded = fs.readFileSync(stampPath, 'utf8').trim();
  if (recorded !== actualStamp) {
    console.error(`${label}: ${path.basename(pkgRelDir)} WASM is STALE relative to ${staleSubject}!`);
    console.error(`  recorded:\n    ${recorded.replace(/\n/g, '\n    ')}`);
    console.error(`  current:\n    ${actualStamp.replace(/\n/g, '\n    ')}`);
    console.error(`Run: ${rebuildCmd}`);
    process.exit(1);
  }

  console.log(`${label}: fresh (source=${actualSource.slice(0, 12)} wasm=${actualWasm.slice(0, 12)})`);
}
