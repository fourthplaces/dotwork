#!/usr/bin/env node
// Bundles `libs/vite/src/index.ts` (including `@dotwork/bundler-core`) into a self-contained
// Node ESM entry `libs/vite/dist/index.mjs` so external Vite apps (like Mothership) can import
// `@dotwork/vite` directly with zero monorepo workspace resolution required.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadEsbuild } from './lib/load-esbuild.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ENTRY = path.join(ROOT, 'libs/vite/src/index.ts');
const OUT = path.join(ROOT, 'libs/vite/dist/index.mjs');

const esbuild = loadEsbuild(ROOT);
fs.mkdirSync(path.dirname(OUT), { recursive: true });
await esbuild.build({
  entryPoints: [ENTRY],
  outfile: OUT,
  bundle: true,
  format: 'esm',
  platform: 'node',
  target: ['node20'],
  external: ['vite'],
  alias: {
    '@dotwork/bundler-core': path.join(ROOT, 'libs/bundler-core/src/index.ts'),
  },
});
console.log(`wrote ${path.relative(ROOT, OUT)} (${fs.statSync(OUT).size} bytes)`);
