// Single authoritative Canvas Preview Coordinator (`historyReel`, `compare`, `variations`).
// Guarantees:
// 1. Exclusive ownership with ordered preemption: acquiring a lease automatically notifies
//    the previous owner so it clears its UI/preview state without painting over the new owner.
// 2. Dirty carry-over & hydrator invalidation: `liveDirty` survives handoffs, and acquiring
//    invalidates any in-flight `wsSessionSync` compile started before the preview began.
// 3. Single awaitable `releaseAndRestore` / `ensureLive`: checks `released` token match,
//    verifies live host & `projectId::pcPath` context, passes the active `RenderEnginePlugin`
//    into `payloadHydrator.apply()` so Brushwork/GPU state updates cleanly, and lets Export
//    await settled live restoration before capturing frames or engine artifacts.

import type { RenderEngineRegistry, StageHost } from '@dotwork/stage-protocol';
import {
  selectActiveProject,
  selectProjectedBook,
  selectRenderStyle,
} from '../app/selectors.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { DotworkSessionClient } from './client.ts';
import type {
  CompiledPayloadHydrator,
  CompiledPcPayloadResult,
} from './compiledPayload.ts';

export type CanvasPreviewOwner = 'historyReel' | 'compare' | 'variations';

export interface CanvasPreviewRestoreContext {
  readonly host: StageHost;
  readonly projectId: string;
  readonly pcPath: string | null;
  readonly contextKey: string;
  readonly compiledFallback?: CompiledPcPayloadResult | null;
  readonly offlineBook?: boolean;
}

export interface CanvasPreviewAcquireOptions {
  /** Called synchronously when another owner preempts this lease (token is already stale). */
  readonly onPreempt?: () => void;
  /** Live restoration context captured upfront (before any async preview fetch). */
  readonly restoreCtx?: CanvasPreviewRestoreContext | null;
}

export interface CanvasPreviewReleaseResult {
  readonly released: boolean;
  readonly wasLiveDirty: boolean;
  readonly restorePromise: Promise<void>;
}

export interface CanvasPreviewCoordinatorDeps {
  readonly studio?: StudioRuntime;
  readonly payloadHydrator?: CompiledPayloadHydrator;
  readonly engineRegistry?: RenderEngineRegistry;
  readonly getSessionClient?: () => DotworkSessionClient | null;
  readonly getHost?: () => StageHost | null;
  readonly getActivePcPath?: () => string | null;
  readonly isHistoryReelActive?: () => boolean;
  readonly dismissHistoryReel?: () => Promise<void> | void;
  readonly onRestoreError?: (message: string) => void;
}

export interface CanvasPreviewLease {
  acquire(owner: CanvasPreviewOwner, opts?: CanvasPreviewAcquireOptions): number;
  updateRestoreContext(
    owner: CanvasPreviewOwner,
    token: number,
    restoreCtx: CanvasPreviewRestoreContext,
  ): void;
  isCurrent(owner: CanvasPreviewOwner, token: number): boolean;
  isActive(): boolean;
  getOwner(): CanvasPreviewOwner | null;
  markLiveDirty(): void;
  isLiveDirty(): boolean;
  /** Release ownership and (if `released`) restore authoritative live state on the canvas. */
  release(
    owner: CanvasPreviewOwner,
    token?: number,
    opts?: {
      readonly forceRecompile?: boolean;
      readonly skipRestore?: boolean;
      readonly fallback?: CompiledPcPayloadResult | null;
    },
  ): CanvasPreviewReleaseResult;
  /**
   * Dismiss any active preview owner (Compare, Variations, or History Reel) and await
   * authoritative live canvas restoration so host-derived exports read live state.
   */
  ensureLive(): Promise<void>;
  /** Await any in-flight live restoration initiated by a recent release. */
  whenSettled(): Promise<void>;
  reset(): void;
}

function applyCompiledDirect(
  host: StageHost,
  compiled: CompiledPcPayloadResult,
  pcPath: string | null,
): void {
  if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
    host.send({
      kind: 'updateMountedArtifacts',
      artifacts: compiled.mountedArtifacts,
    });
  }
  const payload =
    pcPath &&
    compiled.payload &&
    typeof compiled.payload === 'object' &&
    !Array.isArray(compiled.payload)
      ? { ...(compiled.payload as Record<string, unknown>), pcPath }
      : compiled.payload;
  host.send({ kind: 'applyPayload', payload });
}

export function createCanvasPreviewLease(
  deps?: CanvasPreviewCoordinatorDeps,
): CanvasPreviewLease {
  let owner: CanvasPreviewOwner | null = null;
  let token = 0;
  let liveDirty = false;
  let activeOnPreempt: (() => void) | null = null;
  let activeRestoreCtx: CanvasPreviewRestoreContext | null = null;
  let pendingRestore: Promise<void> = Promise.resolve();
  let restoreGen = 0;

  const currentContextKey = (): string | null => {
    if (!deps?.studio) return null;
    const st = deps.studio.getState();
    const projectId = st.workspace.openProjectId ?? '';
    const pcPath = deps.getActivePcPath?.() ?? st.session.activePcPath ?? null;
    return `${projectId}::${pcPath ?? ''}`;
  };

  const runLiveRestore = (
    saved: CanvasPreviewRestoreContext,
    wasLiveDirty: boolean,
    forceRecompile: boolean,
    explicitFallback?: CompiledPcPayloadResult | null,
  ): Promise<void> => {
    if (!deps?.studio) return Promise.resolve();
    const liveHost = deps.getHost?.() ?? null;
    if (liveHost && liveHost !== saved.host) return Promise.resolve();
    const liveKey = currentContextKey();
    if (liveKey !== null && liveKey !== saved.contextKey) return Promise.resolve();

    // 1. Offline local book projection restore (0ms synchronous)
    if (saved.offlineBook) {
      const st = deps.studio.getState();
      const liveDoc = selectProjectedBook(st);
      if (liveDoc) {
        saved.host.send({
          kind: 'setDocument',
          document: liveDoc,
          sceneIndex: st.stage.sceneIndex,
          style: selectRenderStyle(st),
        });
      }
      return Promise.resolve();
    }

    const hydrator = deps.payloadHydrator;
    const fallback = explicitFallback ?? saved.compiledFallback ?? null;
    const isStale = hydrator ? hydrator.isCurrentStale(saved.pcPath) : false;

    // 2. Clean 0ms cached restore when live state did NOT advance while previewing
    if (!forceRecompile && !wasLiveDirty && !isStale) {
      const latestClean = hydrator
        ? (hydrator.getCurrent(saved.pcPath, saved.projectId) ?? fallback)
        : fallback;
      if (latestClean) {
        applyCompiledDirect(saved.host, latestClean, saved.pcPath);
        return Promise.resolve();
      }
    }

    // 3. Authoritative live recompile through `payloadHydrator` WITH active `RenderEnginePlugin`
    const client = deps.getSessionClient?.() ?? null;
    if (!client || !saved.pcPath || !hydrator) {
      if (fallback && !wasLiveDirty) {
        applyCompiledDirect(saved.host, fallback, saved.pcPath);
      }
      return Promise.resolve();
    }

    restoreGen += 1;
    const myRestoreGen = restoreGen;
    const hydratorGen = hydrator.nextGen();
    const pcPath = saved.pcPath;

    const promise = client
      .compilePcFile(pcPath)
      .then((compiled) => {
        if (
          myRestoreGen !== restoreGen ||
          owner !== null ||
          !compiled ||
          !hydrator.isCurrent(hydratorGen)
        ) {
          return;
        }
        const curHost = deps.getHost?.() ?? saved.host;
        if (curHost !== saved.host) return;
        const curKey = currentContextKey();
        if (curKey !== null && curKey !== saved.contextKey) return;

        const st = deps.studio!.getState();
        const project = selectActiveProject(st);
        const targetId = project?.targetId ?? st.session.pcTree?.target ?? null;
        const plugin =
          targetId && deps.engineRegistry ? (deps.engineRegistry.get(targetId) ?? null) : null;

        hydrator.apply({
          compiled,
          pcPath,
          projectId: saved.projectId,
          plugin,
          host: saved.host,
          state: st,
          studio: deps.studio!,
          attachPcPathToPayload: true,
        });
      })
      .catch((err) => {
        if (myRestoreGen !== restoreGen) return;
        const msg = err instanceof Error ? err.message : String(err);
        deps.onRestoreError?.(`Failed to restore live canvas: ${msg}`);
      });

    pendingRestore = promise;
    return promise;
  };

  const api: CanvasPreviewLease = {
    acquire(nextOwner, opts) {
      const prevOwner = owner;
      const prevPreempt = activeOnPreempt;
      const carriedDirty = prevOwner !== null ? liveDirty : false;

      // Fence any in-flight live compile started BEFORE this preview began (`R2-P1-02`)
      deps?.payloadHydrator?.invalidate();

      // Advance token & assign new owner BEFORE invoking `prevPreempt` so the displaced
      // controller sees `isCurrent(...) === false` and NEVER restores over the new owner.
      owner = nextOwner;
      token += 1;
      const myToken = token;
      liveDirty = carriedDirty;
      activeOnPreempt = opts?.onPreempt ?? null;
      activeRestoreCtx = opts?.restoreCtx ?? activeRestoreCtx;

      if (prevOwner !== null && prevOwner !== nextOwner && prevPreempt) {
        try {
          prevPreempt();
        } catch {
          /* isolate preempted owner errors */
        }
      }

      return myToken;
    },

    updateRestoreContext(checkOwner, checkToken, restoreCtx) {
      if (owner === checkOwner && token === checkToken) {
        activeRestoreCtx = restoreCtx;
      }
    },

    isCurrent(checkOwner, checkToken) {
      return owner === checkOwner && token === checkToken;
    },

    isActive() {
      return owner !== null || Boolean(deps?.isHistoryReelActive?.());
    },

    getOwner() {
      return owner ?? (deps?.isHistoryReelActive?.() ? 'historyReel' : null);
    },

    markLiveDirty() {
      if (owner !== null || deps?.isHistoryReelActive?.()) {
        liveDirty = true;
      }
    },

    isLiveDirty() {
      return liveDirty;
    },

    release(releaseOwner, releaseToken, opts) {
      if (owner !== releaseOwner) {
        return { released: false, wasLiveDirty: false, restorePromise: Promise.resolve() };
      }
      if (releaseToken !== undefined && releaseToken !== token) {
        return { released: false, wasLiveDirty: false, restorePromise: Promise.resolve() };
      }
      const wasLiveDirty = liveDirty;
      const saved = activeRestoreCtx;
      owner = null;
      liveDirty = false;
      activeOnPreempt = null;
      activeRestoreCtx = null;
      token += 1;

      if (opts?.skipRestore || !saved) {
        return { released: true, wasLiveDirty, restorePromise: Promise.resolve() };
      }

      const restorePromise = runLiveRestore(
        saved,
        wasLiveDirty,
        Boolean(opts?.forceRecompile),
        opts?.fallback,
      );
      return { released: true, wasLiveDirty, restorePromise };
    },

    async ensureLive() {
      // 1. Dismiss History Reel if active
      if (deps?.isHistoryReelActive?.()) {
        await Promise.resolve(deps.dismissHistoryReel?.());
      }
      // 2. Dismiss active Compare / Variations lease and run authoritative live restore
      if (owner !== null) {
        const curOwner = owner;
        const curToken = token;
        const prevPreempt = activeOnPreempt;
        const saved = activeRestoreCtx;
        const wasLiveDirty = liveDirty;
        owner = null;
        liveDirty = false;
        activeOnPreempt = null;
        activeRestoreCtx = null;
        token += 1;
        if (prevPreempt) {
          try {
            prevPreempt();
          } catch {
            /* isolate preempted owner errors */
          }
        }
        if (saved) {
          await runLiveRestore(saved, wasLiveDirty, false);
        }
        void curOwner;
        void curToken;
      }
      await pendingRestore;
    },

    whenSettled() {
      return pendingRestore;
    },

    reset() {
      restoreGen += 1;
      owner = null;
      liveDirty = false;
      activeOnPreempt = null;
      activeRestoreCtx = null;
      token += 1;
      pendingRestore = Promise.resolve();
    },
  };

  return api;
}
