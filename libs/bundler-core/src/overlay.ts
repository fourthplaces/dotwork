import fs from 'node:fs';
import path from 'node:path';
import type { DaemonHandle } from './daemon.ts';
import {
  createDraftOverlayContext,
  type DraftOverlayContextHandle,
  type OverlayStateView,
} from './machines/contexts/draftOverlay.gen.ts';
import { draftOverlayPure } from './machines/contexts/draftOverlay.pure.ts';
import { parseSseBuffer } from './sseTransport.ts';
import type {
  CompiledPcModule,
  LiveDraftChangedPath,
  LiveDraftManifest,
  OverlayUpdateEvent,
  OverlayViewMode,
} from './overlayTypes.ts';

export type {
  CompiledPcModule,
  LiveDraftChangedPath,
  LiveDraftManifest,
  OverlayStateView,
  OverlayUpdateEvent,
  OverlayViewMode,
};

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
      dirs.push(realpathSafe(abs));
    }
  }
  return dirs;
}

/**
 * Virtual-filesystem Draft Take overlay controller shared by Vite, Webpack, and Next.js plugins.
 *
 * All overlay mode, manifest sequencing, override-ref generation fencing, bounded 32-entry LRU
 * cache, and in-flight reference counting live inside the Tinkertank `draftOverlay` machine
 * (`libs/bundler-core/machines/draftOverlay.machine`) with runtime property enforcement!
 */
export class DraftOverlayController {
  readonly daemon: DaemonHandle;
  readonly pcDir: string;
  readonly pcDirs: string[];
  readonly refName: string;
  readonly tokenPrefix?: string;

  private readonly projectRootCanon: string;
  private readonly stateMachine: DraftOverlayContextHandle;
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
    this.stateMachine = createDraftOverlayContext({
      pure: draftOverlayPure,
      enforceProperties: true,
    });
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

  /** Read-only snapshot of the Tinkertank `draftOverlay` state machine view. */
  getStateSnapshot(): OverlayStateView {
    return this.stateMachine.views.state();
  }

  private static hasOwn<T>(rec: Readonly<Record<string, T>>, key: string): boolean {
    return Object.prototype.hasOwnProperty.call(rec, key);
  }

  private static own<T>(rec: Readonly<Record<string, T>>, key: string): T | undefined {
    return Object.prototype.hasOwnProperty.call(rec, key) ? rec[key] : undefined;
  }

  /**
   * Scoped `(authorityInstanceId, sessionIncarnation, resolvedRef)` manifest version fence (Gate B13).
   * Rejects stale delayed responses when `incoming.manifestVersion < current.manifestVersion` (or equal
   * with `incoming.projectionGen < current.projectionGen`) within the same authority & incarnation.
   */
  private shouldAcceptVersionedManifest(
    current: LiveDraftManifest | null | undefined,
    incoming: LiveDraftManifest,
  ): boolean {
    if (!current) return true;
    if (
      typeof incoming.authorityInstanceId !== 'string' ||
      typeof current.authorityInstanceId !== 'string' ||
      typeof incoming.manifestVersion !== 'number' ||
      typeof current.manifestVersion !== 'number'
    ) {
      return true;
    }
    if (
      incoming.authorityInstanceId !== current.authorityInstanceId ||
      String(incoming.sessionIncarnation ?? '') !== String(current.sessionIncarnation ?? '')
    ) {
      // Authority restart or session reopen starts a fresh epoch; always accept and clear cache.
      this.compileCache.clear();
      return true;
    }
    if (incoming.manifestVersion > current.manifestVersion) return true;
    if (incoming.manifestVersion < current.manifestVersion) return false;
    const inProj = typeof incoming.projectionGen === 'number' ? incoming.projectionGen : 0;
    const curProj = typeof current.projectionGen === 'number' ? current.projectionGen : 0;
    return inProj >= curProj;
  }

  private currentOverrideSubGen(refName: string): number {
    return DraftOverlayController.own(this.stateMachine.views.state().overrideSubs, refName)?.gen ?? 0;
  }

  private isSubscribedOverride(refName: string): boolean {
    return Object.prototype.hasOwnProperty.call(this.stateMachine.views.state().overrideSubs, refName);
  }

  private recordSubscribedOverrideRef(
    refName: string,
    knownPaths: string[] = [],
    treeSha256 = '',
  ): number {
    if (!refName || refName === 'main' || refName === this.refName) return 0;
    this.stateMachine.in.subscribeOverride({ refName, knownPaths, treeSha256 });
    return this.currentOverrideSubGen(refName);
  }

  /** Explicitly retire an unmounted or discarded override-ref subscription. */
  unsubscribeOverrideRef(refName: string): void {
    if (!refName) return;
    this.stateMachine.in.unsubscribeOverride({ refName });
  }

  /** Explicitly clear all mounted override-ref subscriptions (e.g., on host teardown). */
  clearOverrideRefSubscriptions(): void {
    this.stateMachine.in.clearOverrideSubscriptions();
  }

  private toWorkspacePcPaths(pcFiles?: ReadonlyArray<string>): string[] {
    return (pcFiles ?? []).map((p) => `pc/${p}`);
  }

  getMode(): OverlayViewMode {
    return this.stateMachine.views.state().mode;
  }

  getManifest(): LiveDraftManifest | null {
    return this.stateMachine.views.state().manifest as LiveDraftManifest | null;
  }

  effectiveRefName(): string {
    const st = this.stateMachine.views.state();
    if (st.mode === 'disk') return 'main';
    return st.manifest?.hasDraft ? this.refName : 'main';
  }

  effectiveTreeSha(): string {
    const st = this.stateMachine.views.state();
    if (st.mode === 'disk' || !st.manifest?.hasDraft) {
      return st.manifest?.mainTreeSha256 ?? 'main';
    }
    return st.manifest.draftTreeSha256 ?? st.manifest.mainTreeSha256 ?? 'draft';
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
    this.stateMachine.in.beginMainFetch();
    const seq = this.stateMachine.views.state().manifestReqSeq;
    const url = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/manifest?ref=${encodeURIComponent(this.refName)}`;
    const res = await fetch(url, { headers: this.headers() });
    if (!res.ok) {
      throw new Error(`Failed to fetch draft manifest (${res.status})`);
    }
    const next = (await res.json()) as LiveDraftManifest;
    if (!this.shouldAcceptVersionedManifest(this.getManifest(), next)) {
      return (this.getManifest() ?? next) as LiveDraftManifest;
    }
    this.stateMachine.in.commitMainManifest({ seq, manifest: next });
    return (this.getManifest() ?? next) as LiveDraftManifest;
  }

  /**
   * Fetch and track revision state for an explicit `?take=B` override ref WITHOUT mutating
   * the default overlay manifest or compare mode.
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
    if (opts?.requireActiveSubscription && !this.isSubscribedOverride(cleanRef)) {
      return {
        manifest: (this.getManifest() ?? {
          sessionId: this.daemon.sessionId,
          refName: cleanRef,
          hasDraft: false,
          unsavedBeats: 0,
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

    // Gate G18: Strict non-throwing capacity refusal with ZERO fetch when 512 refs are in-flight!
    if (startSubGen === 0 && cleanRef !== 'main' && cleanRef !== this.refName) {
      return {
        manifest: (this.getManifest() ?? {
          sessionId: this.daemon.sessionId,
          refName: cleanRef,
          hasDraft: false,
          unsavedBeats: 0,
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

    this.stateMachine.in.beginOverrideOp({ refName: cleanRef, bumpReqSeq: true });
    const seq = DraftOverlayController.own(this.stateMachine.views.state().overrideReqSeq, cleanRef) ?? 0;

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

      if (
        startSubGen === 0 ||
        this.currentOverrideSubGen(cleanRef) !== startSubGen ||
        !this.isSubscribedOverride(cleanRef)
      ) {
        return {
          manifest: next,
          treeSha256,
          changedPaths,
          superseded: true,
          retired: true,
        };
      }

      const stBeforeCommit = this.stateMachine.views.state();
      const prevCachedManifest = DraftOverlayController.own(stBeforeCommit.overrideCache, cleanRef)?.manifest;
      if (!this.shouldAcceptVersionedManifest(prevCachedManifest, next)) {
        const current = DraftOverlayController.own(stBeforeCommit.overrideCache, cleanRef);
        const lastAccepted = DraftOverlayController.own(stBeforeCommit.overrideLastAccepted, cleanRef);
        return {
          manifest: (current?.manifest ?? lastAccepted?.manifest ?? next) as LiveDraftManifest,
          treeSha256: current?.treeSha256 ?? lastAccepted?.treeSha256 ?? treeSha256,
          changedPaths: [...(current?.changedPaths ?? lastAccepted?.changedPaths ?? changedPaths)],
          superseded: true,
        };
      }
      const appliedBefore =
        DraftOverlayController.own(stBeforeCommit.overrideAppliedSeq, cleanRef) ?? 0;
      const knownPaths = Array.from(
        new Set([...changedPaths, ...this.toWorkspacePcPaths(next.pcFiles)].filter(Boolean)),
      );
      this.stateMachine.in.commitOverrideManifest({
        refName: cleanRef,
        startGen: startSubGen,
        seq,
        manifest: next,
        treeSha256,
        changedPaths,
        knownPaths,
        hasDraft: cleanRef === 'main' ? false : Boolean(next.hasDraft),
      });

      if (seq >= appliedBefore) {
        return {
          manifest: next,
          treeSha256,
          changedPaths,
          superseded: false,
        };
      }
      const st = this.stateMachine.views.state();
      const current = DraftOverlayController.own(st.overrideCache, cleanRef);
      const lastAccepted = DraftOverlayController.own(st.overrideLastAccepted, cleanRef);
      return {
        manifest: (current?.manifest ?? lastAccepted?.manifest ?? next) as LiveDraftManifest,
        treeSha256: current?.treeSha256 ?? lastAccepted?.treeSha256 ?? treeSha256,
        changedPaths: [...(current?.changedPaths ?? lastAccepted?.changedPaths ?? changedPaths)],
        superseded: true,
      };
    } finally {
      this.stateMachine.in.endOverrideOp({ refName: cleanRef });
    }
  }

  clearCache(): void {
    this.compileCache.clear();
  }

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
    this.stateMachine.in.setMode({ mode });
    this.compileCache.clear();
    if (!this.getManifest()) {
      await this.refreshManifest();
    }
    const manifest = this.getManifest();
    const changedPaths = (manifest?.changedPaths ?? []).map((c) => c.path);
    const ev: OverlayUpdateEvent = {
      kind: 'compare_toggled',
      treeSha256: this.effectiveTreeSha(),
      mode: this.getMode(),
      changedPaths,
      refName: this.refName,
      sessionId: this.daemon.sessionId,
    };
    this.notify(ev);
    return ev;
  }

  resolvePcTarget(
    absFilePath: string,
  ): { pcRel: string; kind: 'tsx' | 'css' } | null {
    const res = this.resolvePcTargetWithDir(absFilePath);
    return res ? { pcRel: res.pcRel, kind: res.kind } : null;
  }

  private effectivePcDirs(): string[] {
    const manifestDirs = this.getManifest()?.pcDirs;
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
    const manifest = this.getManifest();
    if (manifest?.pcKeyMode === 'project-relative') return true;
    if (manifest?.pcKeyMode === 'dir-relative') return false;
    return this.effectivePcDirs().length > 1;
  }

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

  resolvePcAbsPaths(pcRel: string): string[] {
    if (this.isProjectRelativePcKeyMode()) {
      return [path.join(this.projectRootCanon, pcRel)];
    }
    return this.effectivePcDirs().map((dir) => path.join(dir, pcRel));
  }

  resolveOverlaidHostPath(absFilePath: string): string | null {
    const manifest = this.getManifest();
    if (this.getMode() === 'disk' || !manifest?.hasDraft) return null;
    const clean = realpathSafe(absFilePath.split('?')[0]!);
    const root = this.projectRootCanon;
    for (const item of manifest.changedPaths) {
      if (item.path.startsWith('pc/')) continue;
      if (typeof item.diskPath === 'string' && item.diskPath.trim().length > 0) {
        if (clean === realpathSafe(item.diskPath)) {
          return item.path;
        }
        continue;
      }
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

  async compilePc(
    pcRel: string,
    cssImportPath?: string,
    emitDevProvenance = true,
    refNameOverride?: string,
  ): Promise<CompiledPcModule> {
    const trimmedOverride = refNameOverride?.trim() || undefined;
    const isExplicitMain = trimmedOverride === 'main';
    let explicitMainGen = 0;
    if (isExplicitMain) {
      this.stateMachine.in.markWatchingExplicitMain();
      explicitMainGen = this.stateMachine.views.state().explicitMainGen;
    }
    const isExplicitForeignOverride = Boolean(
      trimmedOverride && trimmedOverride !== this.refName && trimmedOverride !== 'main',
    );
    const compileSubGen =
      isExplicitForeignOverride && trimmedOverride
        ? this.recordSubscribedOverrideRef(trimmedOverride)
        : 0;
    // Gate G18: If all 512 override slots are simultaneously in-flight and this is a 513th foreign
    // ref, fail closed immediately with `{ ok: false, reason: 'capacity_exceeded' }` and ZERO fetch!
    if (isExplicitForeignOverride && trimmedOverride && compileSubGen === 0) {
      return {
        ok: false,
        reason: 'capacity_exceeded',
        pcPath: pcRel,
        refName: trimmedOverride,
        treeSha256: '',
        error: `Override subscription capacity exceeded (512 active) for ${trimmedOverride}`,
      };
    }
    const isOverrideRetired = (): boolean => {
      if (isExplicitMain) {
        const st = this.stateMachine.views.state();
        return !st.watchingExplicitMain || st.explicitMainGen !== explicitMainGen;
      }
      return Boolean(
        isExplicitForeignOverride &&
          trimmedOverride &&
          (compileSubGen === 0 ||
            this.currentOverrideSubGen(trimmedOverride) !== compileSubGen ||
            !this.isSubscribedOverride(trimmedOverride)),
      );
    };
    const retiredCompileResult = (): CompiledPcModule => ({
      ok: false,
      pcPath: pcRel,
      refName: trimmedOverride ?? '',
      treeSha256: '',
      error: `Override subscription for ${trimmedOverride} retired during compile`,
    });

    if (isExplicitForeignOverride && trimmedOverride) {
      this.stateMachine.in.beginOverrideOp({ refName: trimmedOverride, bumpReqSeq: false });
    }
    try {
      if (!this.getManifest()) {
        await this.refreshManifest();
        if (isOverrideRetired()) {
          return retiredCompileResult();
        }
      }
      const baseCompileUrl = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/compile-pc`;
      const url = isExplicitForeignOverride ? `${baseCompileUrl}?strictRef=1` : baseCompileUrl;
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
            reason: res.status === 404 ? 'ref_not_found' : undefined,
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
        // C6 (`P2-02`): Strict 256-entry cap (evict before inserting when at capacity).
        if (!this.compileCache.has(key) && this.compileCache.size >= 256) {
          const firstKey = this.compileCache.keys().next().value;
          if (firstKey !== undefined) this.compileCache.delete(firstKey);
        }
        this.compileCache.set(key, compiled);
      };

      if (isExplicitForeignOverride && trimmedOverride) {
        const st = this.stateMachine.views.state();
        if (!DraftOverlayController.hasOwn(st.overrideCache, trimmedOverride)) {
          const fallbackSeq = DraftOverlayController.own(st.overrideReqSeq, trimmedOverride) ?? 0;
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
            this.stateMachine.in.fallbackCacheOverride({
              refName: trimmedOverride,
              startGen: compileSubGen,
              fallbackSeq,
              treeSha256: '',
              changedPaths: [],
              hasDraft: true,
            });
          }
        }
        if (isOverrideRetired()) {
          return retiredCompileResult();
        }
      }

      const refName = trimmedOverride || this.effectiveRefName();
      const expectedOverrideTree = (): string => {
        if (!trimmedOverride) return '';
        if (trimmedOverride === 'main') return this.getManifest()?.mainTreeSha256 ?? '';
        // C6 (`P1-13`): An explicit `?take=<defaultRef>` MUST compare against that Take's own tree
        // SHA (never falling back to `effectiveTreeSha()`, which returns `main` in global `disk` mode!).
        if (trimmedOverride === this.refName) {
          const m = this.getManifest();
          return m?.hasDraft && m.draftTreeSha256 ? m.draftTreeSha256 : (m?.mainTreeSha256 ?? '');
        }
        const stNow = this.stateMachine.views.state();
        return (
          DraftOverlayController.own(stNow.overrideCache, trimmedOverride)?.treeSha256 ||
          DraftOverlayController.own(stNow.overrideLastAccepted, trimmedOverride)?.treeSha256 ||
          DraftOverlayController.own(stNow.overrideSubs, trimmedOverride)?.lastTreeSha ||
          ''
        );
      };
      const treeSha = trimmedOverride ? expectedOverrideTree() : this.effectiveTreeSha();
      const makeCompileCacheKey = (
        targetRef: string,
        targetTree: string,
        meta?: {
          authorityInstanceId?: string;
          sessionIncarnation?: number | string;
          projectionGen?: number;
        },
      ): string => {
        const m = this.getManifest();
        const authId = meta?.authorityInstanceId ?? m?.authorityInstanceId ?? '';
        const incId = String(meta?.sessionIncarnation ?? m?.sessionIncarnation ?? '');
        const projGen = String(meta?.projectionGen ?? m?.projectionGen ?? 0);
        // Gate B15: Complete 9-tuple client compile cache key!
        return `${authId}|${incId}|${pcRel}|${targetRef}|${targetTree || `override:${targetRef}`}|${projGen}|${cssImportPath ?? ''}|${emitDevProvenance ? '1' : '0'}|${this.tokenPrefix ?? ''}`;
      };
      const cacheKey = makeCompileCacheKey(refName, treeSha);
      if (!trimmedOverride || treeSha) {
        const hit = this.compileCache.get(cacheKey);
        if (hit) {
          // C6 (`P2-02`): True read-promoting LRU — move cache hit to most-recently-used tail!
          this.compileCache.delete(cacheKey);
          this.compileCache.set(cacheKey, hit);
          return hit;
        }
      }

      const compiled = await fetchCompiled(refName);
      if (isOverrideRetired()) {
        return retiredCompileResult();
      }
      if (!compiled.ok) {
        return compiled;
      }
      if (!hasRevisionIdentity(compiled)) {
        return {
          ok: false,
          pcPath: pcRel,
          refName: compiled.refName,
          treeSha256: compiled.treeSha256,
          error: 'Daemon returned compile result without revision identity (missing refName or treeSha256)',
        };
      }

      const returnedKey = makeCompileCacheKey(compiled.refName, compiled.treeSha256, compiled);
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
        const retryKey = makeCompileCacheKey(retry.refName, retry.treeSha256, retry);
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
      const retryKey = makeCompileCacheKey(retry.refName, retry.treeSha256, retry);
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
        this.stateMachine.in.endOverrideOp({ refName: trimmedOverride });
      }
    }
  }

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
      const manifest = this.getManifest();
      const isStagedRemoval =
        this.getMode() === 'draft' &&
        Boolean(
          manifest?.changedPaths?.some(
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
        if (this.getMode() === 'draft') {
          const entry = this.getManifest()?.changedPaths?.find((c) => c.path === wsPath);
          if (entry?.changeKind === 'removed') {
            return { kind: 'removed' };
          }
          if (entry) {
            try {
              await this.refreshManifest();
            } catch (err) {
              return {
                kind: 'error',
                error: `HTTP 404 for claimed overlay "${wsPath}" and manifest refresh failed: ${err instanceof Error ? err.message : String(err)}`,
              };
            }
            const refreshedManifest = this.getManifest();
            const refreshedEntry = refreshedManifest?.changedPaths?.find((c) => c.path === wsPath);
            if (refreshedEntry?.changeKind === 'removed') {
              return { kind: 'removed' };
            }
            if (refreshedEntry && refreshedManifest?.hasDraft) {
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
      let consecutiveConnectFailures = 0;
      const reconcileAfterGap = async (forceNotifyOnPaths: boolean) => {
        const prevManifest = this.getManifest();
        const prevTree = this.effectiveTreeSha();
        const prevMainTree = prevManifest?.mainTreeSha256 ?? '';
        const prevPaths = (prevManifest?.changedPaths ?? []).map((c) => c.path);
        const prevMainPcPaths = this.toWorkspacePcPaths(prevManifest?.pcFiles);
        const prevPathSig = [...prevPaths].sort().join('\0');
        const prevMainPcSig = [...prevMainPcPaths].sort().join('\0');

        await this.refreshManifest().catch(() => {});

        const nextManifest = this.getManifest();
        const nextTree = this.effectiveTreeSha();
        const nextMainTree = nextManifest?.mainTreeSha256 ?? '';
        const nextPaths = (nextManifest?.changedPaths ?? []).map((c) => c.path);
        const nextMainPcPaths = this.toWorkspacePcPaths(nextManifest?.pcFiles);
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

        const allPaths = Array.from(
          new Set(
            [...prevPaths, ...nextPaths, ...prevMainPcPaths, ...nextMainPcPaths].filter(Boolean),
          ),
        );
        if (changed || (forceNotifyOnPaths && allPaths.length > 0)) {
          this.notify({
            kind: 'draft_updated',
            treeSha256: nextTree,
            mode: this.getMode(),
            changedPaths: allPaths,
            refName: this.refName,
            sessionId: this.daemon.sessionId,
          });
        }
        const st = this.stateMachine.views.state();
        if (
          st.watchingExplicitMain &&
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

        const activeOverrideRefs = new Set<string>([...st.subscribedRefs, ...st.cachedRefs]);
        for (const oRef of activeOverrideRefs) {
          const curSt = this.stateMachine.views.state();
          if (
            !DraftOverlayController.hasOwn(curSt.overrideSubs, oRef) &&
            !DraftOverlayController.hasOwn(curSt.overrideCache, oRef)
          ) {
            continue;
          }
          const gapSubGen = this.currentOverrideSubGen(oRef);
          const prevOverride = DraftOverlayController.own(curSt.overrideCache, oRef);
          const prevSub = DraftOverlayController.own(curSt.overrideSubs, oRef);
          const prevOverrideTree = prevOverride?.treeSha256 ?? prevSub?.lastTreeSha ?? '';
          const prevOverridePaths = prevOverride?.changedPaths ?? [];
          const prevOverridePcPaths =
            prevOverride?.manifest?.pcFiles !== undefined
              ? this.toWorkspacePcPaths(prevOverride.manifest.pcFiles)
              : [...(prevSub?.knownPaths ?? [])];
          const prevOverrideSig = [...prevOverridePaths].sort().join('\0');
          const prevOverridePcSig = [...prevOverridePcPaths].sort().join('\0');

          try {
            const refreshed = await this.refreshManifestForRef(oRef, {
              requireActiveSubscription: true,
            });
            if (
              refreshed.retired ||
              this.currentOverrideSubGen(oRef) !== gapSubGen ||
              !this.isSubscribedOverride(oRef)
            ) {
              continue;
            }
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
          if (res.status === 401 || res.status === 403 || res.status === 404 || res.status === 410) {
            this.notify({
              kind: 'session_closed',
              treeSha256: this.effectiveTreeSha(),
              mode: this.getMode(),
              changedPaths: [],
              refName: this.refName,
              sessionId: this.daemon.sessionId,
            });
            ctrl.abort();
            break;
          }
          if (!res.ok || !res.body) {
            throw new Error(`SSE status ${res.status}`);
          }
          backoffMs = 250;
          consecutiveConnectFailures = 0;
          await reconcileAfterGap(hasConnectedOnce);
          hasConnectedOnce = true;
          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = '';
          const sseState: { event: string; dataLines: string[]; id?: string } = {
            event: '',
            dataLines: [],
          };
          while (!ctrl.signal.aborted) {
            const { done, value } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            const { frames, remainder } = parseSseBuffer(buf, sseState);
            buf = remainder;
            for (const sseFrame of frames) {
              const raw = sseFrame.data.trim();
              if (!raw) continue;
              let parsed: Record<string, unknown> | null = null;
              try {
                parsed = JSON.parse(raw) as Record<string, unknown>;
              } catch {
                continue;
              }
              const evType = (parsed.eventType as string | undefined) ?? sseFrame.event;
              if (evType === 'session_closed' || evType === 'revoke' || evType === 'session_revoked') {
                this.notify({
                  kind: 'session_closed',
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.getMode(),
                  changedPaths: [],
                  refName: this.refName,
                  sessionId: this.daemon.sessionId,
                });
                ctrl.abort();
                break;
              }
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
                const pcFilesSet = new Set(this.getManifest()?.pcFiles ?? []);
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
                    : this.toWorkspacePcPaths(this.getManifest()?.pcFiles);
                this.notify({
                  kind: 'draft_updated',
                  treeSha256: this.effectiveTreeSha(),
                  mode: this.getMode(),
                  changedPaths: effectivePaths,
                  refName: this.refName,
                  sessionId: this.daemon.sessionId,
                });
                  if (this.stateMachine.views.state().watchingExplicitMain && this.refName !== 'main') {
                    this.notify({
                      kind: 'draft_updated',
                      treeSha256: this.getManifest()?.mainTreeSha256 ?? '',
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

                  if (evRef !== this.refName) {
                    const stNow = this.stateMachine.views.state();
                    // C7 (`P2-04`): Capture override subscription generation BEFORE any `await`
                    // so a retire+resubscribe during an intervening main refresh cannot hijack
                    // the new subscription's generation!
                    const initialOverrideSubGen =
                      DraftOverlayController.own(stNow.overrideSubs, evRef)?.gen ?? 0;
                    if (evType === 'live_draft_saved' && stNow.watchingExplicitMain) {
                      this.compileCache.clear();
                      await this.refreshManifest().catch(() => {});
                      const mainPaths = Array.from(
                        new Set(
                          [
                            ...payloadPaths,
                            ...this.toWorkspacePcPaths(this.getManifest()?.pcFiles),
                          ].filter(Boolean),
                        ),
                      );
                      this.notify({
                        kind: 'draft_saved',
                        treeSha256: this.getManifest()?.mainTreeSha256 ?? '',
                        mode: 'disk',
                        changedPaths: mainPaths,
                        refName: 'main',
                        sessionId: this.daemon.sessionId,
                      });
                    }
                    if (
                      !DraftOverlayController.hasOwn(stNow.overrideSubs, evRef) &&
                      !DraftOverlayController.hasOwn(stNow.overrideCache, evRef)
                    ) {
                      continue;
                    }
                    if (
                      initialOverrideSubGen > 0 &&
                      this.currentOverrideSubGen(evRef) !== initialOverrideSubGen
                    ) {
                      continue;
                    }
                    const prevOverrideEntry = DraftOverlayController.own(stNow.overrideCache, evRef);
                    const prevOverrideSub = DraftOverlayController.own(stNow.overrideSubs, evRef);
                    const prevOverridePaths = prevOverrideEntry?.changedPaths ?? [];
                    const prevOverridePcPaths =
                      prevOverrideEntry?.manifest?.pcFiles !== undefined
                        ? this.toWorkspacePcPaths(prevOverrideEntry.manifest.pcFiles)
                        : [...(prevOverrideSub?.knownPaths ?? [])];

                    this.compileCache.clear();
                    let overrideTree =
                      typeof payload.treeSha256 === 'string' ? payload.treeSha256 : '';
                    let refreshedOverridePaths: string[] = [];
                    let refreshedOverridePcPaths: string[] = [];
                    let refreshedStillHasDraft: boolean | null = null;
                    const sseFallbackSeq = DraftOverlayController.own(stNow.overrideReqSeq, evRef) ?? 0;
                    const sseSubGen = initialOverrideSubGen || this.currentOverrideSubGen(evRef);

                    try {
                      const refreshed = await this.refreshManifestForRef(evRef, {
                        requireActiveSubscription: true,
                      });
                      if (refreshed.retired || this.currentOverrideSubGen(evRef) !== sseSubGen) {
                        continue;
                      }
                      if (refreshed.treeSha256) overrideTree = refreshed.treeSha256;
                      refreshedOverridePaths = refreshed.changedPaths;
                      refreshedOverridePcPaths = this.toWorkspacePcPaths(refreshed.manifest.pcFiles);
                      refreshedStillHasDraft = refreshed.manifest.hasDraft;
                    } catch {
                      if (this.currentOverrideSubGen(evRef) !== sseSubGen) {
                        continue;
                      }
                      const postErrSt = this.stateMachine.views.state();
                      const appliedSeq =
                        DraftOverlayController.own(postErrSt.overrideAppliedSeq, evRef) ?? 0;
                      if (overrideTree && appliedSeq <= sseFallbackSeq) {
                        this.stateMachine.in.fallbackCacheOverride({
                          refName: evRef,
                          startGen: sseSubGen,
                          fallbackSeq: sseFallbackSeq,
                          treeSha256: overrideTree,
                          changedPaths: payloadPaths,
                          hasDraft: evType !== 'live_draft_discarded',
                        });
                      } else if (appliedSeq > sseFallbackSeq) {
                        const newer =
                          DraftOverlayController.own(postErrSt.overrideCache, evRef) ??
                          DraftOverlayController.own(postErrSt.overrideLastAccepted, evRef);
                        if (newer?.treeSha256) overrideTree = newer.treeSha256;
                        if (newer?.changedPaths) refreshedOverridePaths = [...newer.changedPaths];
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
                          : this.toWorkspacePcPaths(this.getManifest()?.pcFiles);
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
                    // C6 (`P1-11`) + C7 (`P2-04`): Retire an override subscription on
                    // `live_draft_discarded` ONLY when the authoritative refresh positively proved
                    // `hasDraft === false` (never on transient refresh failure or recreated draft)
                    // AND the subscription generation is still unchanged!
                    if (
                      evType === 'live_draft_discarded' &&
                      refreshedStillHasDraft === false &&
                      this.currentOverrideSubGen(evRef) === sseSubGen
                    ) {
                      this.unsubscribeOverrideRef(evRef);
                    }
                    continue;
                  }

                  const prevPaths = (this.getManifest()?.changedPaths ?? []).map((c) => c.path);
                  this.compileCache.clear();
                  await this.refreshManifest().catch(() => {});
                  const mergedPaths = Array.from(
                    new Set(
                      [
                        ...prevPaths,
                        ...payloadPaths,
                        ...(this.getManifest()?.changedPaths ?? []).map((c) => c.path),
                      ].filter(Boolean),
                    ),
                  );
                  // C9 (`P1-09`): Only attach `liveCssPatch` when the event's `treeSha256`
                  // matches the newly refreshed `effectiveTreeSha` so a delayed older CSS patch
                  // is NEVER misattributed to a newer tree revision!
                  const payloadTreeSha =
                    typeof payload.treeSha256 === 'string' ? payload.treeSha256.trim() : '';
                  const nextEffectiveTree = this.effectiveTreeSha();
                  const liveCssPatch =
                    this.getMode() !== 'disk' &&
                    payloadTreeSha.length > 0 &&
                    payloadTreeSha === nextEffectiveTree &&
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
                    treeSha256: nextEffectiveTree,
                    mode: this.getMode(),
                    changedPaths: mergedPaths,
                    liveCssPatch,
                    refName: this.refName,
                    sessionId: this.daemon.sessionId,
                  });
                  if (
                    evType === 'live_draft_saved' &&
                    this.stateMachine.views.state().watchingExplicitMain &&
                    this.refName !== 'main'
                  ) {
                    this.notify({
                      kind: 'draft_saved',
                      treeSha256: this.getManifest()?.mainTreeSha256 ?? '',
                      mode: 'disk',
                      changedPaths: mergedPaths,
                      refName: 'main',
                      sessionId: this.daemon.sessionId,
                    });
                  }
                }
            }
          }
        } catch {
          if (ctrl.signal.aborted) break;
          consecutiveConnectFailures += 1;
          if (consecutiveConnectFailures >= 3) {
            this.notify({
              kind: 'session_closed',
              treeSha256: this.effectiveTreeSha(),
              mode: this.getMode(),
              changedPaths: [],
              refName: this.refName,
              sessionId: this.daemon.sessionId,
            });
            ctrl.abort();
            break;
          }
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

    // C6 (`P1-10`): Also open the cursor-resumable `@fourthplaces/live-view` SSE stream
    // (`/draft/live-manifest?ref=...&since=<cursor>`) for authoritative HMAC-signed manifest
    // resumption across connection interruptions and session-incarnation revocation!
    (async () => {
      let cursor = '';
      let lvBackoffMs = 250;
      const baseLiveUrl = `${this.daemon.endpoint}/api/dotwork/sessions/${encodeURIComponent(this.daemon.sessionId)}/draft/live-manifest?ref=${encodeURIComponent(this.refName)}`;
      while (!ctrl.signal.aborted) {
        try {
          const liveUrl = cursor ? `${baseLiveUrl}&since=${encodeURIComponent(cursor)}` : baseLiveUrl;
          const res = await fetch(liveUrl, { headers, signal: ctrl.signal });
          if (res.status === 404 || res.status === 405) {
            // Legacy or mock server without `/draft/live-manifest`: cleanly exit companion loop.
            break;
          }
          if (!res.ok || !res.body) {
            throw new Error(`LiveView SSE HTTP ${res.status}`);
          }
          lvBackoffMs = 250;
          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = '';
          let revoked = false;
          const lvSseState: { event: string; dataLines: string[]; id?: string } = {
            event: '',
            dataLines: [],
          };
          while (!ctrl.signal.aborted) {
            const { done, value } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            const { frames, remainder } = parseSseBuffer(buf, lvSseState);
            buf = remainder;
            for (const sseFrame of frames) {
              const jsonStr = sseFrame.data.trim();
              if (!jsonStr) continue;
              let frame: {
                type?: string;
                cursor?: string;
                value?: LiveDraftManifest;
              };
              try {
                frame = JSON.parse(jsonStr) as {
                  type?: string;
                  cursor?: string;
                  value?: LiveDraftManifest;
                };
              } catch {
                continue;
              }
              // C7 (`P1-01`, `P2-03`): Rust `live-view` serializes `Frame` with `#[serde(tag = "type")]`.
              // Handle `revoke`, `unchanged`, and `replace`, advancing `cursor` ONLY AFTER a
              // `replace` frame is successfully applied or refreshed!
              if (frame.type === 'revoke') {
                revoked = true;
                break;
              }
              const incomingCursor =
                typeof frame.cursor === 'string' && frame.cursor.length > 0 ? frame.cursor : '';
              if (frame.type === 'unchanged') {
                if (incomingCursor) cursor = incomingCursor;
                continue;
              }
              if (frame.type === 'replace' && frame.value && typeof frame.value === 'object') {
                const curManifest = this.getManifest();
                const prevTree = this.effectiveTreeSha();
                const prevPaths = (curManifest?.changedPaths ?? []).map((c) => c.path);
                const prevMainPcPaths = this.toWorkspacePcPaths(curManifest?.pcFiles);
                // C9 (`P1-09`): Compare BOTH `mainTreeSha256`, `draftTreeSha256`, and `hasDraft`
                // (not just the currently active mode's tree!) so disk-mode draft replacements
                // still refresh the stored manifest before acknowledging the cursor!
                const manifestChanged =
                  !curManifest ||
                  curManifest.hasDraft !== frame.value.hasDraft ||
                  curManifest.mainTreeSha256 !== frame.value.mainTreeSha256 ||
                  curManifest.draftTreeSha256 !== frame.value.draftTreeSha256;
                let appliedOk = true;
                if (!curManifest) {
                  this.stateMachine.in.beginMainFetch();
                  const seq = this.stateMachine.views.state().manifestReqSeq;
                  this.stateMachine.in.commitMainManifest({ seq, manifest: frame.value });
                } else if (manifestChanged) {
                  try {
                    await this.refreshManifest();
                  } catch {
                    appliedOk = false;
                  }
                }
                if (appliedOk && incomingCursor) {
                  cursor = incomingCursor;
                }
                if (appliedOk) {
                  const nextManifest = this.getManifest();
                  const nextTree = this.effectiveTreeSha();
                  const nextPaths = (nextManifest?.changedPaths ?? []).map((c) => c.path);
                  const nextMainPcPaths = this.toWorkspacePcPaths(nextManifest?.pcFiles);
                  if (nextTree !== prevTree) {
                    this.compileCache.clear();
                    const mergedPaths = Array.from(
                      new Set(
                        [...prevPaths, ...nextPaths, ...prevMainPcPaths, ...nextMainPcPaths].filter(
                          Boolean,
                        ),
                      ),
                    );
                    this.notify({
                      kind: 'draft_updated',
                      treeSha256: nextTree,
                      mode: this.getMode(),
                      changedPaths: mergedPaths,
                      refName: this.refName,
                      sessionId: this.daemon.sessionId,
                    });
                  }
                }
              }
            }
            if (revoked) break;
          }
          if (revoked) break;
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
          }, lvBackoffMs);
          ctrl.signal.addEventListener('abort', onAbort, { once: true });
        });
        lvBackoffMs = Math.min(lvBackoffMs * 2, 5000);
      }
    })();
  }

  stopEventStream(): void {
    this.sseAbort?.abort();
    this.sseAbort = null;
  }
}
