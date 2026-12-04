// Single-source embed bundler: compiles `src/embed/embed-entry.ts` (which imports directly from `src/runtime/*`)
// into `assets/embed/embed.bundle.js` so there are zero hand-copied duplicate JS engine files.

import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const here = dirname(fileURLToPath(import.meta.url));
const pkgRoot = resolve(here, '..');
const repoRoot = resolve(pkgRoot, '../..');

const dotworkRequire = createRequire(resolve(repoRoot, 'apps/dotwork/package.json'));
const vitePkgPath = dotworkRequire.resolve('vite/package.json');
const viteRequire = createRequire(vitePkgPath);
const esbuild = viteRequire('esbuild');

await esbuild.build({
  entryPoints: [resolve(pkgRoot, 'src/embed/embed-entry.ts')],
  bundle: true,
  format: 'esm',
  target: 'es2022',
  outfile: resolve(pkgRoot, 'assets/embed/embed.bundle.js'),
  external: ['/render-reader/*'],
  define: {
    'import.meta.url': 'document.baseURI',
  },
});

console.log('Built packages/render-host/assets/embed/embed.bundle.js from src/runtime/*');
