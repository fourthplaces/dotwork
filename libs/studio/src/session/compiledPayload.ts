import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { CompiledMountArtifact, RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
import type { DotworkEvent } from '../app/events.ts';
import { selectActiveBranch } from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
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
  dispatch: (ev: DotworkEvent) => void;
  /** Optional explicit scene index (e.g. initial project mount); defaults to preserving clamped current scene. */
  sceneIndex?: number;
  /** Attach `pcPath` onto object payloads forwarded via `applyPayload` (used on page switches). */
  attachPcPathToPayload?: boolean;
  /** Sync `stage/holdTransformRouteSynced` when `describeCompiledPayload` describes a document. */
  syncHoldTransformRoute?: boolean;
};

export type CompiledPayloadHydrator = {
  /** Advance and return a monotonic generation token shared across all Studio compile/hydrate callers. */
  nextGen: () => number;
  /** Check whether `gen` is still the latest active compile/hydrate generation. */
  isCurrent: (gen: number) => boolean;
  /** Invalidate any in-flight compile/hydrate requests (e.g. on project or host switch). */
  invalidate: () => number;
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

  return {
    nextGen() {
      latestGen += 1;
      return latestGen;
    },
    isCurrent(gen: number) {
      return gen === latestGen;
    },
    invalidate() {
      latestGen += 1;
      return latestGen;
    },
    apply(opts: ApplyCompiledPayloadOptions) {
      const {
        compiled,
        pcPath,
        projectId,
        plugin,
        host,
        state,
        dispatch,
        sceneIndex,
        attachPcPathToPayload,
        syncHoldTransformRoute,
      } = opts;

      if (compiled.portableGpu !== undefined) {
        (plugin as { configureRuntime?: (cfg: Record<string, unknown>) => void } | null | undefined)
          ?.configureRuntime?.({ portableGpu: compiled.portableGpu });
      }

      if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
        host?.send({
          kind: 'updateMountedArtifacts',
          artifacts: compiled.mountedArtifacts,
        });
        dispatch({
          type: 'stage/mountedArtifactsSynced',
          artifacts: compiled.mountedArtifacts,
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
        if (syncHoldTransformRoute) {
          dispatch({
            type: 'stage/holdTransformRouteSynced',
            route: described.routePath ? { projectId, path: described.routePath } : null,
          });
        }
        dispatch({
          type: 'catalog/bookLoaded',
          projectId,
          branchId: selectActiveBranch(state).id,
          book: doc,
          sceneIndex: clampedScene,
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
        dispatch({
          type: 'stage/pcDiagnosticsSynced',
          diagnostics: compiled.diagnostics as PcDiagnosticItem[],
        });
      }

      return { describedDocument };
    },
  };
}
