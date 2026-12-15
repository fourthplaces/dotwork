#!/usr/bin/env node
/**
 * Deterministic freshness gate for `libs/particle-host/wasm/pkg-brushwork`.
 *
 * Hashes every Rust source/manifest file that feeds `pkg-brushwork` (`dotwork-brushwork`,
 * `dotwork-brushwork-wasm`, and `dotwork-runtime/src/schema/book.rs`) and compares against
 * `libs/particle-host/wasm/pkg-brushwork/.source-hash`.
 *
 * Usage:
 *   node scripts/check-brushwork-wasm.mjs          # verify freshness (exits 1 if stale)
 *   node scripts/check-brushwork-wasm.mjs --write  # update .source-hash after rebuilding WASM
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const PKG_DIR = path.join(ROOT, 'libs/particle-host/wasm/pkg-brushwork');
const WASM_PATH = path.join(PKG_DIR, 'brushwork_wasm_bg.wasm');
const STAMP_PATH = path.join(PKG_DIR, '.source-hash');

const INPUTS = [
  'libs/rust/dotwork-brushwork/Cargo.toml',
  'libs/rust/dotwork-brushwork/src',
  'libs/rust/dotwork-brushwork-wasm/Cargo.toml',
  'libs/rust/dotwork-brushwork-wasm/src',
  'libs/rust/dotwork-runtime/src/schema/book.rs',
];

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
  return hash.digest('hex');
}

const writeMode = process.argv.includes('--write');

if (!fs.existsSync(WASM_PATH) || fs.statSync(WASM_PATH).size === 0) {
  console.error('check-brushwork-wasm: missing libs/particle-host/wasm/pkg-brushwork/brushwork_wasm_bg.wasm');
  console.error('Run: RUSTC_WRAPPER=\'\' bash scripts/build-brushwork-wasm.sh');
  process.exit(1);
}

const actual = computeSourceHash();

if (writeMode) {
  fs.writeFileSync(STAMP_PATH, `${actual}\n`, 'utf8');
  console.log(`check-brushwork-wasm: stamped ${actual.slice(0, 12)} -> .source-hash`);
  process.exit(0);
}

if (!fs.existsSync(STAMP_PATH)) {
  console.error('check-brushwork-wasm: missing .source-hash stamp in pkg-brushwork.');
  console.error('Run: RUSTC_WRAPPER=\'\' bash scripts/build-brushwork-wasm.sh');
  process.exit(1);
}

const recorded = fs.readFileSync(STAMP_PATH, 'utf8').trim();
if (recorded !== actual) {
  console.error('check-brushwork-wasm: pkg-brushwork WASM is STALE relative to Rust brushwork sources!');
  console.error(`  recorded: ${recorded}`);
  console.error(`  current:  ${actual}`);
  console.error('Run: RUSTC_WRAPPER=\'\' bash scripts/build-brushwork-wasm.sh');
  process.exit(1);
}

console.log(`check-brushwork-wasm: fresh (${actual.slice(0, 12)})`);
