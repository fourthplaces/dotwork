import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { CompiledMountArtifact, RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
import { selectActiveBranch, selectActiveProject } from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { PcDiagnosticItem } from './types.ts';

export type CompiledPcPayloadResult = {
  payload: unknown;
  diagnostics?: unknown[];
  mountedArtifacts?: Record<string, CompiledMountArtifact>;
  /** Optional compiled `portableGpu` pass specs emitted by the server for GPU engines. */
  portableGpu?: unknown;
};

export type ApplyCompiledPayloadOptions = {
  compiled: CompiledPcPayloadResult;
  pcPath: string;
  projectId: string;
  plugin?: RenderEnginePlugin | null;
  host?: StageHost | null;
  state: DotworkState;
  studio: StudioRuntime;
  /** Optional explicit scene index (e.g. initial project mount); defaults to preserving clamped current scene. */
  sceneIndex?: number;
  /** Attach `pcPath` onto object payloads forwarded via `applyPayload` (used on page switches). */
  attachPcPathToPayload?: boolean;
  /** Sync `stage/holdTransformRouteSynced` when `describeCompiledPayload` describes a document. */
  syncHoldTransformRoute?: boolean;
};

export type CompiledComparePair = {
  readonly before: CompiledPcPayloadResult;
  readonly current: CompiledPcPayloadResult;
};

export type CompiledPayloadHydrator = {
  /** Advance and return a monotonic generation token shared across all Studio compile/hydrate callers. */
  nextGen: () => number;
  /** Register an in-flight live hydration promise for `gen` (resolves true iff live content applied). */
  trackPending: (gen: number, promise: Promise<boolean>) => void;
  /** Await the latest tracked live hydration promise (loops if superseded by an even newer gen). */
  awaitLatest: () => Promise<boolean>;
  /** Check whether `gen` is still the latest active compile/hydrate generation. */
  isCurrent: (gen: number) => boolean;
  /** Invalidate any in-flight compile/hydrate requests (e.g. on project or host switch). */
  invalidate: () => number;
  /** Return the cached `(before, current)` compiled payloads for `pcPath` when at least 2 clean versions have rendered. */
  getComparePair: (pcPath: string | null | undefined, projectId?: string | null) => CompiledComparePair | null;
  /** Return the latest clean cached compiled payload for `pcPath`, or null if stale/absent. */
  getCurrent: (pcPath: string | null | undefined, projectId?: string | null) => CompiledPcPayloadResult | null;
  /** Mark `pcPath` (or all paths) as having received direct host patches that bypassed `apply()`. */
  markLivePatched: (pcPath?: string | null) => void;
  /** True when direct host patches have bypassed `apply()` since the last full compile for `pcPath`. */
  isCurrentStale: (pcPath: string | null | undefined) => boolean;
  /** Clear cached compare payloads (e.g. on project reset). */
  clearCompare: (pcPath?: string | null) => void;
  /** Subscribe to compare-history updates whenever a new payload is hydrated. */
  subscribeCompare: (listener: () => void) => () => void;
  /** Apply a compiled `.pc` payload through one canonical pipeline. */
  apply: (opts: ApplyCompiledPayloadOptions) => { describedDocument: boolean };
};

/**
 * Single canonical compiled-`.pc` hydration helper shared by initial mount, page switch,
 * WS live recompile, and post-transform routed-book reload.
 *
 * One monotonic generation fence guarantees that older asynchronous `compilePcFile` responses
 * from any caller cannot overwrite a newer page switch, edit commit, or live session update.
 */
export function createCompiledPayloadHydrator(): CompiledPayloadHydrator {
  let latestGen = 0;
  let pendingEntry: { gen: number; promise: Promise<boolean> } | null = null;
  const compareHistory = new Map<
    string,
    {
      projectId: string;
      before: CompiledPcPayloadResult | null;
      current: CompiledPcPayloadResult;
      stale: boolean;
    }
  >();
  const compareListeners = new Set<() => void>();
  const notifyCompareListeners = () => {
    for (const fn of [...compareListeners]) fn();
  };

  // Preserve canonical PC-relative nested `pc/...` directories (never strip leading `pc/`, `R4-P1-03`).
  const normKey = (pcPath: string | null | undefined): string =>
    (pcPath ?? '').trim().replace(/^\/+/, '').replace(/^(?:\.\/)+/, '');

  return {
    nextGen() {
      latestGen += 1;
      return latestGen;
    },
    trackPending(gen, promise) {
      if (gen === latestGen) {
        const entry = { gen, promise };
        pendingEntry = entry;
        void promise.finally(() => {
          if (pendingEntry === entry) pendingEntry = null;
        });
      }
    },
    async awaitLatest() {
      let lastOk = true;
      for (let hops = 0; hops < 8; hops += 1) {
        const cur = pendingEntry;
        if (!cur || cur.gen !== latestGen) return lastOk;
        lastOk = await cur.promise.catch(() => false);
        if (!pendingEntry || pendingEntry === cur) return lastOk;
      }
      return lastOk;
    },
    isCurrent(gen: number) {
      return gen === latestGen;
    },
    invalidate() {
      latestGen += 1;
      pendingEntry = null;
      return latestGen;
    },
    getComparePair(pcPath, projectId) {
      const key = normKey(pcPath);
      if (!key) return null;
      const entry = compareHistory.get(key);
      if (!entry || !entry.before || entry.stale) return null;
      if (projectId && entry.projectId && entry.projectId !== projectId) return null;
      return { before: entry.before, current: entry.current };
    },
    getCurrent(pcPath, projectId) {
      const key = normKey(pcPath);
      if (!key) return null;
      const entry = compareHistory.get(key);
      if (!entry || entry.stale) return null;
      if (projectId && entry.projectId && entry.projectId !== projectId) return null;
      return entry.current;
    },
    markLivePatched(pcPath) {
      let changed = false;
      if (!pcPath) {
        for (const entry of compareHistory.values()) {
          if (!entry.stale) {
            entry.stale = true;
            changed = true;
          }
        }
      } else {
        const key = normKey(pcPath);
        const entry = key ? compareHistory.get(key) : undefined;
        if (entry && !entry.stale) {
          entry.stale = true;
          changed = true;
        }
      }
      if (changed) notifyCompareListeners();
    },
    isCurrentStale(pcPath) {
      const key = normKey(pcPath);
      if (!key) return false;
      const entry = compareHistory.get(key);
      return Boolean(entry?.stale);
    },
    clearCompare(pcPath) {
      if (!pcPath) {
        if (compareHistory.size === 0) return;
        compareHistory.clear();
        notifyCompareListeners();
        return;
      }
      if (compareHistory.delete(normKey(pcPath))) {
        notifyCompareListeners();
      }
    },
    subscribeCompare(listener) {
      compareListeners.add(listener);
      return () => {
        compareListeners.delete(listener);
      };
    },
    apply(opts: ApplyCompiledPayloadOptions) {
      const {
        compiled,
        pcPath,
        projectId,
        plugin,
        host,
        state,
        studio,
        sceneIndex,
        attachPcPathToPayload,
        syncHoldTransformRoute,
      } = opts;

      const cacheKey = normKey(pcPath);
      if (cacheKey) {
        const prev = compareHistory.get(cacheKey);
        if (!prev || prev.projectId !== projectId) {
          compareHistory.set(cacheKey, {
            projectId,
            before: null,
            current: compiled,
            stale: false,
          });
          notifyCompareListeners();
        } else if (prev.current !== compiled || prev.stale) {
          compareHistory.set(cacheKey, {
            projectId,
            before: prev.stale ? null : prev.current,
            current: compiled,
            stale: false,
          });
          notifyCompareListeners();
        }
      }

      if (compiled.portableGpu !== undefined) {
        (plugin as { configureRuntime?: (cfg: Record<string, unknown>) => void } | null | undefined)
          ?.configureRuntime?.({ portableGpu: compiled.portableGpu });
      }

      if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
        host?.send({
          kind: 'updateMountedArtifacts',
          artifacts: compiled.mountedArtifacts,
        });
        studio.contexts.stage.in.mountedArtifactsSynced({
          artifacts: compiled.mountedArtifacts,
          merge: false,
        });
      }

      const described = plugin?.describeCompiledPayload?.(compiled.payload, pcPath);
      let describedDocument = false;

      if (described?.document && state.workspace.openProjectId === projectId) {
        describedDocument = true;
        const doc = described.document as BookDocument;
        const scenesCount = Array.isArray(doc.scenes) ? doc.scenes.length : 0;
        const rawScene = sceneIndex ?? state.stage.sceneIndex;
        const clampedScene =
          scenesCount > 0 ? Math.max(0, Math.min(rawScene, scenesCount - 1)) : 0;
        const openProj = selectActiveProject(state);
        studio.group.batch(() => {
          if (syncHoldTransformRoute) {
            studio.contexts.stage.in.holdTransformRouteSynced({
              route: described.routePath ? { projectId, path: described.routePath } : null,
            });
          }
          studio.contexts.stage.in.bookLoaded({
            projectId,
            openProjectId: state.workspace.openProjectId,
            project: openProj
              ? {
                  id: openProj.id,
                  title: openProj.title,
                  defaultLook: openProj.defaultLook,
                  targetId: openProj.targetId,
                  pipeline: openProj.pipeline,
                }
              : null,
            branchId: selectActiveBranch(state).id,
            book: doc,
            sceneIndex: clampedScene,
          });
        });
      } else if (host) {
        const payload =
          attachPcPathToPayload &&
          compiled.payload &&
          typeof compiled.payload === 'object' &&
          !Array.isArray(compiled.payload)
            ? { ...(compiled.payload as Record<string, unknown>), pcPath }
            : compiled.payload;
        host.send({ kind: 'applyPayload', payload });
      }

      if (Array.isArray(compiled.diagnostics)) {
        studio.contexts.stage.in.pcDiagnosticsSynced({
          diagnostics: compiled.diagnostics as PcDiagnosticItem[],
        });
      }

      return { describedDocument };
    },
  };
}
