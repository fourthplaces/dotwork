// Stage session/Paperclip sync engine — thin `.machine` bridge backed 100% by `stage.machine`
// (`snapshotBoot` + 3 `latest`-fenced Paperclip inspection lanes: `pcInterfaceSync`,
// `pcInspectSync`, `pcStyleMixinSync`). Zero manual `interfaceFetchGen`, `lastEvalKey`,
// `lastStyleMixinKey`, or `disposed` flags.

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveVariantCombo } from '../../app/selectors.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import {
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from '../../session/pcLayerTree.ts';
import type { StudioSessionSnapshot } from '../../session/types.ts';
import { studioStageKernel } from '../../machines/kernels.ts';
import { createStageContext } from '../../machines/contexts/stage.gen.ts';
import { stageIo, type StageAsyncHostPort } from '../../machines/contexts/stage.io.ts';
import { stagePure } from '../../machines/contexts/stage.pure.ts';

export type StageSessionSyncDeps = {
  sessionClient?: DotworkSessionClient | null;
  getFallbackPcPath?: () => string | null;
};

export function buildStageSessionSyncEvent(
  snap: StudioSessionSnapshot,
  endpoint: string,
): Extract<DotworkEvent, { type: 'stage/sessionSynced' }> {
  const rawHistory = snap.history ?? [];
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

  // O(1) slice-reference sentinels so 120Hz `ui/canvasPanned` / 60fps `stage/timelineTicked`
  // never walk `pcTree` or build eval keys.
  let lastEvalSelection: DotworkState['selection'] | null = null;
  let lastEvalPcTree: DotworkState['session']['pcTree'] | undefined = undefined;
  let lastEvalActivePcPath: string | null | undefined = undefined;
  let lastEvalDocVariants: DotworkState['stage']['activeDocVariants'] | null = null;
  let lastEvalPlaytest: DotworkState['stage']['playtest'] | undefined = undefined;
  let lastEvalPcInterface: DotworkState['stage']['pcInterface'] | undefined = undefined;
  let lastEvalViewportWidth: number | null | undefined = undefined;
  let lastEvalSceneIndex = -1;
  let lastEvalHistCursor = -1;
  let lastEvalHistLen = -1;
  let lastMixinSel: DotworkState['stage']['selectedStyleMixin'] | undefined = undefined;
  let lastMixinPcTree: DotworkState['session']['pcTree'] | undefined = undefined;
  let lastMixinActivePcPath: string | null | undefined = undefined;
  let lastMixinDocVariants: DotworkState['stage']['activeDocVariants'] | null = null;
  let lastMixinHistCursor = -1;
  let lastMixinHistLen = -1;

  const stageHost: StageAsyncHostPort = {
    async checkCapabilities() {
      return false;
    },
    async runCutout() {
      return { ok: false, text: '' };
    },
    async runExport() {
      return { ok: false, text: '' };
    },
    async runHistoryOp() {},
    async loadInitialSnapshot() {
      return client.getSnapshot();
    },
    async fetchPcInterface(entry) {
      return client.getPcInterface(entry ?? undefined);
    },
    async inspectPcNode(req) {
      return client.inspectPcNode({
        entry: req.entry,
        virtId: req.virtId,
        activeVariants: req.activeVariants.length > 0 ? [...req.activeVariants] : undefined,
        environment: req.environment ?? undefined,
      });
    },
    async inspectPcStyleMixin(req) {
      return client.inspectPcStyleMixin({
        entry: req.entry ?? undefined,
        file: req.file,
        name: req.name,
        activeVariants: req.activeVariants.length > 0 ? [...req.activeVariants] : undefined,
      });
    },
  };

  const ctx = createStageContext({
    pure: stagePure,
    kernels: { stageKernel: studioStageKernel },
    io: stageIo,
    ports: { stageHost },
    onEvent(ev) {
      if (ev.type === 'loadInitialSnapshot.ok') {
        dispatch(buildStageSessionSyncEvent(ev.snapshot, client.endpoint));
      } else if (ev.type === 'fetchPcInterface.ok') {
        dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: ev.pcInterface });
      } else if (ev.type === 'inspectPcNode.ok') {
        dispatch({
          type: 'stage/pcInspectedSynced',
          pcInspectedNode: ev.pcInspectedNode ?? null,
        });
      } else if (ev.type === 'inspectPcNode.fail') {
        dispatch({ type: 'stage/pcInspectedSynced', pcInspectedNode: null });
      } else if (ev.type === 'inspectPcStyleMixin.ok') {
        dispatch({
          type: 'stage/pcStyleMixinInspectedSynced',
          pcInspectedStyleMixin: ev.pcInspectedStyleMixin ?? null,
        });
      } else if (ev.type === 'inspectPcStyleMixin.fail') {
        dispatch({ type: 'stage/pcStyleMixinInspectedSynced', pcInspectedStyleMixin: null });
      }
    },
  });

  const syncSelectedEval = (state: DotworkState) => {
    const entry =
      state.session.pcTree?.entry ??
      state.session.activePcPath ??
      state.stage.pcInterface?.entry ??
      deps.getFallbackPcPath?.() ??
      null;
    const rawSelectedId = state.selection.focusedEntityId ?? state.selection.entityId ?? null;
    const inspectVirtId = resolveScopedInspectVirtId(
      state.session.pcTree,
      rawSelectedId,
      state.stage.sceneIndex,
      state.selection.selectedRef?.mountPath,
    );
    const resolvedNode =
      inspectVirtId && state.session.pcTree
        ? resolvePcNodeByRuntimeId(state.session.pcTree, inspectVirtId, state.stage.sceneIndex)
        : null;
    const shadowOwnerNode =
      inspectVirtId && inspectVirtId.includes('.') && state.session.pcTree
        ? resolvePcNodeByRuntimeId(
            state.session.pcTree,
            inspectVirtId.split('.')[0]!,
            state.stage.sceneIndex,
          )
        : null;
    const isShadowPath = Boolean(inspectVirtId && inspectVirtId.includes('.') && shadowOwnerNode);
    const existsInTree =
      !inspectVirtId || !state.session.pcTree || Boolean(resolvedNode) || Boolean(shadowOwnerNode);
    const canonicalVirtId = isShadowPath ? inspectVirtId : (resolvedNode?.virtId ?? inspectVirtId);
    if (!entry || !canonicalVirtId || !existsInTree) {
      if (ctx.getSnapshot().pcInspectSyncData.lastEvalKey !== '') {
        ctx.in.pcInspectCleared();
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
    ctx.in.pcInspectRequested({
      evalKey,
      entry,
      virtId: canonicalVirtId,
      activeVariants,
      environment,
    });
  };

  const syncSelectedStyleMixin = (state: DotworkState) => {
    const sel = state.stage.selectedStyleMixin;
    if (!sel) {
      if (ctx.getSnapshot().pcStyleMixinSyncData.lastStyleKey !== '') {
        ctx.in.pcStyleMixinCleared();
        dispatch({ type: 'stage/pcStyleMixinInspectedSynced', pcInspectedStyleMixin: null });
      }
      return;
    }
    const entry =
      state.session.pcTree?.entry ??
      state.session.activePcPath ??
      state.stage.pcInterface?.entry ??
      deps.getFallbackPcPath?.() ??
      null;
    const activeVariants = [
      ...state.stage.activeDocVariants,
      ...(sel.activeVariant ? [sel.activeVariant] : []),
    ];
    const treeRev = state.session.pcTree?.revision ?? 0;
    const histKey = `${state.stage.sessionHistoryCursor}/${state.stage.sessionHistory.length}`;
    const styleKey = `${sel.file}::${sel.name}::${activeVariants.join(',')}::rev=${treeRev}::hist=${histKey}`;
    ctx.in.pcStyleMixinRequested({
      styleKey,
      entry,
      file: sel.file,
      name: sel.name,
      activeVariants,
    });
  };

  const bootState = getState();
  ctx.in.booted({
    hasSessionClient: true,
    initialEntry: bootState.session.activePcPath ?? deps.getFallbackPcPath?.() ?? null,
    initialRev: bootState.session.pcTree?.revision ?? 0,
  });

  return {
    handleEvent(event, state) {
      if (
        event.type === 'session/activePcPathChanged' ||
        event.type === 'session/pcPagesLoaded' ||
        event.type === 'session/pcTreeUpdated'
      ) {
        const entry =
          state.session.activePcPath ??
          state.session.pcTree?.entry ??
          deps.getFallbackPcPath?.() ??
          null;
        const rev = state.session.pcTree?.revision ?? 0;
        if (entry !== ctx.getSnapshot().pcInterfaceSyncData.lastEntry) {
          ctx.in.pcInspectCleared();
        }
        ctx.in.pcInterfaceRequested({ entry, rev });
      }
      if (
        state.selection !== lastEvalSelection ||
        state.session.pcTree !== lastEvalPcTree ||
        state.session.activePcPath !== lastEvalActivePcPath ||
        state.stage.activeDocVariants !== lastEvalDocVariants ||
        state.stage.playtest !== lastEvalPlaytest ||
        state.stage.pcInterface !== lastEvalPcInterface ||
        state.stage.previewViewportWidth !== lastEvalViewportWidth ||
        state.stage.sceneIndex !== lastEvalSceneIndex ||
        state.stage.sessionHistoryCursor !== lastEvalHistCursor ||
        state.stage.sessionHistory.length !== lastEvalHistLen
      ) {
        lastEvalSelection = state.selection;
        lastEvalPcTree = state.session.pcTree;
        lastEvalActivePcPath = state.session.activePcPath;
        lastEvalDocVariants = state.stage.activeDocVariants;
        lastEvalPlaytest = state.stage.playtest;
        lastEvalPcInterface = state.stage.pcInterface;
        lastEvalViewportWidth = state.stage.previewViewportWidth;
        lastEvalSceneIndex = state.stage.sceneIndex;
        lastEvalHistCursor = state.stage.sessionHistoryCursor;
        lastEvalHistLen = state.stage.sessionHistory.length;
        syncSelectedEval(state);
      }
      if (
        state.stage.selectedStyleMixin !== lastMixinSel ||
        state.session.pcTree !== lastMixinPcTree ||
        state.session.activePcPath !== lastMixinActivePcPath ||
        state.stage.activeDocVariants !== lastMixinDocVariants ||
        state.stage.sessionHistoryCursor !== lastMixinHistCursor ||
        state.stage.sessionHistory.length !== lastMixinHistLen
      ) {
        lastMixinSel = state.stage.selectedStyleMixin;
        lastMixinPcTree = state.session.pcTree;
        lastMixinActivePcPath = state.session.activePcPath;
        lastMixinDocVariants = state.stage.activeDocVariants;
        lastMixinHistCursor = state.stage.sessionHistoryCursor;
        lastMixinHistLen = state.stage.sessionHistory.length;
        syncSelectedStyleMixin(state);
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
