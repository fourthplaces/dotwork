#!/usr/bin/env node
// Compiles (or drift-checks) Studio `.pc` + `.machine` + `.rail` Metal panels end-to-end:
//   dotwork ui-manifest -> machine inspect --json -> rail build -> dotwork rail-mounts --target dom
//
// Emits thin, zero-duplication `.metal.{mjs,d.ts}` mounts importing directly from the shared
// `pc:dom` / `pc:build` outputs in `libs/ui/src/studio-ui.dotproj/pc/` (no duplicated icon/CSS bloat).
//
// Usage:
//   node scripts/rail-build.mjs           # compile and write generated mounts into libs/ui/src/mounts/*
//   node scripts/rail-build.mjs --check   # verify committed mounts match freshly compiled output

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { resolveMachineBinary } from './machine-build.mjs';
import { resolvePrebuiltBin } from './pc-bin.mjs';

const ROOT = resolve(import.meta.dirname, '..');
const CHECK_MODE = process.argv.includes('--check');

const PANELS = [
  {
    name: 'quickFind',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/quick-find.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/quick-find.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/quick-find.pc.css',
    machines: ['libs/studio/machines/quickFind.machine', 'libs/studio/machines/types.machine'],
    rail: 'libs/studio/rails/quickFind.rail',
    outDir: 'libs/ui/src/mounts/quickFind',
    tokenPrefix: 'dw',
  },
  {
    name: 'filesNav',
    pc: 'libs/ui/src/studio-ui.dotproj/pc/files-nav.pc',
    pcDomImport: '../../studio-ui.dotproj/pc/files-nav.pc.dom.ts',
    cssImport: '../../studio-ui.dotproj/pc/files-nav.pc.css',
    machines: ['libs/studio/machines/filesNav.machine', 'libs/studio/machines/types.machine'],
    rail: 'libs/studio/rails/filesNav.rail',
    outDir: 'libs/ui/src/mounts/filesNav',
    tokenPrefix: 'dw',
  },
];

function findRailBin() {
  if (process.env.RAIL_BIN && existsSync(process.env.RAIL_BIN)) return process.env.RAIL_BIN;
  for (const rel of ['../airail/target/release/rail', '../airail/target/debug/rail']) {
    const p = resolve(ROOT, rel);
    if (existsSync(p)) return p;
  }
  const which = spawnSync('which', ['rail'], { encoding: 'utf8' });
  if (which.status === 0 && which.stdout?.trim()) return which.stdout.trim();
  return null;
}

function warnIfAirailRevDrifted() {
  const revPath = join(ROOT, '.airail-rev');
  const airailDir = resolve(ROOT, '../airail');
  if (!existsSync(revPath) || !existsSync(airailDir) || process.env.RAIL_ALLOW_UNPINNED === '1') return;
  const pinned = readFileSync(revPath, 'utf8').trim();
  const res = spawnSync('git', ['-C', airailDir, 'rev-parse', 'HEAD'], { encoding: 'utf8' });
  const actual = (res.stdout ?? '').trim();
  if (pinned && actual && actual !== pinned) {
    console.warn(`[rail-build] Warning: ../airail is at ${actual.slice(0, 12)}, but .airail-rev pins ${pinned.slice(0, 12)}.`);
  }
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
const railBin = findRailBin();

if (!dotworkBin || !railBin) {
  if (CHECK_MODE && process.env.RAIL_ALLOW_SKIP === '1') {
    for (const panel of PANELS) {
      const outAbs = join(ROOT, panel.outDir);
      if (!existsSync(outAbs) || readdirSync(outAbs).length === 0) {
        console.error(`[rail-check] missing generated mounts in ${panel.outDir}`);
        process.exit(1);
      }
    }
    console.warn('[rail-check] RAIL_ALLOW_SKIP=1: skipped recompilation check.');
    process.exit(0);
  }
  console.error(
    `[rail-build] missing required binary: ${!dotworkBin ? 'dotwork (run cargo build --bin dotwork)' : 'rail (build ../airail or set RAIL_BIN; set RAIL_ALLOW_SKIP=1 to skip in offline CI)'}`,
  );
  process.exit(1);
}

warnIfAirailRevDrifted();
const { bin: machineBin } = resolveMachineBinary(ROOT);

const tmp = mkdtempSync(join(tmpdir(), 'dotwork-rail-build-'));
try {
  let drifted = 0;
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

    const committedDir = join(ROOT, panel.outDir);
    const targetDir = CHECK_MODE ? join(work, 'mount-out') : committedDir;
    if (!CHECK_MODE && existsSync(targetDir)) {
      rmSync(targetDir, { recursive: true, force: true });
    }
    mkdirSync(targetDir, { recursive: true });

    const mountArgs = [
      'rail-mounts',
      join(railOutDir, 'topology.v1.json'),
      '--pc',
      panel.pc,
      '--runtime',
      '@dotwork/pc-dom',
      '--out',
      targetDir,
      '--target',
      'dom',
    ];
    if (panel.tokenPrefix) mountArgs.push('--token-prefix', panel.tokenPrefix);
    if (panel.pcDomImport) mountArgs.push('--pc-dom-import', panel.pcDomImport);
    if (panel.cssImport) mountArgs.push('--css-import', panel.cssImport);
    run(dotworkBin, mountArgs);

    if (CHECK_MODE) {
      const freshFiles = readdirSync(targetDir).sort();
      const committedFiles = existsSync(committedDir) ? readdirSync(committedDir).sort() : [];
      if (JSON.stringify(freshFiles) !== JSON.stringify(committedFiles)) {
        console.error(
          `[rail-check] DRIFT ${panel.name}: file set mismatch in ${panel.outDir}\n  expected: ${freshFiles.join(', ')}\n  actual:   ${committedFiles.join(', ')}`,
        );
        drifted += 1;
        continue;
      }
      for (const fname of freshFiles) {
        const expected = readFileSync(join(targetDir, fname), 'utf8');
        const actual = readFileSync(join(committedDir, fname), 'utf8');
        if (expected !== actual) {
          console.error(`[rail-check] DRIFT ${panel.name}: ${panel.outDir}/${fname} is out of date`);
          drifted += 1;
        }
      }
      if (drifted === 0) {
        console.log(`[rail-check] OK ${panel.name} (${freshFiles.length} files up to date)`);
      }
    } else {
      console.log(`[rail-build] OK ${panel.name} -> ${panel.outDir}`);
    }
  }
  if (CHECK_MODE && drifted > 0) {
    console.error(`[rail-check] ${drifted} file(s) drifted. Run: pnpm rail:build`);
    process.exit(1);
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
