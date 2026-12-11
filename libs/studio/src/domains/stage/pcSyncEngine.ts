// Stage session/Paperclip sync engine — owns initial session snapshot hydration
// (`stage/sessionSynced`), Paperclip interface hydration (`stage/pcInterfaceSynced`), and
// live selected-node Tier 2 inspection (`stage/pcInspectedSynced`). Dispatches ONLY `stage/*` events.

import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveVariantCombo } from '../../app/selectors.ts';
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
  let lastInterfaceRev = -1;
  let interfaceFetchGen = 0;
  let lastEvalKey = '';
  let lastStyleMixinKey = '';

  const logWarn = (label: string, err: unknown) => {
    if (typeof console !== 'undefined' && console.warn) {
      console.warn(`[stageSessionSyncEngine] ${label}`, err);
    }
  };

  const fetchPcInterface = (entry: string | undefined, rev: number) => {
    if (disposed) return;
    lastInterfaceEntry = entry;
    lastInterfaceRev = rev;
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
      state.session.pcTree?.entry ??
      state.session.activePcPath ??
      state.stage.pcInterface?.entry ??
      deps.getFallbackPcPath?.() ??
      null;
    const rawSelectedId = state.selection.focusedEntityId ?? state.selection.entityId ?? null;
    const inspectVirtId = rawSelectedId
      ? rawSelectedId.includes('::')
        ? rawSelectedId.split('::')[0]!
        : state.selection.selectedRef?.mountPath.length
          ? state.selection.selectedRef.mountPath[0]!
          : rawSelectedId
      : null;
    const resolvedNode =
      inspectVirtId && state.session.pcTree
        ? resolvePcNodeByRuntimeId(state.session.pcTree, inspectVirtId, state.stage.sceneIndex)
        : null;
    // Dotted `virtId`s (`<instId>.<shadowChildId>`) represent deep-selected shadow descendants
    // inside a component instance; allow Tier 2 inspection whenever the owning instance exists in `pcTree`.
    const shadowOwnerNode =
      !resolvedNode && inspectVirtId && inspectVirtId.includes('.') && state.session.pcTree
        ? resolvePcNodeByRuntimeId(
            state.session.pcTree,
            inspectVirtId.split('.')[0]!,
            state.stage.sceneIndex,
          )
        : null;
    const existsInTree =
      !inspectVirtId || !state.session.pcTree || Boolean(resolvedNode) || Boolean(shadowOwnerNode);
    const canonicalVirtId = resolvedNode?.virtId ?? inspectVirtId;
    if (!entry || !canonicalVirtId || !existsInTree) {
      if (lastEvalKey !== '') {
        lastEvalKey = '';
        dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: null });
      }
      return;
    }
    const activeVariants = selectActiveVariantCombo(state);
    const activeTarget = state.stage.pcInterface?.target ?? 'html';
    const hasVariant = (needle: string) =>
      activeVariants.some((v) => v.split(/[.:]/).pop()?.toLowerCase() === needle);
    const viewportWidth =
      typeof state.stage.previewViewportWidth === 'number' && state.stage.previewViewportWidth > 0
        ? state.stage.previewViewportWidth
        : undefined;
    const environment: import('@dotwork/stage-protocol').PcEnvironmentContext = {
      appearance: hasVariant('dark') ? 'dark' : 'light',
      contrast: hasVariant('highcontrast') ? 'increased' : 'standard',
      reducedMotion: hasVariant('reducedmotion'),
      reducedTransparency: hasVariant('reducedtransparency'),
      layoutDirection: hasVariant('rtl') ? 'rtl' : 'ltr',
      deviceClass:
        activeTarget === 'swiftui'
          ? 'iphone'
          : activeTarget === 'compose'
            ? 'android-phone'
            : 'web',
      ...(viewportWidth !== undefined ? { viewportSize: [viewportWidth, 900] as [number, number] } : {}),
    };
    const treeRev = state.session.pcTree?.revision ?? 0;
    const histKey = `${state.stage.sessionHistoryCursor}/${state.stage.sessionHistory.length}`;
    const envKey = [
      environment.appearance,
      environment.contrast,
      environment.reducedMotion ? 'rm' : '',
      environment.reducedTransparency ? 'rt' : '',
      environment.layoutDirection,
      environment.deviceClass,
      viewportWidth ?? '',
    ].join(':');
    const evalKey = `${entry}::${canonicalVirtId}::${activeVariants.join(',')}::env=${envKey}::rev=${treeRev}::hist=${histKey}`;
    if (evalKey === lastEvalKey) return;
    lastEvalKey = evalKey;

    void client
      .inspectPcNode({
        entry,
        virtId: canonicalVirtId,
        activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
        environment,
      })
      .then((inspected) => {
        if (disposed || lastEvalKey !== evalKey) return;
        // Always sync (including `null` on miss/deletion) so deleted nodes never leave a stale Right Panel.
        dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: inspected ?? null });
      })
      .catch((err) => {
        logWarn('inspectPcNode failed', err);
        if (!disposed && lastEvalKey === evalKey) {
          dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: null });
        }
      });
  };

  const syncSelectedStyleMixin = (state: DotworkState) => {
    if (disposed) return;
    const sel = state.stage.selectedStyleMixin;
    if (!sel) {
      if (lastStyleMixinKey !== '') {
        lastStyleMixinKey = '';
        dispatch({ type: 'stage/pcStyleMixinInspectedSynced', pcInspectedStyleMixin: null });
      }
      return;
    }
    const entry =
      state.session.pcTree?.entry ??
      state.session.activePcPath ??
      state.stage.pcInterface?.entry ??
      deps.getFallbackPcPath?.() ??
      undefined;
    const activeVariants = [
      ...state.stage.activeDocVariants,
      ...(sel.activeVariant ? [sel.activeVariant] : []),
    ];
    const treeRev = state.session.pcTree?.revision ?? 0;
    const histKey = `${state.stage.sessionHistoryCursor}/${state.stage.sessionHistory.length}`;
    const styleKey = `${sel.file}::${sel.name}::${activeVariants.join(',')}::rev=${treeRev}::hist=${histKey}`;
    if (styleKey === lastStyleMixinKey) return;
    lastStyleMixinKey = styleKey;

    void client
      .inspectPcStyleMixin({
        entry,
        file: sel.file,
        name: sel.name,
        activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
      })
      .then((inspected) => {
        if (disposed || lastStyleMixinKey !== styleKey) return;
        dispatch({
          type: 'stage/pcStyleMixinInspectedSynced',
          pcInspectedStyleMixin: inspected ?? null,
        });
      })
      .catch((err) => {
        logWarn('inspectPcStyleMixin failed', err);
        if (!disposed && lastStyleMixinKey === styleKey) {
          dispatch({ type: 'stage/pcStyleMixinInspectedSynced', pcInspectedStyleMixin: null });
        }
      });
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
  fetchPcInterface(
    bootState.session.activePcPath ?? deps.getFallbackPcPath?.() ?? undefined,
    bootState.session.pcTree?.revision ?? 0,
  );

  return {
    handleEvent(event, state) {
      if (disposed) return;
      if (
        event.type === 'session/activePcPathChanged' ||
        event.type === 'session/pcPagesLoaded' ||
        event.type === 'session/pcTreeUpdated'
      ) {
        const entry =
          state.session.activePcPath ??
          state.session.pcTree?.entry ??
          deps.getFallbackPcPath?.() ??
          undefined;
        const rev = state.session.pcTree?.revision ?? 0;
        if (entry !== lastInterfaceEntry || (rev > 0 && rev !== lastInterfaceRev)) {
          if (entry !== lastInterfaceEntry) {
            lastEvalKey = '';
          }
          fetchPcInterface(entry, rev);
        }
      }
      syncSelectedEval(state);
      syncSelectedStyleMixin(state);
    },
    dispose() {
      disposed = true;
    },
  };
};
