import { useCallback, useMemo, useRef, useState, type MutableRefObject, type ReactNode } from 'react';
import {
  IDLE_CANVAS_TOOL_STATE,
  transitionCanvasToolState,
  type Box,
  type CanvasToolEvent,
  type DropSource,
  type DropTarget,
  type NodeRef,
  type Point,
  type RenderEngineRegistry,
  type SelectionManipulatorContext,
  type SelectionGesturePhase,
  type SelectionTransformPlan,
  type StageHost,
  type Transform,
} from '@dotwork/stage-protocol';
import {
  BadgePill,
  CanvasBoardLayer,
  LayersDrawer,
  MenuDivider,
  MenuRow,
  PipelineStrip,
  PopoverSurface,
  PreviewHud,
  StageChrome,
  StageShell,
  StageZoomGroup,
  ToolsLayer,
  type PipelineLayerCardItem,
  type PipelineStudyOption,
  type PreviewCanvasOption,
  type StageFrameHeader,
  type StageMarqueeSelectPayload,
  type StagePixelGridSpec,
  type StageWheelPayload,
} from '@dotwork/ui';
import {
  canMoveSelectedGroup,
  planMultiSelectionMove,
} from '../domains/selection/groupMove.ts';
import {
  resolveActiveBarCapabilities,
  translateTimelineEditToPcOp,
} from '../domains/stage/barCapabilities.ts';
import { evaluatedValueToPcExpr, extractColorTokenSwatches } from '../session/pcExpr.ts';
import {
  bareComponentName,
  findMountedArtifactEntry,
  resolvePcNodeByRuntimeId,
  splitPcLayerTree,
} from '../session/pcLayerTree.ts';
import { planCanvasToolInsert, type PcInsertSelection } from '../session/pcInsert.ts';
import { isDomSurfaceProject, peerNameColor } from '../session/peerSelection.ts';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../session/roomAnchors.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import { filterDoodleStrokesForDoc, type PcMutationOp, type StudioRecentEdit } from '../session/types.ts';
import { useDotwork, useSend, useStageTelemetry } from '../app/hooks.ts';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  sameNodeRef,
  selectActiveBranch,
  selectActiveComponentScope,
  selectActiveProject,
  selectEntityRows,
  selectExtraSelectedBoxes,
  selectHighlightedBox,
  selectInspectorSections,
  selectNodeDisplayLabel,
  selectPeerSelectionBoxes,
  selectSelectedBox,
  selectSelectedRef,
  selectVisiblePins,
} from '../app/selectors.ts';
import type { LayeredManifest } from '../domains/pipeline/state.ts';

function boxFromWorldPoints(a: Point, b: Point): Box {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(b.x - a.x),
    height: Math.abs(b.y - a.y),
  };
}

function formatProviderBadge(raw?: string | null): string {
  const s = String(raw || '').toLowerCase();
  if (!s) return '';
  if (s.includes('fal')) return 'Qwen · fal';
  if (s.includes('replicate')) return 'Qwen · Replicate';
  if (s.includes('coreml')) return 'CoreML · Vision';
  if (s.includes('primitives')) return '3D Primitives';
  return 'Local Vision';
}

/**
 * Single source of truth for resolving the active target plugin and its actionable canvas tools.
 * Shared by both `Stage` (gesture & shortcut dispatch) and `StageBottomBar` (toolbar icons)
 * so canvas affordances never drift or expose dead tools for read-only / non-drawing engines.
 */
function resolveActiveCanvasToolContext(opts: {
  scopeStack: ReadonlyArray<{ targetId: string; readOnly?: boolean }>;
  pcTarget?: string | null;
  projectTargetId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  canMutateCanvas: boolean;
  selectedCanvasToolId?: string;
}) {
  const activeScope =
    opts.scopeStack.length > 1 ? opts.scopeStack[opts.scopeStack.length - 1] ?? null : null;
  const activePageTargetId =
    opts.pcTarget && opts.pcTarget !== 'any' ? opts.pcTarget : null;
  const activeScopeTargetId =
    (activeScope ? activeScope.targetId : null) ??
    activePageTargetId ??
    opts.projectTargetId ??
    null;
  const activePlugin = activeScopeTargetId
    ? opts.engineRegistry?.get(activeScopeTargetId) ?? null
    : null;
  const activeCanvasTools =
    !activeScope?.readOnly &&
    opts.canMutateCanvas &&
    activePlugin?.buildToolGestureOps &&
    activePlugin.canvasTools &&
    activePlugin.canvasTools.length > 1
      ? activePlugin.canvasTools
      : undefined;
  const resolvedCanvasToolId = activeCanvasTools?.some(
    (t) => t.id === opts.selectedCanvasToolId,
  )
    ? opts.selectedCanvasToolId
    : activeCanvasTools?.[0]?.id;
  return {
    activeScope,
    activeScopeTargetId,
    activePlugin,
    activeCanvasTools,
    resolvedCanvasToolId,
  };
}

const IDENTITY_TRANSFORM: Transform = { x: 0, y: 0, z: 1 };

/**
 * Isolated 120fps camera viewport subscriber.
 * Keeps `s.canvas.transform` subscriptions out of the 2,300-line `Stage` container so
 * zooming & panning only updates the GPU transform wrapper and lightweight overlay layer.
 */
function StageCameraViewport(props: {
  previewMode: boolean;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  previewViewport: 'fill' | '16:9' | 'desktop' | 'mobile';
  smoothCamera: boolean;
  pixelGrid?: StagePixelGridSpec | null;
  onWheel?: (payload: StageWheelPayload) => void;
  onDoubleTapZoomFit?: () => void;
  onBackgroundClick?: () => void;
  renderLayer: ReactNode;
  chromeLayer?: ReactNode;
  transformRef: MutableRefObject<Transform>;
  renderBoard?: (transform: Transform) => ReactNode;
  renderTools?: (transform: Transform) => ReactNode;
}) {
  const transform = useDotwork((s) => s.canvas.transform);
  props.transformRef.current = transform;
  const effectiveTransform = props.previewMode ? IDENTITY_TRANSFORM : transform;
  return (
    <StageShell
      transform={effectiveTransform}
      leftPanelOpen={props.leftPanelOpen}
      rightPanelOpen={props.rightPanelOpen}
      previewMode={props.previewMode}
      previewViewport={props.previewViewport}
      smoothCamera={props.smoothCamera}
      pixelGrid={props.pixelGrid}
      onWheel={props.onWheel}
      onDoubleTapZoomFit={props.onDoubleTapZoomFit}
      onBackgroundClick={props.onBackgroundClick}
      renderLayer={props.renderLayer}
      boardLayer={props.renderBoard?.(effectiveTransform)}
      toolsLayer={props.renderTools?.(transform) ?? null}
      chromeLayer={props.chromeLayer}
    />
  );
}

/**
 * Isolated zoom percentage pill subscriber.
 * Subscribes only to the rounded integer zoom percentage so panning causes 0 renders
 * and zooming never re-renders `StageBottomBar` or `StageChrome`.
 */
function StageZoomControls() {
  const send = useSend();
  const zoomPercent = useDotwork((s) => Math.round((s.canvas.transform.z || 1) * 100));
  return (
    <StageZoomGroup
      zoomPercent={zoomPercent}
      onZoomIn={() => send({ type: 'ui/canvasZoomStepped', direction: 'in' })}
      onZoomOut={() => send({ type: 'ui/canvasZoomStepped', direction: 'out' })}
      onZoomReset={() => send({ type: 'ui/canvasZoomReset' })}
    />
  );
}

export function Stage(props: {
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onPcLayerMutate?: (
    op: PcMutationOp | PcMutationOp[],
    label?: string,
    options?: { select?: PcInsertSelection | null },
  ) => void;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  engineRegistry?: RenderEngineRegistry;
  stageHost?: StageHost | null;
  activeDragSource?: DropSource | null;
  onDragActiveChange?: (dragging: boolean) => void;
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  resolveBlobUrl?: (sha256: string) => string;
  selectedCanvasToolId?: string;
  onSelectCanvasTool?: (toolId: string) => void;
  historySpotlightIds?: string[];
  historyCommentContext?: { beatId: string; beatLabel: string; refName: string } | null;
  onRecordHistoryBeatNote?: (beatId: string, text: string, sourceId?: string | null) => void;
  onCancelSwarmWorker?: (runId: string, workerId: string) => void;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const entityRows = useDotwork(selectEntityRows);
  const baseBook = useDotwork((s) => s.stage.baseBook);
  const pipelineState = useDotwork((s) => s.pipeline);
  const filmstripFrames = useDotwork((s) => s.session.filmstripFrames);
  const filmstripLoading = useDotwork((s) => s.session.filmstripLoading);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const previewViewport = useDotwork((s) => s.workspace.previewViewport);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const peerSelections = useDotwork(selectPeerSelectionBoxes);
  const collaborators = useDotwork((s) => s.session.collaborators);
  const followingPeer = useDotwork(
    (s) =>
      Boolean(s.session.followingPeerId) ||
      (s.session.followMode.kind !== 'off' && !s.session.followMode.paused),
  );
  const localActivePcPath = useDotwork((s) => s.session.activePcPath);
  const doodleStrokes = useDotwork((s) => s.session.doodleStrokes);
  const doodleMode = useDotwork((s) => s.session.doodleMode);
  const doodleColor = useDotwork((s) => s.session.doodleColor);
  const doodlesDimmed = useDotwork((s) => s.session.doodlesDimmed);
  const readCursorsByThread = useDotwork((s) => s.session.readCursorsByThread);
  const liveDoodleStrokes = useMemo(
    () =>
      collaborators
        .filter((peer) => Boolean(peer.liveStroke && peer.liveStroke.points.length > 0))
        .map((peer) => ({
          id: `live-${peer.id}-${peer.liveStroke!.strokeId}`,
          kind: peer.liveStroke!.kind,
          authorName: peer.name,
          color: peer.liveStroke!.color,
          width: peer.liveStroke!.width,
          points: peer.liveStroke!.points,
          label: peer.liveStroke!.label ?? null,
        })),
    [collaborators],
  );
  const rawPendingArtboards = useDotwork((s) => s.session.pendingArtboards);
  const pendingArtboards = useMemo(() => {
    const activeDoc = (localActivePcPath ?? '').replace(/^pc\//, '');
    return rawPendingArtboards
      .filter((item) => {
        const itemDoc = (item.file ?? '').replace(/^pc\//, '');
        if (activeDoc && itemDoc && itemDoc !== activeDoc) return false;
        return true;
      })
      .map((item) => ({
        id: item.id,
        name: item.name,
        box: {
          x: item.frame[0],
          y: item.frame[1],
          width: item.frame[2],
          height: item.frame[3],
        },
        agentName: item.agentName,
        model: item.model ?? null,
        label: item.label ?? null,
        runId: item.runId ?? null,
        workerId: item.workerId ?? null,
        phase: item.phase,
        accentColor: peerNameColor(item.agentName, item.id),
      }));
  }, [rawPendingArtboards, localActivePcPath]);
  // Avoid overlapping a peer selection badge directly on top of an active Artboard Preloader.
  const visiblePeerSelections = useMemo(() => {
    if (pendingArtboards.length === 0) return peerSelections;
    return peerSelections.filter(
      (sel) =>
        !pendingArtboards.some(
          (p) => sel.id === p.name || sel.label === p.agentName || sel.label.includes(p.name),
        ),
    );
  }, [peerSelections, pendingArtboards]);
  const peerCursors = useMemo(() => {
    const activeDoc = (localActivePcPath ?? '').replace(/^pc\//, '');
    return collaborators
      .filter((peer) => {
        // Honest presence: only human collaborators display a live mouse pointer.
        // AI agents express presence via Artboard Preloaders, peer selection outlines,
        // top-bar Follow Mode avatars, and explicit `dotwork_point` spotlights.
        if (peer.kind === 'agent') return false;
        if (!Array.isArray(peer.focus?.cursor) || peer.focus.cursor.length < 2) return false;
        const peerDoc = (peer.focus?.activePcPath ?? '').replace(/^pc\//, '');
        if (activeDoc && peerDoc && peerDoc !== activeDoc) return false;
        return true;
      })
      .map((peer) => ({
        id: peer.id,
        name: peer.name,
        kind: peer.kind,
        point: {
          x: peer.focus!.cursor![0],
          y: peer.focus!.cursor![1],
        },
        accentColor: peerNameColor(peer.name, peer.id),
        cursorChat: peer.cursorChat ?? null,
      }));
  }, [collaborators, localActivePcPath]);
  const peerSpotlights = useMemo(() => {
    const activeDoc = (localActivePcPath ?? '').replace(/^pc\//, '');
    return collaborators
      .filter((peer) => {
        if (!peer.spotlight) return false;
        const spotDoc = (peer.spotlight.document ?? '').replace(/^pc\//, '');
        if (activeDoc && spotDoc && spotDoc !== activeDoc) return false;
        return true;
      })
      .map((peer) => ({
        id: peer.id,
        name: peer.name,
        point: { x: peer.spotlight!.x, y: peer.spotlight!.y },
        label: peer.spotlight!.label ?? null,
        accentColor: peerNameColor(peer.name, peer.id),
      }));
  }, [collaborators, localActivePcPath]);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const playing = useDotwork((s) => s.stage.playing);
  const playtest = useDotwork((s) => s.stage.playtest);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
  const canvasFrames = useDotwork((s) => s.canvas.frames);
  const activeFrameId = useDotwork((s) => s.canvas.activeFrameId);
  const activeCanvasFrame =
    canvasFrames.find((f) => f.id === activeFrameId) ?? canvasFrames[0] ?? null;
  const authoringCanUndo = useDotwork((s) => s.stage.authoringCanUndo);
  const authoringCanRedo = useDotwork((s) => s.stage.authoringCanRedo);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const sessionCanUndo = useDotwork((s) => s.stage.sessionCanUndo);
  const sessionCanRedo = useDotwork((s) => s.stage.sessionCanRedo);
  const progressText = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressText : '',
  );
  const progressDetail = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressDetail : '',
  );
  const progressValue = useDotwork((s) =>
    s.stage.loading || s.stage.progressText ? s.stage.progressValue : null,
  );
  const stageSize = useDotwork((s) => s.canvas.size);
  const observeCanvasSelection = useMemo(() => {
    const rawObserve = props.stageHost?.interaction?.observeSelection;
    if (canvases.length === 0 || !rawObserve) return undefined;
    const frameX = activeCanvasFrame?.x ?? 0;
    const frameY = activeCanvasFrame?.y ?? 0;
    const frameW = activeCanvasFrame?.width ?? Math.max(1, stageSize.width);
    const frameH = activeCanvasFrame?.height ?? Math.max(1, stageSize.height);
    return (
      refs: Parameters<NonNullable<typeof rawObserve>>[0],
      onChange: Parameters<NonNullable<typeof rawObserve>>[1],
    ) =>
      rawObserve(refs, (update) => {
        onChange({
          ...update,
          overlays: update.overlays.map((ov) =>
            ov.shape.kind === 'rect'
              ? {
                  ...ov,
                  shape: {
                    kind: 'rect' as const,
                    box: {
                      x: frameX + ov.shape.box.x * frameW,
                      y: frameY + ov.shape.box.y * frameH,
                      width: ov.shape.box.width * frameW,
                      height: ov.shape.box.height * frameH,
                    },
                  },
                }
              : ov,
          ),
        });
      });
  }, [
    canvases.length,
    props.stageHost,
    activeCanvasFrame?.x,
    activeCanvasFrame?.y,
    activeCanvasFrame?.width,
    activeCanvasFrame?.height,
    stageSize.width,
    stageSize.height,
  ]);
  const transformRef = useRef<Transform>(IDENTITY_TRANSFORM);
  const placingComment = useDotwork((s) => s.canvas.placingComment);
  const selected = useDotwork(selectSelectedBox);
  const extraSelected = useDotwork(selectExtraSelectedBoxes);
  const selectedEntityIds = useDotwork((s) => s.selection.entityIds);
  const isMultiSelect = selectedEntityIds.length > 1;
  const pcInspectedNode = useDotwork((s) => s.stage.pcInspectedNode);
  const highlighted = useDotwork(selectHighlightedBox);
  const inspectorSections = useDotwork(selectInspectorSections);
  const activePinId = useDotwork((s) => s.selection.pinId);
  const draftPin = useDotwork((s) => s.selection.draftPin);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const activeCompScope = useDotwork(selectActiveComponentScope);
  const mountedArtifacts = useDotwork((s) => s.stage.mountedArtifacts);
  const visiblePins = useDotwork(selectVisiblePins);
  const designerTurn = useDotwork((s) => s.designer.turn);

  const transformStartBoxRef = useRef<Box | null>(null);
  const [inlineTextEdit, setInlineTextEdit] = useState<{ id: string; text: string; box: Box } | null>(
    null,
  );
  const [canvasMenu, setCanvasMenu] = useState<{
    x: number;
    y: number;
    ref: NodeRef | null;
  } | null>(null);
  const [localCanvasToolId, setLocalCanvasToolId] = useState<string>('select');
  const selectedCanvasToolId = props.selectedCanvasToolId ?? localCanvasToolId;
  const setSelectedCanvasToolId = props.onSelectCanvasTool ?? setLocalCanvasToolId;
  const [canvasToolState, setCanvasToolState] = useState(IDLE_CANVAS_TOOL_STATE);
  const dispatchCanvasTool = (event: CanvasToolEvent) =>
    setCanvasToolState((prev) => transitionCanvasToolState(prev, event));

  const {
    activeScopeTargetId,
    activePlugin,
    activeCanvasTools,
    resolvedCanvasToolId,
  } = resolveActiveCanvasToolContext({
    scopeStack,
    pcTarget: pcTree?.target,
    projectTargetId: project?.targetId,
    engineRegistry: props.engineRegistry,
    canMutateCanvas: Boolean(props.onPcLayerMutate),
    selectedCanvasToolId,
  });

  const isSurfaceEngine = isDomSurfaceProject(project);
  const rootPlugin = project?.targetId
    ? props.engineRegistry?.get(project.targetId) ?? null
    : null;
  const activeCaps = activePlugin?.capabilities ?? null;
  const activeManipulator = activePlugin?.selectionManipulator ?? rootPlugin?.selectionManipulator ?? null;
  const hasPlaybackClock = Boolean(activeCaps && activeCaps.clockModel !== 'static');
  const hasSimulationReset = Boolean(playtest && activeCaps?.clockModel === 'simulation');

  const stageRects = useDotwork((s) => s.stage.rects);
  const stageNodeRects = useDotwork((s) => s.stage.nodeRects);
  const historySpotlightBoxes = useMemo(() => {
    const ids = props.historySpotlightIds;
    if (!ids || ids.length === 0) return undefined;
    const nodeEntries = Object.entries(stageNodeRects);
    const rectEntries = Object.entries(stageRects);
    // Map bare `Text` node virtIds to their owning parent element's virtId so text edits
    // highlight the rendered parent element box cleanly (bare DOM #text nodes lack [data-pc-id]).
    const parentByVirtId = new Map<string, string>();
    const indexParents = (nodes: readonly import('../session/types.ts').PcLayerNode[] | undefined, parentId: string | null) => {
      if (!nodes) return;
      for (const n of nodes) {
        if (parentId && n.virtId) parentByVirtId.set(n.virtId, parentId);
        indexParents(n.children, n.virtId || parentId);
      }
    };
    if (pcTree?.nodes) indexParents(pcTree.nodes, null);

    const resolveBox = (targetId: string): Box | undefined => {
      let box = stageNodeRects[targetId]?.bounds ?? stageRects[targetId];
      if (!box) {
        const matchedNode = nodeEntries.find(
          ([k, r]) =>
            r.sourceId === targetId ||
            k === targetId ||
            k.endsWith(`/${targetId}`) ||
            k.endsWith(`::${targetId}`),
        );
        if (matchedNode) box = matchedNode[1].bounds;
      }
      if (!box) {
        const matchedRect = rectEntries.find(
          ([k]) => k === targetId || k.endsWith(`/${targetId}`) || k.endsWith(`::${targetId}`),
        );
        if (matchedRect) box = matchedRect[1];
      }
      return box;
    };

    const seen = new Set<string>();
    const boxes: Array<{ id: string; box: Box }> = [];
    for (const rawId of ids) {
      let id = rawId;
      let box = resolveBox(id);
      if (!box) {
        const parentId = parentByVirtId.get(rawId);
        if (parentId) {
          id = parentId;
          box = resolveBox(parentId);
        }
      }
      if (box && box.width > 0 && box.height > 0 && !seen.has(id)) {
        seen.add(id);
        boxes.push({ id, box });
      }
    }
    return boxes.length > 0 ? boxes : undefined;
  }, [pcTree?.nodes, props.historySpotlightIds, stageNodeRects, stageRects]);

  const manipulatorCtx: SelectionManipulatorContext | null = selected
    ? {
        entityId: selected.entity.id,
        entityLabel: selected.entity.name,
        box: selected.box,
        stageSize,
        zoom: transformRef.current.z || 1,
        inspectorSections,
        pcInterface,
        pcTree,
        rects: stageRects,
      }
    : null;
  const liveManipulatorCtx = (): SelectionManipulatorContext | null =>
    manipulatorCtx ? { ...manipulatorCtx, zoom: transformRef.current.z || 1 } : null;

  const selectionCaps =
    activeManipulator && manipulatorCtx
      ? activeManipulator.describeSelection(manipulatorCtx)
      : { canMove: false, canResizeBox: false, canScale: false, canRotate: false };

  const multiMoveItems = useMemo(() => {
    if (!selected || extraSelected.length === 0) return [];
    return [
      { id: selected.entity.id, label: selected.entity.name, box: selected.box },
      ...extraSelected.map((item) => ({ id: item.id, label: item.label, box: item.box })),
    ];
  }, [selected, extraSelected]);

  const multiMoveCtx = useMemo(
    () => ({
      manipulator: activeManipulator,
      items: multiMoveItems,
      stageSize,
      zoom: 1,
      inspectorSections,
      pcInterface,
      pcTree,
      rects: stageRects,
    }),
    [
      activeManipulator,
      multiMoveItems,
      stageSize,
      inspectorSections,
      pcInterface,
      pcTree,
      stageRects,
    ],
  );
  const liveMultiMoveCtx = () => ({ ...multiMoveCtx, zoom: transformRef.current.z || 1 });

  const canMoveGroup = useMemo(() => canMoveSelectedGroup(multiMoveCtx), [multiMoveCtx]);

  const commitTransformPlan = (
    plan: SelectionTransformPlan | null,
    gesturePhase?: SelectionGesturePhase,
  ) => {
    if (!plan) return;
    if (plan.kind === 'pcMutate') {
      props.onPcLayerMutate?.(plan.ops, plan.label);
    } else if (plan.kind === 'controls') {
      for (const u of plan.updates) {
        send({
          type: 'ui/inspectorControlChanged',
          targetId: u.targetId,
          controlId: u.controlId,
          value: u.value,
          ...(u.coalesceKey ? { coalesceKey: u.coalesceKey } : {}),
          ...(gesturePhase ? { gesturePhase } : {}),
        });
      }
    }
  };

  const manifest = (baseBook as { layeredManifest?: LayeredManifest } | null)?.layeredManifest ?? null;
  const manifestLayers = manifest?.layers ?? [];
  const modeKey = project ? `${project.id}::${activeBranch.id}` : '';
  const modeOverrides = pipelineState.layerModesByKey[modeKey] ?? {};

  const studyOptions: PipelineStudyOption[] = [];
  if (project?.pipeline?.illustrations?.length) {
    project.pipeline.illustrations.forEach((ill, idx) => {
      const id = `v${idx + 1}`;
      studyOptions.push({
        id,
        label: ill.label || `Study ${String.fromCharCode(65 + idx)}`,
        url: ill.url,
        active: activeBranch.id === id,
      });
    });
  } else if (project?.pipeline?.illustration) {
    studyOptions.push({
      id: 'v1',
      label: project.title,
      url: project.pipeline.illustration,
      active: activeBranch.id === 'v1',
    });
  }

  const rowById = new Map(entityRows.map((r) => [r.id, r]));
  const savedLayerKeySet = new Set(
    pipelineState.playbookEntries
      .filter((e) => !project || e.projectTitle === project.title)
      .map((e) => e.layerId || e.layerLabel),
  );

  const layerCards: PipelineLayerCardItem[] = manifestLayers.map((ml) => {
    const row = rowById.get(ml.id);
    const effectiveMode =
      modeOverrides[ml.id] ?? (ml.renderMode === 'plane' ? 'plane' : 'particles');
    const liveDepth = typeof row?.depth === 'number' ? row.depth : ml.depth;
    return {
      id: ml.id,
      label: ml.label || ml.id,
      role: ml.role || 'subject',
      renderMode: effectiveMode,
      url: ml.url,
      depth: liveDepth,
      dots: ml.dots ?? 0,
      notes: ml.notes || '',
      hidden: Boolean(row?.hidden),
      focused: Boolean(row?.focused),
      savedToPlaybook: savedLayerKeySet.has(ml.id),
      savingToPlaybook: pipelineState.savingLayerId === ml.id,
    };
  });

  const showPipelineStrip = Boolean(
    project && !project.renderModuleId && (project.pipeline?.sketch || studyOptions.length > 0 || layerCards.length > 0),
  );
  const providerLabel = formatProviderBadge(
    manifest?.provider ?? pipelineState.providerStatus?.activeProvider,
  );

  const stageRuntimeLayers = useDotwork((s) => s.stage.runtimeLayers);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const selectedTargetLabel = useDotwork((s) => selectNodeDisplayLabel(s, s.selection.entityId));

  // Active Component Workshop view model derived strictly from canonical `selection.scopeStack`
  const workshopComponent = useMemo(() => {
    if (!activeCompScope || !activeCompScope.componentName) return null;
    const compName = activeCompScope.componentName;
    const compIface =
      pcInterface?.components?.find((c) => c.name === compName && !c.isDocumentRoot) ?? null;
    const exclusiveGroups: Array<{ group: string; states: string[]; derived?: boolean }> = [];
    const flags: Array<{ name: string; derived?: boolean; triggers?: string[] }> = [];
    for (const v of compIface?.variants ?? []) {
      if (v.kind === 'exclusive' && v.states?.length) {
        exclusiveGroups.push({
          group: v.group ?? v.name,
          states: v.states,
          derived: v.derived,
        });
      } else {
        flags.push({ name: v.name, derived: v.derived, triggers: v.triggers });
      }
    }
    return {
      name: compName,
      virtId: activeCompScope.componentVirtId ?? activeCompScope.instanceVirtId ?? '',
      readOnly: Boolean(activeCompScope.readOnly || compIface?.readOnly),
      exclusiveGroups,
      flags,
      activeVariants: activeCompScope.activeVariants ?? [],
      viewMode: activeCompScope.viewMode ?? 'context',
      liveInstanceEntityId: activeCompScope.liveInstanceEntityId ?? null,
      usageCount: activeCompScope.usageCount ?? 0,
    };
  }, [activeCompScope, pcInterface]);
  const selectedRef = useDotwork(selectSelectedRef, sameNodeRef);

  const frameHeaders: StageFrameHeader[] = useMemo(() => {
    if (!rootPlugin?.selectionManipulator?.buildFrameHeaders) return [];
    const base = rootPlugin.selectionManipulator.buildFrameHeaders({
      rects: stageRects,
      pcInterface,
      pcTree,
      selectedEntityId,
    });
    if (selectedEntityIds.length <= 1) return base;
    const selSet = new Set(selectedEntityIds);
    return base.map((fh) => (selSet.has(fh.id) && !fh.selected ? { ...fh, selected: true } : fh));
  }, [rootPlugin, stageRects, pcInterface, pcTree, selectedEntityId, selectedEntityIds]);

  const pixelGrid: StagePixelGridSpec = useMemo(() => {
    const anchor =
      frameHeaders.find((fh) => fh.selected && fh.pixelWidth && fh.pixelHeight) ??
      frameHeaders.find((fh) => fh.pixelWidth && fh.pixelHeight);
    if (anchor && anchor.pixelWidth && anchor.pixelHeight && anchor.box.width > 0 && anchor.box.height > 0) {
      return {
        unitX: anchor.box.width / anchor.pixelWidth,
        unitY: anchor.box.height / anchor.pixelHeight,
        originX: anchor.box.x,
        originY: anchor.box.y,
      };
    }
    return { unitX: 1, unitY: 1, originX: 0, originY: 0 };
  }, [frameHeaders]);

  const resolveOverlayLabel = useCallback(
    (id: string, fallback?: string | null): string | null => {
      const node =
        resolvePcNodeByRuntimeId(pcTree, id, activeSceneIndex) ??
        (fallback && fallback !== id
          ? resolvePcNodeByRuntimeId(pcTree, fallback, activeSceneIndex)
          : null);
      if (node) {
        if (node.kind === 'insert') {
          return `slot ${node.slotName ?? node.label}${node.slotState === 'fallback' ? ' (default)' : ''}`;
        }
        if (node.label) return node.label;
      }
      // For drilled-in shadow children of imported components (not present in entry `pcTree`),
      // resolve human name/tag from the live `pcInspectedNode` response.
      if (pcInspectedNode) {
        const afterScope = id.includes('::') ? id.slice(id.indexOf('::') + 2) : id;
        const dotted = afterScope.replace(/\//g, '.').replace(/@\d+(?=\.|$)/g, '');
        const leaf = dotted.includes('.') ? dotted.slice(dotted.lastIndexOf('.') + 1) : dotted;
        if (
          pcInspectedNode.virtId === id ||
          pcInspectedNode.virtId === dotted ||
          (pcInspectedNode.sourceId &&
            (pcInspectedNode.sourceId === leaf || pcInspectedNode.sourceId === fallback))
        ) {
          if (pcInspectedNode.name) return pcInspectedNode.name;
          if (pcInspectedNode.tag) return pcInspectedNode.tag;
        }
      }
      return fallback ?? id;
    },
    [pcTree, activeSceneIndex, pcInspectedNode],
  );
  const pinItems = visiblePins.map((n, idx) => {
    const activePeers = [
      ...(n.activeParticipants ?? []).map((p) => ({
        id: p.sessionId,
        name: p.name,
        color: p.color,
        status: p.status,
        label: p.label ?? null,
      })),
      ...collaborators
        .filter(
          (c) =>
            c.activity?.status &&
            c.activity.status !== 'idle' &&
            c.activity.targetScope === n.id &&
            !(n.activeParticipants ?? []).some((p) => p.principalId === c.id),
        )
        .map((c) => ({
          id: c.id,
          name: c.name,
          status: c.activity!.status,
          label: c.activity?.label ?? null,
        })),
    ];

    const localTurnActive = designerTurn?.pinId === n.id;
    const localTurnLabel = localTurnActive
      ? designerTurn?.phase === 'watching'
        ? 'Designer · Watching motion…'
        : designerTurn?.phase === 'refining'
          ? 'Designer · Refining…'
          : 'Designer · Working…'
      : null;
    const peerActivityLabel =
      activePeers.length > 0
        ? `${activePeers[0]!.name} · ${
            activePeers[0]!.label ||
            (activePeers[0]!.status === 'typing' ? 'Typing…' : `${activePeers[0]!.status}…`)
          }`
        : null;
    const activityLabel = peerActivityLabel ?? localTurnLabel;

    const entries = n.replies.map((r) => ({
      id: r.id,
      author: r.author,
      authorName: r.authorName,
      kind: r.kind,
      text: r.text,
      at: r.at,
      txId: r.txId ?? null,
      txGroupId: r.txGroupId ?? null,
      rev: r.rev ?? null,
      step: r.step
        ? {
            id: r.id,
            action: r.step.action,
            summary: r.step.summary,
            detail: r.step.detail ?? null,
            status: r.step.status,
            durationMs: r.step.durationMs ?? null,
          }
        : null,
      streaming: r.streaming,
      pcFilesTouched: r.pcFilesTouched,
      quickReplies: r.quickReplies,
      attachments: r.attachments,
      blocks: r.blocks,
      reactions: r.reactions,
    }));

    const basePin = {
      id: n.id,
      index: idx + 1,
      x: n.pin!.x,
      y: n.pin!.y,
      claimedBy: n.activeClaim?.holder ?? null,
      activityLabel,
      replyCount: n.replies.filter((r) => (r.kind ?? 'message') === 'message').length,
      resolved: Boolean(n.resolved),
      entries,
      activePeers,
      seenBy: Object.keys(readCursorsByThread[n.id] ?? {})
        .map(
          (pid) =>
            collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
        )
        .filter((name): name is string => Boolean(name)),
      active: activePinId === n.id,
      label: n.text,
    };

    if (n.anchor && 'component' in n.anchor) {
      const resolved = resolveHtmlPinWorldPosition({
        anchor: n.anchor,
        rects: stageRects,
        pcInterface,
      });
      return {
        ...basePin,
        worldX: resolved.worldX,
        worldY: resolved.worldY,
        orphaned: resolved.orphaned,
      };
    }
    return basePin;
  });

  const canvasEngineKey = isSurfaceEngine
    ? `surface:${project?.targetId ?? project?.engine ?? 'dom'}:${project?.pcPath ?? project?.id ?? 'main'}`
    : project?.renderModuleId
      ? `render:${project.renderModuleId}`
      : `canvas:${project?.targetId ?? 'default'}`;

  const previewCanvases: PreviewCanvasOption[] = useMemo(() => {
    if (pcTree && pcTree.nodes.length > 0) {
      const split = splitPcLayerTree(pcTree, pcInterface, {
        entities: entityRows,
        selectedEntityId: null,
        focusedEntityId: null,
        activeSceneIndex,
      });
      if (split.canvases.length > 0) {
        return split.canvases.map((c) => ({
          id: c.id,
          label: c.label,
          sceneIndex: c.sceneIndex,
        }));
      }
    }
    const variants = (playtest?.variants ?? []).filter(
      (v) =>
        v.lifecycle !== 'ephemeral' &&
        v.kind !== 'flag' &&
        !v.group &&
        v.lifecycle !== 'saved',
    );
    return variants.map((v, idx) => ({
      id: v.id,
      label: v.label,
      sceneIndex: idx,
    }));
  }, [pcTree, pcInterface, entityRows, activeSceneIndex, playtest?.variants]);

  const siblingSnapTargets = useMemo<Box[]>(() => {
    if (!selected) return [];
    const excluded = new Set<string>([selected.entity.id, ...selectedEntityIds]);
    const out: Box[] = [];
    for (const [id, rect] of Object.entries(stageRects)) {
      if (excluded.has(id)) continue;
      if (rect.width <= 4 || rect.height <= 4) continue;
      out.push(rect);
      if (out.length >= 60) break;
    }
    return out;
  }, [selected, selectedEntityIds, stageRects]);

  const hitTestBoardEntity = (normPoint: { x: number; y: number }): { id: string; name: string } | null => {
    const hits: Array<{ id: string; name: string; area: number; isBackdrop: boolean }> = [];
    for (const ent of entityRows) {
      if (ent.hidden) continue;
      const nr = stageRects[ent.id] ?? ent.normRect;
      if (!nr) continue;
      if (
        normPoint.x >= nr.x &&
        normPoint.x <= nr.x + nr.width &&
        normPoint.y >= nr.y &&
        normPoint.y <= nr.y + nr.height
      ) {
        const area = Math.max(0, nr.width) * Math.max(0, nr.height);
        const isBackdrop = Boolean(ent.isBackdrop || area > 0.68);
        hits.push({ id: ent.id, name: ent.name, area, isBackdrop });
      }
    }
    hits.sort((a, b) => {
      if (a.isBackdrop !== b.isBackdrop) return a.isBackdrop ? 1 : -1;
      return a.area - b.area;
    });
    const best = hits.find((h) => !h.isBackdrop) ?? hits[0] ?? null;
    return best ? { id: best.id, name: best.name } : null;
  };

  const enterComponentWorkshopByName = (
    compName: string,
    options?: {
      componentSourceId?: string | null;
      componentFile?: string | null;
      returnEntityId?: string | null;
      activeVariants?: string[];
    },
  ): boolean =>
    enterComponentWorkshop({
      componentName: compName,
      componentSourceId: options?.componentSourceId,
      componentFile: options?.componentFile,
      returnEntityId: options?.returnEntityId,
      activeVariants: options?.activeVariants,
      activePcPath: localActivePcPath,
      pcTree,
      pcInterface,
      entityRows,
      project,
      stageRects,
      send,
      onSelectPcPage: props.onSelectPcPage,
    });

  const enterComponentWorkshopForNode = (lookupId: string): boolean => {
    if (!pcTree) return false;
    const node = resolvePcNodeByRuntimeId(pcTree, lookupId, activeSceneIndex);
    if (!node || node.isFallbackPreview) return false;
    const inspectedMatches =
      pcInspectedNode &&
      (pcInspectedNode.virtId === node.virtId ||
        pcInspectedNode.ownerInstanceVirtId === node.virtId);
    const activeVariants =
      inspectedMatches && pcInspectedNode.activeVariants?.length
        ? pcInspectedNode.activeVariants
        : undefined;
    if ((node.kind === 'instance' || node.kind === 'component') && node.componentRef) {
      return enterComponentWorkshopByName(node.componentRef, {
        componentSourceId: node.componentSourceId ?? null,
        componentFile:
          (inspectedMatches ? pcInspectedNode.componentFile : null) ?? node.sourceFile ?? null,
        returnEntityId: node.virtId ?? lookupId,
        activeVariants,
      });
    }
    if (node.kind === 'component' && !node.isDocumentRoot) {
      return enterComponentWorkshopByName(node.label, {
        componentSourceId: node.sourceId ?? null,
        componentFile: node.sourceFile ?? null,
        returnEntityId: node.virtId ?? lookupId,
        activeVariants,
      });
    }
    return false;
  };

  const handleStageWheel = useCallback(
    (payload: StageWheelPayload) => send({ type: 'ui/canvasPanned', ...payload }),
    [send],
  );
  const handleStageDoubleTapZoomFit = useCallback(
    () => send({ type: 'ui/canvasZoomReset' }),
    [send],
  );
  const handleStageBackgroundClick = useCallback(
    () => send({ type: 'ui/entitySelected', entityId: null }),
    [send],
  );

  return (
    <StageCameraViewport
      transformRef={transformRef}
      leftPanelOpen={previewMode ? false : leftPanelOpen}
      rightPanelOpen={previewMode ? false : rightPanelOpen}
      previewMode={previewMode}
      previewViewport={previewViewport}
      smoothCamera={followingPeer && !previewMode}
      pixelGrid={pixelGrid}
      onWheel={previewMode ? undefined : handleStageWheel}
      onDoubleTapZoomFit={previewMode ? undefined : handleStageDoubleTapZoomFit}
      onBackgroundClick={previewMode ? undefined : handleStageBackgroundClick}
      renderLayer={
        isSurfaceEngine && props.onSurfaceMount ? (
          <div
            key={canvasEngineKey}
            ref={props.onSurfaceMount}
            className="dw-html-stage-surface"
            data-testid="studio-surface-mount"
            style={{
              width: '100%',
              height: '100%',
              boxSizing: 'border-box',
              paddingBottom: props.historyCommentContext ? '96px' : undefined,
              overflow: 'visible',
              display: canvases.length > 0 ? 'none' : 'block',
            }}
          />
        ) : (
          <canvas
            key={canvasEngineKey}
            ref={props.onCanvasMount}
            style={canvases.length > 0 ? { display: 'none' } : undefined}
          />
        )
      }
      renderBoard={
        canvases.length > 0
          ? (effectiveTransform) => (
              <CanvasBoardLayer
                canvases={canvases}
                activeCanvasId={activeCanvasId ?? ''}
                zoom={effectiveTransform.z}
                onSelectCanvas={
                  previewMode
                    ? () => {}
                    : (canvasId) => send({ type: 'ui/canvasSelected', canvasId })
                }
                onMoveCanvas={
                  previewMode
                    ? () => {}
                    : (canvasId, x, y) => send({ type: 'ui/canvasMoved', canvasId, x, y })
                }
                onCanvasElement={props.onBoardCanvasElement}
                onSurfaceClick={
                  previewMode
                    ? undefined
                    : (canvasId, normPoint, altKey) => {
                        const target = canvases.find((c) => c.id === canvasId);
                        if (!target) return;
                        const t = transformRef.current;
                        const screenX = (target.x + normPoint.x * target.width) * t.z + t.x;
                        const screenY = (target.y + normPoint.y * target.height) * t.z + t.y;
                        send({
                          type: 'ui/canvasClicked',
                          point: { x: screenX, y: screenY },
                          altKey,
                        });
                      }
                }
                onSurfaceDoubleClick={
                  previewMode
                    ? undefined
                    : (_canvasId, normPoint) => {
                        const hit = hitTestBoardEntity(normPoint);
                        if (!hit) return;
                        if (!enterComponentWorkshopForNode(hit.id)) {
                          send({ type: 'ui/entitySelected', entityId: hit.id });
                        }
                      }
                }
                onSurfaceContextMenu={
                  previewMode
                    ? undefined
                    : (_canvasId, normPoint, clientPt) => {
                        const hit = hitTestBoardEntity(normPoint);
                        const targetId = hit?.id ?? selectedEntityId ?? null;
                        if (hit) {
                          send({ type: 'ui/entitySelected', entityId: hit.id });
                        }
                        const ref: NodeRef | null = targetId
                          ? {
                              targetId: activeScopeTargetId ?? project?.targetId ?? 'any',
                              surfaceId: 'main',
                              mountPath: [],
                              runtimeId: targetId,
                              sourceId: targetId,
                            }
                          : null;
                        const menuW = 216;
                        const menuH = 220;
                        const x = Math.max(8, Math.min(clientPt.x, window.innerWidth - menuW));
                        const y = Math.max(8, Math.min(clientPt.y, window.innerHeight - menuH));
                        setCanvasMenu({ x, y, ref });
                      }
                }
              />
            )
          : undefined
      }
      renderTools={
        previewMode ||
        (canvases.length > 0 &&
          !canvasMenu &&
          !placingComment &&
          !draftPin &&
          pinItems.length === 0 &&
          peerSelections.length === 0 &&
          peerCursors.length === 0 &&
          pendingArtboards.length === 0 &&
          doodleMode === 'off' &&
          doodleStrokes.length === 0 &&
          liveDoodleStrokes.length === 0 &&
          !historySpotlightBoxes?.length &&
          !selected &&
          !highlighted)
          ? undefined
          : (transform) => (
              <ToolsLayer
                stageSize={stageSize}
                transform={transform}
            placingComment={placingComment}
            interaction={canvases.length === 0 ? props.stageHost?.interaction ?? null : null}
            observeSelection={observeCanvasSelection}
            selectedRef={selectedRef}
            resolveOverlayLabel={resolveOverlayLabel}
            frameHeaders={frameHeaders}
            activeDragSource={props.activeDragSource ?? null}
            selected={
              selected
                ? {
                    id: selected.entity.id,
                    label: selected.entity.name,
                    box: selected.box,
                    ...(typeof selectionCaps.rotationDeg === 'number'
                      ? { rotationDeg: selectionCaps.rotationDeg }
                      : {}),
                  }
                : null
            }
            extraSelected={extraSelected}
            highlighted={
              highlighted
                ? {
                    id: highlighted.entity.id,
                    label: highlighted.entity.name,
                    box: highlighted.box,
                  }
                : null
            }
            snapTargets={siblingSnapTargets}
            peerSelections={visiblePeerSelections}
            peerCursors={peerCursors}
            peerSpotlights={peerSpotlights}
            pendingArtboards={pendingArtboards}
            onCancelPendingArtboard={props.onCancelSwarmWorker}
            onPendingArtboardSettled={(id) =>
              send({ type: 'session/pendingArtboardRemoved', id })
            }
            historySpotlightBoxes={historySpotlightBoxes}
            pins={pinItems}
            draftPin={
              draftPin
                ? {
                    x: draftPin.x,
                    y: draftPin.y,
                    ...(draftPin.worldX != null && draftPin.worldY != null
                      ? { worldX: draftPin.worldX, worldY: draftPin.worldY }
                      : {}),
                    entityName: draftPin.entityName,
                  }
                : null
            }
            onCanvasClick={(point, altKey, hitTarget, shiftKey) =>
              send({ type: 'ui/canvasClicked', point, altKey, shiftKey, hitTarget })
            }
            toolMode={inlineTextEdit ? 'textEditing' : canvasToolState.mode}
            onToolEvent={dispatchCanvasTool}
            activeCanvasToolId={resolvedCanvasToolId}
            activeCanvasToolCursor={
              activeCanvasTools?.find((t) => t.id === resolvedCanvasToolId)?.cursor
            }
            canvasToolShortcuts={activeCanvasTools}
            onSelectCanvasTool={setSelectedCanvasToolId}
            activeScopeBox={(() => {
              const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
              if (activeScope?.instanceVirtId) {
                return stageRects[activeScope.instanceVirtId] ?? null;
              }
              return null;
            })()}
            onCanvasToolGesture={
              props.onPcLayerMutate && activeScopeTargetId
                ? (gesture, toolCtx) => {
                    const plugin = props.engineRegistry?.get(activeScopeTargetId);
                    if (!plugin?.buildToolGestureOps) return;
                    const activeScope =
                      scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
                    if (activeScope?.readOnly) return;

                    if (activeScope?.artifactKey) {
                      const art = mountedArtifacts[activeScope.artifactKey];
                      const sceneNode = art?.nodes?.[activeSceneIndex] ?? art?.nodes?.[0] ?? null;
                      const parentId = sceneNode?.sourceId ?? null;
                      if (!parentId) return;
                      const plan = plugin.buildToolGestureOps(gesture, {
                        targetId: activeScopeTargetId,
                        parentId,
                        sceneIndex: activeSceneIndex,
                        scopeLabel: activeScope.label ?? project?.title,
                      });
                      if (!plan || plan.ops.length === 0) return;
                      props.onPcLayerMutate?.(
                        plan.ops as unknown as PcMutationOp[],
                        plan.label,
                      );
                      setSelectedCanvasToolId('select');
                      return;
                    }

                    // Insert inside the element/frame hit under the gesture start (climbing out of
                    // text/instance leaves to their container); blank canvas on frame-based engines
                    // creates a new top-level frame. Without hit-testing, fall back to the selection.
                    const candidateIds: Array<string | null | undefined> = toolCtx?.hitTested
                      ? toolCtx.hitRefs
                          .filter((r) => r.mountPath.length === 0)
                          .map((r) => r.virtId ?? r.runtimeId)
                      : [selected?.entity.id];
                    const caps = plugin.capabilities;
                    const canCreateFrame = Boolean(
                      toolCtx?.hitTested &&
                        !activeScope &&
                        caps.rectSpace === 'world-px' &&
                        !caps.supportsScenes,
                    );
                    const plan = planCanvasToolInsert({
                      plugin,
                      targetId: activeScopeTargetId,
                      gesture,
                      tree: pcTree,
                      candidateIds,
                      sceneIndex: activeSceneIndex,
                      editableFile: activeScope?.sourceFile ?? pcTree?.entry ?? null,
                      scopeRootId:
                        activeScope?.kind === 'component'
                          ? (activeScope.componentVirtId ?? activeScope.componentSourceId ?? null)
                          : null,
                      scopeLabel: activeScope?.label ?? project?.title,
                      newFrameBox:
                        canCreateFrame && toolCtx
                          ? boxFromWorldPoints(toolCtx.worldStart, toolCtx.worldEnd)
                          : null,
                    });
                    if (!plan) return;
                    props.onPcLayerMutate?.(plan.ops, plan.label, { select: plan.select });
                    setSelectedCanvasToolId('select');
                  }
                : undefined
            }
            onSelectRef={(ref, _label, opts) => {
              send({
                type: 'ui/entitySelected',
                entityId: ref ? (ref.virtId ?? ref.runtimeId) : null,
                ref,
                mode: opts?.additive ? 'toggle' : 'replace',
              });
            }}
            onMarqueeSelect={
              canvases.length === 0 && (isSurfaceEngine || Boolean(props.stageHost?.interaction))
                ? (payload: StageMarqueeSelectPayload) => {
                    const gesture = {
                      start: payload.start,
                      current: payload.current,
                      additive: payload.additive,
                      deep: payload.deep,
                      ...(payload.resolvedHits !== undefined
                        ? { resolvedHits: payload.resolvedHits }
                        : {}),
                    };
                    if (payload.phase === 'start') {
                      send({ type: 'ui/marqueeStarted', ...gesture });
                    } else if (payload.phase === 'move') {
                      send({ type: 'ui/marqueeUpdated', ...gesture });
                    } else if (payload.phase === 'commit') {
                      send({ type: 'ui/marqueeCommitted', ...gesture });
                    } else {
                      send({ type: 'ui/marqueeCancelled' });
                    }
                  }
                : undefined
            }
            marqueeScopeRef={
              activeCompScope?.componentVirtId
                ? {
                    targetId: activeScopeTargetId ?? project?.targetId ?? 'html',
                    surfaceId: 'main',
                    mountPath: [],
                    runtimeId: activeCompScope.componentVirtId,
                    virtId: activeCompScope.componentVirtId,
                    sourceId: activeCompScope.componentSourceId ?? activeCompScope.componentVirtId,
                  }
                : null
            }
            onPanViewport={
              previewMode
                ? undefined
                : (dxScreen, dyScreen) =>
                    send({
                      type: 'ui/canvasPanned',
                      delta: { x: dxScreen, y: dyScreen },
                      mousePosition: { x: stageSize.width / 2, y: stageSize.height / 2 },
                      metaKey: false,
                      ctrlKey: false,
                    })
            }
            onSelectFrame={(frameId, opts) =>
              send({
                type: 'ui/entitySelected',
                entityId: frameId,
                mode: opts?.additive ? 'toggle' : 'replace',
              })
            }
            onMoveFrame={
              rootPlugin?.selectionManipulator?.planFrameHeaderMove && props.onPcLayerMutate
                ? (frameId, nextBox, label) => {
                    const plan = rootPlugin.selectionManipulator!.planFrameHeaderMove!({
                      frameId,
                      nextBox,
                      label,
                      pcInterface,
                      pcTree,
                    });
                    commitTransformPlan(plan);
                  }
                : undefined
            }
            onDragActiveChange={props.onDragActiveChange}
            onDropTargetCommit={props.onDropTargetCommit}
            onMoveSelected={
              activeManipulator && manipulatorCtx && selectionCaps.canMove
                ? (dxScreen, dyScreen, phase, coalesceKey) => {
                    const ctx = liveManipulatorCtx()!;
                    if (phase === 'start') {
                      transformStartBoxRef.current = { ...ctx.box };
                    }
                    const startBox = transformStartBoxRef.current ?? ctx.box;
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'move', dxScreen, dyScreen, phase, startBox, coalesceKey },
                        ctx,
                      ),
                      phase,
                    );
                    if (phase === 'end' || phase === 'cancel') transformStartBoxRef.current = null;
                  }
                : undefined
            }
            onMoveSelectedGroup={
              canMoveGroup
                ? (dxWorld, dyWorld, phase) => {
                    if (phase !== 'end') return;
                    const plans = planMultiSelectionMove(liveMultiMoveCtx(), {
                      dxWorld,
                      dyWorld,
                      mode: 'move',
                    });
                    for (const plan of plans) {
                      commitTransformPlan(plan, 'end');
                    }
                  }
                : undefined
            }
            onNudgeSelectedGroup={
              canMoveGroup
                ? (dxPx, dyPx) => {
                    const plans = planMultiSelectionMove(liveMultiMoveCtx(), {
                      dxWorld: dxPx,
                      dyWorld: dyPx,
                      mode: 'nudge',
                    });
                    for (const plan of plans) {
                      commitTransformPlan(plan);
                    }
                  }
                : undefined
            }
            onResizeSelectedBox={
              activeManipulator && manipulatorCtx && selectionCaps.canResizeBox
                ? (nextBox, phase) => {
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'resizeBox', nextBox, phase },
                        liveManipulatorCtx()!,
                      ),
                      phase,
                    );
                  }
                : undefined
            }
            onDoubleClickRef={(ref) => {
              // Double-click a cross-target `<Mount>` -> drill directly into the child engine scope!
              const mountLookupId =
                ref.mountPath.length > 0
                  ? ref.mountPath[ref.mountPath.length - 1]!
                  : (ref.virtId ?? ref.runtimeId);
              const node = pcTree
                ? (resolvePcNodeByRuntimeId(pcTree, mountLookupId, activeSceneIndex) ??
                    (ref.sourceId
                      ? resolvePcNodeByRuntimeId(pcTree, ref.sourceId, activeSceneIndex)
                      : null))
                : null;
              const mountCompName =
                ref.componentRef?.name ?? node?.componentRef ?? node?.tagType ?? null;
              const matchedArtifact = findMountedArtifactEntry(mountedArtifacts, mountCompName);
              if (matchedArtifact && matchedArtifact[1].capabilities.interaction?.drillIn) {
                const [artifactKey, artifact] = matchedArtifact;
                const bareName = bareComponentName(mountCompName) ?? artifact.artifactKey.componentName;
                const usageCount =
                  pcInterface?.componentUsages?.[bareName]?.length ??
                  pcInterface?.componentUsages?.[mountCompName ?? '']?.length ??
                  1;
                if (scopeStack.length === 0) {
                  send({
                    type: 'ui/scopeReset',
                    root: {
                      instanceVirtId: null,
                      artifactKey: null,
                      targetId: project?.targetId ?? pcTree?.target ?? 'any',
                      label: pcTree?.entry ?? project?.title ?? 'Canvas',
                      sourceFile: pcTree?.entry ?? project?.pcPath ?? '',
                      readOnly: false,
                      usageCount: 1,
                    },
                  });
                }
                send({
                  type: 'ui/scopePushed',
                  scope: {
                    instanceVirtId: mountLookupId,
                    artifactKey,
                    targetId: artifact.targetId,
                    label: artifact.artifactKey.componentName,
                    sourceFile: artifact.artifactKey.sourceFile,
                    readOnly: Boolean(artifact.readOnly),
                    usageCount: Math.max(1, usageCount),
                  },
                });
                return;
              }

              // Figma-style double-click on a same-target Component Instance drills into the
              // instance's children in-place (handled by `interaction.hitTest({ intent: 'drill-in' })`),
              // so designers can click into nested elements and override styles directly without
              // being yanked out to Component Workshop. Use right-click -> "Go to Component" (or
              // the right-panel "Main ↗" button) to edit the main component definition.

              if (!props.onPcLayerMutate || !pcTree) return;
              if (!node || node.isFallbackPreview) return;
              // Double-click a text node (or leaf element containing a single text node) -> inline canvas text editor
              const textChild =
                node.kind === 'text'
                  ? node
                  : node.children?.length === 1 && node.children[0]?.kind === 'text'
                    ? node.children[0]
                    : null;
              if (
                textChild &&
                !textChild.isFallbackPreview &&
                textChild.sourceId &&
                !/^\{[\s\S]*\}$/.test(textChild.label.trim())
              ) {
                const box =
                  stageNodeRects[ref.runtimeId]?.bounds ??
                  (ref.virtId ? stageRects[ref.virtId] : undefined) ??
                  stageRects[ref.runtimeId] ??
                  selected?.box;
                if (box) {
                  setInlineTextEdit({
                    id: textChild.sourceId,
                    text: textChild.label.replace(/^"(.*)"$/, '$1'),
                    box,
                  });
                }
              }
            }}
            inlineTextEdit={inlineTextEdit}
            onCommitInlineText={(textId, nextText) => {
              setInlineTextEdit(null);
              if (!props.onPcLayerMutate) return;
              props.onPcLayerMutate(
                { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
                'Edit text',
              );
            }}
            onCancelInlineText={() => setInlineTextEdit(null)}
            onContextMenuRef={(ref, clientPt) => {
              const menuW = 290;
              const menuH = 220;
              const x = Math.max(8, Math.min(clientPt.x, window.innerWidth - menuW));
              const y = Math.max(8, Math.min(clientPt.y, window.innerHeight - menuH));
              setCanvasMenu({ x, y, ref });
            }}
            canvasContextMenu={
              canvasMenu ? (() => {
                const menuNode = resolvePcNodeByRuntimeId(
                  pcTree,
                  canvasMenu.ref?.virtId ?? canvasMenu.ref?.runtimeId ?? selectedEntityId,
                  activeSceneIndex,
                );
                const targetBox =
                  (canvasMenu.ref?.virtId ? stageRects[canvasMenu.ref.virtId] : null) ??
                  (canvasMenu.ref?.runtimeId ? stageRects[canvasMenu.ref.runtimeId] : null) ??
                  (canvasMenu.ref?.sourceId ? stageRects[canvasMenu.ref.sourceId] : null) ??
                  selected?.box ??
                  null;
                const activePcEntry = (
                  localActivePcPath ??
                  pcTree?.entry ??
                  pcInterface?.entry ??
                  ''
                )
                  .replace(/^\/+/, '')
                  .replace(/^pc\//, '');
                const menuRuntimeId =
                  canvasMenu.ref?.runtimeId ?? canvasMenu.ref?.virtId ?? selectedEntityId ?? '';
                const menuAfterScope = menuRuntimeId.includes('::')
                  ? menuRuntimeId.slice(menuRuntimeId.indexOf('::') + 2)
                  : menuRuntimeId;
                const menuShadowOwnerId =
                  canvasMenu.ref?.instancePath?.[0] ??
                  (menuAfterScope.includes('/')
                    ? menuAfterScope.split('/')[0]!.replace(/@\d+$/, '')
                    : menuAfterScope.includes('.')
                      ? menuAfterScope.split('.')[0]!.replace(/@\d+$/, '')
                      : null) ??
                  pcInspectedNode?.ownerInstanceSourceId ??
                  null;
                const shadowOwnerMenuNode = menuShadowOwnerId
                  ? resolvePcNodeByRuntimeId(pcTree, menuShadowOwnerId, activeSceneIndex)
                  : null;
                const effectiveMenuInstanceNode =
                  menuNode && (menuNode.kind === 'instance' || menuNode.kind === 'component') && menuNode.componentRef
                    ? menuNode
                    : shadowOwnerMenuNode &&
                        (shadowOwnerMenuNode.kind === 'instance' || shadowOwnerMenuNode.kind === 'component') &&
                        shadowOwnerMenuNode.componentRef
                      ? shadowOwnerMenuNode
                      : null;
                const instanceCompDef =
                  canvasMenu.ref?.componentRef ??
                  (effectiveMenuInstanceNode?.componentRef
                    ? pcInterface?.components?.find(
                        (c) =>
                          c.name === effectiveMenuInstanceNode.componentRef ||
                          c.name === bareComponentName(effectiveMenuInstanceNode.componentRef),
                      ) ?? {
                        name: effectiveMenuInstanceNode.componentRef,
                        file: effectiveMenuInstanceNode.sourceFile ?? activePcEntry ?? null,
                      }
                    : null);
                const canGoToComponent = Boolean(
                  instanceCompDef &&
                    (instanceCompDef.name || menuNode?.componentSourceId),
                );
                // Detect caller-side style overrides on the inspected shadow child so the designer
                // can commit them back to the main component or reset them from the right-click menu.
                const inspectedOverrideDecls =
                  pcInspectedNode &&
                  pcInspectedNode.ownerInstanceSourceId &&
                  pcInspectedNode.sourceId
                    ? Object.entries(pcInspectedNode.styles ?? {}).filter(
                        ([, val]) => val.origin.kind === 'override',
                      )
                    : [];
                const canPushOrResetOverrides = Boolean(
                  props.onPcLayerMutate &&
                    pcInspectedNode?.ownerInstanceSourceId &&
                    pcInspectedNode?.sourceId &&
                    inspectedOverrideDecls.length > 0,
                );
                return (
                  <>
                    <div
                      style={{ position: 'fixed', inset: 0, zIndex: 59, pointerEvents: 'auto' }}
                      onPointerDown={(e) => {
                        e.stopPropagation();
                        setCanvasMenu(null);
                      }}
                      onMouseDown={(e) => {
                        e.stopPropagation();
                        setCanvasMenu(null);
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        setCanvasMenu(null);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        setCanvasMenu(null);
                      }}
                    />
                    <PopoverSurface
                      placement="fixed"
                      ref={(el: HTMLDivElement | null) => {
                        el?.focus({ preventScroll: true });
                      }}
                      style={{
                        left: `${canvasMenu.x}px`,
                        top: `${canvasMenu.y}px`,
                        width: 'max-content',
                        minWidth: '240px',
                        maxWidth: '340px',
                        zIndex: 60,
                        pointerEvents: 'auto',
                        outline: 'none',
                      }}
                      root={{
                        role: 'menu',
                        tabIndex: -1,
                        'data-testid': 'canvas-context-menu',
                        onKeyDown: (e) => {
                          if (e.key === 'Escape') {
                            e.preventDefault();
                            e.stopPropagation();
                            e.nativeEvent.stopPropagation();
                            setCanvasMenu(null);
                          }
                        },
                        onPointerDown: (e) => e.stopPropagation(),
                        onPointerUp: (e) => e.stopPropagation(),
                        onMouseDown: (e) => e.stopPropagation(),
                        onClick: (e) => e.stopPropagation(),
                        onDoubleClick: (e) => e.stopPropagation(),
                      }}
                    >
                    {targetBox ? (
                      <MenuRow
                        root={{
                          role: 'menuitem',
                          'data-testid': 'canvas-ctx-center',
                          onClick: () => {
                            send({ type: 'ui/canvasCenterBox', box: targetBox, fitZoom: false });
                            setCanvasMenu(null);
                          },
                        }}
                        meta={<BadgePill>⌘2</BadgePill>}
                      >
                        Center in Canvas
                      </MenuRow>
                    ) : null}

                    {menuNode &&
                    !menuNode.isFallbackPreview &&
                    menuNode.sourceId &&
                    props.onPcLayerMutate &&
                    (menuNode.kind === 'element' || menuNode.kind === 'instance') ? (
                      <MenuRow
                        root={{
                          role: 'menuitem',
                          'data-testid': 'canvas-ctx-create-component',
                          onClick: () => {
                            const name =
                              (menuNode.label || 'Component')
                                .replace(/[^A-Za-z0-9]+/g, ' ')
                                .trim()
                                .split(/\s+/)
                                .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
                                .join('') || 'Component';
                            props.onPcLayerMutate!(
                              { op: 'convertToComponent', elementId: menuNode.sourceId!, name },
                              `Create component ${name}`,
                            );
                            setCanvasMenu(null);
                          },
                        }}
                        meta={<BadgePill>⌥⌘K</BadgePill>}
                      >
                        Create Component
                      </MenuRow>
                    ) : null}

                    {menuNode &&
                    !menuNode.isFallbackPreview &&
                    menuNode.sourceId &&
                    menuNode.inComponent &&
                    props.onPcLayerMutate &&
                    (menuNode.kind === 'element' || menuNode.kind === 'instance') ? (
                      <MenuRow
                        root={{
                          role: 'menuitem',
                          'data-testid': 'canvas-ctx-convert-slot',
                          onClick: () => {
                            const slotName =
                              (menuNode.label || 'children').replace(/[^A-Za-z0-9]+/g, '') ||
                              'children';
                            props.onPcLayerMutate!(
                              { op: 'convertToSlot', elementId: menuNode.sourceId!, name: slotName },
                              `Convert to slot ${slotName}`,
                            );
                            setCanvasMenu(null);
                          },
                        }}
                      >
                        Convert to Slot
                      </MenuRow>
                    ) : null}

                    {canGoToComponent && instanceCompDef ? (
                      <MenuRow
                        root={{
                          role: 'menuitem',
                          'data-testid': 'canvas-ctx-go-to-main',
                          onClick: () => {
                            const returnId =
                              canvasMenu.ref?.runtimeId ??
                              canvasMenu.ref?.virtId ??
                              selectedEntityId ??
                              null;
                            enterComponentWorkshopByName(instanceCompDef.name, {
                              componentSourceId:
                                effectiveMenuInstanceNode?.componentSourceId ??
                                menuNode?.componentSourceId ??
                                null,
                              componentFile: instanceCompDef.file ?? null,
                              returnEntityId: returnId,
                            });
                            setCanvasMenu(null);
                          },
                        }}
                      >
                        Go to Component ({instanceCompDef.name})
                      </MenuRow>
                    ) : null}

                    {canPushOrResetOverrides && pcInspectedNode ? (
                      <>
                        <MenuRow
                          root={{
                            role: 'menuitem',
                            'data-testid': 'canvas-ctx-push-overrides',
                            onClick: () => {
                              const ownerInstId = pcInspectedNode.ownerInstanceSourceId!;
                              const mainElemId = pcInspectedNode.sourceId!;
                              const ops: PcMutationOp[] = [];
                              for (const [property, val] of inspectedOverrideDecls) {
                                if (val.origin.kind !== 'override') continue;
                                ops.push({
                                  op: 'setElementStyleDecl',
                                  elementId: mainElemId,
                                  property,
                                  value: evaluatedValueToPcExpr(val),
                                });
                                ops.push({
                                  op: 'removeOverrideStyleDecl',
                                  instanceId: ownerInstId,
                                  path: val.origin.path,
                                  property,
                                });
                              }
                              if (ops.length > 0) {
                                props.onPcLayerMutate!(
                                  ops,
                                  `Push ${inspectedOverrideDecls.length} ${inspectedOverrideDecls.length === 1 ? 'override' : 'overrides'} to ${instanceCompDef?.name ?? 'main component'}`,
                                );
                              }
                              setCanvasMenu(null);
                            },
                          }}
                        >
                          Push Overrides to Main ({inspectedOverrideDecls.length})
                        </MenuRow>
                        <MenuRow
                          root={{
                            role: 'menuitem',
                            'data-testid': 'canvas-ctx-reset-overrides',
                            onClick: () => {
                              const ownerInstId = pcInspectedNode.ownerInstanceSourceId!;
                              const ops: PcMutationOp[] = [];
                              for (const [property, val] of inspectedOverrideDecls) {
                                if (val.origin.kind !== 'override') continue;
                                ops.push({
                                  op: 'removeOverrideStyleDecl',
                                  instanceId: ownerInstId,
                                  path: val.origin.path,
                                  property,
                                });
                              }
                              if (ops.length > 0) {
                                props.onPcLayerMutate!(ops, 'Reset instance overrides');
                              }
                              setCanvasMenu(null);
                            },
                          }}
                        >
                          Reset Overrides
                        </MenuRow>
                      </>
                    ) : null}

                    {menuNode &&
                    !menuNode.isFallbackPreview &&
                    menuNode.sourceId &&
                    props.onPcLayerMutate ? (
                      <>
                        <MenuDivider />
                        <MenuRow
                          danger
                          root={{
                            role: 'menuitem',
                            'data-testid': 'canvas-ctx-delete',
                            onClick: () => {
                              props.onPcLayerMutate!(
                                { op: 'deleteNode', nodeId: menuNode.sourceId! },
                                `Delete ${menuNode.label}`,
                              );
                              send({ type: 'ui/entitySelected', entityId: null });
                              setCanvasMenu(null);
                            },
                          }}
                          meta={<BadgePill>⌫</BadgePill>}
                        >
                          Delete
                        </MenuRow>
                      </>
                    ) : null}
                    </PopoverSurface>
                  </>
                );
              })() : null
            }
            onResizeSelected={
              activeManipulator && manipulatorCtx && selectionCaps.canScale
                ? (scaleRatio, phase, coalesceKey) => {
                    const ctx = liveManipulatorCtx()!;
                    if (phase === 'start') {
                      transformStartBoxRef.current = { ...ctx.box };
                    }
                    const startBox = transformStartBoxRef.current ?? ctx.box;
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'scale', scaleRatio, phase, startBox, coalesceKey },
                        ctx,
                      ),
                      phase,
                    );
                    if (phase === 'end' || phase === 'cancel') transformStartBoxRef.current = null;
                  }
                : undefined
            }
            onRotateSelected={
              activeManipulator && manipulatorCtx && selectionCaps.canRotate
                ? (deltaDeg, phase, coalesceKey) => {
                    const ctx = liveManipulatorCtx()!;
                    if (phase === 'start') {
                      transformStartBoxRef.current = { ...ctx.box };
                    }
                    const startBox = transformStartBoxRef.current ?? ctx.box;
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'rotate', deltaDeg, phase, startBox, coalesceKey },
                        ctx,
                      ),
                      phase,
                    );
                    if (phase === 'end' || phase === 'cancel') transformStartBoxRef.current = null;
                  }
                : undefined
            }
            onNudgeSelected={
              activeManipulator && manipulatorCtx && selectionCaps.canMove
                ? (dxPx, dyPx) => {
                    const scopeBox = {
                      x: 0,
                      y: 0,
                      width: Math.max(1, manipulatorCtx.stageSize.width),
                      height: Math.max(1, manipulatorCtx.stageSize.height),
                    };
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        {
                          kind: 'nudge',
                          dxPx,
                          dyPx,
                          dxNorm: dxPx / scopeBox.width,
                          dyNorm: dyPx / scopeBox.height,
                          scopeBox,
                        },
                        manipulatorCtx,
                      ),
                    );
                  }
                : undefined
            }
            onPinClick={(pinId) => {
              const nextPinId = activePinId === pinId ? null : pinId;
              send({ type: 'ui/pinSelected', pinId: nextPinId });
              if (nextPinId) {
                const targetPin = visiblePins.find((p) => p.id === nextPinId);
                const lastEntryId =
                  targetPin?.replies[targetPin.replies.length - 1]?.id ?? targetPin?.id;
                if (lastEntryId) {
                  send({ type: 'ui/threadReadMarked', threadId: nextPinId, lastEntryId });
                }
              }
            }}
            onPinClose={() => send({ type: 'ui/pinSelected', pinId: null })}
            onPinReply={(pinId, text) => {
              if (!project) return;
              const pinNote = visiblePins.find((p) => p.id === pinId);
              send({
                type: 'ui/messageSubmitted',
                projectId: project.id,
                entityId: pinNote?.entityId ?? null,
                pinId,
                text,
                isRule: false,
                attachments: [],
              });
            }}
            onPinToggleResolve={(pinId, nextResolved) =>
              send({ type: 'ui/pinResolved', threadId: pinId, resolved: nextResolved })
            }
            onPinCancelActive={(pinId) => {
              send({ type: 'ui/turnCancelled' });
              send({ type: 'ui/pinCancelRequested', threadId: pinId });
            }}
            onPinRevertTx={(txId, txGroupId) =>
              send({ type: 'ui/pinRevertRequested', txId, txGroupId })
            }
            onPinTypingChange={(pinId, typing) =>
              send({ type: 'ui/typingChanged', threadId: pinId, typing })
            }
            onPinAnswerPrompt={(entryId, promptId, answer) =>
              send({
                type: 'ui/promptAnswered',
                entryId,
                promptId,
                selectedIds: answer.selectedIds,
                value: answer.value,
                note: answer.note,
              })
            }
            onPinSelectGallery={(entryId, galleryId, itemId) =>
              send({ type: 'ui/galleryItemSelected', entryId, galleryId, itemId })
            }
            onPinReact={(entryId, emoji) =>
              send({ type: 'ui/entryReacted', entryId, emoji })
            }
            onPinUploadFile={(pinId, file) =>
              send({ type: 'ui/threadFileUploadRequested', threadId: pinId, file })
            }
            resolveBlobUrl={props.resolveBlobUrl}
            doodleMode={doodleMode}
            doodleColor={doodleColor}
            selectedTargetLabel={selectedTargetLabel}
            doodlesDimmed={doodlesDimmed}
            doodleStrokes={filterDoodleStrokesForDoc(doodleStrokes, localActivePcPath)}
            liveDoodleStrokes={liveDoodleStrokes}
            onDoodleLiveStroke={(stroke) =>
              send({
                type: 'ui/doodleLiveStrokeUpdated',
                stroke: stroke ? { ...stroke, document: localActivePcPath ?? null } : null,
              })
            }
            onDoodleStrokeCommit={(req) =>
              send({
                type: 'ui/doodleStrokeCommitted',
                kind: req.kind,
                color: req.color,
                width: req.width,
                points: req.points,
                pointTimesMs: req.pointTimesMs,
                durationMs: req.durationMs,
                targetId: selectedEntityId ?? undefined,
                targetLabel: selectedTargetLabel ?? undefined,
                docPath: localActivePcPath ?? undefined,
              })
            }
            onDraftPinDismiss={() => send({ type: 'ui/draftPinDismissed' })}
            onDraftPinSubmit={(text, isRule) => {
              if (!project || !draftPin) return;
              const anchor =
                draftPin.worldX != null && draftPin.worldY != null
                  ? buildHtmlPinAnchor({
                      worldX: draftPin.worldX,
                      worldY: draftPin.worldY,
                      entityId: draftPin.entityId,
                      entryFile: localActivePcPath ?? pcInterface?.entry ?? project?.pcPath ?? null,
                      sourceId: draftPin.sourceId,
                      sourceFile: draftPin.sourceFile,
                      elementLabel: draftPin.entityName,
                      targetBox: draftPin.targetBox,
                      rects: stageRects,
                      pcInterface,
                      pcTree: pcTree?.nodes ?? null,
                    })
                  : {
                      surface: 'stage' as const,
                      entityId: draftPin.entityId,
                      localUv: [draftPin.x, draftPin.y] as [number, number],
                    };
              const hctx = props.historyCommentContext;
              const enrichedText = hctx
                ? `[History ${hctx.beatId} · "${hctx.beatLabel}" · ${hctx.refName}] ${text}`
                : text;
              if (hctx) {
                props.onRecordHistoryBeatNote?.(hctx.beatId, text, draftPin.entityId);
              }
              send({
                type: 'ui/pinSubmitted',
                projectId: project.id,
                text: enrichedText,
                isRule,
                x: draftPin.x,
                y: draftPin.y,
                worldX: draftPin.worldX,
                worldY: draftPin.worldY,
                anchor,
                entityId: draftPin.entityId,
              });
            }}
          />
        )
      }
      chromeLayer={
        previewMode ? (
          <PreviewHud
            projectTitle={project?.title ?? 'Preview'}
            canvases={previewCanvases}
            activeSceneIndex={activeSceneIndex}
            viewport={previewViewport}
            onSelectCanvas={(sceneIndex) => send({ type: 'ui/sceneTapped', sceneIndex })}
            onRestart={() => {
              if (previewCanvases.length > 0) {
                send({ type: 'ui/sceneTapped', sceneIndex: previewCanvases[0]!.sceneIndex });
              }
              send({ type: 'ui/simReset' });
            }}
            onChangeViewport={(viewport) =>
              send({ type: 'ui/previewViewportChanged', viewport })
            }
            onExitPreview={() => send({ type: 'ui/previewToggled', active: false })}
          />
        ) : (
        <>
          {workshopComponent ? (
            <div
              aria-hidden="true"
              className="dw-workshop-frame"
              data-testid="component-workshop-frame"
            />
          ) : null}

          {showPipelineStrip ? (
            <PipelineStrip
              activeStage={pipelineState.activeStage}
              hasDoodle={Boolean(project?.pipeline?.sketch)}
              hasStudies={studyOptions.length > 0}
              layerCount={layerCards.length}
              providerLabel={providerLabel}
              playbookCount={pipelineState.playbookEntries.length}
              doodleUrl={project?.pipeline?.sketch ?? null}
              studies={studyOptions}
              onSelectStage={(stage) => send({ type: 'ui/pipelineStageSelected', stage })}
              onOpenDoodleEditor={() => send({ type: 'ui/modalOpened', modal: 'doodle' })}
              onSelectStudy={(study) => {
                send({
                  type: 'ui/variationPicked',
                  noteId: 'pipeline-strip',
                  replyId: 'pipeline-study',
                  choiceId: study.id,
                  choiceLabel: study.label,
                  choiceUrl: study.url,
                });
                send({ type: 'ui/pipelineStageSelected', stage: 'canvas' });
              }}
            />
          ) : null}

          <LayersDrawer
            open={pipelineState.activeStage === 'layers' && layerCards.length > 0}
            providerLabel={providerLabel}
            layers={layerCards}
            rechoreographing={pipelineState.rechoreographing}
            playbookCount={pipelineState.playbookEntries.length}
            onClose={() => send({ type: 'ui/pipelineStageSelected', stage: 'canvas' })}
            onToggleMode={(layerId, mode) => {
              if (!project) return;
              send({
                type: 'ui/layerRenderModeChanged',
                projectId: project.id,
                branchId: activeBranch.id,
                layerId,
                mode,
              });
            }}
            onChangeDepth={(layerId, depth) => {
              if (!project) return;
              send({
                type: 'ui/layerDepthAdjusted',
                projectId: project.id,
                layerId,
                depth,
              });
            }}
            onToggleFocus={(layerId) => send({ type: 'ui/entityFocusToggled', entityId: layerId })}
            onToggleVisibility={(layerId) =>
              send({ type: 'ui/entityVisibilityToggled', entityId: layerId })
            }
            onSaveToPlaybook={(layerId) => {
              if (!project) return;
              const ml = manifestLayers.find((l) => l.id === layerId);
              const card = layerCards.find((c) => c.id === layerId);
              if (!ml || !card) return;
              send({
                type: 'ui/playbookLayerSaved',
                projectId: project.id,
                projectTitle: project.title,
                layerId,
                entry: {
                  layerId,
                  layerLabel: card.label,
                  role: card.role,
                  renderMode: card.renderMode,
                  depth: card.depth,
                  zRelief: ml.zRelief,
                  stroke: ml.stroke,
                  brush: ml.brush,
                  drift: ml.drift ?? null,
                  flows: ml.flows ?? [],
                  swing: ml.swing ?? null,
                  body: ml.body ?? null,
                  hasAccents: Boolean(ml.accents?.length),
                  note: ml.notes || '',
                },
              });
            }}
            onRechoreograph={() => {
              if (!manifest?.cacheKey) return;
              send({
                type: 'ui/layersRechoreographRequested',
                cacheKey: manifest.cacheKey,
                label: project?.title || '',
              });
            }}
          />

          <StageChrome
            renderOnly="loader"
            playing={playing}
            placingComment={placingComment}
            doodleActive={doodleMode !== 'off'}
            doodleMode={doodleMode}
            onDoodleModeChange={(mode) => send({ type: 'ui/doodleModeChanged', mode })}
            doodleColor={doodleColor}
            onDoodleColorChange={(color) => send({ type: 'ui/doodleColorChanged', color })}
            sketchingPath={doodleMode === 'arrow'}
            hasGesturePath={false}
            filmstripFrames={filmstripFrames}
            filmstripLoading={filmstripLoading}
            zoom={1}
            fps={0}
            dotCount={0}
            loadingText={progressText}
            loadingDetail={progressDetail}
            loadingProgress={progressValue}
            history={
              sessionHistory.length > 0
                ? sessionHistory
                : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }))
            }
            historyCursor={
              sessionHistory.length > 0 ? sessionHistoryCursor : activeBranch.cursor
            }
            canUndoOverride={
              sessionCanUndo || authoringCanUndo || activeBranch.cursor > 0
            }
            canRedoOverride={
              sessionCanRedo || authoringCanRedo || activeBranch.cursor < activeBranch.history.length
            }
            onTogglePlay={hasPlaybackClock ? () => send({ type: 'ui/playToggled' }) : undefined}
            onResetSim={hasSimulationReset ? () => send({ type: 'ui/simReset' }) : undefined}
            onToggleCommentMode={() => send({ type: 'ui/commentModeToggled' })}
            onScrubFilmstripTime={props.onScrubFilmstripTime}
            onClearFilmstrip={() => send({ type: 'ui/filmstripCleared' })}
            onOpenDoodle={() =>
              send({ type: 'ui/doodleModeChanged', mode: doodleMode === 'off' ? 'stroke' : 'off' })
            }
            onZoomIn={() => send({ type: 'ui/canvasZoomStepped', direction: 'in' })}
            onZoomOut={() => send({ type: 'ui/canvasZoomStepped', direction: 'out' })}
            onZoomReset={() => send({ type: 'ui/canvasZoomReset' })}
            onUndo={() => send({ type: 'ui/historyUndone' })}
            onRedo={() => send({ type: 'ui/historyRedone' })}
            onScrubHistory={(cursor) => send({ type: 'ui/historyScrubbed', cursor })}
          />
        </>
        )
      }
    />
  );
}

type StageBottomBarProps = {
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  engineRegistry?: RenderEngineRegistry;
  stageHost?: StageHost | null;
  sessionClient?: DotworkSessionClient | null;
  onRecordRecentEdit?: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  directPromptFocusNonce?: number;
  selectedCanvasToolId?: string;
  onSelectCanvasTool?: (toolId: string) => void;
  canMutateCanvas?: boolean;
};

/**
 * Bottom stage toolbar mounted inside `StudioWorkspace`'s `bottomDock` slot (`centerHud`),
 * so it automatically stays equidistantly centered between the left and right sidebars
 * as they open, close, or resize.
 * Outer visibility gate ensures ZERO subscriptions (and zero 60fps telemetry wakes) in Preview
 * or Follow mode.
 */
export function StageBottomBar(props: StageBottomBarProps) {
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const isActivelyFollowing = useDotwork((s) =>
    Boolean(s.session.followingPeerId || (s.session.followMode.kind === 'auto' && !s.session.followMode.paused)),
  );
  if (previewMode || isActivelyFollowing) return null;
  return <StageBottomBarOpen {...props} />;
}

function StageBottomBarOpen(props: StageBottomBarProps) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const staging = useDotwork((s) => s.session.staging);
  const synthesisProgress = useDotwork((s) => s.session.synthesisProgress);
  const playing = useDotwork((s) => s.stage.playing);
  const { fps, dotCount } = useStageTelemetry();
  const playtest = useDotwork((s) => s.stage.playtest);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const selectedEntityIds = useDotwork((s) => s.selection.entityIds);
  const isMultiSelect = selectedEntityIds.length > 1;
  const pcTree = useDotwork((s) => s.session.pcTree);
  const designerTurn = useDotwork((s) => s.designer.turn);
  const attachments = useDotwork((s) => s.notes.attachments);
  const authoringCanUndo = useDotwork((s) => s.stage.authoringCanUndo);
  const authoringCanRedo = useDotwork((s) => s.stage.authoringCanRedo);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const sessionCanUndo = useDotwork((s) => s.stage.sessionCanUndo);
  const sessionCanRedo = useDotwork((s) => s.stage.sessionCanRedo);
  const placingComment = useDotwork((s) => s.canvas.placingComment);
  const filmstripFrames = useDotwork((s) => s.session.filmstripFrames);
  const filmstripLoading = useDotwork((s) => s.session.filmstripLoading);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const activePcPath = useDotwork((s) => s.session.activePcPath);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const doodleMode = useDotwork((s) => s.session.doodleMode);
  const doodleColor = useDotwork((s) => s.session.doodleColor);
  const allDoodleStrokes = useDotwork((s) => s.session.doodleStrokes);
  const docDoodleStrokes = useMemo(
    () => filterDoodleStrokesForDoc(allDoodleStrokes, activePcPath),
    [allDoodleStrokes, activePcPath],
  );
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const doodleTokenSwatches = useMemo(
    () => extractColorTokenSwatches(pcInterface),
    [pcInterface],
  );

  const directPromptTargetLabel = useDotwork((s) =>
    s.selection.entityIds.length > 1
      ? `${s.selection.entityIds.length} items selected`
      : selectNodeDisplayLabel(s, s.selection.entityId),
  );

  const {
    activePlugin,
    activeCanvasTools,
    resolvedCanvasToolId,
  } = resolveActiveCanvasToolContext({
    scopeStack,
    pcTarget: pcTree?.target,
    projectTargetId: project?.targetId,
    engineRegistry: props.engineRegistry,
    canMutateCanvas: props.canMutateCanvas ?? true,
    selectedCanvasToolId: props.selectedCanvasToolId,
  });
  const activeCaps = activePlugin?.capabilities ?? null;
  const setSelectedCanvasToolId = props.onSelectCanvasTool;
  const timelinePlaying = useDotwork((s) => s.stage.timelinePlaying);
  const timelineTimeSeconds = useDotwork((s) => s.stage.timelineTimeSeconds);
  const activeDockLens = useDotwork((s) => s.stage.activeDockLens);
  const autoKey = useDotwork((s) => s.stage.autoKey);
  const selectedTimelineItem = useDotwork((s) => s.stage.selectedTimelineItem);
  const mountedArtifacts = useDotwork((s) => s.stage.mountedArtifacts);

  const selectedPcNode = useMemo(
    () =>
      selectedEntityId
        ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
        : null,
    [activeSceneIndex, pcTree, selectedEntityId],
  );
  const matchedMount = useMemo(() => {
    if (!selectedPcNode) return null;
    const mountCompName = selectedPcNode.componentRef ?? selectedPcNode.tagType ?? null;
    return findMountedArtifactEntry(mountedArtifacts, mountCompName);
  }, [mountedArtifacts, selectedPcNode]);
  const mountedArtifact = matchedMount?.[1] ?? null;
  const mountedCaps =
    mountedArtifact?.capabilities ??
    (mountedArtifact?.targetId
      ? (props.engineRegistry?.get(mountedArtifact.targetId)?.capabilities ?? null)
      : null);

  const nodeOverride = useMemo(
    () => props.stageHost?.describeNodeCapabilities?.(selectedEntityId ?? null) ?? null,
    [playtest, props.stageHost, selectedEntityId],
  );

  const barCaps = useMemo(
    () =>
      resolveActiveBarCapabilities({
        rootCapabilities: activeCaps,
        rootScopeId: activeCaps?.targetId ?? 'stage',
        rootScopeLabel: project?.title ?? activeCaps?.label ?? 'Scene',
        mountedCapabilities: mountedCaps,
        mountedScopeId: mountedArtifact ? (selectedPcNode?.virtId ?? mountedArtifact.targetId) : null,
        mountedScopeLabel: mountedArtifact ? (selectedPcNode?.label ?? mountedArtifact.artifactKey.componentName) : null,
        selectedNodeId: selectedEntityId,
        selectedNodeLabel: directPromptTargetLabel,
        canvasTools: activeCanvasTools,
        playtestTimeline: playtest?.timeline ?? null,
        hasPlaytest: Boolean(playtest),
        nodeOverride,
        hasDirectPrompt: Boolean(project),
        activeCanvasToolId: resolvedCanvasToolId,
        timelinePlaying,
        autoKey,
        doodleStrokeCount: docDoodleStrokes.length,
      }),
    [
      activeCanvasTools,
      activeCaps,
      autoKey,
      directPromptTargetLabel,
      docDoodleStrokes.length,
      mountedArtifact,
      mountedCaps,
      nodeOverride,
      playtest,
      project,
      resolvedCanvasToolId,
      selectedEntityId,
      selectedPcNode?.virtId,
      selectedPcNode?.label,
      timelinePlaying,
    ],
  );

  const hasPlaybackClock = Boolean(activeCaps && activeCaps.clockModel !== 'static');
  const hasSimulationReset = Boolean(barCaps.resolved.simulation?.canReset);

  const visibleProposals = staging.proposals.filter((p) => !p.private);
  const dockedTrayContent =
    synthesisProgress || visibleProposals.length > 0 ? (
      <div className="dw-dock-tray-stack">
        {synthesisProgress ? (
          <div
            className="dw-dock-tray dw-dock-tray--progress"
            data-testid="live-pipeline-progress"
            role="status"
            aria-live="polite"
          >
            <div className="dw-dock-progress-head">
              <span className="dw-dock-progress-title">
                {synthesisProgress.label}
                {synthesisProgress.totalSteps > 1
                  ? ` (${Math.min(synthesisProgress.stepIndex + 1, synthesisProgress.totalSteps)}/${synthesisProgress.totalSteps})`
                  : ''}
              </span>
              <span className="dw-dock-progress-meta">
                <span>{synthesisProgress.targetId}</span>
                <button
                  type="button"
                  className="dw-staging-dismiss"
                  aria-label="Dismiss pipeline progress"
                  onClick={() => send({ type: 'session/synthesisProgressCleared' })}
                >
                  ✕
                </button>
              </span>
            </div>
            {synthesisProgress.detail ? (
              <div className="dw-dock-progress-detail">{synthesisProgress.detail}</div>
            ) : null}
            <div className="dw-dock-progress-track">
              <div
                className="dw-dock-progress-fill"
                style={{
                  width: `${Math.round(Math.max(0, Math.min(1, synthesisProgress.fraction)) * 100)}%`,
                  background: synthesisProgress.fraction >= 1 ? '#6ee7b7' : '#7dd3fc',
                }}
              />
            </div>
          </div>
        ) : null}

        {visibleProposals.length > 0 ? (
          <div
            className="dw-dock-tray dw-staging-tray"
            role="region"
            aria-label="AI proposed variations"
          >
            <span className="dw-staging-label">AI Variations</span>
            <div className="dw-staging-chips">
              {visibleProposals.map((prop, idx) => {
                const isActive = staging.previewingId === prop.id;
                return (
                  <span key={prop.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                    <button
                      type="button"
                      className={`dw-staging-chip${isActive ? ' dw-staging-chip--active' : ''}`}
                      title={prop.rationale || prop.label}
                      onMouseEnter={() => {
                        void props.sessionClient?.previewVariation(prop.id).catch(() => {});
                      }}
                      onClick={() => {
                        void props.sessionClient
                          ?.previewVariation(isActive ? null : prop.id)
                          .catch(() => {});
                      }}
                    >
                      {idx + 1}. {prop.label}
                    </button>
                    <button
                      type="button"
                      className="dw-staging-dismiss"
                      title={`Dismiss "${prop.label}" (logged to taste feed)`}
                      aria-label={`Dismiss ${prop.label}`}
                      onClick={() => {
                        props.onRecordRecentEdit?.({ kind: 'dismiss', target: prop.label });
                        const remaining = staging.proposals.filter((p) => p.id !== prop.id);
                        const nextPreview =
                          staging.previewingId === prop.id ? null : staging.previewingId;
                        if (remaining.length === 0) {
                          void props.sessionClient?.discardVariations().catch(() => {});
                        } else if (staging.previewingId === prop.id) {
                          void props.sessionClient?.previewVariation(null).catch(() => {});
                        }
                        send({
                          type: 'session/stagingUpdated',
                          staging: { proposals: remaining, previewingId: nextPreview },
                        });
                      }}
                    >
                      ×
                    </button>
                  </span>
                );
              })}
            </div>
            {staging.previewingId ? (
              <button
                type="button"
                className="dw-staging-apply"
                onClick={() => {
                  const id = staging.previewingId;
                  const keptProp = staging.proposals.find((p) => p.id === id);
                  if (keptProp) {
                    props.onRecordRecentEdit?.({ kind: 'keep', target: keptProp.label });
                  }
                  if (id) void props.sessionClient?.applyVariation(id).catch(() => {});
                }}
              >
                Keep
              </button>
            ) : null}
            <button
              type="button"
              className="dw-staging-dismiss"
              title="Dismiss proposed variations"
              aria-label="Dismiss proposed variations"
              onClick={() => {
                void props.sessionClient?.discardVariations().catch(() => {});
              }}
            >
              ×
            </button>
          </div>
        ) : null}
      </div>
    ) : null;

  const scrubTimeline = barCaps.timeline
    ? {
        ...barCaps.timeline,
        currentTimeSeconds: timelineTimeSeconds ?? barCaps.timeline.currentTimeSeconds,
      }
    : null;

  return (
    <StageChrome
      renderOnly="toolbar"
      trayContent={dockedTrayContent}
      playing={playing}
      dockLenses={barCaps.lenses}
      activeDockLens={activeDockLens}
      onSelectDockLens={(lens) => send({ type: 'ui/dockLensChanged', lens })}
      timelineCapability={isMultiSelect ? null : (barCaps.resolved.timeline ?? null)}
      selectedNodeId={isMultiSelect ? null : selectedEntityId}
      autoKey={autoKey}
      onToggleAutoKey={() => send({ type: 'ui/autoKeyToggled' })}
      selectedTimelineItem={selectedTimelineItem}
      onSelectTimelineItem={(item) => send({ type: 'ui/timelineItemSelected', item })}
      onSelectTimeline={(timelineId) => send({ type: 'ui/timelineSelected', timelineId })}
      onTimelineEdit={(command) => {
        if (props.onPcLayerMutate) {
          const translated = translateTimelineEditToPcOp(command, scrubTimeline);
          if (translated) {
            props.onPcLayerMutate(translated.ops, translated.label);
            return;
          }
        }
        send({ type: 'ui/timelineEditRequested', command });
      }}
      timeline={scrubTimeline}
      timelinePlaying={timelinePlaying}
      onToggleTimelinePlay={
        scrubTimeline ? () => send({ type: 'ui/timelinePlayToggled' }) : undefined
      }
      onSeekTimeline={
        scrubTimeline
          ? (timeSeconds) => send({ type: 'ui/timelineSeeked', timeSeconds })
          : undefined
      }
      onSelectTimelineMarker={
        scrubTimeline
          ? (markerId, timeSeconds) =>
              send({ type: 'ui/timelineSeeked', timeSeconds, cueId: markerId })
          : undefined
      }
      placingComment={placingComment}
      doodleActive={doodleMode !== 'off'}
      doodleMode={doodleMode}
      onDoodleModeChange={(mode) => send({ type: 'ui/doodleModeChanged', mode })}
      doodleColor={doodleColor}
      doodleTokenSwatches={doodleTokenSwatches}
      hasDoodleStrokes={docDoodleStrokes.length > 0}
      doodleStrokeCount={docDoodleStrokes.length}
      onDoodleColorChange={(color) => send({ type: 'ui/doodleColorChanged', color })}
      onUndoDoodle={() => send({ type: 'ui/doodleUndoRequested' })}
      onClearDoodles={() => send({ type: 'ui/doodleClearRequested' })}
      sketchingPath={doodleMode === 'arrow'}
      hasGesturePath={docDoodleStrokes.some((st) => st.kind === 'arrow')}
      filmstripFrames={filmstripFrames}
      filmstripLoading={filmstripLoading}
      zoom={1}
      zoomControlsSlot={<StageZoomControls />}
      fps={fps}
      dotCount={dotCount}
      loadingText=""
      loadingDetail=""
      loadingProgress={null}
      history={
        sessionHistory.length > 0
          ? sessionHistory
          : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by }))
      }
      historyCursor={sessionHistory.length > 0 ? sessionHistoryCursor : activeBranch.cursor}
      canUndoOverride={sessionCanUndo || authoringCanUndo || activeBranch.cursor > 0}
      canRedoOverride={
        sessionCanRedo || authoringCanRedo || activeBranch.cursor < activeBranch.history.length
      }
      onTogglePlay={hasPlaybackClock ? () => send({ type: 'ui/playToggled' }) : undefined}
      onResetSim={hasSimulationReset ? () => send({ type: 'ui/simReset' }) : undefined}
      canvasTools={activeCanvasTools}
      activeCanvasToolId={resolvedCanvasToolId}
      onSelectCanvasTool={setSelectedCanvasToolId}
      onToggleCommentMode={() => send({ type: 'ui/commentModeToggled' })}
      onScrubFilmstripTime={props.onScrubFilmstripTime}
      onClearFilmstrip={() => send({ type: 'ui/filmstripCleared' })}
      onOpenDoodle={() =>
        send({ type: 'ui/doodleModeChanged', mode: doodleMode === 'off' ? 'stroke' : 'off' })
      }
      onZoomIn={() => send({ type: 'ui/canvasZoomStepped', direction: 'in' })}
      onZoomOut={() => send({ type: 'ui/canvasZoomStepped', direction: 'out' })}
      onZoomReset={() => send({ type: 'ui/canvasZoomReset' })}
      onUndo={() => send({ type: 'ui/historyUndone' })}
      onRedo={() => send({ type: 'ui/historyRedone' })}
      onScrubHistory={(cursor) => send({ type: 'ui/historyScrubbed', cursor })}
      directPromptTargetLabel={directPromptTargetLabel}
      directPromptBusy={designerTurn !== null}
      directPromptFocusNonce={props.directPromptFocusNonce}
      onSubmitDirectPrompt={
        project
          ? (text) => {
              send({ type: 'ui/rightTabSelected', tab: 'chat' });
              send({
                type: 'ui/messageSubmitted',
                projectId: project.id,
                text,
                isRule: false,
                entityId: selectedEntityId ?? null,
                pinId: null,
                attachments,
              });
            }
          : undefined
      }
    />
  );
}
