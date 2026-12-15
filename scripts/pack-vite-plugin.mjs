#!/usr/bin/env node
// Packs a standalone, zero-workspace-dep `@dotwork/vite` npm tarball (`dotwork-vite-<ver>.tgz`)
// suitable for GitHub Releases and encapsulated Dotwork projects.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const esbuildBin = path.join(repoRoot, 'node_modules/.pnpm/node_modules/.bin/esbuild');
const outDir = process.argv[2] ? path.resolve(process.argv[2]) : path.join(repoRoot, 'dist/releases');

const vitePkg = JSON.parse(fs.readFileSync(path.join(repoRoot, 'libs/vite/package.json'), 'utf8'));
const version = vitePkg.version || '0.1.0';

const stageDir = fs.mkdtempSync(path.join(os.tmpdir(), 'dotwork-vite-pack-'));
const distDir = path.join(stageDir, 'dist');
fs.mkdirSync(distDir, { recursive: true });
fs.mkdirSync(outDir, { recursive: true });

try {
  // 1. Bundle Node ESM Vite plugin (bundling @dotwork/bundler-core, leaving vite external)
  execFileSync(
    esbuildBin,
    [
      path.join(repoRoot, 'libs/vite/src/index.ts'),
      '--bundle',
      '--format=esm',
      '--platform=node',
      '--target=node20',
      '--external:vite',
      '--external:node:*',
      `--outfile=${path.join(distDir, 'index.mjs')}`,
    ],
    { stdio: 'inherit' },
  );

  // 2. Bundle browser ESM CanvasBridge (@dotwork/code-runtime/domCanvasBridge + @dotwork/stage-protocol)
  execFileSync(
    esbuildBin,
    [
      path.join(repoRoot, 'libs/code-runtime/src/domCanvasBridge.ts'),
      '--bundle',
      '--format=esm',
      '--platform=browser',
      '--target=es2022',
      `--outfile=${path.join(distDir, 'bridge.mjs')}`,
    ],
    { stdio: 'inherit' },
  );

  const pkgJson = {
    name: '@dotwork/vite',
    version,
    description: vitePkg.description,
    type: 'module',
    main: './dist/index.mjs',
    exports: {
      '.': './dist/index.mjs',
      './bridge': './dist/bridge.mjs',
    },
    files: ['dist'],
    peerDependencies: {
      vite: '^5.0.0 || ^6.0.0 || ^7.0.0 || ^8.0.0',
    },
    peerDependenciesMeta: {
      vite: { optional: true },
    },
  };
  fs.writeFileSync(path.join(stageDir, 'package.json'), JSON.stringify(pkgJson, null, 2) + '\n');

  const packedName = execFileSync('npm', ['pack', '--pack-destination', outDir], {
    cwd: stageDir,
    encoding: 'utf8',
  })
    .trim()
    .split('\n')
    .pop();

  console.log(`Packed standalone @dotwork/vite tarball: ${path.join(outDir, packedName)}`);
} finally {
  fs.rmSync(stageDir, { recursive: true, force: true });
}
