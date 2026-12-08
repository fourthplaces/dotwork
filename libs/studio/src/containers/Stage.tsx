import { useMemo, useRef, useState } from 'react';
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
  type SelectionTransformPlan,
  type StageHost,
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
  ToolsLayer,
  type PipelineLayerCardItem,
  type PipelineStudyOption,
  type PreviewCanvasOption,
  type StageFrameHeader,
} from '@dotwork/ui';
import { extractColorTokenSwatches } from '../session/pcExpr.ts';
import {
  bareComponentName,
  findMountedArtifactEntry,
  resolvePcNodeByRuntimeId,
  splitPcLayerTree,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, peerAccentColor } from '../session/peerSelection.ts';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../session/roomAnchors.ts';
import { filterDoodleStrokesForDoc, type PcMutationOp } from '../session/types.ts';
import { useDotwork, useSend, useStageTelemetry } from '../app/hooks.ts';
import {
  buildComponentScopeFromParts,
  selectActiveBranch,
  selectActiveComponentScope,
  selectActiveProject,
  selectEntityRows,
  selectHighlightedBox,
  selectInspectorSections,
  selectPeerSelectionBoxes,
  selectSelectedBox,
  selectVisiblePins,
} from '../app/selectors.ts';
import type { LayeredManifest } from '../domains/pipeline/state.ts';

function formatProviderBadge(raw?: string | null): string {
  const s = String(raw || '').toLowerCase();
  if (!s) return '';
  if (s.includes('fal')) return 'Qwen · fal';
  if (s.includes('replicate')) return 'Qwen · Replicate';
  if (s.includes('coreml')) return 'CoreML · Vision';
  if (s.includes('primitives')) return '3D Primitives';
  return 'Local Vision';
}

export function Stage(props: {
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  engineRegistry?: RenderEngineRegistry;
  stageHost?: StageHost | null;
  activeDragSource?: DropSource | null;
  onDragActiveChange?: (dragging: boolean) => void;
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  resolveBlobUrl?: (sha256: string) => string;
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
  const followingPeer = useDotwork((s) => Boolean(s.session.followingPeerId));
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
  const peerCursors = useMemo(
    () =>
      collaborators
        .filter((peer) => Array.isArray(peer.focus?.cursor) && peer.focus.cursor.length >= 2)
        .map((peer) => ({
          id: peer.id,
          name: peer.name,
          kind: peer.kind,
          point: {
            x: peer.focus!.cursor![0],
            y: peer.focus!.cursor![1],
          },
          accentColor: peerAccentColor(peer.id),
          cursorChat: peer.cursorChat ?? null,
        })),
    [collaborators],
  );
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
        accentColor: peerAccentColor(peer.id),
      }));
  }, [collaborators, localActivePcPath]);
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const playing = useDotwork((s) => s.stage.playing);
  const playtest = useDotwork((s) => s.stage.playtest);
  const canvases = useDotwork((s) => s.stage.canvases);
  const activeCanvasId = useDotwork((s) => s.stage.activeCanvasId);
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
  const transform = useDotwork((s) => s.canvas.transform);
  const placingComment = useDotwork((s) => s.canvas.placingComment);
  const selected = useDotwork(selectSelectedBox);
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
  const [workshopAddingVariant, setWorkshopAddingVariant] = useState(false);
  const [workshopVariantDraft, setWorkshopVariantDraft] = useState('');
  const [inlineTextEdit, setInlineTextEdit] = useState<{ id: string; text: string; box: Box } | null>(
    null,
  );
  const [canvasMenu, setCanvasMenu] = useState<{
    x: number;
    y: number;
    ref: NodeRef | null;
  } | null>(null);
  const [selectedCanvasToolId, setSelectedCanvasToolId] = useState<string>('select');
  const [canvasToolState, setCanvasToolState] = useState(IDLE_CANVAS_TOOL_STATE);
  const dispatchCanvasTool = (event: CanvasToolEvent) =>
    setCanvasToolState((prev) => transitionCanvasToolState(prev, event));

  const activeScopeTargetId =
    (scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]!.targetId : null) ??
    project?.targetId ??
    null;
  const activeCanvasTools = activeScopeTargetId
    ? props.engineRegistry?.get(activeScopeTargetId)?.canvasTools
    : undefined;
  const resolvedCanvasToolId = activeCanvasTools?.some((t) => t.id === selectedCanvasToolId)
    ? selectedCanvasToolId
    : activeCanvasTools?.[0]?.id;

  const isSurfaceEngine = isDomSurfaceProject(project);
  const activePlugin = activeScopeTargetId
    ? props.engineRegistry?.get(activeScopeTargetId) ?? null
    : null;
  const rootPlugin = project?.targetId
    ? props.engineRegistry?.get(project.targetId) ?? null
    : null;
  const activeCaps = activePlugin?.capabilities ?? null;
  const activeManipulator = activePlugin?.selectionManipulator ?? rootPlugin?.selectionManipulator ?? null;
  const hasPlaybackClock = Boolean(activeCaps && activeCaps.clockModel !== 'static');
  const hasSimulationReset = Boolean(playtest && activeCaps?.clockModel === 'simulation');

  const manipulatorCtx: SelectionManipulatorContext | null = selected
    ? {
        entityId: selected.entity.id,
        entityLabel: selected.entity.name,
        box: selected.box,
        stageSize,
        zoom: transform.z || 1,
        inspectorSections,
        pcInterface,
        pcTree,
      }
    : null;

  const selectionCaps =
    activeManipulator && manipulatorCtx
      ? activeManipulator.describeSelection(manipulatorCtx)
      : { canMove: false, canResizeBox: false, canScale: false };

  const commitTransformPlan = (plan: SelectionTransformPlan | null) => {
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

  const stageRects = useDotwork((s) => s.stage.rects);
  const stageRuntimeLayers = useDotwork((s) => s.stage.runtimeLayers);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const selectedTargetLabel = useMemo(() => {
    if (!selectedEntityId) return null;
    if (selected?.entity.name) return selected.entity.name;
    const vLayer = stageRuntimeLayers.find((l) => l.id === selectedEntityId);
    if (vLayer) return vLayer.name;
    const row = entityRows.find((r) => r.id === selectedEntityId);
    if (row?.name) return row.name;
    if (
      pcInspectedNode &&
      (pcInspectedNode.sourceId === selectedEntityId || pcInspectedNode.virtId === selectedEntityId)
    ) {
      return pcInspectedNode.name || pcInspectedNode.tag || selectedEntityId;
    }
    return selectedEntityId;
  }, [selectedEntityId, selected?.entity.name, stageRuntimeLayers, entityRows, pcInspectedNode]);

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
  const storeSelectedRef = useDotwork((s) => s.selection.selectedRef);
  const selectedRef: NodeRef | null = useMemo(() => {
    if (storeSelectedRef && storeSelectedRef.mountPath.length > 0) {
      return storeSelectedRef;
    }
    const id = selected?.entity.id ?? selectedEntityId;
    if (!id) return null;
    if (
      storeSelectedRef &&
      (storeSelectedRef.virtId === id || storeSelectedRef.runtimeId === id)
    ) {
      return storeSelectedRef;
    }
    return {
      targetId: project?.targetId ?? activeCaps?.targetId ?? 'unknown',
      surfaceId: 'main',
      mountPath: [],
      runtimeId: id,
      virtId: id,
      sourceId: id,
    };
  }, [
    storeSelectedRef,
    selected?.entity.id,
    selectedEntityId,
    project?.targetId,
    activeCaps?.targetId,
  ]);

  const frameHeaders: StageFrameHeader[] = useMemo(() => {
    if (!rootPlugin?.selectionManipulator?.buildFrameHeaders) return [];
    return rootPlugin.selectionManipulator.buildFrameHeaders({
      rects: stageRects,
      pcInterface,
      pcTree,
      selectedEntityId,
    });
  }, [rootPlugin, stageRects, pcInterface, pcTree, selectedEntityId]);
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

  const effectiveTransform = previewMode ? { x: 0, y: 0, z: 1 } : transform;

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
    },
  ): boolean => {
    if (!pcTree) return false;
    const activePcEntry = (localActivePcPath ?? pcTree.entry ?? pcInterface?.entry ?? '')
      .replace(/^\/+/, '')
      .replace(/^pc\//, '');
    const compIface = pcInterface?.components?.find((c) => c.name === compName) ?? null;
    const rawFile = compIface?.file ?? options?.componentFile ?? '';
    const targetFile = rawFile.replace(/^\/+/, '').replace(/^pc\//, '');
    setWorkshopAddingVariant(false);
    if (targetFile && activePcEntry && targetFile !== activePcEntry && props.onSelectPcPage) {
      props.onSelectPcPage(rawFile, compName);
      return true;
    }
    const built = buildComponentScopeFromParts(
      { pcTree, pcInterface, entityRows, project },
      compName,
      {
        componentSourceId: options?.componentSourceId ?? null,
        returnEntityId: options?.returnEntityId ?? null,
      },
    );
    if (!built) return false;
    send({ type: 'ui/componentScopeEntered', root: built.root, scope: built.scope });
    const compBox = built.scope.componentVirtId ? stageRects[built.scope.componentVirtId] : null;
    if (compBox) {
      send({ type: 'ui/canvasCenterBox', box: compBox, fitZoom: false });
    }
    return true;
  };

  const enterComponentWorkshopForNode = (lookupId: string): boolean => {
    if (!pcTree) return false;
    const node = resolvePcNodeByRuntimeId(pcTree, lookupId, activeSceneIndex);
    if (!node || node.isFallbackPreview) return false;
    if (node.kind === 'instance' && node.componentRef) {
      return enterComponentWorkshopByName(node.componentRef, {
        componentSourceId: node.componentSourceId ?? null,
        componentFile: node.sourceFile ?? null,
        returnEntityId: lookupId,
      });
    }
    if (node.kind === 'component' && !node.isDocumentRoot) {
      return enterComponentWorkshopByName(node.label, {
        componentSourceId: node.sourceId ?? null,
        componentFile: node.sourceFile ?? null,
        returnEntityId: lookupId,
      });
    }
    return false;
  };

  return (
    <StageShell
      transform={effectiveTransform}
      leftPanelOpen={previewMode ? false : leftPanelOpen}
      rightPanelOpen={previewMode ? false : rightPanelOpen}
      previewMode={previewMode}
      previewViewport={previewViewport}
      smoothCamera={followingPeer && !previewMode}
      onWheel={previewMode ? undefined : (payload) => send({ type: 'ui/canvasPanned', ...payload })}
      onDoubleTapZoomFit={previewMode ? undefined : () => send({ type: 'ui/canvasAutoFitRequested' })}
      onBackgroundClick={
        previewMode ? undefined : () => send({ type: 'ui/entitySelected', entityId: null })
      }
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
      boardLayer={
        canvases.length > 0 ? (
          <CanvasBoardLayer
            canvases={canvases}
            activeCanvasId={activeCanvasId ?? ''}
            zoom={effectiveTransform.z}
            onSelectCanvas={
              previewMode ? () => {} : (canvasId) => send({ type: 'ui/canvasSelected', canvasId })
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
                    const screenX =
                      (target.x + normPoint.x * target.width) * transform.z + transform.x;
                    const screenY =
                      (target.y + normPoint.y * target.height) * transform.z + transform.y;
                    send({ type: 'ui/canvasClicked', point: { x: screenX, y: screenY }, altKey });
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
        ) : undefined
      }
      toolsLayer={
        previewMode ||
        (canvases.length > 0 &&
          !canvasMenu &&
          !placingComment &&
          !draftPin &&
          pinItems.length === 0 &&
          peerSelections.length === 0 &&
          peerCursors.length === 0 &&
          doodleMode === 'off' &&
          doodleStrokes.length === 0 &&
          liveDoodleStrokes.length === 0 &&
          !selected &&
          !highlighted) ? null : (
          <ToolsLayer
            stageSize={stageSize}
            transform={transform}
            placingComment={placingComment}
            interaction={canvases.length === 0 ? props.stageHost?.interaction ?? null : null}
            selectedRef={selectedRef}
            frameHeaders={frameHeaders}
            activeDragSource={props.activeDragSource ?? null}
            selected={
              selected
                ? {
                    id: selected.entity.id,
                    label: selected.entity.name,
                    box: selected.box,
                  }
                : null
            }
            highlighted={
              highlighted
                ? {
                    id: highlighted.entity.id,
                    label: highlighted.entity.name,
                    box: highlighted.box,
                  }
                : null
            }
            peerSelections={peerSelections}
            peerCursors={peerCursors}
            peerSpotlights={peerSpotlights}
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
            onCanvasClick={(point, altKey) => send({ type: 'ui/canvasClicked', point, altKey })}
            toolMode={inlineTextEdit ? 'textEditing' : canvasToolState.mode}
            onToolEvent={dispatchCanvasTool}
            activeCanvasToolId={resolvedCanvasToolId}
            activeCanvasToolCursor={
              activeCanvasTools?.find((t) => t.id === resolvedCanvasToolId)?.cursor
            }
            activeScopeBox={(() => {
              const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
              if (activeScope?.instanceVirtId) {
                return stageRects[activeScope.instanceVirtId] ?? null;
              }
              return null;
            })()}
            onCanvasToolGesture={
              props.onPcLayerMutate && activeScopeTargetId
                ? (gesture) => {
                    const plugin = props.engineRegistry?.get(activeScopeTargetId);
                    if (!plugin?.buildToolGestureOps) return;
                    const activeScope =
                      scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
                    if (activeScope?.readOnly) return;

                    let parentId: string | null = null;
                    if (activeScope?.artifactKey) {
                      const art = mountedArtifacts[activeScope.artifactKey];
                      const sceneNode = art?.nodes?.[activeSceneIndex] ?? art?.nodes?.[0] ?? null;
                      parentId = sceneNode?.sourceId ?? null;
                    } else {
                      const selNode = selected?.entity.id
                        ? resolvePcNodeByRuntimeId(pcTree, selected.entity.id, activeSceneIndex)
                        : null;
                      parentId =
                        (selNode && (selNode.kind === 'element' || selNode.kind === 'scene')
                          ? selNode.sourceId
                          : null) ??
                        pcTree?.nodes?.[0]?.children?.[0]?.sourceId ??
                        pcTree?.nodes?.[0]?.sourceId ??
                        null;
                    }
                    if (!parentId) return;
                    const plan = plugin.buildToolGestureOps(gesture, {
                      targetId: activeScopeTargetId,
                      parentId,
                      sceneIndex: activeSceneIndex,
                      scopeLabel: activeScope?.label ?? project?.title,
                    });
                    if (!plan || plan.ops.length === 0) return;
                    props.onPcLayerMutate?.(
                      plan.ops as unknown as PcMutationOp[],
                      plan.label,
                    );
                    setSelectedCanvasToolId('select');
                  }
                : undefined
            }
            onSelectRef={(ref) => {
              send({ type: 'ui/nodeRefSelected', ref });
            }}
            onSelectFrame={(frameId) =>
              send({ type: 'ui/entitySelected', entityId: frameId })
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
                    if (phase === 'start') {
                      transformStartBoxRef.current = { ...manipulatorCtx.box };
                    }
                    const startBox = transformStartBoxRef.current ?? manipulatorCtx.box;
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'move', dxScreen, dyScreen, phase, startBox, coalesceKey },
                        manipulatorCtx,
                      ),
                    );
                    if (phase === 'end') transformStartBoxRef.current = null;
                  }
                : undefined
            }
            onResizeSelectedBox={
              activeManipulator && manipulatorCtx && selectionCaps.canResizeBox
                ? (nextBox, phase) => {
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'resizeBox', nextBox, phase },
                        manipulatorCtx,
                      ),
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
                ? resolvePcNodeByRuntimeId(pcTree, mountLookupId, activeSceneIndex)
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

              // Framer-style double-click on a same-target Component Instance -> enter Component Workshop!
              if (!activeCompScope) {
                if (
                  ref.componentRef?.name &&
                  enterComponentWorkshopByName(ref.componentRef.name, {
                    componentFile: ref.componentRef.file ?? null,
                    returnEntityId: mountLookupId,
                  })
                ) {
                  return;
                }
                if (
                  enterComponentWorkshopForNode(mountLookupId) ||
                  (ref.sourceId &&
                    ref.sourceId !== mountLookupId &&
                    enterComponentWorkshopForNode(ref.sourceId))
                ) {
                  return;
                }
                // If double-clicked an internal child of a component instance artboard (e.g. `frame:1/1` on HTML),
                // drill into that component's Workshop unless the hit is directly editable caller-slotted text.
                const isDirectEditableText = Boolean(
                  node &&
                    !node.isFallbackPreview &&
                    (node.kind === 'text' ||
                      (node.children?.length === 1 && node.children[0]?.kind === 'text')) &&
                    node.sourceId,
                );
                const frameRootId = mountLookupId.match(/^(frame:\d+)\//)?.[1] ?? null;
                if (!isDirectEditableText && frameRootId && enterComponentWorkshopForNode(frameRootId)) {
                  return;
                }
              }

              if (!props.onPcLayerMutate || !pcTree) return;
              if (!node || node.isFallbackPreview) return;
              // Double-click a text node (or leaf element containing a single text node) -> inline canvas text editor
              const textChild =
                node.kind === 'text'
                  ? node
                  : node.children?.length === 1 && node.children[0]?.kind === 'text'
                    ? node.children[0]
                    : null;
              if (textChild && !textChild.isFallbackPreview && textChild.sourceId) {
                const box =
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
              const menuW = 216;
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
                const instanceCompDef =
                  canvasMenu.ref?.componentRef ??
                  (menuNode?.kind === 'instance' && menuNode.componentRef
                    ? pcInterface?.components?.find((c) => c.name === menuNode.componentRef) ?? {
                        name: menuNode.componentRef,
                        file: menuNode.sourceFile ?? activePcEntry ?? null,
                      }
                    : null);
                const canGoToComponent = Boolean(
                  instanceCompDef &&
                    (instanceCompDef.name || menuNode?.componentSourceId),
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
                              componentSourceId: menuNode?.componentSourceId ?? null,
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
                    if (phase === 'start') {
                      transformStartBoxRef.current = { ...manipulatorCtx.box };
                    }
                    const startBox = transformStartBoxRef.current ?? manipulatorCtx.box;
                    commitTransformPlan(
                      activeManipulator.planTransform(
                        { kind: 'scale', scaleRatio, phase, startBox, coalesceKey },
                        manipulatorCtx,
                      ),
                    );
                    if (phase === 'end') transformStartBoxRef.current = null;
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
                      rects: stageRects,
                      pcInterface,
                    })
                  : {
                      surface: 'stage' as const,
                      entityId: draftPin.entityId,
                      localUv: [draftPin.x, draftPin.y] as [number, number],
                    };
              send({
                type: 'ui/pinSubmitted',
                projectId: project.id,
                text,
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
          {workshopComponent ? (() => {
            const isIsolated = workshopComponent.viewMode === 'isolated';
            const activeVars = workshopComponent.activeVariants;
            const supportsViewToggle = Boolean(
              activeCaps?.workshop?.dimInContext || activeCaps?.workshop?.isolate,
            );
            const rootLabel =
              scopeStack.length > 1 ? scopeStack[0]?.label : null;

            const commitWorkshopNewVariant = () => {
              if (!props.onPcLayerMutate) return;
              const cleaned = workshopVariantDraft
                .trim()
                .replace(/[^A-Za-z0-9_]+/g, ' ')
                .trim();
              if (!cleaned) {
                setWorkshopAddingVariant(false);
                setWorkshopVariantDraft('');
                return;
              }
              const parts = cleaned.split(/\s+/);
              const camel = parts
                .map((w, i) =>
                  i === 0 ? w[0]!.toLowerCase() + w.slice(1) : w[0]!.toUpperCase() + w.slice(1),
                )
                .join('');
              const ident = /^[A-Za-z_]/.test(camel) ? camel : `v${camel}`;
              props.onPcLayerMutate(
                { op: 'addVariant', component: workshopComponent.name, name: ident },
                `Add variant ${ident}`,
              );
              send({ type: 'ui/componentVariantToggled', name: ident });
              setWorkshopAddingVariant(false);
              setWorkshopVariantDraft('');
            };

            const exitWorkshop = () => {
              setWorkshopAddingVariant(false);
              setWorkshopVariantDraft('');
              send({ type: 'ui/scopePopped' });
            };

            return (
              <>
                <div
                  aria-hidden="true"
                  data-testid="component-workshop-frame"
                  style={{
                    position: 'absolute',
                    inset: 0,
                    pointerEvents: 'none',
                    boxShadow: 'inset 0 0 0 2px rgba(167, 139, 250, 0.34)',
                    zIndex: 18,
                  }}
                />
                <div
                  data-testid="component-workshop-bar"
                  onPointerDown={(e) => e.stopPropagation()}
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={(e) => e.stopPropagation()}
                  style={{
                    position: 'absolute',
                    top: 64,
                    left: '50%',
                    transform: 'translateX(-50%)',
                    zIndex: 42,
                    pointerEvents: 'auto',
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 8,
                    padding: '5px 8px',
                    borderRadius: 12,
                    background: 'rgba(19, 17, 29, 0.90)',
                    backdropFilter: 'blur(14px)',
                    WebkitBackdropFilter: 'blur(14px)',
                    border: '1px solid rgba(167, 139, 250, 0.38)',
                    boxShadow: '0 8px 28px rgba(0, 0, 0, 0.42)',
                    color: '#f3f1ff',
                    fontSize: 12,
                    maxWidth: 'calc(100% - 24px)',
                  }}
                >
                  <button
                    type="button"
                    data-testid="workshop-back-btn"
                    title="Return to Scene (Esc)"
                    onClick={exitWorkshop}
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      padding: '4px 8px',
                      borderRadius: 7,
                      border: 'none',
                      background: 'rgba(255, 255, 255, 0.06)',
                      color: '#d4d0ea',
                      fontSize: 11.5,
                      fontWeight: 500,
                      cursor: 'pointer',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    <span>←</span>
                    <span>{rootLabel ?? project?.title ?? 'Scene'}</span>
                  </button>

                  <span style={{ color: 'rgba(167, 139, 250, 0.6)', fontSize: 11 }}>›</span>

                  <span
                    data-testid="workshop-component-title"
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      fontWeight: 600,
                      color: '#ddd6fe',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    <span style={{ color: '#a78bfa' }}>❖</span>
                    <span>{workshopComponent.name}</span>
                    {workshopComponent.usageCount > 0 ? (
                      <span
                        style={{
                          fontSize: 10.5,
                          fontWeight: 500,
                          color: '#a59ec9',
                          padding: '1px 5px',
                          borderRadius: 99,
                          background: 'rgba(167, 139, 250, 0.14)',
                        }}
                      >
                        {workshopComponent.usageCount}×
                      </span>
                    ) : null}
                  </span>

                  <div
                    style={{
                      width: 1,
                      height: 16,
                      background: 'rgba(255, 255, 255, 0.12)',
                      flexShrink: 0,
                    }}
                  />

                  <div
                    role="tablist"
                    aria-label={`${workshopComponent.name} variants`}
                    data-testid="workshop-variant-strip"
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 3,
                    }}
                  >
                    <button
                      type="button"
                      role="tab"
                      aria-selected={activeVars.length === 0}
                      data-testid="workshop-variant-base"
                      onClick={() => send({ type: 'ui/componentVariantsReset' })}
                      style={{
                        padding: '4px 9px',
                        borderRadius: 7,
                        border: 'none',
                        cursor: 'pointer',
                        fontSize: 11.5,
                        fontWeight: activeVars.length === 0 ? 600 : 500,
                        background:
                          activeVars.length === 0
                            ? 'rgba(167, 139, 250, 0.28)'
                            : 'transparent',
                        color: activeVars.length === 0 ? '#ffffff' : '#b8b3d1',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      Base
                    </button>

                    {workshopComponent.exclusiveGroups.map((grp) => (
                      <div
                        key={grp.group}
                        role="radiogroup"
                        aria-label={`${grp.group} variants`}
                        data-testid={`workshop-variant-group-${grp.group}`}
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          padding: 2,
                          borderRadius: 8,
                          background: 'rgba(255, 255, 255, 0.05)',
                          gap: 2,
                        }}
                      >
                        {grp.states.map((st) => {
                          const active = activeVars.includes(st);
                          return (
                            <button
                              key={st}
                              type="button"
                              role="radio"
                              aria-checked={active}
                              data-testid={`workshop-variant-${st}`}
                              disabled={Boolean(grp.derived)}
                              title={
                                grp.derived
                                  ? `${st} (computed automatically from props)`
                                  : `Switch ${grp.group} to ${st}`
                              }
                              onClick={() =>
                                send({
                                  type: 'ui/componentVariantToggled',
                                  name: st,
                                  exclusiveGroupStates: grp.states,
                                })
                              }
                              style={{
                                padding: '3px 8px',
                                borderRadius: 6,
                                border: 'none',
                                cursor: grp.derived ? 'default' : 'pointer',
                                fontSize: 11.5,
                                fontWeight: active ? 600 : 500,
                                opacity: grp.derived ? 0.55 : 1,
                                background: active ? 'rgba(167, 139, 250, 0.28)' : 'transparent',
                                color: active ? '#ffffff' : '#b8b3d1',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {st}
                            </button>
                          );
                        })}
                      </div>
                    ))}

                    {workshopComponent.flags.map((v) => {
                      const active = activeVars.includes(v.name);
                      return (
                        <button
                          key={v.name}
                          type="button"
                          role="tab"
                          aria-selected={active}
                          data-testid={`workshop-variant-${v.name}`}
                          disabled={Boolean(v.derived)}
                          title={
                            v.derived
                              ? `${v.name} (computed automatically from props)`
                              : `Click to preview ${workshopComponent.name} · ${v.name} (⌘-click to combine)`
                          }
                          onClick={(e) =>
                            send({
                              type: 'ui/componentVariantToggled',
                              name: v.name,
                              stack: e.metaKey || e.ctrlKey || e.shiftKey,
                            })
                          }
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            gap: 4,
                            padding: '4px 9px',
                            borderRadius: 7,
                            border: 'none',
                            cursor: v.derived ? 'default' : 'pointer',
                            fontSize: 11.5,
                            fontWeight: active ? 600 : 500,
                            opacity: v.derived ? 0.55 : 1,
                            background: active ? 'rgba(167, 139, 250, 0.28)' : 'transparent',
                            color: active ? '#ffffff' : '#b8b3d1',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          <span>{v.name}</span>
                          {v.derived ? (
                            <span
                              style={{
                                fontSize: 9.5,
                                padding: '0px 4px',
                                borderRadius: 4,
                                background: 'rgba(255, 255, 255, 0.1)',
                                color: '#b8b3d1',
                              }}
                            >
                              auto
                            </span>
                          ) : null}
                        </button>
                      );
                    })}

                    {props.onPcLayerMutate && !workshopComponent.readOnly ? (
                      workshopAddingVariant ? (
                        <form
                          onSubmit={(e) => {
                            e.preventDefault();
                            commitWorkshopNewVariant();
                          }}
                          style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
                        >
                          <input
                            type="text"
                            autoFocus
                            placeholder="stormy…"
                            value={workshopVariantDraft}
                            data-testid="workshop-add-variant-input"
                            onChange={(e) => setWorkshopVariantDraft(e.target.value)}
                            onKeyDown={(e) => {
                              e.stopPropagation();
                              if (e.key === 'Escape') {
                                setWorkshopAddingVariant(false);
                                setWorkshopVariantDraft('');
                              }
                            }}
                            style={{
                              width: 88,
                              padding: '3px 7px',
                              borderRadius: 6,
                              border: '1px solid rgba(167, 139, 250, 0.55)',
                              background: 'rgba(11, 10, 18, 0.9)',
                              color: '#ffffff',
                              fontSize: 11.5,
                              outline: 'none',
                            }}
                          />
                          <button
                            type="submit"
                            data-testid="workshop-add-variant-confirm"
                            style={{
                              padding: '3px 7px',
                              borderRadius: 6,
                              border: 'none',
                              background: '#8b5cf6',
                              color: '#ffffff',
                              fontSize: 11,
                              fontWeight: 600,
                              cursor: 'pointer',
                            }}
                          >
                            Add
                          </button>
                        </form>
                      ) : (
                        <button
                          type="button"
                          data-testid="workshop-add-variant-btn"
                          title={`Add a new variant to ${workshopComponent.name}`}
                          onClick={() => setWorkshopAddingVariant(true)}
                          style={{
                            padding: '4px 8px',
                            borderRadius: 7,
                            border: '1px dashed rgba(167, 139, 250, 0.45)',
                            background: 'transparent',
                            color: '#c4b5fd',
                            fontSize: 11.5,
                            fontWeight: 500,
                            cursor: 'pointer',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          + Variant
                        </button>
                      )
                    ) : null}
                  </div>

                  {supportsViewToggle ? (
                    <>
                      <div
                        style={{
                          width: 1,
                          height: 16,
                          background: 'rgba(255, 255, 255, 0.12)',
                          flexShrink: 0,
                        }}
                      />
                      <div
                        role="radiogroup"
                        aria-label="Workshop view mode"
                        data-testid="workshop-mode-toggle"
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          padding: 2,
                          borderRadius: 8,
                          background: 'rgba(255, 255, 255, 0.06)',
                          gap: 2,
                        }}
                      >
                        <button
                          type="button"
                          role="radio"
                          aria-checked={!isIsolated}
                          data-testid="workshop-mode-context"
                          onClick={() => {
                            if (isIsolated) {
                              send({
                                type: 'ui/componentScopeViewModeChanged',
                                viewMode: 'context',
                              });
                            }
                          }}
                          style={{
                            padding: '3px 8px',
                            borderRadius: 6,
                            border: 'none',
                            cursor: 'pointer',
                            fontSize: 11,
                            fontWeight: !isIsolated ? 600 : 500,
                            background: !isIsolated ? 'rgba(255, 255, 255, 0.14)' : 'transparent',
                            color: !isIsolated ? '#ffffff' : '#a8a3bf',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          In Context
                        </button>
                        <button
                          type="button"
                          role="radio"
                          aria-checked={isIsolated}
                          data-testid="workshop-mode-isolate"
                          onClick={() => {
                            if (!isIsolated) {
                              send({
                                type: 'ui/componentScopeViewModeChanged',
                                viewMode: 'isolated',
                              });
                            }
                          }}
                          style={{
                            padding: '3px 8px',
                            borderRadius: 6,
                            border: 'none',
                            cursor: 'pointer',
                            fontSize: 11,
                            fontWeight: isIsolated ? 600 : 500,
                            background: isIsolated ? 'rgba(167, 139, 250, 0.32)' : 'transparent',
                            color: isIsolated ? '#ffffff' : '#a8a3bf',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          Isolate
                        </button>
                      </div>
                    </>
                  ) : null}
                </div>
              </>
            );
          })() : null}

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
            doodleActive={doodleMode === 'stroke'}
            doodleColor={doodleColor}
            onDoodleColorChange={(color) => send({ type: 'ui/doodleColorChanged', color })}
            sketchingPath={doodleMode === 'arrow'}
            hasGesturePath={false}
            filmstripFrames={filmstripFrames}
            filmstripLoading={filmstripLoading}
            zoom={transform.z}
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

/**
 * Bottom stage toolbar mounted inside `StudioWorkspace`'s `bottomDock` slot (`centerHud`),
 * so it automatically stays equidistantly centered between the left and right sidebars
 * as they open, close, or resize.
 */
export function StageBottomBar(props: {
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  engineRegistry?: RenderEngineRegistry;
  directPromptFocusNonce?: number;
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const playing = useDotwork((s) => s.stage.playing);
  const { fps, dotCount } = useStageTelemetry();
  const playtest = useDotwork((s) => s.stage.playtest);
  const runtimeLayers = useDotwork((s) => s.stage.runtimeLayers);
  const entities = useDotwork((s) => s.stage.entities);
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
  const pcTree = useDotwork((s) => s.session.pcTree);
  const designerTurn = useDotwork((s) => s.designer.turn);
  const attachments = useDotwork((s) => s.notes.attachments);
  const authoringCanUndo = useDotwork((s) => s.stage.authoringCanUndo);
  const authoringCanRedo = useDotwork((s) => s.stage.authoringCanRedo);
  const sessionHistory = useDotwork((s) => s.stage.sessionHistory);
  const sessionHistoryCursor = useDotwork((s) => s.stage.sessionHistoryCursor);
  const sessionCanUndo = useDotwork((s) => s.stage.sessionCanUndo);
  const sessionCanRedo = useDotwork((s) => s.stage.sessionCanRedo);
  const transform = useDotwork((s) => s.canvas.transform);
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

  const directPromptTargetLabel = useMemo(() => {
    if (!selectedEntityId) return null;
    const vLayer = runtimeLayers.find((l) => l.id === selectedEntityId);
    if (vLayer) return vLayer.name;
    const pcNode = resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex);
    if (pcNode) return pcNode.label;
    const ent = entities.find((e) => e.id === selectedEntityId);
    if (ent) return ent.name;
    return null;
  }, [activeSceneIndex, entities, pcTree, runtimeLayers, selectedEntityId]);

  if (previewMode) return null;

  const activeScopeTargetId =
    (scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]!.targetId : null) ??
    project?.targetId ??
    null;
  const activeCaps = activeScopeTargetId
    ? props.engineRegistry?.get(activeScopeTargetId)?.capabilities ?? null
    : null;
  const hasPlaybackClock = Boolean(activeCaps && activeCaps.clockModel !== 'static');
  const hasSimulationReset = Boolean(playtest && activeCaps?.clockModel === 'simulation');

  return (
    <StageChrome
      renderOnly="toolbar"
      playing={playing}
      placingComment={placingComment}
      doodleActive={doodleMode === 'stroke'}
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
      zoom={transform.z}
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
