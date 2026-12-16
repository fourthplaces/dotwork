// Canonical Studio runtime backed 100% by ONE Tinkertank `MachineGroup` + ONE `ContextBus`.
// Zero `cow.ts`, zero `rootReducer`, zero legacy `createMachine`, zero duplicate contexts:
// - Owns exactly ONE instance of each Studio `.machine` context (`studioShell`, `catalog`,
//   `pipeline`, `designer`, `session`, `notes`, `stage`, `selection`, `canvas`).
// - `getState()` assembles a memoized `DotworkState` preserving exact `===` references on
//   every untouched slice for 120Hz pan/zoom performance.
// - `dispatch(event)` runs FIFO-queued inside `group.batch(...)` so multi-context updates
//   commit atomically and React `useSyncExternalStore` subscribers notify once at quiescence.

import {
  boxArea,
  boxIntersectsPoint,
  getScaledPoint,
  normalizedBoxToStage,
} from '@dotwork/particle-host/protocol';
import type { Box, NodeRef, PcEnvironmentContext, Point } from '@dotwork/stage-protocol';
import {
  buildEscapeContext,
  decideEscapeCore,
  type CoreMarqueeHit,
  type CoreSelectionContext,
  type EscapeDecision,
} from '../app/designerCore.ts';
import type { DotworkEvent } from '../app/events.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectActiveVariantCombo,
  selectIsSessionUndoDoc,
} from '../app/selectors.ts';
import type { DotworkState } from '../app/state.ts';
import {
  computeAllFramesUnionBox,
  computeContentBounds,
  type CanvasClampContext,
} from '../domains/canvas/math.ts';
import { createCatalogHostPort, type CatalogHostOptions } from '../domains/catalog/hostPort.ts';
import { createDesignerHostPort, type DesignerHostOptions } from '../domains/designer/hostPort.ts';
import { createNotesHostPort, type NotesHostOptions } from '../domains/notes/hostPort.ts';
import { createPipelineHostPort, type PipelineHostOptions } from '../domains/pipeline/hostPort.ts';
import {
  buildSelectionNodeRef,
  resolveMarqueeSelection,
  resolveSelectAllIds,
  type MarqueeEntityCandidate,
} from '../domains/selection/marquee.ts';
import type { EditingScope } from '../domains/selection/state.ts';
import { createSessionHostPort, type SessionHostOptions } from '../domains/session/hostPort.ts';
import { buildStageSessionSyncEvent } from '../domains/stage/sessionSyncHelper.ts';
import {
  createStageHostBridge,
  createStageHostPort,
  type StageHostBridgeOptions,
} from '../domains/stage/stageHostBridge.ts';
import {
  createStudioShellHostPort,
  readInitialDomAppearance,
  type StudioShellHostOptions,
} from '../domains/store/hostPort.ts';
import { DEFAULT_WORKSPACE_AI_STANDARDS } from '../domains/workspace/state.ts';
import { createCanvasContext } from '../machines/contexts/canvas.gen.ts';
import { canvasPure } from '../machines/contexts/canvas.pure.ts';
import { createCatalogContext } from '../machines/contexts/catalog.gen.ts';
import { catalogIo } from '../machines/contexts/catalog.io.ts';
import { catalogPure } from '../machines/contexts/catalog.pure.ts';
import { createDesignerContext } from '../machines/contexts/designer.gen.ts';
import { designerIo } from '../machines/contexts/designer.io.ts';
import { designerPure } from '../machines/contexts/designer.pure.ts';
import { createNotesContext } from '../machines/contexts/notes.gen.ts';
import { notesIo } from '../machines/contexts/notes.io.ts';
import { notesPure } from '../machines/contexts/notes.pure.ts';
import { createPipelineContext } from '../machines/contexts/pipeline.gen.ts';
import { pipelineIo } from '../machines/contexts/pipeline.io.ts';
import { pipelinePure } from '../machines/contexts/pipeline.pure.ts';
import { createSelectionContext } from '../machines/contexts/selection.gen.ts';
import { selectionPure } from '../machines/contexts/selection.pure.ts';
import { createSessionContext } from '../machines/contexts/session.gen.ts';
import { sessionIo } from '../machines/contexts/session.io.ts';
import { sessionPure } from '../machines/contexts/session.pure.ts';
import { createStageContext } from '../machines/contexts/stage.gen.ts';
import { stageIo } from '../machines/contexts/stage.io.ts';
import { stagePure } from '../machines/contexts/stage.pure.ts';
import { createStudioShellContext } from '../machines/contexts/studioShell.gen.ts';
import { studioShellIo } from '../machines/contexts/studioShell.io.ts';
import { studioShellPure } from '../machines/contexts/studioShell.pure.ts';
import {
  studioCanvasKernel,
  studioDesignerKernel,
  studioNotesKernel,
  studioSelectionKernel,
  studioSessionKernel,
  studioStageKernel,
  studioWorkspaceKernel,
} from '../machines/kernels.ts';
import {
  createMachineGroup,
  realClock,
  type ClockPort,
  type MachineGroup,
} from '../machines/runtime.ts';
import { createHostBridgeObserver, type HostBridgeCallbacks } from '../session/hostBridge.ts';
import {
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, resolveTargetSelectionBox } from '../session/peerSelection.ts';
import { readThreadAnchorTarget } from '../session/roomAnchors.ts';
import { filterDoodleStrokesForDoc, type PcLayerNode, type PcLayerTree } from '../session/types.ts';

export type StampedEvent<E extends { readonly type: string } = DotworkEvent> = E & {
  readonly id: string;
  readonly at: string;
};

export interface StudioRuntimeOptions
  extends CatalogHostOptions,
    PipelineHostOptions,
    StudioShellHostOptions,
    DesignerHostOptions,
    SessionHostOptions,
    NotesHostOptions,
    StageHostBridgeOptions,
    HostBridgeCallbacks {
  readonly clock?: ClockPort;
  readonly ids?: () => string;
  readonly nowIso?: () => string;
  readonly enforceProperties?: boolean;
  readonly maxTraceEvents?: number;
  /** Optional initial seed for embedded Studio startup (applied via explicit `.machine` events). */
  readonly seed?: {
    readonly projects?: DotworkState['workspace']['projects'];
    readonly openProjectId?: string | null;
    readonly leftPanelOpen?: boolean;
    readonly rightPanelOpen?: boolean;
    readonly initialBoardSnapshot?: {
      readonly projectId: string;
      readonly snapshot: DotworkState['stage']['renderBoardsByProject'][string];
    } | null;
    readonly initialPcPath?: string | null;
  };
  /** Optional initial subscriber attached from event #1. */
  readonly listener?: (state: DotworkState, event: StampedEvent<DotworkEvent> | null) => void;
  /** Enable automatic host/HTTP boot probes (AI standards, capabilities, session streams). Default: true when host deps provided. */
  readonly autoStartHostEffects?: boolean;
}

export interface StudioRuntime {
  readonly getState: () => DotworkState;
  readonly dispatch: (event: DotworkEvent) => void;
  readonly subscribe: (
    listener: (state: DotworkState, event: StampedEvent<DotworkEvent> | null) => void,
  ) => () => void;
  readonly dispose: () => void;
  readonly group: MachineGroup;
  readonly contexts: {
    readonly studioShell: ReturnType<typeof createStudioShellContext>;
    readonly catalog: ReturnType<typeof createCatalogContext>;
    readonly pipeline: ReturnType<typeof createPipelineContext>;
    readonly designer: ReturnType<typeof createDesignerContext>;
    readonly session: ReturnType<typeof createSessionContext>;
    readonly notes: ReturnType<typeof createNotesContext>;
    readonly stage: ReturnType<typeof createStageContext>;
    readonly selection: ReturnType<typeof createSelectionContext>;
    readonly canvas: ReturnType<typeof createCanvasContext>;
  };
}

// ── Pure cross-slice projection helpers (read immutable pre-event state only) ──────────

function collectPcSubtreeIds(node: PcLayerNode, out: string[]): void {
  out.push(node.virtId);
  if (node.sourceId && node.sourceId !== node.virtId) out.push(node.sourceId);
  for (const ch of node.children ?? []) collectPcSubtreeIds(ch, out);
}

function collectComponentScopeMembers(
  pcTree: PcLayerTree | null,
  scope: EditingScope | undefined,
): string[] | null {
  if (!scope || scope.kind !== 'component' || !pcTree) return null;
  const compNode = pcTree.nodes.find(
    (n) =>
      n.kind === 'component' &&
      ((scope.componentVirtId && n.virtId === scope.componentVirtId) ||
        (scope.componentSourceId && n.sourceId === scope.componentSourceId) ||
        (scope.componentName && n.label === scope.componentName)),
  );
  if (!compNode) return [];
  const members: string[] = [];
  collectPcSubtreeIds(compNode, members);
  return members;
}

function buildCanonicalAliases(
  state: DotworkState,
  extraIds: readonly (string | null | undefined)[],
): Record<string, string> | undefined {
  const pcTree = state.session.pcTree;
  if (!pcTree) return undefined;
  const sceneIndex = state.stage.sceneIndex;
  const aliases: Record<string, string> = {};
  let hasAny = false;
  const sel = state.selection;
  const allIds: (string | null | undefined)[] = [
    ...sel.entityIds,
    sel.entityId,
    ...(sel.marqueeOrigin?.entityIds ?? []),
    ...extraIds,
  ];
  for (const id of allIds) {
    if (!id || id in aliases) continue;
    const node = resolvePcNodeByRuntimeId(pcTree, id, sceneIndex);
    if (!node) continue;
    if (node.virtId && node.virtId !== id) {
      aliases[id] = node.virtId;
      hasAny = true;
    }
    if (node.sourceId && node.sourceId !== node.virtId && !(node.sourceId in aliases)) {
      aliases[node.sourceId] = node.virtId;
      hasAny = true;
    }
  }
  return hasAny ? aliases : undefined;
}

function collectValidEntityIds(state: DotworkState): string[] | null {
  const pcTree = state.session.pcTree;
  if (pcTree && pcTree.nodes.length > 0) {
    const ids: string[] = [];
    for (const root of pcTree.nodes) collectPcSubtreeIds(root, ids);
    for (const rl of state.stage.runtimeLayers) ids.push(rl.id);
    return ids;
  }
  if (state.stage.entities.length > 0 || state.stage.runtimeLayers.length > 0) {
    const ids = state.stage.entities.map((e) => e.id);
    for (const rl of state.stage.runtimeLayers) ids.push(rl.id);
    return ids;
  }
  return null;
}

function hitTestEntity(state: DotworkState, screenPoint: Point): { id: string; name: string } | null {
  const pid = state.workspace.openProjectId;
  const hidden = new Set(pid ? state.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
  const stagePoint = getScaledPoint(screenPoint, state.canvas.transform);
  const activeFrame =
    state.canvas.frames.length > 0
      ? state.canvas.frames.find((f) => f.id === state.canvas.activeFrameId) ?? state.canvas.frames[0]
      : null;

  const hits: Array<{ id: string; name: string; area: number; isBackdrop: boolean }> = [];
  for (const ent of state.stage.entities) {
    if (hidden.has(ent.id)) continue;
    const normRect = state.stage.rects[ent.id] ?? ent.normRect;
    if (!normRect) continue;
    const stageBox = activeFrame
      ? {
          x: activeFrame.x + normRect.x * activeFrame.width,
          y: activeFrame.y + normRect.y * activeFrame.height,
          width: normRect.width * activeFrame.width,
          height: normRect.height * activeFrame.height,
        }
      : normalizedBoxToStage(normRect, state.canvas.size);
    if (boxIntersectsPoint(stageBox, stagePoint)) {
      const normArea = Math.max(0, normRect.width) * Math.max(0, normRect.height);
      const isAmbientField =
        ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05);
      hits.push({
        id: ent.id,
        name: ent.name,
        area: boxArea(stageBox),
        isBackdrop: isAmbientField,
      });
    }
  }
  if (hits.length === 0) return null;
  hits.sort((a, b) => {
    if (a.isBackdrop !== b.isBackdrop) return a.isBackdrop ? 1 : -1;
    return a.area - b.area;
  });
  const best = hits[0]!;
  return best.isBackdrop ? null : { id: best.id, name: best.name };
}

function buildFlatMarqueeEntities(state: DotworkState): MarqueeEntityCandidate[] {
  if (state.stage.entities.length === 0) return [];
  const pid = state.workspace.openProjectId;
  const hidden = new Set(pid ? state.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
  const out: MarqueeEntityCandidate[] = [];
  for (const ent of state.stage.entities) {
    if (hidden.has(ent.id)) continue;
    const normRect = state.stage.rects[ent.id] ?? ent.normRect;
    if (!normRect) continue;
    const normArea = Math.max(0, normRect.width) * Math.max(0, normRect.height);
    const isBackdrop = Boolean(
      ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05),
    );
    out.push({
      id: ent.id,
      box: normalizedBoxToStage(normRect, state.canvas.size),
      isBackdrop,
    });
  }
  return out;
}

function resolveTargetIdForSelection(state: DotworkState): string {
  const topScope = state.selection.scopeStack[state.selection.scopeStack.length - 1];
  const openProj = state.workspace.projects.find((p) => p.id === state.workspace.openProjectId);
  return state.session.pcTree?.target ?? openProj?.targetId ?? topScope?.targetId ?? 'html';
}

function resolveMarqueeEventHits(
  state: DotworkState,
  event: {
    start: Point;
    current: Point;
    deep: boolean;
    resolvedHits?: ReadonlyArray<{ id: string; ref?: NodeRef | null }>;
  },
): { hits: CoreMarqueeHit[]; fallbackNodeRefs?: Record<string, NodeRef> } {
  if (event.resolvedHits !== undefined) {
    const hits: CoreMarqueeHit[] = [];
    for (const h of event.resolvedHits) {
      if (!h.id) continue;
      hits.push(h.ref ? { id: h.id, ref: h.ref } : { id: h.id });
    }
    return { hits };
  }
  const hitIds = resolveMarqueeSelection({
    start: event.start,
    current: event.current,
    pcTree: state.session.pcTree,
    nodeRects: state.stage.nodeRects,
    rects: state.stage.rects,
    entities: state.session.pcTree ? undefined : buildFlatMarqueeEntities(state),
    scopeStack: state.selection.scopeStack,
    deep: event.deep,
  });
  const hits: CoreMarqueeHit[] = hitIds.map((id) => ({ id }));
  const fallbackNodeRefs: Record<string, NodeRef> = {};
  if (hitIds.length === 1) {
    const singleId = hitIds[0]!;
    const pcNode = resolvePcNodeByRuntimeId(state.session.pcTree, singleId, state.stage.sceneIndex);
    const rectMeta = state.stage.nodeRects[singleId];
    fallbackNodeRefs[singleId] = buildSelectionNodeRef({
      id: singleId,
      pcNode,
      rectMeta,
      targetId: resolveTargetIdForSelection(state),
    });
  }
  return {
    hits,
    fallbackNodeRefs: Object.keys(fallbackNodeRefs).length > 0 ? fallbackNodeRefs : undefined,
  };
}

function buildBatchFallbackRefs(
  state: DotworkState,
  hits: readonly CoreMarqueeHit[],
  baseIds: readonly string[],
): Record<string, NodeRef> | undefined {
  const candidates = new Set<string>([...baseIds, ...hits.map((h) => h.id)]);
  if (candidates.size !== 1) return undefined;
  const singleId = [...candidates][0]!;
  if (hits.some((h) => h.id === singleId && h.ref)) return undefined;
  const pcNode = resolvePcNodeByRuntimeId(state.session.pcTree, singleId, state.stage.sceneIndex);
  const rectMeta = state.stage.nodeRects[singleId];
  return {
    [singleId]: buildSelectionNodeRef({
      id: singleId,
      pcNode,
      rectMeta,
      targetId: resolveTargetIdForSelection(state),
    }),
  };
}

function createCanvasClampCtxBuilder() {
  let lastRects: DotworkState['stage']['rects'] | null = null;
  let lastFrames: DotworkState['canvas']['frames'] | null = null;
  let lastSize: DotworkState['canvas']['size'] | null = null;
  let lastUsesPixel: boolean | null = null;
  let lastBounds: CanvasClampContext['contentBounds'] = null;

  return function buildCanvasClampCtx(state: DotworkState): CanvasClampContext {
    const proj = state.workspace.projects.find((p) => p.id === state.workspace.openProjectId);
    const usesPixelStageRects = !proj || isDomSurfaceProject(proj);
    if (
      state.stage.rects !== lastRects ||
      state.canvas.frames !== lastFrames ||
      state.canvas.size !== lastSize ||
      usesPixelStageRects !== lastUsesPixel
    ) {
      lastRects = state.stage.rects;
      lastFrames = state.canvas.frames;
      lastSize = state.canvas.size;
      lastUsesPixel = usesPixelStageRects;
      lastBounds = computeContentBounds(
        state.stage.rects,
        state.canvas.frames,
        state.canvas.size,
        usesPixelStageRects,
      );
    }
    return {
      contentBounds: lastBounds,
      leftPanelOpen: state.workspace.leftPanelOpen,
      rightPanelOpen: state.workspace.rightPanelOpen,
      leftPanelWidth: state.workspace.leftPanelWidth,
      rightPanelWidth: state.workspace.rightPanelWidth,
    };
  };
}

function resolvePendingFitTargetBox(
  state: DotworkState,
  rects: Record<string, Box>,
): { box: Box | null; preserveLowerZoom: boolean } {
  const pending = state.canvas.pendingFit;
  if (!pending) return { box: null, preserveLowerZoom: false };
  if (state.session.followingPeerId) return { box: null, preserveLowerZoom: false };
  const proj = state.workspace.projects.find((p) => p.id === state.workspace.openProjectId);
  if (proj && !isDomSurfaceProject(proj)) return { box: null, preserveLowerZoom: false };
  if (pending.kind === 'target') {
    const direct = rects[pending.targetId];
    if (direct && direct.width > 0 && direct.height > 0) {
      return { box: direct, preserveLowerZoom: !pending.fitZoom };
    }
    return { box: computeAllFramesUnionBox(rects), preserveLowerZoom: false };
  }
  return { box: computeAllFramesUnionBox(rects), preserveLowerZoom: false };
}

function toStageProjectRef(
  proj: DotworkState['workspace']['projects'][number] | null | undefined,
) {
  if (!proj) return null;
  return {
    id: proj.id,
    title: proj.title,
    defaultLook: proj.defaultLook,
    targetId: proj.targetId,
    pipeline: proj.pipeline,
  };
}

// ── Main Factory: ONE StudioMachineGroup ───────────────────────────────────────────────

export function createStudioRuntime(opts: StudioRuntimeOptions = {}): StudioRuntime {
  const clock = opts.clock ?? realClock;
  let localEventSeq = 0; // @wall-allow: scheduler
  const nextId = opts.ids ?? (() => `ev-${++localEventSeq}`);
  const nowIso = opts.nowIso ?? (() => new Date(clock.now()).toISOString());
  const enforceProperties = opts.enforceProperties ?? false;
  const buildCanvasClampCtx = createCanvasClampCtxBuilder();
  const group = createMachineGroup({
    clock,
    maxTraceEvents: opts.maxTraceEvents ?? 0,
  });
  const bus = group.bus;
  const autoStart = opts.autoStartHostEffects ?? true;
  const enableSelfHostHmr = Boolean(opts.enableSelfHostHmr);
  const pipelineEnabled = Boolean(opts.enabled ?? Boolean(opts.fetchPipeline));
  const hasPipelineFetch = Boolean(opts.fetchPipeline || (pipelineEnabled && typeof globalThis.fetch === 'function'));

  let disposed = false;
  let currentEvent: StampedEvent<DotworkEvent> | null = null;
  const listeners = new Set<(state: DotworkState, event: StampedEvent<DotworkEvent> | null) => void>();
  if (opts.listener) listeners.add(opts.listener);

  // Lazy reference so host ports can read latest assembled DotworkState
  let getStateImpl: () => DotworkState = () => {
    throw new Error('StudioRuntime accessed before initialization');
  };
  let dispatchImpl: (event: DotworkEvent) => void = () => {};

  // Build unified host ports (ONE port per context)
  const domInitial = autoStart ? readInitialDomAppearance() : { theme: 'dark' as const, density: 'default' as const };
  const shellHostBundle = createStudioShellHostPort(opts);
  const catalogHost = createCatalogHostPort(opts);
  const pipelineHost = createPipelineHostPort(opts);
  const designerHost = createDesignerHostPort(() => getStateImpl(), opts);
  const sessionHostBundle = createSessionHostPort(() => getStateImpl(), opts);
  const notesHost = createNotesHostPort(opts);

  // Live StageHost bridge (created after contexts exist; getter used by stageHostPort)
  let stageBridgeRef: ReturnType<typeof createStageHostBridge> | null = null;
  const stageHost = createStageHostPort(
    opts,
    () => stageBridgeRef?.getHostInfo() ?? { host: null, hostGeneration: 0 },
  );

  // ── Instantiate ALL 9 Studio `.machine` contexts (EXACTLY ONE of each!) ──────────────

  const studioShell = createStudioShellContext({
    pure: studioShellPure,
    kernels: { workspaceKernel: studioWorkspaceKernel },
    io: studioShellIo,
    ports: { workspaceHost: shellHostBundle.port },
    group,
    enforceProperties,
    initialData: {
      shell: {
        studioTheme: domInitial.theme,
        studioDensity: domInitial.density,
      },
    },
    onEvent(ev) {
      if (disposed) return;
      if (ev.type === 'hydrateStore.ok') {
        const cur = getStateImpl();
        const openProj = selectActiveProject(cur);
        group.batch(() => {
          studioShell.in.storeHydrated({ customProjects: ev.customProjects });
          stage.in.storeHydrated({
            overridesByProject: ev.overridesByProject,
            renderBoardsByProject: ev.renderBoardsByProject,
            openProjectId: cur.workspace.openProjectId,
            isSessionDoc: selectIsSessionUndoDoc(cur),
          });
          if (ev.notes) {
            notes.in.notesLoaded({
              items: [...ev.notes],
              activeProject: openProj ?? null,
              at: nowIso(),
            });
          }
          if (ev.escalations) {
            designer.in.escalationsLoaded({ items: [...ev.escalations] });
          }
        });
      } else if (ev.type === 'saveEscalation.ok') {
        designer.in.escalationSaved({ item: ev.escalation });
      }
    },
  });

  let prevBookLoadState = 'idle';
  let prevBookRequestKey = '';
  const catalog = createCatalogContext({
    pure: catalogPure,
    io: catalogIo,
    ports: { catalogHost },
    group,
    enforceProperties,
    onEvent(ev, snap) {
      if (disposed) return;
      if (
        snap.bookLoad.state === 'loading' &&
        (prevBookLoadState !== 'loading' || snap.bookLoad.requestKey !== prevBookRequestKey)
      ) {
        dispatchImpl({
          type: 'catalog/bookLoadStarted',
          projectId: snap.bookLoad.projectId,
          branchId: snap.bookLoad.branchId,
          progressText: snap.bookLoad.progressText,
          progressDetail: snap.bookLoad.progressDetail,
          progressValue: snap.bookLoad.progressValue,
        });
      }
      prevBookLoadState = snap.bookLoad.state;
      prevBookRequestKey = snap.bookLoad.state === 'loading' ? snap.bookLoad.requestKey : '';

      if (ev.type === 'loadBook.progress') {
        dispatchImpl({
          type: 'catalog/bookLoadProgress',
          projectId: ev.projectId,
          detail: ev.detail,
          value: ev.value,
        });
      } else if (ev.type === 'loadBook.ok') {
        dispatchImpl({
          type: 'catalog/bookLoaded',
          projectId: ev.projectId,
          branchId: ev.branchId,
          book: ev.book,
          sceneIndex: ev.sceneIndex,
        });
      } else if (ev.type === 'loadBook.fail') {
        dispatchImpl({
          type: 'catalog/bookLoadFailed',
          projectId: ev.projectId,
          said: ev.said,
        });
      } else if (ev.type === 'after:60s' && snap.bookLoad.state === 'failed') {
        dispatchImpl({
          type: 'catalog/bookLoadFailed',
          projectId: snap.bookLoad.projectId,
          said: 'Book load timed out.',
        });
      } else if (ev.type === 'thumbStream.ready') {
        dispatchImpl({
          type: 'catalog/thumbnailReady',
          projectId: ev.projectId,
          url: ev.url,
        });
      }
    },
  });

  const pipeline = createPipelineContext({
    pure: pipelinePure,
    io: pipelineIo,
    ports: { pipelineHost },
    group,
    enforceProperties,
    onEvent(ev) {
      if (disposed) return;
      if (ev.type === 'runRechoreograph.ok') {
        triggerBookLoadIfNeeded(getStateImpl(), true);
      }
    },
  });

  const designer = createDesignerContext({
    pure: designerPure,
    kernels: { designerKernel: studioDesignerKernel },
    io: designerIo,
    ports: { designerHost },
    group,
    enforceProperties,
    onEvent(ev, snap) {
      if (disposed) return;
      if (ev.type === 'executeTurn.ok') {
        const cur = getStateImpl();
        const openProj = selectActiveProject(cur);
        const isSessionDoc = selectIsSessionUndoDoc(cur);
        group.batch(() => {
          if (ev.hostPatch || ev.translatedPatch) {
            stage.in.aiPatchProposed({
              callId: ev.callId,
              projectId: ev.projectId,
              hostGeneration: ev.hostGeneration,
              docRevision: ev.docRevision,
              hostPatch: ev.hostPatch,
              translatedPatch: ev.translatedPatch,
              project: toStageProjectRef(
                cur.workspace.projects.find((p) => p.id === ev.projectId) ?? openProj,
              ),
              paintings: null,
              evId: `ai-patch-${ev.callId}`,
              evAt: nowIso(),
              isSessionDoc,
            });
          }
          notes.in.turnReplyMerged({ noteId: ev.noteId, reply: ev.reply });
          if (ev.callId) studioShell.in.pendingCleared({ callId: ev.callId });
          session.in.turnFinishedDimDoodles();
          const tok = stage.views.docToken();
          designer.in.stageTokenSynced({
            projectId: tok.activeProjectId,
            hostGeneration: tok.hostGeneration,
            docRevision: tok.docRevision,
          });
          if (
            snap.turn.state === 'active.capturingFrames' &&
            snap.turn.isDrained &&
            snap.turn.callId !== ev.callId
          ) {
            studioShell.in.pendingStarted({ callId: snap.turn.callId, what: 'ui/messageSubmitted' });
            notes.in.messageCommitted({
              id: snap.turn.callId,
              projectId: snap.turn.projectId,
              entityId: snap.turn.targetEntityId,
              pinId: snap.turn.pinId,
              isRule: false,
              text: snap.turnData.activeText,
              attachments: [...snap.turnData.activeAttachments],
              clearAttachments: false,
              at: nowIso(),
            });
          }
        });
      } else if (ev.type === 'executeTurn.fail') {
        group.batch(() => {
          if (ev.callId) studioShell.in.pendingFailed({ callId: ev.callId, said: ev.said });
          if (
            snap.turn.state === 'active.capturingFrames' &&
            snap.turn.isDrained &&
            snap.turn.callId !== ev.callId
          ) {
            studioShell.in.pendingStarted({ callId: snap.turn.callId, what: 'ui/messageSubmitted' });
            notes.in.messageCommitted({
              id: snap.turn.callId,
              projectId: snap.turn.projectId,
              entityId: snap.turn.targetEntityId,
              pinId: snap.turn.pinId,
              isRule: false,
              text: snap.turnData.activeText,
              attachments: [...snap.turnData.activeAttachments],
              clearAttachments: false,
              at: nowIso(),
            });
          }
        });
      } else if (ev.type === 'after:180s' && snap.turn.state === 'idle') {
        studioShell.in.noticeShown({ kind: 'error', text: 'Designer turn timed out.' });
      }
    },
  });

  const session = createSessionContext({
    pure: sessionPure,
    kernels: { sessionKernel: studioSessionKernel },
    io: sessionIo,
    ports: { sessionHost: sessionHostBundle.port },
    group,
    enforceProperties,
    onEvent(ev) {
      if (disposed) return;
      if (ev.type === 'refreshPcPages.ok' && ev.entries.length > 0) {
        const openId = getStateImpl().workspace.openProjectId;
        stage.in.pcPagesLoaded({ hasEntries: true, openProjectId: openId });
      } else if (ev.type === 'workspaceChannel.pendingArtboardUpserted') {
        session.in.pendingArtboardUpserted({ id: ev.id, artboard: ev.artboard });
      } else if (ev.type === 'workspaceChannel.pendingArtboardSettled') {
        session.in.pendingArtboardSettled({ id: ev.id });
      } else if (ev.type === 'after:380ms' && 'id' in ev && typeof ev.id === 'string') {
        session.in.pendingArtboardRemoved({ id: ev.id });
      } else if (ev.type === 'after:120s' && 'id' in ev && typeof ev.id === 'string') {
        session.in.pendingArtboardRemoved({ id: ev.id });
      } else if (ev.type === 'workspaceChannel.roomEntryUpdated') {
        notes.in.roomEntryUpdated({ message: ev.message });
        opts.onRoomEntryUpdated?.(ev.message);
      } else if (ev.type === 'workspaceChannel.resyncRequired') {
        opts.onSnapshotRefreshRequested?.();
      }
    },
  });

  const notes = createNotesContext({
    pure: notesPure,
    kernels: { notesKernel: studioNotesKernel },
    io: notesIo,
    ports: { roomHost: notesHost },
    group,
    enforceProperties,
    onEvent(ev) {
      if (disposed) return;
      if (ev.type === 'roomLiveViews.synced') {
        const cur = getStateImpl();
        const projectId = opts.getProjectId?.() ?? cur.workspace.openProjectId ?? '';
        if (projectId) {
          const openProj = selectActiveProject(cur);
          group.batch(() => {
            notes.in.roomSynced({
              projectId,
              threads: [...ev.threads],
              messages: [...ev.messages],
              activeProject: openProj ?? null,
              at: nowIso(),
            });
            session.in.roomThreadsReadCursorsSynced({ threads: [...ev.threads] });
          });
        }
      }
    },
  });

  const stage = createStageContext({
    pure: stagePure,
    kernels: { stageKernel: studioStageKernel },
    io: stageIo,
    ports: { stageHost },
    group,
    enforceProperties,
    onEvent(ev, snap) {
      if (disposed) return;
      if (ev.type === 'runCutout.ok') {
        group.batch(() => {
          stage.in.cutoutAssetsProposed({
            projectId: ev.projectId,
            hostGeneration: ev.hostGeneration,
            maskDataUrl: ev.maskDataUrl,
            cutoutDataUrl: ev.cutoutDataUrl,
          });
          studioShell.in.noticeShown({ kind: 'info', text: ev.text });
        });
      } else if (ev.type === 'runCutout.fail') {
        studioShell.in.noticeShown({ kind: 'error', text: ev.text });
      } else if (ev.type === 'runExport.ok') {
        studioShell.in.noticeShown({ kind: 'info', text: ev.text });
      } else if (ev.type === 'runExport.fail') {
        studioShell.in.noticeShown({ kind: 'error', text: ev.text });
      } else if (ev.type === 'loadInitialSnapshot.ok' && opts.sessionClient) {
        const syncEv = buildStageSessionSyncEvent(ev.snapshot, opts.sessionClient.endpoint);
        stage.in.sessionSynced({
          history: syncEv.history,
          cursor: syncEv.cursor,
          canUndo: syncEv.canUndo,
          canRedo: syncEv.canRedo,
          sources: syncEv.sources,
        });
      }
    },
  });

  const unsubBus = bus.subscribe((fact, payload) => {
    if (disposed) return;
    if (fact === 'stage/cutoutTimedOut') {
      studioShell.in.noticeShown({ kind: 'error', text: 'Vision cutout timed out.' });
    } else if (fact === 'stage/exportTimedOut') {
      studioShell.in.noticeShown({ kind: 'error', text: 'Bundle export timed out.' });
    } else if (fact === 'designer/turnTimedOut') {
      const callId = typeof payload?.callId === 'string' ? payload.callId : '';
      if (callId) {
        studioShell.in.pendingFailed({ callId, said: 'Designer turn timed out.' });
      } else {
        studioShell.in.noticeShown({ kind: 'error', text: 'Designer turn timed out.' });
      }
    }
  });

  const selection = createSelectionContext({
    pure: selectionPure,
    kernels: { designerCoreKernel: studioSelectionKernel },
    group,
    enforceProperties,
  });

  const canvas = createCanvasContext({
    pure: canvasPure,
    kernels: { canvasKernel: studioCanvasKernel },
    group,
    enforceProperties,
  });

  // ── Memoized O(1) DotworkState assembly (exact === identity on untouched slices) ─────

  let lastShellView: ReturnType<typeof studioShell.views.ui> | null = null;
  let lastModalsView: ReturnType<typeof studioShell.views.modalsUi> | null = null;
  let lastSourcesView: ReturnType<typeof studioShell.views.sourcesUi> | null = null;
  let lastStoreView: ReturnType<typeof studioShell.views.storeUi> | null = null;
  let lastPipelineView: ReturnType<typeof pipeline.views.ui> | null = null;
  let lastDesignerView: ReturnType<typeof designer.views.ui> | null = null;
  let lastSelectionView: ReturnType<typeof selection.views.ui> | null = null;
  let lastCanvasView: ReturnType<typeof canvas.views.ui> | null = null;
  let lastSessionView: ReturnType<typeof session.views.slice> | null = null;
  let lastNotesView: ReturnType<typeof notes.views.slice> | null = null;
  let lastStageView: ReturnType<typeof stage.views.slice> | null = null;

  let cachedWorkspace!: DotworkState['workspace'];
  let cachedModals!: DotworkState['modals'];
  let cachedSources!: DotworkState['sources'];
  let cachedStore!: DotworkState['store'];
  let cachedPipeline!: DotworkState['pipeline'];
  let cachedDesigner!: DotworkState['designer'];
  let cachedSelection!: DotworkState['selection'];
  let cachedCanvas!: DotworkState['canvas'];
  let cachedSession!: DotworkState['session'];
  let cachedNotes!: DotworkState['notes'];
  let cachedStage!: DotworkState['stage'];
  let cachedState: DotworkState | null = null;

  function sameViewFields<T extends object>(prev: T | null, next: T): boolean {
    if (!prev) return false;
    if (prev === next) return true;
    const keys = Object.keys(next) as Array<keyof T>;
    for (let i = 0; i < keys.length; i += 1) {
      const k = keys[i]!;
      if (!Object.is(prev[k], next[k])) return false;
    }
    return true;
  }

  function assembleState(): DotworkState {
    let anyChanged = cachedState === null;

    const shellV = studioShell.views.ui();
    if (!sameViewFields(lastShellView, shellV)) {
      lastShellView = shellV;
      cachedWorkspace = {
        screen: shellV.screen,
        projects: shellV.projects as DotworkState['workspace']['projects'],
        thumbnails: shellV.thumbnails as DotworkState['workspace']['thumbnails'],
        openProjectId: shellV.openProjectId,
        leftPanelOpen: shellV.leftPanelOpen,
        rightPanelOpen: shellV.rightPanelOpen,
        leftPanelWidth: shellV.leftPanelWidth,
        rightPanelWidth: shellV.rightPanelWidth,
        viewportWidth: shellV.viewportWidth,
        rightPanelTab: shellV.rightPanelTab,
        designPopover: shellV.designPopover,
        previewMode: shellV.previewMode,
        previewViewport: shellV.previewViewport,
        prePreviewPanels: shellV.prePreviewPanels
          ? cachedWorkspace?.prePreviewPanels &&
            cachedWorkspace.prePreviewPanels.left === shellV.prePreviewPanels.left &&
            cachedWorkspace.prePreviewPanels.right === shellV.prePreviewPanels.right
            ? cachedWorkspace.prePreviewPanels
            : { left: shellV.prePreviewPanels.left, right: shellV.prePreviewPanels.right }
          : null,
        studioTheme: shellV.studioTheme,
        studioDensity: shellV.studioDensity,
        aiStandards:
          cachedWorkspace?.aiStandards &&
          cachedWorkspace.aiStandards.config ===
            (shellV.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS) &&
          cachedWorkspace.aiStandards.tomlSnippet === shellV.aiStandardsToml &&
          cachedWorkspace.aiStandards.saving === shellV.aiStandardsSaving &&
          cachedWorkspace.aiStandards.syncedToDisk === shellV.aiStandardsSynced
            ? cachedWorkspace.aiStandards
            : {
                config: shellV.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS,
                tomlSnippet: shellV.aiStandardsToml,
                saving: shellV.aiStandardsSaving,
                syncedToDisk: shellV.aiStandardsSynced,
              },
        directPromptFocusNonce: shellV.directPromptFocusNonce,
        now: shellV.now,
      };
      anyChanged = true;
    }

    const modalsV = studioShell.views.modalsUi();
    if (!sameViewFields(lastModalsView, modalsV)) {
      lastModalsView = modalsV;
      cachedModals = {
        doodle: modalsV.doodle,
        newProject: modalsV.newProject,
        quickFind: modalsV.quickFind,
        quickFindInitialQuery: modalsV.quickFindInitialQuery,
        shortcuts: modalsV.shortcuts,
      };
      anyChanged = true;
    }

    const sourcesV = studioShell.views.sourcesUi();
    if (!sameViewFields(lastSourcesView, sourcesV)) {
      lastSourcesView = sourcesV;
      cachedSources = { items: sourcesV.items as DotworkState['sources']['items'] };
      anyChanged = true;
    }

    const storeV = studioShell.views.storeUi();
    if (!sameViewFields(lastStoreView, storeV)) {
      lastStoreView = storeV;
      const pending: DotworkState['store']['pending'] = {};
      for (const [k, v] of Object.entries(storeV.pending)) {
        pending[k] = v.label !== null ? { what: v.what, label: v.label } : { what: v.what };
      }
      cachedStore = {
        hydrated: storeV.hydrated,
        pending,
        notice: storeV.notice ? { kind: storeV.notice.kind, text: storeV.notice.text } : null,
      };
      anyChanged = true;
    }

    const pipelineV = pipeline.views.ui();
    if (!sameViewFields(lastPipelineView, pipelineV)) {
      lastPipelineView = pipelineV;
      cachedPipeline = {
        activeStage: pipelineV.activeStage,
        providerStatus: pipelineV.providerStatus,
        playbookEntries: pipelineV.playbookEntries as DotworkState['pipeline']['playbookEntries'],
        layerModesByKey: pipelineV.layerModesByKey as DotworkState['pipeline']['layerModesByKey'],
        reloadNonce: pipelineV.reloadNonce,
        savingLayerId: pipelineV.savingLayerId,
        rechoreographing: pipelineV.rechoreographing,
      };
      anyChanged = true;
    }

    const designerV = designer.views.ui();
    if (!sameViewFields(lastDesignerView, designerV)) {
      lastDesignerView = designerV;
      cachedDesigner = {
        ready: designerV.ready,
        provider: designerV.provider,
        model: designerV.model,
        fastModel: designerV.fastModel,
        availableModels: designerV.availableModels as DotworkState['designer']['availableModels'],
        runSettings: designerV.runSettings,
        responderMode: designerV.responderMode,
        turn:
          designerV.turn.status !== 'idle' && designerV.turn.callId && designerV.turn.projectId
            ? {
                callId: designerV.turn.callId,
                projectId: designerV.turn.projectId,
                targetEntityId: designerV.turn.targetEntityId,
                pinId: designerV.turn.pinId,
                phase: designerV.turn.phase ?? 'drafting',
              }
            : null,
        queuedMessages: designerV.queuedMessages as DotworkState['designer']['queuedMessages'],
        escalations: designerV.escalations as DotworkState['designer']['escalations'],
      };
      anyChanged = true;
    }

    const selV = selection.views.ui();
    if (!sameViewFields(lastSelectionView, selV)) {
      lastSelectionView = selV;
      cachedSelection = {
        entityId: selV.entityId,
        entityIds: selV.entityIds as DotworkState['selection']['entityIds'],
        selectedRef: selV.selectedRef,
        marqueeOrigin: selV.marqueeOrigin,
        scopeStack: selV.scopeStack as DotworkState['selection']['scopeStack'],
        focusedEntityId: selV.focusedEntityId,
        hoveredEntityId: selV.hoveredEntityId,
        pinId: selV.pinId,
        draftPin: selV.draftPin,
      };
      anyChanged = true;
    }

    const cvV = canvas.views.ui();
    if (cvV !== lastCanvasView) {
      const nextSize =
        cachedCanvas?.size &&
        cachedCanvas.size.width === cvV.size.width &&
        cachedCanvas.size.height === cvV.size.height
          ? cachedCanvas.size
          : cvV.size;
      const nextTransform =
        cachedCanvas?.transform &&
        cachedCanvas.transform.x === cvV.transform.x &&
        cachedCanvas.transform.y === cvV.transform.y &&
        cachedCanvas.transform.z === cvV.transform.z
          ? cachedCanvas.transform
          : cvV.transform;
      const nextPendingFit: DotworkState['canvas']['pendingFit'] =
        cvV.pendingFitKind === 'all'
          ? cachedCanvas?.pendingFit?.kind === 'all'
            ? cachedCanvas.pendingFit
            : { kind: 'all' }
          : cvV.pendingFitKind === 'target' && cvV.pendingFitTargetId !== null
            ? cachedCanvas?.pendingFit?.kind === 'target' &&
              cachedCanvas.pendingFit.targetId === cvV.pendingFitTargetId &&
              cachedCanvas.pendingFit.fitZoom === cvV.pendingFitZoom
              ? cachedCanvas.pendingFit
              : { kind: 'target', targetId: cvV.pendingFitTargetId, fitZoom: cvV.pendingFitZoom }
            : null;
      const nextFrames = cvV.frames as DotworkState['canvas']['frames'];
      lastCanvasView = cvV;
      if (
        !cachedCanvas ||
        nextSize !== cachedCanvas.size ||
        cvV.hasMeasuredSize !== cachedCanvas.hasMeasuredSize ||
        nextTransform !== cachedCanvas.transform ||
        nextPendingFit !== cachedCanvas.pendingFit ||
        cvV.placingComment !== cachedCanvas.placingComment ||
        nextFrames !== cachedCanvas.frames ||
        cvV.activeFrameId !== cachedCanvas.activeFrameId
      ) {
        cachedCanvas = {
          size: nextSize,
          hasMeasuredSize: cvV.hasMeasuredSize,
          transform: nextTransform,
          pendingFit: nextPendingFit,
          placingComment: cvV.placingComment,
          frames: nextFrames,
          activeFrameId: cvV.activeFrameId,
        };
        anyChanged = true;
      }
    }

    const sesV = session.views.slice();
    if (!sameViewFields(lastSessionView, sesV)) {
      lastSessionView = sesV;
      cachedSession = {
        staging: sesV.staging,
        pcTree: sesV.pcTree,
        activePcPath: sesV.activePcPath,
        pcPages: sesV.pcPages as DotworkState['session']['pcPages'],
        pcProjectIndex: sesV.pcProjectIndex,
        previewRevision: sesV.previewRevision,
        collaborators: sesV.collaborators as DotworkState['session']['collaborators'],
        followingPeerId: sesV.followingPeerId,
        followMode: sesV.followMode,
        activeBeacon: sesV.activeBeacon,
        attentionNudge: sesV.attentionNudge,
        backStack: sesV.backStack as DotworkState['session']['backStack'],
        mutedSteeringPeers: sesV.mutedSteeringPeers as DotworkState['session']['mutedSteeringPeers'],
        liveAgentSteps: sesV.liveAgentSteps as DotworkState['session']['liveAgentSteps'],
        activeSwarm: sesV.activeSwarm,
        pendingArtboards: sesV.pendingArtboards as DotworkState['session']['pendingArtboards'],
        filmstripFrames: sesV.filmstripFrames as DotworkState['session']['filmstripFrames'],
        filmstripLoading: sesV.filmstripLoading,
        doodleStrokes: sesV.doodleStrokes as DotworkState['session']['doodleStrokes'],
        doodleMode: sesV.doodleMode,
        doodleColor: sesV.doodleColor,
        doodlesDimmed: sesV.doodlesDimmed,
        synthesisProgress: sesV.synthesisProgress,
        readCursorsByThread: sesV.readCursorsByThread as Record<string, Record<string, string>>,
      };
      anyChanged = true;
    }

    const notesV = notes.views.slice();
    if (!sameViewFields(lastNotesView, notesV)) {
      lastNotesView = notesV;
      cachedNotes = {
        items: notesV.items as DotworkState['notes']['items'],
        showCompleted: notesV.showCompleted,
        attachments: notesV.attachments as DotworkState['notes']['attachments'],
      };
      anyChanged = true;
    }

    const stageV = stage.views.slice();
    if (!sameViewFields(lastStageView, stageV)) {
      lastStageView = stageV;
      cachedStage = {
        loading: stageV.loading,
        progressText: stageV.progressText,
        progressDetail: stageV.progressDetail,
        progressValue: stageV.progressValue,
        playing: stageV.playing,
        timelinePlaying: stageV.timelinePlaying,
        timelineTimeSeconds: stageV.timelineTimeSeconds,
        timelineDirection: stageV.timelineDirection,
        activeDockLens: stageV.activeDockLens,
        autoKey: stageV.autoKey,
        selectedTimelineItem: stageV.selectedTimelineItem,
        fps: stageV.fps,
        dotCount: stageV.dotCount,
        sceneIndex: stageV.sceneIndex,
        loadedBranchKey: stageV.loadedBranchKey,
        baseBook: stageV.baseBook,
        runtimePaintings: stageV.runtimePaintings,
        entities: stageV.entities as DotworkState['stage']['entities'],
        rects: stageV.rects as DotworkState['stage']['rects'],
        nodeRects: stageV.nodeRects as DotworkState['stage']['nodeRects'],
        instanceRects: stageV.instanceRects as DotworkState['stage']['instanceRects'],
        colours: stageV.colours as DotworkState['stage']['colours'],
        overridesByProject: stageV.overridesByProject as DotworkState['stage']['overridesByProject'],
        renderBoardsByProject:
          stageV.renderBoardsByProject as DotworkState['stage']['renderBoardsByProject'],
        playtest: stageV.playtest,
        renderInspectorSections:
          stageV.renderInspectorSections as DotworkState['stage']['renderInspectorSections'],
        runtimeLayers: stageV.runtimeLayers as DotworkState['stage']['runtimeLayers'],
        lastCueFlash: stageV.lastCueFlash,
        morphAlpha: stageV.morphAlpha,
        rollMode: stageV.rollMode,
        coreMLAvailable: stageV.coreMLAvailable,
        cutoutBusy: stageV.cutoutBusy,
        hasAuthoring: stageV.hasAuthoring,
        canvases: stageV.canvases as DotworkState['stage']['canvases'],
        activeCanvasId: stageV.activeCanvasId,
        authoringCanUndo: stageV.authoringCanUndo,
        authoringCanRedo: stageV.authoringCanRedo,
        sessionHistory: stageV.sessionHistory as DotworkState['stage']['sessionHistory'],
        sessionHistoryCursor: stageV.sessionHistoryCursor,
        sessionCanUndo: stageV.sessionCanUndo,
        sessionCanRedo: stageV.sessionCanRedo,
        sessionSources: stageV.sessionSources as DotworkState['stage']['sessionSources'],
        pcInterface: stageV.pcInterface,
        pcInspectedNode: stageV.pcInspectedNode,
        selectedStyleMixin: stageV.selectedStyleMixin
          ? cachedStage?.selectedStyleMixin &&
            cachedStage.selectedStyleMixin.file === stageV.selectedStyleMixin.file &&
            cachedStage.selectedStyleMixin.name === stageV.selectedStyleMixin.name &&
            cachedStage.selectedStyleMixin.activeVariant === stageV.selectedStyleMixin.activeVariant
            ? cachedStage.selectedStyleMixin
            : {
                file: stageV.selectedStyleMixin.file,
                name: stageV.selectedStyleMixin.name,
                activeVariant: stageV.selectedStyleMixin.activeVariant,
              }
          : null,
        pcInspectedStyleMixin: stageV.pcInspectedStyleMixin,
        computedByVirtId: stageV.computedByVirtId as DotworkState['stage']['computedByVirtId'],
        computedSelectionRev: stageV.computedSelectionRev,
        pcDiagnostics: stageV.pcDiagnostics as DotworkState['stage']['pcDiagnostics'],
        activeDocVariants: stageV.activeDocVariants as DotworkState['stage']['activeDocVariants'],
        previewViewportWidth: stageV.previewViewportWidth,
        mountedArtifacts: stageV.mountedArtifacts as DotworkState['stage']['mountedArtifacts'],
        liveControlOverrides:
          stageV.liveControlOverrides as DotworkState['stage']['liveControlOverrides'],
        liveControlSeq: stageV.liveControlSeq,
        holdTransformRoute: stageV.holdTransformRoute,
        pendingHoldTransforms:
          stageV.pendingHoldTransforms as DotworkState['stage']['pendingHoldTransforms'],
      };
      anyChanged = true;
    }

    if (anyChanged || !cachedState) {
      cachedState = {
        workspace: cachedWorkspace,
        stage: cachedStage,
        canvas: cachedCanvas,
        selection: cachedSelection,
        notes: cachedNotes,
        sources: cachedSources,
        designer: cachedDesigner,
        store: cachedStore,
        modals: cachedModals,
        pipeline: cachedPipeline,
        session: cachedSession,
      };
    }
    return cachedState;
  }

  getStateImpl = assembleState;

  // ── Apply initial embedded layout seed via explicit `.machine` events ────────────────

  if (opts.seed) {
    group.batch(() => {
      studioShell.in.layoutSeeded({
        projects: opts.seed!.projects ?? [],
        openProjectId: opts.seed!.openProjectId ?? null,
        leftPanelOpen: opts.seed!.leftPanelOpen ?? true,
        rightPanelOpen: opts.seed!.rightPanelOpen ?? true,
      });
      if (opts.seed!.initialBoardSnapshot) {
        stage.in.renderBoardSeeded({
          projectId: opts.seed!.initialBoardSnapshot.projectId,
          snapshot: opts.seed!.initialBoardSnapshot.snapshot,
        });
      }
      if (opts.seed!.initialPcPath) {
        session.in.activePcPathChanged({ path: opts.seed!.initialPcPath });
      }
    });
  }

  // ── Reactive post-commit observers (Catalog, Paperclip inspect, Presence, StageHost) ─

  function triggerBookLoadIfNeeded(state: DotworkState, force = false): void {
    if (!opts.loadBook) return;
    if (state.workspace.screen !== 'workspace') {
      const bookIds = state.workspace.projects
        .filter((p) => p.bookId && !state.workspace.thumbnails[p.id])
        .map((p) => p.id);
      if (bookIds.length > 0) {
        catalog.in.homeEntered({ bookIdsKey: bookIds.join(','), bookIds });
      }
      return;
    }
    catalog.in.workspaceEntered();
    const project = selectActiveProject(state);
    if (!project) return;
    const isSessionDoc = selectIsSessionUndoDoc(state);
    const branch = selectActiveBranch(state);
    const effectiveBranch =
      isSessionDoc && branch.baseKind === 'auto-image'
        ? { id: 'crafted', label: project.title, baseKind: 'crafted', sourceImageUrl: null }
        : {
            id: branch.id,
            label: branch.label,
            baseKind: branch.baseKind,
            sourceImageUrl: branch.sourceImageUrl,
          };
    const key = `${project.id}::${effectiveBranch.id}`;
    const layerModes = state.pipeline.layerModesByKey[key] ?? null;
    const modeSig = layerModes
      ? Object.entries(layerModes)
          .sort(([a], [b]) => a.localeCompare(b))
          .map(([k, v]) => `${k}=${v}`)
          .join(',')
      : '';
    const requestKey = `${key}|modes:${modeSig}|nonce:${state.pipeline.reloadNonce}`;
    if (!force && state.stage.loadedBranchKey === key && state.stage.baseBook && !modeSig) return;
    catalog.in.bookRequested({
      requestKey,
      project,
      branch: effectiveBranch,
      layerModes,
      force,
    });
  }

  // O(1) Paperclip inspection sentinels (zero work on 120Hz canvas pan / 60fps timeline tick)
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

  function syncPaperclipInspection(state: DotworkState, before: DotworkState): void {
    if (!opts.sessionClient) return;
    const entry = state.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null;
    const rev = state.session.pcTree?.revision ?? 0;
    if (
      state.session.activePcPath !== before.session.activePcPath ||
      state.session.pcTree?.revision !== before.session.pcTree?.revision ||
      state.stage.sessionHistoryCursor !== before.stage.sessionHistoryCursor ||
      state.stage.sessionHistory.length !== before.stage.sessionHistory.length
    ) {
      const effectiveRev =
        rev * 100000 +
        state.stage.sessionHistory.length * 100 +
        Math.max(0, state.stage.sessionHistoryCursor);
      stage.in.pcInterfaceRequested({ entry, rev: effectiveRev });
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

      const selectedId = state.selection.focusedEntityId ?? state.selection.entityId ?? null;
      const inspectVirtId = selectedId
        ? resolveScopedInspectVirtId(
            state.session.pcTree,
            selectedId,
            state.stage.sceneIndex,
            state.selection.selectedRef?.mountPath,
          )
        : null;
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
      const virtId = isShadowPath ? inspectVirtId : (resolvedNode?.virtId ?? inspectVirtId);
      const resolvedEntry =
        state.session.pcTree?.entry ??
        state.session.activePcPath ??
        state.stage.pcInterface?.entry ??
        opts.getFallbackPcPath?.() ??
        null;
      if (!virtId || !resolvedEntry || !existsInTree) {
        stage.in.pcInspectCleared();
      } else {
        const activeVariants = selectActiveVariantCombo(state);
        const hasVariant = (needle: string) =>
          activeVariants.some((v) => v.split(/[.:]/).pop()?.toLowerCase() === needle);
        const vpWidth =
          typeof state.stage.previewViewportWidth === 'number' &&
          state.stage.previewViewportWidth > 0
            ? state.stage.previewViewportWidth
            : undefined;
        const activeTarget = state.stage.pcInterface?.target ?? 'html';
        const environment: PcEnvironmentContext = {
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
          ...(vpWidth !== undefined ? { viewportSize: [vpWidth, 900] as [number, number] } : {}),
        };
        const envKey = [
          environment.appearance,
          environment.contrast,
          environment.reducedMotion ? 'rm' : '',
          environment.reducedTransparency ? 'rt' : '',
          environment.layoutDirection,
          environment.deviceClass,
          vpWidth ?? '',
        ].join(':');
        const evalKey = `${resolvedEntry}::${virtId}::${activeVariants.join(',')}::env=${envKey}::rev=${rev}::hist=${state.stage.sessionHistoryCursor}/${state.stage.sessionHistory.length}`;
        stage.in.pcInspectRequested({
          evalKey,
          entry: resolvedEntry,
          virtId,
          activeVariants,
          environment,
        });
      }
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

      const mixin = state.stage.selectedStyleMixin;
      if (!mixin) {
        stage.in.pcStyleMixinCleared();
      } else {
        const activeVariants = selectActiveVariantCombo(state);
        const styleKey = `${entry ?? ''}|${mixin.file}|${mixin.name}|r${rev}|h${state.stage.sessionHistoryCursor}/${state.stage.sessionHistory.length}|v:${activeVariants.join(',')}`;
        stage.in.pcStyleMixinRequested({
          styleKey,
          entry,
          file: mixin.file,
          name: mixin.name,
          activeVariants,
        });
      }
    }
  }

  function syncSessionFollowAndPresence(
    event: DotworkEvent,
    state: DotworkState,
    before: DotworkState,
  ): void {
    if (opts.sessionClient) {
      if (state.session.followingPeerId !== before.session.followingPeerId) {
        session.in.followTargetUpdated({ peerId: state.session.followingPeerId });
      }
      if (
        state.session.followingPeerId !== before.session.followingPeerId ||
        state.session.collaborators !== before.session.collaborators ||
        state.session.activePcPath !== before.session.activePcPath
      ) {
        const peerId = state.session.followingPeerId;
        const peer = peerId
          ? state.session.collaborators.find((p) => p.id === peerId) ?? null
          : null;
        session.in.followPageSwitchEvaluated({
          peerId,
          peerPath: peer?.focus?.activePcPath ?? null,
          activePcPath: state.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
          targetNodeId: peer?.focus?.selectedEntityId ?? null,
        });
      }
      if (opts.buildFocusContext) {
        if (event.type === 'ui/messageSubmitted' || event.type === 'ui/pinSubmitted') {
          session.in.presenceSyncFlushed({ forcePreview: true });
        } else if (
          (event.type === 'ui/canvasPanned' ||
            event.type === 'ui/canvasZoomStepped' ||
            event.type === 'ui/canvasZoomReset' ||
            event.type === 'canvas/transformSet') &&
          state.session.collaborators.length > 0
        ) {
          session.in.presenceSyncScheduled({ forcePreview: false, delayMs: 450 });
        } else if (
          state.selection.entityId !== before.selection.entityId ||
          state.session.activePcPath !== before.session.activePcPath ||
          state.stage.sceneIndex !== before.stage.sceneIndex ||
          state.stage.activeCanvasId !== before.stage.activeCanvasId ||
          state.stage.activeDocVariants !== before.stage.activeDocVariants ||
          event.type === 'stage/loaded' ||
          event.type === 'stage/playtestSynced' ||
          event.type === 'ui/rightTabSelected' ||
          event.type === 'ui/previewToggled' ||
          event.type === 'ui/playToggled' ||
          event.type === 'ui/doodleStrokeCommitted' ||
          event.type === 'ui/doodleStrokeErased' ||
          event.type === 'session/doodleCleared' ||
          event.type === 'ui/pinSelected'
        ) {
          const forcePreview =
            event.type === 'stage/loaded' ||
            state.session.activePcPath !== before.session.activePcPath ||
            state.stage.sceneIndex !== before.stage.sceneIndex;
          const isSelectionOnly =
            state.selection.entityId !== before.selection.entityId && !forcePreview;
          session.in.presenceSyncScheduled({
            forcePreview,
            delayMs: forcePreview ? 260 : isSelectionOnly ? 40 : 160,
          });
        }
      }
    }

    if (
      enableSelfHostHmr &&
      state.stage.activeDocVariants !== before.stage.activeDocVariants
    ) {
      studioShell.in.docVariantsUpdated({ variants: state.stage.activeDocVariants });
    }

    if (
      shellHostBundle.storeEnabled &&
      state.store.hydrated &&
      (state.stage.overridesByProject !== before.stage.overridesByProject ||
        state.stage.renderBoardsByProject !== before.stage.renderBoardsByProject ||
        state.workspace.projects !== before.workspace.projects)
    ) {
      studioShell.in.studioStateDirtied({
        overrides: state.stage.overridesByProject,
        customProjects: state.workspace.projects.filter((p) => p.isCustom),
        renderBoards: state.stage.renderBoardsByProject,
      });
    }
  }

  // ── Create live StageHost bridge & read-only HostBridge observer ─────────────────────

  stageBridgeRef = createStageHostBridge({
    dispatch: (ev) => dispatchImpl(ev),
    getState: assembleState,
    opts,
    onCutoutRequested: (req) => stage.in.cutoutRequested(req),
    onExportRequested: (bundleJson, filename, destination) =>
      stage.in.exportRequested({ bundleJson, filename, destination }),
    onSessionUndoRequested: () => stage.in.sessionUndoRequested(),
    onSessionRedoRequested: () => stage.in.sessionRedoRequested(),
    onSessionHistoryRestoreRequested: (cursor) =>
      stage.in.sessionHistoryRestoreRequested({ cursor }),
  });

  const hostBridgeObserver = createHostBridgeObserver(assembleState(), opts);

  // ── Core typed event router (100% explicit, zero `in command`, zero `cow.ts`) ────────

  function routeStampedEvent(event: StampedEvent<DotworkEvent>, prev: DotworkState): void {
    const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
    const openProj = prev.workspace.projects.find((p) => p.id === prev.workspace.openProjectId) ?? null;
    const isSessionDoc = selectIsSessionUndoDoc(prev);
    const hasLiveAgent = prev.session.collaborators.some((c) => c.kind === 'agent');

    switch (event.type) {
      // ── App / Workspace / Shell ──────────────────────────────────────────────────────
      case 'ui/appOpened': {
        const openedProj = event.projectId
          ? event.projects.find((p) => p.id === event.projectId) ?? null
          : null;
        studioShell.in.appOpened({
          storeEnabled: shellHostBundle.storeEnabled,
          projectId: event.projectId ?? null,
          projects: event.projects,
          now: event.at,
        });
        pipeline.in.appOpened({ enabled: Boolean(pipelineEnabled && hasPipelineFetch) });
        if (opts.sessionStatus) designer.in.appOpened();
        if (openedProj) {
          notes.in.seedEnsured({ project: openedProj, at: event.at });
        }
        return;
      }
      case 'ui/projectOpened': {
        const targetProj = prev.workspace.projects.find((p) => p.id === event.projectId) ?? null;
        studioShell.in.projectOpened({ projectId: event.projectId, now: event.at });
        if (!targetProj && prev.workspace.projects.length > 0) return;
        const nextIsSessionDoc = Boolean(
          targetProj?.pcPath ||
            prev.session.pcPages.length > 0 ||
            prev.stage.sessionHistory.length > 0,
        );
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.projectOpened();
        stage.in.projectOpened({ projectId: event.projectId, isSessionDoc: nextIsSessionDoc });
        if (targetProj) {
          notes.in.seedEnsured({ project: targetProj, at: event.at });
        }
        return;
      }
      case 'ui/homePressed': {
        studioShell.in.homePressed({ now: event.at });
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.homePressed();
        stage.in.homePressed();
        return;
      }
      case 'ui/newProjectSubmitted': {
        const newId = `custom-${event.id}`;
        studioShell.in.newProjectSubmitted({
          id: event.id,
          title: event.title,
          imageDataUrl: event.imageDataUrl ?? null,
          now: event.at,
        });
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.projectOpened();
        stage.in.projectOpened({ projectId: newId, isSessionDoc: false });
        return;
      }
      case 'ui/doodleSaved': {
        studioShell.in.doodleSaved({ callId: event.id });
        notes.in.attachmentAdded({
          id: event.id,
          name: event.title,
          url: event.dataUrl,
          kind: 'image',
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.doodleSaveRequested({
            callId: event.id,
            projectId: prev.workspace.openProjectId,
            title: event.title,
            dataUrl: event.dataUrl,
          });
        }
        return;
      }
      case 'ui/rightTabSelected':
        studioShell.in.rightTabSelected({ tab: event.tab });
        return;
      case 'ui/designPopoverToggled':
        studioShell.in.designPopoverToggled({ popover: event.popover });
        return;
      case 'ui/previewToggled': {
        const nextPreview =
          typeof event.active === 'boolean' ? event.active : !prev.workspace.previewMode;
        studioShell.in.previewToggled({ active: event.active ?? null });
        selection.in.pinDraftDismissed();
        canvas.in.commentModeExited();
        stage.in.previewToggled({ enteringPreview: nextPreview });
        return;
      }
      case 'ui/previewViewportChanged':
        studioShell.in.previewViewportChanged({ viewport: event.viewport });
        return;
      case 'ui/studioThemeSelected':
        studioShell.in.themeSelected({ theme: event.theme });
        return;
      case 'ui/studioDensitySelected':
        studioShell.in.densitySelected({ density: event.density });
        return;
      case 'ui/aiStandardsChanged':
        studioShell.in.aiStandardsChanged({ standards: event.standards });
        return;
      case 'ui/textCopied':
        studioShell.in.textCopied({ text: event.text });
        return;
      case 'ui/focusDirectPromptRequested':
        studioShell.in.focusDirectPromptRequested();
        return;
      case 'ui/panelToggled':
        studioShell.in.panelToggled({ side: event.side });
        return;
      case 'ui/panelResized':
        studioShell.in.panelResized({ side: event.side, width: event.width });
        return;
      case 'ui/panelsAllToggled':
        studioShell.in.panelsAllToggled();
        return;

      // ── Modals ───────────────────────────────────────────────────────────────────────
      case 'ui/modalOpened':
        studioShell.in.modalOpened({ modal: event.modal });
        return;
      case 'ui/modalClosed':
        studioShell.in.modalClosed({ modal: event.modal });
        return;
      case 'ui/shortcutsToggled':
        studioShell.in.shortcutsToggled();
        return;
      case 'ui/quickFindOpened':
        studioShell.in.quickFindOpened({ initialQuery: event.initialQuery ?? '' });
        return;
      case 'ui/quickFindClosed':
        studioShell.in.quickFindClosed();
        return;
      case 'ui/quickFindToggled':
        studioShell.in.quickFindToggled({ initialQuery: event.initialQuery ?? null });
        return;

      // ── Store / Sources ──────────────────────────────────────────────────────────────
      case 'store/hydrated': {
        studioShell.in.storeHydrated({ customProjects: event.customProjects });
        stage.in.storeHydrated({
          overridesByProject: event.overridesByProject,
          renderBoardsByProject: event.renderBoardsByProject ?? null,
          openProjectId: prev.workspace.openProjectId,
          isSessionDoc,
        });
        return;
      }
      case 'store/noticeShown':
        studioShell.in.noticeShown({ kind: event.kind, text: event.text });
        return;

      // ── Catalog ──────────────────────────────────────────────────────────────────────
      case 'catalog/thumbnailReady':
        studioShell.in.thumbnailReady({ projectId: event.projectId, url: event.url });
        return;
      case 'catalog/bookLoadStarted':
        studioShell.in.noticeCleared();
        stage.in.bookLoadStarted({
          progressText: event.progressText,
          progressDetail: event.progressDetail ?? '',
          progressValue: event.progressValue ?? null,
        });
        return;
      case 'catalog/bookLoadProgress':
        stage.in.bookLoadProgress({
          projectId: event.projectId,
          openProjectId: prev.workspace.openProjectId,
          detail: event.detail,
          value: event.value,
        });
        return;
      case 'catalog/bookLoaded':
        stage.in.bookLoaded({
          projectId: event.projectId,
          openProjectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          branchId: event.branchId ?? null,
          book: event.book,
          sceneIndex: event.sceneIndex,
        });
        return;
      case 'catalog/bookLoadFailed':
        stage.in.bookLoadFailed();
        studioShell.in.noticeShown({ kind: 'error', text: event.said });
        return;

      // ── Pipeline ─────────────────────────────────────────────────────────────────────
      case 'ui/pipelineStageSelected':
        pipeline.in.stageSelected({ stage: event.stage });
        return;
      case 'ui/layerRenderModeChanged':
        pipeline.in.layerRenderModeChanged({
          projectId: event.projectId,
          branchId: event.branchId,
          layerId: event.layerId,
          mode: event.mode,
        });
        return;
      case 'ui/playbookLayerSaved':
        pipeline.in.playbookLayerSaved({
          projectTitle: event.projectTitle,
          layerId: event.layerId,
          entry: { id: event.layerId, ...event.entry },
        });
        return;
      case 'ui/layersRechoreographRequested':
        pipeline.in.rechoreographRequested({
          cacheKey: event.cacheKey,
          label: event.label ?? '',
        });
        return;

      // ── Designer ─────────────────────────────────────────────────────────────────────
      case 'ui/swarmSettingsUpdated':
        designer.in.runSettingsPatched({ patch: event.patch });
        return;
      case 'ui/responderModeSelected':
        designer.in.responderModeChanged({ mode: event.mode });
        return;
      case 'ui/messageQueued': {
        const attachments = event.attachments ?? [];
        designer.in.messageQueued({
          id: `queue-${event.id}`,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          attachments,
          queuedAt: event.at,
        });
        notes.in.attachmentsCleared();
        return;
      }
      case 'ui/queuedMessageRemoved':
        designer.in.queuedMessageRemoved({ id: event.queueId });
        return;
      case 'ui/queuedMessageSteered': {
        const attachments = event.attachments ?? [];
        notes.in.messageCommitted({
          id: event.id,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          isRule: false,
          text: event.text,
          attachments,
          clearAttachments: false,
          at: event.at,
        });
        const tok = stage.views.docToken();
        designer.in.queuedMessageSteered({
          callId: event.id,
          at: event.at,
          id: event.queueId,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          attachments,
          hasLiveAgent,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
        });
        return;
      }
      case 'ui/turnCancelled':
        designer.in.turnCancelled();
        session.in.turnCancelled();
        return;
      case 'ui/swarmWorkerCancelled':
        designer.in.swarmWorkerCancelled({ runId: event.runId, workerId: event.workerId });
        return;
      case 'ui/refinementFlagged':
        studioShell.in.pendingStarted({ callId: event.id, what: event.type });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.escalationSaveRequested({
            callId: event.id,
            projectId: event.projectId,
            projectTitle: event.projectTitle,
            entityId: event.entityId,
            title: event.title,
            userRequest: event.userRequest,
            whyBlocked: event.whyBlocked,
          });
        }
        return;
      case 'designer/phaseChanged':
        designer.in.phaseObserved({ callId: event.callId, phase: event.phase });
        return;
      case 'designer/patchProposed':
        stage.in.patchProposed({
          projectId: event.projectId,
          project: toStageProjectRef(
            prev.workspace.projects.find((p) => p.id === event.projectId) ?? openProj,
          ),
          patch: event.patch,
          paintings: event.paintings ?? null,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'designer/turnFinished':
        designer.in.turnSettled({ callId: event.callId, error: null });
        notes.in.turnReplyMerged({ noteId: event.noteId, reply: event.reply });
        studioShell.in.pendingCleared({ callId: event.callId });
        session.in.turnFinishedDimDoodles();
        return;
      case 'designer/turnFailed':
        designer.in.turnSettled({ callId: event.callId, error: event.said });
        studioShell.in.pendingFailed({ callId: event.callId, said: event.said });
        return;

      // ── Notes & Room ─────────────────────────────────────────────────────────────────
      case 'ui/attachmentAdded':
        notes.in.attachmentAdded({
          id: event.id,
          name: event.name,
          url: event.url,
          kind: event.kind ?? null,
        });
        return;
      case 'ui/attachmentRemoved':
        notes.in.attachmentRemoved({ attachmentId: event.attachmentId });
        return;
      case 'ui/pinSubmitted': {
        const pinId = `pin-${event.id}`;
        studioShell.in.pendingStarted({ callId: event.id, what: event.type });
        selection.in.pinDraftDismissed();
        notes.in.pinSubmitted({
          id: event.id,
          projectId: event.projectId,
          entityId: event.entityId,
          x: event.x,
          y: event.y,
          anchor: event.anchor ?? null,
          isRule: event.isRule,
          text: event.text,
          at: event.at,
        });
        if (opts.onRoomCreateThread) {
          notes.in.threadCreateRequested({
            id: pinId,
            anchor: event.anchor ?? null,
            text: event.text,
            messageId: `msg-${event.id}`,
          });
        }
        const tokPin = stage.views.docToken();
        designer.in.turnRequested({
          callId: event.id,
          at: event.at,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId,
          text: event.text,
          anchor: event.anchor ?? null,
          attachments: [],
          hasLiveAgent,
          noteOnly: event.isRule,
          hostGeneration: tokPin.hostGeneration,
          docRevision: tokPin.docRevision,
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.notesPersistRequested({
            callId: event.id,
            notes: notes.views.slice().items.filter((n) => !n.isSeed),
          });
        }
        return;
      }
      case 'ui/messageSubmitted': {
        const attachments = event.attachments ?? [];
        studioShell.in.pendingStarted({ callId: event.id, what: event.type });
        notes.in.messageCommitted({
          id: event.id,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          isRule: event.isRule,
          text: event.text,
          attachments,
          clearAttachments: true,
          at: event.at,
        });
        if (opts.onRoomPostMessage) {
          const activeDoc = prev.session.activePcPath ?? null;
          const visibleDoodles = filterDoodleStrokesForDoc(prev.session.doodleStrokes, activeDoc);
          const messageText =
            !event.pinId && visibleDoodles.length > 0 && !prev.session.doodlesDimmed
              ? `[Canvas sketches attached: ${visibleDoodles.length} stroke${visibleDoodles.length === 1 ? '' : 's'} on ${activeDoc ?? 'active canvas'}]\n\n${event.text}`
              : event.text;
          notes.in.messagePostRequested({
            threadId: event.pinId ?? 'main',
            text: messageText,
            messageId: `msg-${event.id}`,
          });
        }
        const tokMsg = stage.views.docToken();
        designer.in.turnRequested({
          callId: event.id,
          at: event.at,
          projectId: event.projectId,
          entityId: event.entityId,
          pinId: event.pinId,
          text: event.text,
          anchor: null,
          attachments,
          hasLiveAgent,
          noteOnly: false,
          hostGeneration: tokMsg.hostGeneration,
          docRevision: tokMsg.docRevision,
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.notesPersistRequested({
            callId: event.id,
            notes: notes.views.slice().items.filter((n) => !n.isSeed),
          });
        }
        return;
      }
      case 'ui/pinResolved':
        notes.in.pinResolved({ threadId: event.threadId, resolved: event.resolved });
        if (opts.onRoomResolveThread) {
          notes.in.threadResolveRequested({ threadId: event.threadId, resolved: event.resolved });
        }
        return;
      case 'ui/pinCancelRequested':
        if (opts.onRoomCancelThread) {
          notes.in.threadCancelRequested({ threadId: event.threadId });
        }
        return;
      case 'ui/pinRevertRequested':
        if (opts.onRoomRevertTx) {
          notes.in.txRevertRequested({ txId: event.txId, txGroupId: event.txGroupId ?? null });
        }
        return;
      case 'ui/typingChanged':
        notes.in.typingChanged({ threadId: event.threadId, typing: event.typing });
        return;
      case 'ui/promptAnswered':
        notes.in.promptAnswerRequested({
          entryId: event.entryId,
          promptId: event.promptId,
          selectedIds: event.selectedIds ?? null,
          value: event.value ?? null,
          note: event.note ?? null,
        });
        return;
      case 'ui/galleryItemSelected':
        notes.in.gallerySelectRequested({
          entryId: event.entryId,
          galleryId: event.galleryId,
          itemId: event.itemId,
        });
        return;
      case 'ui/entryReacted':
        notes.in.entryReactRequested({ entryId: event.entryId, emoji: event.emoji });
        return;
      case 'ui/threadReadMarked':
        notes.in.threadMarkReadRequested({
          threadId: event.threadId,
          lastEntryId: event.lastEntryId,
        });
        return;
      case 'ui/threadFileUploadRequested':
        notes.in.threadUploadRequested({ threadId: event.threadId, file: event.file });
        return;
      case 'notes/roomSynced':
        notes.in.roomSynced({
          projectId: event.projectId,
          threads: event.threads,
          messages: event.messages,
          activeProject: openProj,
          at: event.at,
        });
        session.in.roomThreadsReadCursorsSynced({ threads: event.threads });
        return;
      case 'notes/chatDeltaReceived':
        notes.in.chatDeltaReceived({
          projectId: prev.workspace.openProjectId,
          turnId: event.turnId,
          threadId: event.threadId ?? null,
          text: event.text,
          streaming: event.streaming,
          at: event.at,
        });
        return;
      case 'ui/variationPicked': {
        const note = prev.notes.items.find((n) => n.id === event.noteId);
        const reply = note?.replies.find((r) => r.id === event.replyId);
        const choice = reply?.choices?.find((c) => c.id === event.choiceId);
        notes.in.variationPicked({
          noteId: event.noteId,
          replyId: event.replyId,
          choiceId: event.choiceId,
          isCraftedCanvas: Boolean(openProj?.pipeline?.canvas),
        });
        selection.in.selectionReset();
        stage.in.variationPicked({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          choiceId: event.choiceId,
          choiceUrl: event.choiceUrl ?? choice?.url ?? null,
          choiceLabel: event.choiceLabel ?? choice?.label ?? null,
          isSessionDoc,
        });
        return;
      }

      // ── Selection ────────────────────────────────────────────────────────────────────
      case 'ui/scopePushed': {
        const inspectedArgs =
          prev.stage.pcInspectedNode?.args &&
          Object.keys(prev.stage.pcInspectedNode.args).length > 0
            ? { ...prev.stage.pcInspectedNode.args }
            : null;
        selection.in.scopePushed({ scope: event.scope, inspectedMountArgs: inspectedArgs });
        return;
      }
      case 'ui/componentScopeEntered':
        selection.in.componentScopeEntered({ root: event.root ?? null, scope: event.scope });
        return;
      case 'ui/componentScopeViewModeChanged':
        selection.in.componentScopeViewModeChanged({ viewMode: event.viewMode });
        return;
      case 'ui/componentVariantToggled':
        selection.in.componentVariantToggled({
          name: event.name,
          exclusiveGroupStates: event.exclusiveGroupStates ?? null,
          stack: Boolean(event.stack),
        });
        return;
      case 'ui/componentVariantsReset':
        selection.in.componentVariantsReset();
        return;
      case 'ui/scopePopped':
        selection.in.scopePopped();
        return;
      case 'ui/scopeReset':
        selection.in.scopeReset({ root: event.root ?? null });
        return;
      case 'ui/scopeRemapped':
        selection.in.scopeRemapped({
          idRemap: event.idRemap,
          validVirtIds: event.validVirtIds ?? null,
        });
        stage.in.scopeRemapped({ idRemap: event.idRemap });
        return;
      case 'ui/entityHovered':
        selection.in.entityHovered({ entityId: event.entityId });
        return;
      case 'ui/entitySelected': {
        const resolvedId =
          event.entityId ?? (event.ref ? (event.ref.virtId ?? event.ref.runtimeId) : null);
        const canonicalAliases = buildCanonicalAliases(prev, [resolvedId]);
        const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, topScope);
        const ctx: CoreSelectionContext | null =
          canonicalAliases || componentScopeMembers !== null
            ? { canonicalAliases, componentScopeMembers }
            : null;
        selection.in.entitySelected({
          entityId: resolvedId,
          ref: event.ref ?? null,
          mode: event.mode ?? 'replace',
          ctx,
        });
        stage.in.entitySelected({
          hasTarget: Boolean(event.entityId || event.ref),
          mode: event.mode ?? 'replace',
        });
        return;
      }
      case 'ui/marqueeStarted': {
        const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, event);
        const baseIds =
          prev.selection.entityIds.length > 0
            ? prev.selection.entityIds
            : prev.selection.entityId
              ? [prev.selection.entityId]
              : [];
        const mergedFallback =
          fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, event.additive ? baseIds : []);
        selection.in.marqueeStarted({
          additive: event.additive,
          hits,
          ctx: {
            canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
            componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
            fallbackNodeRefs: mergedFallback,
          },
        });
        return;
      }
      case 'ui/marqueeUpdated': {
        const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, event);
        const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
        const mergedFallback =
          fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, event.additive ? baseIds : []);
        selection.in.marqueeUpdated({
          additive: event.additive,
          hits,
          ctx: {
            canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
            componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
            fallbackNodeRefs: mergedFallback,
          },
        });
        return;
      }
      case 'ui/marqueeCommitted': {
        const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, event);
        const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
        const mergedFallback =
          fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, event.additive ? baseIds : []);
        selection.in.marqueeCommitted({
          additive: event.additive,
          hits,
          ctx: {
            canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
            componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
            fallbackNodeRefs: mergedFallback,
          },
        });
        return;
      }
      case 'ui/marqueeCancelled':
        selection.in.marqueeCancelled({ validEntityIds: collectValidEntityIds(prev) });
        return;
      case 'ui/selectAllRequested': {
        const currentIds =
          prev.selection.entityIds.length > 0
            ? prev.selection.entityIds
            : prev.selection.entityId
              ? [prev.selection.entityId]
              : [];
        const pid = prev.workspace.openProjectId;
        const hidden = new Set(pid ? prev.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
        const ids = resolveSelectAllIds({
          pcTree: prev.session.pcTree,
          selectedEntityIds: currentIds,
          scopeStack: prev.selection.scopeStack,
          entities: prev.session.pcTree
            ? undefined
            : prev.stage.entities.map((e) => ({
                id: e.id,
                hidden: hidden.has(e.id),
                isBackdrop: e.isBackdrop,
              })),
        });
        const hits: CoreMarqueeHit[] = ids.map((id) => ({ id }));
        selection.in.batchSelected({
          additive: false,
          hits,
          ctx: {
            canonicalAliases: buildCanonicalAliases(prev, ids),
            componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
            fallbackNodeRefs: buildBatchFallbackRefs(prev, hits, []),
          },
        });
        return;
      }
      case 'ui/entitySelectionRemoved': {
        const canonicalAliases = buildCanonicalAliases(prev, [event.entityId]);
        selection.in.entitySelectionRemoved({
          entityId: event.entityId,
          ctx: canonicalAliases ? { canonicalAliases } : null,
        });
        return;
      }
      case 'ui/canvasSelected':
        selection.in.canvasSelected();
        canvas.in.frameSelected({ frameId: event.canvasId });
        stage.in.canvasSelected();
        return;
      case 'ui/entityFocusToggled':
        selection.in.entityFocusToggled({
          entityId: event.entityId,
          preserveSelection: Boolean(event.preserveSelection),
        });
        return;
      case 'ui/entityFocusExited':
        selection.in.entityFocusExited();
        return;
      case 'ui/entityIsolateStarted':
        selection.in.entityIsolateStarted();
        return;
      case 'ui/entityIsolateEnded':
        selection.in.entityIsolateEnded();
        return;
      case 'ui/entityDeleted': {
        const canonicalAliases = buildCanonicalAliases(prev, [event.entityId]);
        selection.in.entityDeleted({
          entityId: event.entityId,
          ctx: canonicalAliases ? { canonicalAliases } : null,
        });
        stage.in.entityDeleted({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          entityId: event.entityId,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      }
      case 'ui/pinSelected': {
        const pin = event.pinId ? prev.notes.items.find((n) => n.id === event.pinId) : null;
        const targetEntityId =
          pin?.entityId ?? readThreadAnchorTarget(pin?.anchor)?.entityId ?? null;
        selection.in.pinSelected({ pinId: event.pinId, targetEntityId });
        return;
      }
      case 'ui/commentModeToggled': {
        if (prev.canvas.placingComment) selection.in.pinDraftDismissed();
        canvas.in.commentModeToggled({ active: null });
        session.in.doodleModeChanged({ mode: 'off' });
        return;
      }
      case 'ui/draftPinDismissed':
        selection.in.pinDraftDismissed();
        return;
      case 'ui/canvasClicked': {
        const activeTransform = prev.workspace.previewMode
          ? { x: 0, y: 0, z: 1 }
          : prev.canvas.transform;
        const stagePoint = getScaledPoint(event.point, activeTransform);
        const nx = Math.max(
          0.03,
          Math.min(0.97, stagePoint.x / Math.max(1, prev.canvas.size.width)),
        );
        const ny = Math.max(
          0.08,
          Math.min(0.92, stagePoint.y / Math.max(1, prev.canvas.size.height)),
        );
        const hit = hitTestEntity(prev, event.point);

        if (prev.canvas.placingComment) {
          const hitTarget = event.hitTarget ?? null;
          const selectedVirtualLayer =
            prev.selection.entityId &&
            prev.stage.runtimeLayers.some((l) => l.id === prev.selection.entityId)
              ? prev.selection.entityId
              : null;
          const entityId =
            hitTarget?.ref?.virtId ??
            hitTarget?.ref?.runtimeId ??
            hitTarget?.entityId ??
            hit?.id ??
            (event.hitTarget === undefined ? selectedVirtualLayer : null);
          const pcNode = entityId
            ? resolvePcNodeByRuntimeId(prev.session.pcTree, entityId, prev.stage.sceneIndex)
            : null;
          const entityName = entityId
            ? hitTarget?.label ??
              prev.stage.entities.find((e) => e.id === entityId)?.name ??
              prev.stage.runtimeLayers.find((l) => l.id === entityId)?.name ??
              pcNode?.label ??
              entityId
            : null;
          const sourceId = hitTarget?.ref?.sourceId ?? pcNode?.sourceId ?? null;
          const sourceFile = hitTarget?.ref?.sourceFile ?? pcNode?.sourceFile ?? null;
          const targetBox =
            hitTarget?.box ?? (entityId ? prev.stage.rects[entityId] ?? null : null);
          selection.in.pinDraftStarted({
            draftPin: {
              x: nx,
              y: ny,
              worldX: stagePoint.x,
              worldY: stagePoint.y,
              entityId,
              entityName,
              sourceId,
              sourceFile,
              targetRef: hitTarget?.ref ?? null,
              targetBox,
            },
            entityId,
            selectedRef: hitTarget?.ref ?? null,
          });
          return;
        }
        if (prev.selection.draftPin) {
          selection.in.pinDraftDismissed();
          return;
        }
        if (prev.selection.pinId) {
          selection.in.pinClosed();
          return;
        }
        if (hit) {
          if (event.shiftKey) {
            const canonicalAliases = buildCanonicalAliases(prev, [hit.id]);
            const componentScopeMembers =
              topScope?.kind === 'component'
                ? topScope.liveInstanceEntityId
                  ? [topScope.liveInstanceEntityId]
                  : []
                : null;
            selection.in.entitySelected({
              entityId: hit.id,
              ref: null,
              mode: 'toggle',
              ctx: { canonicalAliases, componentScopeMembers },
            });
            return;
          }
          if (
            topScope?.kind === 'component' &&
            topScope.liveInstanceEntityId &&
            hit.id === topScope.liveInstanceEntityId
          ) {
            selection.in.componentLiveInstanceClicked({
              entityId: topScope.componentVirtId ?? prev.selection.entityId,
            });
            return;
          }
          const componentScopeMembers =
            topScope?.kind === 'component'
              ? topScope.liveInstanceEntityId
                ? [topScope.liveInstanceEntityId]
                : []
              : null;
          selection.in.entitySelected({
            entityId: hit.id,
            ref: null,
            mode: 'replace',
            ctx: componentScopeMembers !== null ? { componentScopeMembers } : null,
          });
          return;
        }
        if (event.shiftKey) return;
        selection.in.entitySelected({ entityId: null, ref: null, mode: 'replace', ctx: null });
        return;
      }
      case 'ui/scopeBackPressed':
        selection.in.unwindRequested();
        return;

      // ── Canvas ───────────────────────────────────────────────────────────────────────
      case 'ui/canvasResized': {
        const nextWidth = event.viewportWidth ?? event.size.width;
        studioShell.in.canvasResized({ width: nextWidth });
        const afterShell = studioShell.views.ui();
        const validSize = event.size.width > 0 && event.size.height > 0;
        const { box: fitBox, preserveLowerZoom } =
          validSize && prev.canvas.pendingFit
            ? resolvePendingFitTargetBox(prev, prev.stage.rects)
            : { box: null, preserveLowerZoom: false };
        canvas.in.canvasResized({
          width: event.size.width,
          height: event.size.height,
          fitBox,
          preserveLowerZoom,
          leftOpen: afterShell.leftPanelOpen,
          rightOpen: afterShell.rightPanelOpen,
          leftWidth: afterShell.leftPanelWidth,
          rightWidth: afterShell.rightPanelWidth,
        });
        return;
      }
      case 'ui/canvasAutoFitRequested': {
        const target = event.target ?? { kind: 'all' as const };
        if (target.kind === 'target') {
          canvas.in.fitTargetArmed({ targetId: target.targetId, fitZoom: target.fitZoom });
        } else {
          canvas.in.fitAllArmed();
        }
        return;
      }
      case 'ui/canvasMoved':
        canvas.in.frameMoved({ frameId: event.canvasId, x: event.x, y: event.y });
        return;
      case 'ui/canvasPanned':
        canvas.in.canvasPanned({
          dx: event.delta.x,
          dy: event.delta.y,
          mouseX: event.mousePosition.x,
          mouseY: event.mousePosition.y,
          zoomFactor: event.zoomFactor ?? null,
          zoomGesture: Boolean(event.metaKey || event.ctrlKey),
          clampCtx: buildCanvasClampCtx(prev),
        });
        if (prev.session.followMode.kind !== 'off') {
          session.in.followYielded();
        }
        return;
      case 'ui/canvasZoomStepped':
        canvas.in.canvasZoomStepped({
          direction: event.direction,
          centerX: null,
          centerY: null,
          clampCtx: buildCanvasClampCtx(prev),
        });
        return;
      case 'ui/canvasZoomReset': {
        const allFramesBox =
          openProj && isDomSurfaceProject(openProj)
            ? computeAllFramesUnionBox(prev.stage.rects)
            : null;
        canvas.in.canvasZoomReset({
          allFramesBox,
          leftOpen: prev.workspace.leftPanelOpen,
          rightOpen: prev.workspace.rightPanelOpen,
          leftWidth: prev.workspace.leftPanelWidth,
          rightWidth: prev.workspace.rightPanelWidth,
        });
        if (prev.session.followMode.kind !== 'off') {
          session.in.followYielded();
        }
        return;
      }
      case 'ui/canvasCenterBox':
        canvas.in.canvasCenterBox({
          box: event.box,
          fitZoom: Boolean(event.fitZoom),
          leftOpen: prev.workspace.leftPanelOpen,
          rightOpen: prev.workspace.rightPanelOpen,
          leftWidth: prev.workspace.leftPanelWidth,
          rightWidth: prev.workspace.rightPanelWidth,
        });
        return;
      case 'canvas/transformSet':
        canvas.in.transformSet({
          x: event.transform.x,
          y: event.transform.y,
          z: event.transform.z,
          clampCtx: buildCanvasClampCtx(prev),
        });
        return;
      case 'canvas/targetFocused': {
        const resolved = resolveTargetSelectionBox({
          rawTarget: event.targetId,
          rects: prev.stage.rects,
          instanceRects: prev.stage.instanceRects,
          instanceIndex: event.instanceIndex,
          pcInterface: prev.stage.pcInterface,
          entities: prev.stage.entities,
          isSurfaceEngine: isDomSurfaceProject(openProj),
          stageSize: prev.canvas.size,
        });
        if (resolved) {
          if (event.select !== false && resolved.entityId) {
            const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, topScope);
            selection.in.targetFocusedSelected({
              entityId: resolved.entityId,
              ctx: componentScopeMembers !== null ? { componentScopeMembers } : null,
            });
          }
          canvas.in.targetFocused({
            box: resolved.box,
            leftOpen: prev.workspace.leftPanelOpen,
            rightOpen: prev.workspace.rightPanelOpen,
            leftWidth: prev.workspace.leftPanelWidth,
            rightWidth: prev.workspace.rightPanelWidth,
          });
        }
        return;
      }

      // ── Session & Attention & Doodle ─────────────────────────────────────────────────
      case 'session/stagingUpdated':
        session.in.stagingUpdated({ staging: event.staging });
        return;
      case 'session/stagingPreviewChanged':
        session.in.stagingPreviewChanged({ previewingId: event.previewingId });
        return;
      case 'session/stagingCleared':
        session.in.stagingCleared();
        return;
      case 'session/collaboratorsUpdated':
        session.in.collaboratorsUpdated({ collaborators: event.collaborators });
        return;
      case 'session/followPeerToggled':
        if (event.peerId) {
          session.in.followPeerToggled({ peerId: event.peerId });
        } else {
          session.in.followEscaped();
        }
        canvas.in.fitCleared();
        return;
      case 'session/autoFollowToggled':
        session.in.autoFollowToggled();
        return;
      case 'session/followResumed':
        session.in.followResumed();
        canvas.in.fitCleared();
        return;
      case 'session/followModeUpdated':
        session.in.followModeUpdated({ mode: event.mode });
        return;
      case 'session/attentionBeaconSet':
        session.in.attentionBeaconSet({ beacon: event.beacon });
        return;
      case 'session/attentionNudgeSet':
        session.in.attentionNudgeSet({ nudge: event.nudge });
        return;
      case 'session/backSnapshotPushed':
        session.in.backSnapshotPushed({ snapshot: event.snapshot });
        return;
      case 'session/backSnapshotPopped':
        session.in.backSnapshotPopped();
        return;
      case 'session/steeringPeerMuted':
        session.in.steeringPeerMuted({ peerId: event.peerId });
        return;
      case 'session/agentStepReceived':
        session.in.agentStepReceived({ step: event.step });
        return;
      case 'session/agentStepsCleared':
        session.in.agentStepsCleared();
        return;
      case 'session/swarmStarted':
        session.in.swarmStarted({ runId: event.runId, mode: event.mode });
        return;
      case 'session/swarmWorkerUpdated':
        session.in.swarmWorkerUpdated({ runId: event.runId, worker: event.worker });
        return;
      case 'session/swarmFinished':
        session.in.swarmFinished({ runId: event.runId });
        return;
      case 'session/pendingArtboardUpserted':
        session.in.pendingArtboardUpserted({ id: event.artboard.id, artboard: event.artboard });
        return;
      case 'session/pendingArtboardSettled':
        session.in.pendingArtboardSettled({ id: event.id });
        return;
      case 'session/pendingArtboardRemoved':
        session.in.pendingArtboardRemoved({ id: event.id });
        return;
      case 'ui/filmstripCaptureStarted':
        session.in.filmstripCaptureStarted();
        return;
      case 'session/filmstripCaptured':
        session.in.filmstripCaptured({ frames: event.frames });
        return;
      case 'ui/filmstripCleared':
        session.in.filmstripCleared();
        return;
      case 'session/pcTreeUpdated':
        session.in.pcTreeUpdated({ tree: event.tree });
        return;
      case 'session/activePcPathChanged':
        session.in.activePcPathChanged({ path: event.path });
        selection.in.activePathReset();
        stage.in.activePcPathChanged({ path: event.path, openProjectId: prev.workspace.openProjectId });
        return;
      case 'session/pcPagesLoaded':
        session.in.pcPagesLoaded({ entries: event.entries, index: event.index });
        stage.in.pcPagesLoaded({
          hasEntries: event.entries.length > 0,
          openProjectId: prev.workspace.openProjectId,
        });
        return;
      case 'session/pcPagesRefreshRequested':
        session.in.pcPagesRefreshRequested();
        return;
      case 'session/previewRevisionBumped':
        session.in.previewRevisionBumped();
        if (sessionHostBundle.hasClient) {
          session.in.pcPagesRefreshRequested();
        }
        return;
      case 'session/doodleStrokeUpserted':
        session.in.doodleStrokeUpserted({ stroke: event.stroke });
        return;
      case 'session/doodleCleared':
        session.in.doodleCleared({ docPath: event.docPath ?? null });
        return;
      case 'ui/doodleModeChanged':
        session.in.doodleModeChanged({ mode: event.mode });
        if (event.mode !== 'off') canvas.in.commentModeExited();
        stage.in.doodleModeChanged({ mode: event.mode });
        return;
      case 'ui/doodleColorChanged':
        session.in.doodleColorChanged({ color: event.color });
        return;
      case 'ui/doodlesDimmedToggled':
        session.in.doodlesDimmedToggled({ dimmed: event.dimmed ?? null });
        return;
      case 'ui/doodleLiveStrokeUpdated':
        notes.in.doodleLiveStrokeUpdated({ stroke: event.stroke });
        return;
      case 'ui/doodleStrokeCommitted':
        notes.in.doodleStrokeCommitRequested({
          kind: event.kind,
          points: event.points,
          pointTimesMs: event.pointTimesMs ?? null,
          durationMs: event.durationMs ?? null,
          targetId: event.targetId ?? null,
          targetLabel: event.targetLabel ?? null,
          color: event.color ?? null,
          width: event.width ?? null,
          docPath: event.docPath ?? prev.session.activePcPath ?? null,
        });
        return;
      case 'ui/doodleUndoRequested': {
        const activeDoc = prev.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null;
        const visible = filterDoodleStrokesForDoc(prev.session.doodleStrokes, activeDoc);
        const lastStroke = visible[visible.length - 1];
        if (lastStroke) {
          notes.in.doodleEraseRequested({ strokeId: lastStroke.id });
        }
        return;
      }
      case 'ui/doodleClearRequested':
        notes.in.doodleClearRequested({
          docPath: prev.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
        });
        return;
      case 'session/synthesisProgressReceived':
        if (event.progress === null) {
          session.in.synthesisProgressCleared();
        } else {
          session.in.synthesisProgressReceived({ progress: event.progress });
        }
        return;
      case 'session/synthesisProgressCleared':
        session.in.synthesisProgressCleared();
        return;
      case 'session/workspaceCommitted':
        session.in.workspaceCommitted();
        return;
      case 'session/readCursorsUpdated':
        session.in.readCursorsUpdated({ threadId: event.threadId, cursors: event.cursors });
        return;

      // ── Stage ────────────────────────────────────────────────────────────────────────
      case 'stage/loadProgress':
        stage.in.stageLoadProgress({ detail: event.detail, value: event.value });
        return;
      case 'stage/loaded':
        stage.in.stageLoaded({
          sceneIndex: event.sceneIndex,
          entities: event.entities,
          rects: event.rects,
          palette: event.palette,
          dotCount: event.dotCount,
        });
        studioShell.in.noticeCleared();
        return;
      case 'stage/loadFailed':
        stage.in.stageLoadFailed();
        studioShell.in.noticeShown({ kind: 'error', text: event.said });
        return;
      case 'stage/rectsCaptured': {
        stage.in.rectsCaptured({ rects: event.rects });
        if (prev.canvas.pendingFit) {
          const { box, preserveLowerZoom } = resolvePendingFitTargetBox(prev, event.rects);
          if (box && prev.canvas.size.width > 0 && prev.canvas.size.height > 0) {
            canvas.in.fitFulfilled({
              box,
              preserveLowerZoom,
              clearWhenApplied: prev.canvas.hasMeasuredSize,
              leftOpen: prev.workspace.leftPanelOpen,
              rightOpen: prev.workspace.rightPanelOpen,
              leftWidth: prev.workspace.leftPanelWidth,
              rightWidth: prev.workspace.rightPanelWidth,
            });
          } else if (prev.session.followingPeerId) {
            canvas.in.fitCleared();
          }
        }
        return;
      }
      case 'stage/nodeRectsCaptured':
        stage.in.nodeRectsCaptured({ nodeRects: event.nodeRects });
        return;
      case 'stage/instanceRectsCaptured':
        stage.in.instanceRectsCaptured({ instanceRects: event.instanceRects });
        return;
      case 'stage/playtestSynced':
        stage.in.playtestSynced({ playtest: event.playtest });
        return;
      case 'stage/hostAttached':
        stage.in.hostAttached({
          hasAuthoring: event.hasAuthoring,
          hostGeneration: event.hostGeneration ?? stage.views.docToken().hostGeneration,
        });
        return;
      case 'stage/hostDetached':
        stage.in.hostDetached({ hostGeneration: event.hostGeneration });
        return;
      case 'stage/boardSynced':
        stage.in.boardSynced({ canvases: event.canvases, activeCanvasId: event.activeCanvasId });
        canvas.in.framesSynced({ canvases: event.canvases, activeCanvasId: event.activeCanvasId });
        return;
      case 'stage/boardSnapshotted':
        stage.in.boardSnapshotted({
          projectId: event.projectId,
          hostGeneration: event.hostGeneration ?? stage.views.docToken().hostGeneration,
          snapshot: event.snapshot,
        });
        return;
      case 'ui/rollModeChanged':
        stage.in.rollModeChanged({ mode: event.mode });
        return;
      case 'stage/historySynced':
        stage.in.historySynced({ canUndo: event.canUndo, canRedo: event.canRedo });
        return;
      case 'stage/sessionSynced':
        stage.in.sessionSynced({
          history: event.history,
          cursor: event.cursor,
          canUndo: event.canUndo,
          canRedo: event.canRedo,
          sources: event.sources,
        });
        return;
      case 'stage/synthesisProgress':
        stage.in.synthesisProgress({
          label: event.label,
          detail: event.detail,
          value: event.value,
          done: Boolean(event.done),
        });
        return;
      case 'stage/inspectorUpdated':
        stage.in.inspectorUpdated({ sections: event.sections });
        return;
      case 'stage/layersSynced':
        stage.in.layersSynced({ layers: event.layers });
        return;
      case 'stage/cueFlashed':
        stage.in.cueFlashed({ cueId: event.cueId, source: event.source });
        return;
      case 'stage/cutoutFinished':
        stage.in.cutoutFinished();
        studioShell.in.noticeShown({ kind: event.ok ? 'info' : 'error', text: event.text });
        return;
      case 'stage/exportFinished':
        studioShell.in.noticeShown({ kind: event.ok ? 'info' : 'error', text: event.text });
        return;
      case 'ui/candidateMorphed':
        stage.in.candidateMorphed({ t: event.t });
        return;
      case 'ui/playToggled':
        stage.in.playToggled();
        return;
      case 'ui/timelinePlayToggled':
        stage.in.timelinePlayToggled();
        return;
      case 'ui/timelineSeeked':
        stage.in.timelineSeeked({ timeSeconds: event.timeSeconds });
        return;
      case 'stage/timelineTicked':
        stage.in.timelineTicked({
          timeSeconds: event.timeSeconds,
          ended: Boolean(event.ended),
          direction: event.direction ?? null,
        });
        return;
      case 'ui/timelineSelected':
        stage.in.timelineSelected();
        return;
      case 'ui/dockLensChanged':
        stage.in.dockLensChanged({ lens: event.lens });
        return;
      case 'ui/autoKeyToggled':
        stage.in.autoKeyToggled({ enabled: event.enabled ?? null });
        return;
      case 'ui/timelineItemSelected':
        stage.in.timelineItemSelected({ item: event.item });
        return;
      case 'ui/variantSaved':
        stage.in.variantSaved({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          label: event.label ?? null,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/variantRenamed':
        stage.in.variantRenamed({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          variantId: event.variantId,
          label: event.label,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/variantRemoved':
        stage.in.variantRemoved({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          variantId: event.variantId,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/entityVisibilityToggled':
        stage.in.entityVisibilityToggled({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          entityId: event.entityId,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/layerDepthAdjusted':
        stage.in.layerDepthAdjusted({
          projectId: event.projectId,
          openProjectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          layerId: event.layerId,
          depth: event.depth,
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/sceneTapped':
        stage.in.sceneTapped();
        return;
      case 'stage/holdTransformRouteSynced':
        stage.in.holdTransformRouteSynced({ route: event.route });
        return;
      case 'stage/holdTransformSettled':
        stage.in.holdTransformSettled({ key: event.key, seq: event.seq });
        return;
      case 'stage/liveControlCommitted':
        stage.in.liveControlCommitted({ key: event.key, seq: event.seq });
        return;
      case 'ui/inspectorControlReset':
        stage.in.inspectorControlReset({ targetId: event.targetId, controlId: event.controlId });
        return;
      case 'ui/inspectorControlChanged':
        stage.in.inspectorControlChanged({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          targetId: event.targetId,
          controlId: event.controlId,
          value: event.value,
          coalesceKey: event.coalesceKey ?? null,
          gesturePhase:
            event.gesturePhase === 'move' ? 'update' : (event.gesturePhase ?? null),
          evId: event.id,
          evAt: event.at,
          isSessionDoc,
        });
        return;
      case 'ui/historyUndone':
        stage.in.historyUndone({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          isSessionDoc,
        });
        return;
      case 'ui/historyRedone':
        stage.in.historyRedone({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          isSessionDoc,
        });
        return;
      case 'ui/historyScrubbed':
        stage.in.historyScrubbed({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          cursor: event.cursor,
          isSessionDoc,
        });
        return;
      case 'stage/pcInterfaceSynced':
        stage.in.pcInterfaceSynced({ pcInterface: event.pcInterface });
        return;
      case 'stage/pcInspectedSynced':
        stage.in.pcInspectedSynced({ pcInspectedNode: event.pcInspectedNode });
        return;
      case 'ui/styleMixinSelected':
        stage.in.styleMixinSelected({
          mixin: event.mixin
            ? {
                file: event.mixin.file,
                name: event.mixin.name,
                activeVariant: event.mixin.activeVariant ?? null,
              }
            : null,
        });
        return;
      case 'stage/pcStyleMixinInspectedSynced':
        stage.in.pcStyleMixinInspectedSynced({
          pcInspectedStyleMixin: event.pcInspectedStyleMixin,
        });
        return;
      case 'stage/computedSynced':
        stage.in.computedSynced({
          byNodeId: event.byNodeId,
          selectionRev: event.selectionRev ?? null,
        });
        return;
      case 'stage/pcDiagnosticsSynced':
        stage.in.pcDiagnosticsSynced({ diagnostics: event.diagnostics });
        return;
      case 'stage/mountedArtifactsSynced':
        stage.in.mountedArtifactsSynced({
          artifacts: event.artifacts,
          merge: Boolean(event.merge),
        });
        return;
      case 'ui/variantsReset':
        stage.in.variantsReset();
        return;
      case 'ui/previewViewportWidthSelected':
        stage.in.previewViewportWidthSelected({ widthPx: event.widthPx });
        return;
      case 'ui/docVariantToggled':
        stage.in.docVariantToggled({
          name: event.name,
          exclusivePeers: event.exclusivePeers ?? null,
        });
        return;

      // ── Canonical single-layer Escape routing via Rust `dotwork-designer-core` ───────
      case 'ui/escapePressed': {
        const decision: EscapeDecision = decideEscapeCore(buildEscapeContext(prev));
        switch (decision.kind) {
          case 'exitPreviewMode':
            studioShell.in.previewExited();
            return;
          case 'closeDesignPopover':
            studioShell.in.designPopoverClosed();
            return;
          case 'closeShortcutsModal':
            studioShell.in.shortcutsModalClosed();
            return;
          case 'closeBlockingModal':
            studioShell.in.blockingModalsClosed();
            return;
          case 'exitCommentPlacement':
            canvas.in.commentModeExited();
            return;
          case 'exitDoodleMode':
            session.in.doodleModeChanged({ mode: 'off' });
            stage.in.escapeApplied({ kind: 'exitDoodleMode' });
            return;
          case 'exitFollowMode':
            session.in.followEscaped();
            return;
          case 'clearTimelineSelection':
            stage.in.escapeApplied({ kind: 'clearTimelineSelection' });
            return;
          case 'closeDockLens':
            stage.in.escapeApplied({ kind: 'closeDockLens' });
            return;
          case 'clearStyleMixin':
            stage.in.escapeApplied({ kind: 'clearStyleMixin' });
            return;
          case 'unwindSelection':
            selection.in.unwindRequested();
            return;
          case 'noop':
            session.in.attentionDismissed();
            return;
        }
        return;
      }

      // ── StageHost-only imperative UI commands (handled cleanly in stageHostBridge) ───
      case 'ui/cueFired':
      case 'ui/driverChanged':
      case 'ui/simReset':
      case 'ui/paramsRolled':
      case 'ui/variantToggled':
      case 'ui/variantComboSelected':
      case 'ui/variantComboRemoved':
      case 'ui/candidatePromoted':
      case 'ui/variantOpenedAsCanvas':
      case 'ui/inspectorLockToggled':
      case 'ui/candidateSwept':
      case 'ui/candidatePreviewed':
      case 'ui/candidateApplied':
      case 'ui/canvasAdded':
      case 'ui/canvasDuplicated':
      case 'ui/canvasRemoved':
      case 'ui/canvasLayerToggled':
      case 'ui/canvasLayerActivated':
      case 'ui/pcComponentInserted':
      case 'ui/timelineEditRequested':
        return;
    }
  }

  // ── FIFO Re-entrant Safe Dispatch Loop (wrapped in atomic `group.batch`) ─────────────

  const queue: DotworkEvent[] = [];
  let draining = false;
  let suppressGroupBroadcast = false;

  const dispatch = (event: DotworkEvent): void => {
    if (disposed) return;
    queue.push(event);
    if (draining) return;
    draining = true;
    try {
      while (!disposed && queue.length > 0) {
        const nextEv = queue.shift()!;
        const stamped: StampedEvent<DotworkEvent> = {
          ...nextEv,
          id: nextId(),
          at: nowIso(),
        };
        const prevState = assembleState();
        currentEvent = stamped;
        let finalState: DotworkState;
        suppressGroupBroadcast = true;
        try {
          group.batch(() => {
            routeStampedEvent(stamped, prevState);
          });
          const postRouteState = assembleState();

          // Trigger declarative post-commit `.machine` reactions & StageHost commands
          // while still suppressing duplicate `group.subscribe` notifications.
          group.batch(() => {
            if (
              stamped.type === 'ui/appOpened' ||
              stamped.type === 'ui/projectOpened' ||
              stamped.type === 'ui/homePressed' ||
              stamped.type === 'ui/variationPicked' ||
              stamped.type === 'ui/layerRenderModeChanged' ||
              stamped.type === 'store/hydrated'
            ) {
              triggerBookLoadIfNeeded(postRouteState, false);
            }
            syncPaperclipInspection(postRouteState, prevState);
            syncSessionFollowAndPresence(stamped, postRouteState, prevState);
          });
          finalState = assembleState();
          lastAsyncState = finalState;
          stageBridgeRef?.handleEvent(stamped, finalState, prevState);
          hostBridgeObserver(finalState);
        } finally {
          suppressGroupBroadcast = false;
        }

        for (const listener of Array.from(listeners)) {
          listener(finalState, stamped);
        }
        currentEvent = null;
      }
    } finally {
      draining = false;
    }
  };
  dispatchImpl = dispatch;

  // Subscribe to async `.machine` completions settling outside synchronous `dispatch()`
  let lastAsyncState = assembleState();
  const unsubGroup = group.subscribe(() => {
    if (disposed || suppressGroupBroadcast) return;
    const prevAsyncState = lastAsyncState;
    suppressGroupBroadcast = true;
    let nextState: DotworkState;
    try {
      const midState = assembleState();
      group.batch(() => {
        const tok = stage.views.docToken();
        designer.in.stageTokenSynced({
          projectId: tok.activeProjectId,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
        });
        if (midState.store.hydrated && !prevAsyncState.store.hydrated) {
          triggerBookLoadIfNeeded(midState, false);
        }
        syncPaperclipInspection(midState, prevAsyncState);
        if (
          opts.sessionClient &&
          (midState.session.followingPeerId !== prevAsyncState.session.followingPeerId ||
            midState.session.collaborators !== prevAsyncState.session.collaborators ||
            midState.session.activePcPath !== prevAsyncState.session.activePcPath)
        ) {
          const peerId = midState.session.followingPeerId;
          const peer = peerId
            ? midState.session.collaborators.find((p) => p.id === peerId) ?? null
            : null;
          session.in.followPageSwitchEvaluated({
            peerId,
            peerPath: peer?.focus?.activePcPath ?? null,
            activePcPath: midState.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
            targetNodeId: peer?.focus?.selectedEntityId ?? null,
          });
        }
      });
      nextState = assembleState();
      if (
        nextState.stage.baseBook !== prevAsyncState.stage.baseBook ||
        nextState.stage.overridesByProject !== prevAsyncState.stage.overridesByProject
      ) {
        stageBridgeRef?.handleEvent(
          { type: 'stage/playtestSynced', playtest: nextState.stage.playtest! },
          nextState,
          prevAsyncState,
        );
      }
      hostBridgeObserver(nextState);
    } finally {
      suppressGroupBroadcast = false;
    }
    lastAsyncState = nextState;
    for (const listener of Array.from(listeners)) {
      listener(nextState, currentEvent);
    }
  });

  // ── Start host effects on boot (100% controlled by `.machine` contexts) ──────────────

  if (autoStart) {
    if (shellHostBundle.hasStandardsFetch) {
      studioShell.in.aiStandardsRefreshRequested();
    }
    if (sessionHostBundle.hasClient || sessionHostBundle.hasChannel) {
      const st = assembleState();
      session.in.started({
        hasClient: sessionHostBundle.hasClient,
        hasChannel: sessionHostBundle.hasChannel,
        initialPcPath: st.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
        enableInitialPresence: Boolean(opts.buildFocusContext),
      });
      notes.in.started({ hasClient: Boolean(opts.sessionClient) });
      opts.registerPresenceSync?.((forcePreview = false) => {
        if (!opts.buildFocusContext) return;
        session.in.presenceSyncScheduled({ forcePreview, delayMs: forcePreview ? 0 : 160 });
      });
    }
    if (opts.sessionClient || opts.checkCapabilities) {
      const st = assembleState();
      stage.in.booted({
        hasSessionClient: Boolean(opts.sessionClient),
        initialEntry: st.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
        initialRev: st.session.pcTree?.revision ?? 0,
      });
    }
  }

  return {
    getState: assembleState,
    dispatch,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      queue.length = 0;
      listeners.clear();
      unsubGroup();
      unsubBus();
      opts.registerPresenceSync?.(null);
      stageBridgeRef?.dispose();
      group.dispose();
      shellHostBundle.cleanupAppearance();
    },
    group,
    contexts: {
      studioShell,
      catalog,
      pipeline,
      designer,
      session,
      notes,
      stage,
      selection,
      canvas,
    },
  };
}
