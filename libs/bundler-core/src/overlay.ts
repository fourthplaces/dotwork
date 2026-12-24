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
  diskPath?: string | null;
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
  pcKeyMode?: 'project-relative' | 'dir-relative';
  pcDirs?: string[];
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
      // M28 (`P1-11`): Keep ALL configured dirs regardless of current filesystem existence so
      // `isMultiDir` identity matches `dotwork-server`'s `configured_dirs.len() > 1` rule even
      // before a configured directory has been created on disk!
      const abs = path.resolve(projectRoot, entry);
      dirs.push(realpathSafe(abs));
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
  private overrideRefManifests = new Map<
    string,
    { manifest?: LiveDraftManifest; treeSha256: string; changedPaths: string[]; hasDraft: boolean }
  >();
  // M28/M30 (`P1-09`, `P2-04`, `P2-05`): Independent monotonic request/applied sequence fences,
  // in-flight counters, and last-accepted snapshots for every watched override ref so out-of-order
  // responses or fallback evictions can NEVER regress state or return stale data!
  private overrideRefReqSeq = new Map<string, number>();
  private overrideRefAppliedSeq = new Map<string, number>();
  private overrideRefInFlight = new Map<string, number>();
  private overrideRefLastAccepted = new Map<
    string,
    { manifest: LiveDraftManifest; treeSha256: string; changedPaths: string[] }
  >();
  // M31/M32/M33 (`P1-09`, `P1-12`, `P1-09`): Separate actively mounted override-ref subscriptions
  // (and their compact known workspace paths for gap-deletion reconciliation!) from the bounded
  // 32-entry `overrideRefManifests` data cache. Mounted subscriptions are NEVER silently evicted
  // by an arbitrary cap; they are retired explicitly on unmount (`unsubscribeOverrideRef` /
  // `clearOverrideRefSubscriptions`) or when a Take is discarded via SSE.
  private subscribedOverrideRefs = new Set<string>();
  private subscribedOverrideKnownPaths = new Map<string, string[]>();
  private subscribedOverrideLastTree = new Map<string, string>();
  // M34/M35 (`P1-06`, `P1-07`, `P2-01`): Monotonic controller-wide generation allocator where
  // `overrideRefSubGen` stores an entry ONLY while a ref is actively subscribed! Unsubscribing or
  // clearing immediately deletes the key so retired refs are both strictly fenced (`0` !=
  // captured positive gen, and re-subscription gets a strictly higher `nextSubGen`) AND bounded
  // (`size <= subscribedOverrideRefs.size` at rest across arbitrarily many Take names!).
  private nextSubGen = 1;
  private overrideRefSubGen = new Map<string, number>();
  // M28 (`P1-10`): Track whether any explicit `?take=main` module has been requested so main
  // advances invalidate main-qualified modules even while the default overlay stays on a Take!
  private watchingExplicitMain = false;
  private listeners = new Set<(ev: OverlayUpdateEvent) => void>();
  private sseAbort: AbortController | null = null;

  private currentOverrideSubGen(refName: string): number {
    return this.overrideRefSubGen.get(refName) ?? 0;
  }

  private recordSubscribedOverrideRef(
    refName: string,
    knownPaths?: string[],
    treeSha256?: string,
  ): number {
    if (!refName || refName === 'main' || refName === this.refName) return 0;
    let gen = this.overrideRefSubGen.get(refName);
    if (!this.subscribedOverrideRefs.has(refName) || gen === undefined) {
      gen = this.nextSubGen++;
      this.overrideRefSubGen.set(refName, gen);
    }
    this.subscribedOverrideRefs.add(refName);
    if (knownPaths) {
      this.subscribedOverrideKnownPaths.set(refName, knownPaths);
    }
    if (treeSha256 !== undefined) {
      this.subscribedOverrideLastTree.set(refName, treeSha256);
    }
    return gen;
  }

  private releaseIdleRetiredRefBookkeeping(refName: string): void {
    if ((this.overrideRefInFlight.get(refName) ?? 0) === 0) {
      this.overrideRefInFlight.delete(refName);
      if (!this.overrideRefManifests.has(refName)) {
        this.overrideRefLastAccepted.delete(refName);
      }
      if (!this.subscribedOverrideRefs.has(refName) && !this.overrideRefManifests.has(refName)) {
        this.overrideRefReqSeq.delete(refName);
        this.overrideRefAppliedSeq.delete(refName);
        this.overrideRefSubGen.delete(refName);
      }
    }
  }

  /** Explicitly retire an unmounted or discarded override-ref subscription. */
  unsubscribeOverrideRef(refName: string): void {
    if (!refName) return;
    this.overrideRefSubGen.delete(refName);
    this.subscribedOverrideRefs.delete(refName);
    this.subscribedOverrideKnownPaths.delete(refName);
    this.subscribedOverrideLastTree.delete(refName);
    this.overrideRefManifests.delete(refName);
    this.overrideRefLastAccepted.delete(refName);
    this.releaseIdleRetiredRefBookkeeping(refName);
  }

  /** Explicitly clear all mounted override-ref subscriptions (e.g., on host teardown). */
  clearOverrideRefSubscriptions(): void {
    this.overrideRefSubGen.clear();
    this.subscribedOverrideRefs.clear();
    this.subscribedOverrideKnownPaths.clear();
    this.subscribedOverrideLastTree.clear();
    this.overrideRefManifests.clear();
    this.overrideRefLastAccepted.clear();
    const allTracked = new Set<string>([
      ...this.overrideRefReqSeq.keys(),
      ...this.overrideRefAppliedSeq.keys(),
      ...this.overrideRefInFlight.keys(),
    ]);
    for (const refName of allTracked) {
      this.releaseIdleRetiredRefBookkeeping(refName);
    }
  }

  /**
   * M30 (`P2-07`): Single canonical converter from manifest-relative `pcFiles` entries to
   * workspace-namespaced `pc/<rel>` paths (unconditionally re-prefixing one `pc/` so multi-dir
   * projects with a physical `pc/` directory preserve `pc/pc/card.pc` across every event branch).
   */
  private toWorkspacePcPaths(pcFiles?: string[]): string[] {
    return (pcFiles ?? []).map((p) => `pc/${p}`);
  }

  /**
   * M30 (`P2-04`): Centralized bounded override-cache eviction preserving monotonic
   * `overrideRefReqSeq` / `overrideRefAppliedSeq` fences across BOTH normal and fallback paths!
   */
  private evictOverrideRefIfFull(incomingRef: string): void {
    if (this.overrideRefManifests.size >= 32 && !this.overrideRefManifests.has(incomingRef)) {
      const oldest = this.overrideRefManifests.keys().next().value;
      if (oldest !== undefined) {
        this.overrideRefManifests.delete(oldest);
        if ((this.overrideRefInFlight.get(oldest) ?? 0) === 0) {
          this.overrideRefLastAccepted.delete(oldest);
        }
      }
    }
  }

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

  /**
   * M27 (`P1-16`, `P1-17`): Fetch and track revision state for an explicit `?take=B` override ref
   * WITHOUT mutating the default overlay `this.manifest` or `this.mode`.
   */
  async refreshManifestForRef(
    refName: string,
    opts?: { requireActiveSubscription?: boolean },
  ): Promise<{
    manifest: LiveDraftManifest;
    treeSha256: string;
    changedPaths: string[];
    superseded?: boolean;
    retired?: boolean;
  }> {
    const cleanRef = refName.trim();
    if (opts?.requireActiveSubscription && !this.subscribedOverrideRefs.has(cleanRef)) {
      return {
        manifest: (this.manifest ?? {
          sessionId: this.daemon.sessionId,
          refName: cleanRef,
          hasDraft: false,
          mainBeatId: '',
          mainTreeSha256: '',
          draftBeatId: '',
          draftTreeSha256: '',
          changedPaths: [],
          pcFiles: [],
          designerReady: false,
          designerProvider: '',
          designerModel: '',
        }) as LiveDraftManifest,
        treeSha256: '',
        changedPaths: [],
        superseded: true,
        retired: true,
      };
    }
    const startSubGen = opts?.requireActiveSubscription
      ? this.currentOverrideSubGen(cleanRef)
      : this.recordSubscribedOverrideRef(cleanRef);
    const seq = (this.overrideRefReqSeq.get(cleanRef) ?? 0) + 1;
    this.overrideRefReqSeq.set(cleanRef, seq);
    this.overrideRefInFlight.set(cleanRef, (this.overrideRefInFlight.get(cleanRef) ?? 0) + 1);
    try {
      const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/manifest?ref=${encodeURIComponent(cleanRef)}`;
      const res = await fetch(url, { headers: this.headers() });
      if (!res.ok) {
        throw new Error(`Failed to fetch draft manifest for ref "${cleanRef}" (${res.status})`);
      }
      const next = (await res.json()) as LiveDraftManifest;
      const treeSha256 =
        cleanRef === 'main'
          ? (next.mainTreeSha256 ?? '')
          : next.hasDraft
            ? (next.draftTreeSha256 ?? next.mainTreeSha256 ?? '')
            : (next.mainTreeSha256 ?? '');
      const changedPaths = (next.changedPaths ?? []).map((c) => c.path);
      // M34/M35 (`P1-06`, `P2-01`): If this override ref was unsubscribed/retired while the fetch
      // was in flight (or re-subscribed under a newer generation), DO NOT repopulate caches or
      // resurrect its subscription!
      if (
        startSubGen === 0 ||
        this.currentOverrideSubGen(cleanRef) !== startSubGen ||
        !this.subscribedOverrideRefs.has(cleanRef)
      ) {
        return {
          manifest: next,
          treeSha256,
          changedPaths,
          superseded: true,
          retired: true,
        };
      }
      const appliedSeq = this.overrideRefAppliedSeq.get(cleanRef) ?? 0;
      if (seq >= appliedSeq) {
        this.overrideRefAppliedSeq.set(cleanRef, seq);
        this.evictOverrideRefIfFull(cleanRef);
        this.overrideRefManifests.set(cleanRef, {
          manifest: next,
          treeSha256,
          changedPaths,
          hasDraft: cleanRef === 'main' ? false : Boolean(next.hasDraft),
        });
        this.overrideRefLastAccepted.set(cleanRef, {
          manifest: next,
          treeSha256,
          changedPaths,
        });
        // M32 (`P1-12`): Retain compact known workspace paths alongside the subscription so even
        // after `overrideRefManifests` evicts `cleanRef`, gap recovery can invalidate deleted files!
        const knownPaths = Array.from(
          new Set([...changedPaths, ...this.toWorkspacePcPaths(next.pcFiles)].filter(Boolean)),
        );
        this.recordSubscribedOverrideRef(cleanRef, knownPaths, treeSha256);
        return {
          manifest: next,
          treeSha256,
          changedPaths,
          superseded: false,
        };
      }
      // M30 (`P2-05`): Never let a superseded/delayed response escape via `?? next` after cache
      // eviction — return the retained last-accepted snapshot and flag `superseded: true`!
      const current = this.overrideRefManifests.get(cleanRef);
      const lastAccepted = this.overrideRefLastAccepted.get(cleanRef);
      return {
        manifest: current?.manifest ?? lastAccepted?.manifest ?? next,
        treeSha256: current?.treeSha256 ?? lastAccepted?.treeSha256 ?? treeSha256,
        changedPaths: current?.changedPaths ?? lastAccepted?.changedPaths ?? changedPaths,
        superseded: true,
      };
    } finally {
      const remaining = Math.max(0, (this.overrideRefInFlight.get(cleanRef) ?? 1) - 1);
      if (remaining === 0) {
        this.overrideRefInFlight.delete(cleanRef);
        this.releaseIdleRetiredRefBookkeeping(cleanRef);
      } else {
        this.overrideRefInFlight.set(cleanRef, remaining);
      }
    }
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
    const res = this.resolvePcTargetWithDir(absFilePath);
    return res ? { pcRel: res.pcRel, kind: res.kind } : null;
  }

  /**
   * Authoritative configured `.pc` directories & key mode (`P1-11`):
   * Prefer daemon-declared `manifest.pcKeyMode` and `manifest.pcDirs` whenever loaded, falling
   * back to parsed `dotwork.toml` directories (including dirs not yet created on disk!).
   */
  private effectivePcDirs(): string[] {
    const manifestDirs = this.manifest?.pcDirs;
    if (Array.isArray(manifestDirs) && manifestDirs.length > 0) {
      const resolved: string[] = [];
      for (const raw of manifestDirs) {
        const clean = raw.trim();
        if (!clean || clean.includes('..')) continue;
        const abs = path.isAbsolute(clean)
          ? realpathSafe(clean)
          : realpathSafe(path.resolve(this.projectRootCanon, clean));
        if (!resolved.includes(abs)) resolved.push(abs);
      }
      if (resolved.length > 0) return resolved;
    }
    return this.pcDirs;
  }

  private isProjectRelativePcKeyMode(): boolean {
    if (this.manifest?.pcKeyMode === 'project-relative') return true;
    if (this.manifest?.pcKeyMode === 'dir-relative') return false;
    return this.effectivePcDirs().length > 1;
  }

  /**
   * Resolve an absolute disk path inside the tracked Dotwork project into `{ pcRel, kind, pcDir }`.
   * M26/M28 (`P1-13`, `P1-11`): Uses daemon-authoritative `manifest.pcKeyMode` / `pcDirs` (or
   * configured `dotwork.toml` dirs independent of filesystem existence) so multi-dir projects
   * never disagree with `dotwork-server` when a configured directory does not exist yet.
   */
  resolvePcTargetWithDir(
    absFilePath: string,
  ): { pcRel: string; kind: 'tsx' | 'css'; pcDir: string } | null {
    const clean = absFilePath.split('?')[0]!;
    const resolved = realpathSafe(clean);
    const dirs = this.effectivePcDirs();
    const isMultiDir = this.isProjectRelativePcKeyMode();
    for (const pcBase of dirs) {
      if (!resolved.startsWith(pcBase + path.sep)) {
        continue;
      }
      const relBase = isMultiDir ? this.projectRootCanon : pcBase;
      const rel = path.relative(relBase, resolved).replace(/\\/g, '/');
      if (rel.endsWith('.pc.tsx')) {
        return { pcRel: rel.slice(0, -4), kind: 'tsx', pcDir: pcBase };
      }
      if (rel.endsWith('.pc.css')) {
        return { pcRel: rel.slice(0, -4), kind: 'css', pcDir: pcBase };
      }
      if (rel.endsWith('.pc')) {
        return { pcRel: rel, kind: 'tsx', pcDir: pcBase };
      }
    }
    return null;
  }

  /**
   * Return canonical absolute `.pc` paths for a `pcRel` key (`P1-13`, `P1-11`): project-root-relative
   * when in project-relative key mode, `pcDir`-relative otherwise.
   */
  resolvePcAbsPaths(pcRel: string): string[] {
    if (this.isProjectRelativePcKeyMode()) {
      return [path.join(this.projectRootCanon, pcRel)];
    }
    return this.effectivePcDirs().map((dir) => path.join(dir, pcRel));
  }

  /**
   * Check whether a non-`.pc` absolute file path has an active virtual Draft Take overlay.
   * M27 (`P1-19`): Prefer the server-authoritative `diskPath` from `/draft/manifest` so unrelated
   * files in parent directories or sibling folders are NEVER shadowed by 3-path guessing!
   */
  resolveOverlaidHostPath(absFilePath: string): string | null {
    if (this.mode === 'disk' || !this.manifest?.hasDraft) return null;
    const clean = realpathSafe(absFilePath.split('?')[0]!);
    const root = this.projectRootCanon;
    for (const item of this.manifest.changedPaths) {
      if (item.path.startsWith('pc/')) continue;
      if (typeof item.diskPath === 'string' && item.diskPath.trim().length > 0) {
        if (clean === realpathSafe(item.diskPath)) {
          return item.path;
        }
        continue;
      }
      // Fallback for older servers omitting `diskPath`: confine strictly inside `projectRoot`.
      const stripped = item.path.startsWith('code/') ? item.path.slice(5) : item.path;
      if (
        clean === realpathSafe(path.resolve(root, item.path)) ||
        clean === realpathSafe(path.resolve(root, stripped))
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
    const trimmedOverride = refNameOverride?.trim() || undefined;
    if (trimmedOverride === 'main') {
      this.watchingExplicitMain = true;
    }
    const isExplicitForeignOverride = Boolean(
      trimmedOverride && trimmedOverride !== this.refName && trimmedOverride !== 'main',
    );
    // M35 (`P1-07`): Capture the override subscription generation at compilation admission and
    // reference-count the in-flight compilation so EVERY async boundary (`refreshManifest`,
    // `refreshManifestForRef`, catch fallback, `fetchCompiled`, mismatch retry) fails closed on
    // retirement and NEVER resurrects an unsubscribed override ref!
    const compileSubGen =
      isExplicitForeignOverride && trimmedOverride
        ? this.recordSubscribedOverrideRef(trimmedOverride)
        : 0;
    const isOverrideRetired = (): boolean =>
      Boolean(
        isExplicitForeignOverride &&
          trimmedOverride &&
          (compileSubGen === 0 ||
            this.currentOverrideSubGen(trimmedOverride) !== compileSubGen ||
            !this.subscribedOverrideRefs.has(trimmedOverride)),
      );
    const retiredCompileResult = (): CompiledPcModule => ({
      ok: false,
      pcPath: pcRel,
      refName: trimmedOverride ?? '',
      treeSha256: '',
      error: `Override subscription for ${trimmedOverride} retired during compile`,
    });
    if (isExplicitForeignOverride && trimmedOverride) {
      this.overrideRefInFlight.set(
        trimmedOverride,
        (this.overrideRefInFlight.get(trimmedOverride) ?? 0) + 1,
      );
    }
    try {
    if (!this.manifest) {
      await this.refreshManifest();
      if (isOverrideRetired()) {
        return retiredCompileResult();
      }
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
      let body: CompiledPcModule | null = null;
      try {
        body = (await res.json()) as CompiledPcModule;
      } catch {
        body = null;
      }
      if (!res.ok) {
        return {
          ok: false,
          pcPath: pcRel,
          refName: typeof body?.refName === 'string' ? body.refName : '',
          treeSha256: typeof body?.treeSha256 === 'string' ? body.treeSha256 : '',
          error: body?.error ?? `Compile failed (HTTP ${res.status})`,
        };
      }
      if (!body) {
        return {
          ok: false,
          pcPath: pcRel,
          refName: '',
          treeSha256: '',
          error: 'Daemon returned empty compile response',
        };
      }
      return body;
    };
    const hasRevisionIdentity = (m: CompiledPcModule): boolean =>
      typeof m.refName === 'string' &&
      m.refName.trim().length > 0 &&
      typeof m.treeSha256 === 'string' &&
      m.treeSha256.trim().length > 0;
    const storeCache = (compiled: CompiledPcModule, key: string) => {
      if (this.compileCache.size > 256) {
        const firstKey = this.compileCache.keys().next().value;
        if (firstKey !== undefined) this.compileCache.delete(firstKey);
      }
      this.compileCache.set(key, compiled);
    };

    if (isExplicitForeignOverride && trimmedOverride) {
      if (!this.overrideRefManifests.has(trimmedOverride)) {
        const fallbackSeq = this.overrideRefReqSeq.get(trimmedOverride) ?? 0;
        try {
          const initialRefresh = await this.refreshManifestForRef(trimmedOverride, {
            requireActiveSubscription: true,
          });
          if (initialRefresh.retired || isOverrideRetired()) {
            return retiredCompileResult();
          }
        } catch {
          if (isOverrideRetired()) {
            return retiredCompileResult();
          }
          // Track ref even if initial manifest lookup failed, fenced so we never overwrite a
          // concurrent fresher manifest installed while we awaited!
          const appliedSeq = this.overrideRefAppliedSeq.get(trimmedOverride) ?? 0;
          if (!this.overrideRefManifests.has(trimmedOverride) && appliedSeq <= fallbackSeq) {
            // M30 (`P2-04`): Use centralized eviction that preserves revision fences!
            this.evictOverrideRefIfFull(trimmedOverride);
            this.overrideRefManifests.set(trimmedOverride, {
              treeSha256: '',
              changedPaths: [],
              hasDraft: true,
            });
          }
        }
      }
      if (isOverrideRetired()) {
        return retiredCompileResult();
      }
    }
    const refName = trimmedOverride || this.effectiveRefName();
    const expectedOverrideTree = (): string => {
      if (!trimmedOverride) return '';
      if (trimmedOverride === 'main') return this.manifest?.mainTreeSha256 ?? '';
      if (trimmedOverride === this.refName) return this.effectiveTreeSha();
      return this.overrideRefManifests.get(trimmedOverride)?.treeSha256 ?? '';
    };
    const treeSha = trimmedOverride ? expectedOverrideTree() : this.effectiveTreeSha();
    const cacheKey = `${pcRel}|${refName}|${treeSha || `override:${refName}`}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
    if (!trimmedOverride || treeSha) {
      const hit = this.compileCache.get(cacheKey);
      if (hit) return hit;
    }

    const compiled = await fetchCompiled(refName);
    if (isOverrideRetired()) {
      return retiredCompileResult();
    }
    if (!compiled.ok) {
      return compiled;
    }
    // P2-4: Never accept an `ok: true` compile result missing revision identity (`refName` / `treeSha256`)!
    if (!hasRevisionIdentity(compiled)) {
      return {
        ok: false,
        pcPath: pcRel,
        refName: compiled.refName,
        treeSha256: compiled.treeSha256,
        error: 'Daemon returned compile result without revision identity (missing refName or treeSha256)',
      };
    }

    // P1.8 + P1.11 + P1-15 + M27 (`P1-16`): Verify the daemon's returned `(refName, treeSha256)`
    // matches BOTH the pre-fetch target AND the CURRENT live revision for BOTH default AND
    // explicit `?take=` override refs! If drifted, refresh that ref's manifest and retry ONCE.
    const returnedKey = `${pcRel}|${compiled.refName}|${compiled.treeSha256}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
    const preFetchRefMatches = compiled.refName === refName;
    const preFetchTreeMatches = !treeSha || compiled.treeSha256 === treeSha;
    const liveRefNow = trimmedOverride ? refName : this.effectiveRefName();
    const liveTreeNow = trimmedOverride ? expectedOverrideTree() : this.effectiveTreeSha();
    const liveMatches =
      compiled.refName === liveRefNow && (!liveTreeNow || compiled.treeSha256 === liveTreeNow);
    storeCache(compiled, preFetchRefMatches && preFetchTreeMatches ? cacheKey : returnedKey);
    if (preFetchRefMatches && preFetchTreeMatches && liveMatches) {
      return compiled;
    }
    if (trimmedOverride) {
      if (!preFetchRefMatches) {
        return {
          ok: false,
          pcPath: pcRel,
          refName: compiled.refName,
          treeSha256: compiled.treeSha256,
          error: `Requested ref ${refName} unavailable (daemon fell back to ${compiled.refName})`,
        };
      }
      if (isExplicitForeignOverride) {
        const refreshed = await this.refreshManifestForRef(trimmedOverride, {
          requireActiveSubscription: true,
        }).catch(() => null);
        if (refreshed?.retired || isOverrideRetired()) {
          return retiredCompileResult();
        }
      } else {
        await this.refreshManifest().catch(() => {});
      }
      const freshTree = expectedOverrideTree();
      if (compiled.refName === refName && (!freshTree || compiled.treeSha256 === freshTree)) {
        return compiled;
      }
      const retry = await fetchCompiled(refName);
      if (isOverrideRetired()) {
        return retiredCompileResult();
      }
      if (!retry.ok) {
        return retry;
      }
      if (!hasRevisionIdentity(retry)) {
        return {
          ok: false,
          pcPath: pcRel,
          refName: retry.refName,
          treeSha256: retry.treeSha256,
          error: 'Daemon returned retry compile result without revision identity',
        };
      }
      const retryKey = `${pcRel}|${retry.refName}|${retry.treeSha256}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
      storeCache(retry, retryKey);
      const postRetryTree = expectedOverrideTree();
      if (
        retry.refName === refName &&
        (!freshTree || retry.treeSha256 === freshTree) &&
        (!postRetryTree || retry.treeSha256 === postRetryTree)
      ) {
        return retry;
      }
      return {
        ok: false,
        pcPath: pcRel,
        refName: retry.refName,
        treeSha256: retry.treeSha256,
        error: `Revision changed during override compile (expected ${refName}@${postRetryTree || freshTree}, got ${retry.refName}@${retry.treeSha256})`,
      };
    }
    await this.refreshManifest().catch(() => {});
    const freshRef = this.effectiveRefName();
    const freshTree = this.effectiveTreeSha();
    if (compiled.refName === freshRef && (!freshTree || compiled.treeSha256 === freshTree)) {
      return compiled;
    }
    const retry = await fetchCompiled(freshRef);
    if (!retry.ok) {
      return retry;
    }
    if (!hasRevisionIdentity(retry)) {
      return {
        ok: false,
        pcPath: pcRel,
        refName: retry.refName,
        treeSha256: retry.treeSha256,
        error: 'Daemon returned retry compile result without revision identity',
      };
    }
    const retryKey = `${pcRel}|${retry.refName}|${retry.treeSha256}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}`;
    storeCache(retry, retryKey);
    const postRetryLiveRef = this.effectiveRefName();
    const postRetryLiveTree = this.effectiveTreeSha();
    if (
      retry.refName === freshRef &&
      (!freshTree || retry.treeSha256 === freshTree) &&
      retry.refName === postRetryLiveRef &&
      (!postRetryLiveTree || retry.treeSha256 === postRetryLiveTree)
    ) {
      return retry;
    }
    return {
      ok: false,
      pcPath: pcRel,
      refName: retry.refName,
      treeSha256: retry.treeSha256,
      error: `Revision changed during compile (expected ${postRetryLiveRef}@${postRetryLiveTree}, got ${retry.refName}@${retry.treeSha256})`,
    };
    } finally {
      if (isExplicitForeignOverride && trimmedOverride) {
        const remaining = Math.max(0, (this.overrideRefInFlight.get(trimmedOverride) ?? 1) - 1);
        if (remaining === 0) {
          this.overrideRefInFlight.delete(trimmedOverride);
          this.releaseIdleRetiredRefBookkeeping(trimmedOverride);
        } else {
          this.overrideRefInFlight.set(trimmedOverride, remaining);
        }
      }
    }
  }

  /**
   * Read a virtual host file from the active overlay with explicit deletion + revision-identity
   * verification (`P2-7`, `P1-14`):
   * - `{ kind: 'present', text }` when the overlay serves file text matching live `(ref, treeSha)`,
   * - `{ kind: 'removed' }` when the active Draft Take explicitly deleted the host file,
   * - `{ kind: 'unhandled' }` when the file is genuinely absent (HTTP 404 and not a staged delete),
   * - `{ kind: 'error', error }` on HTTP 5xx, network failure, missing revision headers, or
   *   unresolvable revision drift (so bundlers fail closed instead of falling back to disk!).
   */
  async readOverlaidFile(
    wsPath: string,
  ): Promise<
    | { kind: 'present'; text: string }
    | { kind: 'removed' }
    | { kind: 'unhandled' }
    | { kind: 'error'; error: string }
  > {
    const attemptRead = async (): Promise<
      | { kind: 'present'; text: string; respRef: string; respTree: string }
      | { kind: 'removed' }
      | { kind: 'unhandled' }
      | { kind: 'error'; error: string }
    > => {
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
      let res: Response;
      try {
        res = await fetch(url, { headers: this.headers() });
      } catch (err) {
        return {
          kind: 'error',
          error: `Network error reading overlaid file "${wsPath}": ${err instanceof Error ? err.message : String(err)}`,
        };
      }
      if (res.ok) {
        const text = await res.text();
        const respRef = res.headers.get('x-dotwork-ref')?.trim() ?? '';
        const respTree = res.headers.get('x-dotwork-tree-sha256')?.trim() ?? '';
        return { kind: 'present', text, respRef, respTree };
      }
      if (res.status === 404) {
        if (this.mode === 'draft') {
          const entry = this.manifest?.changedPaths?.find((c) => c.path === wsPath);
          if (entry?.changeKind === 'removed') {
            return { kind: 'removed' };
          }
          // M27 (`P1-18`): If the manifest claims this file is PRESENT (`added`/`modified`) in the
          // active Draft Take, NEVER silently downgrade HTTP 404 into `{ kind: 'unhandled' }`
          // (which would fall back to stale disk bytes)! Refresh manifest to check if it became a
          // staged removal or unoverlaid, and fail closed if the manifest still claims it present.
          if (entry) {
            try {
              await this.refreshManifest();
            } catch (err) {
              return {
                kind: 'error',
                error: `HTTP 404 for claimed overlay "${wsPath}" and manifest refresh failed: ${err instanceof Error ? err.message : String(err)}`,
              };
            }
            const refreshedEntry = this.manifest?.changedPaths?.find((c) => c.path === wsPath);
            if (refreshedEntry?.changeKind === 'removed') {
              return { kind: 'removed' };
            }
            if (refreshedEntry && this.manifest?.hasDraft) {
              return {
                kind: 'error',
                error: `Daemon returned HTTP 404 for overlaid file "${wsPath}" still claimed as "${refreshedEntry.changeKind}" in ref "${this.effectiveRefName()}".`,
              };
            }
          }
        }
        return { kind: 'unhandled' };
      }
      return {
        kind: 'error',
        error: `Daemon failed reading overlaid file "${wsPath}" (HTTP ${res.status})`,
      };
    };

    const matchesLiveRevision = (respRef: string, respTree: string): boolean => {
      if (!respRef || !respTree) return false;
      const liveRef = this.effectiveRefName();
      const liveTree = this.effectiveTreeSha();
      return respRef === liveRef && (!liveTree || respTree === liveTree);
    };

    const first = await attemptRead();
    if (first.kind !== 'present') {
      return first;
    }
    if (!first.respRef || !first.respTree) {
      return {
        kind: 'error',
        error: `Daemon returned overlaid file "${wsPath}" without revision headers (x-dotwork-ref / x-dotwork-tree-sha256)`,
      };
    }
    if (matchesLiveRevision(first.respRef, first.respTree)) {
      return { kind: 'present', text: first.text };
    }

    // Revision drifted while in flight: refresh manifest once and retry cleanly.
    try {
      await this.refreshManifest();
    } catch (err) {
      return {
        kind: 'error',
        error: `Failed to refresh manifest after overlay drift for "${wsPath}": ${err instanceof Error ? err.message : String(err)}`,
      };
    }
    const retry = await attemptRead();
    if (retry.kind !== 'present') {
      return retry;
    }
    if (matchesLiveRevision(retry.respRef, retry.respTree)) {
      return { kind: 'present', text: retry.text };
    }
    return {
      kind: 'error',
      error: `Revision changed while reading overlaid file "${wsPath}" (expected ${this.effectiveRefName()}@${this.effectiveTreeSha()}, got ${retry.respRef}@${retry.respTree})`,
    };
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
      const reconcileAfterGap = async (forceNotifyOnPaths: boolean) => {
        const prevTree = this.effectiveTreeSha();
        const prevMainTree = this.manifest?.mainTreeSha256 ?? '';
        const prevPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
        const prevMainPcPaths = this.toWorkspacePcPaths(this.manifest?.pcFiles);
        const prevPathSig = [...prevPaths].sort().join('\0');
        const prevMainPcSig = [...prevMainPcPaths].sort().join('\0');
        await this.refreshManifest().catch(() => {});
        const nextTree = this.effectiveTreeSha();
        const nextMainTree = this.manifest?.mainTreeSha256 ?? '';
        const nextPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
        const nextMainPcPaths = this.toWorkspacePcPaths(this.manifest?.pcFiles);
        const nextPathSig = [...nextPaths].sort().join('\0');
        const nextMainPcSig = [...nextMainPcPaths].sort().join('\0');
        const changed =
          nextTree !== prevTree ||
          nextPathSig !== prevPathSig ||
          nextMainPcSig !== prevMainPcSig;
        const mainChanged = nextMainTree !== prevMainTree || nextMainPcSig !== prevMainPcSig;
        if (changed || mainChanged || forceNotifyOnPaths) {
          this.compileCache.clear();
        }
        // M30 (`P2-06`, `P2-07`): Union BOTH previous and current main PC inventories so
        // externally deleted main `.pc` files during an SSE gap ARE invalidated on reconnect!
        const allPaths = Array.from(
          new Set(
            [...prevPaths, ...nextPaths, ...prevMainPcPaths, ...nextMainPcPaths].filter(Boolean),
          ),
        );
        if (changed || (forceNotifyOnPaths && allPaths.length > 0)) {
          this.notify({
            kind: 'draft_updated',
            treeSha256: nextTree,
            mode: this.mode,
            changedPaths: allPaths,
            refName: this.refName,
            sessionId: this.daemon.sessionId,
          });
        }
        // M28 (`P1-10`): Invalidate explicit `?take=main` modules whenever `main` advances
        // (or on forced gap resync), independent of whether the default overlay is on a Take!
        if (
          this.watchingExplicitMain &&
          (mainChanged || (forceNotifyOnPaths && allPaths.length > 0))
        ) {
          this.notify({
            kind: 'draft_updated',
            treeSha256: nextMainTree,
            mode: 'disk',
            changedPaths: allPaths,
            refName: 'main',
            sessionId: this.daemon.sessionId,
          });
        }
        // M27/M30/M31 (`P1-17`, `P2-06`, `P1-09`): Reconcile EVERY live `?take=B` override
        // subscription on reconnect and `resync_required` (even if its manifest was evicted from
        // the bounded 32-entry cache!), unioning previous + current PC inventories!
        const activeOverrideRefs = new Set<string>([
          ...this.subscribedOverrideRefs,
          ...this.overrideRefManifests.keys(),
        ]);
        for (const oRef of activeOverrideRefs) {
          if (!this.subscribedOverrideRefs.has(oRef) && !this.overrideRefManifests.has(oRef)) {
            continue;
          }
          const gapSubGen = this.currentOverrideSubGen(oRef);
          const prevOverride = this.overrideRefManifests.get(oRef);
          const prevOverrideTree =
            prevOverride?.treeSha256 ?? this.subscribedOverrideLastTree.get(oRef) ?? '';
          const prevOverridePaths = prevOverride?.changedPaths ?? [];
          const prevOverridePcPaths =
            prevOverride?.manifest?.pcFiles !== undefined
              ? this.toWorkspacePcPaths(prevOverride.manifest.pcFiles)
              : (this.subscribedOverrideKnownPaths.get(oRef) ?? []);
          const prevOverrideSig = [...prevOverridePaths].sort().join('\0');
          const prevOverridePcSig = [...prevOverridePcPaths].sort().join('\0');
          try {
            const refreshed = await this.refreshManifestForRef(oRef, {
              requireActiveSubscription: true,
            });
            // M34 (`P1-06`): Never resurrect or emit notifications for a ref unmounted while
            // gap recovery was iterating or awaiting!
            if (
              refreshed.retired ||
              this.currentOverrideSubGen(oRef) !== gapSubGen ||
              !this.subscribedOverrideRefs.has(oRef)
            ) {
              continue;
            }
            // M33 (`P1-08`): Even when a concurrent direct manifest refresh superseded our gap
            // fetch (`refreshed.superseded === true`), `refreshed` ALREADY holds the accepted
            // newer snapshot — NEVER `continue` and drop the pre-refresh deleted-path union!
            const nextOverridePcPaths = this.toWorkspacePcPaths(refreshed.manifest.pcFiles);
            const nextOverrideSig = [...refreshed.changedPaths].sort().join('\0');
            const nextOverridePcSig = [...nextOverridePcPaths].sort().join('\0');
            const overrideChanged =
              refreshed.treeSha256 !== prevOverrideTree ||
              nextOverrideSig !== prevOverrideSig ||
              nextOverridePcSig !== prevOverridePcSig;
            const mergedOverridePaths = Array.from(
              new Set(
                [
                  ...prevOverridePaths,
                  ...refreshed.changedPaths,
                  ...prevOverridePcPaths,
                  ...nextOverridePcPaths,
                ].filter(Boolean),
              ),
            );
            if (overrideChanged || forceNotifyOnPaths) {
              this.compileCache.clear();
            }
            if (overrideChanged || (forceNotifyOnPaths && mergedOverridePaths.length > 0)) {
              this.notify({
                kind: 'draft_updated',
                treeSha256: refreshed.treeSha256,
                mode: 'draft',
                changedPaths: mergedOverridePaths,
                refName: oRef,
                sessionId: this.daemon.sessionId,
              });
            }
          } catch {
            // Keep tracking override ref for next reconnect
          }
        }
      };

      while (!ctrl.signal.aborted) {
        try {
          const res = await fetch(url, { headers, signal: ctrl.signal });
          if (!res.ok || !res.body) {
            throw new Error(`SSE status ${res.status}`);
          }
          backoffMs = 250;
          // P1-16: Always reconcile on FIRST connect as well as reconnects so any edit between
          // initial `refreshManifest()` and SSE subscription is never missed!
          await reconcileAfterGap(hasConnectedOnce);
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
                  await reconcileAfterGap(true);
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
                const pcFilesSet = new Set(this.manifest?.pcFiles ?? []);
                const normalizedPaths = Array.from(
                  new Set(
                    rawPaths.map((p) => {
                      const clean = p.replace(/^\/+/, '');
                      if (pcFilesSet.has(clean)) {
                        return `pc/${clean}`;
                      }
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
                const effectivePaths =
                  normalizedPaths.length > 0
                    ? normalizedPaths
                    : this.toWorkspacePcPaths(this.manifest?.pcFiles);
                this.notify({
                  kind: 'draft_updated',
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.mode,
                  changedPaths: effectivePaths,
                  refName: this.refName,
                  sessionId: this.daemon.sessionId,
                });
                // M28 (`P1-10`): Disk/main edits also invalidate explicit `?take=main` modules!
                if (this.watchingExplicitMain && this.refName !== 'main') {
                  this.notify({
                    kind: 'draft_updated',
                    treeSha256: this.manifest?.mainTreeSha256 ?? '',
                    mode: 'disk',
                    changedPaths: effectivePaths,
                    refName: 'main',
                    sessionId: this.daemon.sessionId,
                  });
                }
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
                if (!evRef) {
                  continue;
                }
                const payloadPaths = Array.isArray(payload.changedPaths)
                  ? payload.changedPaths.map((x) =>
                      typeof x === 'string'
                        ? x
                        : typeof x === 'object' && x !== null && 'path' in x
                          ? String((x as { path: unknown }).path)
                          : '',
                    )
                  : [];
                // M26 (`P1-15`): If an explicit `?take=B` module override is being watched on
                // another Take ref, notify bundler listeners scoped strictly to `evRef` WITHOUT
                // clearing default `this.manifest` or altering default `this.mode`!
                if (evRef !== this.refName) {
                  if (evType === 'live_draft_saved' && this.watchingExplicitMain) {
                    this.compileCache.clear();
                    await this.refreshManifest().catch(() => {});
                    const mainPaths = Array.from(
                      new Set(
                        [
                          ...payloadPaths,
                          ...this.toWorkspacePcPaths(this.manifest?.pcFiles),
                        ].filter(Boolean),
                      ),
                    );
                    this.notify({
                      kind: 'draft_saved',
                      treeSha256: this.manifest?.mainTreeSha256 ?? '',
                      mode: 'disk',
                      changedPaths: mainPaths,
                      refName: 'main',
                      sessionId: this.daemon.sessionId,
                    });
                  }
                  if (
                    !this.subscribedOverrideRefs.has(evRef) &&
                    !this.overrideRefManifests.has(evRef)
                  ) {
                    continue;
                  }
                  const prevOverrideEntry = this.overrideRefManifests.get(evRef);
                  const prevOverridePaths = prevOverrideEntry?.changedPaths ?? [];
                  const prevOverridePcPaths =
                    prevOverrideEntry?.manifest?.pcFiles !== undefined
                      ? this.toWorkspacePcPaths(prevOverrideEntry.manifest.pcFiles)
                      : (this.subscribedOverrideKnownPaths.get(evRef) ?? []);
                  this.compileCache.clear();
                  let overrideTree =
                    typeof payload.treeSha256 === 'string' ? payload.treeSha256 : '';
                  let refreshedOverridePaths: string[] = [];
                  let refreshedOverridePcPaths: string[] = [];
                  const sseFallbackSeq = this.overrideRefReqSeq.get(evRef) ?? 0;
                  const sseSubGen = this.currentOverrideSubGen(evRef);
                  try {
                    const refreshed = await this.refreshManifestForRef(evRef, {
                      requireActiveSubscription: true,
                    });
                    if (refreshed.retired || this.currentOverrideSubGen(evRef) !== sseSubGen) {
                      continue;
                    }
                    // M32 (`P2-07`): Even when a concurrent direct manifest refresh superseded our
                    // fetch (`refreshed.superseded === true`), `refreshed` ALREADY carries the
                    // newer accepted snapshot — NEVER suppress the HMR invalidation notification!
                    if (refreshed.treeSha256) overrideTree = refreshed.treeSha256;
                    refreshedOverridePaths = refreshed.changedPaths;
                    refreshedOverridePcPaths = this.toWorkspacePcPaths(refreshed.manifest.pcFiles);
                  } catch {
                    if (this.currentOverrideSubGen(evRef) !== sseSubGen) {
                      continue;
                    }
                    // M28/M31 (`P1-09`): Fence error fallback against concurrent fresher manifest
                    // responses AND keep the bounded cache size at <= 32!
                    const appliedSeq = this.overrideRefAppliedSeq.get(evRef) ?? 0;
                    if (overrideTree && appliedSeq <= sseFallbackSeq) {
                      this.evictOverrideRefIfFull(evRef);
                      this.overrideRefManifests.set(evRef, {
                        treeSha256: overrideTree,
                        changedPaths: payloadPaths,
                        hasDraft: evType !== 'live_draft_discarded',
                      });
                    } else if (appliedSeq > sseFallbackSeq) {
                      // A newer direct refresh already populated the cache; notify using that newer
                      // accepted state so listeners still receive invalidation (`P2-07`).
                      const newer =
                        this.overrideRefManifests.get(evRef) ??
                        this.overrideRefLastAccepted.get(evRef);
                      if (newer?.treeSha256) overrideTree = newer.treeSha256;
                      if (newer?.changedPaths) refreshedOverridePaths = newer.changedPaths;
                      if (newer?.manifest?.pcFiles) {
                        refreshedOverridePcPaths = this.toWorkspacePcPaths(newer.manifest.pcFiles);
                      }
                    }
                  }
                  const fallbackPcPaths =
                    refreshedOverridePcPaths.length > 0
                      ? refreshedOverridePcPaths
                      : prevOverridePcPaths.length > 0
                        ? prevOverridePcPaths
                        : this.toWorkspacePcPaths(this.manifest?.pcFiles);
                  const overridePaths = Array.from(
                    new Set(
                      [
                        ...prevOverridePaths,
                        ...payloadPaths,
                        ...refreshedOverridePaths,
                        ...prevOverridePcPaths,
                        ...fallbackPcPaths,
                      ].filter(Boolean),
                    ),
                  );
                  this.notify({
                    kind:
                      evType === 'live_draft_saved'
                        ? 'draft_saved'
                        : evType === 'live_draft_discarded'
                          ? 'draft_discarded'
                          : 'draft_updated',
                    treeSha256: overrideTree,
                    mode: 'draft',
                    changedPaths: overridePaths,
                    refName: evRef,
                    sessionId: this.daemon.sessionId,
                  });
                  if (evType === 'live_draft_discarded') {
                    this.unsubscribeOverrideRef(evRef);
                  }
                  continue;
                }
                const prevPaths = (this.manifest?.changedPaths ?? []).map((c) => c.path);
                this.compileCache.clear();
                await this.refreshManifest().catch(() => {});
                // Preserve explicit user compare mode (`this.mode`) until the user changes it!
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
                if (
                  evType === 'live_draft_saved' &&
                  this.watchingExplicitMain &&
                  this.refName !== 'main'
                ) {
                  this.notify({
                    kind: 'draft_saved',
                    treeSha256: this.manifest?.mainTreeSha256 ?? '',
                    mode: 'disk',
                    changedPaths: mergedPaths,
                    refName: 'main',
                    sessionId: this.daemon.sessionId,
                  });
                }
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
