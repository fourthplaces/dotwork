import { spawn, type ChildProcess } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export interface DotworkDaemonOptions {
  /** Path to `.dotproj`, `dotwork.toml`, `pc/` directory, or project root. */
  projectRoot: string;
  /** Optional explicit existing `dotwork-serve` base URL (e.g. `http://127.0.0.1:8651`). */
  endpoint?: string;
  /** Optional explicit binary path (`dotwork-serve` or `dotwork`). */
  binaryPath?: string;
  /** Optional bearer token for authenticated local daemons. */
  token?: string;
  /** Automatically hydrate Git history into GraphHistoryStore on attach (default `true`). */
  importGitHistory?: boolean;
}

export interface DaemonHandle {
  endpoint: string;
  sessionId: string;
  projectRoot: string;
  token?: string;
  spawned: boolean;
  close(): Promise<void>;
}

function repoHash(projectRoot: string): string {
  const resolved = fs.existsSync(projectRoot)
    ? fs.realpathSync(projectRoot)
    : path.resolve(projectRoot);
  return createHash('sha256').update(resolved).digest('hex').slice(0, 16);
}

/**
 * Resolve the nearest Dotwork project root (`.dotproj`, `dotwork.toml`, or `pc/` dir) from
 * an explicit path or by scanning upward from `cwd`.
 */
export function resolveProjectRoot(cwd: string, explicitProject?: string): string {
  if (explicitProject) {
    return path.resolve(cwd, explicitProject);
  }
  let dir = path.resolve(cwd);
  for (let depth = 0; depth < 6; depth += 1) {
    if (
      fs.existsSync(path.join(dir, 'dotwork.toml')) ||
      fs.existsSync(path.join(dir, 'project.json'))
    ) {
      return dir;
    }
    const entries = fs.existsSync(dir) ? fs.readdirSync(dir) : [];
    const dotproj = entries.find((e) => e.endsWith('.dotproj'));
    if (dotproj) return path.join(dir, dotproj);
    const designDir = path.join(dir, 'design');
    if (fs.existsSync(designDir) && fs.statSync(designDir).isDirectory()) {
      const nested = fs.readdirSync(designDir).find((e) => e.endsWith('.dotproj'));
      if (nested) return path.join(designDir, nested);
    }
    const parent = path.dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return path.resolve(cwd);
}

/**
 * Resolve the headless `dotwork-serve` binary cleanly in order:
 * 1. Explicit `binaryPath` or `DOTWORK_BIN` env var
 * 2. Local monorepo `libs/rust/target/{release,debug}/dotwork-serve`
 * 3. Platform npm package (`@dotwork/cli-<platform>-<arch>`)
 * 4. Global `dotwork-serve` on `PATH`
 */
export function resolveDotworkBinary(explicitBinary?: string): string | null {
  const candidates: string[] = [];
  if (explicitBinary) candidates.push(explicitBinary);
  if (process.env.DOTWORK_BIN) candidates.push(process.env.DOTWORK_BIN);

  // Walk upward from this package to detect a local Dotwork workspace checkout.
  // Pick the newest of release vs debug so local dev rebuilds always take effect immediately.
  let cur = path.dirname(new URL(import.meta.url).pathname);
  const localBuilt: string[] = [];
  for (let i = 0; i < 6; i += 1) {
    for (const rel of [
      'libs/rust/target/release/dotwork-serve',
      'libs/rust/target/debug/dotwork-serve',
    ]) {
      const full = path.join(cur, rel);
      if (fs.existsSync(full)) localBuilt.push(full);
    }
    const parent = path.dirname(cur);
    if (parent === cur) break;
    cur = parent;
  }
  localBuilt.sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
  candidates.push(...localBuilt);

  for (const cand of candidates) {
    if (cand && fs.existsSync(cand)) {
      return cand;
    }
  }

  // Fallback to PATH lookup.
  const pathEnv = process.env.PATH ?? '';
  for (const dir of pathEnv.split(path.delimiter)) {
    const full = path.join(dir, process.platform === 'win32' ? 'dotwork-serve.exe' : 'dotwork-serve');
    if (fs.existsSync(full)) return full;
  }
  return null;
}

async function probeHealth(endpoint: string, token?: string): Promise<boolean> {
  try {
    const headers: Record<string, string> = {};
    if (token) headers.authorization = `Bearer ${token}`;
    const res = await fetch(`${endpoint.replace(/\/+$/, '')}/api/dotwork/health`, {
      headers,
      signal: AbortSignal.timeout(1500),
    });
    return res.ok;
  } catch {
    return false;
  }
}

async function openOrAttachSession(
  endpoint: string,
  projectRoot: string,
  token?: string,
  importGitHistory = true,
): Promise<string> {
  const base = endpoint.replace(/\/+$/, '');
  const headers: Record<string, string> = { 'content-type': 'application/json' };
  if (token) headers.authorization = `Bearer ${token}`;

  const res = await fetch(`${base}/api/dotwork/sessions`, {
    method: 'POST',
    headers,
    body: JSON.stringify({ sourcePath: projectRoot }),
  });
  if (!res.ok) {
    const text = await res.text();
    throw new Error(`Failed to open Dotwork session for ${projectRoot} (${res.status}): ${text}`);
  }
  const data = (await res.json()) as { sessionId?: string; id?: string; session?: { id?: string } };
  const sessionId = data.sessionId ?? data.id ?? data.session?.id;
  if (!sessionId) {
    throw new Error('Dotwork server returned a session without an id.');
  }
  if (importGitHistory) {
    // Best-effort ambient Git history hydration (zero-cost no-op outside Git repos).
    fetch(`${base}/api/dotwork/sessions/${encodeURIComponent(sessionId)}/history/import-git`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ maxCommits: 48, includeBranches: true }),
    }).catch(() => {});
  }
  return sessionId;
}

async function spawnHeadlessDaemon(
  binary: string,
  projectRoot: string,
): Promise<{ endpoint: string; proc: ChildProcess }> {
  return new Promise((resolvePromise, rejectPromise) => {
    const parentRoot = path.dirname(projectRoot);
    const proc = spawn(
      binary,
      ['--bind', '127.0.0.1', '--port', '0', '--root', projectRoot, '--root', parentRoot],
      {
        stdio: ['ignore', 'pipe', 'pipe'],
        env: { ...process.env },
      },
    );

    let stderrBuf = '';
    let settled = false;
    const timeout = setTimeout(() => {
      if (!settled) {
        settled = true;
        proc.kill('SIGTERM');
        rejectPromise(new Error(`Timed out waiting for dotwork-serve to bind. stderr:\n${stderrBuf}`));
      }
    }, 10_000);

    const onChunk = (chunk: Buffer) => {
      stderrBuf += chunk.toString('utf8');
      const m = stderrBuf.match(/http:\/\/(127\.0\.0\.1:\d+)/);
      if (m && !settled) {
        settled = true;
        clearTimeout(timeout);
        resolvePromise({ endpoint: `http://${m[1]}`, proc });
      }
    };
    proc.stderr?.on('data', onChunk);
    proc.stdout?.on('data', onChunk);
    proc.once('error', (err) => {
      if (!settled) {
        settled = true;
        clearTimeout(timeout);
        rejectPromise(err);
      }
    });
    proc.once('exit', (code) => {
      if (!settled) {
        settled = true;
        clearTimeout(timeout);
        rejectPromise(new Error(`dotwork-serve exited prematurely (code ${code}):\n${stderrBuf}`));
      }
    });
  });
}

/**
 * Connect to an existing `dotworkd` or silently spawn an ephemeral headless `dotwork-serve`
 * scoped strictly to `projectRoot` and auto-reaped on `close()`.
 */
export async function connectOrSpawnDaemon(options: DotworkDaemonOptions): Promise<DaemonHandle> {
  const projectRoot = path.resolve(options.projectRoot);
  const lockDir = path.join(os.homedir(), '.dotwork', 'daemons');
  const lockFile = path.join(lockDir, `${repoHash(projectRoot)}.json`);

  // 1. Explicit endpoint provided?
  if (options.endpoint) {
    const ok = await probeHealth(options.endpoint, options.token);
    if (!ok) {
      throw new Error(`Configured Dotwork endpoint ${options.endpoint} is not reachable.`);
    }
    const sessionId = await openOrAttachSession(
      options.endpoint,
      projectRoot,
      options.token,
      options.importGitHistory ?? false,
    );
    return {
      endpoint: options.endpoint.replace(/\/+$/, ''),
      sessionId,
      projectRoot,
      token: options.token,
      spawned: false,
      async close() {},
    };
  }

  // 2. Existing repo-scoped daemon lockfile alive?
  if (fs.existsSync(lockFile)) {
    try {
      const info = JSON.parse(fs.readFileSync(lockFile, 'utf8')) as {
        endpoint?: string;
        token?: string;
      };
      if (info.endpoint && (await probeHealth(info.endpoint, info.token))) {
        const sessionId = await openOrAttachSession(
          info.endpoint,
          projectRoot,
          info.token,
          options.importGitHistory ?? false,
        );
        return {
          endpoint: info.endpoint.replace(/\/+$/, ''),
          sessionId,
          projectRoot,
          token: info.token,
          spawned: false,
          async close() {},
        };
      }
    } catch {
      // Stale lockfile — fall through to fresh spawn.
    }
  }

  // 3. Spawn an ephemeral headless daemon.
  const binary = resolveDotworkBinary(options.binaryPath);
  if (!binary) {
    throw new Error(
      'Could not locate `dotwork-serve`. Build it (`RUSTC_WRAPPER=\'\' cargo build --manifest-path libs/rust/Cargo.toml -p dotwork-server --bin dotwork-serve`) or set `DOTWORK_BIN`.',
    );
  }

  const { endpoint, proc } = await spawnHeadlessDaemon(binary, projectRoot);
  try {
    fs.mkdirSync(lockDir, { recursive: true });
    fs.writeFileSync(
      lockFile,
      JSON.stringify({ pid: proc.pid, endpoint, projectRoot, startedAt: Date.now() }, null, 2),
      'utf8',
    );
  } catch {
    // Non-fatal if home dir is read-only.
  }

  const cleanup = () => {
    try {
      if (!proc.killed) proc.kill('SIGTERM');
    } catch {
      // ignore
    }
    try {
      if (fs.existsSync(lockFile)) fs.unlinkSync(lockFile);
    } catch {
      // ignore
    }
  };
  process.once('exit', cleanup);

  let sessionId: string;
  try {
    sessionId = await openOrAttachSession(
      endpoint,
      projectRoot,
      options.token,
      options.importGitHistory ?? false,
    );
  } catch (err) {
    process.removeListener('exit', cleanup);
    cleanup();
    throw err;
  }
  return {
    endpoint,
    sessionId,
    projectRoot,
    token: options.token,
    spawned: true,
    async close() {
      process.removeListener('exit', cleanup);
      cleanup();
    },
  };
}
