// Shared StageChrome Metal controller, canvas tool helpers, and Bottom Dock binder
// (StageChrome toolbar + docked trays OR HistoryReelBar).

import type { Box, Point, RenderEngineRegistry } from '@dotwork/stage-protocol';
import {
  createColorPickerWidget,
  mountHistoryReelBarView,
  mountStageChromeView,
  mountStageDockTraysView,
  type HistoryReelBeatItem,
  type HistoryReelPlaybackSpeed,
  type StageChromeCallbacks,
  type StageChromeData,
} from '@dotwork/ui/metal';
import {
  selectActiveBranch,
  selectActiveProject,
  selectCanRedo,
  selectCanUndo,
  selectNodeDisplayLabel,
} from '../app/selectors.ts';
import {
  resolveActiveBarCapabilities,
  translateTimelineEditToPcOp,
} from '../domains/stage/barCapabilities.ts';
import {
  createHistoryReelBarContext,
  type HistoryReelBarContextHandle,
} from '../machines/contexts/historyReelBar.gen.ts';
import { historyReelBarPure } from '../machines/contexts/historyReelBar.pure.ts';
import { createStageChromeContext } from '../machines/contexts/stageChrome.gen.ts';
import { stageChromePure } from '../machines/contexts/stageChrome.pure.ts';
import {
  createStageDockTraysContext,
  type StageDockTraysContextHandle,
} from '../machines/contexts/stageDockTrays.gen.ts';
import { stageDockTraysPure } from '../machines/contexts/stageDockTrays.pure.ts';
import { extractColorTokenSwatches } from '../session/pcExpr.ts';
import {
  findMountedArtifactEntry,
  resolvePcNodeByRuntimeId,
} from '../session/pcLayerTree.ts';
import { filterDoodleStrokesForDoc } from '../session/types.ts';
import { isInlineSelectionPromptEligible } from '../domains/stage/inlinePromptAnchor.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

export function boxFromWorldPoints(a: Point, b: Point): Box {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(b.x - a.x),
    height: Math.abs(b.y - a.y),
  };
}

export function formatProviderBadge(raw?: string | null): string {
  const s = String(raw || '').toLowerCase();
  if (!s) return '';
  if (s.includes('fal')) return 'Qwen · fal';
  if (s.includes('replicate')) return 'Qwen · Replicate';
  if (s.includes('coreml')) return 'CoreML · Vision';
  if (s.includes('primitives')) return '3D Primitives';
  return 'Local Vision';
}

export function resolveActiveCanvasToolContext(opts: {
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

export function createStageChromeController(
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
    triggerVariant: 'rainbowDot' as const,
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
    sync(p: StageChromeData & StageChromeCallbacks & { suppressDirectFocus?: boolean }) {
      latest = p;
      const nextNonce = p.directPromptFocusNonce ?? 0;
      if (nextNonce > lastFocusNonce) {
        lastFocusNonce = nextNonce;
        if (!p.suppressDirectFocus) {
          p.onSelectDockLens?.('direct');
          focusDirectInputSoon();
        }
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
        if (fact === 'stageDockTrays/sdtProgressDismissed') {
          studio.actions.setSynthesisProgress(null);
        } else if (fact === 'stageDockTrays/sdtProposalHovered') {
          const id = String(payload.emitId ?? '');
          if (id) void env.variations.previewStagingVariation(id).catch(() => {});
        } else if (fact === 'stageDockTrays/sdtProposalClicked') {
          const id = String(payload.emitId ?? '');
          if (id) {
            const isActive = curStaging.previewingId === id;
            void env.variations.previewStagingVariation(isActive ? null : id).catch(() => {});
          }
        } else if (fact === 'stageDockTrays/sdtProposalDismissed') {
          const id = String(payload.emitId ?? '');
          const prop = curStaging.proposals.find((p) => p.id === id);
          if (prop) env.onRecordRecentEdit({ kind: 'dismiss', target: prop.label });
          const remaining = curStaging.proposals.filter((p) => p.id !== id);
          const nextPreview = curStaging.previewingId === id ? null : curStaging.previewingId;
          if (remaining.length === 0) void env.variations.dismissStagingVariations().catch(() => {});
          else if (curStaging.previewingId === id) {
            void env.variations.previewStagingVariation(null).catch(() => {});
          }
          studio.contexts.session.in.stagingUpdated({
            staging: { proposals: remaining, previewingId: nextPreview },
          });
        } else if (fact === 'stageDockTrays/sdtKeepClicked') {
          const id = curStaging.previewingId;
          const keptProp = curStaging.proposals.find((p) => p.id === id);
          if (id) {
            void env.variations
              .keepStagingVariation(id, keptProp?.label ?? 'Variation')
              .catch(() => {});
          }
        } else if (fact === 'stageDockTrays/sdtDismissAllClicked') {
          void env.variations.dismissStagingVariations().catch(() => {});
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
      directPromptBusy: designerTurn.status !== 'idle',
      directPromptFocusNonce: shellUi.directPromptFocusNonce,
      suppressDirectFocus:
        !env.compare.isComparing() &&
        isInlineSelectionPromptEligible(
          st,
          historyActive,
          undefined,
          Boolean(studio.contexts.canvas.views.ui().inlineTextEdit),
        ),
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

