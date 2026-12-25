// Pure zero-React Right Panel binder (`mountRightPanelView` + nested Metal sections +
// pure Wall-25b externs + CanvasMinimap).

import type { InspectorControlValue, Point, RollMode } from '@dotwork/stage-protocol';
import {
  createColorPickerLeafExtern,
  createDoodlePreviewSvgExtern,
  createNestedMountExtern,
  createPanelResizeGripExtern,
  createPanelRevealRail,
  createThreadFileAttachExtern,
  mountCanvasMinimapStandalone,
  mountChatThreadStreamView,
  mountDesignPopoverView,
  mountInspectorEngineView,
  mountMultiSelectionView,
  mountPcPropertiesView,
  mountRightPanelView,
  mountStatesSectionView,
  mountThreadViewRoot,
  mountTransitionSectionView,
  mountTriggersPlaybackView,
  type CanvasMinimapFrame,
  type CanvasMinimapProps,
  type SwarmRunSettingsView,
} from '@dotwork/ui/metal';
import { selectActiveProject } from '../app/selectors.ts';
import { resolveToggleLockTarget } from '../domains/session/fieldLocks.ts';
import type { ResponderMode } from '../domains/designer/state.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import {
  createChatThreadStreamContext,
  type ChatThreadStreamContextHandle,
} from '../machines/contexts/chatThreadStream.gen.ts';
import { chatThreadStreamPure } from '../machines/contexts/chatThreadStream.pure.ts';
import {
  createDesignPopoverContext,
  type DesignPopoverContextHandle,
} from '../machines/contexts/designPopover.gen.ts';
import { designPopoverPure } from '../machines/contexts/designPopover.pure.ts';
import {
  createInspectorEngineContext,
  type InspectorEngineContextHandle,
} from '../machines/contexts/inspectorEngine.gen.ts';
import { inspectorEnginePure } from '../machines/contexts/inspectorEngine.pure.ts';
import {
  createMultiSelectionContext,
  type MultiSelectionContextHandle,
} from '../machines/contexts/multiSelection.gen.ts';
import { multiSelectionPure } from '../machines/contexts/multiSelection.pure.ts';
import {
  createPcPropertiesContext,
  type PcPropertiesContextHandle,
} from '../machines/contexts/pcProperties.gen.ts';
import { pcPropertiesPure } from '../machines/contexts/pcProperties.pure.ts';
import {
  createRightPanelContext,
  type RightPanelContextHandle,
} from '../machines/contexts/rightPanel.gen.ts';
import { rightPanelPure } from '../machines/contexts/rightPanel.pure.ts';
import {
  createStatesSectionContext,
  type StatesSectionContextHandle,
} from '../machines/contexts/statesSection.gen.ts';
import { statesSectionPure } from '../machines/contexts/statesSection.pure.ts';
import {
  createThreadViewContext,
  type ThreadViewContextHandle,
} from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';
import {
  createTransitionSectionContext,
  type TransitionSectionContextHandle,
} from '../machines/contexts/transitionSection.gen.ts';
import { transitionSectionPure } from '../machines/contexts/transitionSection.pure.ts';
import {
  createTriggersPlaybackContext,
  type TriggersPlaybackContextHandle,
} from '../machines/contexts/triggersPlayback.gen.ts';
import { triggersPlaybackPure } from '../machines/contexts/triggersPlayback.pure.ts';
import { isDomSurfaceProject } from '../session/peerSelection.ts';
import { buildRightPanelSnapshot } from './rightPanelSnapshot.ts';
import {
  EMPTY_ATTACHMENTS,
  EMPTY_DIAGNOSTICS,
  EMPTY_INSPECTOR_SECTIONS,
  EMPTY_MESSAGES,
  NOOP_INSPECTOR_CHANGE,
  type RightPanelSnapshot,
} from './rightPanelTypes.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

export function createRightPanelBinder(
  hostEl: HTMLElement,
  env: StudioMountEnv,
): StudioBinder & { syncMinimap(): void } {
  const { studio, scheduler } = env;
  let mode: 'hidden' | 'collapsed' | 'open' = 'hidden';
  let slotRev = 0;

  let rp: RightPanelContextHandle | null = null;
  let states: StatesSectionContextHandle | null = null;
  let multi: MultiSelectionContextHandle | null = null;
  let trans: TransitionSectionContextHandle | null = null;
  let trig: TriggersPlaybackContextHandle | null = null;
  let pop: DesignPopoverContextHandle | null = null;
  let thread: ThreadViewContextHandle | null = null;
  let chatStream: ChatThreadStreamContextHandle | null = null;
  let pcDesign: PcPropertiesContextHandle | null = null;
  let pcProps: PcPropertiesContextHandle | null = null;
  let inspDesign: InspectorEngineContextHandle | null = null;
  let inspProps: InspectorEngineContextHandle | null = null;
  let inspTrans: InspectorEngineContextHandle | null = null;
  let inspTrig: InspectorEngineContextHandle | null = null;
  let inspPop: InspectorEngineContextHandle | null = null;
  let mounted: { destroy(): void } | null = null;
  let unsubBus: (() => void) | null = null;
  let unbindEsc: (() => void) | null = null;

  // Minimap standalone subscription
  let minimapMount: { destroy(): void } | null = null;
  let minimapHost: HTMLDivElement | null = null;
  let minimapProps: CanvasMinimapProps = {
    frames: [],
    transform: { x: 0, y: 0, z: 1 },
    stageSize: { width: 1, height: 1 },
    leftInset: 0,
    rightInset: 0,
    variant: 'panel',
    width: 280,
    height: 116,
    onNavigate: () => {},
    onFitAll: () => {},
  };
  const minimapListeners = new Set<() => void>();

  let snap: RightPanelSnapshot = {
    width: 300,
    onResize: () => {},
    activeTab: 'design',
    scopeTitle: '',
    canStepBack: false,
    onSelectTab: () => {},
    onToggleOpen: () => {},
    onStepBack: () => {},
    diagnostics: EMPTY_DIAGNOSTICS,
    designSections: EMPTY_INSPECTOR_SECTIONS,
    propertiesSections: EMPTY_INSPECTOR_SECTIONS,
    inspectorCallbacks: { onChange: NOOP_INSPECTOR_CHANGE },
    messages: EMPTY_MESSAGES,
    pendingAttachments: EMPTY_ATTACHMENTS,
    workingPhase: null,
  };

  const teardownAll = () => {
    mounted?.destroy();
    mounted = null;
    minimapMount?.destroy();
    minimapMount = null;
    minimapHost = null;
    minimapListeners.clear();
    unsubBus?.();
    unsubBus = null;
    unbindEsc?.();
    unbindEsc = null;
    rp?.dispose();
    rp = null;
    states?.dispose();
    states = null;
    multi?.dispose();
    multi = null;
    trans?.dispose();
    trans = null;
    trig?.dispose();
    trig = null;
    pop?.dispose();
    pop = null;
    thread?.dispose();
    thread = null;
    chatStream?.dispose();
    chatStream = null;
    pcDesign?.dispose();
    pcDesign = null;
    pcProps?.dispose();
    pcProps = null;
    inspDesign?.dispose();
    inspDesign = null;
    inspProps?.dispose();
    inspProps = null;
    inspTrans?.dispose();
    inspTrans = null;
    inspTrig?.dispose();
    inspTrig = null;
    inspPop?.dispose();
    inspPop = null;
    hostEl.replaceChildren();
  };

  let minimapFramesCache: CanvasMinimapFrame[] = [];
  let prevMinimapRects: unknown = undefined;
  let prevMinimapIface: unknown = undefined;
  let prevMinimapTree: unknown = undefined;
  let prevMinimapSelId: unknown = undefined;
  let prevMinimapSelIds: unknown = undefined;
  let prevMinimapCanvasFrames: unknown = undefined;
  let prevMinimapActiveFrameId: unknown = undefined;
  let prevMinimapStageW = 0;
  let prevMinimapStageH = 0;
  let prevMinimapTargetId: unknown = undefined;

  const updateMinimap = () => {
    const st = studio.getState();
    const project = selectActiveProject(st);
    const rootTargetId = project?.targetId ?? st.session.pcTree?.target ?? null;
    const stageRects = st.stage.rects;
    const canvasFrames = st.canvas.frames;
    const stageSize = st.canvas.size;

    const framesDirty =
      stageRects !== prevMinimapRects ||
      st.stage.pcInterface !== prevMinimapIface ||
      st.session.pcTree !== prevMinimapTree ||
      st.selection.entityId !== prevMinimapSelId ||
      st.selection.entityIds !== prevMinimapSelIds ||
      canvasFrames !== prevMinimapCanvasFrames ||
      st.canvas.activeFrameId !== prevMinimapActiveFrameId ||
      stageSize.width !== prevMinimapStageW ||
      stageSize.height !== prevMinimapStageH ||
      rootTargetId !== prevMinimapTargetId;

    if (framesDirty) {
      prevMinimapRects = stageRects;
      prevMinimapIface = st.stage.pcInterface;
      prevMinimapTree = st.session.pcTree;
      prevMinimapSelId = st.selection.entityId;
      prevMinimapSelIds = st.selection.entityIds;
      prevMinimapCanvasFrames = canvasFrames;
      prevMinimapActiveFrameId = st.canvas.activeFrameId;
      prevMinimapStageW = stageSize.width;
      prevMinimapStageH = stageSize.height;
      prevMinimapTargetId = rootTargetId;

      const rootPlugin = rootTargetId ? env.engineRegistry.get(rootTargetId) ?? null : null;
      const isSurfaceEngine = isDomSurfaceProject(project);
      let frames: CanvasMinimapFrame[] = [];
      if (rootPlugin?.selectionManipulator?.buildFrameHeaders) {
        const headers = rootPlugin.selectionManipulator.buildFrameHeaders({
          rects: stageRects,
          pcInterface: st.stage.pcInterface,
          pcTree: st.session.pcTree,
          selectedEntityId: st.selection.entityId,
        });
        if (headers.length > 0) {
          const selSet = st.selection.entityIds.length > 1 ? new Set(st.selection.entityIds) : null;
          frames = headers.map((fh) => ({
            id: fh.id,
            label: fh.label,
            box: fh.box,
            selected: fh.selected || Boolean(selSet?.has(fh.id)),
          }));
        }
      }
      if (frames.length === 0 && canvasFrames.length > 0) {
        frames = canvasFrames.map((f) => ({
          id: f.id,
          label: f.title,
          box: { x: f.x, y: f.y, width: f.width, height: f.height },
          selected: f.id === st.canvas.activeFrameId,
        }));
      } else if (frames.length === 0 && isSurfaceEngine) {
        let minX = Number.POSITIVE_INFINITY;
        let minY = Number.POSITIVE_INFINITY;
        let maxX = Number.NEGATIVE_INFINITY;
        let maxY = Number.NEGATIVE_INFINITY;
        for (const b of Object.values(stageRects)) {
          if (!b || b.width <= 0 || b.height <= 0) continue;
          minX = Math.min(minX, b.x);
          minY = Math.min(minY, b.y);
          maxX = Math.max(maxX, b.x + b.width);
          maxY = Math.max(maxY, b.y + b.height);
        }
        if (Number.isFinite(minX) && maxX > minX && maxY > minY) {
          frames = [
            {
              id: 'stage-content',
              box: { x: minX, y: minY, width: maxX - minX, height: maxY - minY },
              selected: false,
            },
          ];
        }
      } else if (frames.length === 0 && stageSize.width > 0 && stageSize.height > 0) {
        frames = [
          {
            id: 'stage-content',
            box: { x: 0, y: 0, width: stageSize.width, height: stageSize.height },
            selected: false,
          },
        ];
      }
      minimapFramesCache = frames;
    }

    const frames = minimapFramesCache;
    const wide = stageSize.width > 720;
    const leftInset = st.workspace.leftPanelOpen && wide ? st.workspace.leftPanelWidth || 280 : 0;
    const rightInset = st.workspace.rightPanelOpen && wide ? st.workspace.rightPanelWidth || 280 : 0;
    const rightOpen = st.workspace.rightPanelOpen;
    const rightWidth = st.workspace.rightPanelWidth || 280;
    minimapProps = {
      frames,
      transform: st.canvas.transform,
      stageSize,
      leftInset,
      rightInset,
      variant: rightOpen ? 'panel' : 'floating',
      width: rightOpen ? rightWidth : 184,
      height: rightOpen ? 116 : 104,
      onNavigate: (worldCenter: Point) => {
        const cur = studio.getState();
        const z = Math.max(0.05, cur.canvas.transform.z || 1);
        const visLeft = leftInset;
        const visRight = Math.max(visLeft + 80, cur.canvas.size.width - rightInset);
        const visCenterX = (visLeft + visRight) / 2;
        const visCenterY = cur.canvas.size.height / 2;
        studio.actions.setTransform({
          x: Math.round(visCenterX - worldCenter.x * z),
          y: Math.round(visCenterY - worldCenter.y * z),
          z,
        });
      },
      onFitAll: () => studio.actions.resetZoom(),
    };
    if (minimapHost) {
      minimapHost.style.display = frames.length > 0 ? '' : 'none';
    }
    for (const fn of minimapListeners) fn();
  };

  const attachMinimap = (parent: HTMLElement) => {
    const floatEl = document.createElement('div');
    floatEl.className = 'dw-right-rail-minimap-float';
    parent.appendChild(floatEl);
    minimapHost = floatEl;
    minimapMount = mountCanvasMinimapStandalone(floatEl, {
      getProps: () => minimapProps,
      subscribe: (fn) => {
        minimapListeners.add(fn);
        return () => minimapListeners.delete(fn);
      },
    });
  };

  let revealHandle: ReturnType<typeof createPanelRevealRail> | null = null;

  const mountCollapsed = () => {
    teardownAll();
    revealHandle?.destroy();
    const handle = createPanelRevealRail({
      toggleTitle: 'Show inspector (⌘])',
      toggleTestId: 'reveal-right-panel-btn',
      showHome: false,
      sideRight: true,
      iconRight: true,
    });
    handle.onSignal?.('toggleClicked', () =>
      studio.contexts.studioShell.in.panelToggled({ side: 'right' }),
    );
    revealHandle = handle;
    hostEl.appendChild(handle.root);
    attachMinimap(hostEl);
  };

  const mountOpen = () => {
    revealHandle?.destroy();
    revealHandle = null;
    teardownAll();
    const g = studio.group;
    const rpCtx = createRightPanelContext({ pure: rightPanelPure, group: g });
    const statesCtx = createStatesSectionContext({ pure: statesSectionPure, group: g });
    const multiCtx = createMultiSelectionContext({ pure: multiSelectionPure, group: g });
    const transCtx = createTransitionSectionContext({ pure: transitionSectionPure, group: g });
    const trigCtx = createTriggersPlaybackContext({ pure: triggersPlaybackPure, group: g });
    const popCtx = createDesignPopoverContext({ pure: designPopoverPure, group: g });
    const threadCtx = createThreadViewContext({ pure: threadViewPure, group: g });
    const chatStreamCtx = createChatThreadStreamContext({
      pure: chatThreadStreamPure,
      group: g,
    });
    const pcDesignCtx = createPcPropertiesContext({
      pure: pcPropertiesPure,
      group: g,
      instanceKey: 'pcProperties:design',
    });
    const pcPropsCtx = createPcPropertiesContext({
      pure: pcPropertiesPure,
      group: g,
      instanceKey: 'pcProperties:properties',
    });
    const inspDesignCtx = createInspectorEngineContext({
      pure: inspectorEnginePure,
      group: g,
      instanceKey: 'inspectorEngine:design',
    });
    const inspPropsCtx = createInspectorEngineContext({
      pure: inspectorEnginePure,
      group: g,
      instanceKey: 'inspectorEngine:properties',
    });
    const inspTransCtx = createInspectorEngineContext({
      pure: inspectorEnginePure,
      group: g,
      instanceKey: 'inspectorEngine:transition',
    });
    const inspTrigCtx = createInspectorEngineContext({
      pure: inspectorEnginePure,
      group: g,
      instanceKey: 'inspectorEngine:triggers',
    });
    const inspPopCtx = createInspectorEngineContext({
      pure: inspectorEnginePure,
      group: g,
      instanceKey: 'inspectorEngine:popover',
    });
    rp = rpCtx;
    states = statesCtx;
    multi = multiCtx;
    trans = transCtx;
    trig = trigCtx;
    pop = popCtx;
    thread = threadCtx;
    chatStream = chatStreamCtx;
    pcDesign = pcDesignCtx;
    pcProps = pcPropsCtx;
    inspDesign = inspDesignCtx;
    inspProps = inspPropsCtx;
    inspTrans = inspTransCtx;
    inspTrig = inspTrigCtx;
    inspPop = inspPopCtx;

    unsubBus = studio.bus.subscribe((fact, payload) => {
      const p = snap;
      const d = (payload ?? {}) as Record<string, unknown>;
      switch (fact) {
        case 'rightPanel/rpTabSelected':
          if (d.emitTab) p.onSelectTab(d.emitTab as RightPanelTab);
          break;
        case 'rightPanel/rpCollapseRequested':
          p.onToggleOpen();
          break;
        case 'rightPanel/rpStepBackRequested':
          p.onStepBack();
          break;
        case 'rightPanel/rpDiagJumpRequested':
          if (d.emitDiagFile) env.onSelectPcPage?.(String(d.emitDiagFile));
          break;
        case 'rightPanel/rpStopTurnRequested':
          p.onCancelTurn?.();
          break;
        case 'rightPanel/rpClearSelectedLayerRequested':
          p.onClearSelectedLayer?.();
          break;
        case 'rightPanel/rpToggleDoodlesDimmedRequested':
          p.onToggleDoodlesDimmed?.();
          break;
        case 'rightPanel/rpClearDoodlesRequested':
          p.onClearDoodles?.();
          break;
        case 'rightPanel/rpMessageSent': {
          const text = String(d.emitText ?? '').trim();
          if (!text) break;
          if (d.emitAsFeedback && p.onSendFeedback) void p.onSendFeedback(text);
          else if (d.emitAsQueue && p.onQueueMessage) p.onQueueMessage(text);
          else p.onSendMessage?.(text);
          break;
        }
        case 'rightPanel/rpQueuedSteerRequested':
          p.onSteerQueuedMessage?.(String(d.emitId ?? ''));
          break;
        case 'rightPanel/rpQueuedRemoveRequested':
          p.onRemoveQueuedMessage?.(String(d.emitId ?? ''));
          break;
        case 'rightPanel/rpSwarmWorkerCancelled':
          p.onCancelSwarmWorker?.(String(d.emitRunId ?? ''), String(d.emitWorkerId ?? ''));
          break;
        case 'rightPanel/rpAttachmentRemoved':
          p.onRemoveAttachment?.(String(d.emitId ?? ''));
          break;
        case 'rightPanel/rpResponderModeSelected':
          if (d.emitResponderMode) p.onSelectResponderMode?.(d.emitResponderMode as ResponderMode);
          break;
        case 'rightPanel/rpRunModeSelected':
          if (d.emitRunMode) {
            p.onUpdateRunSettings?.({ mode: String(d.emitRunMode) as SwarmRunSettingsView['mode'] });
          }
          break;
        case 'rightPanel/rpRunCountSelected':
          p.onUpdateRunSettings?.({ count: Number(d.emitRunCount ?? 2) });
          break;
        case 'rightPanel/rpRunAxisSelected':
          if (d.emitRunAxis) {
            p.onUpdateRunSettings?.({
              variationAxis: String(d.emitRunAxis) as SwarmRunSettingsView['variationAxis'],
            });
          }
          break;
        case 'rightPanel/rpWorkerModelsUpdated':
          p.onUpdateRunSettings?.({
            workerModels: Array.isArray(d.emitWorkerModels) ? (d.emitWorkerModels as string[]) : [],
          });
          break;
        case 'rightPanel/rpExperimentBoldToggled':
          p.onUpdateRunSettings?.({ experimentBold: Boolean(d.emitBold) });
          break;
        case 'rightPanel/rpLightboxChoicePicked':
          if (d.emitChoiceId) p.onPickChoice?.(String(d.emitChoiceId));
          break;

        // StatesSection
        case 'statesSection/ssGoToComponentRequested':
          p.statesConfig?.instanceComponent?.onGoToComponent();
          break;
        case 'statesSection/ssEntityStateSelected':
          p.statesConfig?.entityStates?.onSelect(String(d.emitEntityValue ?? ''));
          break;
        case 'statesSection/ssExplorePopoverToggled':
          p.statesConfig?.onTogglePopover('explore');
          break;
        case 'statesSection/ssVariantRowActionRequested': {
          const s = p.statesConfig;
          if (!s) break;
          const kind = String(d.emitRowActionKind ?? '');
          const vid = String(d.emitVariantId ?? '');
          const active = Boolean(d.emitVariantActive);
          const comboIds = Array.isArray(d.emitComboIds) ? (d.emitComboIds as string[]) : [];
          if (kind === 'reset') s.onResetVariants?.();
          else if (kind === 'combo' && s.onSelectVariantCombo) s.onSelectVariantCombo(comboIds);
          else s.onToggleVariant?.(vid, active, null);
          break;
        }
        case 'statesSection/ssVariantToggled':
          p.statesConfig?.onToggleVariant?.(
            String(d.emitVariantId ?? ''),
            Boolean(d.emitVariantActive),
            (d.emitVariantGroup as string | null) ?? null,
          );
          break;
        case 'statesSection/ssVariantComboSelected': {
          const ids = Array.isArray(d.emitComboIds) ? (d.emitComboIds as string[]) : [];
          if (ids.length > 0) p.statesConfig?.onSelectVariantCombo?.(ids);
          break;
        }
        case 'statesSection/ssVariantComboRemoved':
          p.statesConfig?.onRemoveVariantCombo?.(String(d.emitComboId ?? ''));
          break;
        case 'statesSection/ssVariantsResetRequested':
          p.statesConfig?.onResetVariants?.();
          break;
        case 'statesSection/ssVariantSaved':
          p.statesConfig?.onSaveCurrentVariant((d.emitSaveLabel as string | null) ?? undefined);
          break;
        case 'statesSection/ssVariantRenamed': {
          const clean = String(d.emitRenameLabel ?? '').trim();
          if (clean) p.statesConfig?.onRenameVariant?.(String(d.emitRenameId ?? ''), clean);
          break;
        }
        case 'statesSection/ssVariantRemoved':
          p.statesConfig?.onRemoveVariant(String(d.emitVariantId ?? ''));
          break;
        case 'statesSection/ssVariantOpenedAsCanvas':
          p.statesConfig?.onOpenVariantAsCanvas(String(d.emitVariantId ?? ''));
          break;
        case 'statesSection/ssDocVariantToggled': {
          const name = String(d.emitDocVariant ?? '');
          if (name) {
            const peers = Array.isArray(d.emitExclusivePeers)
              ? (d.emitExclusivePeers as string[])
              : undefined;
            p.statesConfig?.previewEnv?.onToggleDocVariant(name, peers);
          }
          break;
        }

        // MultiSelection
        case 'multiSelection/msClearRequested':
          p.multiSelectConfig?.onClear();
          break;
        case 'multiSelection/msSoloRequested':
          p.multiSelectConfig?.onSoloSelect(String(d.emitId ?? ''));
          break;
        case 'multiSelection/msRemoveRequested':
          p.multiSelectConfig?.onRemoveItem(String(d.emitId ?? ''));
          break;
        case 'multiSelection/msAskAiRequested':
          p.multiSelectConfig?.onAskAi();
          break;
        case 'multiSelection/msDuplicateRequested':
          p.multiSelectConfig?.onDuplicate?.();
          break;
        case 'multiSelection/msDeleteRequested':
          p.multiSelectConfig?.onDelete?.();
          break;

        // TriggersPlayback
        case 'triggersPlayback/tpDriverChanged':
          p.triggersConfig?.onDriverChange(
            String(d.emitDriverId ?? ''),
            Number(d.emitDriverValue ?? 0),
          );
          break;
        case 'triggersPlayback/tpCueFired':
          p.triggersConfig?.onFireCue(String(d.emitCueId ?? ''));
          break;

        // DesignPopover
        case 'designPopover/dpCloseRequested':
          p.popoverConfig?.onClose();
          break;
        case 'designPopover/dpRollModeRequested':
          if (d.emitRollMode) p.popoverConfig?.onChangeRollMode(d.emitRollMode as RollMode);
          break;
        case 'designPopover/dpRollRequested':
          p.popoverConfig?.onRoll();
          break;
        case 'designPopover/dpSweepRequested':
          p.popoverConfig?.onSweep(Number(d.emitSweepCount ?? 4), Boolean(d.emitSweepExplore));
          break;
        case 'designPopover/dpPreviewCandidateRequested':
          p.popoverConfig?.onPreviewCandidate((d.emitCandidateId as string | null) ?? null);
          break;
        case 'designPopover/dpApplyCandidateRequested':
          p.popoverConfig?.onApplyCandidate(
            String(d.emitApplyId ?? ''),
            Array.isArray(d.emitSubset) ? (d.emitSubset as string[]) : undefined,
          );
          break;
        case 'designPopover/dpPromoteCandidateRequested':
          p.popoverConfig?.onPromoteCandidate(String(d.emitPromoteId ?? ''));
          break;
        case 'designPopover/dpMorphCandidatesRequested': {
          const fromId = String(d.emitFromId ?? '');
          const toId = String(d.emitToId ?? '');
          if (fromId && toId) {
            p.popoverConfig?.onMorphCandidates(fromId, toId, Number(d.emitMorphT ?? 0));
          }
          break;
        }
        case 'designPopover/dpSaveCurrentVariantRequested':
          p.popoverConfig?.onSaveCurrentVariant();
          break;

        // Pinned ThreadView (filter by panel variant so canvas pin popovers never cross-talk)
        case 'threadView/tvReplySubmitted': {
          if (d.variant !== 'panel') break;
          const text = String(d.emitText ?? '').trim();
          if (text) {
            p.pinnedThread?.onTypingChange?.(false);
            p.pinnedThread?.onReply(text);
          }
          break;
        }
        case 'threadView/tvTypingChanged':
          if (d.variant !== 'panel') break;
          p.pinnedThread?.onTypingChange?.(Boolean(d.emitTyping));
          break;
        case 'threadView/tvResolveToggled':
          if (d.variant !== 'panel') break;
          p.pinnedThread?.onToggleResolve();
          break;
        case 'threadView/tvCancelRequested':
          if (d.variant !== 'panel') break;
          p.pinnedThread?.onCancelActive?.();
          break;
        case 'threadView/tvRevertRequested': {
          if (d.variant !== 'panel') break;
          const txId = String(d.emitTxId ?? '');
          if (txId) p.pinnedThread?.onRevertTx?.(txId, (d.emitTxGroupId as string | null) ?? null);
          break;
        }
        case 'threadView/tvQuickReplySelected': {
          if (d.variant !== 'panel') break;
          const prompt = String(d.emitPrompt ?? '').trim();
          if (prompt) p.pinnedThread?.onReply(prompt);
          break;
        }
        case 'threadView/tvPromptAnswered': {
          if (d.variant !== 'panel') break;
          const entryId = String(d.emitEntryId ?? '');
          const promptId = String(d.emitPromptId ?? '');
          if (entryId && promptId) {
            p.threadBlockCallbacks?.onAnswerPrompt?.(entryId, promptId, {
              selectedIds:
                Array.isArray(d.emitSelectedIds) && d.emitSelectedIds.length > 0
                  ? (d.emitSelectedIds as string[])
                  : undefined,
              value: typeof d.emitPromptValue === 'number' ? d.emitPromptValue : null,
              note: (d.emitPromptNote as string | null) ?? null,
            });
          }
          break;
        }
        case 'threadView/tvGallerySelected': {
          if (d.variant !== 'panel') break;
          const entryId = String(d.emitEntryId ?? '');
          const galleryId = String(d.emitGalleryId ?? '');
          const itemId = String(d.emitGalleryItemId ?? '');
          if (entryId && galleryId && itemId) {
            p.threadBlockCallbacks?.onSelectGallery?.(entryId, galleryId, itemId);
          }
          break;
        }
        case 'threadView/tvReacted': {
          if (d.variant !== 'panel') break;
          const entryId = String(d.emitEntryId ?? '');
          const emoji = String(d.emitEmoji ?? '');
          if (entryId && emoji) p.threadBlockCallbacks?.onReact?.(entryId, emoji);
          break;
        }

        // ChatThreadStream
        case 'chatThreadStream/ctsPinResolveToggled':
          p.pinResolveAction?.onToggle();
          break;
        case 'chatThreadStream/ctsProposalsDismissed':
          p.liveOptions?.onDismiss();
          break;
        case 'chatThreadStream/ctsProposalPreviewToggled':
          p.liveOptions?.onToggle((d.emitProposalId as string | null) ?? null);
          break;
        case 'chatThreadStream/ctsProposalKept':
          if (d.emitKeepProposalId) p.liveOptions?.onKeep(String(d.emitKeepProposalId));
          break;
        case 'chatThreadStream/ctsChoicePicked':
          if (d.emitChoiceId) p.onPickChoice?.(String(d.emitChoiceId));
          break;
        case 'chatThreadStream/ctsLightboxOpened':
          if (d.emitUrl) {
            rpCtx.in.lightboxOpened({
              url: String(d.emitUrl),
              label: String(d.emitLabel ?? ''),
              choiceId: (d.emitLightboxChoiceId as string | null) ?? null,
              picked: Boolean(d.emitLightboxPicked),
            });
          }
          break;
        case 'chatThreadStream/ctsQuickReplySelected':
          if (d.emitPrompt) p.onSendMessage?.(String(d.emitPrompt));
          break;
        case 'chatThreadStream/ctsClearSketchRequested':
          p.onClearDoodles?.();
          break;
        case 'chatThreadStream/ctsUndoEditRequested':
          p.onUndoEdit?.();
          break;
        case 'chatThreadStream/ctsPromptAnswered': {
          const entryId = String(d.emitEntryId ?? '');
          const promptId = String(d.emitPromptId ?? '');
          if (entryId && promptId) {
            p.threadBlockCallbacks?.onAnswerPrompt?.(entryId, promptId, {
              selectedIds:
                Array.isArray(d.emitSelectedIds) && d.emitSelectedIds.length > 0
                  ? (d.emitSelectedIds as string[])
                  : undefined,
              value: typeof d.emitPromptValue === 'number' ? d.emitPromptValue : null,
              note: (d.emitPromptNote as string | null) ?? null,
            });
          }
          break;
        }
        case 'chatThreadStream/ctsGallerySelected': {
          const entryId = String(d.emitEntryId ?? '');
          const galleryId = String(d.emitGalleryId ?? '');
          const itemId = String(d.emitGalleryItemId ?? '');
          if (entryId && galleryId && itemId) {
            p.threadBlockCallbacks?.onSelectGallery?.(entryId, galleryId, itemId);
          }
          break;
        }
        case 'chatThreadStream/ctsReacted': {
          const entryId = String(d.emitEntryId ?? '');
          const emoji = String(d.emitEmoji ?? '');
          if (entryId && emoji) p.threadBlockCallbacks?.onReact?.(entryId, emoji);
          break;
        }

        // PcProperties (Design & Properties slots)
        case 'pcProperties/pcpRenameNode':
          if (d.emitNodeId && d.emitName) {
            p.pcCallbacks?.onRenameNode?.(String(d.emitNodeId), String(d.emitName));
          }
          break;
        case 'pcProperties/pcpOverrideSlot':
          if (d.emitOwnerId && d.emitSlotName) {
            p.pcCallbacks?.onOverrideSlot?.(String(d.emitOwnerId), String(d.emitSlotName));
          }
          break;
        case 'pcProperties/pcpResetSlot':
          if (d.emitInsertId && d.emitSlotName) {
            p.pcCallbacks?.onResetSlot?.(String(d.emitInsertId), String(d.emitSlotName));
          }
          break;
        case 'pcProperties/pcpSwitchTarget':
          if (d.emitFile && d.emitComponent) {
            p.pcCallbacks?.onSwitchTarget?.(String(d.emitFile), String(d.emitComponent));
          }
          break;
        case 'pcProperties/pcpSetModes':
          if (d.emitNodeId && Array.isArray(d.emitModes)) {
            p.pcCallbacks?.onSetModes?.(String(d.emitNodeId), d.emitModes as string[]);
          }
          break;
        case 'pcProperties/pcpSetFrameBounds':
          if (d.emitNodeId) {
            p.pcCallbacks?.onSetFrameBounds?.(String(d.emitNodeId), {
              x: Number(d.emitX ?? 0),
              y: Number(d.emitY ?? 0),
              width: Number(d.emitW ?? 0),
              height: Number(d.emitH ?? 0),
            });
          }
          break;
        case 'pcProperties/pcpSetTextValue':
          if (d.emitNodeId) {
            p.pcCallbacks?.onSetTextValue?.(String(d.emitNodeId), String(d.emitValue ?? ''));
          }
          break;
        case 'pcProperties/pcpSetStyleDecl':
          if (d.emitNodeId && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onSetDecl?.(String(d.emitProp), String(d.emitValue ?? ''));
            } else {
              p.pcCallbacks?.onSetStyleDecl?.(
                String(d.emitNodeId),
                String(d.emitProp),
                String(d.emitValue ?? ''),
              );
            }
          }
          break;
        case 'pcProperties/pcpRemoveStyleDecl':
          if (d.emitNodeId && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onRemoveDecl?.(String(d.emitProp));
            } else {
              p.pcCallbacks?.onRemoveStyleDecl?.(String(d.emitNodeId), String(d.emitProp));
            }
          }
          break;
        case 'pcProperties/pcpSetPseudoStyleDecl':
          if (d.emitNodeId && d.emitPseudo && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onSetPseudoDecl?.(
                String(d.emitPseudo),
                String(d.emitProp),
                String(d.emitValue ?? ''),
              );
            } else {
              p.pcCallbacks?.onSetPseudoStyleDecl?.(
                String(d.emitNodeId),
                String(d.emitPseudo),
                String(d.emitProp),
                String(d.emitValue ?? ''),
              );
            }
          }
          break;
        case 'pcProperties/pcpRemovePseudoStyleDecl':
          if (d.emitNodeId && d.emitPseudo && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onRemovePseudoDecl?.(String(d.emitPseudo), String(d.emitProp));
            } else {
              p.pcCallbacks?.onRemovePseudoStyleDecl?.(
                String(d.emitNodeId),
                String(d.emitPseudo),
                String(d.emitProp),
              );
            }
          }
          break;
        case 'pcProperties/pcpSetGlobalStyleDecl':
          if (d.emitNodeId && d.emitTarget && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onSetGlobalDecl?.(
                String(d.emitTarget),
                String(d.emitProp),
                String(d.emitValue ?? ''),
              );
            } else {
              p.pcCallbacks?.onSetGlobalStyleDecl?.(
                String(d.emitNodeId),
                String(d.emitTarget),
                String(d.emitProp),
                String(d.emitValue ?? ''),
              );
            }
          }
          break;
        case 'pcProperties/pcpRemoveGlobalStyleDecl':
          if (d.emitNodeId && d.emitTarget && d.emitProp) {
            if (d.emitIsMixin) {
              p.styleMixinCallbacks?.onRemoveGlobalDecl?.(String(d.emitTarget), String(d.emitProp));
            } else {
              p.pcCallbacks?.onRemoveGlobalStyleDecl?.(
                String(d.emitNodeId),
                String(d.emitTarget),
                String(d.emitProp),
              );
            }
          }
          break;
        case 'pcProperties/pcpSetAttr':
          if (d.emitNodeId && d.emitName) {
            p.pcCallbacks?.onSetAttr?.(
              String(d.emitNodeId),
              String(d.emitName),
              String(d.emitValue ?? ''),
            );
          }
          break;
        case 'pcProperties/pcpRemoveAttr':
          if (d.emitNodeId && d.emitName) {
            p.pcCallbacks?.onRemoveAttr?.(String(d.emitNodeId), String(d.emitName));
          }
          break;
        case 'pcProperties/pcpJumpToUsedBy':
          if (d.emitFile) {
            p.pcCallbacks?.onJumpToUsedBy?.({
              file: String(d.emitFile),
              component: (d.emitOptComponent as string | null) ?? undefined,
              nodeId: (d.emitUsedNodeId as string | null) ?? undefined,
            });
          }
          break;
        case 'pcProperties/pcpJumpToSource':
          if (d.emitSourcePath) {
            p.pcCallbacks?.onJumpToSource?.(
              String(d.emitSourcePath),
              (d.emitSourceComponent as string | null) ?? null,
            );
          }
          break;
        case 'pcProperties/pcpActivateVariant':
          if (Array.isArray(d.emitVariantNames) && d.emitVariantNames.length > 0) {
            p.pcCallbacks?.onActivateVariant?.(d.emitVariantNames as string[]);
          }
          break;
        case 'pcProperties/pcpMixinClosed':
          p.styleMixinCallbacks?.onClose();
          break;
        case 'pcProperties/pcpMixinVariantSelected':
          p.styleMixinCallbacks?.onSelectVariant((d.emitVariant as string | null) ?? null);
          break;
        case 'pcProperties/pcpFitAll':
          p.onFitAll?.();
          break;
        case 'pcProperties/pcpSelectArtboard':
          if (d.emitArtboardId) p.onSelectArtboard?.(String(d.emitArtboardId));
          break;
        case 'pcProperties/pcpNodeLockToggled':
        case 'pcProperties/pcpTokenLockToggled': {
          const lockPath = String(d.emitLockPath ?? '').trim();
          const label = String(d.emitLockLabel ?? '').trim();
          if (lockPath && env.onToggleFieldLock && env.getSessionClient()) {
            const resolved = resolveToggleLockTarget(
              studio.getState().session.fieldLocks,
              lockPath,
            );
            if (resolved) {
              env.onToggleFieldLock(resolved.path, resolved.nextLocked, label || undefined);
            }
          }
          break;
        }

        // InspectorEngine (all 5 nested inspector slots)
        case 'inspectorEngine/ieControlChanged':
          if (d.emitControlId && d.emitValue !== null && d.emitValue !== undefined) {
            p.inspectorCallbacks.onChange(
              (d.emitTargetId as string | null) ?? null,
              String(d.emitControlId),
              d.emitValue as InspectorControlValue,
              (d.emitCoalesceKey as string | null) ?? undefined,
            );
          }
          break;
        case 'inspectorEngine/ieControlReset':
          if (d.emitControlId) {
            p.inspectorCallbacks.onReset?.(
              (d.emitTargetId as string | null) ?? null,
              String(d.emitControlId),
            );
          }
          break;
        case 'inspectorEngine/ieControlLockToggled':
          if (d.emitControlId) {
            p.inspectorCallbacks.onToggleLock?.(
              (d.emitTargetId as string | null) ?? null,
              String(d.emitControlId),
              Boolean(d.emitNextLocked),
            );
          }
          break;
        case 'inspectorEngine/ieDragStateChanged':
          if (d.emitControlId) {
            p.inspectorCallbacks.onControlDragStateChange?.(
              String(d.emitControlId),
              Boolean(d.emitDragging),
            );
          }
          break;
        case 'inspectorEngine/ieJumpToSource':
          if (d.emitSourcePath) {
            p.inspectorCallbacks.onJumpToSource?.(
              String(d.emitSourcePath),
              (d.emitSourceComponent as string | null) ?? null,
            );
          }
          break;
      }
    });

    const panelHost = document.createElement('div');
    hostEl.appendChild(panelHost);

    const colorPickerLeafExtern = createColorPickerLeafExtern(() => ({
      onChange: (t, id, v, ck) => snap.inspectorCallbacks.onChange(t, id, v, ck),
      onControlDragStateChange: (id, dragging) =>
        snap.inspectorCallbacks.onControlDragStateChange?.(id, dragging),
      onSaveColorToken: (req) => snap.inspectorCallbacks.onSaveColorToken?.(req),
      colorTokenTargetLabel: snap.inspectorCallbacks.colorTokenTargetLabel,
    }));
    const mountInspExtern = (ctx: InspectorEngineContextHandle) =>
      createNestedMountExtern((el) =>
        mountInspectorEngineView(el, ctx, {
          scheduler,
          externs: { '@dotwork/ui/ColorPickerLeaf': colorPickerLeafExtern },
        }),
      );
    mounted = mountRightPanelView(panelHost, rpCtx, {
      scheduler,
      externs: {
        '@dotwork/ui/RightResizeGrip': createPanelResizeGripExtern('right', () => ({
          width: snap.width,
          minWidth: 240,
          maxWidth: 560,
          onResize: (w) => snap.onResize(w),
        })),
        '@dotwork/ui/StatesSlot': createNestedMountExtern((el) =>
          mountStatesSectionView(el, statesCtx, { scheduler }),
        ),
        '@dotwork/ui/InspectorEngine': mountInspExtern(inspDesignCtx),
        '@dotwork/ui/MultiSelectSlot': createNestedMountExtern((el) =>
          mountMultiSelectionView(el, multiCtx, { scheduler }),
        ),
        '@dotwork/ui/PcDesignSlot': createNestedMountExtern((el) =>
          mountPcPropertiesView(el, pcDesignCtx, { scheduler }),
        ),
        '@dotwork/ui/TransitionSlot': createNestedMountExtern((el) =>
          mountTransitionSectionView(el, transCtx, {
            scheduler,
            externs: { '@dotwork/ui/InspectorEngine': mountInspExtern(inspTransCtx) },
          }),
        ),
        '@dotwork/ui/PropsInspectorEngine': mountInspExtern(inspPropsCtx),
        '@dotwork/ui/PcPropsSlot': createNestedMountExtern((el) =>
          mountPcPropertiesView(el, pcPropsCtx, { scheduler }),
        ),
        '@dotwork/ui/TriggersSlot': createNestedMountExtern((el) =>
          mountTriggersPlaybackView(el, trigCtx, {
            scheduler,
            externs: { '@dotwork/ui/InspectorEngine': mountInspExtern(inspTrigCtx) },
          }),
        ),
        '@dotwork/ui/PinnedThreadSlot': createNestedMountExtern((el) =>
          mountThreadViewRoot(el, threadCtx, {
            scheduler,
            externs: {
              '@dotwork/ui/DoodlePreviewSvg': createDoodlePreviewSvgExtern(),
              '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
                () => snap.pinnedThread?.onUploadFile,
              ),
            },
          }),
        ),
        '@dotwork/ui/ChatThreadStream': createNestedMountExtern((el) =>
          mountChatThreadStreamView(el, chatStreamCtx, {
            scheduler,
            externs: {
              '@dotwork/ui/DoodlePreviewSvg': createDoodlePreviewSvgExtern(),
            },
          }),
        ),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
          () => snap.onUploadFile,
          () => snap.onAddAttachment,
        ),
        '@dotwork/ui/DesignPopoverSlot': createNestedMountExtern((el) =>
          mountDesignPopoverView(el, popCtx, {
            scheduler,
            externs: { '@dotwork/ui/InspectorEngine': mountInspExtern(inspPopCtx) },
          }),
        ),
        '@dotwork/ui/BelowPanelSlot': () => {
          const el = document.createElement('div');
          el.style.display = minimapProps.frames.length > 0 ? '' : 'none';
          minimapHost = el;
          const m = mountCanvasMinimapStandalone(el, {
            getProps: () => minimapProps,
            subscribe: (fn) => {
              minimapListeners.add(fn);
              return () => minimapListeners.delete(fn);
            },
          });
          minimapMount = m;
          return {
            root: el,
            update() {},
            destroy() {
              m.destroy();
              if (minimapMount === m) minimapMount = null;
              if (minimapHost === el) minimapHost = null;
              el.remove();
            },
          };
        },
      },
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (rpCtx.views.ui().lightboxOpen) {
        e.stopPropagation();
        rpCtx.in.closeLightboxClicked();
        return;
      }
      const ssUi = statesCtx.views.ui();
      if (ssUi.variantMenuOpen || ssUi.entityMenuOpen) {
        e.stopPropagation();
        statesCtx.in.closeMenusClicked();
        return;
      }
      if (rpCtx.views.ui().runSettingsOpen) {
        e.stopPropagation();
        rpCtx.in.closeRunSettingsClicked();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    unbindEsc = () => window.removeEventListener('keydown', onKeyDown, true);
  };


  const sync = () => {
    const st = studio.getState();
    const project = selectActiveProject(st);
    const historyActive = env.historyReel.isActive();
    const open = st.workspace.rightPanelOpen;
    const previewMode = st.workspace.previewMode;

    if (!project || previewMode || historyActive) {
      if (mode !== 'hidden') {
        teardownAll();
        mode = 'hidden';
      }
      return;
    }

    if (!open) {
      if (mode !== 'collapsed') {
        mountCollapsed();
        mode = 'collapsed';
      }
      updateMinimap();
      return;
    }

    if (mode !== 'open') {
      mountOpen();
      mode = 'open';
    }
    if (!rp || !states || !multi || !trans || !trig || !pop || !thread) return;

    const nextSnap = buildRightPanelSnapshot(env);
    if (!nextSnap) return;
    snap = nextSnap;
    slotRev += 1;

    rp.in.synced({
      width: Math.round(snap.width || 300),
      activeTab: snap.activeTab,
      hideChat: Boolean(snap.hideChat),
      scopeTitle: snap.scopeTitle,
      canStepBack: snap.canStepBack,
      diagnostics: snap.diagnostics,
      designSections: snap.designSections,
      propertiesSections: snap.propertiesSections,
      hasStatesSection: Boolean(snap.statesConfig),
      hasMultiSelect: Boolean(snap.multiSelectConfig),
      hasPcDesignOrFooter: Boolean(snap.styleMixinData || snap.pcDesignData || snap.pageOverview),
      hasTransitionSection: Boolean(snap.transitionConfig && snap.transitionConfig.sections.length > 0),
      hasPcPropsFooter: Boolean(snap.pcPropsData),
      hasTriggersSection: Boolean(snap.triggersConfig),
      hasDesignPopover: Boolean(snap.popoverConfig),
      hasPinnedThread: Boolean(snap.pinnedThread),
      messageCount: snap.messages.length,
      pendingAttachments: snap.pendingAttachments,
      liveAgentSteps: snap.liveAgentSteps ?? [],
      workingPhase: snap.workingPhase,
      agentBusy: Boolean(snap.agentBusy),
      queuedMessages: snap.queuedMessages ?? [],
      activeSwarm: snap.activeSwarm ?? null,
      runSettings: snap.runSettings ?? null,
      availableModels: snap.availableModels ?? [],
      responderMode: snap.responderMode ?? null,
      responderStatusLabel: snap.responderStatusLabel ?? null,
      typingLabels: snap.typingLabels ?? [],
      seenBy: snap.seenBy ?? [],
      selectedLayerLabel: snap.selectedLayerLabel ?? null,
      doodleStrokeCount: snap.doodleStrokeCount ?? 0,
      doodlesDimmed: Boolean(snap.doodlesDimmed),
      canSendFeedback: Boolean(snap.onSendFeedback),
      slotRev,
    });

    if (snap.statesConfig) {
      const s = snap.statesConfig;
      states.in.synced({
        isEntityScope: Boolean(s.isEntityScope),
        scopeLabel: s.scopeLabel ?? null,
        instanceCompName: s.instanceComponent?.name ?? null,
        instanceCompFile: s.instanceComponent?.file ?? null,
        instanceCompPropCount: s.instanceComponent?.propCount ?? 0,
        instanceCompVariantCount: s.instanceComponent?.variantCount ?? 0,
        entityStates: s.entityStates
          ? {
              title: s.entityStates.title,
              scopeLabel: s.entityStates.scopeLabel,
              activeValue: s.entityStates.activeValue,
              options: s.entityStates.options,
            }
          : null,
        previewEnv: s.previewEnv
          ? {
              activeDocVariants: s.previewEnv.activeDocVariants,
              hasDarkVariant: s.previewEnv.hasDarkVariant,
              pageVariants: s.previewEnv.pageVariants,
              accentVariants: s.previewEnv.accentVariants,
              previewViewportWidth: s.previewEnv.previewViewportWidth,
            }
          : null,
        variants: s.variants,
        variantCombos: s.variantCombos ?? [],
        supportsExplore: Boolean(s.supportsExplore),
        supportsSave: Boolean(s.supportsSave),
        supportsMultiSurface: Boolean(s.supportsMultiSurface),
        canRenameVariant: Boolean(s.onRenameVariant),
        canResetVariants: Boolean(s.onResetVariants),
        canRemoveCombo: Boolean(s.onRemoveVariantCombo),
        activePopover: s.activePopover,
      });
    }

    if (snap.multiSelectConfig) {
      const m = snap.multiSelectConfig;
      multi.in.synced({
        items: m.items,
        hideChat: Boolean(m.hideChat),
        duplicateCount: m.duplicateCount,
        deleteCount: m.deleteCount,
        skippedCount: m.skippedCount,
        canDuplicate: Boolean(m.onDuplicate),
        canDelete: Boolean(m.onDelete),
      });
    }

    if (snap.transitionConfig) {
      trans.in.synced({
        title: snap.transitionConfig.title || 'Transition',
        summary: snap.transitionConfig.summary ?? null,
        sections: snap.transitionConfig.sections,
        defaultOpen: Boolean(snap.transitionConfig.defaultOpen),
      });
    }

    if (snap.triggersConfig) {
      trig.in.synced({
        stateSections: snap.triggersConfig.stateSections,
        drivers: snap.triggersConfig.drivers,
        cues: snap.triggersConfig.cues,
        crossingFlash: Boolean(snap.triggersConfig.crossingFlash),
        flashedCueId: snap.triggersConfig.flashedCueId ?? null,
        defaultOpen: true,
      });
    }

    if (snap.popoverConfig) {
      pop.in.synced({
        kind: snap.popoverConfig.kind,
        playtest: snap.popoverConfig.playtest,
        rollMode: snap.popoverConfig.rollMode,
        morphAlpha: snap.popoverConfig.morphAlpha,
        transitionSections: snap.popoverConfig.transitionSections,
        transitionTitle: snap.popoverConfig.transitionTitle ?? null,
      });
    }

    if (snap.pinnedThread) {
      const pt = snap.pinnedThread;
      const tbc = snap.threadBlockCallbacks;
      thread.in.synced({
        variant: 'panel',
        threadId: pt.threadId,
        rootText: pt.rootText,
        rootAuthorName: pt.rootAuthorName ?? 'You',
        entries: pt.entries,
        activePeers: pt.activePeers,
        claimedBy: pt.claimedBy ?? null,
        workingLabel: pt.workingLabel ?? null,
        resolved: pt.resolved,
        seenBy: pt.seenBy,
        canUploadFile: Boolean(pt.onUploadFile),
        canToggleResolve: true,
        canCancelActive: Boolean(pt.onCancelActive),
        canRevertTx: Boolean(pt.onRevertTx),
        canQuickReply: true,
        blobUrlTemplate: tbc?.resolveBlobUrl ? tbc.resolveBlobUrl('__SHA__') : '',
        canAnswerPrompt: Boolean(tbc?.onAnswerPrompt),
        canSelectGallery: Boolean(tbc?.onSelectGallery),
        canReact: Boolean(tbc?.onReact),
      });
    }

    if (chatStream) {
      const tbc = snap.threadBlockCallbacks;
      chatStream.in.synced({
        messages: snap.messages,
        projectSources: snap.projectSources ?? [],
        liveProposalItems: snap.liveOptions?.items ?? [],
        liveProposalActiveId: snap.liveOptions?.activeId ?? null,
        canUndoEdit: Boolean(snap.canUndoEdit),
        doodleStrokeCount: snap.doodleStrokeCount ?? 0,
        hasPinResolve: Boolean(snap.pinResolveAction),
        pinResolved: Boolean(snap.pinResolveAction?.resolved),
        pinClaimedBy: snap.pinResolveAction?.claimedBy ?? null,
        blobUrlTemplate: tbc?.resolveBlobUrl ? tbc.resolveBlobUrl('__SHA__') : '',
        canAnswerPrompt: Boolean(tbc?.onAnswerPrompt),
        canSelectGallery: Boolean(tbc?.onSelectGallery),
        canReact: Boolean(tbc?.onReact),
        canOpenLightbox: true,
        canClearDoodles: Boolean(snap.onClearDoodles),
        canUndoAction: Boolean(snap.onUndoEdit),
      });
    }

    if (pcDesign) {
      const pcCbs = snap.pcCallbacks;
      const mxCbs = snap.styleMixinCallbacks;
      const isMixin = Boolean(snap.styleMixinData && mxCbs);
      pcDesign.in.synced({
        slotKind: 'design',
        pcData: snap.pcDesignData ?? null,
        styleMixin: snap.styleMixinData ?? null,
        pageOverview: snap.pageOverview ?? null,
        canOverrideSlot: Boolean(pcCbs?.onOverrideSlot),
        canResetSlot: Boolean(pcCbs?.onResetSlot),
        canRenameNode: Boolean(pcCbs?.onRenameNode),
        canSetModes: Boolean(pcCbs?.onSetModes),
        canSetFrameBounds: Boolean(pcCbs?.onSetFrameBounds),
        canSetTextValue: Boolean(pcCbs?.onSetTextValue),
        canSetStyleDecl: Boolean(isMixin ? mxCbs?.onSetDecl : pcCbs?.onSetStyleDecl),
        canRemoveStyleDecl: Boolean(isMixin ? mxCbs?.onRemoveDecl : pcCbs?.onRemoveStyleDecl),
        canSetPseudoStyleDecl: Boolean(isMixin ? mxCbs?.onSetPseudoDecl : pcCbs?.onSetPseudoStyleDecl),
        canRemovePseudoStyleDecl: Boolean(
          isMixin ? mxCbs?.onRemovePseudoDecl : pcCbs?.onRemovePseudoStyleDecl,
        ),
        canSetGlobalStyleDecl: Boolean(isMixin ? mxCbs?.onSetGlobalDecl : pcCbs?.onSetGlobalStyleDecl),
        canRemoveGlobalStyleDecl: Boolean(
          isMixin ? mxCbs?.onRemoveGlobalDecl : pcCbs?.onRemoveGlobalStyleDecl,
        ),
        canSetAttr: Boolean(pcCbs?.onSetAttr),
        canRemoveAttr: Boolean(pcCbs?.onRemoveAttr),
        canJumpToSource: Boolean(pcCbs?.onJumpToSource),
        canActivateVariant: Boolean(pcCbs?.onActivateVariant),
      });
    }

    if (pcProps) {
      const pcCbs = snap.pcCallbacks;
      pcProps.in.synced({
        slotKind: 'properties',
        pcData: snap.pcPropsData ?? null,
        styleMixin: null,
        pageOverview: null,
        canOverrideSlot: Boolean(pcCbs?.onOverrideSlot),
        canResetSlot: Boolean(pcCbs?.onResetSlot),
        canRenameNode: Boolean(pcCbs?.onRenameNode),
        canSetModes: Boolean(pcCbs?.onSetModes),
        canSetFrameBounds: Boolean(pcCbs?.onSetFrameBounds),
        canSetTextValue: Boolean(pcCbs?.onSetTextValue),
        canSetStyleDecl: Boolean(pcCbs?.onSetStyleDecl),
        canRemoveStyleDecl: Boolean(pcCbs?.onRemoveStyleDecl),
        canSetPseudoStyleDecl: Boolean(pcCbs?.onSetPseudoStyleDecl),
        canRemovePseudoStyleDecl: Boolean(pcCbs?.onRemovePseudoStyleDecl),
        canSetGlobalStyleDecl: Boolean(pcCbs?.onSetGlobalStyleDecl),
        canRemoveGlobalStyleDecl: Boolean(pcCbs?.onRemoveGlobalStyleDecl),
        canSetAttr: Boolean(pcCbs?.onSetAttr),
        canRemoveAttr: Boolean(pcCbs?.onRemoveAttr),
        canJumpToSource: Boolean(pcCbs?.onJumpToSource),
        canActivateVariant: Boolean(pcCbs?.onActivateVariant),
      });
    }

    const canReset = Boolean(snap.inspectorCallbacks.onReset);
    const canToggleLock = Boolean(snap.inspectorCallbacks.onToggleLock);
    const canJumpToSource = Boolean(snap.inspectorCallbacks.onJumpToSource);
    inspDesign?.in.synced({
      sections: snap.designSections,
      canReset,
      canToggleLock,
      canJumpToSource,
    });
    inspProps?.in.synced({
      sections: snap.propertiesSections,
      canReset,
      canToggleLock,
      canJumpToSource,
    });
    inspTrans?.in.synced({
      sections: snap.transitionConfig?.sections ?? EMPTY_INSPECTOR_SECTIONS,
      canReset,
      canToggleLock,
      canJumpToSource,
    });
    inspTrig?.in.synced({
      sections: snap.triggersConfig?.stateSections ?? EMPTY_INSPECTOR_SECTIONS,
      canReset,
      canToggleLock,
      canJumpToSource,
    });
    inspPop?.in.synced({
      sections: snap.popoverConfig?.transitionSections ?? EMPTY_INSPECTOR_SECTIONS,
      canReset,
      canToggleLock,
      canJumpToSource,
    });

    updateMinimap();
  };

  return {
    sync,
    syncMinimap() {
      if (mode === 'hidden') return;
      updateMinimap();
    },
    dispose() {
      teardownAll();
      mode = 'hidden';
    },
  };
}

