import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

function compareSemver(a, b) {
  const pa = a.split('.').map((n) => Number.parseInt(n, 10) || 0);
  const pb = b.split('.').map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i += 1) {
    const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (diff !== 0) return diff;
  }
  return 0;
}

/**
 * Shared esbuild resolver for root scripts: tries Node resolution, workspace packages,
 * then the highest semver `esbuild@*` entry in `node_modules/.pnpm`.
 */
export function loadEsbuild(rootDir) {
  const require = createRequire(import.meta.url);
  try {
    return require('esbuild');
  } catch {
    for (const pkgJson of [
      path.join(rootDir, 'designers/dotwork-web/app/package.json'),
      path.join(rootDir, 'designers/dotwork-desktop/package.json'),
    ]) {
      if (fs.existsSync(pkgJson)) {
        try {
          return createRequire(pkgJson)('esbuild');
        } catch {
          // try next workspace package
        }
      }
    }
    const pnpmDir = path.join(rootDir, 'node_modules/.pnpm');
    if (fs.existsSync(pnpmDir)) {
      const esbuildDir = fs
        .readdirSync(pnpmDir)
        .filter((d) => d.startsWith('esbuild@'))
        .sort((a, b) => {
          const va = a.slice('esbuild@'.length).split('_')[0];
          const vb = b.slice('esbuild@'.length).split('_')[0];
          return compareSemver(va, vb);
        })
        .at(-1);
      if (esbuildDir) {
        return require(path.join(pnpmDir, esbuildDir, 'node_modules/esbuild'));
      }
    }
    console.error('Could not locate esbuild via Node resolution or node_modules/.pnpm');
    process.exit(1);
  }
}
