#!/usr/bin/env node
/**
 * Deterministic freshness gate for `libs/particle-host/wasm/pkg-brushwork`.
 *
 * Usage:
 *   node scripts/check-brushwork-wasm.mjs          # verify freshness (exits 1 if stale)
 *   node scripts/check-brushwork-wasm.mjs --write  # update .source-hash after rebuilding WASM
 */
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runWasmStampCheck } from './lib/wasm-stamp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

runWasmStampCheck({
  rootDir: ROOT,
  label: 'check-brushwork-wasm',
  pkgRelDir: 'libs/particle-host/wasm/pkg-brushwork',
  wasmFile: 'brushwork_wasm_bg.wasm',
  rootCrate: 'dotwork-brushwork-wasm',
  inputs: [
    'libs/rust/Cargo.toml',
    'libs/rust/dotwork-runtime/Cargo.toml',
    'libs/rust/dotwork-runtime/src',
    'libs/rust/dotwork-brushwork/Cargo.toml',
    'libs/rust/dotwork-brushwork/src',
    'libs/rust/dotwork-brushwork-wasm/Cargo.toml',
    'libs/rust/dotwork-brushwork-wasm/src',
  ],
  rebuildCmd: "RUSTC_WRAPPER='' bash scripts/build-brushwork-wasm.sh",
  staleSubject: 'Rust brushwork sources or binary',
});
