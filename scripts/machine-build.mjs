#!/usr/bin/env node
// `.machine` compiler runner for Dotwork (modeled on Mothership's `scripts/machine-build.mjs`).
// Resolves `machine` binary from: MACHINE_BIN_DIR > sibling
// ../tinkertank/state-machine-language/v0/target/release > .../debug > PATH.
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
const TINKERTANK_V0_REL = 'tinkertank/state-machine-language/v0';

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

export function findSiblingTinkertankV0(root = ROOT, env = process.env) {
  if (env.TINKERTANK_DIR) {
    const explicit = resolve(env.TINKERTANK_DIR);
    const v0 = existsSync(join(explicit, 'Cargo.toml'))
      ? explicit
      : join(explicit, 'state-machine-language/v0');
    if (existsSync(join(v0, 'Cargo.toml'))) return v0;
  }
  let dir = root;
  for (let i = 0; i < 6; i++) {
    const candidate = resolve(dir, '..', TINKERTANK_V0_REL);
    if (existsSync(join(candidate, 'Cargo.toml'))) return candidate;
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
  const v0Dir = findSiblingTinkertankV0(root, env);
  if (env.MACHINE_BIN_DIR) {
    const p = resolve(env.MACHINE_BIN_DIR, BIN_NAME);
    return { bin: p, v0Dir, exists: existsSync(p) };
  }
  if (v0Dir) {
    const relBin = join(v0Dir, 'target/release', BIN_NAME);
    const dbgBin = join(v0Dir, 'target/debug', BIN_NAME);
    const srcMtime = Math.max(
      newestMtimeMs(join(v0Dir, 'src')),
      existsSync(join(v0Dir, 'Cargo.toml')) ? statSync(join(v0Dir, 'Cargo.toml')).mtimeMs : 0,
    );
    const needRebuild = !existsSync(relBin) || statSync(relBin).mtimeMs < srcMtime;
    if (needRebuild && env.MACHINE_AUTO_BUILD !== '0') {
      const res = spawnSync('cargo', ['build', '--release'], {
        cwd: v0Dir,
        env: { ...env, RUSTC_WRAPPER: '', CARGO_INCREMENTAL: '0' },
        stdio: 'inherit',
      });
      if (res.status === 0 && existsSync(relBin)) {
        return { bin: relBin, v0Dir, exists: true };
      }
    }
    if (existsSync(relBin)) return { bin: relBin, v0Dir, exists: true };
    if (existsSync(dbgBin)) return { bin: dbgBin, v0Dir, exists: true };
  }
  return { bin: BIN_NAME, v0Dir, exists: false };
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

function targetFresh(target, files, v0Dir) {
  const inputs = [...files];
  const outputs = [];
  if (target.syncRuntime && target.runtimeDir) {
    outputs.push(
      join(target.runtimeDir, 'runtime.ts'),
      join(target.runtimeDir, 'react.ts'),
      join(target.runtimeDir, 'testing.ts'),
    );
    if (v0Dir) {
      inputs.push(
        join(v0Dir, 'runtime/index.ts'),
        join(v0Dir, 'runtime/react.ts'),
        join(v0Dir, 'runtime/testing.ts'),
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
    const v0Dir = findSiblingTinkertankV0(ROOT);
    const stale = TS_TARGETS.filter((t) => {
      const files = listMachineFiles(t.machinesDir);
      return files.length > 0 && !targetFresh(t, files, v0Dir);
    });
    if (stale.length === 0) return;
  }

  const { bin, v0Dir, exists } = resolveMachineBinary();
  if (!exists && !process.env.MACHINE_BIN_DIR) {
    console.error('[machine-build] Could not locate `machine` binary in sibling tinkertank/state-machine-language/v0');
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
    if (v0Dir && target.syncRuntime && target.runtimeDir) {
      copyIfChanged(join(v0Dir, 'runtime/index.ts'), join(target.runtimeDir, 'runtime.ts'));
      copyIfChanged(
        join(v0Dir, 'runtime/react.ts'),
        join(target.runtimeDir, 'react.ts'),
        (s) => s.replace(/from '\.\/index(?:\.ts)?'/g, "from './runtime.ts'"),
      );
      if (existsSync(join(v0Dir, 'runtime/testing.ts'))) {
        copyIfChanged(
          join(v0Dir, 'runtime/testing.ts'),
          join(target.runtimeDir, 'testing.ts'),
          (s) => s.replace(/from '\.\/index(?:\.ts)?'/g, "from './runtime.ts'"),
        );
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
