import { execFile } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import type { MountRefIdentity } from '@dotwork/bundler-core';
import type { DotworkViteOptions, DotworkVitePlugin } from './index.ts';

const execFileAsync = promisify(execFile);

export const VIRTUAL_PC_CSS_SUFFIX = '?dotwork-pc.css';

export function realpathSafe(p: string): string {
  const resolved = path.resolve(p);
  try {
    return fs.realpathSync(resolved);
  } catch {
    const tail: string[] = [];
    let cur = resolved;
    while (true) {
      const parent = path.dirname(cur);
      if (parent === cur) return resolved;
      tail.unshift(path.basename(cur));
      cur = parent;
      try {
        return path.join(fs.realpathSync(cur), ...tail);
      } catch {
        // continue walking upward to nearest existing ancestor
      }
    }
  }
}

export function hashText(text: string): string {
  return crypto.createHash('sha256').update(text).digest('hex');
}

/**
 * Classify a Vite `.pc` module query's `?take=` parameter into the 4 canonical mount identities
 * (Contract 5.2, Gate A21).
 */
export function resolveMountIdentity(
  takeParam: string | undefined,
  defaultRefName: string,
): MountRefIdentity {
  const clean = takeParam?.trim() ?? '';
  if (!clean) return 'implicit-default';
  if (clean === 'main') return 'explicit-main';
  if (clean === defaultRefName) return 'explicit-default-take';
  return 'foreign-take';
}

interface StatelessPcCompileResult {
  ok: boolean;
  js?: string;
  tsx?: string;
  css?: string;
  error?: string;
}

function resolveDotworkCliBinary(rootDir: string, options: DotworkViteOptions): string {
  const explicit: string[] = [];
  if (options.cliBinaryPath) explicit.push(options.cliBinaryPath);
  if (process.env.DOTWORK_CLI_BIN) explicit.push(process.env.DOTWORK_CLI_BIN);
  if (options.binaryPath) {
    explicit.push(path.join(path.dirname(options.binaryPath), 'dotwork'));
  }
  for (const cand of explicit) {
    if (cand && fs.existsSync(cand)) return cand;
  }

  const localBuilt: string[] = [];
  let dir = path.resolve(rootDir);
  for (let i = 0; i < 8; i += 1) {
    for (const rel of [
      path.join('libs', 'rust', 'target', 'release', 'dotwork'),
      path.join('libs', 'rust', 'target', 'debug', 'dotwork'),
    ]) {
      const full = path.join(dir, rel);
      if (fs.existsSync(full)) localBuilt.push(full);
    }
    const parent = path.dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  const moduleDir = path.dirname(new URL(import.meta.url).pathname);
  let modWalk = path.resolve(moduleDir);
  for (let i = 0; i < 6; i += 1) {
    for (const rel of [
      path.join('libs', 'rust', 'target', 'release', 'dotwork'),
      path.join('libs', 'rust', 'target', 'debug', 'dotwork'),
    ]) {
      const full = path.join(modWalk, rel);
      if (fs.existsSync(full)) localBuilt.push(full);
    }
    const parent = path.dirname(modWalk);
    if (parent === modWalk) break;
    modWalk = parent;
  }
  if (localBuilt.length > 0) {
    localBuilt.sort((a, b) => {
      const ma = fs.statSync(a).mtimeMs;
      const mb = fs.statSync(b).mtimeMs;
      return mb - ma;
    });
    return localBuilt[0]!;
  }
  return 'dotwork';
}

function hashPcClosure(pcAbs: string): string {
  const hash = crypto.createHash('sha256');
  const visited = new Set<string>();
  const stack = [path.resolve(pcAbs)];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (visited.has(cur)) continue;
    visited.add(cur);
    let src = '';
    try {
      src = fs.readFileSync(cur, 'utf8');
    } catch {
      continue;
    }
    hash.update(cur);
    hash.update('\0');
    hash.update(src);
    hash.update('\0');
    const importRe = /import\s+["']([^"']+\.pc)["']/g;
    let m: RegExpExecArray | null;
    while ((m = importRe.exec(src)) !== null) {
      const target = path.resolve(path.dirname(cur), m[1]!);
      if (!visited.has(target)) stack.push(target);
    }
  }
  return hash.digest('hex');
}

/**
 * Pure, stateless production build plugin (`apply: 'build'`).
 * Compiles direct `*.pc` imports into production React TSX + CSS via `dotwork pc-compile`
 * with content-hash caching — NEVER spawns `dotwork-serve`, emits zero `data-pc-id` dev tags,
 * and injects zero Live Design Bar bytes into production bundles.
 */
export function dotworkBuild(options: DotworkViteOptions = {}): DotworkVitePlugin {
  let rootDir = process.cwd();
  const cache = new Map<string, { hash: string; result: StatelessPcCompileResult }>();

  const compileStateless = async (pcAbs: string): Promise<StatelessPcCompileResult> => {
    const normalized = path.resolve(pcAbs);
    const hash = hashPcClosure(normalized);
    const cached = cache.get(normalized);
    if (cached && cached.hash === hash) {
      return cached.result;
    }
    const cli = resolveDotworkCliBinary(rootDir, options);
    const args = ['pc-compile', normalized, '--css-import', `${normalized}${VIRTUAL_PC_CSS_SUFFIX}`, '--json'];
    if (options.tokenPrefix) {
      args.push('--token-prefix', options.tokenPrefix);
    }
    try {
      const { stdout } = await execFileAsync(cli, args, { maxBuffer: 16 * 1024 * 1024 });
      const parsed = JSON.parse(stdout) as StatelessPcCompileResult;
      cache.set(normalized, { hash, result: parsed });
      return parsed;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { ok: false, error: msg };
    }
  };

  return {
    name: 'dotwork-pc-build',
    apply: 'build',
    enforce: 'pre',

    configResolved(config) {
      rootDir = config.root;
    },

    resolveId(source, importer) {
      if (source.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        return source;
      }
      if (importer) {
        const importerDir = path.dirname(importer.split('?')[0]!);
        if (source.endsWith('.pc')) {
          return path.resolve(importerDir, source);
        }
        if (source.endsWith('.pc.css')) {
          const absCss = path.resolve(importerDir, source);
          const absPc = absCss.slice(0, -'.css'.length);
          if (!fs.existsSync(absCss) && fs.existsSync(absPc)) {
            return `${absPc}${VIRTUAL_PC_CSS_SUFFIX}`;
          }
        }
        if (source.endsWith('.pc.tsx')) {
          const absTsx = path.resolve(importerDir, source);
          const absPc = absTsx.slice(0, -'.tsx'.length);
          if (!fs.existsSync(absTsx) && fs.existsSync(absPc)) {
            return absPc;
          }
        }
      }
      return null;
    },

    async load(id) {
      if (id.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        const pcAbs = id.slice(0, -VIRTUAL_PC_CSS_SUFFIX.length);
        const compiled = await compileStateless(pcAbs);
        if (!compiled.ok) {
          throw new Error(`Dotwork build compile failed for ${pcAbs}: ${compiled.error ?? 'unknown error'}`);
        }
        return compiled.css ?? '';
      }
      const cleanId = id.split('?')[0]!;
      if (cleanId.endsWith('.pc')) {
        const compiled = await compileStateless(cleanId);
        if (!compiled.ok) {
          throw new Error(`Dotwork build compile failed for ${cleanId}: ${compiled.error ?? 'unknown error'}`);
        }
        return compiled.js ?? compiled.tsx ?? '';
      }
      return null;
    },
  };
}
