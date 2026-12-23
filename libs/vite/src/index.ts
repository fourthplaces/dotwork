import { execFile } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import {
  connectOrSpawnDaemon,
  DraftOverlayController,
  resolveProjectRoot,
  stampJsxSourceAttributes,
  type DaemonHandle,
  type OverlayUpdateEvent,
  type OverlayViewMode,
} from '@dotwork/bundler-core';
import {
  renderStageEntryModule,
  renderStageHtml,
  resolveStageEntryViteUrl,
  sanitizeComponentName,
  sanitizeStageEntryPath,
  VIRTUAL_STAGE_BRIDGE_ID,
  VIRTUAL_STAGE_ENTRY_ID,
  type DotworkViteStageOptions,
} from './stage.ts';

export {
  renderStageEntryModule,
  renderStageHtml,
  resolveStageEntryViteUrl,
  sanitizeComponentName,
  sanitizeStageEntryPath,
  VIRTUAL_STAGE_BRIDGE_ID,
  VIRTUAL_STAGE_ENTRY_ID,
  type DotworkViteStageOptions,
};

const execFileAsync = promisify(execFile);
const pluginRequire = createRequire(import.meta.url);
const pluginDir = path.dirname(fileURLToPath(import.meta.url));

function resolveDotworkStagePackage(specifier: '@dotwork/code-runtime' | '@dotwork/stage-protocol'): string | null {
  const bundledBridge = path.join(pluginDir, 'bridge.mjs');
  if (specifier === '@dotwork/code-runtime' && fs.existsSync(bundledBridge)) {
    return bundledBridge;
  }
  try {
    if (specifier === '@dotwork/code-runtime') {
      return pluginRequire.resolve('@dotwork/code-runtime');
    }
    const cr = pluginRequire.resolve('@dotwork/code-runtime');
    return createRequire(cr).resolve('@dotwork/stage-protocol');
  } catch {
    return null;
  }
}

export interface EditorHandoffOption {
  mode: 'tab' | 'deeplink' | 'event';
  label?: string;
  urlTemplate?: string;
  eventName?: string;
}

export interface DotworkViteOptions {
  /** Path to `.dotproj`, `dotwork.toml`, or `pc/` directory (auto-detected if omitted). */
  project?: string;
  /** Optional existing `dotwork-serve` endpoint URL (auto-spawned headlessly if omitted). */
  endpoint?: string;
  /** Optional explicit `dotwork-serve` binary path (dev server only). */
  binaryPath?: string;
  /** Optional explicit stateless `dotwork` CLI binary path (used by `vite build` `.pc` compilation). */
  cliBinaryPath?: string;
  /** Optional bearer token for authenticated local daemons. */
  token?: string;
  /** Optional CSS token prefix override (e.g. `"dw"`). */
  tokenPrefix?: string;
  /** Draft Take ref name (defaults to `"take/live-bar/default"`). */
  refName?: string;
  /** Stamp dev `data-dw-src` provenance onto hand-written JSX/TSX elements (default `true`). */
  stampHostJsx?: boolean;
  /** Auto-inject the Shadow-DOM Live Design Bar into dev HTML (default `true`). */
  injectBar?: boolean;
  /** Hydrate Git history into `GraphHistoryStore` on startup (default `false`). */
  importGitHistory?: boolean;
  /**
   * Optional pluggable destination for the "Open in Studio" affordance:
   * - Omit (default): auto-opens local `dotwork-serve`'s `/studio/` tab ONLY when verified live.
   * - String URL/scheme: `'https://studio.example.com/...'` (`tab`) or `'dotwork://open?...'` (`deeplink`).
   * - Object: `{ mode: 'tab' | 'deeplink' | 'event', label?, urlTemplate?, eventName? }`.
   * - `false`: disable handoff button.
   */
  editor?: EditorHandoffOption | string | false;
  /**
   * Dev-only isolated Dotwork Studio stage route (`/__dotwork/stage` by default).
   * Mounts compiled `.pc` screens inside the host Vite app (React, Prism UI, StyleX, themes,
   * fonts) and speaks `dotwork.canvas-bridge/v1` to Dotwork Studio. Set `false` to disable.
   */
  stage?: DotworkViteStageOptions | boolean;
}

/**
 * Enforce strict loopback same-origin + CSRF checks before proxying `/__dotwork/mcp` or
 * `/__dotwork/api/*` with the local daemon's owner Bearer token.
 * Rejects cross-origin, cross-port loopback, DNS-rebinding Host headers, and non-JSON mutating POSTs.
 */
export function validateLocalProxyRequest(req: IncomingMessage): { ok: true } | { ok: false; status: number; error: string } {
  const hostHeader = String(req.headers.host ?? '').trim().toLowerCase();
  const hostWithoutPort = hostHeader.startsWith('[')
    ? hostHeader.slice(0, hostHeader.indexOf(']') + 1)
    : hostHeader.split(':')[0] ?? '';
  if (
    hostWithoutPort !== 'localhost' &&
    hostWithoutPort !== '127.0.0.1' &&
    hostWithoutPort !== '[::1]'
  ) {
    return { ok: false, status: 403, error: `Refusing non-loopback Host "${hostHeader}".` };
  }

  const originHeader = req.headers.origin ? String(req.headers.origin).trim() : '';
  if (originHeader) {
    let originHost = '';
    try {
      originHost = new URL(originHeader).host.toLowerCase();
    } catch {
      return { ok: false, status: 403, error: 'Malformed Origin header.' };
    }
    if (originHost !== hostHeader) {
      return {
        ok: false,
        status: 403,
        error: `Cross-origin request rejected (Origin "${originHeader}" != Host "${hostHeader}").`,
      };
    }
  }

  const secFetchSite = req.headers['sec-fetch-site']
    ? String(req.headers['sec-fetch-site']).trim().toLowerCase()
    : '';
  if (secFetchSite && secFetchSite !== 'same-origin' && secFetchSite !== 'none') {
    return {
      ok: false,
      status: 403,
      error: `Blocked cross-site/cross-port fetch (Sec-Fetch-Site: "${secFetchSite}").`,
    };
  }

  const method = (req.method ?? 'GET').toUpperCase();
  if (method === 'POST' || method === 'PUT' || method === 'PATCH' || method === 'DELETE') {
    const contentType = String(req.headers['content-type'] ?? '').trim().toLowerCase();
    const contentLength = Number(req.headers['content-length'] ?? '0');
    if (contentLength > 0 && !contentType.startsWith('application/json')) {
      return {
        ok: false,
        status: 415,
        error: 'Mutating proxy requests must use Content-Type: application/json.',
      };
    }
  }

  return { ok: true };
}

/** Minimal structural Vite types so `@dotwork/vite` compiles without forcing a Vite dep in core checks. */
interface ViteModuleNodeLike {
  id: string | null;
  url: string;
  file: string | null;
  type: 'js' | 'css';
  isSelfAccepting?: boolean;
  acceptedHmrDeps?: Set<ViteModuleNodeLike>;
  importers: Set<ViteModuleNodeLike>;
}

interface ViteDevServerLike {
  config: { root: string };
  middlewares: {
    use(
      route: string,
      fn: (req: IncomingMessage, res: ServerResponse, next: () => void) => void,
    ): void;
  };
  moduleGraph: {
    idToModuleMap?: Map<string, ViteModuleNodeLike>;
    getModulesByFile(file: string): Set<ViteModuleNodeLike> | undefined;
    getModuleById(id: string): ViteModuleNodeLike | undefined;
    invalidateModule(
      mod: ViteModuleNodeLike,
      seen?: Set<ViteModuleNodeLike>,
      timestamp?: number,
      isHmr?: boolean,
    ): void;
  };
  watcher?: {
    add(paths: string | string[]): void;
  };
  ws: {
    send(payload: Record<string, unknown>): void;
  };
  transformIndexHtml?(url: string, html: string, originalUrl?: string): Promise<string>;
  httpServer?: {
    once(event: string, listener: () => void): void;
  } | null;
}

export interface DotworkVitePlugin {
  name: string;
  apply: 'serve' | 'build';
  enforce?: 'pre' | 'post';
  configResolved?(config: { root: string }): void;
  configureServer?(server: ViteDevServerLike): Promise<void> | void;
  handleHotUpdate?(ctx: {
    file: string;
    server: ViteDevServerLike;
    modules: ViteModuleNodeLike[];
  }): Promise<ViteModuleNodeLike[] | void> | ViteModuleNodeLike[] | void;
  resolveId?(
    source: string,
    importer?: string,
  ): Promise<string | { id: string } | null> | string | null;
  load?(id: string): Promise<string | null> | string | null;
  transform?(code: string, id: string): { code: string; map: null } | null;
  transformIndexHtml?(
    html?: string,
    ctx?: { path?: string; originalUrl?: string },
  ): Array<{
    tag: string;
    attrs?: Record<string, string | boolean>;
    children?: string;
    injectTo?: 'head' | 'body' | 'head-prepend' | 'body-prepend';
  }>;
}

const VIRTUAL_PC_CSS_SUFFIX = '?dotwork-pc.css';
export const VIRTUAL_DEV_BRIDGE_ID = '/@dotwork/dev-bridge.js';

function realpathSafe(p: string): string {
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

function hashText(text: string): string {
  return crypto.createHash('sha256').update(text).digest('hex');
}

function renderDevBridgeModule(): string {
  return `
if (!window.__dwDevBridgeInstalled) {
  window.__dwDevBridgeInstalled = true;
  let sessionIdPromise = null;
  const getSessionId = () => {
    if (!sessionIdPromise) {
      sessionIdPromise = fetch('/__dotwork/config')
        .then((r) => (r.ok ? r.json() : null))
        .then((d) => (d && typeof d.sessionId === 'string' ? d.sessionId : null))
        .catch(() => null);
    }
    return sessionIdPromise;
  };
  let sentCount = 0;
  const reportError = (payload) => {
    if (!payload || !payload.message || sentCount >= 40) return;
    sentCount += 1;
    try {
      window.dispatchEvent(new CustomEvent('dotwork:runtime-error', { detail: payload }));
    } catch {}
    void getSessionId().then((sid) => {
      if (!sid) return;
      void fetch('/__dotwork/api/sessions/' + encodeURIComponent(sid) + '/runtime-errors', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(payload),
      }).catch(() => {});
    });
  };
  window.addEventListener('error', (ev) => {
    reportError({
      kind: 'window.onerror',
      message: ev.message || String(ev.error || 'Uncaught error'),
      source: ev.filename || undefined,
      line: ev.lineno || undefined,
      col: ev.colno || undefined,
      stack: ev.error && ev.error.stack ? String(ev.error.stack) : undefined,
    });
  });
  window.addEventListener('unhandledrejection', (ev) => {
    const r = ev.reason;
    reportError({
      kind: 'unhandledrejection',
      message: r && r.message ? String(r.message) : String(r || 'Unhandled promise rejection'),
      stack: r && r.stack ? String(r.stack) : undefined,
    });
  });
  const origConsoleError = console.error.bind(console);
  console.error = (...args) => {
    origConsoleError(...args);
    const msg = args
      .map((a) => {
        if (a instanceof Error) return a.message;
        if (typeof a === 'string') return a;
        try {
          return JSON.stringify(a);
        } catch {
          return String(a);
        }
      })
      .join(' ');
    if (msg && !msg.includes('/__dotwork/')) {
      reportError({ kind: 'console.error', message: msg.slice(0, 1000) });
    }
  };
  window.addEventListener('webglcontextcreationerror', (ev) => {
    reportError({ kind: 'webgl', message: (ev && ev.statusMessage) || 'WebGL context creation failed' });
  }, true);
  if (import.meta.hot) {
    // M28/M29 (P1-12, P1-13): Correlate pending Dotwork HMR settlements by exact identity-bearing
    // M30 (P2-08, P2-09, P2-10): Preserve correlated (type, path, acceptedPath) tuples FIFO,
    // emit explicit dotwork:hmr-overflow on queue overflow instead of silently dropping revisions,
    // and treat full-reload as a distinct terminal event rather than an immediate settlement!
    const pendingSettlements = [];
    const normUpdatePath = (p) => {
      if (typeof p !== 'string') return '';
      const qIdx = p.indexOf('?');
      if (qIdx === -1) return p;
      const base = p.slice(0, qIdx);
      const kept = p
        .slice(qIdx + 1)
        .split('&')
        .filter((part) => part.length > 0 && !/^t=[0-9]+$/.test(part));
      return kept.length > 0 ? base + '?' + kept.join('&') : base;
    };
    const normalizeExpectedEntry = (item) => {
      if (typeof item === 'string' && item.length > 0) {
        const key = normUpdatePath(item);
        return key ? { legacyKey: key } : null;
      }
      if (item && typeof item === 'object') {
        const type = typeof item.type === 'string' ? item.type : '';
        const path = normUpdatePath(item.path);
        const acceptedPath = normUpdatePath(item.acceptedPath);
        const timestamp =
          typeof item.timestamp === 'number' && Number.isFinite(item.timestamp)
            ? item.timestamp
            : null;
        if (path || acceptedPath) {
          return { type, path, acceptedPath, timestamp };
        }
      }
      return null;
    };
    const updateMatchesExpected = (u, exp) => {
      if (exp.legacyKey) {
        return u.path === exp.legacyKey || u.acceptedPath === exp.legacyKey;
      }
      if (exp.type && u.type && exp.type !== u.type) return false;
      if (exp.path && u.path !== exp.path) return false;
      if (exp.acceptedPath && u.acceptedPath !== exp.acceptedPath) return false;
      // M31/M32 (P2-02, P2-03): When monotonic timestamps are present on both sides, require EXACT
      // timestamp correlation so neither a stale pre-overflow update NOR a newer out-of-order
      // frame can falsely satisfy a different pending generation for the same module!
      if (exp.timestamp !== null && u.timestamp !== null && u.timestamp !== exp.timestamp) {
        return false;
      }
      return Boolean(exp.path || exp.acceptedPath);
    };
    import.meta.hot.on('dotwork:hmr-full-reload', (detail) => {
      pendingSettlements.length = 0;
      sentCount = 0;
      window.dispatchEvent(new CustomEvent('dotwork:hmr-full-reload', { detail }));
    });
    import.meta.hot.on('dotwork:hmr-settled', (detail) => {
      if (detail && detail.awaitsBrowserApply === true) {
        const rawExpected = Array.isArray(detail.expectedUpdates) ? detail.expectedUpdates : [];
        const expected = rawExpected.map(normalizeExpectedEntry).filter(Boolean);
        if (pendingSettlements.length >= 32) {
          const droppedCount = pendingSettlements.length;
          pendingSettlements.length = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-overflow', {
              detail: { droppedCount, latestDetail: detail },
            }),
          );
        }
        pendingSettlements.push({ detail, expected });
        return;
      }
      sentCount = 0;
      window.dispatchEvent(new CustomEvent('dotwork:hmr-settled', { detail }));
    });
    import.meta.hot.on('vite:afterUpdate', (payload) => {
      if (pendingSettlements.length === 0) return;
      const updates = payload && Array.isArray(payload.updates) ? payload.updates : [];
      const availableUpdates = [];
      for (const u of updates) {
        if (!u || typeof u !== 'object') continue;
        const type = typeof u.type === 'string' ? u.type : '';
        const path = normUpdatePath(u.path);
        const acceptedPath = normUpdatePath(u.acceptedPath);
        const timestamp =
          typeof u.timestamp === 'number' && Number.isFinite(u.timestamp) ? u.timestamp : null;
        if (path || acceptedPath) {
          availableUpdates.push({ type, path, acceptedPath, timestamp, consumed: false });
        }
      }
      const remaining = [];
      for (const entry of pendingSettlements) {
        if (entry.expected.length === 0) {
          sentCount = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-settled', {
              detail: Object.assign({}, entry.detail, { browserApplied: true }),
            }),
          );
          continue;
        }
        for (const u of availableUpdates) {
          if (u.consumed) continue;
          const matchIdx = entry.expected.findIndex((exp) => updateMatchesExpected(u, exp));
          if (matchIdx !== -1) {
            entry.expected.splice(matchIdx, 1);
            u.consumed = true;
          }
        }
        if (entry.expected.length === 0) {
          sentCount = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-settled', {
              detail: Object.assign({}, entry.detail, { browserApplied: true }),
            }),
          );
        } else {
          remaining.push(entry);
        }
      }
      pendingSettlements.length = 0;
      for (const entry of remaining) pendingSettlements.push(entry);
    });
    import.meta.hot.on('vite:error', (payload) => {
      pendingSettlements.length = 0;
      const err = payload && payload.err ? payload.err : {};
      try {
        window.dispatchEvent(new CustomEvent('dotwork:hmr-error', { detail: { message: err.message || 'Vite HMR transform error' } }));
      } catch {}
      reportError({
        kind: 'vite:error',
        message: err.message || 'Vite HMR transform error',
        source: err.id || (err.loc && err.loc.file) || undefined,
        line: err.loc && err.loc.line ? Number(err.loc.line) : undefined,
        col: err.loc && err.loc.column ? Number(err.loc.column) : undefined,
        stack: err.frame || err.stack || undefined,
      });
    });
  }
}
`;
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

  // Pick the newest of release vs debug so local dev rebuilds always take effect immediately.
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
        // Return pure transpiled ESM JS so Rollup parses direct `.pc` imports natively with zero TSX syntax errors!
        return compiled.js ?? compiled.tsx ?? '';
      }
      return null;
    },
  };
}

async function readRequestBody(req: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
}

function sendJson(res: ServerResponse, status: number, body: unknown): void {
  const payload = JSON.stringify(body);
  res.statusCode = status;
  res.setHeader('content-type', 'application/json; charset=utf-8');
  res.setHeader('cache-control', 'no-store');
  res.end(payload);
}

/**
 * Batteries-included Vite plugin pair for Dotwork:
 * - `dotworkServe` (`apply: 'serve'`): Live Design Bar, Draft Take HMR, JSX source stamping, local proxy
 * - `dotworkBuild` (`apply: 'build'`): Stateless zero-daemon `.pc` production compiler (0 dev bytes!)
 */
export function dotwork(options: DotworkViteOptions = {}): DotworkVitePlugin[] {
  return [dotworkServe(options), dotworkBuild(options)];
}

/**
 * Dev-only Vite plugin (`apply: 'serve'`) for the Embedded Dotwork Live Design Bar.
 *
 * Strictly `apply: 'serve'` (zero bytes in `vite build`):
 * - Auto-attaches or spawns a headless `dotwork-serve` scoped to the repo
 * - Compiles direct `*.pc` imports AND existing `*.pc.tsx` / `*.pc.css` imports from `TreeView(draft | main)`
 * - Serves overlaid hand-written files from Draft Take memory (zero disk mutation until Save!)
 * - Stamps dev `data-dw-src` provenance onto hand-written JSX elements
 * - Injects the closed Shadow-DOM `<dotwork-design-bar>` at `/__dotwork/bar.js`
 * - Proxies `/__dotwork/api/*` on the dev server's own origin (multi-project localhost isolation)
 */
export function dotworkServe(options: DotworkViteOptions = {}): DotworkVitePlugin {
  let rootDir = process.cwd();
  let daemon: DaemonHandle | null = null;
  let overlay: DraftOverlayController | null = null;
  let initPromise: Promise<DraftOverlayController> | null = null;
  const lastServedJs = new Map<string, { hash: string; cssImportPath: string; isDirectPc: boolean }>();
  const pcDepEdges = new Map<string, Set<string>>();

  const recordPcDeps = (pcRel: string, sourceText: string) => {
    const deps = new Set<string>();
    const re = /import\s+["']([^"']+\.pc(?:\.css)?)["']/g;
    const baseDir = path.posix.dirname(pcRel);
    let m: RegExpExecArray | null;
    while ((m = re.exec(sourceText)) !== null) {
      let spec = m[1]!;
      if (spec.endsWith('.pc.css')) spec = spec.slice(0, -4);
      if (spec.startsWith('.')) {
        const joined = path.posix.normalize(path.posix.join(baseDir, spec));
        if (joined && joined !== pcRel && !joined.startsWith('..')) {
          deps.add(joined);
        }
      }
    }
    pcDepEdges.set(pcRel, deps);
  };

  const expandTransitivePcDependents = (initialRels: Set<string>): Set<string> => {
    const expanded = new Set(initialRels);
    let added = true;
    while (added) {
      added = false;
      for (const [importerRel, deps] of pcDepEdges.entries()) {
        if (expanded.has(importerRel)) continue;
        for (const dep of deps) {
          if (expanded.has(dep)) {
            expanded.add(importerRel);
            added = true;
            break;
          }
        }
      }
    }
    return expanded;
  };

  const ensureOverlay = async (): Promise<DraftOverlayController> => {
    if (overlay) return overlay;
    if (!initPromise) {
      initPromise = (async () => {
        try {
          const projectRoot = resolveProjectRoot(rootDir, options.project);
          const nextDaemon = await connectOrSpawnDaemon({
            projectRoot,
            endpoint: options.endpoint ?? process.env.DOTWORK_SERVER_URL,
            binaryPath: options.binaryPath,
            token: options.token,
            importGitHistory: options.importGitHistory ?? false,
          });
          const nextOverlay = new DraftOverlayController({
            daemon: nextDaemon,
            refName: options.refName,
            tokenPrefix: options.tokenPrefix,
          });
          await nextOverlay.refreshManifest();
          nextOverlay.startEventStream();
          daemon = nextDaemon;
          overlay = nextOverlay;
          return nextOverlay;
        } catch (err) {
          initPromise = null;
          throw err;
        }
      })();
    }
    return initPromise;
  };

  const isCssLikeModule = (mod: ViteModuleNodeLike): boolean => {
    if (mod.type === 'css') return true;
    if (mod.url.includes('dotwork-pc.css')) return true;
    const cleanUrl = mod.url.split('?')[0] ?? '';
    return cleanUrl.endsWith('.css');
  };

  const collectModulesForAbsPaths = (
    server: ViteDevServerLike,
    absPaths: string[],
  ): Set<ViteModuleNodeLike> => {
    const result = new Set<ViteModuleNodeLike>();
    const canonTargets = new Set<string>();
    for (const p of absPaths) {
      const resolved = path.resolve(p);
      const canon = realpathSafe(resolved);
      canonTargets.add(resolved);
      canonTargets.add(canon);
      for (const candidate of [resolved, canon]) {
        const mods = server.moduleGraph.getModulesByFile(candidate);
        if (mods) {
          for (const m of mods) result.add(m);
        }
        const byId = server.moduleGraph.getModuleById(candidate);
        if (byId) result.add(byId);
      }
    }
    const idMap = server.moduleGraph.idToModuleMap;
    if (idMap) {
      for (const [id, mod] of idMap.entries()) {
        const cleanId = id.split('?')[0] ?? '';
        const cleanCanon = cleanId ? realpathSafe(cleanId) : '';
        const fileCanon = mod.file ? realpathSafe(mod.file) : '';
        if (
          (cleanId && canonTargets.has(cleanId)) ||
          (cleanCanon && canonTargets.has(cleanCanon)) ||
          (mod.file && canonTargets.has(mod.file)) ||
          (fileCanon && canonTargets.has(fileCanon))
        ) {
          result.add(mod);
        }
      }
    }
    return result;
  };

  const hmrProducerEpoch = crypto.randomUUID();
  let hmrGeneration = 0;
  let lastHmrTimestamp = 0;
  let hmrDraining = false;
  let hmrDrainPromise: Promise<void> | null = null;
  type PendingHmrBatch = {
    server: ViteDevServerLike;
    ev: OverlayUpdateEvent;
    changedPaths: Set<string>;
    generation: number;
  };
  const pendingHmrByRef = new Map<string, PendingHmrBatch>();
  const latestGenByRef = new Map<string, number>();

  const pushSurgicalHmr = async (
    server: ViteDevServerLike,
    ev: OverlayUpdateEvent,
    myGen: number,
    refBucket: string,
  ): Promise<boolean> => {
    if (!overlay || myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
    const isOverrideRefEvent = Boolean(ev.refName && ev.refName !== overlay.refName);
    const timestamp = Math.max(Date.now(), lastHmrTimestamp + 1);
    lastHmrTimestamp = timestamp;
    const updates: Array<{
      type: 'js-update' | 'css-update';
      path: string;
      acceptedPath: string;
      timestamp: number;
    }> = [];
    const seenUpdates = new Set<string>();
    const invalidatedModules = new Set<ViteModuleNodeLike>();
    let needFullReload = false;

    const addUpdate = (type: 'js-update' | 'css-update', modUrl: string, acceptedUrl: string) => {
      const key = `${type}|${modUrl}|${acceptedUrl}`;
      if (seenUpdates.has(key)) return;
      seenUpdates.add(key);
      updates.push({
        type,
        path: modUrl,
        acceptedPath: acceptedUrl,
        timestamp,
      });
    };

    const propagateHmr = (
      mod: ViteModuleNodeLike,
      traversed: Set<ViteModuleNodeLike>,
    ): boolean => {
      if (traversed.has(mod)) return false;
      traversed.add(mod);
      server.moduleGraph.invalidateModule(mod, invalidatedModules, timestamp, true);

      if (mod.isSelfAccepting === true) {
        addUpdate(mod.type === 'css' ? 'css-update' : 'js-update', mod.url, mod.url);
        return false;
      }
      if (mod.isSelfAccepting === undefined && isCssLikeModule(mod)) {
        addUpdate(mod.type === 'css' ? 'css-update' : 'js-update', mod.url, mod.url);
        return false;
      }
      if (mod.importers.size === 0) {
        return true;
      }
      for (const importer of mod.importers) {
        if (importer.acceptedHmrDeps?.has(mod)) {
          addUpdate(importer.type === 'css' ? 'css-update' : 'js-update', importer.url, mod.url);
          continue;
        }
        if (propagateHmr(importer, traversed)) {
          return true;
        }
      }
      return false;
    };

    const changedPcRels = new Set<string>();
    const changedHostPaths: string[] = [];
    for (const wsPath of ev.changedPaths) {
      if (wsPath.startsWith('pc/')) {
        changedPcRels.add(wsPath.slice(3));
      } else {
        changedHostPaths.push(wsPath);
      }
    }
    const allAffectedPcRels = expandTransitivePcDependents(changedPcRels);

    for (const rel of allAffectedPcRels) {
      // M26 (`P1-13`, `P1-15`): Resolve canonical abs paths for `rel` and scope invalidation
      // strictly to matching `?take=` modules on override-ref events (never touching default-ref
      // modules!) or non-override modules on default-ref events.
      const candidatePcAbs = overlay.resolvePcAbsPaths(rel);
      const targetPcDirs = overlay.pcDirs;
      for (let dirIdx = 0; dirIdx < candidatePcAbs.length; dirIdx++) {
        const pcAbs = candidatePcAbs[dirIdx]!;
        const pcBaseDir = targetPcDirs[dirIdx] ?? overlay.pcDir;
        const matchedMods = new Set<ViteModuleNodeLike>();
        if (isOverrideRefEvent && ev.refName) {
          const wantedTake = ev.refName;
          const targetBaseSet = new Set([
            pcAbs,
            `${pcAbs}.tsx`,
            `${pcAbs}.css`,
            realpathSafe(pcAbs),
            `${realpathSafe(pcAbs)}.tsx`,
            `${realpathSafe(pcAbs)}.css`,
          ]);
          for (const mod of server.moduleGraph.idToModuleMap?.values() ?? []) {
            const rawId = mod.id ?? '';
            const [cleanModId, rawQuery = ''] = rawId.split('?');
            if (!cleanModId || !rawQuery) continue;
            if (!targetBaseSet.has(cleanModId) && !targetBaseSet.has(realpathSafe(cleanModId))) {
              continue;
            }
            const modTake = new URLSearchParams(rawQuery).get('take')?.trim();
            if (modTake === wantedTake) {
              matchedMods.add(mod);
            }
          }
        } else {
          const rawMatched = collectModulesForAbsPaths(server, [
            pcAbs,
            `${pcAbs}.tsx`,
            `${pcAbs}.css`,
            `${pcAbs}${VIRTUAL_PC_CSS_SUFFIX}`,
          ]);
          const directCssById = server.moduleGraph.getModuleById(`${pcAbs}${VIRTUAL_PC_CSS_SUFFIX}`);
          if (directCssById) rawMatched.add(directCssById);
          for (const mod of rawMatched) {
            const rawQuery = (mod.id ?? '').split('?')[1] ?? '';
            const modTake = rawQuery ? new URLSearchParams(rawQuery).get('take')?.trim() : '';
            if (!modTake || modTake === overlay.refName) {
              matchedMods.add(mod);
            }
          }
        }
        if (matchedMods.size === 0) continue;

        const cssMods: ViteModuleNodeLike[] = [];
        const jsMods: ViteModuleNodeLike[] = [];
        for (const m of matchedMods) {
          if (isCssLikeModule(m)) cssMods.push(m);
          else jsMods.push(m);
        }

        // Style-only fast path: if compiled JS/TSX is byte-identical, hot-swap CSS modules only
        // for zero-reload CSS HMR even when the host does not use React Fast Refresh.
        let jsChanged = true;
        const prevJs = !isOverrideRefEvent
          ? (lastServedJs.get(`${pcBaseDir}|${rel}`) ?? lastServedJs.get(rel))
          : undefined;
        if (jsMods.length > 0 && prevJs) {
          try {
            const recompiled = await overlay.compilePc(rel, prevJs.cssImportPath, true);
            // P1.8 + P1.12: Abort stale HMR completion so the coalescing queue merges our paths into
            // the newer generation instead of emitting stale WS frames or dropping disjoint files!
            if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
            if (recompiled.ok) {
              const nextCode = prevJs.isDirectPc
                ? (recompiled.js ?? recompiled.tsx ?? '')
                : (recompiled.tsx ?? '');
              if (hashText(nextCode) === prevJs.hash) {
                jsChanged = false;
              }
            }
          } catch {
            if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
            jsChanged = true;
          }
        }

        for (const cssMod of cssMods) {
          server.moduleGraph.invalidateModule(cssMod, invalidatedModules, timestamp, true);
          addUpdate(cssMod.type === 'css' ? 'css-update' : 'js-update', cssMod.url, cssMod.url);
        }

        if (jsChanged) {
          for (const jsMod of jsMods) {
            if (propagateHmr(jsMod, new Set())) {
              needFullReload = true;
            }
          }
        }
      }
    }

    if (!isOverrideRefEvent) {
      const diskPathByWsPath = new Map<string, string>();
      for (const item of overlay.getManifest()?.changedPaths ?? []) {
        if (typeof item.diskPath === 'string' && item.diskPath.trim().length > 0) {
          diskPathByWsPath.set(item.path, item.diskPath);
        }
      }
      for (const wsPath of changedHostPaths) {
        const authoritativeDisk = diskPathByWsPath.get(wsPath);
        const stripped = wsPath.startsWith('code/') ? wsPath.slice(5) : wsPath;
        // M27 (`P1-19`): Use ONLY server-authoritative `diskPath` when present; fallback stays
        // strictly confined inside `projectRoot` / `rootDir` (never `path.dirname(projectRoot)`).
        const candidates = authoritativeDisk
          ? [authoritativeDisk]
          : [
              path.join(overlay.daemon.projectRoot, wsPath),
              path.join(overlay.daemon.projectRoot, stripped),
              path.join(rootDir, stripped),
            ];
        const hostMods = collectModulesForAbsPaths(server, candidates);
        for (const m of hostMods) {
          if (propagateHmr(m, new Set())) {
            needFullReload = true;
          }
        }
      }
    }

    // P1.8 + P1.12: Final generation fence before emitting Vite WS updates or `dotwork:hmr-settled`!
    if (myGen !== (latestGenByRef.get(refBucket) ?? hmrGeneration)) return false;
    const hasHotModuleUpdates = updates.length > 0 && !needFullReload;
    // M27 (`P2-1`): When hot module updates are being sent, arm the browser bridge BEFORE the
    // Vite `update` frame (strict single-WS FIFO ordering) so `dev-bridge` ALWAYS holds
    // `pendingSettlement` before Vite applies the update and dispatches `dotwork:hmr-settled`
    // strictly inside `vite:afterUpdate` (or cancels on `vite:error`)!
    if (!isOverrideRefEvent && hasHotModuleUpdates) {
      // M30/M31 (`P2-08`, `P2-02`): Send correlated `(type, path, acceptedPath, timestamp)` tuples
      // so unrelated `(A->C)` + `(D->B)` updates AND pre-overflow stale timestamps can NEVER
      // falsely settle a newer expected update!
      const expectedUpdates = updates.map((u) => ({
        type: u.type,
        path: u.path,
        acceptedPath: u.acceptedPath,
        timestamp: u.timestamp,
      }));
      server.ws.send({
        type: 'custom',
        event: 'dotwork:hmr-settled',
        data: {
          kind: ev.kind,
          treeSha256: ev.treeSha256,
          mode: ev.mode,
          changedPaths: ev.changedPaths,
          liveCssPatch: ev.liveCssPatch,
          sessionId: ev.sessionId ?? overlay.daemon.sessionId,
          refName: ev.refName ?? overlay.refName,
          epoch: hmrProducerEpoch,
          generation: myGen,
          awaitsBrowserApply: true,
          expectedUpdates,
        },
      });
    }
    if (needFullReload) {
      // M30 (`P2-10`): Treat full reload as a distinct terminal event instead of prematurely
      // emitting `dotwork:hmr-settled` (`awaitsBrowserApply: false`) on the unloading document!
      if (!isOverrideRefEvent) {
        server.ws.send({
          type: 'custom',
          event: 'dotwork:hmr-full-reload',
          data: {
            kind: ev.kind,
            treeSha256: ev.treeSha256,
            mode: ev.mode,
            changedPaths: ev.changedPaths,
            sessionId: ev.sessionId ?? overlay.daemon.sessionId,
            refName: ev.refName ?? overlay.refName,
            epoch: hmrProducerEpoch,
            generation: myGen,
          },
        });
      }
      server.ws.send({ type: 'full-reload', path: '*' });
    } else if (updates.length > 0) {
      server.ws.send({ type: 'update', updates });
    } else if (!isOverrideRefEvent) {
      server.ws.send({
        type: 'custom',
        event: 'dotwork:hmr-settled',
        data: {
          kind: ev.kind,
          treeSha256: ev.treeSha256,
          mode: ev.mode,
          changedPaths: ev.changedPaths,
          liveCssPatch: ev.liveCssPatch,
          sessionId: ev.sessionId ?? overlay.daemon.sessionId,
          refName: ev.refName ?? overlay.refName,
          epoch: hmrProducerEpoch,
          generation: myGen,
          awaitsBrowserApply: false,
        },
      });
    }
    return true;
  };

  // P1.12 + M26 (`P1-15`): Per-ref coalescing single-flight HMR queue — overlapping notifications
  // on the same ref union their `changedPaths` while override-ref (`?take=B`) notifications stay
  // isolated from the default ref!
  const enqueueSurgicalHmr = (
    server: ViteDevServerLike,
    ev: OverlayUpdateEvent,
  ): Promise<void> => {
    const refBucket = ev.refName ?? overlay?.refName ?? 'default';
    const gen = ++hmrGeneration;
    latestGenByRef.set(refBucket, gen);
    const existing = pendingHmrByRef.get(refBucket);
    if (existing) {
      for (const p of ev.changedPaths) {
        existing.changedPaths.add(p);
      }
      existing.server = server;
      existing.ev = {
        ...ev,
        changedPaths: Array.from(existing.changedPaths),
      };
      existing.generation = gen;
    } else {
      const paths = new Set(ev.changedPaths);
      pendingHmrByRef.set(refBucket, {
        server,
        ev: { ...ev, changedPaths: Array.from(paths) },
        changedPaths: paths,
        generation: gen,
      });
    }
    if (hmrDraining) {
      return hmrDrainPromise ?? Promise.resolve();
    }
    hmrDraining = true;
    hmrDrainPromise = (async () => {
      try {
        while (pendingHmrByRef.size > 0) {
          const nextEntry = pendingHmrByRef.entries().next().value as
            | [string, PendingHmrBatch]
            | undefined;
          if (!nextEntry) break;
          const [bucket, batch] = nextEntry;
          pendingHmrByRef.delete(bucket);
          const completed = await pushSurgicalHmr(
            batch.server,
            batch.ev,
            batch.generation,
            bucket,
          );
          const nextPending = pendingHmrByRef.get(bucket);
          if (!completed && nextPending) {
            for (const p of batch.changedPaths) {
              nextPending.changedPaths.add(p);
            }
            nextPending.ev = {
              ...nextPending.ev,
              changedPaths: Array.from(nextPending.changedPaths),
            };
          }
        }
      } finally {
        hmrDraining = false;
      }
    })();
    return hmrDrainPromise;
  };

  return {
    name: 'dotwork-live-design-bar',
    apply: 'serve',
    enforce: 'pre',

    configResolved(config) {
      rootDir = config.root;
    },

    async configureServer(server) {
      rootDir = server.config.root;
      const ctrl = await ensureOverlay();
      // P1-18: Watch ALL configured `pcDirs`, not just `pcDirs[0]`!
      for (const dir of ctrl.pcDirs) {
        server.watcher?.add?.(dir);
      }
      const unsub = ctrl.onUpdate((ev) => {
        void enqueueSurgicalHmr(server, ev);
      });

      server.httpServer?.once('close', () => {
        unsub();
        ctrl.stopEventStream();
        void daemon?.close();
      });

      const stageEnabled = options.stage !== false;
      const stageCfg: DotworkViteStageOptions =
        typeof options.stage === 'object' && options.stage !== null ? options.stage : {};
      const stagePath = stageCfg.path?.trim() || '/__dotwork/stage';
      const stageSubpath = stagePath.startsWith('/__dotwork')
        ? stagePath.slice('/__dotwork'.length) || '/stage'
        : null;

      const serveStageHtml = async (_req: IncomingMessage, res: ServerResponse, fullUrl: string) => {
        const rawHtml = renderStageHtml();
        const transformed = server.transformIndexHtml
          ? await server.transformIndexHtml(fullUrl, rawHtml, fullUrl)
          : rawHtml;
        res.statusCode = 200;
        res.setHeader('content-type', 'text/html; charset=utf-8');
        res.setHeader('cache-control', 'no-store');
        res.end(transformed);
      };

      if (stageEnabled && !stageSubpath) {
        server.middlewares.use(stagePath, async (req, res, next) => {
          const method = (req.method ?? 'GET').toUpperCase();
          if (method !== 'GET' && method !== 'HEAD') {
            next();
            return;
          }
          try {
            await serveStageHtml(req, res, `${stagePath}${req.url && req.url !== '/' ? req.url : ''}`);
          } catch (err) {
            sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
          }
        });
      }

      server.middlewares.use('/__dotwork', async (req, res, next) => {
        const rawUrl = req.url ?? '/';
        const [pathname = '/', query = ''] = rawUrl.split('?');
        const method = (req.method ?? 'GET').toUpperCase();

        if (stageEnabled && stageSubpath && pathname === stageSubpath && (method === 'GET' || method === 'HEAD')) {
          try {
            await serveStageHtml(req, res, `/__dotwork${rawUrl}`);
          } catch (err) {
            sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
          }
          return;
        }

        try {
          const active = await ensureOverlay();

          if (pathname === '/config' && method === 'GET') {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const manifest = await active.refreshManifest();
            let editorHandoff: EditorHandoffOption | null = null;
            if (options.editor === false) {
              editorHandoff = null;
            } else if (typeof options.editor === 'string') {
              const trimmed = options.editor.trim();
              if (trimmed) {
                const isWeb = /^https?:\/\//i.test(trimmed);
                editorHandoff = {
                  mode: isWeb ? 'tab' : 'deeplink',
                  label: 'Studio',
                  urlTemplate: trimmed,
                };
              }
            } else if (options.editor && typeof options.editor === 'object') {
              editorHandoff = options.editor;
            } else if (active.daemon.studioUrl) {
              editorHandoff = {
                mode: 'tab',
                label: 'Studio',
                urlTemplate: `${active.daemon.studioUrl}?session={sessionId}&file={file}#node={nodeId}`,
              };
            }
            sendJson(res, 200, {
              sessionId: active.daemon.sessionId,
              refName: active.refName,
              mode: active.getMode(),
              projectRoot: active.daemon.projectRoot,
              mcpEndpoint: '/__dotwork/mcp',
              hmrEpoch: hmrProducerEpoch,
              editorHandoff,
              manifest,
            });
            return;
          }

          if (pathname === '/compare' && method === 'POST') {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const raw = await readRequestBody(req);
            let parsed: { mode?: OverlayViewMode } = {};
            if (raw.length > 0) {
              try {
                parsed = JSON.parse(raw.toString('utf8')) as { mode?: OverlayViewMode };
              } catch {
                sendJson(res, 400, { error: 'Invalid JSON body' });
                return;
              }
            }
            const nextMode: OverlayViewMode =
              parsed.mode === 'disk' || parsed.mode === 'draft'
                ? parsed.mode
                : active.getMode() === 'draft'
                  ? 'disk'
                  : 'draft';
            const ev = await active.setCompareMode(nextMode);
            sendJson(res, 200, { ok: true, mode: nextMode, treeSha256: ev.treeSha256 });
            return;
          }

          if (pathname === '/bar.js' && method === 'GET') {
            const upstream = await fetch(`${active.daemon.endpoint}/api/dotwork/live-bar.js`);
            const text = await upstream.text();
            res.statusCode = upstream.status;
            res.setHeader('content-type', 'application/javascript; charset=utf-8');
            res.setHeader('cache-control', 'no-store');
            res.end(text);
            return;
          }

          if (pathname === '/mcp' || pathname.startsWith('/mcp/')) {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const suffix = pathname === '/mcp' ? '' : pathname.slice('/mcp'.length);
            const upstreamUrl = `${active.daemon.endpoint}/mcp${suffix}${query ? `?${query}` : ''}`;
            const headers: Record<string, string> = {};
            for (const key of ['content-type', 'accept', 'mcp-session-id', 'mcp-protocol-version']) {
              const val = req.headers[key];
              if (val) headers[key] = Array.isArray(val) ? val.join(', ') : String(val);
            }
            if (active.daemon.token) {
              headers.authorization = `Bearer ${active.daemon.token}`;
            }
            const body = method === 'GET' || method === 'HEAD' ? undefined : await readRequestBody(req);
            const upstream = await fetch(upstreamUrl, {
              method,
              headers,
              body: body && body.length > 0 ? new Uint8Array(body) : undefined,
            });
            res.statusCode = upstream.status;
            const ct = upstream.headers.get('content-type');
            if (ct) res.setHeader('content-type', ct);
            const mcpSid = upstream.headers.get('mcp-session-id');
            if (mcpSid) res.setHeader('mcp-session-id', mcpSid);
            res.setHeader('cache-control', 'no-store');
            if (ct?.includes('text/event-stream') && upstream.body) {
              const reader = upstream.body.getReader();
              req.once('close', () => {
                void reader.cancel().catch(() => {});
              });
              try {
                while (true) {
                  const { done, value } = await reader.read();
                  if (done) break;
                  if (res.writableEnded || res.destroyed) break;
                  res.write(Buffer.from(value));
                }
              } catch {
                // Client disconnected or upstream SSE closed cleanly
              } finally {
                if (!res.writableEnded) res.end();
              }
              return;
            }
            const buf = Buffer.from(await upstream.arrayBuffer());
            res.end(buf);
            return;
          }

          if (pathname.startsWith('/api/')) {
            const guard = validateLocalProxyRequest(req);
            if (!guard.ok) {
              sendJson(res, guard.status, { error: guard.error });
              return;
            }
            const targetPath = `/api/dotwork/${pathname.slice('/api/'.length)}${query ? `?${query}` : ''}`;
            const upstreamUrl = `${active.daemon.endpoint}${targetPath}`;
            const headers: Record<string, string> = {};
            if (req.headers['content-type']) {
              headers['content-type'] = String(req.headers['content-type']);
            }
            if (req.headers.accept) {
              headers.accept = String(req.headers.accept);
            }
            if (active.daemon.token) {
              headers.authorization = `Bearer ${active.daemon.token}`;
            }

            const body = method === 'GET' || method === 'HEAD' ? undefined : await readRequestBody(req);
            const upstream = await fetch(upstreamUrl, {
              method,
              headers,
              body: body && body.length > 0 ? new Uint8Array(body) : undefined,
            });

            res.statusCode = upstream.status;
            const ct = upstream.headers.get('content-type');
            if (ct) res.setHeader('content-type', ct);
            res.setHeader('cache-control', 'no-store');

            if (ct?.includes('text/event-stream') && upstream.body) {
              const reader = upstream.body.getReader();
              req.once('close', () => {
                void reader.cancel().catch(() => {});
              });
              try {
                while (true) {
                  const { done, value } = await reader.read();
                  if (done) break;
                  if (res.writableEnded || res.destroyed) break;
                  res.write(Buffer.from(value));
                }
              } catch {
                // Client disconnected or upstream SSE closed cleanly
              } finally {
                if (!res.writableEnded) res.end();
              }
              return;
            }

            const buf = Buffer.from(await upstream.arrayBuffer());
            res.end(buf);
            return;
          }
        } catch (err) {
          if (!res.headersSent) {
            sendJson(res, 502, {
              error: err instanceof Error ? err.message : String(err),
            });
          } else if (!res.writableEnded) {
            res.end();
          }
          return;
        }
        next();
      });
    },

    async handleHotUpdate(ctx) {
      const activeOverlay = overlay;
      if (!activeOverlay) return;
      const target = activeOverlay.resolvePcTarget(ctx.file);
      if (!target) return;
      // Suppress Vite's premature reload before dotwork-serve has ingested the disk edit.
      activeOverlay.clearCache();
      const sync = await activeOverlay.syncDiskPcFile(target.pcRel);
      // M26 (`P1-17`): Check `sync.error` BEFORE `!sync.supported` so network failures emit
      // `dotwork:sync-error` instead of returning silently!
      if (sync.error) {
        // P1.7: Never treat a failed daemon disk sync as a clean no-op serving stale workspace bytes!
        console.warn(`[dotwork-vite] Failed to sync disk edit for ${target.pcRel}: ${sync.error}`);
        ctx.server.ws.send({
          type: 'custom',
          event: 'dotwork:sync-error',
          data: { pcPath: target.pcRel, error: sync.error },
        });
        return [];
      }
      if (!sync.supported) {
        return [];
      }
      if (!sync.ingested) {
        await enqueueSurgicalHmr(ctx.server, {
          kind: 'draft_updated',
          treeSha256: activeOverlay.effectiveTreeSha(),
          mode: activeOverlay.getMode(),
          changedPaths: [`pc/${target.pcRel}`],
        });
      }
      return [];
    },

    resolveId(source, importer) {
      if (source === VIRTUAL_DEV_BRIDGE_ID) {
        return source;
      }
      if (options.stage !== false) {
        if (source === VIRTUAL_STAGE_ENTRY_ID || source === VIRTUAL_STAGE_BRIDGE_ID) {
          return source;
        }
        if (source === '@dotwork/code-runtime' || source === '@dotwork/stage-protocol') {
          return resolveDotworkStagePackage(source);
        }
      }
      if (source.endsWith(VIRTUAL_PC_CSS_SUFFIX)) {
        return source;
      }
      const [sourceClean, sourceQuery = ''] = source.split('?');
      if (sourceClean!.endsWith('.pc')) {
        let resolved: string | null = null;
        if (sourceClean!.startsWith('/@fs/')) {
          resolved = `/${sourceClean!.slice('/@fs/'.length)}`;
        } else if (sourceClean!.startsWith('/')) {
          resolved = fs.existsSync(sourceClean!)
            ? sourceClean!
            : path.resolve(rootDir, sourceClean!.slice(1));
        } else if (importer) {
          const importerDir = path.dirname(importer.split('?')[0]!);
          resolved = path.resolve(importerDir, sourceClean!);
        }
        if (resolved) {
          // Strip Vite's internal HMR/import query params (`t`, `import`) so HMR re-fetches
          // reuse the same ModuleNode in Vite's moduleGraph instead of creating orphan duplicates.
          const params = sourceQuery ? new URLSearchParams(sourceQuery) : null;
          const takeParam = params?.get('take')?.trim();
          return takeParam ? `${resolved}?take=${encodeURIComponent(takeParam)}` : resolved;
        }
      }
      if (importer) {
        const importerClean = importer.split('?')[0]!;
        const importerDir = path.dirname(importerClean);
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
        // Encapsulated surface isolation: when a `.pc` file lives outside Vite's `rootDir`
        // (e.g. `../../pc/Broadsheet.pc` imported by `surfaces/web/`), resolve bare package imports
        // (like `@fourthplaces/prism-ui` or `react`) from the surface's own `rootDir` so Vite finds
        // `surfaces/web/node_modules/` and never leaks upward into a parent monorepo's `node_modules/`.
        const ctx = this as {
          resolve?: (
            s: string,
            imp?: string,
            opts?: { skipSelf?: boolean },
          ) => Promise<{ id: string } | null>;
        };
        if (
          importerClean.endsWith('.pc') &&
          !source.startsWith('.') &&
          !source.startsWith('/') &&
          !source.startsWith('\0') &&
          typeof ctx?.resolve === 'function'
        ) {
          return ctx.resolve(source, path.join(rootDir, '__dotwork_surface_root__.ts'), {
            skipSelf: true,
          });
        }
      }
      return null;
    },

    async load(id) {
      if (id === VIRTUAL_DEV_BRIDGE_ID) {
        return renderDevBridgeModule();
      }
      if (options.stage !== false) {
        if (id === VIRTUAL_STAGE_BRIDGE_ID) {
          return "export { attachDomCanvasBridge, computeRevealOverrides } from '@dotwork/code-runtime';\n";
        }
        if (id === VIRTUAL_STAGE_ENTRY_ID) {
          const active = await ensureOverlay();
          const stageCfg: DotworkViteStageOptions =
            typeof options.stage === 'object' && options.stage !== null ? options.stage : {};
          const relPcDir = path.relative(path.resolve(rootDir), path.resolve(active.pcDir)).replace(/\\/g, '/');
          const pcDirVitePrefix = relPcDir.startsWith('..')
            ? `/@fs/${path.resolve(active.pcDir).replace(/\\/g, '/').replace(/^\/+/, '')}`
            : relPcDir
              ? `/${relPcDir.replace(/^\/+/, '')}`
              : '/';
          const wrapperModuleId = stageCfg.wrapper
            ? stageCfg.wrapper.startsWith('/') || stageCfg.wrapper.startsWith('.')
              ? '/' +
                path
                  .relative(path.resolve(rootDir), path.resolve(rootDir, stageCfg.wrapper))
                  .replace(/\\/g, '/')
                  .replace(/^\/+/, '')
              : stageCfg.wrapper
            : null;
          return renderStageEntryModule({
            pcDirVitePrefix,
            bridgeModuleId: VIRTUAL_STAGE_BRIDGE_ID,
            wrapperModuleId,
            extraImports: stageCfg.imports,
          });
        }
      }

      const activeOverlay = overlay ?? (await ensureOverlay());
      if (!activeOverlay) return null;

      const [cleanId, rawQuery = ''] = id.split('?');
      const queryParams = rawQuery ? new URLSearchParams(rawQuery) : null;
      const takeOverride = queryParams?.get('take')?.trim() || undefined;

      // 1. Virtual CSS module emitted for direct `*.pc` imports (preserving `?take=` overrides).
      // Query MUST end with `.css` (`?take=...&dotwork-pc.css`) so Vite 7 `isCSSRequest()` routes it through CSS!
      const virtualCssKey = VIRTUAL_PC_CSS_SUFFIX.slice(1); // 'dotwork-pc.css'
      if (id.endsWith(VIRTUAL_PC_CSS_SUFFIX) || Boolean(queryParams?.has(virtualCssKey))) {
        const pcAbs = cleanId!;
        const target = activeOverlay.resolvePcTarget(pcAbs);
        if (!target) return null;
        const compiled = await activeOverlay.compilePc(target.pcRel, undefined, true, takeOverride);
        if (!compiled.ok) {
          // P1-15: Fail closed on compile/revision failure instead of silently serving stale CSS!
          throw new Error(
            `Dotwork CSS compile failed for ${target.pcRel}: ${compiled.error ?? 'compile failed'}`,
          );
        }
        return compiled.css ?? '';
      }

      // 2. Direct `*.pc` OR pre-generated `*.pc.tsx` / `*.pc.css` imports (e.g. Mothership!).
      const pcTarget = activeOverlay.resolvePcTargetWithDir(id);
      if (pcTarget) {
        const isDirectPc = cleanId!.endsWith('.pc');
        const cssImportPath = isDirectPc
          ? takeOverride
            ? `${cleanId}?take=${encodeURIComponent(takeOverride)}&${virtualCssKey}`
            : `${cleanId}${VIRTUAL_PC_CSS_SUFFIX}`
          : `./${path.basename(pcTarget.pcRel)}.css${takeOverride ? `?take=${encodeURIComponent(takeOverride)}` : ''}`;
        const compiled = await activeOverlay.compilePc(pcTarget.pcRel, cssImportPath, true, takeOverride);
        if (!compiled.ok) {
          // P1-15: Fail closed on compile/revision failure instead of returning `null` and
          // falling through to stale disk companions!
          throw new Error(
            `Dotwork compile failed for ${pcTarget.pcRel}: ${compiled.error ?? 'compile failed'}`,
          );
        }
        if (pcTarget.kind === 'css') {
          return compiled.css ?? '';
        }
        const outCode = isDirectPc
          ? (compiled.js ?? compiled.tsx ?? '')
          : (compiled.tsx ?? '');
        if (!takeOverride) {
          lastServedJs.set(`${pcTarget.pcDir}|${pcTarget.pcRel}`, {
            hash: hashText(outCode),
            cssImportPath,
            isDirectPc,
          });
        }
        recordPcDeps(pcTarget.pcRel, outCode);
        return outCode;
      }

      // 3. Virtual Draft Take overlay for hand-written host files (zero disk write until Save!).
      const overlaidWsPath = activeOverlay.resolveOverlaidHostPath(id);
      if (overlaidWsPath) {
        const overlaid = await activeOverlay.readOverlaidFile(overlaidWsPath);
        if (overlaid.kind === 'present') {
          return overlaid.text;
        }
        if (overlaid.kind === 'removed') {
          throw new Error(
            `[dotwork] File "${overlaidWsPath}" was deleted in Draft Take "${activeOverlay.refName}".`,
          );
        }
        if (overlaid.kind === 'error') {
          // M26 (`P1-14`): Fail closed on overlay read/revision failure instead of silently falling
          // through to disk bytes!
          throw new Error(`[dotwork] ${overlaid.error}`);
        }
      }

      return null;
    },

    transform(code, id) {
      if (options.stampHostJsx === false) return null;
      const cleanId = id.split('?')[0]!;
      if (
        cleanId.includes('/node_modules/') ||
        cleanId.endsWith('.pc') ||
        cleanId.endsWith('.pc.tsx') ||
        (!cleanId.endsWith('.tsx') && !cleanId.endsWith('.jsx'))
      ) {
        return null;
      }
      const rel = path.relative(realpathSafe(rootDir), realpathSafe(cleanId)).replace(/\\/g, '/');
      const stamped = stampJsxSourceAttributes(code, rel);
      if (stamped === code) return null;
      return { code: stamped, map: null };
    },

    transformIndexHtml(_html, ctx) {
      if (options.injectBar === false) return [];
      const reqPath = ctx?.originalUrl ?? ctx?.path ?? '';
      const configuredStagePath =
        (typeof options.stage === 'object' && options.stage?.path?.trim()) || '/__dotwork/stage';
      if (reqPath.startsWith(configuredStagePath)) {
        return [];
      }
      return [
        {
          tag: 'script',
          attrs: {
            type: 'module',
            src: VIRTUAL_DEV_BRIDGE_ID,
            'data-dotwork-dev-bridge': '1',
          } as Record<string, string | boolean>,
          injectTo: 'head' as const,
        },
        {
          tag: 'script',
          attrs: {
            type: 'module',
            src: '/__dotwork/bar.js',
            'data-dotwork-live-bar': '1',
          } as Record<string, string | boolean>,
          injectTo: 'body' as const,
        },
      ];
    },
  };
}
