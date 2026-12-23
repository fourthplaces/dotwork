#!/usr/bin/env node
// Fast Dotwork / Paperclip binary runner.
// Prefers prebuilt `libs/rust/target/{release,debug}/<bin>` (~5ms startup) and falls back to
// `cargo run` only when the prebuilt binary is missing. Automatically discovers Paperclip paths
// from `dotwork.toml` when no explicit paths are passed.

import { spawnSync } from 'node:child_process';
import { existsSync, statSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadDotworkConfig } from './dotwork-config.mjs';

const BIN_EXT = process.platform === 'win32' ? '.exe' : '';

/**
 * Locate a prebuilt Rust binary in `libs/rust/target/{release,debug}` (or `DOTWORK_BIN_DIR`).
 * When both `release` and `debug` exist, prefers whichever binary is newer (breaking ties in
 * favor of `release`) so freshly compiled `debug` binaries aren't silently shadowed by stale
 * `release` builds.
 * @param {string} repoRoot
 * @param {string} binName
 * @returns {string | null}
 */
export function resolvePrebuiltBin(repoRoot, binName) {
  if (process.env.DOTWORK_FORCE_CARGO === '1') return null;
  const fileName = `${binName}${BIN_EXT}`;
  if (process.env.DOTWORK_BIN_DIR) {
    const explicit = resolve(process.env.DOTWORK_BIN_DIR, fileName);
    if (existsSync(explicit)) return explicit;
  }
  const candidates = [
    resolve(repoRoot, 'libs/rust/target/release', fileName),
    resolve(repoRoot, 'libs/rust/target/debug', fileName),
    resolve(repoRoot, '../paperclip-next/target/release', fileName),
    resolve(repoRoot, '../paperclip-next/target/debug', fileName),
  ].filter((p) => existsSync(p));
  if (candidates.length === 0) return null;
  candidates.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
  return candidates[0];
}

/**
 * Expand missing path arguments for Paperclip CLI binaries using `dotwork.toml`.
 * Never overrides explicitly passed files or `--dir` arguments.
 *
 * @param {string} binName
 * @param {string[]} rawArgs
 * @param {ReturnType<typeof loadDotworkConfig>} config
 * @returns {string[]}
 */
export function expandBinArgs(binName, rawArgs, config) {
  const args = [...rawArgs];
  if (args.includes('-h') || args.includes('--help')) {
    return args;
  }

  if (binName === 'pc-react' || binName === 'pc-dom') {
    let hasExplicitInput = false;
    for (let i = 0; i < args.length; i += 1) {
      const a = args[i];
      if (a === '--dir') {
        hasExplicitInput = true;
        i += 1;
      } else if (a === '--changed' || a === '--out-dir' || a === '-o' || a === '--runtime' || a === '--token-prefix') {
        i += 1;
      } else if (!a.startsWith('-')) {
        hasExplicitInput = true;
      }
    }
    if (!hasExplicitInput) {
      if (binName === 'pc-react' && config.paperclip.emitDts && !args.includes('--dts')) {
        args.push('--dts');
      }
      for (const dir of config.paperclip.dirs) {
        args.push('--dir', dir);
      }
      for (const entry of config.paperclip.entries) {
        args.push(entry);
      }
    }
    return args;
  }

  if (binName === 'pc-fmt') {
    const hasExplicitInput = args.some((a) => !a.startsWith('-'));
    if (!hasExplicitInput) {
      for (const dir of config.paperclip.dirs) {
        args.push(dir);
      }
      for (const entry of config.paperclip.entries) {
        args.push(entry);
      }
    }
    return args;
  }

  if (binName === 'pc-tokens') {
    let hasExplicitInput = false;
    for (let i = 0; i < args.length; i += 1) {
      const a = args[i];
      if (a === '--format' || a === '-f' || a === '--out' || a === '-o') {
        i += 1;
      } else if (!a.startsWith('-')) {
        hasExplicitInput = true;
      }
    }
    if (!hasExplicitInput && config.paperclip.tokensEntry) {
      args.push(config.paperclip.tokensEntry);
    }
    return args;
  }

  return args;
}

/**
 * Build the command + argv to run `binName` with `args`.
 * @param {string} repoRoot
 * @param {string} binName
 * @param {string[]} args
 */
export function buildBinCommand(repoRoot, binName, args) {
  const prebuilt = resolvePrebuiltBin(repoRoot, binName);
  if (prebuilt) {
    return { cmd: prebuilt, args };
  }
  const isPaperclipBin = binName.startsWith('pc-');
  const pcManifest = resolve(repoRoot, '../paperclip-next/Cargo.toml');
  const manifest =
    isPaperclipBin && existsSync(pcManifest)
      ? pcManifest
      : resolve(repoRoot, 'libs/rust/Cargo.toml');
  return {
    cmd: 'cargo',
    args: ['run', '--quiet', '--manifest-path', manifest, '--bin', binName, '--', ...args],
  };
}

function main() {
  const [binName, ...rest] = process.argv.slice(2);
  if (!binName) {
    console.error('Usage: node scripts/pc-bin.mjs <pc-react|pc-fmt|pc-tokens|dotwork> [args...]');
    process.exit(2);
  }

  const config = loadDotworkConfig(process.cwd());
  const repoRoot = config.rootDir;
  const expandedArgs = expandBinArgs(binName, rest, config);
  const { cmd, args } = buildBinCommand(repoRoot, binName, expandedArgs);

  const result = spawnSync(cmd, args, {
    cwd: repoRoot,
    stdio: 'inherit',
    env: { ...process.env, RUSTC_WRAPPER: '' },
  });

  if (result.error) {
    console.error(`[pc-bin] failed to spawn ${cmd}: ${result.error.message}`);
    process.exit(1);
  }
  process.exit(result.status ?? 1);
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  main();
}
