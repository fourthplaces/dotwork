#!/usr/bin/env node
// Bundles `libs/vite/src/index.ts` (including `@dotwork/bundler-core`) into a self-contained
// Node ESM entry `libs/vite/dist/index.mjs` so external Vite apps can import `@dotwork/vite`
// directly with zero monorepo workspace resolution required.
// Run with `--check` in CI/pre-commit to verify zero drift.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadEsbuild } from './lib/load-esbuild.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ENTRY = path.join(ROOT, 'libs/vite/src/index.ts');
const OUT = path.join(ROOT, 'libs/vite/dist/index.mjs');

const esbuild = loadEsbuild(ROOT);
const result = await esbuild.build({
  entryPoints: [ENTRY],
  bundle: true,
  format: 'esm',
  platform: 'node',
  target: ['node20'],
  write: false,
  external: ['vite'],
  alias: {
    '@dotwork/bundler-core': path.join(ROOT, 'libs/bundler-core/src/index.ts'),
  },
});

const outputText = result.outputFiles[0].text;
if (process.argv.includes('--check')) {
  const existing = fs.existsSync(OUT) ? fs.readFileSync(OUT, 'utf8') : '';
  if (existing !== outputText) {
    console.error(
      'libs/vite/dist/index.mjs is out of date. Run: node scripts/build-vite-plugin.mjs',
    );
    process.exit(1);
  }
  console.log('libs/vite/dist/index.mjs is up to date.');
  process.exit(0);
}

fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, outputText, 'utf8');
console.log(`wrote ${path.relative(ROOT, OUT)} (${outputText.length} bytes)`);
