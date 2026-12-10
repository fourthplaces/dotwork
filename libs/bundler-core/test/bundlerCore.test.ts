import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  DraftOverlayController,
  resolveProjectRoot,
  stampJsxSourceAttributes,
} from '../src/index.ts';

test('stampJsxSourceAttributes stamps hand-written JSX tags and preserves existing provenance', () => {
  const input = [
    'export function Checkout() {',
    '  return (',
    '    <div className="wrap">',
    '      <button onClick={() => {}} disabled>Pay</button>',
    '      <span data-pc-id="kit/badge.pc#n1">Badge</span>',
    '    </div>',
    '  );',
    '}',
  ].join('\n');

  const out = stampJsxSourceAttributes(input, 'src/Checkout.tsx');
  assert.match(out, /<div className="wrap" data-dw-src="src\/Checkout\.tsx:3">/);
  assert.match(out, /<button onClick=\{\(\) => \{\}\} disabled data-dw-src="src\/Checkout\.tsx:4">/);
  assert.ok(
    !out.includes('data-pc-id="kit/badge.pc#n1" data-dw-src'),
    'must not double-stamp elements that already carry data-pc-id',
  );
});

test('resolveProjectRoot auto-detects nested design/*.dotproj like Mothership', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_bundler_root_'));
  try {
    const dotproj = path.join(tmp, 'design', 'app.dotproj');
    const appDir = path.join(tmp, 'apps', 'desktop');
    fs.mkdirSync(dotproj, { recursive: true });
    fs.mkdirSync(appDir, { recursive: true });

    const detected = resolveProjectRoot(appDir);
    assert.equal(detected, dotproj);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('DraftOverlayController resolves direct .pc and Mothership-style .pc.tsx / .pc.css paths', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dw_overlay_paths_'));
  try {
    const pcDir = path.join(tmp, 'pc');
    fs.mkdirSync(path.join(pcDir, 'kit'), { recursive: true });
    const ctrl = new DraftOverlayController({
      daemon: {
        endpoint: 'http://127.0.0.1:1',
        sessionId: 's1',
        projectRoot: tmp,
        repoRoot: tmp,
        spawned: false,
        async close() {},
      },
    });

    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc')), {
      pcRel: 'kit/button.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc.tsx')), {
      pcRel: 'kit/button.pc',
      kind: 'tsx',
    });
    assert.deepEqual(ctrl.resolvePcTarget(path.join(pcDir, 'kit/button.pc.css')), {
      pcRel: 'kit/button.pc',
      kind: 'css',
    });
    assert.equal(ctrl.resolvePcTarget(path.join(tmp, 'src/App.tsx')), null);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
