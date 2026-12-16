#!/usr/bin/env node
// `.machine` compiler runner for Dotwork (modeled on Mothership's `scripts/machine-build.mjs`).
// Resolves `machine` binary from: MACHINE_BIN_DIR > sibling
// ../tinkertank/target/release > .../debug > PATH.
//
// Usage:
//   node scripts/machine-build.mjs          # sync runtime + build all targets + closed-world check
//   node scripts/machine-build.mjs --ensure # sync runtime + build only when outputs are missing or stale
//   node scripts/machine-build.mjs --check  # closed-world check only
//   node scripts/machine-build.mjs --dev    # watch studio `.machine` + contexts/

import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const ROOT = resolve(import.meta.dirname, '..');
const BIN_NAME = `machine${process.platform === 'win32' ? '.exe' : ''}`;
const TINKERTANK_DIR_NAME = 'tinkertank';

const TS_TARGETS = [
  {
    name: 'studio',
    machinesDir: join(ROOT, 'libs/studio/machines'),
    outDir: join(ROOT, 'libs/studio/src/machines/contexts'),
    runtimeDir: join(ROOT, 'libs/studio/src/machines'),
    runtimeImport: '../runtime.ts',
    syncRuntime: true,
  },
  {
    name: 'desktop',
    machinesDir: join(ROOT, 'designers/dotwork-desktop/machines'),
    outDir: join(ROOT, 'designers/dotwork-desktop/src/machines/contexts'),
    runtimeDir: null,
    runtimeImport: '../runtime.ts',
    syncRuntime: false,
  },
];

export function findSiblingTinkertank(root = ROOT, env = process.env) {
  if (env.TINKERTANK_DIR) {
    const explicit = resolve(env.TINKERTANK_DIR);
    if (existsSync(join(explicit, 'libs/compiler/Cargo.toml'))) return explicit;
  }
  let dir = root;
  for (let i = 0; i < 6; i++) {
    const candidate = resolve(dir, '..', TINKERTANK_DIR_NAME);
    if (existsSync(join(candidate, 'libs/compiler/Cargo.toml'))) return candidate;
    const parent = resolve(dir, '..');
    if (parent === dir) break;
    dir = parent;
  }
  return null;
}

function newestMtimeMs(dir) {
  if (!existsSync(dir)) return 0;
  let best = 0;
  for (const ent of readdirSync(dir, { withFileTypes: true, recursive: true })) {
    if (!ent.isFile()) continue;
    const full = join(ent.parentPath ?? ent.path, ent.name);
    try {
      const m = statSync(full).mtimeMs;
      if (m > best) best = m;
    } catch {
      // ignore transient files
    }
  }
  return best;
}

export function resolveMachineBinary(root = ROOT, env = process.env) {
  const tinkerDir = findSiblingTinkertank(root, env);
  if (env.MACHINE_BIN_DIR) {
    const p = resolve(env.MACHINE_BIN_DIR, BIN_NAME);
    return { bin: p, tinkerDir, exists: existsSync(p) };
  }
  if (tinkerDir) {
    const relBin = join(tinkerDir, 'target/release', BIN_NAME);
    const dbgBin = join(tinkerDir, 'target/debug', BIN_NAME);
    const srcMtime = Math.max(
      newestMtimeMs(join(tinkerDir, 'libs/compiler/src')),
      existsSync(join(tinkerDir, 'libs/compiler/Cargo.toml'))
        ? statSync(join(tinkerDir, 'libs/compiler/Cargo.toml')).mtimeMs
        : 0,
    );
    const needRebuild = !existsSync(relBin) || statSync(relBin).mtimeMs < srcMtime;
    if (needRebuild && env.MACHINE_AUTO_BUILD !== '0') {
      const res = spawnSync('cargo', ['build', '--release'], {
        cwd: tinkerDir,
        env: { ...env, RUSTC_WRAPPER: '', CARGO_INCREMENTAL: '0' },
        stdio: 'inherit',
      });
      if (res.status === 0 && existsSync(relBin)) {
        return { bin: relBin, tinkerDir, exists: true };
      }
    }
    if (existsSync(relBin)) return { bin: relBin, tinkerDir, exists: true };
    if (existsSync(dbgBin)) return { bin: dbgBin, tinkerDir, exists: true };
  }
  return { bin: BIN_NAME, tinkerDir, exists: false };
}

function listMachineFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => f.endsWith('.machine'))
    .sort()
    .map((f) => join(dir, f));
}

function copyIfChanged(src, dst, transform = (s) => s) {
  if (!existsSync(src)) return;
  const next = transform(readFileSync(src, 'utf8'));
  if (existsSync(dst) && readFileSync(dst, 'utf8') === next) return;
  mkdirSync(resolve(dst, '..'), { recursive: true });
  writeFileSync(dst, next, 'utf8');
}

function runSync(bin, args) {
  const res = spawnSync(bin, args, { cwd: ROOT, stdio: 'inherit' });
  if (res.error) throw res.error;
  if (res.status !== 0) process.exit(res.status ?? 1);
}

function mtimeMs(p) {
  try {
    return statSync(p).mtimeMs;
  } catch {
    return 0;
  }
}

function targetFresh(target, files, tinkerDir) {
  const inputs = [...files];
  const outputs = [];
  if (target.syncRuntime && target.runtimeDir) {
    outputs.push(
      join(target.runtimeDir, 'runtime.ts'),
      join(target.runtimeDir, 'react.ts'),
      join(target.runtimeDir, 'testing.ts'),
    );
    if (tinkerDir) {
      inputs.push(
        join(tinkerDir, 'libs/runtime/index.ts'),
        join(tinkerDir, 'libs/runtime/react.ts'),
        join(tinkerDir, 'libs/runtime/testing.ts'),
      );
    }
  }
  for (const spec of files) {
    const name = spec.split(/[/\\]/).pop() ?? '';
    if (name === 'workspace.machine') continue;
    const stem = name.replace(/\.machine$/, '');
    outputs.push(join(target.outDir, `${stem}.gen.ts`));
  }
  let newestInput = 0;
  for (const inp of inputs) {
    const t = mtimeMs(inp);
    if (t > newestInput) newestInput = t;
  }
  for (const out of outputs) {
    const t = mtimeMs(out);
    if (t === 0 || t < newestInput) return false;
  }
  return true;
}

function main() {
  const mode = process.argv[2] ?? '--build';
  if (mode === '--ensure') {
    const tinkerDir = findSiblingTinkertank(ROOT);
    const stale = TS_TARGETS.filter((t) => {
      const files = listMachineFiles(t.machinesDir);
      return files.length > 0 && !targetFresh(t, files, tinkerDir);
    });
    if (stale.length === 0) return;
  }

  const { bin, tinkerDir, exists } = resolveMachineBinary();
  if (!exists && !process.env.MACHINE_BIN_DIR) {
    console.error('[machine-build] Could not locate `machine` binary in sibling tinkertank/');
    process.exit(1);
  }

  if (mode === '--check') {
    for (const target of TS_TARGETS) {
      const files = listMachineFiles(target.machinesDir);
      if (files.length === 0) continue;
      if (existsSync(target.outDir)) {
        runSync(bin, ['check', '--dir', target.outDir, ...files]);
      } else {
        runSync(bin, ['check', ...files]);
      }
    }
    return;
  }

  if (mode === '--dev') {
    const target = TS_TARGETS[0];
    const files = listMachineFiles(target.machinesDir);
    const child = spawn(
      bin,
      [
        'dev',
        '--emit',
        'ts',
        '--out',
        target.outDir,
        '--runtime',
        target.runtimeImport,
        '--check-dir',
        target.outDir,
        ...files,
      ],
      { cwd: ROOT, stdio: 'inherit' },
    );
    child.on('exit', (code) => process.exit(code ?? 0));
    return;
  }

  for (const target of TS_TARGETS) {
    const files = listMachineFiles(target.machinesDir);
    if (files.length === 0) continue;
    if (tinkerDir && target.syncRuntime && target.runtimeDir) {
      copyIfChanged(join(tinkerDir, 'libs/runtime/index.ts'), join(target.runtimeDir, 'runtime.ts'));
      copyIfChanged(join(tinkerDir, 'libs/runtime/react.ts'), join(target.runtimeDir, 'react.ts'));
      if (existsSync(join(tinkerDir, 'libs/runtime/testing.ts'))) {
        copyIfChanged(join(tinkerDir, 'libs/runtime/testing.ts'), join(target.runtimeDir, 'testing.ts'));
      }
    }
    mkdirSync(target.outDir, { recursive: true });
    runSync(bin, [
      'build',
      '--emit',
      'ts',
      '--out',
      target.outDir,
      '--runtime',
      target.runtimeImport,
      ...files,
    ]);
    runSync(bin, ['check', '--dir', target.outDir, ...files]);
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  main();
}
