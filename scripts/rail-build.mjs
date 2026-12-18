#!/usr/bin/env node
// Compiles Studio `.pc` + `.machine` + `.rail` Metal panels end-to-end:
//   dotwork ui-manifest -> machine inspect --json -> rail build -> dotwork rail-mounts --target dom
//
// Usage:
//   node scripts/rail-build.mjs

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { resolveMachineBinary } from './machine-build.mjs';
import { resolvePrebuiltBin } from './pc-bin.mjs';

const ROOT = resolve(import.meta.dirname, '..');

const PANELS = [
  {
    name: 'quickFind',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/quick-find.pc',
    machines: ['libs/studio/machines/quickFind.machine', 'libs/studio/machines/types.machine'],
    rail: 'libs/studio/rails/quickFind.rail',
    outDir: 'libs/ui/src/mounts/quickFind',
    tokenPrefix: 'dw',
  },
  {
    name: 'filesNav',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/files-nav.pc',
    machines: ['libs/studio/machines/filesNav.machine', 'libs/studio/machines/types.machine'],
    rail: 'libs/studio/rails/filesNav.rail',
    outDir: 'libs/ui/src/mounts/filesNav',
    tokenPrefix: 'dw',
  },
];

function findRailBin() {
  if (process.env.RAIL_BIN) return process.env.RAIL_BIN;
  for (const rel of ['../airail/target/release/rail', '../airail/target/debug/rail']) {
    const p = resolve(ROOT, rel);
    if (existsSync(p)) return p;
  }
  return 'rail';
}

function run(cmd, args, opts = {}) {
  const res = spawnSync(cmd, args, {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    ...opts,
  });
  if (res.error) throw res.error;
  if (res.status !== 0) {
    console.error(`[rail-build] failed: ${cmd} ${args.join(' ')}`);
    if (res.stdout) console.error(res.stdout);
    if (res.stderr) console.error(res.stderr);
    process.exit(res.status ?? 1);
  }
  return res.stdout ?? '';
}

const dotworkBin = resolvePrebuiltBin(ROOT, 'dotwork');
if (!dotworkBin) {
  console.error('[rail-build] prebuilt `dotwork` binary not found in libs/rust/target/{release,debug}. Run cargo build --bin dotwork first.');
  process.exit(1);
}
const { bin: machineBin } = resolveMachineBinary(ROOT);
const railBin = findRailBin();

const tmp = mkdtempSync(join(tmpdir(), 'dotwork-rail-build-'));
try {
  for (const panel of PANELS) {
    const work = join(tmp, panel.name);
    mkdirSync(work, { recursive: true });
    const uiManifestPath = join(work, 'ui.manifest.json');
    const machineManifestPath = join(work, 'machine.manifest.json');
    const railOutDir = join(work, 'rail-out');

    const uiJson = run(dotworkBin, ['ui-manifest', panel.pc]);
    writeFileSync(uiManifestPath, uiJson, 'utf8');

    const machineJson = run(machineBin, ['inspect', ...panel.machines, '--json']);
    writeFileSync(machineManifestPath, machineJson, 'utf8');

    run(railBin, [
      'build',
      panel.rail,
      '--ui',
      uiManifestPath,
      '--machine',
      machineManifestPath,
      '--out',
      railOutDir,
    ]);

    const outAbs = join(ROOT, panel.outDir);
    mkdirSync(outAbs, { recursive: true });
    const mountArgs = [
      'rail-mounts',
      join(railOutDir, 'topology.v1.json'),
      '--pc',
      panel.pc,
      '--runtime',
      '@dotwork/pc-dom',
      '--out',
      outAbs,
      '--target',
      'dom',
    ];
    if (panel.tokenPrefix) {
      mountArgs.push('--token-prefix', panel.tokenPrefix);
    }
    run(dotworkBin, mountArgs);
    console.log(`[rail-build] OK ${panel.name} -> ${panel.outDir}`);
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
