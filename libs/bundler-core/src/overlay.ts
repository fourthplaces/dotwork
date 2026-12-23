import fs from 'node:fs';
import path from 'node:path';
import type { DaemonHandle } from './daemon.ts';

export type OverlayViewMode = 'draft' | 'disk';

export interface LiveDraftChangedPath {
  path: string;
  changeKind: 'added' | 'modified' | 'removed';
  sha256: string;
  beforeSha256?: string;
  mediaType?: string;
}

export interface LiveDraftManifest {
  sessionId: string;
  refName: string;
  hasDraft: boolean;
  unsavedBeats: number;
  mainBeatId: string;
  mainTreeSha256: string;
  draftBeatId?: string | null;
  draftTreeSha256?: string | null;
  changedPaths: LiveDraftChangedPath[];
  pcFiles: string[];
  designerReady: boolean;
  designerProvider: string;
  designerModel: string;
  projectRoot?: string | null;
}

export interface CompiledPcModule {
  ok: boolean;
  pcPath: string;
  refName: string;
  treeSha256: string;
  js?: string;
  tsx?: string;
  css?: string;
  dts?: string;
  components?: Array<{ name: string; variants: string[] }>;
  error?: string;
}

export interface OverlayUpdateEvent {
  kind: 'draft_updated' | 'draft_saved' | 'draft_discarded' | 'compare_toggled';
  treeSha256: string;
  mode: OverlayViewMode;
  changedPaths: string[];
  liveCssPatch?: Record<string, string>;
  refName?: string;
  sessionId?: string;
}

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

function parseDotworkTomlPcDirs(projectRoot: string): string[] {
  const tomlPath = path.join(projectRoot, 'dotwork.toml');
  if (!fs.existsSync(tomlPath)) return [];
  let raw = '';
  try {
    raw = fs.readFileSync(tomlPath, 'utf8');
  } catch {
    return [];
  }
  const lines = raw.split(/\r?\n/);
  let inPaperclip = false;
  let dirsChunk = '';
  let collectingArray = false;
  for (const rawLine of lines) {
    const line = rawLine.replace(/#.*$/, '').trim();
    if (!line) continue;
    if (line.startsWith('[') && !collectingArray) {
      inPaperclip = line === '[paperclip]';
      continue;
    }
    if (!inPaperclip) continue;
    if (!collectingArray) {
      const m = /^dirs\s*=\s*(.*)$/.exec(line);
      if (m) {
        dirsChunk = m[1] ?? '';
        if (dirsChunk.includes(']')) break;
        collectingArray = true;
      }
    } else {
      dirsChunk += ' ' + line;
      if (line.includes(']')) break;
    }
  }
  if (!dirsChunk) return [];
  const dirs: string[] = [];
  const strRe = /"([^"]+)"|'([^']+)'/g;
  let match: RegExpExecArray | null;
  while ((match = strRe.exec(dirsChunk)) !== null) {
    const entry = (match[1] ?? match[2] ?? '').trim();
    if (entry && !entry.includes('..')) {
      const abs = path.resolve(projectRoot, entry);
      if (fs.existsSync(abs) && fs.statSync(abs).isDirectory()) {
        dirs.push(realpathSafe(abs));
      }
    }
  }
  return dirs;
}

/**
 * Virtual-filesystem Draft Take overlay controller shared by Vite, Webpack, and Next.js plugins.
 *
 * Maps BOTH direct `*.pc` imports AND pre-generated `*.pc.tsx` / `*.pc.css` imports (like
 * Mothership) cleanly onto `TreeView(take/live-bar/default)` when `mode === 'draft'` or
 * `TreeView('main')` when `mode === 'disk'`.
 */
export class DraftOverlayController {
  readonly daemon: DaemonHandle;
  readonly pcDir: string;
  readonly pcDirs: string[];
  readonly refName: string;
  readonly tokenPrefix?: string;

  private readonly projectRootCanon: string;
  private mode: OverlayViewMode = 'draft';
  private manifest: LiveDraftManifest | null = null;
  private manifestReqSeq = 0;
  private appliedManifestReqSeq = 0;
  private compileCache = new Map<string, CompiledPcModule>();
  private listeners = new Set<(ev: OverlayUpdateEvent) => void>();
  private sseAbort: AbortController | null = null;

  constructor(options: {
    daemon: DaemonHandle;
    refName?: string;
    tokenPrefix?: string;
  }) {
    this.daemon = options.daemon;
    this.refName = options.refName ?? 'take/live-bar/default';
    this.tokenPrefix = options.tokenPrefix;
    this.projectRootCanon = realpathSafe(options.daemon.projectRoot);
    const configuredDirs = parseDotworkTomlPcDirs(this.projectRootCanon);
    if (configuredDirs.length > 0) {
      this.pcDirs = configuredDirs;
      this.pcDir = configuredDirs[0]!;
    } else {
      const candidatePcDir = path.join(this.projectRootCanon, 'pc');
      this.pcDir =
        fs.existsSync(candidatePcDir) && fs.statSync(candidatePcDir).isDirectory()
          ? realpathSafe(candidatePcDir)
          : this.projectRootCanon;
      this.pcDirs = [this.pcDir];
    }
  }

  getMode(): OverlayViewMode {
    return this.mode;
  }

  getManifest(): LiveDraftManifest | null {
    return this.manifest;
  }

  effectiveRefName(): string {
    if (this.mode === 'disk') return 'main';
    return this.manifest?.hasDraft ? this.refName : 'main';
  }

  effectiveTreeSha(): string {
    if (this.mode === 'disk' || !this.manifest?.hasDraft) {
      return this.manifest?.mainTreeSha256 ?? 'main';
    }
    return this.manifest.draftTreeSha256 ?? this.manifest.mainTreeSha256 ?? 'draft';
  }

  onUpdate(listener: (ev: OverlayUpdateEvent) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private notify(ev: OverlayUpdateEvent): void {
    for (const fn of this.listeners) {
      try {
        fn(ev);
      } catch {
        // Isolate subscriber errors
      }
    }
  }

  private headers(): Record<string, string> {
    const h: Record<string, string> = { 'content-type': 'application/json' };
    if (this.daemon.token) h.authorization = `Bearer ${this.daemon.token}`;
    return h;
  }

  async refreshManifest(): Promise<LiveDraftManifest> {
    const seq = ++this.manifestReqSeq;
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/manifest?ref=${encodeURIComponent(this.refName)}`;
    const res = await fetch(url, { headers: this.headers() });
    if (!res.ok) {
      throw new Error(`Failed to fetch draft manifest (${res.status})`);
    }
    const next = (await res.json()) as LiveDraftManifest;
    // P2-5: Monotonic install guard — never let an older overlapping manifest response overwrite
    // a newer ALREADY-APPLIED manifest, while still allowing an in-order response to install even
    // if a second request is concurrently in flight!
    if (seq >= this.appliedManifestReqSeq) {
      this.appliedManifestReqSeq = seq;
      this.manifest = next;
    }
    return this.manifest ?? next;
  }

  clearCache(): void {
    this.compileCache.clear();
  }

  /**
   * Synchronously notify `dotwork-serve` that a `.pc` file changed on disk so it ingests
   * immediately (~1ms) instead of waiting for the background polling watcher.
   * Returns `true` when the server supports `/draft/sync-disk`, `false` on older servers (404).
   */
  async syncDiskPcFile(
    pcRel: string,
  ): Promise<{ supported: boolean; ingested: boolean; error?: string }> {
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/sync-disk`;
    try {
      const res = await fetch(url, {
        method: 'POST',
        headers: this.headers(),
        body: JSON.stringify({ pcPath: pcRel }),
      });
      if (res.status === 404 || res.status === 405) {
        return { supported: false, ingested: false };
      }
      if (!res.ok) {
        let errText = `HTTP ${res.status}`;
        try {
          const body = (await res.json()) as { error?: string };
          if (typeof body?.error === 'string' && body.error.trim().length > 0) {
            errText = body.error.trim();
          }
        } catch {
          // Non-JSON error body
        }
        return { supported: true, ingested: false, error: errText };
      }
      const data = (await res.json()) as { ingested?: boolean };
      this.compileCache.clear();
      await this.refreshManifest().catch(() => {});
      return { supported: true, ingested: Boolean(data.ingested) };
    } catch (err) {
      return {
        supported: false,
        ingested: false,
        error: err instanceof Error ? err.message : String(err),
      };
    }
  }

  async setCompareMode(mode: OverlayViewMode): Promise<OverlayUpdateEvent> {
    this.mode = mode;
    this.compileCache.clear();
    if (!this.manifest) {
      await this.refreshManifest();
    }
    const changedPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
    const ev: OverlayUpdateEvent = {
      kind: 'compare_toggled',
      treeSha256: this.effectiveTreeSha(),
      mode: this.mode,
      changedPaths,
      refName: this.refName,
      sessionId: this.daemon.sessionId,
    };
    this.notify(ev);
    return ev;
  }

  /**
   * Resolve an absolute disk path (`foo.pc`, `foo.pc.tsx`, or `foo.pc.css`) inside the tracked
   * Dotwork project into `{ pcRel, kind }`, or `null` if it is outside the `.pc` tree.
   */
  resolvePcTarget(
    absFilePath: string,
  ): { pcRel: string; kind: 'tsx' | 'css' } | null {
    const clean = absFilePath.split('?')[0]!;
    const resolved = realpathSafe(clean);
    for (const pcBase of this.pcDirs) {
      if (!resolved.startsWith(pcBase + path.sep)) {
        continue;
      }
      const rel = path.relative(pcBase, resolved).replace(/\\/g, '/');
      if (rel.endsWith('.pc.tsx')) {
        return { pcRel: rel.slice(0, -4), kind: 'tsx' };
      }
      if (rel.endsWith('.pc.css')) {
        return { pcRel: rel.slice(0, -4), kind: 'css' };
      }
      if (rel.endsWith('.pc')) {
        return { pcRel: rel, kind: 'tsx' };
      }
    }
    return null;
  }

  /**
   * Check whether a non-`.pc` absolute file path has an active virtual Draft Take overlay.
   */
  resolveOverlaidHostPath(absFilePath: string): string | null {
    if (this.mode === 'disk' || !this.manifest?.hasDraft) return null;
    const clean = realpathSafe(absFilePath.split('?')[0]!);
    const root = this.projectRootCanon;
    const repoRoot = path.dirname(root);
    for (const item of this.manifest.changedPaths) {
      if (item.path.startsWith('pc/')) continue;
      const stripped = item.path.startsWith('code/') ? item.path.slice(5) : item.path;
      if (
        clean === realpathSafe(path.resolve(root, stripped)) ||
        clean === realpathSafe(path.resolve(repoRoot, stripped)) ||
        clean === realpathSafe(path.resolve(root, item.path))
      ) {
        return item.path;
      }
    }
    return null;
  }

  /**
   * Compile a `.pc` module strictly from `TreeView(effectiveRef)` with dev provenance enabled,
   * memoized by `(pcRel, effectiveTreeSha, cssImportPath)`.
   */
  async compilePc(
    pcRel: string,
    cssImportPath?: string,
    emitDevProvenance = true,
    refNameOverride?: string,
  ): Promise<CompiledPcModule> {
    if (!this.manifest) {
      await this.refreshManifest();
    }
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/compile-pc`;
    const fetchCompiled = async (targetRef: string): Promise<CompiledPcModule> => {
      const res = await fetch(url, {
        method: 'POST',
        headers: this.headers(),
        body: JSON.stringify({
          pcPath: pcRel,
          refName: targetRef,
          cssImportPath,
          emitDevProvenance,
          tokenPrefix: this.tokenPrefix,
        }),
      });
      return (await res.json()) as CompiledPcModule;
    };
    const storeCache = (compiled: CompiledPcModule, key: string) => {
      if (this.compileCache.size > 256) {
        const firstKey = this.compileCache.keys().next().value;
        if (firstKey !== undefined) this.compileCache.delete(firstKey);
      }
      this.compileCache.set(key, compiled);
    };

    const refName = refNameOverride?.trim() || this.effectiveRefName();
    const treeSha = refNameOverride?.trim() ? `override:${refName}` : this.effectiveTreeSha();
    const cacheKey = `${pcRel}|${refName}|${treeSha}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
    if (!refNameOverride) {
      const hit = this.compileCache.get(cacheKey);
      if (hit) return hit;
    }

    const compiled = await fetchCompiled(refName);
    // P1.8 + P1.11: Verify the daemon's returned `(refName, treeSha256)` matches BOTH the cache
    // slot AND the caller's intended revision! If the active revision shifted mid-flight, refresh
    // the manifest and retry once against the fresh revision — NEVER return mismatched bytes!
    if (compiled.ok && compiled.refName && compiled.treeSha256) {
      const refMatches = compiled.refName === refName;
      const treeMatches =
        Boolean(refNameOverride?.trim()) || !treeSha || compiled.treeSha256 === treeSha;
      const returnedKey = `${pcRel}|${compiled.refName}|${compiled.treeSha256}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
      storeCache(compiled, refMatches && treeMatches ? cacheKey : returnedKey);
      if (refMatches && treeMatches) {
        return compiled;
      }
      if (!refNameOverride?.trim()) {
        await this.refreshManifest().catch(() => {});
        const freshRef = this.effectiveRefName();
        const freshTree = this.effectiveTreeSha();
        if (compiled.refName === freshRef && (!freshTree || compiled.treeSha256 === freshTree)) {
          return compiled;
        }
        const retry = await fetchCompiled(freshRef);
        if (retry.ok && retry.refName && retry.treeSha256) {
          const retryKey = `${pcRel}|${retry.refName}|${retry.treeSha256}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
          storeCache(retry, retryKey);
          if (retry.refName === freshRef && (!freshTree || retry.treeSha256 === freshTree)) {
            return retry;
          }
          return {
            ok: false,
            pcPath: pcRel,
            refName: retry.refName,
            treeSha256: retry.treeSha256,
            error: `Revision changed during compile (expected ${freshRef}@${freshTree}, got ${retry.refName}@${retry.treeSha256})`,
          };
        }
        return retry;
      }
      return {
        ok: false,
        pcPath: pcRel,
        refName: compiled.refName,
        treeSha256: compiled.treeSha256,
        error: `Requested ref ${refName} unavailable (daemon fell back to ${compiled.refName})`,
      };
    }
    return compiled;
  }

  /**
   * Read a virtual host file from the active overlay with explicit deletion semantics (P2-7):
   * - `{ kind: 'present', text }` when the overlay serves file text,
   * - `{ kind: 'removed' }` when the active Draft Take explicitly deleted the host file (so
   *   bundlers never silently fall back to reading the deleted disk file!),
   * - `{ kind: 'unhandled' }` when the file is not overlaid.
   */
  async readOverlaidFile(
    wsPath: string,
  ): Promise<{ kind: 'present'; text: string } | { kind: 'removed' } | { kind: 'unhandled' }> {
    const isStagedRemoval =
      this.mode === 'draft' &&
      Boolean(
        this.manifest?.changedPaths?.some(
          (c) => c.path === wsPath && c.changeKind === 'removed',
        ),
      );
    if (isStagedRemoval) {
      return { kind: 'removed' };
    }
    const refName = this.effectiveRefName();
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/file?ref=${encodeURIComponent(refName)}&path=${encodeURIComponent(wsPath)}`;
    const res = await fetch(url, { headers: this.headers() });
    if (res.ok) {
      return { kind: 'present', text: await res.text() };
    }
    if (res.status === 404 && this.mode === 'draft') {
      const stillRemoved = Boolean(
        this.manifest?.changedPaths?.some(
          (c) => c.path === wsPath && c.changeKind === 'removed',
        ),
      );
      if (stillRemoved) {
        return { kind: 'removed' };
      }
    }
    return { kind: 'unhandled' };
  }

  async readOverlaidFileText(wsPath: string): Promise<string | null> {
    const res = await this.readOverlaidFile(wsPath);
    return res.kind === 'present' ? res.text : null;
  }

  /**
   * Subscribe to live `dotworkd` SSE session events so any draft edit, save, or discard
   * immediately refreshes the overlay manifest and fires surgical bundler HMR invalidation.
   */
  startEventStream(): void {
    if (this.sseAbort) return;
    const ctrl = new AbortController();
    this.sseAbort = ctrl;

    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/events`;
    const headers: Record<string, string> = { accept: 'text/event-stream' };
    if (this.daemon.token) headers.authorization = `Bearer ${this.daemon.token}`;

    (async () => {
      let backoffMs = 250;
      let hasConnectedOnce = false;
      const reconcileAfterGap = async () => {
        const prevTree = this.effectiveTreeSha();
        const prevPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
        this.compileCache.clear();
        await this.refreshManifest().catch(() => {});
        const nextTree = this.effectiveTreeSha();
        const allPaths = Array.from(
          new Set(
            [
              ...prevPaths,
              ...(this.manifest?.changedPaths ?? []).map((c) => c.path),
              ...(this.manifest?.pcFiles ?? []).map((p) => (p.startsWith('pc/') ? p : `pc/${p}`)),
            ].filter(Boolean),
          ),
        );
        if (nextTree !== prevTree || allPaths.length > 0) {
          this.notify({
            kind: 'draft_updated',
            treeSha256: nextTree,
            mode: this.mode,
            changedPaths: allPaths,
            refName: this.refName,
            sessionId: this.daemon.sessionId,
          });
        }
      };

      while (!ctrl.signal.aborted) {
        try {
          const res = await fetch(url, { headers, signal: ctrl.signal });
          if (!res.ok || !res.body) {
            throw new Error(`SSE status ${res.status}`);
          }
          backoffMs = 250;
          if (hasConnectedOnce) {
            await reconcileAfterGap();
          }
          hasConnectedOnce = true;
          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = '';
          let currentEvent = '';
          while (!ctrl.signal.aborted) {
            const { done, value } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            let idx: number;
            while ((idx = buf.indexOf('\n')) !== -1) {
              const line = buf.slice(0, idx).trim();
              buf = buf.slice(idx + 1);
              if (!line) {
                currentEvent = '';
                continue;
              }
              if (line.startsWith('event:')) {
                currentEvent = line.slice(6).trim();
              } else if (line.startsWith('data:')) {
                const raw = line.slice(5).trim();
                if (!raw) continue;
                let parsed: Record<string, unknown> | null = null;
                try {
                  parsed = JSON.parse(raw) as Record<string, unknown>;
                } catch {
                  continue;
                }
                const evType = (parsed.eventType as string | undefined) ?? currentEvent;
                if (evType === 'resync_required') {
                  await reconcileAfterGap();
                  continue;
                }
                if (
                  evType === 'reconcile_committed' ||
                  evType === 'pc_updated' ||
                  evType === 'pc_files_changed'
                ) {
                  const payload = (parsed.payload as Record<string, unknown> | undefined) ?? parsed;
                  const rawPaths: string[] = [];
                  for (const key of ['changedFiles', 'affectedFiles', 'changedPaths']) {
                    const arr = payload[key];
                    if (Array.isArray(arr)) {
                      for (const item of arr) {
                        if (typeof item === 'string' && item.trim()) rawPaths.push(item.trim());
                      }
                    }
                  }
                  for (const key of ['path', 'file', 'entry']) {
                  const val = payload[key];
                  if (typeof val === 'string' && val.trim()) rawPaths.push(val.trim());
                }
                const normalizedPaths = Array.from(
                  new Set(
                    rawPaths.map((p) => {
                      const clean = p.replace(/^\/+/, '');
                      return clean.endsWith('.pc') && !clean.startsWith('pc/')
                        ? `pc/${clean}`
                        : clean;
                    }),
                  ),
                );
                if (normalizedPaths.length === 0 && evType === 'reconcile_committed') {
                  continue;
                }
                this.compileCache.clear();
                await this.refreshManifest().catch(() => {});
                this.notify({
                  kind: 'draft_updated',
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.mode,
                  changedPaths:
                    normalizedPaths.length > 0
                      ? normalizedPaths
                      : (this.manifest?.pcFiles ?? []).map((p) =>
                          p.startsWith('pc/') ? p : `pc/${p}`,
                        ),
                  refName: this.refName,
                  sessionId: this.daemon.sessionId,
                });
              } else if (
                evType === 'live_draft_updated' ||
                evType === 'live_draft_saved' ||
                evType === 'live_draft_discarded'
              ) {
                const payload = (parsed.payload as Record<string, unknown> | undefined) ?? parsed;
                // Strictly filter SSE draft events by active `this.refName` BEFORE clearing caches,
                // refreshing manifests, or notifying HMR listeners so foreign Takes NEVER leak
                // into this overlay or alter explicit disk-compare mode!
                const evRef =
                  typeof payload.refName === 'string' ? payload.refName.trim() : '';
                if (!evRef || evRef !== this.refName) {
                  continue;
                }
                const prevPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
                this.compileCache.clear();
                await this.refreshManifest().catch(() => {});
                // Preserve explicit user compare mode (`this.mode`) until the user changes it!
                const payloadPaths = Array.isArray(payload.changedPaths)
                  ? payload.changedPaths.map((x) =>
                      typeof x === 'string'
                        ? x
                        : typeof x === 'object' && x !== null && 'path' in x
                          ? String((x as { path: unknown }).path)
                          : '',
                    )
                  : [];
                const mergedPaths = Array.from(
                  new Set([
                    ...prevPaths,
                    ...payloadPaths,
                    ...(this.manifest?.changedPaths ?? []).map((c) => c.path),
                  ].filter(Boolean)),
                );
                const liveCssPatch =
                  this.mode !== 'disk' &&
                  typeof payload.liveCssPatch === 'object' &&
                  payload.liveCssPatch !== null
                    ? (payload.liveCssPatch as Record<string, string>)
                    : undefined;
                this.notify({
                  kind:
                    evType === 'live_draft_saved'
                      ? 'draft_saved'
                      : evType === 'live_draft_discarded'
                        ? 'draft_discarded'
                        : 'draft_updated',
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.mode,
                  changedPaths: mergedPaths,
                  liveCssPatch,
                  refName: this.refName,
                  sessionId: this.daemon.sessionId,
                });
              }
            }
          }
        }
        } catch {
          if (ctrl.signal.aborted) break;
        }
        if (ctrl.signal.aborted) break;
        await new Promise<void>((resolve) => {
          const onAbort = () => {
            clearTimeout(t);
            resolve();
          };
          const t = setTimeout(() => {
            ctrl.signal.removeEventListener('abort', onAbort);
            resolve();
          }, backoffMs);
          ctrl.signal.addEventListener('abort', onAbort, { once: true });
        });
        backoffMs = Math.min(backoffMs * 2, 5000);
      }
      if (this.sseAbort === ctrl) {
        this.sseAbort = null;
      }
    })();
  }

  stopEventStream(): void {
    this.sseAbort?.abort();
    this.sseAbort = null;
  }
}
