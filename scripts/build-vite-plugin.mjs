#!/usr/bin/env node
// Bundles `libs/vite/src/index.ts` (including `@dotwork/bundler-core`) into a self-contained
// Node ESM entry `libs/vite/dist/index.mjs` so external Vite apps (like Mothership) can import
// `@dotwork/vite` directly with zero monorepo workspace resolution required.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ENTRY = path.join(ROOT, 'libs/vite/src/index.ts');
const OUT = path.join(ROOT, 'libs/vite/dist/index.mjs');

function loadEsbuild() {
  const require = createRequire(import.meta.url);
  try {
    return require('esbuild');
  } catch {
    const pnpmDir = path.join(ROOT, 'node_modules/.pnpm');
    const esbuildDir = fs
      .readdirSync(pnpmDir)
      .filter((d) => d.startsWith('esbuild@'))
      .sort()
      .at(-1);
    return require(path.join(pnpmDir, esbuildDir, 'node_modules/esbuild'));
  }
}

const esbuild = loadEsbuild();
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
