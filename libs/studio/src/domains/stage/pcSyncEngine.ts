// Stage session/Paperclip sync engine — owns initial session snapshot hydration
// (`stage/sessionSynced`), Paperclip interface hydration (`stage/pcInterfaceSynced`), and
// live selected-node evaluation (`stage/pcEvaluatedSynced`). Dispatches ONLY `stage/*` events.

import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import { resolvePcNodeByRuntimeId } from '../../session/pcLayerTree.ts';
import type { StudioSessionSnapshot } from '../../session/types.ts';

export type StageSessionSyncDeps = {
  sessionClient?: DotworkSessionClient | null;
  getFallbackPcPath?: () => string | null;
};

export function buildStageSessionSyncEvent(
  snap: StudioSessionSnapshot,
  endpoint: string,
): Extract<DotworkEvent, { type: 'stage/sessionSynced' }> {
  const rawHistory = snap.history ?? [];
  // StageChrome renders index 0 ("Original") itself and maps 1..N to props.history.
  const steps = rawHistory.slice(1).map((h) => ({
    id: h.id,
    label: h.label,
    by: h.by === 'ai' ? ('ai' as const) : ('user' as const),
  }));
  const cursor = typeof snap.historyCursor === 'number' ? snap.historyCursor : steps.length;
  const sources = (snap.sources ?? []).map((src) => {
    const thumbPath =
      src.derived?.find((d) => d.kind === 'cutout')?.path ??
      src.derived?.find((d) => d.kind === 'thumbnail' || d.kind === 'keyframe')?.path ??
      (src.mediaType.startsWith('image/') ? src.embeddedPath : null);
    return {
      id: src.id,
      filename: src.filename,
      thumbUrl:
        endpoint && thumbPath ? `${endpoint}/source-files/${encodeURI(thumbPath)}` : null,
    };
  });
  return {
    type: 'stage/sessionSynced',
    history: steps,
    cursor,
    canUndo: Boolean(snap.canUndo),
    canRedo: Boolean(snap.canRedo),
    sources,
  };
}

export const stageSessionSyncEngine: EngineCreator<
  DotworkState,
  DotworkEvent,
  StageSessionSyncDeps
> = ({ dispatch, getState }, deps) => {
  const client = deps.sessionClient ?? null;
  if (!client) {
    return {};
  }

  let disposed = false;
  let lastInterfaceEntry: string | undefined = undefined;
  let interfaceFetchGen = 0;
  let lastEvalKey = '';

  const logWarn = (label: string, err: unknown) => {
    if (typeof console !== 'undefined' && console.warn) {
      console.warn(`[stageSessionSyncEngine] ${label}`, err);
    }
  };

  const fetchPcInterface = (entry: string | undefined) => {
    if (disposed) return;
    lastInterfaceEntry = entry;
    const gen = ++interfaceFetchGen;
    void client
      .getPcInterface(entry)
      .then((iface) => {
        if (!disposed && gen === interfaceFetchGen) {
          dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
        }
      })
      .catch((err) => logWarn('getPcInterface failed', err));
  };

  const syncSelectedEval = (state: DotworkState) => {
    if (disposed) return;
    const entry =
      state.stage.pcInterface?.entry ??
      state.session.activePcPath ??
      deps.getFallbackPcPath?.() ??
      null;
    const rawSelectedId = state.selection.focusedEntityId ?? state.selection.entityId ?? null;
    if (!entry || !rawSelectedId) {
      if (lastEvalKey !== '') {
        lastEvalKey = '';
        dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: null });
      }
      return;
    }
    const activeVariants = Array.from(
      new Set([
        ...state.stage.activeDocVariants,
        ...(state.stage.playtest?.variants ?? []).filter((v) => v.active).map((v) => v.id),
      ]),
    );
    const treeRev = state.session.pcTree?.revision ?? 0;
    const evalKey = `${entry}::${rawSelectedId}::${activeVariants.join(',')}::rev=${treeRev}`;
    if (evalKey === lastEvalKey) return;
    lastEvalKey = evalKey;

    void client
      .inspectPcNode({
        entry,
        virtId: rawSelectedId,
        activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
      })
      .then((inspected) => {
        if (disposed || lastEvalKey !== evalKey) return;
        if (inspected) {
          dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: inspected });
          return;
        }
        // Graceful fallback to legacy `/pc/eval` if inspecting a non-expanded sourceId
        let selectedId = rawSelectedId;
        const resolvedPcNode = resolvePcNodeByRuntimeId(state.session.pcTree, rawSelectedId);
        if (resolvedPcNode?.sourceId) {
          selectedId = resolvedPcNode.sourceId;
        } else if (resolvedPcNode?.kind === 'insert' && resolvedPcNode.slotDefId) {
          selectedId = resolvedPcNode.slotDefId;
        }
        return client
          .evalPcNode({
            file: entry,
            nodeId: selectedId,
            activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
          })
          .then((evaluated) => {
            if (!disposed && lastEvalKey === evalKey) {
              dispatch({ type: 'stage/pcEvaluatedSynced', pcEvaluatedNode: evaluated });
            }
          });
      })
      .catch((err) => logWarn('inspectPcNode failed', err));
  };

  // Boot: hydrate initial session snapshot and Paperclip interface
  void client
    .getSnapshot()
    .then((snap) => {
      if (!disposed) {
        dispatch(buildStageSessionSyncEvent(snap, client.endpoint));
      }
    })
    .catch((err) => logWarn('getSnapshot failed', err));

  const bootState = getState();
  fetchPcInterface(bootState.session.activePcPath ?? deps.getFallbackPcPath?.() ?? undefined);

  return {
    handleEvent(event, state) {
      if (disposed) return;
      if (event.type === 'session/activePcPathChanged' || event.type === 'session/pcPagesLoaded') {
        const entry = state.session.activePcPath ?? deps.getFallbackPcPath?.() ?? undefined;
        if (entry !== lastInterfaceEntry) {
          lastEvalKey = '';
          fetchPcInterface(entry);
        }
      }
      syncSelectedEval(state);
    },
    dispose() {
      disposed = true;
    },
  };
};
