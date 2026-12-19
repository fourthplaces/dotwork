// Pure zero-React Stage viewport, chrome, preview HUD, pipeline strip, context menu,
// and Bottom Dock (StageChrome toolbar + docked trays OR HistoryReelBar) binders.

import type {
  Box,
  CanvasToolEvent,
  NodeRef,
  Point,
  RenderEngineRegistry,
  SelectionGesturePhase,
  SelectionManipulatorContext,
  SelectionTransformPlan,
  Transform,
} from '@dotwork/stage-protocol';
import {
  createColorPickerWidget,
  createDoodlePreviewSvgExtern,
  createThreadFileAttachExtern,
  mountHistoryReelBarView,
  mountPipelineUiView,
  mountPreviewHudView,
  mountStageChromeView,
  mountStageContextMenuView,
  mountStageDockTraysView,
  mountStageViewportStandalone,
  mountThreadViewRoot,
  type CanvasBoardLayerData,
  type HistoryReelBeatItem,
  type HistoryReelPlaybackSpeed,
  type PipelineLayerCardItem,
  type PipelineStageId,
  type PipelineStudyOption,
  type PreviewCanvasOption,
  type PreviewViewportOption,
  type StageChromeCallbacks,
  type StageChromeData,
  type StageFrameHeader,
  type StageMarqueeSelectPayload,
  type StagePinItem,
  type StagePixelGridSpec,
  type StageViewportData,
  type StageWheelPayload,
  type ToolsLayerData,
} from '@dotwork/ui/metal';
import { enterComponentWorkshop } from '../app/componentWorkshop.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectCanRedo,
  selectCanUndo,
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
import { canMoveSelectedGroup, planMultiSelectionMove } from '../domains/selection/groupMove.ts';
import {
  resolveActiveBarCapabilities,
  translateTimelineEditToPcOp,
} from '../domains/stage/barCapabilities.ts';
import {
  createHistoryReelBarContext,
  type HistoryReelBarContextHandle,
} from '../machines/contexts/historyReelBar.gen.ts';
import { historyReelBarPure } from '../machines/contexts/historyReelBar.pure.ts';
import {
  createPipelineUiContext,
  type PipelineUiContextHandle,
} from '../machines/contexts/pipelineUi.gen.ts';
import { pipelineUiPure } from '../machines/contexts/pipelineUi.pure.ts';
import {
  createPreviewHudContext,
  type PreviewHudContextHandle,
} from '../machines/contexts/previewHud.gen.ts';
import { previewHudPure } from '../machines/contexts/previewHud.pure.ts';
import {
  createStageChromeContext,
  type StageChromeContextHandle,
} from '../machines/contexts/stageChrome.gen.ts';
import { stageChromePure } from '../machines/contexts/stageChrome.pure.ts';
import {
  createStageContextMenuContext,
  type ScmEntryView,
  type StageContextMenuContextHandle,
} from '../machines/contexts/stageContextMenu.gen.ts';
import { stageContextMenuPure } from '../machines/contexts/stageContextMenu.pure.ts';
import {
  createStageDockTraysContext,
  type StageDockTraysContextHandle,
} from '../machines/contexts/stageDockTrays.gen.ts';
import { stageDockTraysPure } from '../machines/contexts/stageDockTrays.pure.ts';
import { createThreadViewContext } from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';
import { evaluatedValueToPcExpr, extractColorTokenSwatches } from '../session/pcExpr.ts';
import { planCanvasToolInsert } from '../session/pcInsert.ts';
import {
  bareComponentName,
  findMountedArtifactEntry,
  projectPcPreviewCanvases,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import { isDomSurfaceProject, peerNameColor } from '../session/peerSelection.ts';
import { buildHtmlPinAnchor, resolveHtmlPinWorldPosition } from '../session/roomAnchors.ts';
import { filterDoodleStrokesForDoc, type PcLayerNode, type PcMutationOp } from '../session/types.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

const IDENTITY_TRANSFORM: Transform = { x: 0, y: 0, z: 1 };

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

function resolveActiveCanvasToolContext(opts: {
  scopeStack: ReadonlyArray<{ targetId: string; readOnly?: boolean }>;
  pcTarget?: string | null;
  projectTargetId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  canMutateCanvas: boolean;
  selectedCanvasToolId?: string;
}) {
  const activeScope =
    opts.scopeStack.length > 1 ? (opts.scopeStack[opts.scopeStack.length - 1] ?? null) : null;
  const activePageTargetId = opts.pcTarget && opts.pcTarget !== 'any' ? opts.pcTarget : null;
  const activeScopeTargetId =
    (activeScope ? activeScope.targetId : null) ??
    activePageTargetId ??
    opts.projectTargetId ??
    null;
  const activePlugin = activeScopeTargetId
    ? (opts.engineRegistry?.get(activeScopeTargetId) ?? null)
    : null;
  const activeCanvasTools =
    !activeScope?.readOnly &&
    opts.canMutateCanvas &&
    activePlugin?.buildToolGestureOps &&
    activePlugin.canvasTools &&
    activePlugin.canvasTools.length > 1
      ? activePlugin.canvasTools
      : undefined;
  const resolvedCanvasToolId = activeCanvasTools?.some((t) => t.id === opts.selectedCanvasToolId)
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

// ── Reusable StageChrome Metal Controller (used by both Loader & Bottom Toolbar) ──

function createStageChromeController(
  hostEl: HTMLElement,
  studio: StudioMountEnv['studio'],
  scheduler: StudioMountEnv['scheduler'],
) {
  const ctx = createStageChromeContext({ pure: stageChromePure, group: studio.group });
  let latest: (StageChromeData & StageChromeCallbacks) | null = null;
  let lastFocusNonce = 0;

  const focusDirectInputSoon = () => {
    setTimeout(() => {
      const el = hostEl.querySelector<HTMLInputElement>('[data-testid="stage-direct-input"]');
      el?.focus();
    }, 0);
  };

  const unsub = studio.bus.subscribe((fact, payload) => {
    const p = latest;
    if (!p || p.renderOnly === 'loader') return;
    const d = (payload ?? {}) as Record<string, unknown>;
    switch (fact) {
      case 'stageChrome/scLensSelected': {
        const nextLens = (d.emitLensId as string | null) ?? null;
        if (p.doodleActive && nextLens !== 'direct') {
          p.onOpenDoodle();
        }
        if (p.placingComment && nextLens !== 'pin') {
          p.onToggleCommentMode();
        }
        p.onSelectDockLens?.(nextLens);
        if (nextLens === 'direct') focusDirectInputSoon();
        break;
      }
      case 'stageChrome/scCanvasToolSelected':
        p.onSelectCanvasTool?.(String(d.emitToolId ?? ''));
        break;
      case 'stageChrome/scDoodleColorSelected':
        p.onDoodleColorChange?.(String(d.emitColor ?? '#85aed1'));
        break;
      case 'stageChrome/scDoodleModeSelected':
        p.onDoodleModeChange?.((d.emitDoodleMode as 'off' | 'stroke' | 'arrow') ?? 'off');
        break;
      case 'stageChrome/scDoodleUndoRequested':
        p.onUndoDoodle?.();
        break;
      case 'stageChrome/scDoodleClearRequested':
        p.onClearDoodles?.();
        break;
      case 'stageChrome/scCommentToggled':
        if (p.activeDockLens === 'direct') {
          p.onSelectDockLens?.(null);
          if (p.doodleActive) p.onOpenDoodle();
        }
        p.onToggleCommentMode();
        break;
      case 'stageChrome/scDirectPromptSubmitted': {
        const text = String(d.emitText ?? '').trim();
        if (text && !p.directPromptBusy) {
          p.onSubmitDirectPrompt?.(text);
          p.onSelectDockLens?.(null);
          if (p.doodleActive) p.onOpenDoodle();
        }
        break;
      }
      case 'stageChrome/scTimelinePlayToggled':
        p.onToggleTimelinePlay?.();
        break;
      case 'stageChrome/scTimelineSeekRequested': {
        const ts = Number(d.emitTimeSecs ?? 0);
        const markerId = (d.emitMarkerId as string | null) ?? null;
        if (markerId && p.onSelectTimelineMarker) {
          p.onSelectTimelineMarker(markerId, ts);
        } else {
          p.onSeekTimeline?.(ts);
        }
        break;
      }
      case 'stageChrome/scTimelineAutoKeyToggled':
        p.onToggleAutoKey?.();
        break;
      case 'stageChrome/scTimelineChoiceSelected': {
        const timelineId = String(d.emitTimelineId ?? '');
        if (timelineId) p.onSelectTimeline?.(timelineId);
        break;
      }
      case 'stageChrome/scTimelineLoopCycled': {
        const loopMode = (d.emitLoopMode as 'loop' | 'pingpong' | 'once') ?? 'loop';
        const scopeId = p.timelineCapability?.scopeId ?? 'stage';
        p.onTimelineEdit?.({ kind: 'setTiming', scopeId, loopMode });
        break;
      }
      case 'stageChrome/scTimelineKeyframeToggled': {
        const scopeId = p.timelineCapability?.scopeId ?? 'stage';
        const nodeId = p.selectedNodeId ?? p.timelineCapability?.activeSourceIds?.[0] ?? '';
        const hasKf = Boolean(d.emitHasKeyframe);
        const kfId = (d.emitKeyframeId as string | null) ?? null;
        const ts = Number(d.emitTimeSecs ?? 0);
        if (hasKf && kfId && nodeId) {
          p.onTimelineEdit?.({ kind: 'deleteKeyframe', scopeId, nodeId, keyframeId: kfId });
        } else if (nodeId) {
          p.onTimelineEdit?.({ kind: 'addKeyframe', scopeId, nodeId, timeSeconds: ts });
        }
        break;
      }
      case 'stageChrome/scTimelineKeyframeSelected': {
        const kfId = String(d.emitKeyframeId ?? '');
        const nodeId = String(d.emitNodeId ?? '');
        const ts = Number(d.emitTimeSecs ?? 0);
        const scopeId = p.timelineCapability?.scopeId ?? 'stage';
        if (kfId) {
          p.onSelectTimelineItem?.({ kind: 'keyframe', scopeId, nodeId, id: kfId });
          p.onSeekTimeline?.(ts);
        }
        break;
      }
      case 'stageChrome/scTransportPlayToggled':
        p.onTogglePlay?.();
        break;
      case 'stageChrome/scTransportResetRequested':
        p.onResetSim?.();
        break;
      case 'stageChrome/scZoomAction': {
        const kind = String(d.emitZoomKind ?? 'reset');
        if (kind === 'in') p.onZoomIn();
        else if (kind === 'out') p.onZoomOut();
        else p.onZoomReset();
        break;
      }
      case 'stageChrome/scFilmstripScrubbed':
        p.onScrubFilmstripTime?.(Number(d.emitTimeSecs ?? 0));
        break;
      case 'stageChrome/scFilmstripRefreshRequested':
        p.onCaptureFilmstrip?.();
        break;
      case 'stageChrome/scFilmstripCleared':
        p.onClearFilmstrip?.();
        break;
      case 'stageChrome/scPlaytestPillSelected': {
        const id = String(d.emitPillId ?? '');
        const pill = (p.playtestPills ?? []).find((x) => x.id === id);
        if (pill) p.onSelectPlaytestPill?.(pill);
        break;
      }
    }
  });

  const onWindowKeyDown = (e: KeyboardEvent) => {
    const p = latest;
    if (!p || p.renderOnly === 'loader') return;
    const lens = p.activeDockLens ?? null;
    if (!lens && !p.doodleActive) return;
    const target = e.target as HTMLElement | null;
    const isInput =
      target &&
      (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);

    if (lens === 'animate') {
      if (!isInput && e.key === ' ' && p.onToggleTimelinePlay) {
        e.preventDefault();
        e.stopPropagation();
        p.onToggleTimelinePlay();
        return;
      }
      if (!isInput && (e.key === 'Delete' || e.key === 'Backspace') && p.selectedTimelineItem && p.onTimelineEdit) {
        e.preventDefault();
        e.stopPropagation();
        const item = p.selectedTimelineItem;
        if (item.kind === 'keyframe') {
          p.onTimelineEdit({
            kind: 'deleteKeyframe',
            scopeId: item.scopeId,
            nodeId: item.nodeId,
            keyframeId: item.id,
          });
        } else {
          p.onTimelineEdit({
            kind: 'deleteMarker',
            scopeId: item.scopeId,
            markerId: item.id,
          });
        }
        p.onSelectTimelineItem?.(null);
        return;
      }
    }

    if (e.key === 'Escape') {
      const ui = ctx.views.ui();
      if (p.doodleActive && ui.directDraft.trim().length > 0) {
        e.stopPropagation();
        p.onOpenDoodle();
        return;
      }
      if (lens || p.doodleActive) {
        e.stopPropagation();
        p.onSelectDockLens?.(null);
        if (p.doodleActive) p.onOpenDoodle();
      }
      return;
    }

    if (
      p.doodleActive &&
      p.onUndoDoodle &&
      (p.doodleStrokeCount ?? 0) > 0 &&
      (e.metaKey || e.ctrlKey) &&
      !e.shiftKey &&
      e.key.toLowerCase() === 'z' &&
      ctx.views.ui().directDraft.length === 0
    ) {
      e.preventDefault();
      e.stopPropagation();
      p.onUndoDoodle();
    }
  };
  window.addEventListener('keydown', onWindowKeyDown, true);

  const buildColorOpts = () => ({
    targetId: null,
    placement: 'above' as const,
    triggerClassName: 'dw-ink-dot dw-ink-dot--rainbow',
    triggerTitle: 'Custom doodle color',
    triggerTestId: 'doodle-custom-color-trigger',
    control: {
      kind: 'color' as const,
      id: 'doodle-ink',
      label: 'Doodle ink',
      value: latest?.doodleColor || '#6ee7b7',
      allowGradient: false,
      tokenSwatches:
        latest?.doodleTokenSwatches && latest.doodleTokenSwatches.length > 0
          ? latest.doodleTokenSwatches
          : undefined,
      swatches: ['#6ee7b7', '#7dd3fc', '#fcd34d', '#f472b6', '#f8fafc'],
    },
    onChange: (_targetId: string | null, _controlId: string, nextColor: string) => {
      latest?.onDoodleColorChange?.(nextColor);
    },
  });

  const mounted = mountStageChromeView(hostEl, ctx, {
    scheduler,
    externs: {
      '@dotwork/ui/DoodleColorPicker': () => {
        const w = createColorPickerWidget(buildColorOpts());
        return {
          root: w.root,
          update() {
            w.update(buildColorOpts());
          },
          destroy() {
            w.destroy();
          },
        };
      },
    },
  });

  return {
    sync(p: StageChromeData & StageChromeCallbacks) {
      latest = p;
      const nextNonce = p.directPromptFocusNonce ?? 0;
      if (nextNonce > lastFocusNonce) {
        lastFocusNonce = nextNonce;
        p.onSelectDockLens?.('direct');
        focusDirectInputSoon();
      }
      const choices = (p.timelineCapability?.choices ?? []).map((ch) => ({
        id: ch.id,
        label: ch.label,
        value: ch.id,
      }));
      const activeChoice = choices[0]?.id ?? '';
      ctx.in.synced({
        renderOnly: p.renderOnly ?? 'all',
        playing: p.playing,
        placingComment: p.placingComment,
        doodleActive: Boolean(p.doodleActive),
        doodleMode: p.doodleMode ?? 'off',
        doodleColor: p.doodleColor || '#85aed1',
        doodleStrokeCount: p.doodleStrokeCount ?? 0,
        hasGesturePath: Boolean(p.hasGesturePath),
        zoom: p.zoom || 1,
        fps: Math.round(p.fps || 0),
        dotCount: Math.round(p.dotCount || 0),
        loadingText: p.loadingText || '',
        loadingDetail: p.loadingDetail || '',
        loadingProgress: p.loadingProgress ?? null,
        directPromptTargetLabel: p.directPromptTargetLabel ?? null,
        directPromptBusy: Boolean(p.directPromptBusy),
        canTogglePlay: Boolean(p.onTogglePlay),
        canResetSim: Boolean(p.onResetSim),
        canCaptureFilmstrip: Boolean(p.onCaptureFilmstrip),
        filmstripLoading: Boolean(p.filmstripLoading),
        canvasTools: [...(p.canvasTools ?? [])],
        activeCanvasToolId: p.activeCanvasToolId ?? null,
        timeline: p.timeline ?? null,
        timelinePlaying: Boolean(p.timelinePlaying),
        timelineScopeLabel: p.timelineCapability?.scopeLabel || p.directPromptTargetLabel || 'Scene',
        timelineChoices: choices,
        activeTimelineId: activeChoice,
        editableKeyframes: Boolean(p.timelineCapability?.editableKeyframes && p.onTimelineEdit),
        editableTiming: Boolean(p.timelineCapability?.editableTiming && p.onTimelineEdit),
        selectedKeyframeId:
          p.selectedTimelineItem?.kind === 'keyframe' ? p.selectedTimelineItem.id : null,
        dockLenses: [...(p.dockLenses ?? [])],
        activeDockLens: p.activeDockLens ?? null,
        autoKey: Boolean(p.autoKey),
        filmstripFrames: p.filmstripFrames ?? [],
        playtestPills: p.playtestPills ?? [],
      });
    },
    dispose() {
      window.removeEventListener('keydown', onWindowKeyDown, true);
      mounted.destroy();
      unsub();
      ctx.dispose();
    },
  };
}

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

  // Sub-slots inside chromeOverlayHost
  const workshopFrameEl = document.createElement('div');
  workshopFrameEl.setAttribute('aria-hidden', 'true');
  workshopFrameEl.className = 'dw-workshop-frame';
  workshopFrameEl.setAttribute('data-testid', 'component-workshop-frame');
  workshopFrameEl.style.display = 'none';

  const previewHudHost = document.createElement('div');
  const pipelineHost = document.createElement('div');
  const loaderHost = document.createElement('div');
  chromeOverlayHost.appendChild(workshopFrameEl);
  chromeOverlayHost.appendChild(previewHudHost);
  chromeOverlayHost.appendChild(pipelineHost);
  chromeOverlayHost.appendChild(loaderHost);

  let transformStartBox: Box | null = null;
  let currentEngineKey = '';
  let viewportMount: { destroy(): void } | null = null;
  const viewportListeners = new Set<() => void>();
  let latestViewportData: StageViewportData | null = null;

  // Preview HUD Metal controller
  let phCtx: PreviewHudContextHandle | null = null;
  let phMount: { destroy(): void } | null = null;
  let unsubPhBus: (() => void) | null = null;
  let unsubPhPointerMove: (() => void) | null = null;
  let latestPreviewCanvases: PreviewCanvasOption[] = [];

  // Pipeline UI Metal controller
  let puCtx: PipelineUiContextHandle | null = null;
  let puMount: { destroy(): void } | null = null;
  let unsubPuBus: (() => void) | null = null;
  let latestPipelineManifest: LayeredManifest | null = null;
  let latestPipelineLayerCards: PipelineLayerCardItem[] = [];

  // StageChrome Loader controller
  let loaderCtrl: ReturnType<typeof createStageChromeController> | null = null;

  // Last rendered context menu key (avoid clobbering focus on unrelated syncs)
  let lastMenuKey = '';
  let menuCtx: StageContextMenuContextHandle | null = null;
  let menuMount: { destroy(): void } | null = null;
  let unsubMenuBus: (() => void) | null = null;
  const menuActions = new Map<string, () => void>();

  const teardownContextMenu = () => {
    menuMount?.destroy();
    menuMount = null;
    unsubMenuBus?.();
    unsubMenuBus = null;
    menuCtx?.dispose();
    menuCtx = null;
    menuActions.clear();
    menuOverlayHost.replaceChildren();
  };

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

  const teardownPreviewHud = () => {
    unsubPhPointerMove?.();
    unsubPhPointerMove = null;
    phMount?.destroy();
    phMount = null;
    unsubPhBus?.();
    unsubPhBus = null;
    phCtx?.dispose();
    phCtx = null;
    previewHudHost.replaceChildren();
  };

  const teardownPipeline = () => {
    puMount?.destroy();
    puMount = null;
    unsubPuBus?.();
    unsubPuBus = null;
    puCtx?.dispose();
    puCtx = null;
    pipelineHost.replaceChildren();
  };

  const teardownLoader = () => {
    loaderCtrl?.dispose();
    loaderCtrl = null;
    loaderHost.replaceChildren();
  };

  const renderContextMenu = () => {
    const st = studio.getState();
    const canvasUi = studio.contexts.canvas.views.ui();
    const canvasMenu = canvasUi.canvasMenu;
    if (!canvasMenu) {
      if (lastMenuKey || menuCtx) {
        lastMenuKey = '';
        menuCtx?.in.synced({ open: false, menuX: 0, menuY: 0, entries: [] });
        menuActions.clear();
      }
      return;
    }
    const key = `${canvasMenu.x}:${canvasMenu.y}:${canvasMenu.ref?.runtimeId ?? ''}:${st.selection.entityId ?? ''}`;
    if (key === lastMenuKey) return;
    lastMenuKey = key;

    const project = selectActiveProject(st);
    const pcTree = st.session.pcTree;
    const pcInterface = st.stage.pcInterface;
    const pcInspectedNode = st.stage.pcInspectedNode;
    const activeSceneIndex = st.stage.sceneIndex;
    const selectedEntityId = st.selection.entityId;
    const stageRects = st.stage.rects;
    const entityRows = selectEntityRows(st);
    const selected = selectSelectedBox(st);
    const closeMenu = () => studio.contexts.canvas.in.canvasMenuClosed();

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
      st.session.activePcPath ??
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
        ? (pcInterface?.components?.find(
            (c) =>
              c.name === effectiveMenuInstanceNode.componentRef ||
              c.name === bareComponentName(effectiveMenuInstanceNode.componentRef),
          ) ?? {
            name: effectiveMenuInstanceNode.componentRef,
            file: effectiveMenuInstanceNode.sourceFile ?? activePcEntry ?? null,
          })
        : null);
    const canGoToComponent = Boolean(
      instanceCompDef &&
        !effectiveMenuInstanceNode?.isExternal &&
        !menuNode?.isExternal &&
        (instanceCompDef.name || menuNode?.componentSourceId),
    );
    const inspectedOverrideDecls =
      pcInspectedNode && pcInspectedNode.ownerInstanceSourceId && pcInspectedNode.sourceId
        ? Object.entries(pcInspectedNode.styles ?? {}).filter(
            ([, val]) => val.origin.kind === 'override',
          )
        : [];
    const canPushOrResetOverrides = Boolean(
      env.onPcLayerMutate &&
        pcInspectedNode?.ownerInstanceSourceId &&
        pcInspectedNode?.sourceId &&
        inspectedOverrideDecls.length > 0,
    );

    const items: ScmEntryView[] = [];
    menuActions.clear();
    let divSeq = 0;
    const addRow = (
      label: string,
      testId: string,
      onClick: () => void,
      opts?: { shortcut?: string; danger?: boolean },
    ) => {
      menuActions.set(testId, onClick);
      items.push({
        id: testId,
        kind: { kind: 'item' },
        label,
        testId,
        shortcut: opts?.shortcut ?? '',
        hasShortcut: Boolean(opts?.shortcut),
        danger: Boolean(opts?.danger),
      });
    };

    if (targetBox) {
      addRow('Center in Canvas', 'canvas-ctx-center', () => studio.actions.centerBox(targetBox, false), {
        shortcut: '⌘2',
      });
    }
    if (
      menuNode &&
      !menuNode.isFallbackPreview &&
      menuNode.sourceId &&
      env.onPcLayerMutate &&
      (menuNode.kind === 'element' || menuNode.kind === 'instance')
    ) {
      addRow(
        'Create Component',
        'canvas-ctx-create-component',
        () => {
          const name =
            (menuNode.label || 'Component')
              .replace(/[^A-Za-z0-9]+/g, ' ')
              .trim()
              .split(/\s+/)
              .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
              .join('') || 'Component';
          env.onPcLayerMutate!(
            { op: 'convertToComponent', elementId: menuNode.sourceId!, name },
            `Create component ${name}`,
          );
        },
        { shortcut: '⌥⌘K' },
      );
    }
    if (
      menuNode &&
      !menuNode.isFallbackPreview &&
      menuNode.sourceId &&
      menuNode.inComponent &&
      env.onPcLayerMutate &&
      (menuNode.kind === 'element' || menuNode.kind === 'instance')
    ) {
      addRow('Convert to Slot', 'canvas-ctx-convert-slot', () => {
        const slotName = (menuNode.label || 'children').replace(/[^A-Za-z0-9]+/g, '') || 'children';
        env.onPcLayerMutate!(
          { op: 'convertToSlot', elementId: menuNode.sourceId!, name: slotName },
          `Convert to slot ${slotName}`,
        );
      });
    }
    if (canGoToComponent && instanceCompDef) {
      addRow(`Go to Component (${instanceCompDef.name})`, 'canvas-ctx-go-to-main', () => {
        enterComponentWorkshop({
          componentName: instanceCompDef.name,
          componentSourceId:
            effectiveMenuInstanceNode?.componentSourceId ?? menuNode?.componentSourceId ?? null,
          componentFile: instanceCompDef.file ?? null,
          returnEntityId:
            canvasMenu.ref?.runtimeId ?? canvasMenu.ref?.virtId ?? selectedEntityId ?? null,
          activePcPath: st.session.activePcPath,
          pcTree,
          pcInterface,
          entityRows,
          project,
          stageRects,
          studio,
          onSelectPcPage: env.onSelectPcPage,
        });
      });
    }
    if (canPushOrResetOverrides && pcInspectedNode) {
      addRow(
        `Push Overrides to Main (${inspectedOverrideDecls.length})`,
        'canvas-ctx-push-overrides',
        () => {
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
            env.onPcLayerMutate!(
              ops,
              `Push ${inspectedOverrideDecls.length} ${inspectedOverrideDecls.length === 1 ? 'override' : 'overrides'} to ${instanceCompDef?.name ?? 'main component'}`,
            );
          }
        },
      );
      addRow('Reset Overrides', 'canvas-ctx-reset-overrides', () => {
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
        if (ops.length > 0) env.onPcLayerMutate!(ops, 'Reset instance overrides');
      });
    }
    if (menuNode && !menuNode.isFallbackPreview && menuNode.sourceId && env.onPcLayerMutate) {
      divSeq += 1;
      items.push({
        id: `div-${divSeq}`,
        kind: { kind: 'divider' },
        label: '',
        testId: '',
        shortcut: '',
        hasShortcut: false,
        danger: false,
      });
      addRow(
        'Delete',
        'canvas-ctx-delete',
        () => {
          env.onPcLayerMutate!(
            { op: 'deleteNode', nodeId: menuNode.sourceId! },
            `Delete ${menuNode.label}`,
          );
          studio.actions.selectEntity(null);
        },
        { shortcut: '⌫', danger: true },
      );
    }

    if (!menuCtx) {
      const c = createStageContextMenuContext({ pure: stageContextMenuPure, group: studio.group });
      menuCtx = c;
      unsubMenuBus = studio.bus.subscribe((fact, payload) => {
        if (fact === 'stageContextMenu/scmItemClicked') {
          const id = String(payload.emitId ?? '');
          const fn = menuActions.get(id);
          closeMenu();
          fn?.();
        } else if (fact === 'stageContextMenu/scmClosed') {
          closeMenu();
        }
      });
      menuMount = mountStageContextMenuView(menuOverlayHost, c, { scheduler });
    }
    menuCtx.in.synced({
      open: true,
      menuX: canvasMenu.x,
      menuY: canvasMenu.y,
      entries: items,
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
      onDragActiveChange: env.onDragActiveChange,
      onDropTargetCommit: env.onDropTargetCommit,
      onMoveSelected:
        activeManipulator && manipulatorCtx && selectionCaps.canMove
          ? (dxScreen, dyScreen, phase, coalesceKey) => {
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

    // Workshop frame indicator
    workshopFrameEl.style.display = !previewMode && Boolean(activeCompScope?.componentName) ? '' : 'none';

    // Context menu
    renderContextMenu();

    // Preview HUD vs Pipeline + Loader
    if (previewMode) {
      teardownPipeline();
      teardownLoader();
      const projected = projectPcPreviewCanvases(pcTree);
      latestPreviewCanvases =
        projected.length > 0
          ? projected
          : (st.stage.playtest?.variants ?? [])
              .filter(
                (v) =>
                  v.lifecycle !== 'ephemeral' &&
                  v.kind !== 'flag' &&
                  !v.group &&
                  v.lifecycle !== 'saved',
              )
              .map((v, idx) => ({ id: v.id, label: v.label, sceneIndex: idx }));
      if (!phMount) {
        const c = createPreviewHudContext({ pure: previewHudPure, group: studio.group });
        phCtx = c;
        unsubPhBus = studio.bus.subscribe((fact, payload) => {
          if (fact === 'previewHud/phCanvasSelected') {
            studio.actions.tapScene(Number(payload.emitSceneIndex ?? 0));
          } else if (fact === 'previewHud/phViewportChanged') {
            studio.contexts.studioShell.in.previewViewportChanged({
              viewport: payload.emitViewport as PreviewViewportOption,
            });
          } else if (fact === 'previewHud/phRestartRequested') {
            if (latestPreviewCanvases.length > 0) {
              studio.actions.tapScene(latestPreviewCanvases[0]!.sceneIndex);
            }
            studio.actions.resetSim();
          } else if (fact === 'previewHud/phExitRequested') {
            studio.actions.togglePreview(false);
          }
        });
        phMount = mountPreviewHudView(previewHudHost, c, { scheduler });
        const onPreviewPointerMove = () => {
          c.in.pointerActivity();
        };
        window.addEventListener('pointermove', onPreviewPointerMove, { passive: true });
        unsubPhPointerMove = () => window.removeEventListener('pointermove', onPreviewPointerMove);
      }
      phCtx?.in.synced({
        projectTitle: project?.title ?? 'Preview',
        canvases: latestPreviewCanvases,
        activeSceneIndex,
        viewport: previewViewport,
        placingComment: false,
        canComment: false,
        canRestart: true,
      });
    } else {
      teardownPreviewHud();

      // Pipeline strip
      const manifest =
        ((st.stage.baseBook as { layeredManifest?: LayeredManifest } | null)?.layeredManifest ??
          null);
      const manifestLayers = manifest?.layers ?? [];
      const modeKey = project ? `${project.id}::${activeBranch.id}` : '';
      const modeOverrides = st.pipeline.layerModesByKey[modeKey] ?? {};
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
        st.pipeline.playbookEntries
          .filter((e) => !project || e.projectTitle === project.title)
          .map((e) => e.layerId || e.layerLabel),
      );
      const layerCards: PipelineLayerCardItem[] = manifestLayers.map((ml) => {
        const row = rowById.get(ml.id);
        return {
          id: ml.id,
          label: ml.label || ml.id,
          role: ml.role || 'subject',
          renderMode: modeOverrides[ml.id] ?? (ml.renderMode === 'plane' ? 'plane' : 'particles'),
          url: ml.url,
          depth: typeof row?.depth === 'number' ? row.depth : ml.depth,
          dots: ml.dots ?? 0,
          notes: ml.notes || '',
          hidden: Boolean(row?.hidden),
          focused: Boolean(row?.focused),
          savedToPlaybook: savedLayerKeySet.has(ml.id),
          savingToPlaybook: st.pipeline.savingLayerId === ml.id,
        };
      });
      latestPipelineManifest = manifest;
      latestPipelineLayerCards = layerCards;

      const showStrip = Boolean(
        project &&
          !project.renderModuleId &&
          (project.pipeline?.sketch || studyOptions.length > 0 || layerCards.length > 0),
      );
      const shouldShowPipeline =
        showStrip || (st.pipeline.activeStage === 'layers' && layerCards.length > 0);
      if (!shouldShowPipeline) {
        teardownPipeline();
      } else {
        if (!puMount) {
          const c = createPipelineUiContext({ pure: pipelineUiPure, group: studio.group });
          puCtx = c;
          unsubPuBus = studio.bus.subscribe((fact, payload) => {
            const curSt = studio.getState();
            const curProj = selectActiveProject(curSt);
            const curBranch = selectActiveBranch(curSt);
            if (fact === 'pipelineUi/puStageSelected') {
              const stage = payload.emitStage as PipelineStageId | null;
              if (stage) studio.contexts.pipeline.in.stageSelected({ stage });
            } else if (fact === 'pipelineUi/puOpenDoodleRequested') {
              studio.contexts.studioShell.in.modalOpened({ modal: 'doodle' });
            } else if (fact === 'pipelineUi/puStudySelected') {
              const study = payload.emitStudy as PipelineStudyOption | null;
              if (study) {
                studio.actions.pickVariation({
                  noteId: 'pipeline-strip',
                  replyId: 'pipeline-study',
                  choiceId: study.id,
                  choiceLabel: study.label,
                  choiceUrl: study.url,
                });
                studio.contexts.pipeline.in.stageSelected({ stage: 'canvas' });
              }
            } else if (fact === 'pipelineUi/puLayerModeChanged' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) {
                studio.contexts.pipeline.in.layerRenderModeChanged({
                  projectId: curProj.id,
                  branchId: curBranch.id,
                  layerId,
                  mode: payload.emitMode as 'plane' | 'particles',
                });
              }
            } else if (fact === 'pipelineUi/puLayerDepthChanged' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) studio.actions.adjustLayerDepth(curProj.id, layerId, Number(payload.emitDepth ?? 0));
            } else if (fact === 'pipelineUi/puLayerFocusToggled') {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) {
                studio.contexts.selection.in.entityFocusToggled({
                  entityId: layerId,
                  preserveSelection: false,
                });
              }
            } else if (fact === 'pipelineUi/puLayerVisibilityToggled') {
              const layerId = payload.emitLayerId as string | null;
              if (layerId) studio.actions.toggleEntityVisibility(layerId);
            } else if (fact === 'pipelineUi/puLayerSavePlaybook' && curProj) {
              const layerId = payload.emitLayerId as string | null;
              const ml = latestPipelineManifest?.layers?.find((l) => l.id === layerId);
              const card = latestPipelineLayerCards.find((c) => c.id === layerId);
              if (layerId && ml && card) {
                studio.contexts.pipeline.in.playbookLayerSaved({
                  projectTitle: curProj.title,
                  layerId,
                  entry: {
                    id: layerId,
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
              }
            } else if (fact === 'pipelineUi/puRechoreographRequested') {
              if (latestPipelineManifest?.cacheKey && !curSt.pipeline.rechoreographing) {
                studio.contexts.pipeline.in.rechoreographRequested({
                  cacheKey: latestPipelineManifest.cacheKey,
                  label: curProj?.title || '',
                });
              }
            }
          });
          puMount = mountPipelineUiView(pipelineHost, c, { scheduler });
        }
        puCtx?.in.synced({
          showStrip,
          activeStage: st.pipeline.activeStage,
          hasDoodle: Boolean(project?.pipeline?.sketch),
          providerLabel: formatProviderBadge(
            manifest?.provider ?? st.pipeline.providerStatus?.activeProvider,
          ),
          playbookCount: st.pipeline.playbookEntries.length,
          doodleUrl: project?.pipeline?.sketch ?? null,
          studies: studyOptions,
          layers: layerCards,
          rechoreographing: st.pipeline.rechoreographing,
        });
      }

      // Loader chrome
      const progressText = st.stage.loading || st.stage.progressText ? st.stage.progressText : '';
      const progressDetail = st.stage.loading || st.stage.progressText ? st.stage.progressDetail : '';
      if (!progressText && !progressDetail) {
        teardownLoader();
      } else {
        if (!loaderCtrl) loaderCtrl = createStageChromeController(loaderHost, studio, scheduler);
        loaderCtrl.sync({
          renderOnly: 'loader',
          playing: st.stage.playing,
          placingComment: st.canvas.placingComment,
          doodleActive: st.session.doodleMode !== 'off',
          doodleMode: st.session.doodleMode,
          doodleColor: st.session.doodleColor,
          zoom: 1,
          fps: 0,
          dotCount: 0,
          loadingText: progressText,
          loadingDetail: progressDetail,
          loadingProgress: st.stage.progressValue,
          filmstripFrames: st.session.filmstripFrames,
          filmstripLoading: st.session.filmstripLoading,
          history:
            st.stage.sessionHistory.length > 0
              ? st.stage.sessionHistory
              : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by })),
          historyCursor:
            st.stage.sessionHistory.length > 0 ? st.stage.sessionHistoryCursor : activeBranch.cursor,
          canUndoOverride: selectCanUndo(st),
          canRedoOverride: selectCanRedo(st),
          onTogglePlay:
            activeCaps && activeCaps.clockModel !== 'static'
              ? () => studio.contexts.stage.in.playToggled()
              : undefined,
          onResetSim:
            st.stage.playtest && activeCaps?.clockModel === 'simulation'
              ? () => studio.actions.resetSim()
              : undefined,
          onToggleCommentMode: () => studio.actions.toggleCommentMode(),
          onOpenDoodle: () =>
            studio.actions.setDoodleMode(st.session.doodleMode === 'off' ? 'stroke' : 'off'),
          onZoomIn: () => studio.actions.stepZoom('in'),
          onZoomOut: () => studio.actions.stepZoom('out'),
          onZoomReset: () => studio.actions.resetZoom(),
          onUndo: () => studio.actions.undo(),
          onRedo: () => studio.actions.redo(),
          onScrubHistory: (cursor) => studio.actions.scrubHistory(cursor),
        });
      }
    }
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
  };

  return {
    sync,
    syncCamera,
    dispose() {
      teardownPreviewHud();
      teardownPipeline();
      teardownLoader();
      teardownContextMenu();
      viewportMount?.destroy();
      viewportMount = null;
      viewportListeners.clear();
      hostEl.replaceChildren();
    },
  };
}

// ── 2. Bottom Dock Binder (StageChrome Toolbar + Docked Trays OR HistoryReelBar) ──

export function createBottomDockBinder(hostEl: HTMLElement, env: StudioMountEnv): StudioBinder {
  const { studio, scheduler } = env;
  let mode: 'none' | 'toolbar' | 'history' = 'none';

  let trayHost: HTMLDivElement | null = null;
  let barHost: HTMLDivElement | null = null;
  let toolbarCtrl: ReturnType<typeof createStageChromeController> | null = null;
  let traysCtx: StageDockTraysContextHandle | null = null;
  let traysMount: { destroy(): void } | null = null;
  let unsubTraysBus: (() => void) | null = null;

  let hrbCtx: HistoryReelBarContextHandle | null = null;
  let hrbMount: { destroy(): void } | null = null;
  let unsubHrbBus: (() => void) | null = null;

  const teardown = () => {
    toolbarCtrl?.dispose();
    toolbarCtrl = null;
    traysMount?.destroy();
    traysMount = null;
    unsubTraysBus?.();
    unsubTraysBus = null;
    traysCtx?.dispose();
    traysCtx = null;
    hrbMount?.destroy();
    hrbMount = null;
    unsubHrbBus?.();
    unsubHrbBus = null;
    hrbCtx?.dispose();
    hrbCtx = null;
    trayHost = null;
    barHost = null;
    hostEl.replaceChildren();
  };

  const renderTrays = () => {
    if (!trayHost) return;
    const st = studio.getState();
    const synthesisProgress = st.session.synthesisProgress;
    const staging = st.session.staging;
    const visibleProposals = staging.proposals.filter((p) => !p.private);
    if (!traysCtx) {
      const c = createStageDockTraysContext({ pure: stageDockTraysPure, group: studio.group });
      traysCtx = c;
      unsubTraysBus = studio.bus.subscribe((fact, payload) => {
        const curSt = studio.getState();
        const curStaging = curSt.session.staging;
        const client = env.getSessionClient();
        if (fact === 'stageDockTrays/sdtProgressDismissed') {
          studio.actions.setSynthesisProgress(null);
        } else if (fact === 'stageDockTrays/sdtProposalHovered') {
          const id = String(payload.emitId ?? '');
          if (id) void client?.previewVariation(id).catch(() => {});
        } else if (fact === 'stageDockTrays/sdtProposalClicked') {
          const id = String(payload.emitId ?? '');
          if (id) {
            const isActive = curStaging.previewingId === id;
            void client?.previewVariation(isActive ? null : id).catch(() => {});
          }
        } else if (fact === 'stageDockTrays/sdtProposalDismissed') {
          const id = String(payload.emitId ?? '');
          const prop = curStaging.proposals.find((p) => p.id === id);
          if (prop) env.onRecordRecentEdit({ kind: 'dismiss', target: prop.label });
          const remaining = curStaging.proposals.filter((p) => p.id !== id);
          const nextPreview = curStaging.previewingId === id ? null : curStaging.previewingId;
          if (remaining.length === 0) void client?.discardVariations().catch(() => {});
          else if (curStaging.previewingId === id) void client?.previewVariation(null).catch(() => {});
          studio.contexts.session.in.stagingUpdated({
            staging: { proposals: remaining, previewingId: nextPreview },
          });
        } else if (fact === 'stageDockTrays/sdtKeepClicked') {
          const id = curStaging.previewingId;
          const keptProp = curStaging.proposals.find((p) => p.id === id);
          if (keptProp) env.onRecordRecentEdit({ kind: 'keep', target: keptProp.label });
          if (id) void client?.applyVariation(id).catch(() => {});
        } else if (fact === 'stageDockTrays/sdtDismissAllClicked') {
          void client?.discardVariations().catch(() => {});
        }
      });
      traysMount = mountStageDockTraysView(trayHost, c, { scheduler });
    }
    traysCtx.in.synced({
      hasProgress: Boolean(synthesisProgress),
      progressTitle: synthesisProgress
        ? synthesisProgress.label +
          (synthesisProgress.totalSteps > 1
            ? ` (${Math.min(synthesisProgress.stepIndex + 1, synthesisProgress.totalSteps)}/${synthesisProgress.totalSteps})`
            : '')
        : '',
      progressTargetId: synthesisProgress?.targetId ?? '',
      progressDetail: synthesisProgress?.detail ?? '',
      progressFraction: synthesisProgress?.fraction ?? 0,
      proposals: visibleProposals.map((prop, idx) => ({
        id: prop.id,
        label: `${idx + 1}. ${prop.label}`,
        titleText: prop.rationale || prop.label,
        dismissTitle: `Dismiss "${prop.label}" (logged to taste feed)`,
        dismissAria: `Dismiss ${prop.label}`,
        active: staging.previewingId === prop.id,
      })),
      showKeep: Boolean(staging.previewingId),
      canDismissAll: visibleProposals.length > 0,
    });
  };

  const sync = () => {
    const st = studio.getState();
    const hrSnap = env.historyReel.getSnapshot();
    const historyActive = hrSnap.state.active;
    const previewMode = st.workspace.previewMode;
    const isActivelyFollowing = Boolean(
      st.session.followingPeerId ||
        (st.session.followMode.kind === 'auto' && !st.session.followMode.paused),
    );

    if (historyActive) {
      if (mode !== 'history') {
        teardown();
        const c = createHistoryReelBarContext({ pure: historyReelBarPure, group: studio.group });
        hrbCtx = c;
        unsubHrbBus = studio.bus.subscribe((fact, payload) => {
          const ui = c.views.ui();
          if (fact === 'historyReelBar/hrbSeekRequested') {
            if (!ui.disableSlider || !ui.disablePrev || !ui.disableNext) {
              env.historyReel.actions.seekToIndex(Number(payload.emitIndex ?? 0));
            }
          } else if (fact === 'historyReelBar/hrbPlayToggled') {
            if (!ui.disablePlay) env.historyReel.actions.togglePlay();
          } else if (fact === 'historyReelBar/hrbSpeedChanged') {
            if (!ui.disableSpeed) {
              env.historyReel.actions.setPlaybackSpeed(
                Number(payload.emitSpeed ?? 1) as HistoryReelPlaybackSpeed,
              );
            }
          } else if (fact === 'historyReelBar/hrbBlinkToggled') {
            if (!ui.disableBlink) env.historyReel.actions.toggleBlinkCommitted();
          } else if (fact === 'historyReelBar/hrbBookmarkToggled') {
            if (!ui.disableBookmark) void env.historyReel.actions.toggleBookmark();
          } else if (fact === 'historyReelBar/hrbPrepareCommitRequested') {
            if (!ui.disablePrepare) void env.historyReel.actions.prepareCommit();
          }
        });
        hrbMount = mountHistoryReelBarView(hostEl, c, { scheduler });
        mode = 'history';
      }
      const beats: HistoryReelBeatItem[] = hrSnap.timelineBeats.map((b, i) => ({
        id: b.id,
        label: b.label,
        author: b.author,
        by: b.by,
        kind: b.kind,
        rev: b.rev,
        bookmarked: b.bookmarked,
        visualMagnitude: hrSnap.beatMagnitudes[i] ?? 0,
      }));
      hrbCtx?.in.synced({
        beats,
        playheadIndex: hrSnap.state.playheadIndex,
        liveBeatId: hrSnap.state.liveBeatId,
        activeRef: hrSnap.state.activeRef,
        playing: hrSnap.state.playing,
        playbackSpeed: hrSnap.state.playbackSpeed,
        blinkCommitted: hrSnap.state.blinkCommitted,
        loading: hrSnap.state.loading,
        preparing: hrSnap.state.preparing,
        elementScopeActive: Boolean(hrSnap.state.elementScope),
        changedCount: hrSnap.state.changedVirtIds.length,
        error: hrSnap.state.error,
      });
      return;
    }

    if (previewMode || isActivelyFollowing) {
      if (mode !== 'none') {
        teardown();
        mode = 'none';
      }
      return;
    }

    if (mode !== 'toolbar') {
      teardown();
      trayHost = document.createElement('div');
      barHost = document.createElement('div');
      hostEl.append(trayHost, barHost);
      toolbarCtrl = createStageChromeController(barHost, studio, scheduler);
      mode = 'toolbar';
    }

    renderTrays();
    if (!toolbarCtrl) return;

    const project = selectActiveProject(st);
    const activeBranch = selectActiveBranch(st);
    const selectedEntityId = st.selection.entityId;
    const selectedEntityIds = st.selection.entityIds;
    const isMultiSelect = selectedEntityIds.length > 1;
    const pcTree = st.session.pcTree;
    const pcInterface = st.stage.pcInterface;
    const activeSceneIndex = st.stage.sceneIndex;
    const docDoodleStrokes = filterDoodleStrokesForDoc(
      st.session.doodleStrokes,
      st.session.activePcPath,
    );
    const selectedNodeDisplayLabel = selectNodeDisplayLabel(st, selectedEntityId);
    const directPromptTargetLabel =
      selectedEntityIds.length > 1
        ? `${selectedEntityIds.length} items selected`
        : selectedNodeDisplayLabel;

    const barCanvasUi = studio.contexts.canvas.views.ui();
    const { activePlugin, activeCanvasTools, resolvedCanvasToolId } = resolveActiveCanvasToolContext({
      scopeStack: st.selection.scopeStack,
      pcTarget: pcTree?.target,
      projectTargetId: project?.targetId,
      engineRegistry: env.engineRegistry,
      canMutateCanvas: Boolean(env.onPcLayerMutate),
      selectedCanvasToolId: barCanvasUi.selectedCanvasToolId,
    });
    const activeCaps = activePlugin?.capabilities ?? null;
    const selectedPcNode = selectedEntityId
      ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
      : null;
    const matchedMount = selectedPcNode
      ? findMountedArtifactEntry(
          st.stage.mountedArtifacts,
          selectedPcNode.componentRef ?? selectedPcNode.tagType ?? null,
        )
      : null;
    const mountedArtifact = matchedMount?.[1] ?? null;
    const mountedCaps =
      mountedArtifact?.capabilities ??
      (mountedArtifact?.targetId
        ? (env.engineRegistry.get(mountedArtifact.targetId)?.capabilities ?? null)
        : null);
    const nodeOverride = env.getStageHost()?.describeNodeCapabilities?.(selectedEntityId ?? null) ?? null;

    const barCaps = resolveActiveBarCapabilities({
      rootCapabilities: activeCaps,
      rootScopeId: activeCaps?.targetId ?? 'stage',
      rootScopeLabel: project?.title ?? activeCaps?.label ?? 'Scene',
      mountedCapabilities: mountedCaps,
      mountedScopeId: mountedArtifact ? (selectedPcNode?.virtId ?? mountedArtifact.targetId) : null,
      mountedScopeLabel: mountedArtifact
        ? (selectedPcNode?.label ?? mountedArtifact.artifactKey.componentName)
        : null,
      selectedNodeId: selectedEntityId,
      selectedNodeLabel: directPromptTargetLabel,
      canvasTools: activeCanvasTools,
      playtestTimeline: st.stage.playtest?.timeline ?? null,
      hasPlaytest: Boolean(st.stage.playtest),
      nodeOverride,
      hasDirectPrompt: Boolean(project),
      activeCanvasToolId: resolvedCanvasToolId,
      timelinePlaying: st.stage.timelinePlaying,
      autoKey: st.stage.autoKey,
      doodleStrokeCount: docDoodleStrokes.length,
    });

    const scrubTimeline = barCaps.timeline
      ? {
          ...barCaps.timeline,
          currentTimeSeconds: st.stage.timelineTimeSeconds ?? barCaps.timeline.currentTimeSeconds,
        }
      : null;
    const telem = studio.telemetry.getSnapshot();
    const designerTurn = studio.contexts.designer.views.ui().turn;
    const shellUi = studio.contexts.studioShell.views.ui();

    toolbarCtrl.sync({
      renderOnly: 'toolbar',
      playing: st.stage.playing,
      dockLenses: barCaps.lenses,
      activeDockLens: st.stage.activeDockLens,
      onSelectDockLens: (lens) => studio.contexts.stage.in.dockLensChanged({ lens }),
      timelineCapability: isMultiSelect ? null : (barCaps.resolved.timeline ?? null),
      selectedNodeId: isMultiSelect ? null : selectedEntityId,
      autoKey: st.stage.autoKey,
      onToggleAutoKey: () => studio.contexts.stage.in.autoKeyToggled({ enabled: null }),
      selectedTimelineItem: st.stage.selectedTimelineItem,
      onSelectTimelineItem: (item) => studio.contexts.stage.in.timelineItemSelected({ item }),
      onSelectTimeline: (timelineId) => studio.actions.selectTimeline(timelineId),
      onTimelineEdit: (command) => {
        if (env.onPcLayerMutate) {
          const translated = translateTimelineEditToPcOp(command, scrubTimeline);
          if (translated) {
            env.onPcLayerMutate(translated.ops, translated.label);
            return;
          }
        }
        studio.actions.requestTimelineEdit(command);
      },
      timeline: scrubTimeline,
      timelinePlaying: st.stage.timelinePlaying,
      onToggleTimelinePlay: scrubTimeline
        ? () => studio.contexts.stage.in.timelinePlayToggled()
        : undefined,
      onSeekTimeline: scrubTimeline ? (ts) => studio.actions.seekTimeline(ts) : undefined,
      onSelectTimelineMarker: scrubTimeline
        ? (markerId, ts) => studio.actions.seekTimeline(ts, markerId)
        : undefined,
      placingComment: st.canvas.placingComment,
      doodleActive: st.session.doodleMode !== 'off',
      doodleMode: st.session.doodleMode,
      onDoodleModeChange: (m) => studio.actions.setDoodleMode(m),
      doodleColor: st.session.doodleColor,
      doodleTokenSwatches: extractColorTokenSwatches(pcInterface),
      hasDoodleStrokes: docDoodleStrokes.length > 0,
      doodleStrokeCount: docDoodleStrokes.length,
      onDoodleColorChange: (color) => studio.contexts.session.in.doodleColorChanged({ color }),
      onUndoDoodle: () => studio.actions.undoDoodle(),
      onClearDoodles: () => studio.actions.clearDoodle(),
      sketchingPath: st.session.doodleMode === 'arrow',
      hasGesturePath: docDoodleStrokes.some((s) => s.kind === 'arrow'),
      filmstripFrames: st.session.filmstripFrames,
      filmstripLoading: st.session.filmstripLoading,
      zoom: st.canvas.transform.z || 1,
      fps: telem.fps,
      dotCount: telem.dotCount,
      loadingText: '',
      loadingDetail: '',
      loadingProgress: null,
      history:
        st.stage.sessionHistory.length > 0
          ? st.stage.sessionHistory
          : activeBranch.history.map((e) => ({ id: e.id, label: e.label, by: e.by })),
      historyCursor:
        st.stage.sessionHistory.length > 0 ? st.stage.sessionHistoryCursor : activeBranch.cursor,
      canUndoOverride: selectCanUndo(st),
      canRedoOverride: selectCanRedo(st),
      onTogglePlay:
        activeCaps && activeCaps.clockModel !== 'static'
          ? () => studio.contexts.stage.in.playToggled()
          : undefined,
      onResetSim: barCaps.resolved.simulation?.canReset ? () => studio.actions.resetSim() : undefined,
      canvasTools: activeCanvasTools,
      activeCanvasToolId: resolvedCanvasToolId,
      onSelectCanvasTool: (toolId) => studio.contexts.canvas.in.canvasToolSelected({ toolId }),
      onToggleCommentMode: () => studio.actions.toggleCommentMode(),
      onScrubFilmstripTime: env.onScrubFilmstripTime,
      onClearFilmstrip: () => studio.contexts.session.in.filmstripCleared(),
      onOpenDoodle: () =>
        studio.actions.setDoodleMode(st.session.doodleMode === 'off' ? 'stroke' : 'off'),
      onZoomIn: () => studio.actions.stepZoom('in'),
      onZoomOut: () => studio.actions.stepZoom('out'),
      onZoomReset: () => studio.actions.resetZoom(),
      onUndo: () => studio.actions.undo(),
      onRedo: () => studio.actions.redo(),
      onScrubHistory: (cursor) => studio.actions.scrubHistory(cursor),
      directPromptTargetLabel,
      directPromptBusy: designerTurn !== null,
      directPromptFocusNonce: shellUi.directPromptFocusNonce,
      onSubmitDirectPrompt: project
        ? (text) => {
            studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
            studio.actions.submitMessage({
              projectId: project.id,
              text,
              isRule: false,
              entityId: selectedEntityId ?? null,
              pinId: null,
              attachments: st.notes.attachments,
            });
          }
        : undefined,
    });
  };

  return {
    sync,
    dispose() {
      teardown();
      mode = 'none';
    },
  };
}
