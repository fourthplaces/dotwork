// Pure zero-React Stage viewport, pin threads, board/tools projection, and 60fps camera sync.

import type {
  Box,
  CanvasToolEvent,
  NodeRef,
  SelectionGesturePhase,
  SelectionManipulatorContext,
  SelectionTransformPlan,
  Transform,
} from '@dotwork/stage-protocol';
import {
  createDoodlePreviewSvgExtern,
  createThreadFileAttachExtern,
  mountStageViewportStandalone,
  mountThreadViewRoot,
  type CanvasBoardLayerData,
  type StageFrameHeader,
  type StageMarqueeSelectPayload,
  type StagePinItem,
  type StagePixelGridSpec,
  type StageViewportData,
  type StageWheelPayload,
  type ToolsLayerData,
} from '@dotwork/ui/metal';
import {
  selectActiveBranch,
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
import { canMoveSelectedGroup, planMultiSelectionMove } from '../domains/selection/groupMove.ts';
import { createThreadViewContext } from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';
import { planCanvasToolInsert } from '../session/pcInsert.ts';
import {
  bareComponentName,
  findMountedArtifactEntry,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, peerNameColor } from '../session/peerSelection.ts';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../session/roomAnchors.ts';
import { filterDoodleStrokesForDoc, type PcLayerNode, type PcMutationOp } from '../session/types.ts';
import { boxFromWorldPoints, resolveActiveCanvasToolContext } from './stageChromeBinder.ts';
import { createStageOverlaysController } from './stageOverlaysBinder.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

const IDENTITY_TRANSFORM: Transform = { x: 0, y: 0, z: 1 };

// ── 1. Stage Binder (Viewport + Pin Threads + Context Menu + Preview HUD / Pipeline / Loader) ──

export function createStageBinder(
  hostEl: HTMLElement,
  env: StudioMountEnv,
): StudioBinder & { syncCamera(): void } {
  const { studio, scheduler } = env;

  const viewportHost = document.createElement('div');
  viewportHost.style.cssText = 'position:relative;width:100%;height:100%;';
  const chromeOverlayHost = document.createElement('div');
  chromeOverlayHost.style.cssText = 'position:absolute;inset:0;pointer-events:none;z-index:25;';
  const menuOverlayHost = document.createElement('div');
  menuOverlayHost.style.cssText = 'position:absolute;inset:0;pointer-events:none;z-index:55;';
  hostEl.replaceChildren(viewportHost, chromeOverlayHost, menuOverlayHost);


  const overlays = createStageOverlaysController(
    chromeOverlayHost,
    menuOverlayHost,
    viewportHost,
    env,
  );

  let transformStartBox: Box | null = null;
  let currentEngineKey = '';
  let viewportMount: { destroy(): void } | null = null;
  const viewportListeners = new Set<() => void>();
  let latestViewportData: StageViewportData | null = null;


  const mountPinThread = (slotEl: Element, initialPin: StagePinItem) => {
    const ctx = createThreadViewContext({ pure: threadViewPure, group: studio.group });
    let currentPin = initialPin;
    const syncPin = (pin: StagePinItem) => {
      const tools = latestViewportData?.tools;
      ctx.in.synced({
        variant: 'popover',
        threadId: pin.id,
        rootText: pin.label,
        rootAuthorName: 'You',
        entries: pin.entries ?? [],
        activePeers: pin.activePeers ?? [],
        claimedBy: pin.claimedBy ?? null,
        workingLabel: pin.activityLabel ?? null,
        resolved: Boolean(pin.resolved),
        seenBy: pin.seenBy ?? [],
        canUploadFile: Boolean(tools?.onPinUploadFile),
        canToggleResolve: Boolean(tools?.onPinToggleResolve),
        canCancelActive: Boolean(tools?.onPinCancelActive),
        canRevertTx: Boolean(tools?.onPinRevertTx),
        canQuickReply: Boolean(tools?.onPinReply),
        blobUrlTemplate: tools?.resolveBlobUrl ? tools.resolveBlobUrl('__SHA__') : '',
        canAnswerPrompt: Boolean(tools?.onPinAnswerPrompt),
        canSelectGallery: Boolean(tools?.onPinSelectGallery),
        canReact: Boolean(tools?.onPinReact),
      });
    };
    syncPin(initialPin);

    const unsub = studio.bus.subscribe((fact, payload) => {
      const tools = latestViewportData?.tools;
      if (!tools) return;
      const d = (payload ?? {}) as Record<string, unknown>;
      if (d.variant !== 'popover' || d.threadId !== currentPin.id) return;
      if (fact === 'threadView/tvReplySubmitted') {
        const text = String(d.emitText ?? '').trim();
        if (text) {
          tools.onPinTypingChange?.(currentPin.id, false);
          tools.onPinReply?.(currentPin.id, text);
        }
      } else if (fact === 'threadView/tvTypingChanged') {
        tools.onPinTypingChange?.(currentPin.id, Boolean(d.emitTyping));
      } else if (fact === 'threadView/tvResolveToggled') {
        tools.onPinToggleResolve?.(currentPin.id, !currentPin.resolved);
      } else if (fact === 'threadView/tvCancelRequested') {
        tools.onPinCancelActive?.(currentPin.id);
      } else if (fact === 'threadView/tvRevertRequested') {
        const txId = String(d.emitTxId ?? '');
        if (txId) tools.onPinRevertTx?.(txId, (d.emitTxGroupId as string | null) ?? null);
      } else if (fact === 'threadView/tvQuickReplySelected') {
        const prompt = String(d.emitPrompt ?? '').trim();
        if (prompt) tools.onPinReply?.(currentPin.id, prompt);
      } else if (fact === 'threadView/tvPromptAnswered') {
        const entryId = String(d.emitEntryId ?? '');
        const promptId = String(d.emitPromptId ?? '');
        if (entryId && promptId) {
          tools.onPinAnswerPrompt?.(entryId, promptId, {
            selectedIds:
              Array.isArray(d.emitSelectedIds) && d.emitSelectedIds.length > 0
                ? (d.emitSelectedIds as string[])
                : undefined,
            value: typeof d.emitPromptValue === 'number' ? d.emitPromptValue : null,
            note: (d.emitPromptNote as string | null) ?? null,
          });
        }
      } else if (fact === 'threadView/tvGallerySelected') {
        const entryId = String(d.emitEntryId ?? '');
        const galleryId = String(d.emitGalleryId ?? '');
        const itemId = String(d.emitGalleryItemId ?? '');
        if (entryId && galleryId && itemId) {
          tools.onPinSelectGallery?.(entryId, galleryId, itemId);
        }
      } else if (fact === 'threadView/tvReacted') {
        const entryId = String(d.emitEntryId ?? '');
        const emoji = String(d.emitEmoji ?? '');
        if (entryId && emoji) tools.onPinReact?.(entryId, emoji);
      }
    });

    const mounted = mountThreadViewRoot(slotEl, ctx, {
      scheduler,
      externs: {
        '@dotwork/ui/DoodlePreviewSvg': createDoodlePreviewSvgExtern(),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(() => {
          const tools = latestViewportData?.tools;
          return tools?.onPinUploadFile
            ? (file: File) => tools.onPinUploadFile?.(currentPin.id, file)
            : undefined;
        }),
      },
    });

    return {
      update(nextPin: StagePinItem) {
        currentPin = nextPin;
        syncPin(nextPin);
      },
      destroy() {
        mounted.destroy();
        unsub();
        ctx.dispose();
      },
    };
  };

  const remountViewport = () => {
    viewportMount?.destroy();
    viewportMount = null;
    viewportHost.replaceChildren();
    if (!latestViewportData) return;
    viewportMount = mountStageViewportStandalone(viewportHost, {
      getData: () => latestViewportData!,
      subscribe: (fn) => {
        viewportListeners.add(fn);
        return () => viewportListeners.delete(fn);
      },
      onRenderMountEl: env.onSurfaceMount,
    });
  };


  let prevCanvasFlags: {
    placingComment: boolean;
    selectedCanvasToolId: string | undefined;
    frames: unknown;
    activeFrameId: string | null;
    previewMode: boolean;
  } | null = null;

  const sync = () => {
    const st = studio.getState();
    const project = selectActiveProject(st);
    const activeBranch = selectActiveBranch(st);
    const entityRows = selectEntityRows(st);
    const previewMode = st.workspace.previewMode;
    const previewViewport = st.workspace.previewViewport;
    const activeDragSource = st.workspace.activeDragSource;
    const pcTree = st.session.pcTree;
    const pcInterface = st.stage.pcInterface;
    const activeSceneIndex = st.stage.sceneIndex;
    const canvases = st.stage.canvases;
    const activeCanvasId = st.stage.activeCanvasId;
    const stageSize = st.canvas.size;
    const transform = st.canvas.transform;
    const stageRects = st.stage.rects;
    const stageNodeRects = st.stage.nodeRects;
    const collaborators = st.session.collaborators;
    const localActivePcPath = st.session.activePcPath;
    const scopeStack = st.selection.scopeStack;
    const topScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1]! : null;
    const activeCompScope = topScope && topScope.kind === 'component' ? topScope : null;
    const selected = selectSelectedBox(st);
    const extraSelected = selectExtraSelectedBoxes(st);
    const highlighted = selectHighlightedBox(st);
    const selectedEntityId = st.selection.entityId;
    const selectedEntityIds = st.selection.entityIds;
    const selectedRef = selectSelectedRef(st);
    const visiblePins = selectVisiblePins(st);
    const activePinId = st.selection.pinId;
    const draftPin = st.selection.draftPin;
    const designerTurn = studio.contexts.designer.views.ui().turn;
    const inspectorSections = selectInspectorSections(st);
    const peerSelections = selectPeerSelectionBoxes(st);
    const mountedArtifacts = st.stage.mountedArtifacts;
    const pcInspectedNode = st.stage.pcInspectedNode;
    const stageHost = env.getStageHost();

    const canvasUi = studio.contexts.canvas.views.ui();
    prevCanvasFlags = {
      placingComment: Boolean(st.canvas.placingComment),
      selectedCanvasToolId: canvasUi.selectedCanvasToolId,
      frames: st.canvas.frames,
      activeFrameId: st.canvas.activeFrameId,
      previewMode,
    };
    const { activeScopeTargetId, activePlugin, activeCanvasTools, resolvedCanvasToolId } =
      resolveActiveCanvasToolContext({
        scopeStack,
        pcTarget: pcTree?.target,
        projectTargetId: project?.targetId,
        engineRegistry: env.engineRegistry,
        canMutateCanvas: Boolean(env.onPcLayerMutate),
        selectedCanvasToolId: canvasUi.selectedCanvasToolId,
      });

    const isSurfaceEngine = isDomSurfaceProject(project);
    const rootPlugin = project?.targetId ? (env.engineRegistry.get(project.targetId) ?? null) : null;
    const activeCaps = activePlugin?.capabilities ?? null;
    const activeManipulator =
      activePlugin?.selectionManipulator ?? rootPlugin?.selectionManipulator ?? null;

    // Frame headers & pixel grid
    const frameHeaders: StageFrameHeader[] = rootPlugin?.selectionManipulator?.buildFrameHeaders
      ? rootPlugin.selectionManipulator
          .buildFrameHeaders({
            rects: stageRects,
            pcInterface,
            pcTree,
            selectedEntityId,
          })
          .map((fh) => ({
            ...fh,
            selected: fh.selected || selectedEntityIds.includes(fh.id),
          }))
      : [];

    const pixelAnchor =
      frameHeaders.find((fh) => fh.selected && fh.pixelWidth && fh.pixelHeight) ??
      frameHeaders.find((fh) => fh.pixelWidth && fh.pixelHeight);
    const pixelGrid: StagePixelGridSpec =
      pixelAnchor &&
      pixelAnchor.pixelWidth &&
      pixelAnchor.pixelHeight &&
      pixelAnchor.box.width > 0 &&
      pixelAnchor.box.height > 0
        ? {
            unitX: pixelAnchor.box.width / pixelAnchor.pixelWidth,
            unitY: pixelAnchor.box.height / pixelAnchor.pixelHeight,
            originX: pixelAnchor.box.x,
            originY: pixelAnchor.box.y,
          }
        : { unitX: 1, unitY: 1, originX: 0, originY: 0 };

    // History spotlight boxes
    const hrSnap = env.historyReel.getSnapshot();
    const historySpotlightIds =
      hrSnap.state.active && !hrSnap.state.blinkCommitted ? hrSnap.state.changedVirtIds : undefined;
    const historySpotlightBoxes = (() => {
      if (!historySpotlightIds || historySpotlightIds.length === 0) return undefined;
      const nodeEntries = Object.entries(stageNodeRects);
      const rectEntries = Object.entries(stageRects);
      const parentByVirtId = new Map<string, string>();
      const indexParents = (nodes: readonly PcLayerNode[] | undefined, parentId: string | null) => {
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
          const mn = nodeEntries.find(
            ([k, r]) =>
              r.sourceId === targetId ||
              k === targetId ||
              k.endsWith(`/${targetId}`) ||
              k.endsWith(`::${targetId}`),
          );
          if (mn) box = mn[1].bounds;
        }
        if (!box) {
          const mr = rectEntries.find(
            ([k]) => k === targetId || k.endsWith(`/${targetId}`) || k.endsWith(`::${targetId}`),
          );
          if (mr) box = mr[1];
        }
        return box;
      };
      const seen = new Set<string>();
      const boxes: Array<{ id: string; box: Box }> = [];
      for (const rawId of historySpotlightIds) {
        let id = rawId;
        let box = resolveBox(id);
        if (!box) {
          const pid = parentByVirtId.get(rawId);
          if (pid) {
            id = pid;
            box = resolveBox(pid);
          }
        }
        if (box && box.width > 0 && box.height > 0 && !seen.has(id)) {
          seen.add(id);
          boxes.push({ id, box });
        }
      }
      return boxes.length > 0 ? boxes : undefined;
    })();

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
          rects: stageRects,
        }
      : null;
    const selectionCaps =
      activeManipulator && manipulatorCtx
        ? activeManipulator.describeSelection(manipulatorCtx)
        : { canMove: false, canResizeBox: false, canScale: false, canRotate: false };

    const multiMoveItems =
      selected && extraSelected.length > 0
        ? [
            { id: selected.entity.id, label: selected.entity.name, box: selected.box },
            ...extraSelected.map((item) => ({ id: item.id, label: item.label, box: item.box })),
          ]
        : [];
    const multiMoveCtx = {
      manipulator: activeManipulator,
      items: multiMoveItems,
      stageSize,
      zoom: transform.z || 1,
      inspectorSections,
      pcInterface,
      pcTree,
      rects: stageRects,
    };
    const canMoveGroup = canMoveSelectedGroup(multiMoveCtx);

    const commitTransformPlan = (
      plan: SelectionTransformPlan | null,
      gesturePhase?: SelectionGesturePhase,
    ) => {
      if (!plan) return;
      if (plan.kind === 'pcMutate') {
        env.onPcLayerMutate?.(plan.ops, plan.label);
      } else if (plan.kind === 'controls') {
        for (const u of plan.updates) {
          studio.actions.changeInspectorControl({
            targetId: u.targetId,
            controlId: u.controlId,
            value: u.value,
            ...(u.coalesceKey ? { coalesceKey: u.coalesceKey } : {}),
            ...(gesturePhase ? { gesturePhase } : {}),
          });
        }
      }
    };

    const activeDoc = (localActivePcPath ?? '').replace(/^pc\//, '');
    const pendingArtboards = st.session.pendingArtboards
      .filter((item) => {
        const itemDoc = (item.file ?? '').replace(/^pc\//, '');
        return !activeDoc || !itemDoc || itemDoc === activeDoc;
      })
      .map((item) => ({
        id: item.id,
        name: item.name,
        box: { x: item.frame[0], y: item.frame[1], width: item.frame[2], height: item.frame[3] },
        agentName: item.agentName,
        model: item.model ?? null,
        label: item.label ?? null,
        runId: item.runId ?? null,
        workerId: item.workerId ?? null,
        phase: item.phase,
        accentColor: peerNameColor(item.agentName, item.id),
      }));
    const visiblePeerSelections =
      pendingArtboards.length === 0
        ? peerSelections
        : peerSelections.filter(
            (sel) =>
              !pendingArtboards.some(
                (p) => sel.id === p.name || sel.label === p.agentName || sel.label.includes(p.name),
              ),
          );
    const peerCursors = collaborators
      .filter((peer) => {
        if (peer.kind === 'agent') return false;
        if (!Array.isArray(peer.focus?.cursor) || peer.focus.cursor.length < 2) return false;
        const peerDoc = (peer.focus?.activePcPath ?? '').replace(/^pc\//, '');
        return !activeDoc || !peerDoc || peerDoc === activeDoc;
      })
      .map((peer) => ({
        id: peer.id,
        name: peer.name,
        kind: peer.kind,
        point: { x: peer.focus!.cursor![0], y: peer.focus!.cursor![1] },
        accentColor: peerNameColor(peer.name, peer.id),
        cursorChat: peer.cursorChat ?? null,
      }));
    const peerSpotlights = collaborators
      .filter((peer) => {
        if (!peer.spotlight) return false;
        const spotDoc = (peer.spotlight.document ?? '').replace(/^pc\//, '');
        return !activeDoc || !spotDoc || spotDoc === activeDoc;
      })
      .map((peer) => ({
        id: peer.id,
        name: peer.name,
        point: { x: peer.spotlight!.x, y: peer.spotlight!.y },
        label: peer.spotlight!.label ?? null,
        accentColor: peerNameColor(peer.name, peer.id),
      }));

    const liveDoodleStrokes = collaborators
      .filter((peer) => Boolean(peer.liveStroke && peer.liveStroke.points.length > 0))
      .map((peer) => ({
        id: `live-${peer.id}-${peer.liveStroke!.strokeId}`,
        kind: peer.liveStroke!.kind,
        authorName: peer.name,
        color: peer.liveStroke!.color,
        width: peer.liveStroke!.width,
        points: peer.liveStroke!.points,
        label: peer.liveStroke!.label ?? null,
      }));

    const pinItems: StagePinItem[] = visiblePins.map((n, idx) => {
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
      const basePin: StagePinItem = {
        id: n.id,
        index: idx + 1,
        x: n.pin!.x,
        y: n.pin!.y,
        claimedBy: n.activeClaim?.holder ?? null,
        activityLabel: peerActivityLabel ?? localTurnLabel,
        replyCount: n.replies.filter((r) => (r.kind ?? 'message') === 'message').length,
        resolved: Boolean(n.resolved),
        entries: n.replies.map((r) => ({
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
        })),
        activePeers,
        seenBy: Object.keys(st.session.readCursorsByThread[n.id] ?? {})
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

    const siblingSnapTargets: Box[] = [];
    if (selected) {
      const excluded = new Set<string>([selected.entity.id, ...selectedEntityIds]);
      for (const [id, rect] of Object.entries(stageRects)) {
        if (excluded.has(id) || rect.width <= 4 || rect.height <= 4) continue;
        siblingSnapTargets.push(rect);
        if (siblingSnapTargets.length >= 60) break;
      }
    }

    const hitTestBoardEntity = (normPoint: { x: number; y: number }) => {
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
          hits.push({ id: ent.id, name: ent.name, area, isBackdrop: Boolean(ent.isBackdrop || area > 0.68) });
        }
      }
      hits.sort((a, b) => (a.isBackdrop !== b.isBackdrop ? (a.isBackdrop ? 1 : -1) : a.area - b.area));
      const best = hits.find((h) => !h.isBackdrop) ?? hits[0] ?? null;
      return best ? { id: best.id, name: best.name } : null;
    };

    const boardData: CanvasBoardLayerData | null =
      canvases.length > 0
        ? {
            canvases,
            activeCanvasId: activeCanvasId ?? '',
            getZoom: () => (previewMode ? 1 : studio.getState().canvas.transform.z || 1),
            onSelectCanvas: previewMode ? () => {} : (cid) => studio.actions.selectCanvas(cid),
            onMoveCanvas: previewMode
              ? () => {}
              : (cid, x, y) => studio.actions.moveCanvas(cid, x, y),
            onSurfaceElement: env.onBoardSurfaceElement,
            onSurfaceClick: previewMode
              ? undefined
              : (canvasId, normPoint) => {
                  const target = canvases.find((c) => c.id === canvasId);
                  if (!target) return;
                  const t = studio.getState().canvas.transform;
                  studio.actions.clickCanvas({
                    point: {
                      x: (target.x + normPoint.x * target.width) * t.z + t.x,
                      y: (target.y + normPoint.y * target.height) * t.z + t.y,
                    },
                  });
                },
            onSurfaceDoubleClick: previewMode
              ? undefined
              : (_cid, normPoint) => {
                  const hit = hitTestBoardEntity(normPoint);
                  if (!hit) return;
                  studio.actions.selectEntity(hit.id);
                },
            onSurfaceContextMenu: previewMode
              ? undefined
              : (_cid, normPoint, clientPt) => {
                  const hit = hitTestBoardEntity(normPoint);
                  const targetId = hit?.id ?? selectedEntityId ?? null;
                  if (hit) studio.actions.selectEntity(hit.id);
                  const ref: NodeRef | null = targetId
                    ? {
                        targetId: activeScopeTargetId ?? project?.targetId ?? 'any',
                        surfaceId: 'main',
                        mountPath: [],
                        runtimeId: targetId,
                        sourceId: targetId,
                      }
                    : null;
                  studio.contexts.canvas.in.canvasMenuOpened({
                    menu: {
                      x: Math.max(8, Math.min(clientPt.x, window.innerWidth - 216)),
                      y: Math.max(8, Math.min(clientPt.y, window.innerHeight - 220)),
                      ref,
                    },
                  });
                },
          }
        : null;

    const historyCommentContext =
      hrSnap.state.active && hrSnap.activeBeat
        ? {
            beatId: hrSnap.activeBeat.id,
            beatLabel: hrSnap.activeBeat.label,
            refName: hrSnap.state.activeRef,
          }
        : null;

    const toolsData: ToolsLayerData = {
      stageSize,
      transform,
      previewCommentOnly: previewMode,
      placingComment: st.canvas.placingComment,
      interaction: canvases.length === 0 ? (stageHost?.interaction ?? null) : null,
      selectedRef,
      resolveOverlayLabel: (id, fallback) => {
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
      frameHeaders,
      activeDragSource,
      selected: selected
        ? {
            id: selected.entity.id,
            label: selected.entity.name,
            box: selected.box,
            ...(typeof selectionCaps.rotationDeg === 'number'
              ? { rotationDeg: selectionCaps.rotationDeg }
              : {}),
          }
        : null,
      extraSelected,
      highlighted: highlighted
        ? { id: highlighted.entity.id, label: highlighted.entity.name, box: highlighted.box }
        : null,
      snapTargets: siblingSnapTargets,
      peerSelections: visiblePeerSelections,
      peerCursors,
      peerSpotlights,
      pendingArtboards,
      onCancelPendingArtboard: env.onCancelSwarmWorker,
      onPendingArtboardSettled: (id) => studio.contexts.session.in.pendingArtboardRemoved({ id }),
      historySpotlightBoxes,
      pins: pinItems,
      draftPin: draftPin
        ? {
            x: draftPin.x,
            y: draftPin.y,
            ...(draftPin.worldX != null && draftPin.worldY != null
              ? { worldX: draftPin.worldX, worldY: draftPin.worldY }
              : {}),
            entityName: draftPin.entityName,
          }
        : null,
      onCanvasClick: (point, _altKey, hitTarget, shiftKey) =>
        studio.actions.clickCanvas({ point, shiftKey, hitTarget }),
      toolMode: canvasUi.inlineTextEdit ? 'textEditing' : canvasUi.canvasToolMode,
      onToolEvent: (event: CanvasToolEvent) =>
        studio.contexts.canvas.in.canvasToolEventDispatched({ event }),
      activeCanvasToolId: resolvedCanvasToolId,
      activeCanvasToolCursor: activeCanvasTools?.find((t) => t.id === resolvedCanvasToolId)?.cursor,
      canvasToolShortcuts: activeCanvasTools,
      onSelectCanvasTool: (toolId) => studio.contexts.canvas.in.canvasToolSelected({ toolId }),
      activeScopeBox: topScope?.instanceVirtId ? (stageRects[topScope.instanceVirtId] ?? null) : null,
      onCanvasToolGesture:
        env.onPcLayerMutate && activeScopeTargetId
          ? (gesture, toolCtx) => {
              const plugin = env.engineRegistry.get(activeScopeTargetId);
              if (!plugin?.buildToolGestureOps || topScope?.readOnly) return;
              if (topScope?.artifactKey) {
                const art = mountedArtifacts[topScope.artifactKey];
                const parentId = (art?.nodes?.[activeSceneIndex] ?? art?.nodes?.[0])?.sourceId;
                if (!parentId) return;
                const plan = plugin.buildToolGestureOps(gesture, {
                  targetId: activeScopeTargetId,
                  parentId,
                  sceneIndex: activeSceneIndex,
                  scopeLabel: topScope.label ?? project?.title,
                });
                if (!plan || plan.ops.length === 0) return;
                env.onPcLayerMutate?.(plan.ops as unknown as PcMutationOp[], plan.label);
                studio.contexts.canvas.in.canvasToolSelected({ toolId: 'select' });
                return;
              }
              const candidateIds: Array<string | null | undefined> = toolCtx?.hitTested
                ? toolCtx.hitRefs
                    .filter((r) => r.mountPath.length === 0)
                    .map((r) => r.virtId ?? r.runtimeId)
                : [selected?.entity.id];
              const caps = plugin.capabilities;
              const canCreateFrame = Boolean(
                toolCtx?.hitTested && !topScope && caps.rectSpace === 'world-px' && !caps.supportsScenes,
              );
              const plan = planCanvasToolInsert({
                plugin,
                targetId: activeScopeTargetId,
                gesture,
                tree: pcTree,
                candidateIds,
                sceneIndex: activeSceneIndex,
                editableFile: topScope?.sourceFile ?? pcTree?.entry ?? null,
                scopeRootId:
                  topScope?.kind === 'component'
                    ? (topScope.componentVirtId ?? topScope.componentSourceId ?? null)
                    : null,
                scopeLabel: topScope?.label ?? project?.title,
                newFrameBox:
                  canCreateFrame && toolCtx
                    ? boxFromWorldPoints(toolCtx.worldStart, toolCtx.worldEnd)
                    : null,
              });
              if (!plan) return;
              env.onPcLayerMutate?.(plan.ops, plan.label, { select: plan.select });
              studio.contexts.canvas.in.canvasToolSelected({ toolId: 'select' });
            }
          : undefined,
      onSelectRef: (ref, _label, opts) =>
        studio.actions.selectEntity(ref ? (ref.virtId ?? ref.runtimeId) : null, {
          ref,
          mode: opts?.additive ? 'toggle' : 'replace',
        }),
      onMarqueeSelect:
        canvases.length === 0 && (isSurfaceEngine || Boolean(stageHost?.interaction))
          ? (payload: StageMarqueeSelectPayload) => {
              const g = {
                start: payload.start,
                current: payload.current,
                additive: payload.additive,
                deep: payload.deep,
                ...(payload.resolvedHits !== undefined ? { resolvedHits: payload.resolvedHits } : {}),
              };
              if (payload.phase === 'start') studio.actions.startMarquee(g);
              else if (payload.phase === 'move') studio.actions.updateMarquee(g);
              else if (payload.phase === 'commit') studio.actions.commitMarquee(g);
              else studio.actions.cancelMarquee();
            }
          : undefined,
      marqueeScopeRef: activeCompScope?.componentVirtId
        ? {
            targetId: activeScopeTargetId ?? project?.targetId ?? 'html',
            surfaceId: 'main',
            mountPath: [],
            runtimeId: activeCompScope.componentVirtId,
            virtId: activeCompScope.componentVirtId,
            sourceId: activeCompScope.componentSourceId ?? activeCompScope.componentVirtId,
          }
        : null,
      onPanViewport: previewMode
        ? undefined
        : (dxScreen, dyScreen) =>
            studio.actions.panCanvas({
              delta: { x: dxScreen, y: dyScreen },
              mousePosition: { x: stageSize.width / 2, y: stageSize.height / 2 },
              metaKey: false,
              ctrlKey: false,
            }),
      onSelectFrame: (frameId, opts) =>
        studio.actions.selectEntity(frameId, { mode: opts?.additive ? 'toggle' : 'replace' }),
      onMoveFrame:
        rootPlugin?.selectionManipulator?.planFrameHeaderMove && env.onPcLayerMutate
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
          : undefined,
      onDragActiveChange: (dragging) => {
        overlays.setDragging(dragging);
        env.onDragActiveChange(dragging);
      },
      onDropTargetCommit: env.onDropTargetCommit,
      onMoveSelected:
        activeManipulator && manipulatorCtx && selectionCaps.canMove
          ? (dxScreen, dyScreen, phase, coalesceKey) => {
              overlays.setDragging(phase === 'start' || phase === 'move');
              const ctx = { ...manipulatorCtx, zoom: studio.getState().canvas.transform.z || 1 };
              if (phase === 'start') transformStartBox = { ...ctx.box };
              const startBox = transformStartBox ?? ctx.box;
              commitTransformPlan(
                activeManipulator.planTransform(
                  { kind: 'move', dxScreen, dyScreen, phase, startBox, coalesceKey },
                  ctx,
                ),
                phase,
              );
              if (phase === 'end' || phase === 'cancel') transformStartBox = null;
            }
          : undefined,
      onMoveSelectedGroup: canMoveGroup
        ? (dxWorld, dyWorld, phase) => {
            if (phase !== 'end') return;
            const plans = planMultiSelectionMove(
              { ...multiMoveCtx, zoom: studio.getState().canvas.transform.z || 1 },
              { dxWorld, dyWorld, mode: 'move' },
            );
            for (const plan of plans) commitTransformPlan(plan, 'end');
          }
        : undefined,
      onNudgeSelectedGroup: canMoveGroup
        ? (dxPx, dyPx) => {
            const plans = planMultiSelectionMove(
              { ...multiMoveCtx, zoom: studio.getState().canvas.transform.z || 1 },
              { dxWorld: dxPx, dyWorld: dyPx, mode: 'nudge' },
            );
            for (const plan of plans) commitTransformPlan(plan);
          }
        : undefined,
      onResizeSelectedBox:
        activeManipulator && manipulatorCtx && selectionCaps.canResizeBox
          ? (nextBox, phase) => {
              overlays.setDragging(phase === 'start' || phase === 'move');
              const ctx = { ...manipulatorCtx, zoom: studio.getState().canvas.transform.z || 1 };
              commitTransformPlan(
                activeManipulator.planTransform({ kind: 'resizeBox', nextBox, phase }, ctx),
                phase,
              );
            }
          : undefined,
      onResizeSelected:
        activeManipulator && manipulatorCtx && selectionCaps.canScale
          ? (scaleRatio, phase, coalesceKey) => {
              overlays.setDragging(phase === 'start' || phase === 'move');
              const ctx = { ...manipulatorCtx, zoom: studio.getState().canvas.transform.z || 1 };
              if (phase === 'start') transformStartBox = { ...ctx.box };
              commitTransformPlan(
                activeManipulator.planTransform(
                  { kind: 'scale', scaleRatio, phase, startBox: transformStartBox ?? ctx.box, coalesceKey },
                  ctx,
                ),
                phase,
              );
              if (phase === 'end' || phase === 'cancel') transformStartBox = null;
            }
          : undefined,
      onRotateSelected:
        activeManipulator && manipulatorCtx && selectionCaps.canRotate
          ? (deltaDeg, phase, coalesceKey) => {
              overlays.setDragging(phase === 'start' || phase === 'move');
              const ctx = { ...manipulatorCtx, zoom: studio.getState().canvas.transform.z || 1 };
              if (phase === 'start') transformStartBox = { ...ctx.box };
              commitTransformPlan(
                activeManipulator.planTransform(
                  { kind: 'rotate', deltaDeg, phase, startBox: transformStartBox ?? ctx.box, coalesceKey },
                  ctx,
                ),
                phase,
              );
              if (phase === 'end' || phase === 'cancel') transformStartBox = null;
            }
          : undefined,
      onNudgeSelected:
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
          : undefined,
      onDoubleClickRef: (ref, _label, hitBox) => {
        const mountLookupId =
          ref.mountPath.length > 0 ? ref.mountPath[ref.mountPath.length - 1]! : (ref.virtId ?? ref.runtimeId);
        const node = pcTree
          ? (resolvePcNodeByRuntimeId(pcTree, mountLookupId, activeSceneIndex) ??
              (ref.sourceId ? resolvePcNodeByRuntimeId(pcTree, ref.sourceId, activeSceneIndex) : null))
          : null;
        const mountCompName = ref.componentRef?.name ?? node?.componentRef ?? node?.tagType ?? null;
        const matchedArtifact = findMountedArtifactEntry(mountedArtifacts, mountCompName);
        if (matchedArtifact && matchedArtifact[1].capabilities.interaction?.drillIn) {
          const [artifactKey, artifact] = matchedArtifact;
          const bareName = bareComponentName(mountCompName) ?? artifact.artifactKey.componentName;
          const usageCount =
            pcInterface?.componentUsages?.[bareName]?.length ??
            pcInterface?.componentUsages?.[mountCompName ?? '']?.length ??
            1;
          if (scopeStack.length === 0) {
            studio.contexts.selection.in.scopeReset({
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
          studio.actions.pushScope({
            instanceVirtId: mountLookupId,
            artifactKey,
            targetId: artifact.targetId,
            label: artifact.artifactKey.componentName,
            sourceFile: artifact.artifactKey.sourceFile,
            readOnly: Boolean(artifact.readOnly),
            usageCount: Math.max(1, usageCount),
          });
          return;
        }
        if (!env.onPcLayerMutate || !pcTree || !node || node.isFallbackPreview) return;
        const findEditableText = (cur: typeof node): typeof node | null => {
          if (cur.kind === 'text') return cur;
          if (cur.children?.length === 1) {
            const only = cur.children[0]!;
            if (only.kind === 'text') return only;
            if ((only.kind === 'slot' || only.kind === 'insert') && only.children?.length === 1 && only.children[0]?.kind === 'text') {
              return only.children[0]!;
            }
          }
          return null;
        };
        const textChild = findEditableText(node);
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
            stageNodeRects[textChild.virtId]?.bounds ??
            stageRects[textChild.virtId] ??
            selected?.box ??
            hitBox ??
            null;
          if (box) {
            studio.contexts.canvas.in.inlineTextEditOpened({
              edit: {
                id: textChild.sourceId,
                text: textChild.label.replace(/^"(.*)"$/, '$1'),
                box,
              },
            });
          }
        }
      },
      inlineTextEdit: canvasUi.inlineTextEdit,
      onCommitInlineText: (textId, nextText) => {
        studio.contexts.canvas.in.inlineTextEditClosed();
        env.onPcLayerMutate?.(
          { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
          'Edit text',
        );
      },
      onCancelInlineText: () => studio.contexts.canvas.in.inlineTextEditClosed(),
      onContextMenuRef: (ref, clientPt) => {
        studio.contexts.canvas.in.canvasMenuOpened({
          menu: {
            x: Math.max(8, Math.min(clientPt.x, window.innerWidth - 290)),
            y: Math.max(8, Math.min(clientPt.y, window.innerHeight - 220)),
            ref,
          },
        });
      },
      onPinClick: (pinId) => {
        const nextPinId = activePinId === pinId ? null : pinId;
        studio.actions.selectPin(nextPinId);
        if (nextPinId) {
          const targetPin = visiblePins.find((p) => p.id === nextPinId);
          const lastEntryId = targetPin?.replies[targetPin.replies.length - 1]?.id ?? targetPin?.id;
          if (lastEntryId) {
            studio.contexts.notes.in.threadMarkReadRequested({ threadId: nextPinId, lastEntryId });
          }
        }
      },
      onPinClose: () => studio.actions.selectPin(null),
      onPinReply: (pinId, text) => {
        if (!project) return;
        const pinNote = visiblePins.find((p) => p.id === pinId);
        studio.actions.submitMessage({
          projectId: project.id,
          entityId: pinNote?.entityId ?? null,
          pinId,
          text,
          isRule: false,
          attachments: [],
        });
      },
      onPinToggleResolve: (pinId, nextResolved) => studio.actions.resolvePin(pinId, nextResolved),
      onPinCancelActive: (pinId) => {
        studio.actions.cancelTurn();
        studio.actions.cancelPin(pinId);
      },
      onPinRevertTx: (txId, txGroupId) => studio.actions.revertPin(txId, txGroupId),
      onPinTypingChange: (pinId, typing) =>
        studio.contexts.notes.in.typingChanged({ threadId: pinId, typing }),
      onPinAnswerPrompt: (entryId, promptId, answer) =>
        studio.contexts.notes.in.promptAnswerRequested({
          entryId,
          promptId,
          selectedIds: answer.selectedIds ?? null,
          value: answer.value ?? null,
          note: answer.note ?? null,
        }),
      onPinSelectGallery: (entryId, galleryId, itemId) =>
        studio.contexts.notes.in.gallerySelectRequested({ entryId, galleryId, itemId }),
      onPinReact: (entryId, emoji) =>
        studio.contexts.notes.in.entryReactRequested({ entryId, emoji }),
      onPinUploadFile: (pinId, file) =>
        studio.contexts.notes.in.threadUploadRequested({ threadId: pinId, file }),
      resolveBlobUrl: env.resolveBlobUrl,
      doodleMode: st.session.doodleMode,
      doodleColor: st.session.doodleColor,
      selectedTargetLabel: selectNodeDisplayLabel(st, selectedEntityId),
      doodlesDimmed: st.session.doodlesDimmed,
      doodleStrokes: filterDoodleStrokesForDoc(st.session.doodleStrokes, localActivePcPath),
      liveDoodleStrokes,
      onDoodleLiveStroke: (stroke) =>
        studio.contexts.notes.in.doodleLiveStrokeUpdated({
          stroke: stroke ? { ...stroke, document: localActivePcPath ?? null } : null,
        }),
      onDoodleStrokeCommit: (req) =>
        studio.actions.commitDoodleStroke({
          kind: req.kind,
          color: req.color,
          width: req.width,
          points: req.points,
          pointTimesMs: req.pointTimesMs,
          durationMs: req.durationMs,
          targetId: selectedEntityId ?? undefined,
          targetLabel: selectNodeDisplayLabel(st, selectedEntityId) ?? undefined,
          docPath: localActivePcPath ?? undefined,
        }),
      onDraftPinDismiss: () => studio.contexts.selection.in.pinDraftDismissed(),
      onDraftPinSubmit: (text, isRule) => {
        if (!project || !draftPin) return;
        const anchor =
          draftPin.worldX != null && draftPin.worldY != null
            ? buildHtmlPinAnchor({
                worldX: draftPin.worldX,
                worldY: draftPin.worldY,
                entityId: draftPin.entityId,
                entryFile: localActivePcPath ?? pcInterface?.entry ?? project.pcPath ?? null,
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
        const enrichedText = historyCommentContext
          ? `[History ${historyCommentContext.beatId} · "${historyCommentContext.beatLabel}" · ${historyCommentContext.refName}] ${text}`
          : text;
        if (historyCommentContext) {
          void env.historyReel.actions.addBeatNote(text, {
            beatId: historyCommentContext.beatId,
            sourceId: draftPin.entityId,
          });
        }
        studio.actions.submitPin({
          projectId: project.id,
          text: enrichedText,
          isRule,
          x: draftPin.x,
          y: draftPin.y,
          anchor,
          entityId: draftPin.entityId,
        });
      },
    };

    const followingPeer =
      Boolean(st.session.followingPeerId) ||
      (st.session.followMode.kind !== 'off' && !st.session.followMode.paused);

    latestViewportData = {
      transform: previewMode ? IDENTITY_TRANSFORM : transform,
      previewMode,
      previewViewport,
      smoothCamera: followingPeer && !previewMode,
      pixelGrid,
      onWheel: previewMode ? undefined : (p: StageWheelPayload) => studio.actions.panCanvas(p),
      onDoubleTapZoomFit: previewMode ? undefined : () => studio.actions.resetZoom(),
      onBackgroundClick: previewMode ? undefined : () => studio.actions.selectEntity(null),
      board: boardData,
      tools: toolsData,
      mountPinThread,
    };

    const nextEngineKey = isSurfaceEngine
      ? `surface:${project?.targetId ?? project?.engine ?? 'dom'}:${project?.pcPath ?? project?.id ?? 'main'}`
      : project?.renderModuleId
        ? `render:${project.renderModuleId}`
        : `canvas:${project?.targetId ?? 'default'}`;

    if (!viewportMount || nextEngineKey !== currentEngineKey) {
      currentEngineKey = nextEngineKey;
      remountViewport();
    } else {
      for (const fn of viewportListeners) fn();
    }


    overlays.sync({
      st,
      project,
      activeBranch,
      entityRows,
      previewMode,
      previewViewport,
      pcTree,
      activeSceneIndex,
      activeCompScope,
      activeCaps,
    });
  };

  const syncCamera = () => {
    if (!viewportMount || !prevCanvasFlags || !latestViewportData) {
      sync();
      return;
    }
    const st = studio.getState();
    const canvasUi = studio.contexts.canvas.views.ui();
    if (
      st.workspace.previewMode !== prevCanvasFlags.previewMode ||
      st.workspace.previewMode ||
      Boolean(st.canvas.placingComment) !== prevCanvasFlags.placingComment ||
      canvasUi.selectedCanvasToolId !== prevCanvasFlags.selectedCanvasToolId ||
      st.canvas.frames !== prevCanvasFlags.frames ||
      st.canvas.activeFrameId !== prevCanvasFlags.activeFrameId
    ) {
      sync();
      return;
    }
    const transform = st.canvas.transform;
    const stageSize = st.canvas.size;
    latestViewportData = {
      ...latestViewportData,
      transform,
      tools: {
        ...latestViewportData.tools,
        transform,
        stageSize,
      },
    };
    for (const fn of viewportListeners) fn();
    overlays.syncCamera();
  };

  return {
    sync,
    syncCamera,
    dispose() {
      overlays.dispose();
      viewportMount?.destroy();
      viewportMount = null;
      viewportListeners.clear();
      hostEl.replaceChildren();
    },
  };
}
