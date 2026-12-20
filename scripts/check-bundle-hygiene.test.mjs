import assert from 'node:assert/strict';
import test from 'node:test';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { checkBundleHygiene, checkPlayerDist, checkStudioDist } from './check-bundle-hygiene.mjs';

function makeTempDir(t) {
  const dir = mkdtempSync(join(tmpdir(), 'dw-bundle-hygiene-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function seedCleanStudioAssets(assetsDir) {
  mkdirSync(assetsDir, { recursive: true });
  for (const name of [
    'ui-pc-dom-AAA.js',
    'studio-core-BBB.js',
    'designer-core-wasm-CCC.js',
    'ui-mounts-DDD.js',
    'engine-brushwork-EEE.js',
    'engine-html-FFF.js',
    'engine-skin-GGG.js',
    'engine-code-runtime-HHH.js',
  ]) {
    writeFileSync(join(assetsDir, name), `export const ok = "${name}";\n`, 'utf8');
  }
  writeFileSync(
    join(assetsDir, 'ui-pc-dom-AAA.css'),
    ':root { --dw-bg: #0f1216; } .box { padding: calc(var(--dw-space04, 12px) + 2px); }\n',
    'utf8',
  );
}

test('checkStudioDist passes on clean zero-React split bundles', (t) => {
  const root = makeTempDir(t);
  const assets = join(root, 'dist/assets');
  seedCleanStudioAssets(assets);
  const violations = [];
  checkStudioDist(root, 'studio', assets, violations);
  assert.deepEqual(violations, []);
});

test('checkStudioDist catches React leakage, unsplit monolith, and invalid CSS var()', (t) => {
  const root = makeTempDir(t);
  const assets = join(root, 'dist/assets');
  mkdirSync(assets, { recursive: true });
  writeFileSync(
    join(assets, 'index-MONO.js'),
    'const sym = Symbol.for("react.transitional.element"); export { sym };\n',
    'utf8',
  );
  writeFileSync(
    join(assets, 'index-MONO.css'),
    '.bad { width: calc(var(t.space04) + 2px); margin: var(----bad); }\n',
    'utf8',
  );
  const violations = [];
  checkStudioDist(root, 'studio', assets, violations);
  assert.ok(violations.some((v) => v.includes('missing expected split chunk prefix')));
  assert.ok(violations.some((v) => v.includes('react.transitional.element')));
  assert.ok(violations.some((v) => v.includes('invalid CSS var()')));
});

test('checkPlayerDist catches Tier-2 Studio/Tinkertank leakage and oversized player WASM', (t) => {
  const root = makeTempDir(t);
  const dist = join(root, 'libs/player/dist');
  mkdirSync(dist, { recursive: true });
  writeFileSync(join(dist, 'dotwork-player.js'), 'export const leak = () => createMachineGroup();\n', 'utf8');
  writeFileSync(join(dist, 'player_wasm_bg.wasm'), Buffer.alloc(1024 * 1024 + 16));
  const violations = [];
  checkPlayerDist(root, dist, violations);
  assert.ok(violations.some((v) => v.includes('Tier-2 leakage')));
  assert.ok(violations.some((v) => v.includes('exceeds 1 MiB cap')));
});

test('checkBundleHygiene passes against built Dotwork workspace dist outputs when present', (t) => {
  const root = resolve(import.meta.dirname, '..');
  const distDirs = [
    join(root, 'designers/dotwork-web/app/dist/assets'),
    join(root, 'designers/dotwork-desktop/dist/assets'),
    join(root, 'designers/dotwork-desktop/dist-embed/assets'),
    join(root, 'libs/player/dist'),
  ];
  if (!distDirs.every((d) => existsSync(d))) {
    t.skip('production dist artifacts not yet built in this clean checkout');
    return;
  }
  const violations = checkBundleHygiene(root);
  assert.deepEqual(violations, []);
});
