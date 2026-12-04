#!/usr/bin/env node
// Build @dotwork/player:
// 1) Code-split ESM package outputs in `dist/` (engines as lazy chunks).
// 2) Self-contained single-file browser embed `dist/dotwork-player.js` (+ `dist/runtime_wasm_bg.wasm`)
//    so any static HTML page can drop in `<script type="module" src="dotwork-player.js"></script>`.
import { copyFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const pkgRoot = resolve(here, '..');
const readerWasmPath = resolve(pkgRoot, '../render-host/wasm/pkg-reader/runtime_wasm_bg.wasm');

const shared = {
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: true,
  outdir: 'dist',
  external: [
    'react',
    'react-dom',
    'react-dom/server',
    '@dotwork/particle-host',
    '@dotwork/render-host',
    '@dotwork/render-host/*',
  ],
  sourcemap: true,
  minify: false,
  logLevel: 'info',
};

await build({
  ...shared,
  entryPoints: {
    index: 'src/index.ts',
    react: 'src/react.ts',
    element: 'src/element.ts',
    embed: 'src/embed.ts',
    'engines/wgsl': 'src/engines/wgsl.ts',
    'engines/brushwork': 'src/engines/brushwork.ts',
    'engines/web-frame': 'src/engines/web-frame.ts',
  },
});

// Self-contained standalone drop-in embed (`dist/dotwork-player.js`) for static HTML pages.
await build({
  bundle: true,
  format: 'esm',
  target: 'es2022',
  platform: 'browser',
  splitting: false,
  minify: true,
  sourcemap: true,
  entryPoints: ['src/embed.ts'],
  outfile: 'dist/dotwork-player.js',
  logLevel: 'info',
});

mkdirSync(resolve(pkgRoot, 'dist'), { recursive: true });
copyFileSync(readerWasmPath, resolve(pkgRoot, 'dist/runtime_wasm_bg.wasm'));
