import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { spawnSync } from 'node:child_process';
import test from 'node:test';

const checker = join(import.meta.dirname, 'check-walls.mjs');
function check(files) {
  const root = mkdtempSync(join(tmpdir(), 'dotwork-walls-'));
  try {
    for (const folder of ['libs/machine', 'libs/stage-protocol', 'libs/particle-shapes', 'libs/particle-host', 'libs/render-host', 'designers/dotwork-web/ui', 'designers/dotwork-web/app']) {
      mkdirSync(join(root, folder), { recursive: true });
    }
    for (const [path, text] of Object.entries(files)) {
      const full = join(root, path);
      mkdirSync(dirname(full), { recursive: true });
      writeFileSync(full, text);
    }
    const run = spawnSync(process.execPath, [checker, '--root', root], { encoding: 'utf8' });
    assert.ifError(run.error);
    return { status: run.status, output: run.stdout + run.stderr };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test('both designers may use shared libraries and web app may use its own UI', () => {
  const run = check({
    'libs/stage-protocol/package.json': '{"name":"@dotwork/stage-protocol"}',
    'designers/dotwork-web/ui/package.json': '{"name":"@dotwork/ui"}',
    'designers/dotwork-web/ui/src/index.ts': "export { view } from './view.ts';",
    'designers/dotwork-web/ui/src/view.ts': 'export const view = 1;',
    'designers/dotwork-web/app/src/main.tsx': "import { view } from '@dotwork/ui';",
    'designers/native-studio/host.js': "import '@dotwork/stage-protocol';",
  });
  assert.equal(run.status, 0, run.output);
});

for (const statement of [
  "import '../../designers/dotwork-web/app/view.js';",
  "export { view } from '../../designers/dotwork-web/app/view.js';",
  "const view = import('../../designers/dotwork-web/app/view.js');",
  "const view = require('../../designers/dotwork-web/app/view.js');",
]) {
  test(`wall 13 rejects shared scripts importing a designer: ${statement}`, () => {
    const run = check({ 'libs/tools/build.js': statement });
    assert.equal(run.status, 1, run.output);
    assert.match(run.output, /wall 13/);
  });
}

test('wall 13 resolves package aliases and manifest dependencies', () => {
  const run = check({
    'designers/dotwork-web/ui/package.json': '{"name":"@dotwork/ui"}',
    'libs/helper/src/index.ts': "import type { View } from '@dotwork/ui';",
    'libs/helper/package.json': '{"name":"helper","devDependencies":{"@dotwork/ui":"workspace:*"}}',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 13  libs\/helper\/src\/index.ts/);
  assert.match(run.output, /wall 13  libs\/helper\/package.json/);
});

test('wall 14 rejects cross-designer paths and package aliases', () => {
  const run = check({
    'designers/dotwork-web/ui/package.json': '{"name":"@dotwork/ui"}',
    'designers/native-studio/host.js': "import '../dotwork-web/app/view.js';\nimport '@dotwork/ui';",
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 14/g) ?? []).length, 2, run.output);
});

test('walls cover Cargo path dependencies, Swift packages and module imports', () => {
  const run = check({
    'libs/rust/core/Cargo.toml': '[dependencies]\nshell = { path = "../../../designers/native" }',
    'designers/native/Engine/Package.swift': 'let package = Package(name: "NativeEngine")',
    'libs/swift/Package.swift': '.package(path: "../../designers/native/Engine")',
    'libs/swift/Bridge.swift': 'import NativeEngine',
    'designers/web/Cargo.toml': '[dependencies]\nshell = { path = "../native" }',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 13/g) ?? []).length, 3, run.output);
  assert.match(run.output, /wall 14/);
});

test('walls cover stylesheet imports and C headers', () => {
  const run = check({
    'libs/helper/style.css': '@import "../../designers/dotwork-web/ui/styles.css";',
    'libs/native/bridge.h': '#include "../../designers/native-studio/BridgeKit/bridge.h"',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 13/g) ?? []).length, 2, run.output);
});

test('moved web domains still enforce sibling imports, purity and dispatch ownership', () => {
  const run = check({
    'designers/dotwork-web/app/src/domains/stage/reducer.ts': "import '../canvas/state.ts';\nconst t = Date.now();",
    'designers/dotwork-web/app/src/domains/stage/engine.ts': "dispatch({ type: 'canvas/Changed' });",
    'libs/particle-shapes/src/bad.js': "import '../../machine/src/index.ts';",
  });
  assert.equal(run.status, 1, run.output);
  for (const wall of [1, 6, 7, 12]) assert.match(run.output, new RegExp(`wall ${wall} `));
});

test('wall 15 keeps libs/rust/dotwork-core pure and zero-I/O', () => {
  const run = check({
    'libs/rust/dotwork-core/Cargo.toml': '[dependencies]\nwgpu = "24"\n',
    'libs/rust/dotwork-core/src/bad.rs': 'use std::fs;\nuse dotwork_studio::Host;\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 15/g) ?? []).length, 3, run.output);
});

test('wall 16 enforces zero external host leakage in libs/ and designers/dotwork-web/', () => {
  const run = check({
    'libs/rust/dotwork-core/src/leak.rs': '// layerthing reference\n',
    'libs/player/src/leak.ts': 'export const ext = ".layerthing";\n',
    'designers/dotwork-web/app/src/leak.ts': 'export const s = "LTDials";\n',
    'libs/spices/leak.wgsl': '// lt_vertex\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 16/g) ?? []).length, 4, run.output);
});
