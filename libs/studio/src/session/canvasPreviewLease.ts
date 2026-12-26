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

export type CanvasPreviewRestoreResult =
  | { readonly ok: true }
  | { readonly ok: false; readonly error: string };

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
  /** Custom async restoration callback (e.g. clearing staged AI variation baseline). */
  readonly onRestore?: () => Promise<CanvasPreviewRestoreResult | void> | CanvasPreviewRestoreResult | void;
  /** Live restoration context captured upfront (before any async preview fetch). */
  readonly restoreCtx?: CanvasPreviewRestoreContext | null;
}

export interface CanvasPreviewReleaseResult {
  readonly released: boolean;
  readonly wasLiveDirty: boolean;
  readonly restorePromise: Promise<CanvasPreviewRestoreResult>;
}

export interface CanvasPreviewCoordinatorDeps {
  readonly studio?: StudioRuntime;
  readonly payloadHydrator?: CompiledPayloadHydrator;
  readonly engineRegistry?: RenderEngineRegistry;
  readonly getSessionClient?: () => DotworkSessionClient | null;
  readonly getHost?: () => StageHost | null;
  readonly getActivePcPath?: () => string | null;
  readonly isHistoryReelActive?: () => boolean;
  readonly dismissHistoryReel?: () => Promise<CanvasPreviewRestoreResult | void> | CanvasPreviewRestoreResult | void;
  /** Awaits any in-flight live hydration triggered by a recent History Reel exit. */
  readonly waitForHistoryHydration?: () => Promise<CanvasPreviewRestoreResult | void>;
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
  ensureLive(): Promise<CanvasPreviewRestoreResult>;
  /** Await any in-flight live restoration initiated by a recent release. */
  whenSettled(): Promise<CanvasPreviewRestoreResult>;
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
  let activeOnRestore:
    | (() => Promise<CanvasPreviewRestoreResult | void> | CanvasPreviewRestoreResult | void)
    | null = null;
  let activeRestoreCtx: CanvasPreviewRestoreContext | null = null;
  let lastFailedRestoreCtx: CanvasPreviewRestoreContext | null = null;
  let pendingRestore: Promise<CanvasPreviewRestoreResult> = Promise.resolve({ ok: true });
  let restoreGen = 0;

  const normalizeRestoreResult = (
    res: CanvasPreviewRestoreResult | void,
  ): CanvasPreviewRestoreResult => (res && typeof res === 'object' && 'ok' in res ? res : { ok: true });

  const currentContextKey = (): string | null => {
    if (!deps?.studio) return null;
    const st = deps.studio.getState();
    const projectId = st.workspace.openProjectId ?? '';
    const pcPath = deps.getActivePcPath?.() ?? st.session.activePcPath ?? null;
    return `${projectId}::${pcPath ?? ''}`;
  };

  const runCustomRestore = (
    restoreFn: () => Promise<CanvasPreviewRestoreResult | void> | CanvasPreviewRestoreResult | void,
  ): Promise<CanvasPreviewRestoreResult> => {
    restoreGen += 1;
    const myRestoreGen = restoreGen;
    const promise: Promise<CanvasPreviewRestoreResult> = Promise.resolve()
      .then(() => restoreFn())
      .then((res) => {
        const normalized = normalizeRestoreResult(res);
        if (!normalized.ok && myRestoreGen === restoreGen) {
          deps?.onRestoreError?.(normalized.error);
        }
        return normalized;
      })
      .catch((err): CanvasPreviewRestoreResult => {
        const msg = `Failed to restore live canvas: ${err instanceof Error ? err.message : String(err)}`;
        if (myRestoreGen === restoreGen) {
          deps?.onRestoreError?.(msg);
        }
        return { ok: false, error: msg };
      });
    pendingRestore = promise;
    return promise;
  };

  const runLiveRestore = (
    saved: CanvasPreviewRestoreContext,
    wasLiveDirty: boolean,
    forceRecompile: boolean,
    explicitFallback?: CompiledPcPayloadResult | null,
  ): Promise<CanvasPreviewRestoreResult> => {
    if (!deps?.studio) return Promise.resolve({ ok: true });
    const liveHost = deps.getHost?.() ?? null;
    if (liveHost && liveHost !== saved.host) return Promise.resolve({ ok: true });
    const liveKey = currentContextKey();
    if (liveKey !== null && liveKey !== saved.contextKey) return Promise.resolve({ ok: true });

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
      lastFailedRestoreCtx = null;
      return Promise.resolve({ ok: true });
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
        lastFailedRestoreCtx = null;
        return Promise.resolve({ ok: true });
      }
    }

    // 3. Authoritative live recompile through `payloadHydrator` WITH active `RenderEnginePlugin`
    const client = deps.getSessionClient?.() ?? null;
    if (!client || !saved.pcPath || !hydrator) {
      if (fallback && !wasLiveDirty && !isStale) {
        applyCompiledDirect(saved.host, fallback, saved.pcPath);
        lastFailedRestoreCtx = null;
        return Promise.resolve({ ok: true });
      }
      if (wasLiveDirty || isStale || forceRecompile) {
        lastFailedRestoreCtx = saved;
        const msg = 'Failed to restore live canvas: active session client is unavailable.';
        deps.onRestoreError?.(msg);
        return Promise.resolve({ ok: false, error: msg });
      }
      return Promise.resolve({ ok: true });
    }

    restoreGen += 1;
    const myRestoreGen = restoreGen;
    const hydratorGen = hydrator.nextGen();
    const pcPath = saved.pcPath;

    // Bypass stale in-flight HTTP compile deduplication so authoritative restore NEVER coalesces
    // onto an earlier pre-mutation compile response (`R3-P1-01`).
    const promise: Promise<CanvasPreviewRestoreResult> = client
      .compilePcFile(pcPath, { bypassInFlight: true })
      .then(async (compiled): Promise<CanvasPreviewRestoreResult> => {
        if (owner !== null) {
          return { ok: false, error: 'Canvas preview became active during live restore.' };
        }
        if (myRestoreGen !== restoreGen) {
          return { ok: false, error: 'Live canvas restore was superseded.' };
        }
        const curHost = deps.getHost?.() ?? saved.host;
        if (curHost !== saved.host) return { ok: true };
        const curKey = currentContextKey();
        if (curKey !== null && curKey !== saved.contextKey) return { ok: true };

        if (!hydrator.isCurrent(hydratorGen)) {
          // A newer live compile superseded this restore — await its completion before reporting
          // `{ ok: true }` so Export can NEVER capture a stale preview frame (`R4-P1-05`)!
          const latestOk = await hydrator.awaitLatest();
          if (owner !== null) {
            return { ok: false, error: 'Canvas preview became active during live restore.' };
          }
          if (!latestOk) {
            lastFailedRestoreCtx = saved;
            liveDirty = true;
            hydrator.markLivePatched(pcPath);
            const msg = 'Failed to restore live canvas: superseding live compile did not complete.';
            deps.onRestoreError?.(msg);
            return { ok: false, error: msg };
          }
          lastFailedRestoreCtx = null;
          return { ok: true };
        }

        if (!compiled) {
          lastFailedRestoreCtx = saved;
          liveDirty = true;
          hydrator.markLivePatched(pcPath);
          const msg = 'Failed to restore live canvas: live compile returned no payload.';
          deps.onRestoreError?.(msg);
          return { ok: false, error: msg };
        }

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
        lastFailedRestoreCtx = null;
        return { ok: true };
      })
      .catch((err): CanvasPreviewRestoreResult => {
        const msg = `Failed to restore live canvas: ${err instanceof Error ? err.message : String(err)}`;
        if (myRestoreGen === restoreGen) {
          lastFailedRestoreCtx = saved;
          liveDirty = true;
          hydrator.markLivePatched(pcPath);
          deps.onRestoreError?.(msg);
        }
        return { ok: false, error: msg };
      });

    hydrator.trackPending(
      hydratorGen,
      promise.then((r) => r.ok),
    );
    pendingRestore = promise;
    return promise;
  };

  const api: CanvasPreviewLease = {
    acquire(nextOwner, opts) {
      const prevOwner = owner;
      const prevPreempt = activeOnPreempt;
      const carriedDirty = prevOwner !== null ? liveDirty : Boolean(lastFailedRestoreCtx);

      // Fence any in-flight live compile started BEFORE this preview began (`R2-P1-02`)
      deps?.payloadHydrator?.invalidate();

      // Advance token & assign new owner BEFORE invoking `prevPreempt` so the displaced
      // controller sees `isCurrent(...) === false` and NEVER restores over the new owner.
      owner = nextOwner;
      token += 1;
      const myToken = token;
      liveDirty = carriedDirty;
      activeOnPreempt = opts?.onPreempt ?? null;
      activeOnRestore = opts?.onRestore ?? null;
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
        return {
          released: false,
          wasLiveDirty: false,
          restorePromise: Promise.resolve({ ok: true }),
        };
      }
      if (releaseToken !== undefined && releaseToken !== token) {
        return {
          released: false,
          wasLiveDirty: false,
          restorePromise: Promise.resolve({ ok: true }),
        };
      }
      const wasLiveDirty = liveDirty;
      const saved = activeRestoreCtx;
      const customRestore = activeOnRestore;
      owner = null;
      liveDirty = false;
      activeOnPreempt = null;
      activeOnRestore = null;
      activeRestoreCtx = null;
      token += 1;

      if (opts?.skipRestore) {
        return { released: true, wasLiveDirty, restorePromise: Promise.resolve({ ok: true }) };
      }

      if (customRestore && !saved) {
        const restorePromise = runCustomRestore(customRestore);
        return { released: true, wasLiveDirty, restorePromise };
      }

      if (!saved) {
        return { released: true, wasLiveDirty, restorePromise: Promise.resolve({ ok: true }) };
      }

      const restorePromise = customRestore
        ? runCustomRestore(async () => {
            const cRes = normalizeRestoreResult(await customRestore());
            if (!cRes.ok) return cRes;
            const isStale = deps?.payloadHydrator
              ? deps.payloadHydrator.isCurrentStale(saved.pcPath)
              : false;
            if (!opts?.forceRecompile && !wasLiveDirty && !isStale) {
              return { ok: true };
            }
            return runLiveRestore(saved, wasLiveDirty, Boolean(opts?.forceRecompile), opts?.fallback);
          })
        : runLiveRestore(
            saved,
            wasLiveDirty,
            Boolean(opts?.forceRecompile),
            opts?.fallback,
          );
      return { released: true, wasLiveDirty, restorePromise };
    },

    async ensureLive() {
      // 1. Dismiss History Reel if active AND await its live hydration completion (`R3-P1-02`)
      if (deps?.isHistoryReelActive?.()) {
        const hRes = normalizeRestoreResult(await Promise.resolve(deps.dismissHistoryReel?.()));
        if (!hRes.ok) return hRes;
      }
      if (deps?.waitForHistoryHydration) {
        const hwRes = normalizeRestoreResult(await deps.waitForHistoryHydration());
        if (!hwRes.ok) return hwRes;
      }
      // 2. Dismiss active Compare / Variations (exploration or staging) lease and await live restore
      if (owner !== null) {
        const prevPreempt = activeOnPreempt;
        const customRestore = activeOnRestore;
        const saved = activeRestoreCtx;
        const wasLiveDirty = liveDirty;
        owner = null;
        liveDirty = false;
        activeOnPreempt = null;
        activeOnRestore = null;
        activeRestoreCtx = null;
        token += 1;
        if (prevPreempt) {
          try {
            prevPreempt();
          } catch {
            /* isolate preempted owner errors */
          }
        }
        if (customRestore) {
          const cRes = await runCustomRestore(customRestore);
          if (!cRes.ok) return cRes;
          const isStale = saved && deps?.payloadHydrator
            ? deps.payloadHydrator.isCurrentStale(saved.pcPath)
            : false;
          if (saved && (wasLiveDirty || isStale)) {
            const rRes = await runLiveRestore(saved, wasLiveDirty, false);
            if (!rRes.ok) return rRes;
          }
        } else if (saved) {
          const rRes = await runLiveRestore(saved, wasLiveDirty, false);
          if (!rRes.ok) return rRes;
        }
      }
      // 3. Await any in-flight restore; if a prior restore failed, retry authoritatively (`R3-P1-03`)
      const settled = await pendingRestore;
      if (!settled.ok) {
        if (lastFailedRestoreCtx) {
          return runLiveRestore(lastFailedRestoreCtx, true, true);
        }
        return settled;
      }
      if (lastFailedRestoreCtx) {
        return runLiveRestore(lastFailedRestoreCtx, true, true);
      }
      return { ok: true };
    },

    whenSettled() {
      return pendingRestore;
    },

    reset() {
      restoreGen += 1;
      owner = null;
      liveDirty = false;
      activeOnPreempt = null;
      activeOnRestore = null;
      activeRestoreCtx = null;
      lastFailedRestoreCtx = null;
      token += 1;
      pendingRestore = Promise.resolve({ ok: true });
    },
  };

  return api;
}
