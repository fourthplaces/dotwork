import { useMemo, useRef, useState } from 'react';
import type {
  Box,
  DropSource,
  DropTarget,
  NodeRef,
  Point,
  RenderEngineRegistry,
  StageHost,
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
import { gesturePathToSvgD, simplifyGesturePath } from '../session/agentUi.ts';
import {
  bareComponentName,
  findMountedArtifactEntry,
  resolvePcNodeByRuntimeId,
  splitPcLayerTree,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, peerAccentColor, resolveHtmlFrameTargetId } from '../session/peerSelection.ts';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../session/roomAnchors.ts';
import type { PcMutationOp } from '../session/types.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  selectActiveBranch,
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
}) {
  const send = useSend();
  const project = useDotwork(selectActiveProject);
  const activeBranch = useDotwork(selectActiveBranch);
  const entityRows = useDotwork(selectEntityRows);
  const baseBook = useDotwork((s) => s.stage.baseBook);
  const pipelineState = useDotwork((s) => s.pipeline);
  const sketchingPath = useDotwork((s) => s.session.sketchingPath);
  const gesturePath = useDotwork((s) => s.session.gesturePath);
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
        })),
    [collaborators],
  );
  const pcInterface = useDotwork((s) => s.stage.pcInterface);
  const activeSceneIndex = useDotwork((s) => s.stage.sceneIndex);
  const playing = useDotwork((s) => s.stage.playing);
  const fps = useDotwork((s) => s.stage.fps);
  const dotCount = useDotwork((s) => s.stage.dotCount);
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
  const highlighted = useDotwork(selectHighlightedBox);
  const inspectorSections = useDotwork(selectInspectorSections);
  const activePinId = useDotwork((s) => s.selection.pinId);
  const draftPin = useDotwork((s) => s.selection.draftPin);
  const scopeStack = useDotwork((s) => s.selection.scopeStack);
  const mountedArtifacts = useDotwork((s) => s.stage.mountedArtifacts);
  const visiblePins = useDotwork(selectVisiblePins);

  const moveStartRef = useRef<{ x: number; y: number } | null>(null);
  const resizeStartRef = useRef<number | null>(null);
  const frameStartBoxRef = useRef<{ x: number; y: number; width: number; height: number } | null>(
    null,
  );
  const [liveStroke, setLiveStroke] = useState<Array<[number, number]> | null>(null);
  const strokeRef = useRef<Array<[number, number]>>([]);
  const drawingRef = useRef(false);
  const [inlineTextEdit, setInlineTextEdit] = useState<{ id: string; text: string; box: Box } | null>(
    null,
  );
  const [canvasMenu, setCanvasMenu] = useState<{
    x: number;
    y: number;
    ref: NodeRef | null;
  } | null>(null);
  const [selectedCanvasToolId, setSelectedCanvasToolId] = useState<string>('select');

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

  const displayedGesturePath = liveStroke ?? gesturePath;
  const gestureSvgD = gesturePathToSvgD(
    displayedGesturePath,
    Math.max(1, stageSize.width),
    Math.max(1, stageSize.height),
  );

  const findNumericControl = (controlId: string): number | null => {
    for (const sec of inspectorSections) {
      for (const ctrl of sec.controls) {
        if (ctrl.id === controlId && ctrl.kind === 'slider') {
          return ctrl.value;
        }
      }
    }
    return null;
  };

  const selectedEntityX = selected ? findNumericControl('entity.x') : null;
  const selectedEntityY = selected ? findNumericControl('entity.y') : null;
  const selectedEntitySize = selected ? findNumericControl('entity.size') : null;
  const canMoveSelected = Boolean(selected && selectedEntityX !== null && selectedEntityY !== null);
  const canResizeSelected = Boolean(selected && selectedEntitySize !== null);

  const isSurfaceEngine = isDomSurfaceProject(project);
  const activeCaps = project?.targetId
    ? props.engineRegistry?.get(project.targetId)?.capabilities ?? null
    : null;
  const hasPlaybackClock = activeCaps
    ? activeCaps.clockModel !== 'static'
    : !isSurfaceEngine;
  const hasSimulationReset =
    Boolean(playtest) &&
    (activeCaps ? activeCaps.clockModel === 'simulation' : !isSurfaceEngine);
  const supportsTimelineTools = activeCaps ? activeCaps.supportsTimeline : !isSurfaceEngine;
  const selectedHtmlFrameTargetId =
    isSurfaceEngine && selected && props.onPcLayerMutate
      ? resolveHtmlFrameTargetId(selected.entity.id, pcInterface, pcTree)
      : null;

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
  const selectedEntityId = useDotwork((s) => s.selection.entityId);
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
    if (!isSurfaceEngine) return [];
    const entryComps = (pcInterface?.components ?? []).filter(
      (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
    );
    const headers: StageFrameHeader[] = [];
    for (const [id, box] of Object.entries(stageRects)) {
      const m = /^frame:(\d+)$/.exec(id);
      if (!m) continue;
      const idx = Number(m[1]);
      const comp = entryComps[idx];
      const treeNode = pcTree?.nodes?.[idx];
      const label = comp?.name ?? treeNode?.label ?? `Frame ${idx + 1}`;
      headers.push({
        id: treeNode?.virtId ?? id,
        label,
        box,
        selected:
          selectedEntityId === id ||
          (Boolean(treeNode?.virtId) && selectedEntityId === treeNode!.virtId),
      });
    }
    return headers;
  }, [isSurfaceEngine, stageRects, pcInterface, pcTree, selectedEntityId]);
  const pinItems = visiblePins.map((n, idx) => {
    if (n.anchor && 'component' in n.anchor) {
      const resolved = resolveHtmlPinWorldPosition({
        anchor: n.anchor,
        rects: stageRects,
        pcInterface,
      });
      return {
        id: n.id,
        index: idx + 1,
        x: n.pin!.x,
        y: n.pin!.y,
        worldX: resolved.worldX,
        worldY: resolved.worldY,
        orphaned: resolved.orphaned,
        claimedBy: n.activeClaim?.holder ?? null,
        active: activePinId === n.id,
        label: n.text,
      };
    }
    return {
      id: n.id,
      index: idx + 1,
      x: n.pin!.x,
      y: n.pin!.y,
      claimedBy: n.activeClaim?.holder ?? null,
      active: activePinId === n.id,
      label: n.text,
    };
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

  return (
    <StageShell
      transform={effectiveTransform}
      leftPanelOpen={previewMode ? false : leftPanelOpen}
      rightPanelOpen={previewMode ? false : rightPanelOpen}
      previewMode={previewMode}
      previewViewport={previewViewport}
      smoothCamera={followingPeer && !previewMode}
      onWheel={previewMode ? undefined : (payload) => send({ type: 'ui/canvasPanned', ...payload })}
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
          />
        ) : undefined
      }
      toolsLayer={
        previewMode ||
        (canvases.length > 0 &&
          !placingComment &&
          !draftPin &&
          pinItems.length === 0 &&
          peerSelections.length === 0 &&
          peerCursors.length === 0 &&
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
            pins={pinItems}
            draftPin={
              draftPin
                ? {
                    x: draftPin.x,
                    y: draftPin.y,
                    ...(isSurfaceEngine && draftPin.worldX != null && draftPin.worldY != null
                      ? { worldX: draftPin.worldX, worldY: draftPin.worldY }
                      : {}),
                    entityName: draftPin.entityName,
                  }
                : null
            }
            onCanvasClick={(point, altKey) => send({ type: 'ui/canvasClicked', point, altKey })}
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
                        ? resolvePcNodeByRuntimeId(pcTree, selected.entity.id)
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
              props.onPcLayerMutate
                ? (frameId, nextBox, label) => {
                    const targetId = resolveHtmlFrameTargetId(
                      frameId,
                      pcInterface,
                      pcTree,
                    );
                    if (!targetId) return;
                    props.onPcLayerMutate?.(
                      {
                        op: 'setFrameBounds',
                        targetId,
                        x: nextBox.x,
                        y: nextBox.y,
                        width: nextBox.width,
                        height: nextBox.height,
                      },
                      `Move frame ${label}`,
                    );
                  }
                : undefined
            }
            onDragActiveChange={props.onDragActiveChange}
            onDropTargetCommit={props.onDropTargetCommit}
            onMoveSelected={
              selectedHtmlFrameTargetId && selected && props.onPcLayerMutate
                ? (dxScreen, dyScreen, phase) => {
                    if (phase === 'start') {
                      frameStartBoxRef.current = { ...selected.box };
                      return;
                    }
                    if (phase !== 'end') return;
                    const base = frameStartBoxRef.current ?? selected.box;
                    frameStartBoxRef.current = null;
                    const scale = Math.max(0.1, transform.z || 1);
                    props.onPcLayerMutate?.(
                      {
                        op: 'setFrameBounds',
                        targetId: selectedHtmlFrameTargetId,
                        x: Math.round(base.x + dxScreen / scale),
                        y: Math.round(base.y + dyScreen / scale),
                        width: Math.max(80, Math.round(base.width)),
                        height: Math.max(40, Math.round(base.height)),
                      },
                      `Move frame ${selected.entity.name}`,
                    );
                  }
                : canMoveSelected && selected
                ? (dxScreen, dyScreen, phase, coalesceKey) => {
                    if (phase === 'start') {
                      moveStartRef.current = {
                        x: selectedEntityX ?? 0,
                        y: selectedEntityY ?? 0,
                      };
                      return;
                    }
                    const base = moveStartRef.current ?? {
                      x: selectedEntityX ?? 0,
                      y: selectedEntityY ?? 0,
                    };
                    const denomW = Math.max(120, stageSize.width * transform.z);
                    const denomH = Math.max(120, stageSize.height * transform.z);
                    const nextX = Math.max(
                      -0.8,
                      Math.min(0.8, Number((base.x + dxScreen / denomW).toFixed(3))),
                    );
                    const nextY = Math.max(
                      -0.8,
                      Math.min(0.8, Number((base.y + dyScreen / denomH).toFixed(3))),
                    );
                    send({
                      type: 'ui/inspectorControlChanged',
                      targetId: selected.entity.id,
                      controlId: 'entity.x',
                      value: nextX,
                      coalesceKey: `${coalesceKey}:x`,
                    });
                    send({
                      type: 'ui/inspectorControlChanged',
                      targetId: selected.entity.id,
                      controlId: 'entity.y',
                      value: nextY,
                      coalesceKey: `${coalesceKey}:y`,
                    });
                    if (phase === 'end') moveStartRef.current = null;
                  }
                : undefined
            }
            onResizeSelectedBox={
              selectedHtmlFrameTargetId && selected && props.onPcLayerMutate
                ? (nextBox, phase) => {
                    if (phase !== 'end') return;
                    props.onPcLayerMutate?.(
                      {
                        op: 'setFrameBounds',
                        targetId: selectedHtmlFrameTargetId,
                        x: Math.round(nextBox.x),
                        y: Math.round(nextBox.y),
                        width: Math.max(40, Math.round(nextBox.width)),
                        height: Math.max(24, Math.round(nextBox.height)),
                      },
                      `Resize frame ${selected.entity.name}`,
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
              const node = pcTree ? resolvePcNodeByRuntimeId(pcTree, mountLookupId) : null;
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
                );
                const targetBox =
                  (canvasMenu.ref?.virtId ? stageRects[canvasMenu.ref.virtId] : null) ??
                  (canvasMenu.ref?.runtimeId ? stageRects[canvasMenu.ref.runtimeId] : null) ??
                  (canvasMenu.ref?.sourceId ? stageRects[canvasMenu.ref.sourceId] : null) ??
                  selected?.box ??
                  null;
                const instanceCompDef =
                  canvasMenu.ref?.componentRef ??
                  (menuNode?.kind === 'instance' && menuNode.componentRef
                    ? pcInterface?.components?.find((c) => c.name === menuNode.componentRef) ?? null
                    : null);
                return (
                  <>
                    <div
                      style={{ position: 'fixed', inset: 0, zIndex: 59, pointerEvents: 'auto' }}
                      onMouseDown={(e) => {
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
                      style={{ left: `${canvasMenu.x}px`, top: `${canvasMenu.y}px`, zIndex: 60 }}
                      root={{
                        role: 'menu',
                        'data-testid': 'canvas-context-menu',
                        onMouseDown: (e) => e.stopPropagation(),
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

                    {instanceCompDef?.file && props.onSelectPcPage ? (
                      <MenuRow
                        root={{
                          role: 'menuitem',
                          'data-testid': 'canvas-ctx-go-to-main',
                          onClick: () => {
                            props.onSelectPcPage!(instanceCompDef.file!, instanceCompDef.name);
                            setCanvasMenu(null);
                          },
                        }}
                      >
                        Go to Main ({instanceCompDef.name})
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
              selectedHtmlFrameTargetId && selected && props.onPcLayerMutate
                ? (scaleRatio, phase) => {
                    if (phase === 'start') {
                      frameStartBoxRef.current = { ...selected.box };
                      return;
                    }
                    if (phase !== 'end') return;
                    const base = frameStartBoxRef.current ?? selected.box;
                    frameStartBoxRef.current = null;
                    props.onPcLayerMutate?.(
                      {
                        op: 'setFrameBounds',
                        targetId: selectedHtmlFrameTargetId,
                        x: Math.round(base.x),
                        y: Math.round(base.y),
                        width: Math.max(80, Math.round(base.width * scaleRatio)),
                        height: Math.max(40, Math.round(base.height * scaleRatio)),
                      },
                      `Resize frame ${selected.entity.name}`,
                    );
                  }
                : canResizeSelected && selected
                ? (scaleRatio, phase, coalesceKey) => {
                    if (phase === 'start') {
                      resizeStartRef.current = selectedEntitySize ?? 1.0;
                      return;
                    }
                    const baseSize = resizeStartRef.current ?? selectedEntitySize ?? 1.0;
                    const nextSize = Math.max(
                      0.05,
                      Math.min(2.2, Number((baseSize * scaleRatio).toFixed(2))),
                    );
                    send({
                      type: 'ui/inspectorControlChanged',
                      targetId: selected.entity.id,
                      controlId: 'entity.size',
                      value: nextSize,
                      coalesceKey,
                    });
                    if (phase === 'end') resizeStartRef.current = null;
                  }
                : undefined
            }
            onNudgeSelected={
              selectedHtmlFrameTargetId && selected && props.onPcLayerMutate
                ? (dxNorm, dyNorm) => {
                    props.onPcLayerMutate?.(
                      {
                        op: 'setFrameBounds',
                        targetId: selectedHtmlFrameTargetId,
                        x: Math.round(selected.box.x + dxNorm * 200),
                        y: Math.round(selected.box.y + dyNorm * 200),
                        width: Math.max(80, Math.round(selected.box.width)),
                        height: Math.max(40, Math.round(selected.box.height)),
                      },
                      `Nudge frame ${selected.entity.name}`,
                    );
                  }
                : canMoveSelected && selected
                ? (dxNorm, dyNorm) => {
                    if (dxNorm !== 0) {
                      const nextX = Math.max(
                        -0.8,
                        Math.min(0.8, Number(((selectedEntityX ?? 0) + dxNorm).toFixed(3))),
                      );
                      send({
                        type: 'ui/inspectorControlChanged',
                        targetId: selected.entity.id,
                        controlId: 'entity.x',
                        value: nextX,
                      });
                    }
                    if (dyNorm !== 0) {
                      const nextY = Math.max(
                        -0.8,
                        Math.min(0.8, Number(((selectedEntityY ?? 0) + dyNorm).toFixed(3))),
                      );
                      send({
                        type: 'ui/inspectorControlChanged',
                        targetId: selected.entity.id,
                        controlId: 'entity.y',
                        value: nextY,
                      });
                    }
                  }
                : undefined
            }
            onPinClick={(pinId) => send({ type: 'ui/pinSelected', pinId })}
            onDraftPinDismiss={() => send({ type: 'ui/draftPinDismissed' })}
            onDraftPinSubmit={(text, isRule) => {
              if (!project || !draftPin) return;
              const anchor =
                isSurfaceEngine && draftPin.worldX != null && draftPin.worldY != null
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
          {scopeStack.length > 1 && (() => {
            const activeScope = scopeStack[scopeStack.length - 1]!;
            return (
              <div
                className="dw-drill-breadcrumb"
                data-testid="drill-in-breadcrumb"
                style={{
                  position: 'absolute',
                  top: 52,
                  left: '50%',
                  transform: 'translateX(-50%)',
                  zIndex: 55,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '5px 12px',
                  borderRadius: 999,
                  background: 'rgba(18, 22, 32, 0.92)',
                  border: '1px solid rgba(125, 211, 252, 0.35)',
                  color: '#e6f1ff',
                  fontSize: 12,
                  backdropFilter: 'blur(12px)',
                  pointerEvents: 'auto',
                }}
              >
                <span>
                  {activeScope.readOnly
                    ? `Read-only external component · ${activeScope.label}`
                    : `Editing ${activeScope.label} · ${activeScope.usageCount} ${activeScope.usageCount === 1 ? 'usage' : 'usages'}`}
                </span>
                <button
                  type="button"
                  onClick={() => send({ type: 'ui/scopePopped' })}
                  style={{
                    background: 'rgba(255,255,255,0.1)',
                    border: 'none',
                    borderRadius: 999,
                    color: '#fff',
                    padding: '2px 8px',
                    fontSize: 11,
                    cursor: 'pointer',
                  }}
                >
                  Exit (Esc)
                </button>
              </div>
            );
          })()}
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

          {sketchingPath || displayedGesturePath.length >= 2 ? (
            <div
              className={`dw-gesture-overlay${sketchingPath ? ' dw-gesture-overlay--active' : ''}`}
              data-testid="stage-gesture-overlay"
              onPointerDown={(e) => {
                if (!sketchingPath) return;
                e.stopPropagation();
                e.currentTarget.setPointerCapture(e.pointerId);
                const rect = e.currentTarget.getBoundingClientRect();
                const pt: [number, number] = [
                  (e.clientX - rect.left) / Math.max(1, rect.width),
                  (e.clientY - rect.top) / Math.max(1, rect.height),
                ];
                drawingRef.current = true;
                strokeRef.current = [pt];
                setLiveStroke([pt]);
              }}
              onPointerMove={(e) => {
                if (!drawingRef.current) return;
                const rect = e.currentTarget.getBoundingClientRect();
                const pt: [number, number] = [
                  (e.clientX - rect.left) / Math.max(1, rect.width),
                  (e.clientY - rect.top) / Math.max(1, rect.height),
                ];
                strokeRef.current = [...strokeRef.current, pt];
                setLiveStroke(strokeRef.current);
              }}
              onPointerUp={() => {
                if (!drawingRef.current) return;
                drawingRef.current = false;
                const simplified = simplifyGesturePath(strokeRef.current, 24);
                setLiveStroke(null);
                strokeRef.current = [];
                send({ type: 'ui/gesturePathSet', points: simplified });
              }}
            >
              {sketchingPath ? (
                <div className="dw-gesture-hint">
                  Drag across canvas to sketch a motion path for Chat AI
                </div>
              ) : null}
              {gestureSvgD ? (
                <svg
                  width={Math.max(1, stageSize.width)}
                  height={Math.max(1, stageSize.height)}
                  style={{ width: '100%', height: '100%', display: 'block' }}
                  aria-hidden="true"
                >
                  <path
                    d={gestureSvgD}
                    fill="none"
                    stroke="rgba(232, 196, 122, 0.9)"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                    strokeDasharray="6 5"
                  />
                  {displayedGesturePath.length > 0 ? (
                    <circle
                      cx={displayedGesturePath[0]![0] * Math.max(1, stageSize.width)}
                      cy={displayedGesturePath[0]![1] * Math.max(1, stageSize.height)}
                      r="5"
                      fill="#e8c47a"
                    />
                  ) : null}
                  {displayedGesturePath.length > 1 ? (
                    <circle
                      cx={
                        displayedGesturePath[displayedGesturePath.length - 1]![0] *
                        Math.max(1, stageSize.width)
                      }
                      cy={
                        displayedGesturePath[displayedGesturePath.length - 1]![1] *
                        Math.max(1, stageSize.height)
                      }
                      r="6"
                      fill="none"
                      stroke="#f6e0a8"
                      strokeWidth="2"
                    />
                  ) : null}
                </svg>
              ) : null}
            </div>
          ) : null}

          <StageChrome
            playing={playing}
            canvasTools={activeCanvasTools}
            activeCanvasToolId={resolvedCanvasToolId}
            onSelectCanvasTool={(toolId) => setSelectedCanvasToolId(toolId)}
            placingComment={placingComment}
            sketchingPath={sketchingPath}
            hasGesturePath={displayedGesturePath.length >= 2}
            filmstripFrames={filmstripFrames}
            filmstripLoading={filmstripLoading}
            zoom={transform.z}
            fps={fps}
            dotCount={dotCount}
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
            onToggleSketchPath={
              supportsTimelineTools ? () => send({ type: 'ui/sketchPathToggled' }) : undefined
            }
            onCaptureFilmstrip={supportsTimelineTools ? props.onCaptureFilmstrip : undefined}
            onScrubFilmstripTime={props.onScrubFilmstripTime}
            onClearFilmstrip={() => send({ type: 'ui/filmstripCleared' })}
            onOpenDoodle={() => send({ type: 'ui/modalOpened', modal: 'doodle' })}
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
