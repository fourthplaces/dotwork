// Canonical Studio runtime backed 100% by ONE Tinkertank `MachineGroup` + ONE `ContextBus`.
// Zero `DotworkEvent`, zero `switch (event.type)`, zero `cow.ts`, zero `rootReducer`, zero legacy glue:
// - Owns exactly ONE instance of each Studio `.machine` context (`studioShell`, `catalog`,
//   `pipeline`, `designer`, `session`, `notes`, `stage`, `selection`, `canvas`).
// - Callers invoke typed `contexts.<ctx>.in.<fact>(...)` directly for single-context inputs and
//   `actions.<op>(...)` for atomic multi-context transactions (`group.batch`) & StageHost commands.
// - `getState()` assembles a memoized `DotworkState` preserving exact `===` references on
//   every untouched slice for 120Hz pan/zoom performance.

import {
  boxArea,
  boxIntersectsPoint,
  getScaledPoint,
  normalizedBoxToStage,
  type BookDocument,
} from '@dotwork/particle-host/protocol';
import type {
  Box,
  InspectorControlValue,
  NodeRef,
  PcEnvironmentContext,
  PersistedBoardSnapshot,
  Point,
  RollMode,
  SelectionGesturePhase,
  TimelineEditCommand,
} from '@dotwork/stage-protocol';
import {
  createStageTelemetryBus,
  type StageTelemetryBus,
} from '../app/telemetryBus.ts';
import {
  buildEscapeContext,
  decideEscapeCore,
  type CoreMarqueeHit,
  type CoreSelectionContext,
  type EscapeDecision,
} from '../app/designerCore.ts';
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
import type { AttachmentRef, NoteReply } from '../domains/notes/state.ts';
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
import { parseSnapshotFieldLocks } from '../domains/session/fieldLocks.ts';
import {
  createStageHostBridge,
  createStageHostPort,
  type StageHostBridgeOptions,
} from '../domains/stage/stageHostBridge.ts';
import type { DesignerPatch, ProjectOverrides } from '../domains/stage/state.ts';
import {
  createStudioShellHostPort,
  readInitialDomAppearance,
  type StudioShellHostOptions,
} from '../domains/store/hostPort.ts';
import { DEFAULT_WORKSPACE_AI_STANDARDS, type ProjectSummary } from '../domains/workspace/state.ts';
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
import type {
  AiHostPatchProposal,
  BoardCanvasItem,
  PcEntryInfo,
  RuntimePaintingMap,
  SessionSynthesisProgress,
} from '../machines/contexts/types.gen.ts';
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
  type ContextBus,
  type MachineGroup,
} from '../machines/runtime.ts';
import { createHostBridgeObserver, type HostBridgeCallbacks } from '../session/hostBridge.ts';
import {
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, resolveTargetSelectionBox } from '../session/peerSelection.ts';
import { readThreadAnchorTarget } from '../session/roomAnchors.ts';
import {
  filterDoodleStrokesForDoc,
  type DoodleStrokeKind,
  type PcLayerNode,
  type PcLayerTree,
  type PcProjectIndex,
  type RoomMessage,
  type RoomThread,
  type StudioSessionSnapshot,
  type ThreadAnchor,
} from '../session/types.ts';

export type MarqueeActionRequest = {
  readonly start: Point;
  readonly current: Point;
  readonly additive: boolean;
  readonly deep: boolean;
  readonly resolvedHits?: ReadonlyArray<{ readonly id: string; readonly ref?: NodeRef | null }>;
};

export type CanvasClickHitTarget = {
  readonly entityId?: string | null;
  readonly label?: string | null;
  readonly ref?: NodeRef | null;
  readonly box?: Box | null;
};

export type CanvasClickActionRequest = {
  readonly point: Point;
  readonly shiftKey?: boolean;
  readonly hitTarget?: CanvasClickHitTarget | null;
};

export type InspectorControlChangeRequest = {
  readonly controlId: string;
  readonly value: InspectorControlValue;
  readonly targetId: string | null;
  readonly coalesceKey?: string;
  readonly gesturePhase?: SelectionGesturePhase;
};

export type DoodleStrokeCommitRequest = {
  readonly kind: DoodleStrokeKind;
  readonly points: Array<[number, number]>;
  readonly pointTimesMs?: number[];
  readonly durationMs?: number;
  readonly targetId?: string | null;
  readonly targetLabel?: string | null;
  readonly color?: string | null;
  readonly width?: number | null;
  readonly docPath?: string | null;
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
  readonly telemetry?: StageTelemetryBus;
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
  /** Optional initial subscriber attached from commit #1. */
  readonly listener?: (state: DotworkState) => void;
  /** Enable automatic host/HTTP boot probes (AI standards, capabilities, session streams). Default: true when host deps provided. */
  readonly autoStartHostEffects?: boolean;
  /** Optional bootstrap session snapshot already fetched by the embedding host (skips duplicate `GET /sessions/:id`). */
  readonly initialSessionSnapshot?: StudioSessionSnapshot | null;
}

export interface StudioActions {
  // Workspace & Lifecycle
  readonly appOpened: (req: {
    readonly projects: ProjectSummary[];
    readonly projectId?: string | null;
  }) => void;
  readonly openProject: (projectId: string) => void;
  readonly goHome: () => void;
  readonly submitNewProject: (req: {
    readonly title: string;
    readonly imageDataUrl?: string | null;
  }) => void;
  readonly saveDoodle: (req: { readonly title: string; readonly dataUrl: string }) => void;
  readonly togglePreview: (active?: boolean) => void;
  readonly hydrateStore: (req: {
    readonly customProjects: ProjectSummary[];
    readonly overridesByProject: Record<string, ProjectOverrides>;
    readonly renderBoardsByProject?: Record<string, PersistedBoardSnapshot> | null;
  }) => void;
  readonly escapePressed: () => void;

  // Designer & Notes
  readonly queueMessage: (req: {
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly text: string;
    readonly attachments?: AttachmentRef[];
  }) => void;
  readonly steerQueuedMessage: (req: {
    readonly queueId: string;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly text: string;
    readonly attachments?: AttachmentRef[];
  }) => void;
  readonly cancelTurn: () => void;
  readonly flagRefinement: (req: {
    readonly projectId: string;
    readonly projectTitle: string;
    readonly entityId: string | null;
    readonly title: string;
    readonly userRequest: string;
    readonly whyBlocked: string;
  }) => void;
  readonly proposePatch: (req: {
    readonly projectId: string;
    readonly patch: DesignerPatch;
    readonly paintings?: RuntimePaintingMap | null;
  }) => void;
  readonly finishTurn: (req: {
    readonly callId: string;
    readonly noteId: string;
    readonly reply: NoteReply;
  }) => void;
  readonly failTurn: (req: { readonly callId: string; readonly said: string }) => void;
  readonly submitPin: (req: {
    readonly projectId: string;
    readonly entityId: string | null;
    readonly x: number;
    readonly y: number;
    readonly anchor?: ThreadAnchor | null;
    readonly isRule: boolean;
    readonly text: string;
  }) => void;
  readonly submitMessage: (req: {
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly isRule: boolean;
    readonly text: string;
    readonly attachments?: AttachmentRef[];
  }) => void;
  readonly resolvePin: (threadId: string, resolved: boolean) => void;
  readonly cancelPin: (threadId: string) => void;
  readonly revertPin: (txId: string, txGroupId?: string | null) => void;
  readonly syncRoom: (req: {
    readonly projectId: string;
    readonly threads: RoomThread[];
    readonly messages: RoomMessage[];
  }) => void;
  readonly receiveChatDelta: (req: {
    readonly turnId: string;
    readonly threadId?: string | null;
    readonly text: string;
    readonly streaming: boolean;
  }) => void;
  readonly pickVariation: (req: {
    readonly noteId: string;
    readonly replyId: string;
    readonly choiceId: string;
    readonly choiceUrl?: string | null;
    readonly choiceLabel?: string | null;
  }) => void;

  // Selection & Canvas
  readonly pushScope: (scope: EditingScope) => void;
  readonly remapScope: (
    idRemap: Record<string, string>,
    validVirtIds?: readonly string[] | null,
  ) => void;
  readonly selectEntity: (
    entityId: string | null,
    opts?: { readonly ref?: NodeRef | null; readonly mode?: 'replace' | 'toggle' },
  ) => void;
  readonly startMarquee: (req: MarqueeActionRequest) => void;
  readonly updateMarquee: (req: MarqueeActionRequest) => void;
  readonly commitMarquee: (req: MarqueeActionRequest) => void;
  readonly cancelMarquee: () => void;
  readonly selectAll: () => void;
  readonly removeEntitySelection: (entityId: string) => void;
  readonly selectCanvas: (canvasId: string) => void;
  readonly moveCanvas: (canvasId: string, x: number, y: number) => void;
  readonly deleteEntity: (entityId: string) => void;
  readonly selectPin: (pinId: string | null) => void;
  readonly toggleCommentMode: () => void;
  readonly clickCanvas: (req: CanvasClickActionRequest) => void;
  readonly resizeCanvas: (req: {
    readonly size: { readonly width: number; readonly height: number };
    readonly viewportWidth?: number;
  }) => void;
  readonly requestAutoFit: (
    target?: { readonly kind: 'all' } | { readonly kind: 'target'; readonly targetId: string; readonly fitZoom: boolean },
  ) => void;
  readonly panCanvas: (req: {
    readonly delta: Point;
    readonly mousePosition: Point;
    readonly zoomFactor?: number;
    readonly metaKey?: boolean;
    readonly ctrlKey?: boolean;
  }) => void;
  readonly stepZoom: (direction: 'in' | 'out') => void;
  readonly resetZoom: () => void;
  readonly centerBox: (box: Box, fitZoom?: boolean) => void;
  readonly setTransform: (transform: { readonly x: number; readonly y: number; readonly z: number }) => void;
  readonly focusTarget: (req: {
    readonly targetId: string;
    readonly instanceIndex?: number;
    readonly select?: boolean;
  }) => void;

  // Session & Doodle
  readonly toggleFollowPeer: (peerId: string | null) => void;
  readonly resumeFollow: () => void;
  readonly setActivePcPath: (path: string | null) => void;
  readonly loadPcPages: (entries: readonly PcEntryInfo[], index?: PcProjectIndex | null) => void;
  readonly bumpPreviewRevision: (refreshPages?: boolean) => void;
  readonly setDoodleMode: (mode: 'off' | 'stroke' | 'arrow') => void;
  readonly commitDoodleStroke: (req: DoodleStrokeCommitRequest) => void;
  readonly undoDoodle: () => void;
  readonly clearDoodle: () => void;
  readonly setSynthesisProgress: (progress: SessionSynthesisProgress | null) => void;

  // Stage & StageHost commands
  readonly captureRects: (rects: Record<string, Box>) => void;
  readonly syncBoard: (
    canvases: readonly BoardCanvasItem[],
    activeCanvasId: string | null,
  ) => void;
  readonly proposeWsCommandPatch: (req: {
    readonly callId: string;
    readonly projectId: string | null;
    readonly proposal: AiHostPatchProposal;
    readonly draggingControls?: readonly string[];
  }) => void;
  readonly requestVariationPreview: (req: {
    readonly projectId: string | null;
    readonly patch: AiHostPatchProposal | null;
    readonly apply?: boolean;
  }) => void;
  readonly tapScene: (sceneIndex: number) => void;
  readonly seekTimeline: (timeSeconds: number, cueId?: string) => void;
  readonly selectTimeline: (timelineId: string) => void;
  readonly morphCandidates: (fromId: string, toId: string, t: number) => void;
  readonly saveVariant: (label?: string) => void;
  readonly renameVariant: (variantId: string, label: string) => void;
  readonly removeVariant: (variantId: string) => void;
  readonly resetVariants: () => void;
  readonly toggleEntityVisibility: (entityId: string) => void;
  readonly adjustLayerDepth: (projectId: string, layerId: string, depth: number) => void;
  readonly changeInspectorControl: (req: InspectorControlChangeRequest) => void;
  readonly resetInspectorControl: (targetId: string | null, controlId: string) => void;
  readonly undo: () => void;
  readonly redo: () => void;
  readonly scrubHistory: (cursor: number) => void;
  readonly fireCue: (cueId: string) => void;
  readonly changeDriver: (driver: string, value: number) => void;
  readonly resetSim: () => void;
  readonly rollParams: (mode?: RollMode, groupId?: string | null) => void;
  readonly toggleVariant: (variantId: string, active: boolean, group?: string) => void;
  readonly selectVariantCombo: (variantIds: readonly string[]) => void;
  readonly removeVariantCombo: (comboId: string) => void;
  readonly promoteCandidate: (candidateId: string, label?: string) => void;
  readonly openVariantAsCanvas: (variantId: string) => void;
  readonly toggleInspectorLock: (controlId: string, locked?: boolean) => void;
  readonly sweepCandidates: (count?: number, explore?: boolean) => void;
  readonly previewCandidate: (candidateId: string | null) => void;
  readonly applyCandidate: (candidateId: string, subset?: string[]) => void;
  readonly addCanvas: () => void;
  readonly duplicateCanvas: (canvasId: string) => void;
  readonly removeCanvas: (canvasId: string) => void;
  readonly toggleCanvasLayer: (canvasId: string, layerId: string) => void;
  readonly activateCanvasLayer: (canvasId: string, layerId: string) => void;
  readonly insertPcComponent: (componentName: string) => void;
  readonly requestTimelineEdit: (command: TimelineEditCommand) => void;
  readonly syncSurfaceSize: () => void;
}

export interface StudioRuntime {
  readonly getState: () => DotworkState;
  readonly subscribe: (listener: (state: DotworkState) => void) => () => void;
  readonly startHostEffects: () => void;
  readonly dispose: () => void;
  readonly telemetry: StageTelemetryBus;
  readonly group: MachineGroup;
  readonly bus: ContextBus;
  readonly actions: StudioActions;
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
  // @wall-allow-block: derived-memo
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
  const telemetry = opts.telemetry ?? createStageTelemetryBus();
  let localEventSeq = 0; // @wall-allow: scheduler
  const nextId = opts.ids ?? (() => `ev-${++localEventSeq}`);
  const nowIso = opts.nowIso ?? (() => new Date(clock.now()).toISOString());
  const enforceProperties = opts.enforceProperties;
  const buildCanvasClampCtx = createCanvasClampCtxBuilder();
  const group = createMachineGroup({
    clock,
    maxTraceEvents: opts.maxTraceEvents,
  });
  const bus = group.bus;
  const autoStart = opts.autoStartHostEffects ?? true;
  const enableSelfHostHmr = Boolean(opts.enableSelfHostHmr);
  const pipelineEnabled = Boolean(opts.enabled ?? Boolean(opts.fetchPipeline));
  const hasPipelineFetch = Boolean(opts.fetchPipeline || (pipelineEnabled && typeof globalThis.fetch === 'function'));

  // @wall-allow-block: scheduler
  let disposed = false;
  const listeners = new Set<(state: DotworkState) => void>();
  if (opts.listener) listeners.add(opts.listener);

  // Lazy reference so host ports can read latest assembled DotworkState
  let getStateImpl: () => DotworkState = () => {
    throw new Error('StudioRuntime accessed before initialization');
  };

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
        enableSelfHostHmr,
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

  const catalog = createCatalogContext({
    pure: catalogPure,
    io: catalogIo,
    ports: { catalogHost },
    group,
    enforceProperties,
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
            docRevision: ev.docRevision,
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
        group.batch(() => {
          stage.in.sessionSynced({
            rev: syncEv.rev,
            history: syncEv.history,
            cursor: syncEv.cursor,
            canUndo: syncEv.canUndo,
            canRedo: syncEv.canRedo,
            sources: syncEv.sources,
          });
          if (ev.snapshot.reconciler?.locks) {
            session.in.fieldLocksSynced({
              locks: parseSnapshotFieldLocks(ev.snapshot),
            });
          }
        });
      }
    },
  });

  // Native ContextBus bridge for `catalog/bookLoaded` (projects `ui`-layer `openProj` into `stage`).
  // `catalog/bookLoadStarted`, `catalog/bookLoadProgress`, `catalog/bookLoadFailed`, `catalog/thumbnailReady`,
  // `stage/cutoutTimedOut`, `stage/exportTimedOut`, `stage/docVariantsChanged`, and `designer/turnTimedOut`
  // all route natively via `.machine` `allow:` declarations.
  const unsubBus = bus.subscribe((fact, payload) => {
    if (disposed) return;
    if (fact === 'catalog/bookLoaded') {
      const cur = getStateImpl();
      const openProj = selectActiveProject(cur);
      stage.in.bookLoaded({
        projectId: String(payload.projectId ?? ''),
        openProjectId: cur.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        branchId: typeof payload.branchId === 'string' ? payload.branchId : null,
        book: payload.book as BookDocument,
        sceneIndex: Number(payload.sceneIndex ?? 0),
      });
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

  // ── View-driven O(1) DotworkState projection backed by Tinkertank's `viewCache` ──────
  // Tinkertank invalidates each `.views.*()` entry per-machine, so 7 of 11 slices pass
  // straight through by reference and only the 4 shape-adapted slices re-project on change.

  // @wall-allow-block: derived-memo
  let lastShellView: ReturnType<typeof studioShell.views.ui> | null = null;
  let lastStoreView: ReturnType<typeof studioShell.views.storeUi> | null = null;
  let lastDesignerView: ReturnType<typeof designer.views.ui> | null = null;
  let lastCanvasView: ReturnType<typeof canvas.views.ui> | null = null;
  let cachedState: DotworkState | null = null;

  function projectWorkspace(
    shellV: ReturnType<typeof studioShell.views.ui>,
    prev: DotworkState['workspace'] | undefined,
  ): DotworkState['workspace'] {
    return {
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
        ? prev?.prePreviewPanels &&
          prev.prePreviewPanels.left === shellV.prePreviewPanels.left &&
          prev.prePreviewPanels.right === shellV.prePreviewPanels.right
          ? prev.prePreviewPanels
          : { left: shellV.prePreviewPanels.left, right: shellV.prePreviewPanels.right }
        : null,
      studioTheme: shellV.studioTheme,
      studioDensity: shellV.studioDensity,
      aiStandards:
        prev?.aiStandards &&
        prev.aiStandards.config === (shellV.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS) &&
        prev.aiStandards.tomlSnippet === shellV.aiStandardsToml &&
        prev.aiStandards.saving === shellV.aiStandardsSaving &&
        prev.aiStandards.syncedToDisk === shellV.aiStandardsSynced
          ? prev.aiStandards
          : {
              config: shellV.aiStandardsConfig ?? DEFAULT_WORKSPACE_AI_STANDARDS,
              tomlSnippet: shellV.aiStandardsToml,
              saving: shellV.aiStandardsSaving,
              syncedToDisk: shellV.aiStandardsSynced,
            },
      directPromptFocusNonce: shellV.directPromptFocusNonce,
      now: shellV.now,
      isFileDragging: shellV.isFileDragging,
      activeDragSource: shellV.activeDragSource,
    };
  }

  function projectStore(
    storeV: ReturnType<typeof studioShell.views.storeUi>,
  ): DotworkState['store'] {
    const pending: DotworkState['store']['pending'] = {};
    for (const [k, v] of Object.entries(storeV.pending)) {
      pending[k] = v.label !== null ? { what: v.what, label: v.label } : { what: v.what };
    }
    return {
      hydrated: storeV.hydrated,
      pending,
      notice: storeV.notice ? { kind: storeV.notice.kind, text: storeV.notice.text } : null,
    };
  }

  function projectDesigner(
    designerV: ReturnType<typeof designer.views.ui>,
  ): DotworkState['designer'] {
    return {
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
  }

  function projectCanvas(
    cvV: ReturnType<typeof canvas.views.ui>,
    prev: DotworkState['canvas'] | undefined,
  ): DotworkState['canvas'] {
    const nextSize =
      prev?.size && prev.size.width === cvV.size.width && prev.size.height === cvV.size.height
        ? prev.size
        : cvV.size;
    const nextTransform =
      prev?.transform &&
      prev.transform.x === cvV.transform.x &&
      prev.transform.y === cvV.transform.y &&
      prev.transform.z === cvV.transform.z
        ? prev.transform
        : cvV.transform;
    const nextPendingFit: DotworkState['canvas']['pendingFit'] =
      cvV.pendingFitKind === 'all'
        ? prev?.pendingFit?.kind === 'all'
          ? prev.pendingFit
          : { kind: 'all' }
        : cvV.pendingFitKind === 'target' && cvV.pendingFitTargetId !== null
          ? prev?.pendingFit?.kind === 'target' &&
            prev.pendingFit.targetId === cvV.pendingFitTargetId &&
            prev.pendingFit.fitZoom === cvV.pendingFitZoom
            ? prev.pendingFit
            : { kind: 'target', targetId: cvV.pendingFitTargetId, fitZoom: cvV.pendingFitZoom }
          : null;
    return {
      size: nextSize,
      hasMeasuredSize: cvV.hasMeasuredSize,
      transform: nextTransform,
      pendingFit: nextPendingFit,
      placingComment: cvV.placingComment,
      frames: cvV.frames as DotworkState['canvas']['frames'],
      activeFrameId: cvV.activeFrameId,
    };
  }

  function reuseIfShallowEqual<T extends object>(prev: T | undefined, next: T): T {
    if (!prev) return next;
    if (prev === next) return prev;
    const keys = Object.keys(next) as Array<keyof T>;
    for (let i = 0; i < keys.length; i += 1) {
      const k = keys[i]!;
      if (!Object.is(prev[k], next[k])) return next;
    }
    return prev;
  }

  function assembleState(): DotworkState {
    const shellV = studioShell.views.ui();
    const modalsRaw = studioShell.views.modalsUi() as DotworkState['modals'];
    const sourcesRaw = studioShell.views.sourcesUi() as DotworkState['sources'];
    const storeV = studioShell.views.storeUi();
    const pipelineRaw = pipeline.views.ui() as DotworkState['pipeline'];
    const designerV = designer.views.ui();
    const selectionRaw = selection.views.ui() as unknown as DotworkState['selection'];
    const canvasV = canvas.views.ui();
    const sessionRaw = session.views.slice() as DotworkState['session'];
    const notesRaw = notes.views.slice() as DotworkState['notes'];
    const stageRaw = stage.views.slice() as DotworkState['stage'];

    if (
      cachedState !== null &&
      shellV === lastShellView &&
      storeV === lastStoreView &&
      designerV === lastDesignerView &&
      canvasV === lastCanvasView &&
      modalsRaw === cachedState.modals &&
      sourcesRaw === cachedState.sources &&
      pipelineRaw === cachedState.pipeline &&
      selectionRaw === cachedState.selection &&
      sessionRaw === cachedState.session &&
      notesRaw === cachedState.notes &&
      stageRaw === cachedState.stage
    ) {
      return cachedState;
    }

    const prev = cachedState;
    const workspace =
      prev && shellV === lastShellView
        ? prev.workspace
        : reuseIfShallowEqual(prev?.workspace, projectWorkspace(shellV, prev?.workspace));
    const store =
      prev && storeV === lastStoreView
        ? prev.store
        : reuseIfShallowEqual(prev?.store, projectStore(storeV));
    const designerS =
      prev && designerV === lastDesignerView
        ? prev.designer
        : reuseIfShallowEqual(prev?.designer, projectDesigner(designerV));
    const canvasS =
      prev && canvasV === lastCanvasView
        ? prev.canvas
        : reuseIfShallowEqual(prev?.canvas, projectCanvas(canvasV, prev?.canvas));
    const modals = reuseIfShallowEqual(prev?.modals, modalsRaw);
    const sources = reuseIfShallowEqual(prev?.sources, sourcesRaw);
    const pipelineS = reuseIfShallowEqual(prev?.pipeline, pipelineRaw);
    const selectionS = reuseIfShallowEqual(prev?.selection, selectionRaw);
    const sessionS = reuseIfShallowEqual(prev?.session, sessionRaw);
    const notesS = reuseIfShallowEqual(prev?.notes, notesRaw);
    const stageS = reuseIfShallowEqual(prev?.stage, stageRaw);

    lastShellView = shellV;
    lastStoreView = storeV;
    lastDesignerView = designerV;
    lastCanvasView = canvasV;

    if (
      prev !== null &&
      workspace === prev.workspace &&
      stageS === prev.stage &&
      canvasS === prev.canvas &&
      selectionS === prev.selection &&
      notesS === prev.notes &&
      sources === prev.sources &&
      designerS === prev.designer &&
      store === prev.store &&
      modals === prev.modals &&
      pipelineS === prev.pipeline &&
      sessionS === prev.session
    ) {
      return prev;
    }

    cachedState = {
      workspace,
      stage: stageS,
      canvas: canvasS,
      selection: selectionS,
      notes: notesS,
      sources,
      designer: designerS,
      store,
      modals,
      pipeline: pipelineS,
      session: sessionS,
    };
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
    if (
      !project ||
      project.surfaceKind === 'dom' ||
      project.engine === 'render-module' ||
      project.engine === 'custom' ||
      project.isCustom ||
      project.renderModuleId
    ) {
      return;
    }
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

  // ── Shared multi-context helpers ─────────────────────────────────────────────────────

  function captureRectsImpl(rects: Record<string, Box>): void {
    const prev = assembleState();
    group.batch(() => {
      stage.in.rectsCaptured({ rects });
      if (prev.canvas.pendingFit) {
        const { box, preserveLowerZoom } = resolvePendingFitTargetBox(prev, rects);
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
    });
  }

  function syncBoardImpl(
    canvases: readonly BoardCanvasItem[],
    activeCanvasId: string | null,
  ): void {
    group.batch(() => {
      stage.in.boardSynced({ canvases: [...canvases], activeCanvasId });
      canvas.in.framesSynced({ canvases: [...canvases], activeCanvasId });
    });
  }

  // ── Create live StageHost bridge & read-only HostBridge observer ─────────────────────

  stageBridgeRef = createStageHostBridge({
    sinks: {
      onHostAttached(hasAuthoring, hostGeneration) {
        stage.in.hostAttached({ hasAuthoring, hostGeneration });
      },
      onHostDetached(hostGeneration) {
        stage.in.hostDetached({ hostGeneration });
      },
      onDocumentLoaded(payload) {
        group.batch(() => {
          stage.in.stageLoaded({
            sceneIndex: payload.sceneIndex,
            entities: [...payload.entities],
            rects: { ...payload.rects },
            palette: [...payload.palette],
            dotCount: payload.dotCount,
          });
          studioShell.in.noticeCleared();
          if (opts.sessionClient && opts.buildFocusContext) {
            session.in.presenceSyncScheduled({ forcePreview: true, delayMs: 260 });
          }
        });
      },
      onLoadProgress(detail, value) {
        stage.in.stageLoadProgress({ detail, value });
      },
      onLoadFailed(said) {
        group.batch(() => {
          stage.in.stageLoadFailed();
          studioShell.in.noticeShown({ kind: "error", text: said });
        });
      },
      onRectsCaptured(rects) {
        captureRectsImpl({ ...rects });
      },
      onNodeRectsCaptured(nodeRects) {
        stage.in.nodeRectsCaptured({ nodeRects: { ...nodeRects } });
      },
      onInstanceRectsCaptured(instanceRects) {
        stage.in.instanceRectsCaptured({ instanceRects: { ...instanceRects } });
      },
      onPlaytestSynced(playtest) {
        stage.in.playtestSynced({ playtest });
      },
      onInspectorUpdated(sections) {
        stage.in.inspectorUpdated({ sections: [...sections] });
      },
      onComputedSynced(byNodeId, selectionRev) {
        stage.in.computedSynced({
          byNodeId: { ...byNodeId },
          selectionRev: selectionRev ?? null,
        });
      },
      onBoardSynced(canvases, activeCanvasId) {
        syncBoardImpl(canvases, activeCanvasId);
      },
      onBoardSnapshotted(projectId, hostGeneration, snapshot) {
        stage.in.boardSnapshotted({ projectId, hostGeneration, snapshot });
      },
      onLayersSynced(_surfaceId, layers) {
        stage.in.layersSynced({ layers: [...layers] });
      },
      onHistorySynced(canUndo, canRedo) {
        stage.in.historySynced({ canUndo, canRedo });
      },
      onCueFlashed(cueId, source) {
        stage.in.cueFlashed({ cueId, source });
      },
      onCutoutFinished(ok, text) {
        group.batch(() => {
          stage.in.cutoutFinished();
          studioShell.in.noticeShown({ kind: ok ? "info" : "error", text });
        });
      },
      onExportFinished(ok, text) {
        studioShell.in.noticeShown({ kind: ok ? "info" : "error", text });
      },
      onTimelineTicked(timeSeconds, tickOpts) {
        stage.in.timelineTicked({
          timeSeconds,
          ended: Boolean(tickOpts?.ended),
          direction: tickOpts?.direction ?? null,
        });
      },
    },
    getState: assembleState,
    getInspectSelectionRev: () => stage.views.docToken().inspectSelectionRev,
    telemetry,
    opts,
    onCutoutRequested: (req) =>
      stage.in.cutoutRequested({
        ...req,
        docRevision: stage.views.docToken().docRevision,
      }),
    onExportRequested: (bundleJson, filename, destination) =>
      stage.in.exportRequested({ bundleJson, filename, destination }),
    onSessionUndoRequested: () => stage.in.sessionUndoRequested(),
    onSessionRedoRequested: () => stage.in.sessionRedoRequested(),
    onSessionHistoryRestoreRequested: (cursor) =>
      stage.in.sessionHistoryRestoreRequested({ cursor }),
  });

  const hostBridgeObserver = createHostBridgeObserver(assembleState(), opts);

  // ── Targeted per-context observers (ZERO global `onGroupCommit` state diffing) ───────
  // Each observer subscribes ONLY to the specific Tinkertank context(s) it reads and coalesces
  // across multi-context `group.batch()` transactions via `group.deferNotify(...)`.
  // Result: 120Hz camera pan, 120Hz layer hover, notes typing, and designer token streaming
  // perform ZERO `assembleState()` diffs and wake ZERO unrelated observers.

  const initShellView = studioShell.views.ui();
  const initStageSlice = stage.views.slice();
  const initSessionSlice = session.views.slice();
  const initSelectionUi = selection.views.ui();
  const initCanvasUi = canvas.views.ui();
  const initPipelineUi = pipeline.views.ui();

  // @wall-allow-block: derived-memo
  let lastSyncedTokenKey = "";
  const observerMemo = {
    bookScreen: initShellView.screen,
    bookOpenProjectId: initShellView.openProjectId,
    bookHydrated: studioShell.views.storeUi().hydrated,
    bookProjects: initShellView.projects,
    bookOverrides: initStageSlice.overridesByProject,
    bookLayerModes: initPipelineUi.layerModesByKey,
    bookReloadNonce: initPipelineUi.reloadNonce,
    inspectPcPath: initSessionSlice.activePcPath,
    inspectPcTree: initSessionSlice.pcTree,
    inspectSessionRev: initStageSlice.sessionRev,
    inspectEntityId: initSelectionUi.entityId,
    inspectFocusedId: initSelectionUi.focusedEntityId,
    inspectSelectedRef: initSelectionUi.selectedRef,
    inspectDocVariants: initStageSlice.activeDocVariants,
    inspectPlaytest: initStageSlice.playtest,
    inspectInterface: initStageSlice.pcInterface,
    inspectVpWidth: initStageSlice.previewViewportWidth,
    inspectSceneIndex: initStageSlice.sceneIndex,
    inspectStyleMixin: initStageSlice.selectedStyleMixin,
    presPcPath: initSessionSlice.activePcPath,
    presSceneIndex: initStageSlice.sceneIndex,
    presEntityId: initSelectionUi.entityId,
    presPinId: initSelectionUi.pinId,
    presActiveCanvasId: initStageSlice.activeCanvasId,
    presDocVariants: initStageSlice.activeDocVariants,
    presPlaytest: initStageSlice.playtest,
    presRightTab: initShellView.rightPanelTab,
    presPreviewMode: initShellView.previewMode,
    presPlaying: initStageSlice.playing,
    presDoodles: initSessionSlice.doodleStrokes,
    presTransform: initCanvasUi.transform,
    persistOverrides: initStageSlice.overridesByProject,
    persistBoards: initStageSlice.renderBoardsByProject,
    persistProjects: initShellView.projects,
    canvasZoom: initCanvasUi.transform.z,
    canvasWidth: initCanvasUi.size.width,
    canvasHeight: initCanvasUi.size.height,
    selEntityId: initSelectionUi.entityId,
    selEntityIds: initSelectionUi.entityIds,
    selFocusedId: initSelectionUi.focusedEntityId,
    selSelectedRef: initSelectionUi.selectedRef,
    selScopeStack: initSelectionUi.scopeStack,
    selPinId: initSelectionUi.pinId,
  };

  const flushBookLoad = () => {
    if (disposed) return;
    const w = studioShell.views.ui();
    const stHydrated = studioShell.views.storeUi().hydrated;
    const st = stage.views.slice();
    const p = pipeline.views.ui();
    if (
      w.screen === observerMemo.bookScreen &&
      w.openProjectId === observerMemo.bookOpenProjectId &&
      stHydrated === observerMemo.bookHydrated &&
      w.projects === observerMemo.bookProjects &&
      st.overridesByProject === observerMemo.bookOverrides &&
      p.layerModesByKey === observerMemo.bookLayerModes &&
      p.reloadNonce === observerMemo.bookReloadNonce
    ) {
      return;
    }
    observerMemo.bookScreen = w.screen;
    observerMemo.bookOpenProjectId = w.openProjectId;
    observerMemo.bookHydrated = stHydrated;
    observerMemo.bookProjects = w.projects;
    observerMemo.bookOverrides = st.overridesByProject;
    observerMemo.bookLayerModes = p.layerModesByKey;
    observerMemo.bookReloadNonce = p.reloadNonce;
    triggerBookLoadIfNeeded(assembleState(), false);
  };

  const flushPaperclipInspection = () => {
    if (disposed || !opts.sessionClient) return;
    const sess = session.views.slice();
    const sel = selection.views.ui();
    const st = stage.views.slice();

    const interfaceInputsChanged =
      sess.activePcPath !== observerMemo.inspectPcPath ||
      sess.pcTree?.revision !== observerMemo.inspectPcTree?.revision ||
      st.sessionRev !== observerMemo.inspectSessionRev;

    const nodeInputsChanged =
      sel.entityId !== observerMemo.inspectEntityId ||
      sel.focusedEntityId !== observerMemo.inspectFocusedId ||
      sel.selectedRef !== observerMemo.inspectSelectedRef ||
      sess.pcTree !== observerMemo.inspectPcTree ||
      sess.activePcPath !== observerMemo.inspectPcPath ||
      st.activeDocVariants !== observerMemo.inspectDocVariants ||
      st.playtest !== observerMemo.inspectPlaytest ||
      st.pcInterface !== observerMemo.inspectInterface ||
      st.previewViewportWidth !== observerMemo.inspectVpWidth ||
      st.sceneIndex !== observerMemo.inspectSceneIndex ||
      st.sessionRev !== observerMemo.inspectSessionRev;

    const mixinInputsChanged =
      st.selectedStyleMixin !== observerMemo.inspectStyleMixin ||
      sess.pcTree !== observerMemo.inspectPcTree ||
      sess.activePcPath !== observerMemo.inspectPcPath ||
      st.activeDocVariants !== observerMemo.inspectDocVariants ||
      st.sessionRev !== observerMemo.inspectSessionRev;

    observerMemo.inspectPcPath = sess.activePcPath;
    observerMemo.inspectPcTree = sess.pcTree;
    observerMemo.inspectSessionRev = st.sessionRev;
    observerMemo.inspectEntityId = sel.entityId;
    observerMemo.inspectFocusedId = sel.focusedEntityId;
    observerMemo.inspectSelectedRef = sel.selectedRef;
    observerMemo.inspectDocVariants = st.activeDocVariants;
    observerMemo.inspectPlaytest = st.playtest;
    observerMemo.inspectInterface = st.pcInterface;
    observerMemo.inspectVpWidth = st.previewViewportWidth;
    observerMemo.inspectSceneIndex = st.sceneIndex;
    observerMemo.inspectStyleMixin = st.selectedStyleMixin;

    if (!interfaceInputsChanged && !nodeInputsChanged && !mixinInputsChanged) return;
    const state = assembleState();
    const keys = stage.views.syncKeys();
    const entry = sess.activePcPath ?? opts.getFallbackPcPath?.() ?? null;
    const rev = Math.max(
      sess.pcTree?.revision ?? 0,
      st.sessionRev,
      opts.initialSessionSnapshot?.rev ?? 0,
    );

    group.batch(() => {
      if (interfaceInputsChanged) {
        if (!keys.hasFetched || entry !== keys.lastEntry || (rev !== 0 && rev !== keys.lastRev)) {
          stage.in.pcInterfaceRequested({ entry, rev });
        }
      }

      if (nodeInputsChanged) {
        const selectedId = sel.focusedEntityId ?? sel.entityId ?? null;
        const inspectVirtId = selectedId
          ? resolveScopedInspectVirtId(
              sess.pcTree,
              selectedId,
              st.sceneIndex,
              sel.selectedRef?.mountPath,
            )
          : null;
        const resolvedNode =
          inspectVirtId && sess.pcTree
            ? resolvePcNodeByRuntimeId(sess.pcTree, inspectVirtId, st.sceneIndex)
            : null;
        const shadowOwnerNode =
          inspectVirtId && inspectVirtId.includes('.') && sess.pcTree
            ? resolvePcNodeByRuntimeId(sess.pcTree, inspectVirtId.split('.')[0]!, st.sceneIndex)
            : null;
        const isShadowPath = Boolean(inspectVirtId && inspectVirtId.includes('.') && shadowOwnerNode);
        const existsInTree =
          !inspectVirtId || !sess.pcTree || Boolean(resolvedNode) || Boolean(shadowOwnerNode);
        const virtId = isShadowPath ? inspectVirtId : (resolvedNode?.virtId ?? inspectVirtId);
        const resolvedEntry =
          sess.pcTree?.entry ??
          sess.activePcPath ??
          st.pcInterface?.entry ??
          opts.getFallbackPcPath?.() ??
          null;
        if (!virtId || !resolvedEntry || !existsInTree) {
          if (keys.lastEvalKey !== '' || st.pcInspectedNode !== null) {
            stage.in.pcInspectCleared();
          }
        } else {
          const activeVariants = selectActiveVariantCombo(state);
          const hasVariant = (needle: string) =>
            activeVariants.some((v) => v.split(/[.:]/).pop()?.toLowerCase() === needle);
          const vpWidth =
            typeof st.previewViewportWidth === 'number' && st.previewViewportWidth > 0
              ? st.previewViewportWidth
              : undefined;
          const activeTarget = st.pcInterface?.target ?? 'html';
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
          const evalKey = `${resolvedEntry}::${virtId}::${activeVariants.join(',')}::env=${envKey}::rev=${rev}`;
          if (evalKey !== keys.lastEvalKey) {
            stage.in.pcInspectRequested({
              evalKey,
              entry: resolvedEntry,
              virtId,
              activeVariants,
              environment,
            });
          }
        }
      }

      if (mixinInputsChanged) {
        const mixin = st.selectedStyleMixin;
        if (!mixin) {
          if (keys.lastStyleKey !== '' || st.pcInspectedStyleMixin !== null) {
            stage.in.pcStyleMixinCleared();
          }
        } else {
          const activeVariants = selectActiveVariantCombo(state);
          const styleKey = `${entry ?? ''}|${mixin.file}|${mixin.name}|r${rev}|v:${activeVariants.join(',')}`;
          if (styleKey !== keys.lastStyleKey) {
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
    });
  };

  const flushPresence = () => {
    if (disposed || !opts.sessionClient || !opts.buildFocusContext) return;
    const sess = session.views.slice();
    const sel = selection.views.ui();
    const st = stage.views.slice();
    const w = studioShell.views.ui();
    const cv = canvas.views.ui();

    const forcePreview =
      sess.activePcPath !== observerMemo.presPcPath || st.sceneIndex !== observerMemo.presSceneIndex;
    const selectionChanged = sel.entityId !== observerMemo.presEntityId;
    const focusChanged =
      forcePreview ||
      selectionChanged ||
      sel.pinId !== observerMemo.presPinId ||
      st.activeCanvasId !== observerMemo.presActiveCanvasId ||
      st.activeDocVariants !== observerMemo.presDocVariants ||
      st.playtest !== observerMemo.presPlaytest ||
      w.rightPanelTab !== observerMemo.presRightTab ||
      w.previewMode !== observerMemo.presPreviewMode ||
      st.playing !== observerMemo.presPlaying ||
      sess.doodleStrokes !== observerMemo.presDoodles;
    const transformChanged = cv.transform !== observerMemo.presTransform;

    observerMemo.presPcPath = sess.activePcPath;
    observerMemo.presSceneIndex = st.sceneIndex;
    observerMemo.presEntityId = sel.entityId;
    observerMemo.presPinId = sel.pinId;
    observerMemo.presActiveCanvasId = st.activeCanvasId;
    observerMemo.presDocVariants = st.activeDocVariants;
    observerMemo.presPlaytest = st.playtest;
    observerMemo.presRightTab = w.rightPanelTab;
    observerMemo.presPreviewMode = w.previewMode;
    observerMemo.presPlaying = st.playing;
    observerMemo.presDoodles = sess.doodleStrokes;
    observerMemo.presTransform = cv.transform;

    if (focusChanged) {
      const isSelectionOnly = selectionChanged && !forcePreview;
      session.in.presenceSyncScheduled({
        forcePreview,
        delayMs: forcePreview ? 260 : isSelectionOnly ? 40 : 160,
      });
    } else if (
      transformChanged &&
      sess.collaborators.length > 0 &&
      session.views.ui().presenceState === 'idle'
    ) {
      session.in.presenceSyncScheduled({ forcePreview: false, delayMs: 450 });
    }
  };

  const flushPersistence = () => {
    if (disposed || !shellHostBundle.storeEnabled) return;
    const storeView = studioShell.views.storeUi();
    if (!storeView.hydrated) return;
    const w = studioShell.views.ui();
    const st = stage.views.slice();
    if (
      st.overridesByProject === observerMemo.persistOverrides &&
      st.renderBoardsByProject === observerMemo.persistBoards &&
      w.projects === observerMemo.persistProjects
    ) {
      return;
    }
    observerMemo.persistOverrides = st.overridesByProject;
    observerMemo.persistBoards = st.renderBoardsByProject;
    observerMemo.persistProjects = w.projects;
    studioShell.in.studioStateDirtied({
      overrides: st.overridesByProject,
      customProjects: w.projects.filter((p) => p.isCustom),
      renderBoards: st.renderBoardsByProject,
    });
  };

  const flushStageCanvas = () => {
    if (!disposed) stageBridgeRef?.syncCanvas(assembleState());
  };
  const flushStageShell = () => {
    if (!disposed) stageBridgeRef?.syncShell(assembleState());
  };
  const flushStageSelection = () => {
    if (!disposed) stageBridgeRef?.syncSelection(assembleState());
  };
  const flushStageSlice = () => {
    if (!disposed) stageBridgeRef?.syncStage(assembleState());
  };
  const flushHostBridge = () => {
    if (!disposed) hostBridgeObserver(assembleState());
  };

  // 1. Canvas subscriber: ZERO work during 120Hz pan (x/y only) unless collaborators are present!
  const unsubCanvas = canvas.subscribe(() => {
    if (disposed) return;
    const cv = canvas.views.ui();
    const zOrSizeChanged =
      cv.transform.z !== observerMemo.canvasZoom ||
      cv.size.width !== observerMemo.canvasWidth ||
      cv.size.height !== observerMemo.canvasHeight;
    if (zOrSizeChanged) {
      observerMemo.canvasZoom = cv.transform.z;
      observerMemo.canvasWidth = cv.size.width;
      observerMemo.canvasHeight = cv.size.height;
      group.deferNotify(flushStageCanvas);
    }
    if (
      opts.sessionClient &&
      opts.buildFocusContext &&
      cv.transform !== observerMemo.presTransform &&
      session.views.slice().collaborators.length > 0 &&
      session.views.ui().presenceState === 'idle'
    ) {
      group.deferNotify(flushPresence);
    }
  });

  // 2. Selection subscriber: ZERO work during 120Hz hover (`hoveredEntityId` only)!
  const unsubSelection = selection.subscribe(() => {
    if (disposed) return;
    const sel = selection.views.ui();
    const nonHoverChanged =
      sel.entityId !== observerMemo.selEntityId ||
      sel.entityIds !== observerMemo.selEntityIds ||
      sel.focusedEntityId !== observerMemo.selFocusedId ||
      sel.selectedRef !== observerMemo.selSelectedRef ||
      sel.scopeStack !== observerMemo.selScopeStack ||
      sel.pinId !== observerMemo.selPinId;
    if (!nonHoverChanged) return;
    observerMemo.selEntityId = sel.entityId;
    observerMemo.selEntityIds = sel.entityIds;
    observerMemo.selFocusedId = sel.focusedEntityId;
    observerMemo.selSelectedRef = sel.selectedRef;
    observerMemo.selScopeStack = sel.scopeStack;
    observerMemo.selPinId = sel.pinId;
    group.deferNotify(flushPaperclipInspection);
    group.deferNotify(flushPresence);
    group.deferNotify(flushStageSelection);
    group.deferNotify(flushHostBridge);
  });

  // 3. Stage subscriber: docToken -> designer, plus targeted book/inspect/presence/persistence/host sync
  const unsubStage = stage.subscribe(() => {
    if (disposed) return;
    const tok = stage.views.docToken();
    const tokenKey = `${tok.activeProjectId ?? ""}|${tok.hostGeneration}|${tok.docRevision}`;
    if (tokenKey !== lastSyncedTokenKey) {
      lastSyncedTokenKey = tokenKey;
      designer.in.stageTokenSynced({
        projectId: tok.activeProjectId,
        hostGeneration: tok.hostGeneration,
        docRevision: tok.docRevision,
      });
    }
    group.deferNotify(flushBookLoad);
    group.deferNotify(flushPaperclipInspection);
    group.deferNotify(flushPresence);
    group.deferNotify(flushPersistence);
    group.deferNotify(flushStageSlice);
    group.deferNotify(flushHostBridge);
  });

  // 4. Session subscriber: Paperclip inspection, presence, and host bridge
  const unsubSession = session.subscribe(() => {
    if (disposed) return;
    group.deferNotify(flushPaperclipInspection);
    group.deferNotify(flushPresence);
    group.deferNotify(flushHostBridge);
  });

  // 5. StudioShell subscriber: book load, presence, persistence, stage shell, host bridge
  const unsubShell = studioShell.subscribe(() => {
    if (disposed) return;
    group.deferNotify(flushBookLoad);
    group.deferNotify(flushPresence);
    group.deferNotify(flushPersistence);
    group.deferNotify(flushStageShell);
    group.deferNotify(flushHostBridge);
  });

  // 6. Pipeline subscriber: ONLY book load
  const unsubPipeline = pipeline.subscribe(() => {
    if (disposed) return;
    group.deferNotify(flushBookLoad);
  });

  // 7. External `studio.subscribe(listener)` bridge:
  // Subscribes ONLY to the 9 core/domain contexts (NOT `layer: ui` panel contexts sharing `group`),
  // so UI-local transitions inside the unified `StudioMachineGroup` never trigger redundant
  // `assembleState()` cycles or feedback loops, while keeping atomic `group.deferNotify` batching.
  const flushExternalListeners = () => {
    if (disposed || listeners.size === 0) return;
    const settled = assembleState();
    for (const listener of Array.from(listeners)) {
      listener(settled);
    }
  };
  const scheduleExternalListeners = () => {
    if (disposed || listeners.size === 0) return;
    group.deferNotify(flushExternalListeners);
  };
  const coreExternalUnsubs = [
    studioShell.subscribe(scheduleExternalListeners),
    catalog.subscribe(scheduleExternalListeners),
    pipeline.subscribe(scheduleExternalListeners),
    designer.subscribe(scheduleExternalListeners),
    session.subscribe(scheduleExternalListeners),
    notes.subscribe(scheduleExternalListeners),
    stage.subscribe(scheduleExternalListeners),
    selection.subscribe(scheduleExternalListeners),
    canvas.subscribe(scheduleExternalListeners),
  ];
  const unsubGroup = () => {
    for (const u of coreExternalUnsubs) u();
  };

  // ── Atomic multi-context actions & direct StageHost commands ─────────────────────────

  const actions: StudioActions = {
    appOpened(req) {
      if (disposed) return;
      const at = nowIso();
      const openedProj = req.projectId
        ? req.projects.find((p) => p.id === req.projectId) ?? null
        : null;
      group.batch(() => {
        studioShell.in.appOpened({
          storeEnabled: shellHostBundle.storeEnabled,
          projectId: req.projectId ?? null,
          projects: req.projects,
          now: at,
        });
        pipeline.in.appOpened({ enabled: Boolean(pipelineEnabled && hasPipelineFetch) });
        if (opts.sessionStatus) designer.in.appOpened();
        if (openedProj) {
          notes.in.seedEnsured({ project: openedProj, at });
        }
      });
    },
    openProject(projectId) {
      if (disposed) return;
      const prev = assembleState();
      const at = nowIso();
      const targetProj = prev.workspace.projects.find((p) => p.id === projectId) ?? null;
      group.batch(() => {
        studioShell.in.projectOpened({ projectId, now: at });
        if (!targetProj && prev.workspace.projects.length > 0) return;
        const nextIsSessionDoc = Boolean(
          targetProj?.pcPath ||
            prev.session.pcPages.length > 0 ||
            prev.stage.sessionHistory.length > 0,
        );
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.projectOpened();
        stage.in.projectOpened({ projectId, isSessionDoc: nextIsSessionDoc });
        if (targetProj) {
          notes.in.seedEnsured({ project: targetProj, at });
        }
      });
    },
    goHome() {
      if (disposed) return;
      const at = nowIso();
      group.batch(() => {
        studioShell.in.homePressed({ now: at });
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.homePressed();
        stage.in.homePressed();
      });
    },
    submitNewProject(req) {
      if (disposed) return;
      const id = nextId();
      const at = nowIso();
      const newId = `custom-${id}`;
      group.batch(() => {
        studioShell.in.newProjectSubmitted({
          id,
          title: req.title,
          imageDataUrl: req.imageDataUrl ?? null,
          now: at,
        });
        pipeline.in.resetToCanvas();
        selection.in.selectionReset();
        canvas.in.projectOpened();
        stage.in.projectOpened({ projectId: newId, isSessionDoc: false });
      });
    },
    saveDoodle(req) {
      if (disposed) return;
      const prev = assembleState();
      const id = nextId();
      group.batch(() => {
        studioShell.in.doodleSaved({ callId: id });
        notes.in.attachmentAdded({
          id,
          name: req.title,
          url: req.dataUrl,
          kind: "image",
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.doodleSaveRequested({
            callId: id,
            projectId: prev.workspace.openProjectId,
            title: req.title,
            dataUrl: req.dataUrl,
          });
        }
      });
    },
    togglePreview(active) {
      if (disposed) return;
      const prev = assembleState();
      const nextPreview = typeof active === "boolean" ? active : !prev.workspace.previewMode;
      group.batch(() => {
        studioShell.in.previewToggled({ active: active ?? null });
        selection.in.pinDraftDismissed();
        canvas.in.commentModeExited();
        stage.in.previewToggled({ enteringPreview: nextPreview });
      });
    },
    hydrateStore(req) {
      if (disposed) return;
      const prev = assembleState();
      const isSessionDoc = selectIsSessionUndoDoc(prev);
      group.batch(() => {
        studioShell.in.storeHydrated({ customProjects: req.customProjects });
        stage.in.storeHydrated({
          overridesByProject: req.overridesByProject,
          renderBoardsByProject: req.renderBoardsByProject ?? null,
          openProjectId: prev.workspace.openProjectId,
          isSessionDoc,
        });
      });
    },
    escapePressed() {
      if (disposed) return;
      if (studioShell.views.ui().topBarPopover !== "none") {
        studioShell.in.topBarPopoverClosed();
        return;
      }
      const prev = assembleState();
      const decision: EscapeDecision = decideEscapeCore(buildEscapeContext(prev));
      group.batch(() => {
        switch (decision.kind) {
          case "exitPreviewMode":
            studioShell.in.previewExited();
            return;
          case "closeDesignPopover":
            studioShell.in.designPopoverClosed();
            return;
          case "closeShortcutsModal":
            studioShell.in.shortcutsModalClosed();
            return;
          case "closeBlockingModal":
            studioShell.in.blockingModalsClosed();
            return;
          case "exitCommentPlacement":
            canvas.in.commentModeExited();
            return;
          case "exitDoodleMode":
            session.in.doodleModeChanged({ mode: "off" });
            stage.in.escapeApplied({ kind: "exitDoodleMode" });
            return;
          case "exitFollowMode":
            session.in.followEscaped();
            return;
          case "clearTimelineSelection":
            stage.in.escapeApplied({ kind: "clearTimelineSelection" });
            return;
          case "closeDockLens":
            stage.in.escapeApplied({ kind: "closeDockLens" });
            return;
          case "clearStyleMixin":
            stage.in.escapeApplied({ kind: "clearStyleMixin" });
            return;
          case "unwindSelection":
            selection.in.unwindRequested();
            return;
          case "noop":
            session.in.attentionDismissed();
            return;
        }
      });
    },

    // ── Designer & Notes ───────────────────────────────────────────────────────────────
    queueMessage(req) {
      if (disposed) return;
      const id = nextId();
      const at = nowIso();
      const attachments = req.attachments ?? [];
      group.batch(() => {
        designer.in.messageQueued({
          id: `queue-${id}`,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId: req.pinId,
          text: req.text,
          attachments,
          queuedAt: at,
        });
        notes.in.attachmentsCleared();
      });
    },
    steerQueuedMessage(req) {
      if (disposed) return;
      const prev = assembleState();
      const id = nextId();
      const at = nowIso();
      const attachments = req.attachments ?? [];
      const hasLiveAgent = prev.session.collaborators.some((c) => c.kind === "agent");
      group.batch(() => {
        notes.in.messageCommitted({
          id,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId: req.pinId,
          isRule: false,
          text: req.text,
          attachments,
          clearAttachments: false,
          at,
        });
        const tok = stage.views.docToken();
        designer.in.queuedMessageSteered({
          callId: id,
          at,
          id: req.queueId,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId: req.pinId,
          text: req.text,
          attachments,
          hasLiveAgent,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
        });
      });
    },
    cancelTurn() {
      if (disposed) return;
      group.batch(() => {
        designer.in.turnCancelled();
        session.in.turnCancelled();
      });
    },
    flagRefinement(req) {
      if (disposed) return;
      const id = nextId();
      group.batch(() => {
        studioShell.in.pendingStarted({ callId: id, what: "refinementFlagged" });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.escalationSaveRequested({
            callId: id,
            projectId: req.projectId,
            projectTitle: req.projectTitle,
            entityId: req.entityId,
            title: req.title,
            userRequest: req.userRequest,
            whyBlocked: req.whyBlocked,
          });
        }
      });
    },
    proposePatch(req) {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      const isSessionDoc = selectIsSessionUndoDoc(prev);
      stage.in.patchProposed({
        projectId: req.projectId,
        project: toStageProjectRef(
          prev.workspace.projects.find((p) => p.id === req.projectId) ?? openProj,
        ),
        patch: req.patch,
        paintings: req.paintings ?? null,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc,
      });
    },
    finishTurn(req) {
      if (disposed) return;
      group.batch(() => {
        designer.in.turnSettled({ callId: req.callId, error: null });
        notes.in.turnReplyMerged({ noteId: req.noteId, reply: req.reply });
        studioShell.in.pendingCleared({ callId: req.callId });
        session.in.turnFinishedDimDoodles();
      });
    },
    failTurn(req) {
      if (disposed) return;
      group.batch(() => {
        designer.in.turnSettled({ callId: req.callId, error: req.said });
        studioShell.in.pendingFailed({ callId: req.callId, said: req.said });
      });
    },
    submitPin(req) {
      if (disposed) return;
      const prev = assembleState();
      const id = nextId();
      const at = nowIso();
      const pinId = `pin-${id}`;
      const hasLiveAgent = prev.session.collaborators.some((c) => c.kind === "agent");
      group.batch(() => {
        studioShell.in.pendingStarted({ callId: id, what: "pinSubmitted" });
        selection.in.pinDraftDismissed();
        notes.in.pinSubmitted({
          id,
          projectId: req.projectId,
          entityId: req.entityId,
          x: req.x,
          y: req.y,
          anchor: req.anchor ?? null,
          isRule: req.isRule,
          text: req.text,
          at,
        });
        if (opts.onRoomCreateThread) {
          notes.in.threadCreateRequested({
            id: pinId,
            anchor: req.anchor ?? null,
            text: req.text,
            messageId: `msg-${id}`,
          });
        }
        const tokPin = stage.views.docToken();
        designer.in.turnRequested({
          callId: id,
          at,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId,
          text: req.text,
          anchor: req.anchor ?? null,
          attachments: [],
          hasLiveAgent,
          noteOnly: req.isRule,
          hostGeneration: tokPin.hostGeneration,
          docRevision: tokPin.docRevision,
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.notesPersistRequested({
            callId: id,
            notes: notes.views.slice().items.filter((n) => !n.isSeed),
          });
        }
        if (opts.sessionClient && opts.buildFocusContext) {
          session.in.presenceSyncFlushed({ forcePreview: true });
        }
      });
    },
    submitMessage(req) {
      if (disposed) return;
      const prev = assembleState();
      const id = nextId();
      const at = nowIso();
      const attachments = req.attachments ?? [];
      const hasLiveAgent = prev.session.collaborators.some((c) => c.kind === "agent");
      group.batch(() => {
        studioShell.in.pendingStarted({ callId: id, what: "messageSubmitted" });
        notes.in.messageCommitted({
          id,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId: req.pinId,
          isRule: req.isRule,
          text: req.text,
          attachments,
          clearAttachments: true,
          at,
        });
        if (opts.onRoomPostMessage) {
          const activeDoc = prev.session.activePcPath ?? null;
          const visibleDoodles = filterDoodleStrokesForDoc(prev.session.doodleStrokes, activeDoc);
          const messageText =
            !req.pinId && visibleDoodles.length > 0 && !prev.session.doodlesDimmed
              ? `[Canvas sketches attached: ${visibleDoodles.length} stroke${visibleDoodles.length === 1 ? "" : "s"} on ${activeDoc ?? "active canvas"}]\n\n${req.text}`
              : req.text;
          notes.in.messagePostRequested({
            threadId: req.pinId ?? "main",
            text: messageText,
            messageId: `msg-${id}`,
          });
        }
        const tokMsg = stage.views.docToken();
        designer.in.turnRequested({
          callId: id,
          at,
          projectId: req.projectId,
          entityId: req.entityId,
          pinId: req.pinId,
          text: req.text,
          anchor: null,
          attachments,
          hasLiveAgent,
          noteOnly: false,
          hostGeneration: tokMsg.hostGeneration,
          docRevision: tokMsg.docRevision,
        });
        if (shellHostBundle.storeEnabled) {
          studioShell.in.notesPersistRequested({
            callId: id,
            notes: notes.views.slice().items.filter((n) => !n.isSeed),
          });
        }
        if (opts.sessionClient && opts.buildFocusContext) {
          session.in.presenceSyncFlushed({ forcePreview: true });
        }
      });
    },
    resolvePin(threadId, resolved) {
      if (disposed) return;
      group.batch(() => {
        notes.in.pinResolved({ threadId, resolved });
        if (opts.onRoomResolveThread) {
          notes.in.threadResolveRequested({ threadId, resolved });
        }
      });
    },
    cancelPin(threadId) {
      if (disposed || !opts.onRoomCancelThread) return;
      notes.in.threadCancelRequested({ threadId });
    },
    revertPin(txId, txGroupId) {
      if (disposed || !opts.onRoomRevertTx) return;
      notes.in.txRevertRequested({ txId, txGroupId: txGroupId ?? null });
    },
    syncRoom(req) {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      group.batch(() => {
        notes.in.roomSynced({
          projectId: req.projectId,
          threads: req.threads,
          messages: req.messages,
          activeProject: openProj ?? null,
          at: nowIso(),
        });
        session.in.roomThreadsReadCursorsSynced({ threads: req.threads });
      });
    },
    receiveChatDelta(req) {
      if (disposed) return;
      const prev = assembleState();
      notes.in.chatDeltaReceived({
        projectId: prev.workspace.openProjectId,
        turnId: req.turnId,
        threadId: req.threadId ?? null,
        text: req.text,
        streaming: req.streaming,
        at: nowIso(),
      });
    },
    pickVariation(req) {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      const isSessionDoc = selectIsSessionUndoDoc(prev);
      const note = prev.notes.items.find((n) => n.id === req.noteId);
      const reply = note?.replies.find((r) => r.id === req.replyId);
      const choice = reply?.choices?.find((c) => c.id === req.choiceId);
      group.batch(() => {
        notes.in.variationPicked({
          noteId: req.noteId,
          replyId: req.replyId,
          choiceId: req.choiceId,
          isCraftedCanvas: Boolean(openProj?.pipeline?.canvas),
        });
        selection.in.selectionReset();
        stage.in.variationPicked({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          choiceId: req.choiceId,
          choiceUrl: req.choiceUrl ?? choice?.url ?? null,
          choiceLabel: req.choiceLabel ?? choice?.label ?? null,
          isSessionDoc,
        });
      });
    },

    // ── Selection & Canvas ─────────────────────────────────────────────────────────────
    pushScope(scope) {
      if (disposed) return;
      const prev = assembleState();
      const inspectedArgs =
        prev.stage.pcInspectedNode?.args &&
        Object.keys(prev.stage.pcInspectedNode.args).length > 0
          ? { ...prev.stage.pcInspectedNode.args }
          : null;
      selection.in.scopePushed({ scope, inspectedMountArgs: inspectedArgs });
    },
    remapScope(idRemap, validVirtIds) {
      if (disposed) return;
      group.batch(() => {
        selection.in.scopeRemapped({
          idRemap,
          validVirtIds: validVirtIds ? [...validVirtIds] : null,
        });
        stage.in.scopeRemapped({ idRemap });
      });
    },
    selectEntity(entityId, selectOpts) {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const ref = selectOpts?.ref ?? null;
      const mode = selectOpts?.mode ?? "replace";
      const resolvedId = entityId ?? (ref ? (ref.virtId ?? ref.runtimeId) : null);
      const canonicalAliases = buildCanonicalAliases(prev, [resolvedId]);
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, topScope);
      const ctx: CoreSelectionContext | null =
        canonicalAliases || componentScopeMembers !== null
          ? { canonicalAliases, componentScopeMembers }
          : null;
      group.batch(() => {
        selection.in.entitySelected({ entityId: resolvedId, ref, mode, ctx });
        stage.in.entitySelected({ hasTarget: Boolean(entityId || ref), mode });
      });
    },
    startMarquee(req) {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, req);
      const baseIds =
        prev.selection.entityIds.length > 0
          ? prev.selection.entityIds
          : prev.selection.entityId
            ? [prev.selection.entityId]
            : [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, req.additive ? baseIds : []);
      selection.in.marqueeStarted({
        additive: req.additive,
        hits,
        ctx: {
          canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
          componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
          fallbackNodeRefs: mergedFallback,
        },
      });
    },
    updateMarquee(req) {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, req);
      const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, req.additive ? baseIds : []);
      selection.in.marqueeUpdated({
        additive: req.additive,
        hits,
        ctx: {
          canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
          componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
          fallbackNodeRefs: mergedFallback,
        },
      });
    },
    commitMarquee(req) {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(prev, req);
      const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(prev, hits, req.additive ? baseIds : []);
      selection.in.marqueeCommitted({
        additive: req.additive,
        hits,
        ctx: {
          canonicalAliases: buildCanonicalAliases(prev, hits.map((h) => h.id)),
          componentScopeMembers: collectComponentScopeMembers(prev.session.pcTree, topScope),
          fallbackNodeRefs: mergedFallback,
        },
      });
    },
    cancelMarquee() {
      if (disposed) return;
      const prev = assembleState();
      selection.in.marqueeCancelled({ validEntityIds: collectValidEntityIds(prev) });
    },
    selectAll() {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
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
    },
    removeEntitySelection(entityId) {
      if (disposed) return;
      const prev = assembleState();
      const canonicalAliases = buildCanonicalAliases(prev, [entityId]);
      selection.in.entitySelectionRemoved({
        entityId,
        ctx: canonicalAliases ? { canonicalAliases } : null,
      });
    },
    selectCanvas(canvasId) {
      if (disposed) return;
      group.batch(() => {
        selection.in.canvasSelected();
        canvas.in.frameSelected({ frameId: canvasId });
        stage.in.canvasSelected();
      });
      stageBridgeRef?.commands.selectCanvas(canvasId);
    },
    moveCanvas(canvasId, x, y) {
      if (disposed) return;
      canvas.in.frameMoved({ frameId: canvasId, x, y });
      stageBridgeRef?.commands.moveCanvas(canvasId, x, y);
    },
    deleteEntity(entityId) {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      const isSessionDoc = selectIsSessionUndoDoc(prev);
      const canonicalAliases = buildCanonicalAliases(prev, [entityId]);
      group.batch(() => {
        selection.in.entityDeleted({
          entityId,
          ctx: canonicalAliases ? { canonicalAliases } : null,
        });
        stage.in.entityDeleted({
          projectId: prev.workspace.openProjectId,
          project: toStageProjectRef(openProj),
          entityId,
          evId: nextId(),
          evAt: nowIso(),
          isSessionDoc,
        });
      });
      stageBridgeRef?.commands.flushEntityHoldTransform(
        entityId,
        "entity.delete",
        prev,
        assembleState(),
      );
    },
    selectPin(pinId) {
      if (disposed) return;
      const prev = assembleState();
      const pin = pinId ? prev.notes.items.find((n) => n.id === pinId) : null;
      const targetEntityId =
        pin?.entityId ?? readThreadAnchorTarget(pin?.anchor)?.entityId ?? null;
      selection.in.pinSelected({ pinId, targetEntityId });
    },
    toggleCommentMode() {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        if (prev.canvas.placingComment) selection.in.pinDraftDismissed();
        canvas.in.commentModeToggled({ active: null });
        session.in.doodleModeChanged({ mode: "off" });
      });
    },
    clickCanvas(req) {
      if (disposed) return;
      const prev = assembleState();
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const activeTransform = prev.workspace.previewMode
        ? { x: 0, y: 0, z: 1 }
        : prev.canvas.transform;
      const stagePoint = getScaledPoint(req.point, activeTransform);
      const nx = Math.max(
        0.03,
        Math.min(0.97, stagePoint.x / Math.max(1, prev.canvas.size.width)),
      );
      const ny = Math.max(
        0.08,
        Math.min(0.92, stagePoint.y / Math.max(1, prev.canvas.size.height)),
      );
      const hit = hitTestEntity(prev, req.point);

      if (prev.canvas.placingComment) {
        const hitTarget = req.hitTarget ?? null;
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
          (req.hitTarget === undefined ? selectedVirtualLayer : null);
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
        if (req.shiftKey) {
          const canonicalAliases = buildCanonicalAliases(prev, [hit.id]);
          const componentScopeMembers =
            topScope?.kind === "component"
              ? topScope.liveInstanceEntityId
                ? [topScope.liveInstanceEntityId]
                : []
              : null;
          selection.in.entitySelected({
            entityId: hit.id,
            ref: null,
            mode: "toggle",
            ctx: { canonicalAliases, componentScopeMembers },
          });
          return;
        }
        if (
          topScope?.kind === "component" &&
          topScope.liveInstanceEntityId &&
          hit.id === topScope.liveInstanceEntityId
        ) {
          selection.in.componentLiveInstanceClicked({
            entityId: topScope.componentVirtId ?? prev.selection.entityId,
          });
          return;
        }
        const componentScopeMembers =
          topScope?.kind === "component"
            ? topScope.liveInstanceEntityId
              ? [topScope.liveInstanceEntityId]
              : []
            : null;
        selection.in.entitySelected({
          entityId: hit.id,
          ref: null,
          mode: "replace",
          ctx: componentScopeMembers !== null ? { componentScopeMembers } : null,
        });
        return;
      }
      if (req.shiftKey) return;
      selection.in.entitySelected({ entityId: null, ref: null, mode: "replace", ctx: null });
    },
    resizeCanvas(req) {
      if (disposed) return;
      const prev = assembleState();
      const nextWidth = req.viewportWidth ?? req.size.width;
      group.batch(() => {
        studioShell.in.canvasResized({ width: nextWidth });
        const afterShell = studioShell.views.ui();
        const validSize = req.size.width > 0 && req.size.height > 0;
        const { box: fitBox, preserveLowerZoom } =
          validSize && prev.canvas.pendingFit
            ? resolvePendingFitTargetBox(prev, prev.stage.rects)
            : { box: null, preserveLowerZoom: false };
        canvas.in.canvasResized({
          width: req.size.width,
          height: req.size.height,
          fitBox,
          preserveLowerZoom,
          leftOpen: afterShell.leftPanelOpen,
          rightOpen: afterShell.rightPanelOpen,
          leftWidth: afterShell.leftPanelWidth,
          rightWidth: afterShell.rightPanelWidth,
        });
      });
    },
    requestAutoFit(target) {
      if (disposed) return;
      const resolved = target ?? { kind: "all" as const };
      if (resolved.kind === "target") {
        canvas.in.fitTargetArmed({ targetId: resolved.targetId, fitZoom: resolved.fitZoom });
      } else {
        canvas.in.fitAllArmed();
      }
    },
    panCanvas(req) {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        canvas.in.canvasPanned({
          dx: req.delta.x,
          dy: req.delta.y,
          mouseX: req.mousePosition.x,
          mouseY: req.mousePosition.y,
          zoomFactor: req.zoomFactor ?? null,
          zoomGesture: Boolean(req.metaKey || req.ctrlKey),
          clampCtx: buildCanvasClampCtx(prev),
        });
        if (prev.session.followMode.kind !== "off") {
          session.in.followYielded();
        }
      });
    },
    stepZoom(direction) {
      if (disposed) return;
      const prev = assembleState();
      canvas.in.canvasZoomStepped({
        direction,
        centerX: null,
        centerY: null,
        clampCtx: buildCanvasClampCtx(prev),
      });
    },
    resetZoom() {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      const allFramesBox =
        openProj && isDomSurfaceProject(openProj)
          ? computeAllFramesUnionBox(prev.stage.rects)
          : null;
      group.batch(() => {
        canvas.in.canvasZoomReset({
          allFramesBox,
          leftOpen: prev.workspace.leftPanelOpen,
          rightOpen: prev.workspace.rightPanelOpen,
          leftWidth: prev.workspace.leftPanelWidth,
          rightWidth: prev.workspace.rightPanelWidth,
        });
        if (prev.session.followMode.kind !== "off") {
          session.in.followYielded();
        }
      });
    },
    centerBox(box, fitZoom) {
      if (disposed) return;
      const prev = assembleState();
      canvas.in.canvasCenterBox({
        box,
        fitZoom: Boolean(fitZoom),
        leftOpen: prev.workspace.leftPanelOpen,
        rightOpen: prev.workspace.rightPanelOpen,
        leftWidth: prev.workspace.leftPanelWidth,
        rightWidth: prev.workspace.rightPanelWidth,
      });
    },
    setTransform(transform) {
      if (disposed) return;
      const prev = assembleState();
      canvas.in.transformSet({
        x: transform.x,
        y: transform.y,
        z: transform.z,
        clampCtx: buildCanvasClampCtx(prev),
      });
    },
    focusTarget(req) {
      if (disposed) return;
      const prev = assembleState();
      const openProj = selectActiveProject(prev);
      const topScope = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];
      const resolved = resolveTargetSelectionBox({
        rawTarget: req.targetId,
        rects: prev.stage.rects,
        instanceRects: prev.stage.instanceRects,
        instanceIndex: req.instanceIndex,
        pcInterface: prev.stage.pcInterface,
        entities: prev.stage.entities,
        isSurfaceEngine: isDomSurfaceProject(openProj),
        stageSize: prev.canvas.size,
      });
      if (!resolved) return;
      group.batch(() => {
        if (req.select !== false && resolved.entityId) {
          const componentScopeMembers = collectComponentScopeMembers(
            prev.session.pcTree,
            topScope,
          );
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
      });
    },

    // ── Session & Doodle ───────────────────────────────────────────────────────────────
    toggleFollowPeer(peerId) {
      if (disposed) return;
      group.batch(() => {
        if (peerId) {
          session.in.followPeerToggled({ peerId });
        } else {
          session.in.followEscaped();
        }
        canvas.in.fitCleared();
      });
    },
    resumeFollow() {
      if (disposed) return;
      group.batch(() => {
        session.in.followResumed();
        canvas.in.fitCleared();
      });
    },
    setActivePcPath(path) {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        session.in.activePcPathChanged({ path });
        selection.in.activePathReset();
        stage.in.activePcPathChanged({ path, openProjectId: prev.workspace.openProjectId });
      });
    },
    loadPcPages(entries, index) {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        session.in.pcPagesLoaded({ entries: [...entries], index: index ?? null });
        stage.in.pcPagesLoaded({
          hasEntries: entries.length > 0,
          openProjectId: prev.workspace.openProjectId,
        });
      });
    },
    bumpPreviewRevision(refreshPages = false) {
      if (disposed) return;
      group.batch(() => {
        session.in.previewRevisionBumped();
        if (refreshPages && sessionHostBundle.hasClient) {
          session.in.pcPagesRefreshRequested();
        }
      });
    },
    setDoodleMode(mode) {
      if (disposed) return;
      group.batch(() => {
        session.in.doodleModeChanged({ mode });
        if (mode !== "off") canvas.in.commentModeExited();
        stage.in.doodleModeChanged({ mode });
      });
    },
    commitDoodleStroke(req) {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        notes.in.doodleStrokeCommitRequested({
          kind: req.kind,
          points: req.points,
          pointTimesMs: req.pointTimesMs ?? null,
          durationMs: req.durationMs ?? null,
          targetId: req.targetId ?? null,
          targetLabel: req.targetLabel ?? null,
          color: req.color ?? null,
          width: req.width ?? null,
          docPath: req.docPath ?? prev.session.activePcPath ?? null,
        });
        if (opts.sessionClient && opts.buildFocusContext) {
          session.in.presenceSyncScheduled({ forcePreview: false, delayMs: 160 });
        }
      });
    },
    undoDoodle() {
      if (disposed) return;
      const prev = assembleState();
      const activeDoc = prev.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null;
      const visible = filterDoodleStrokesForDoc(prev.session.doodleStrokes, activeDoc);
      const lastStroke = visible[visible.length - 1];
      if (!lastStroke) return;
      group.batch(() => {
        notes.in.doodleEraseRequested({ strokeId: lastStroke.id });
        if (opts.sessionClient && opts.buildFocusContext) {
          session.in.presenceSyncScheduled({ forcePreview: false, delayMs: 160 });
        }
      });
    },
    clearDoodle() {
      if (disposed) return;
      const prev = assembleState();
      group.batch(() => {
        notes.in.doodleClearRequested({
          docPath: prev.session.activePcPath ?? opts.getFallbackPcPath?.() ?? null,
        });
        if (opts.sessionClient && opts.buildFocusContext) {
          session.in.presenceSyncScheduled({ forcePreview: false, delayMs: 160 });
        }
      });
    },
    setSynthesisProgress(progress) {
      if (disposed) return;
      if (progress === null) {
        session.in.synthesisProgressCleared();
      } else {
        session.in.synthesisProgressReceived({ progress });
      }
    },

    // ── Stage & StageHost commands ─────────────────────────────────────────────────────
    captureRects: captureRectsImpl,
    syncBoard: syncBoardImpl,
    proposeWsCommandPatch(req) {
      if (disposed) return;
      const tok = stage.views.docToken();
      stage.in.wsCommandPatchProposed({
        callId: req.callId,
        projectId: req.projectId,
        hostGeneration: tok.hostGeneration,
        docRevision: tok.docRevision,
        proposal: req.proposal,
        draggingControls: req.draggingControls ? [...req.draggingControls] : [],
      });
    },
    requestVariationPreview(req) {
      if (disposed) return;
      const tok = stage.views.docToken();
      stage.in.variationPreviewRequested({
        projectId: req.projectId,
        hostGeneration: tok.hostGeneration,
        docRevision: tok.docRevision,
        patch: req.patch,
        apply: Boolean(req.apply),
      });
    },
    tapScene(sceneIndex) {
      if (disposed) return;
      stage.in.sceneTapped();
      stageBridgeRef?.commands.goToScene(sceneIndex);
    },
    seekTimeline(timeSeconds, cueId) {
      if (disposed) return;
      stage.in.timelineSeeked({ timeSeconds });
      stageBridgeRef?.commands.seekTimeline(timeSeconds, cueId);
    },
    selectTimeline(timelineId) {
      if (disposed) return;
      stage.in.timelineSelected();
      stageBridgeRef?.commands.selectTimeline(timelineId);
    },
    morphCandidates(fromId, toId, t) {
      if (disposed) return;
      stage.in.candidateMorphed({ t });
      stageBridgeRef?.commands.morphCandidates(fromId, toId, t);
    },
    saveVariant(label) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.variantSaved({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        label: label ?? null,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.saveVariant(label ?? "", before, assembleState());
    },
    renameVariant(variantId, label) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.variantRenamed({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        variantId,
        label,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.renameVariant(variantId, label, before, assembleState());
    },
    removeVariant(variantId) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.variantRemoved({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        variantId,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.removeVariant(variantId, before, assembleState());
    },
    resetVariants() {
      if (disposed) return;
      stage.in.variantsReset();
      stageBridgeRef?.commands.resetVariants();
    },
    toggleEntityVisibility(entityId) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.entityVisibilityToggled({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        entityId,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.flushEntityHoldTransform(
        entityId,
        "entity.visible",
        before,
        assembleState(),
      );
    },
    adjustLayerDepth(projectId, layerId, depth) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.layerDepthAdjusted({
        projectId,
        openProjectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        layerId,
        depth,
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.flushEntityHoldTransform(
        layerId,
        "entity.depth",
        before,
        assembleState(),
      );
    },
    changeInspectorControl(req) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.inspectorControlChanged({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        targetId: req.targetId,
        controlId: req.controlId,
        value: req.value,
        coalesceKey: req.coalesceKey ?? null,
        gesturePhase: req.gesturePhase === "move" ? "update" : (req.gesturePhase ?? null),
        evId: nextId(),
        evAt: nowIso(),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.changeInspectorControl(req, before, assembleState());
    },
    resetInspectorControl(targetId, controlId) {
      if (disposed) return;
      stage.in.inspectorControlReset({ targetId, controlId });
      stageBridgeRef?.commands.resetInspectorControl(targetId, controlId);
    },
    undo() {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.historyUndone({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.undo(before);
    },
    redo() {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.historyRedone({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.redo(before);
    },
    scrubHistory(cursor) {
      if (disposed) return;
      const before = assembleState();
      const openProj = selectActiveProject(before);
      stage.in.historyScrubbed({
        projectId: before.workspace.openProjectId,
        project: toStageProjectRef(openProj),
        cursor,
        isSessionDoc: selectIsSessionUndoDoc(before),
      });
      stageBridgeRef?.commands.scrubHistory(before, cursor);
    },
    fireCue(cueId) {
      if (disposed) return;
      stageBridgeRef?.commands.fireCue(cueId);
    },
    changeDriver(driver, value) {
      if (disposed) return;
      stageBridgeRef?.commands.setDriver(driver, value);
    },
    resetSim() {
      if (disposed) return;
      stageBridgeRef?.commands.resetSim();
    },
    rollParams(mode, groupId) {
      if (disposed) return;
      stageBridgeRef?.commands.rollParams(mode, groupId);
    },
    toggleVariant(variantId, active, variantGroup) {
      if (disposed) return;
      stageBridgeRef?.commands.toggleVariant(variantId, active, variantGroup);
    },
    selectVariantCombo(variantIds) {
      if (disposed) return;
      stageBridgeRef?.commands.selectVariantCombo(variantIds);
    },
    removeVariantCombo(comboId) {
      if (disposed) return;
      stageBridgeRef?.commands.removeVariantCombo(comboId);
    },
    promoteCandidate(candidateId, label) {
      if (disposed) return;
      stageBridgeRef?.commands.promoteCandidate(candidateId, label);
    },
    openVariantAsCanvas(variantId) {
      if (disposed) return;
      stageBridgeRef?.commands.openVariantAsCanvas(variantId);
    },
    toggleInspectorLock(controlId, locked) {
      if (disposed) return;
      stageBridgeRef?.commands.toggleInspectorLock(controlId, locked);
    },
    sweepCandidates(count, explore) {
      if (disposed) return;
      stageBridgeRef?.commands.sweepCandidates(count, explore);
    },
    previewCandidate(candidateId) {
      if (disposed) return;
      stageBridgeRef?.commands.previewCandidate(candidateId);
    },
    applyCandidate(candidateId, subset) {
      if (disposed) return;
      stageBridgeRef?.commands.applyCandidate(candidateId, subset);
    },
    addCanvas() {
      if (disposed) return;
      stageBridgeRef?.commands.addCanvas();
    },
    duplicateCanvas(canvasId) {
      if (disposed) return;
      stageBridgeRef?.commands.duplicateCanvas(canvasId);
    },
    removeCanvas(canvasId) {
      if (disposed) return;
      stageBridgeRef?.commands.removeCanvas(canvasId);
    },
    toggleCanvasLayer(canvasId, layerId) {
      if (disposed) return;
      stageBridgeRef?.commands.toggleCanvasLayer(canvasId, layerId);
    },
    activateCanvasLayer(canvasId, layerId) {
      if (disposed) return;
      stageBridgeRef?.commands.activateCanvasLayer(canvasId, layerId);
    },
    insertPcComponent(componentName) {
      if (disposed) return;
      stageBridgeRef?.commands.insertPcComponent(componentName);
    },
    requestTimelineEdit(command) {
      if (disposed) return;
      stageBridgeRef?.commands.applyTimelineEdit(command);
    },
    syncSurfaceSize() {
      if (disposed) return;
      stageBridgeRef?.commands.syncSurfaceSize();
    },
  };

  // ── Start host effects on boot (100% controlled by `.machine` contexts) ──────────────

  // @wall-allow-block: scheduler
  let hostEffectsStarted = false;

  const startHostEffects = () => {
    if (disposed || hostEffectsStarted) return;
    hostEffectsStarted = true;
    const initialSnap = opts.initialSessionSnapshot ?? null;
    const initialSyncEv =
      initialSnap && opts.sessionClient
        ? buildStageSessionSyncEvent(initialSnap, opts.sessionClient.endpoint)
        : null;
    group.batch(() => {
      if (initialSyncEv) {
        stage.in.sessionSynced({
          rev: initialSyncEv.rev,
          history: initialSyncEv.history,
          cursor: initialSyncEv.cursor,
          canUndo: initialSyncEv.canUndo,
          canRedo: initialSyncEv.canRedo,
          sources: initialSyncEv.sources,
        });
        if (initialSnap?.reconciler?.locks) {
          session.in.fieldLocksSynced({
            locks: parseSnapshotFieldLocks(initialSnap),
          });
        }
      }
      if (shellHostBundle.hasStandardsFetch) {
        studioShell.in.aiStandardsRefreshRequested();
      }
      if (sessionHostBundle.hasClient || sessionHostBundle.hasChannel) {
        const st = assembleState();
        session.in.started({
          hasClient: sessionHostBundle.hasClient,
          hasChannel: sessionHostBundle.hasChannel,
          initialPcPath:
            st.session.activePcPath ??
            initialSnap?.activePcPath ??
            opts.getFallbackPcPath?.() ??
            null,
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
        const rawRev =
          typeof initialSnap?.rev === 'number' && initialSnap.rev > 0
            ? initialSnap.rev
            : (st.session.pcTree?.revision ?? 0);
        stage.in.booted({
          hasSessionClient: Boolean(opts.sessionClient),
          hasInitialSnapshot: Boolean(initialSnap),
          initialEntry:
            st.session.activePcPath ??
            initialSnap?.activePcPath ??
            opts.getFallbackPcPath?.() ??
            null,
          initialRev: rawRev,
        });
      }
    });
  };

  if (autoStart) {
    startHostEffects();
  }

  return {
    getState: assembleState,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    startHostEffects,
    dispose() {
      if (disposed) return;
      disposed = true;
      listeners.clear();
      unsubGroup();
      unsubCanvas();
      unsubSelection();
      unsubStage();
      unsubSession();
      unsubShell();
      unsubPipeline();
      unsubBus();
      opts.registerPresenceSync?.(null);
      stageBridgeRef?.dispose();
      telemetry.reset();
      group.dispose();
      shellHostBundle.cleanupAppearance();
    },
    telemetry,
    group,
    bus,
    actions,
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
