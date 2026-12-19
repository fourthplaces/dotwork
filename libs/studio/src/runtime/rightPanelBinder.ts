// Pure zero-React Right Panel binder (`mountRightPanelView` + nested Metal sections +
// pure Wall-25b externs + CanvasMinimap).

import type {
  InspectorControlValue,
  InspectorSection,
  PlaytestStateSnapshot,
  Point,
  RollMode,
  VariantComboItem,
  VariantItem,
} from '@dotwork/stage-protocol';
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
  type ActiveSwarmView,
  type CanvasMinimapFrame,
  type CanvasMinimapProps,
  type ChatAgentStepItem,
  type ChatAttachmentItem,
  type EntityStatesScope,
  type InspectorViewCallbacks,
  type LiveChatOptionsProps,
  type MultiSelectionItem,
  type PageOverviewData,
  type PcInspectorAttrItem,
  type PcInspectorGlobalStyleGroup,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorStyleItem,
  type PcInspectorUsedByItem,
  type PcPropertiesPanelCallbacks,
  type PcPropertiesPanelData,
  type PcStyleMixinInspectorCallbacks,
  type PcStyleMixinInspectorData,
  type PcTargetSibling,
  type PlaybackCueItem,
  type PlaybackDriverItem,
  type PreviewEnvProps,
  type ProjectSourceChip,
  type QueuedMessageItem,
  type SwarmModelOptionView,
  type SwarmRunSettingsView,
  type ThreadBlockActionCallbacks,
  type ThreadMessage,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
} from '@dotwork/ui/metal';
import { enterComponentWorkshop, toVariantIdentifier } from '../app/componentWorkshop.ts';
import { getEngineCapabilities } from '../app/inspector.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectActiveScope,
  selectActiveVariantCombo,
  selectCanUndo,
  selectEntityRows,
  selectInspectorSections,
  selectMultiSelectedItems,
  selectNodeDisplayLabel,
  selectScopedNotes,
} from '../app/selectors.ts';
import {
  classifyPcOrigin,
  formatPcRawValue,
  formatPcValue,
  parseRawToPcExpr,
} from '../domains/inspector/pcExprFormat.ts';
import type { ResponderMode } from '../domains/designer/state.ts';
import {
  buildControlProvenanceFromReconciled,
  reconcileProperty,
} from '../domains/stage/propResolution.ts';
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
import { summarizeVariationChanges } from '../session/agentUi.ts';
import { resolveEditableBatchPcTargets } from '../session/pcActions.ts';
import { resolveCanonicalColorTokenTarget } from '../session/pcColorTokens.ts';
import { extractColorTokenSwatches } from '../session/pcExpr.ts';
import { bareComponentName, resolvePcNodeByRuntimeId } from '../session/pcLayerTree.ts';
import { isDomSurfaceProject } from '../session/peerSelection.ts';
import {
  filterDoodleStrokesForDoc,
  type PcDiagnosticItem,
  type PcEvaluatedValue,
  type PcExpr,
} from '../session/types.ts';
import type { StudioBinder, StudioMountEnv } from './studioBindingsTypes.ts';

const EMPTY_INSPECTOR_SECTIONS: InspectorSection[] = [];
const EMPTY_DIAGNOSTICS: PcDiagnosticItem[] = [];
const EMPTY_MESSAGES: ThreadMessage[] = [];
const EMPTY_ATTACHMENTS: ChatAttachmentItem[] = [];
const NOOP_INSPECTOR_CHANGE = () => {};

interface RightPanelStatesConfig {
  isEntityScope?: boolean;
  scopeLabel?: string | null;
  instanceComponent?: {
    name: string;
    file?: string | null;
    propCount?: number;
    variantCount?: number;
    onGoToComponent: () => void;
  } | null;
  entityStates?: EntityStatesScope | null;
  previewEnv?: PreviewEnvProps | null;
  variants: VariantItem[];
  variantCombos?: VariantComboItem[];
  supportsExplore?: boolean;
  supportsSave?: boolean;
  supportsMultiSurface?: boolean;
  activePopover: 'explore' | 'transition' | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  onToggleVariant?: (variantId: string, active: boolean, group?: string | null) => void;
  onSelectVariantCombo?: (variantIds: string[]) => void;
  onRemoveVariantCombo?: (comboId: string) => void;
  onResetVariants?: () => void;
  onSaveCurrentVariant: (label?: string) => void;
  onRenameVariant?: (variantId: string, label: string) => void;
  onRemoveVariant: (variantId: string) => void;
  onOpenVariantAsCanvas: (variantId: string) => void;
}

interface RightPanelMultiSelectConfig {
  items: MultiSelectionItem[];
  hideChat?: boolean;
  duplicateCount: number;
  deleteCount: number;
  skippedCount: number;
  onClear: () => void;
  onSoloSelect: (id: string) => void;
  onRemoveItem: (id: string) => void;
  onAskAi: () => void;
  onDuplicate?: () => void;
  onDelete?: () => void;
}

interface RightPanelTransitionConfig {
  title?: string;
  summary?: string | null;
  sections: InspectorSection[];
  defaultOpen?: boolean;
}

interface RightPanelTriggersConfig {
  stateSections: InspectorSection[];
  drivers: PlaybackDriverItem[];
  cues: PlaybackCueItem[];
  crossingFlash?: boolean;
  flashedCueId?: string | null;
  onDriverChange: (driverId: string, value: number) => void;
  onFireCue: (cueId: string) => void;
}

interface RightPanelPopoverConfig {
  kind: 'explore' | 'transition';
  playtest: PlaytestStateSnapshot | null;
  rollMode: RollMode;
  morphAlpha: number;
  transitionSections: InspectorSection[];
  transitionTitle?: string;
  onClose: () => void;
  onChangeRollMode: (mode: RollMode) => void;
  onRoll: () => void;
  onSweep: (count: number, explore: boolean) => void;
  onPreviewCandidate: (candidateId: string | null) => void;
  onApplyCandidate: (candidateId: string, subset?: string[]) => void;
  onPromoteCandidate: (candidateId: string, label?: string) => void;
  onMorphCandidates: (fromId: string, toId: string, t: number) => void;
  onSaveCurrentVariant: (label?: string) => void;
}

interface RightPanelPinnedThreadConfig {
  threadId: string;
  title: string;
  rootText: string;
  rootAuthorName?: string;
  resolved: boolean;
  claimedBy?: string | null;
  entries: ThreadViewEntry[];
  activePeers: ThreadViewActivePeer[];
  workingLabel?: string | null;
  seenBy: string[];
  onReply: (text: string) => void;
  onTypingChange?: (typing: boolean) => void;
  onToggleResolve: () => void;
  onCancelActive?: () => void;
  onRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onUploadFile?: (file: File) => void;
}

interface RightPanelSnapshot {
  width: number;
  onResize: (width: number) => void;
  activeTab: RightPanelTab;
  hideChat?: boolean;
  scopeTitle: string;
  canStepBack: boolean;
  onSelectTab: (tab: RightPanelTab) => void;
  onToggleOpen: () => void;
  onStepBack: () => void;

  diagnostics: PcDiagnosticItem[];
  designSections: InspectorSection[];
  propertiesSections: InspectorSection[];
  inspectorCallbacks: InspectorViewCallbacks;

  statesConfig?: RightPanelStatesConfig | null;
  multiSelectConfig?: RightPanelMultiSelectConfig | null;
  transitionConfig?: RightPanelTransitionConfig | null;
  triggersConfig?: RightPanelTriggersConfig | null;
  popoverConfig?: RightPanelPopoverConfig | null;

  pcDesignData?: PcPropertiesPanelData | null;
  pcPropsData?: PcPropertiesPanelData | null;
  pcCallbacks?: PcPropertiesPanelCallbacks;
  styleMixinData?: PcStyleMixinInspectorData | null;
  styleMixinCallbacks?: PcStyleMixinInspectorCallbacks;
  pageOverview?: PageOverviewData | null;
  onFitAll?: () => void;
  onSelectArtboard?: (id: string) => void;

  messages: ThreadMessage[];
  pinnedThread?: RightPanelPinnedThreadConfig | null;
  projectSources?: ProjectSourceChip[];
  liveOptions?: LiveChatOptionsProps | null;
  pendingAttachments: ChatAttachmentItem[];
  liveAgentSteps?: ChatAgentStepItem[];
  workingPhase: 'drafting' | 'watching' | 'refining' | null;
  agentBusy?: boolean;
  queuedMessages?: QueuedMessageItem[];
  activeSwarm?: ActiveSwarmView | null;
  runSettings?: SwarmRunSettingsView;
  availableModels?: SwarmModelOptionView[];
  responderMode?: ResponderMode;
  responderStatusLabel?: string;
  typingLabels?: string[];
  seenBy?: string[];
  selectedLayerLabel?: string | null;
  doodleStrokeCount?: number;
  doodlesDimmed?: boolean;
  canUndoEdit?: boolean;
  pinResolveAction?: { resolved: boolean; claimedBy?: string | null; onToggle: () => void } | null;

  threadBlockCallbacks?: ThreadBlockActionCallbacks;
  onSendMessage?: (text: string) => void;
  onQueueMessage?: (text: string) => void;
  onRemoveQueuedMessage?: (id: string) => void;
  onSteerQueuedMessage?: (id: string) => void;
  onCancelTurn?: () => void;
  onCancelSwarmWorker?: (runId: string, workerId: string) => void;
  onUpdateRunSettings?: (patch: Partial<SwarmRunSettingsView>) => void;
  onSelectResponderMode?: (mode: ResponderMode) => void;
  onRemoveAttachment?: (id: string) => void;
  onAddAttachment?: (file: { name: string; url: string; kind: string }) => void;
  onUploadFile?: (file: File) => void;
  onClearSelectedLayer?: () => void;
  onClearDoodles?: () => void;
  onToggleDoodlesDimmed?: () => void;
  onUndoEdit?: () => void;
  onPickChoice?: (choiceId: string) => void;
  onSendFeedback?: StudioMountEnv['onSendFeedback'];
}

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

  const buildSnapshot = (): RightPanelSnapshot | null => {
    const st = studio.getState();
    const project = selectActiveProject(st);
    const scope = selectActiveScope(st);
    if (!project || !scope) return null;

    const hideChat = env.getHideChat();
    const rawTab = st.workspace.rightPanelTab;
    const activeTab: RightPanelTab = hideChat && rawTab === 'chat' ? 'design' : rawTab;
    const width = st.workspace.rightPanelWidth;
    const selectedEntityId = st.selection.entityId;
    const selectedEntityIds = st.selection.entityIds;
    const isMultiSelect = selectedEntityIds.length > 1;
    const selectedDisplayLabel = selectNodeDisplayLabel(st, selectedEntityId);
    const scopeTitle =
      scope.kind === 'pin'
        ? scope.entityName
          ? `Pin · ${scope.entityName}`
          : 'Pin'
        : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
          ? scope.entity.name
          : selectedDisplayLabel ?? scope.project.title;
    const targetEntityId =
      scope.kind === 'pin'
        ? scope.pin.entityId ?? null
        : scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity'
          ? scope.entity.id
          : null;

    if (activeTab === 'chat') {
      const activeBranch = selectActiveBranch(st);
      const notes = selectScopedNotes(st);
      const syncedNotes = notes.map((n) =>
        n.isSeed
          ? {
              ...n,
              replies: n.replies.map((r) =>
                r.choices?.length
                  ? {
                      ...r,
                      selectedChoiceId: r.choices.some((c) => c.id === activeBranch.id)
                        ? activeBranch.id
                        : r.selectedChoiceId,
                    }
                  : r,
              ),
            }
          : n,
      );
      const pinId = scope.kind === 'pin' ? scope.pin.id : null;
      const designerUi = studio.contexts.designer.views.ui();
      const turn = designerUi.turn;
      const collaborators = st.session.collaborators;
      const readCursorsByThread = st.session.readCursorsByThread;

      const liveOptions: LiveChatOptionsProps | null =
        st.session.staging.proposals.length > 0
          ? {
              items: st.session.staging.proposals.map((p) => ({
                id: p.id,
                label: p.label,
                rationale: p.rationale,
                badges: summarizeVariationChanges(p),
              })),
              activeId: st.session.staging.previewingId ?? null,
              onToggle: (id) => env.onPreviewVariation(id),
              onKeep: (id) => {
                const kept = st.session.staging.proposals.find((p) => p.id === id);
                env.onKeepVariation(id, kept?.label ?? id);
              },
              onDismiss: () => env.onDismissVariations(),
            }
          : null;

      const pinnedThread: RightPanelPinnedThreadConfig | null =
        scope.kind === 'pin'
          ? (() => {
              const pin = scope.pin;
              const activePeers: ThreadViewActivePeer[] = (pin.activeParticipants ?? []).map(
                (p) => ({
                  id: p.sessionId,
                  name: p.name,
                  color: p.color,
                  status: p.status,
                  label: p.label ?? null,
                }),
              );
              const entries: ThreadViewEntry[] = (pin.replies ?? []).map((r) => ({
                id: r.id,
                author: r.author,
                authorName: r.authorName ?? (r.author === 'user' ? 'You' : 'Designer'),
                kind: r.kind ?? 'message',
                text: r.text,
                rev: r.rev ?? null,
                txId: r.txId ?? null,
                txGroupId: r.txGroupId ?? null,
                streaming: r.streaming,
                step: r.step
                  ? {
                      id: r.id,
                      action: r.step.action,
                      summary: r.step.summary,
                      detail: r.step.detail ?? null,
                      status: r.step.status,
                    }
                  : null,
                quickReplies: r.quickReplies?.map((q) => ({ label: q.label, prompt: q.prompt })),
                attachments: r.attachments,
                blocks: r.blocks,
                reactions: r.reactions,
              }));
              const workingLabel =
                activePeers[0]?.label ??
                activePeers[0]?.status ??
                (turn?.pinId === pin.id
                  ? turn.phase === 'watching'
                    ? 'Watching…'
                    : 'Working…'
                  : null);
              return {
                threadId: pin.id,
                title: pin.text,
                rootText: pin.text,
                rootAuthorName: 'You',
                resolved: Boolean(pin.resolved),
                claimedBy: pin.activeClaim?.holder ?? null,
                entries,
                activePeers,
                workingLabel,
                seenBy: Object.keys(readCursorsByThread[pin.id] ?? {})
                  .map(
                    (pid) =>
                      collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
                  )
                  .filter((n): n is string => Boolean(n)),
                onReply: (text) =>
                  studio.actions.submitMessage({
                    projectId: project.id,
                    text,
                    isRule: false,
                    entityId: targetEntityId,
                    pinId: pin.id,
                    attachments: [],
                  }),
                onTypingChange: (typing) =>
                  studio.contexts.notes.in.typingChanged({ threadId: pin.id, typing }),
                onToggleResolve: () => studio.actions.resolvePin(pin.id, !pin.resolved),
                onCancelActive: () => {
                  studio.actions.cancelTurn();
                  studio.actions.cancelPin(pin.id);
                },
                onRevertTx: (txId, txGroupId) => studio.actions.revertPin(txId, txGroupId),
                onUploadFile: (file) =>
                  studio.contexts.notes.in.threadUploadRequested({ threadId: pin.id, file }),
              };
            })()
          : null;

      const responderMode = designerUi.responderMode;
      const liveAgent = collaborators.find((c) => c.kind === 'agent');
      const responderStatusLabel =
        responderMode === 'built-in'
          ? designerUi.ready
            ? 'Built-in Fast · ready'
            : 'Built-in Fast · offline'
          : responderMode === 'external-agent'
            ? liveAgent
              ? `${liveAgent.name} · live-push`
              : 'External Agent · queued in Room'
            : responderMode === 'room-only'
              ? 'Room Thread · note only'
              : liveAgent
                ? `Auto → ${liveAgent.name} · live-push`
                : designerUi.ready
                  ? 'Auto → Built-in Fast'
                  : 'Auto → Room · queued';

      return {
        width,
        onResize: (nextWidth) =>
          studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth }),
        activeTab: 'chat',
        hideChat,
        scopeTitle: isMultiSelect ? `${selectedEntityIds.length} items selected` : scopeTitle,
        canStepBack: isMultiSelect || scope.kind !== 'project',
        onSelectTab: (tab) => studio.contexts.studioShell.in.rightTabSelected({ tab }),
        onToggleOpen: () => studio.contexts.studioShell.in.panelToggled({ side: 'right' }),
        onStepBack: () => studio.contexts.selection.in.unwindRequested(),
        diagnostics: st.stage.pcDiagnostics,
        designSections: EMPTY_INSPECTOR_SECTIONS,
        propertiesSections: EMPTY_INSPECTOR_SECTIONS,
        inspectorCallbacks: { onChange: NOOP_INSPECTOR_CHANGE },
        messages: syncedNotes,
        pinnedThread,
        typingLabels: collaborators
          .filter((c) => c.typingThreadId === (pinId ?? 'main'))
          .map((c) => `${c.name} is typing…`),
        seenBy: Object.keys(readCursorsByThread[pinId ?? 'main'] ?? {})
          .map(
            (pid) =>
              collaborators.find((c) => c.id === pid || c.principalId === pid)?.name ?? null,
          )
          .filter((n): n is string => Boolean(n)),
        onUploadFile: (file) =>
          studio.contexts.notes.in.threadUploadRequested({ threadId: pinId ?? 'main', file }),
        doodleStrokeCount: filterDoodleStrokesForDoc(
          st.session.doodleStrokes,
          st.session.activePcPath,
        ).length,
        doodlesDimmed: st.session.doodlesDimmed,
        selectedLayerLabel: isMultiSelect
          ? `${selectedEntityIds.length} items selected`
          : scope.kind === 'selectedEntity' || scope.kind === 'focusedEntity'
            ? scopeTitle
            : selectedDisplayLabel,
        onClearSelectedLayer: () => studio.actions.selectEntity(null),
        onClearDoodles: () => studio.actions.clearDoodle(),
        onToggleDoodlesDimmed: () =>
          studio.contexts.session.in.doodlesDimmedToggled({ dimmed: null }),
        canUndoEdit: selectCanUndo(st),
        onUndoEdit: () => studio.actions.undo(),
        threadBlockCallbacks: {
          resolveBlobUrl: env.resolveBlobUrl,
          onAnswerPrompt: (entryId, promptId, answer) =>
            studio.contexts.notes.in.promptAnswerRequested({
              entryId,
              promptId,
              selectedIds: answer.selectedIds ?? null,
              value: answer.value ?? null,
              note: answer.note ?? null,
            }),
          onSelectGallery: (entryId, galleryId, itemId) =>
            studio.contexts.notes.in.gallerySelectRequested({ entryId, galleryId, itemId }),
          onReact: (entryId, emoji) =>
            studio.contexts.notes.in.entryReactRequested({ entryId, emoji }),
        },
        pendingAttachments: st.notes.attachments,
        projectSources: st.stage.sessionSources,
        liveOptions,
        liveAgentSteps: st.session.liveAgentSteps,
        onSendFeedback: env.onSendFeedback,
        workingPhase: turn?.phase ?? null,
        agentBusy:
          Boolean(turn) ||
          collaborators.some(
            (c) =>
              c.kind === 'agent' &&
              (c.activity?.status === 'thinking' || c.activity?.status === 'proposing'),
          ),
        queuedMessages: designerUi.queuedMessages
          .filter((m) => m.projectId === project.id && m.pinId === pinId)
          .map((m) => ({ id: m.id, text: m.text, attachmentCount: m.attachments.length })),
        onQueueMessage: (text) =>
          studio.actions.queueMessage({
            projectId: project.id,
            entityId: targetEntityId,
            pinId,
            text,
            attachments: st.notes.attachments,
          }),
        onRemoveQueuedMessage: (queueId) =>
          studio.contexts.designer.in.queuedMessageRemoved({ id: queueId }),
        onSteerQueuedMessage: (queueId) => {
          const item = designerUi.queuedMessages.find((m) => m.id === queueId);
          if (!item) return;
          studio.actions.steerQueuedMessage({
            queueId,
            projectId: item.projectId,
            entityId: item.entityId,
            pinId: item.pinId,
            text: item.text,
            attachments: item.attachments,
          });
        },
        onCancelTurn: () => studio.actions.cancelTurn(),
        activeSwarm: st.session.activeSwarm,
        onCancelSwarmWorker: (runId, workerId) =>
          studio.contexts.designer.in.swarmWorkerCancelled({ runId, workerId }),
        runSettings: designerUi.runSettings,
        availableModels: [...designerUi.availableModels],
        onUpdateRunSettings: (patch) => studio.contexts.designer.in.runSettingsPatched({ patch }),
        responderMode,
        responderStatusLabel,
        onSelectResponderMode: (m) =>
          studio.contexts.designer.in.responderModeChanged({ mode: m }),
        pinResolveAction:
          scope.kind === 'pin'
            ? {
                resolved: Boolean(scope.pin.resolved),
                claimedBy: scope.pin.activeClaim?.holder ?? null,
                onToggle: () => studio.actions.resolvePin(scope.pin.id, !scope.pin.resolved),
              }
            : null,
        onSendMessage: (text) =>
          studio.actions.submitMessage({
            projectId: project.id,
            text,
            isRule: false,
            entityId: targetEntityId,
            pinId,
            attachments: st.notes.attachments,
          }),
        onRemoveAttachment: (attachmentId) =>
          studio.contexts.notes.in.attachmentRemoved({ attachmentId }),
        onAddAttachment: (file) =>
          studio.contexts.notes.in.attachmentAdded({
            id: `att-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
            name: file.name,
            url: file.url,
            kind: file.kind ?? null,
          }),
        onPickChoice: (choiceId) => {
          for (const note of notes) {
            for (const reply of note.replies) {
              const choice = reply.choices?.find((c) => c.id === choiceId);
              if (choice) {
                studio.actions.pickVariation({
                  noteId: note.id,
                  replyId: reply.id,
                  choiceId,
                  choiceLabel: choice.label,
                  choiceUrl: choice.url,
                });
                return;
              }
            }
          }
        },
      };
    }

    // Design / Properties Inspector tab
    const designPopover = studio.contexts.studioShell.views.ui().designPopover;
    const inspectorSections = selectInspectorSections(st);
    const activeSceneIndex = st.stage.sceneIndex;
    const multiSelectedItems = selectMultiSelectedItems(st);
    const playtest = st.stage.playtest;
    const rollMode = st.stage.rollMode;
    const lastCueFlash = st.stage.lastCueFlash;
    const morphAlpha = st.stage.morphAlpha;
    const pcInspectedNode = st.stage.pcInspectedNode;
    const computedByVirtId = st.stage.computedByVirtId;
    const computedSelectionRev = st.stage.computedSelectionRev;
    const selectedStyleMixin = st.stage.selectedStyleMixin;
    const pcInspectedStyleMixin = st.stage.pcInspectedStyleMixin;
    const pcInterface = st.stage.pcInterface;
    const pcTree = st.session.pcTree;
    const pcPages = st.session.pcPages;
    const stageRects = st.stage.rects;
    const activeDocVariants = st.stage.activeDocVariants;
    const previewViewportWidth = st.stage.previewViewportWidth;
    const pcDiagnostics = st.stage.pcDiagnostics;
    const entityRows = selectEntityRows(st);
    const topScope =
      st.selection.scopeStack.length > 1
        ? st.selection.scopeStack[st.selection.scopeStack.length - 1]!
        : null;
    const activeCompScope = topScope && topScope.kind === 'component' ? topScope : null;
    const variantComboForEdit = selectActiveVariantCombo(st);

    const activePcNode = selectedEntityId ? pcInspectedNode : null;
    const pcIsReadOnly = Boolean(activePcNode?.isReadOnly);
    const pcIsFallbackPreview = Boolean(activePcNode?.isFallbackPreview);
    const canOverrideShadowChild = Boolean(
      activePcNode?.ownerInstanceSourceId && !pcIsFallbackPreview,
    );
    const pcStyleIsReadOnly = pcIsReadOnly && !canOverrideShadowChild;
    const inspectedComputed = activePcNode
      ? (computedByVirtId[activePcNode.virtId] ??
          (activePcNode.sourceId ? computedByVirtId[activePcNode.sourceId] : undefined) ??
          null)
      : null;

    const lookupStack = (prop: string) => {
      const stacks = activePcNode?.propertyStacks;
      if (!stacks) return null;
      if (stacks[prop]) return stacks[prop];
      const kebab = prop.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
      return stacks[kebab] ?? null;
    };

    const pcStyles: PcInspectorStyleItem[] = activePcNode
      ? Object.entries(activePcNode.styles ?? {}).map(([property, val]) => {
          const cls = classifyPcOrigin(val);
          const displayValue = formatPcValue(val, property);
          const stack = lookupStack(property);
          const provenanceDetail = stack
            ? buildControlProvenanceFromReconciled(
                reconcileProperty({
                  propKey: property,
                  tag: activePcNode.tag,
                  stack,
                  allStacks: activePcNode.propertyStacks,
                  authored: val,
                  computed: inspectedComputed,
                  expectedNodeId: activePcNode.virtId,
                  expectedRevision: activePcNode.revision,
                  expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
                  editable: !pcStyleIsReadOnly,
                }),
              )
            : null;
          return {
            property,
            displayValue,
            originKind: cls.kind,
            originSummary: cls.summary,
            removable:
              !pcStyleIsReadOnly &&
              (val.origin.kind === 'baseStyle' ||
                val.origin.kind === 'variantStyle' ||
                (val.origin.kind === 'override' && Boolean(activePcNode.ownerInstanceSourceId))),
            provenanceDetail,
          };
        })
      : [];

    const authoredStyleKeySet = new Set(
      pcStyles.flatMap((s) => [
        s.property,
        s.property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase(),
      ]),
    );

    const pcInheritedAndInactiveStyles: PcInspectorStyleItem[] = activePcNode?.propertyStacks
      ? Object.entries(activePcNode.propertyStacks)
          .filter(([propKey, stack]) => {
            if (authoredStyleKeySet.has(propKey)) return false;
            const hasInactive = Boolean(stack.inactive && stack.inactive.length > 0);
            const hasNonLocalLayer = (stack.layers ?? []).some(
              (l) =>
                l.origin.kind === 'ancestorInherited' ||
                l.origin.kind === 'slotAmbient' ||
                l.origin.kind === 'platformDefault' ||
                l.origin.kind === 'mixin' ||
                l.origin.kind === 'inheritedComponentStyle',
            );
            return hasInactive || hasNonLocalLayer;
          })
          .map(([propKey, stack]) => {
            const reconciled = reconcileProperty({
              propKey,
              tag: activePcNode.tag,
              stack,
              allStacks: activePcNode.propertyStacks,
              authored: null,
              computed: inspectedComputed,
              expectedNodeId: activePcNode.virtId,
              expectedRevision: activePcNode.revision,
              expectedSelectionRev: computedSelectionRev > 0 ? computedSelectionRev : undefined,
              editable: !pcStyleIsReadOnly,
            });
            const provenanceDetail = buildControlProvenanceFromReconciled(reconciled);
            const displayValue =
              reconciled.effectiveValue ??
              (reconciled.inactive.length > 0
                ? `inactive (${reconciled.inactive.length})`
                : '—');
            return {
              property: propKey,
              displayValue,
              originKind: 'inherited' as const,
              originSummary: provenanceDetail.label,
              removable: false,
              provenanceDetail,
            };
          })
      : [];

    const pcPseudoStyles: PcInspectorPseudoStyleGroup[] = activePcNode?.pseudoStyles
      ? Object.entries(activePcNode.pseudoStyles).map(([pseudo, decls]) => {
          const pseudoStacks = activePcNode.pseudoPropertyStacks?.[pseudo];
          return {
            pseudo,
            styles: Object.entries(decls).map(([property, val]) => {
              const cls = classifyPcOrigin(val);
              const displayValue = formatPcValue(val, property);
              const kebab = property.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
              const stack = pseudoStacks?.[property] ?? pseudoStacks?.[kebab] ?? null;
              const provenanceDetail = stack
                ? buildControlProvenanceFromReconciled(
                    reconcileProperty({
                      propKey: property,
                      tag: activePcNode.tag,
                      stack,
                      authored: val,
                      computed: null,
                      editable: !pcIsReadOnly,
                    }),
                  )
                : null;
              return {
                property,
                displayValue,
                originKind: cls.kind,
                originSummary: cls.summary,
                removable:
                  !pcIsReadOnly &&
                  (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
                provenanceDetail,
              };
            }),
          };
        })
      : [];

    const pcGlobalStyles: PcInspectorGlobalStyleGroup[] = activePcNode?.globalStyles
      ? Object.entries(activePcNode.globalStyles).map(([target, decls]) => ({
          target,
          styles: Object.entries(decls).map(([property, val]) => {
            const cls = classifyPcOrigin(val);
            return {
              property,
              displayValue: formatPcValue(val, property),
              originKind: cls.kind,
              originSummary: cls.summary,
              removable:
                !pcIsReadOnly &&
                (val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle'),
            };
          }),
        }))
      : [];

    const pcAttrs: PcInspectorAttrItem[] = activePcNode
      ? Object.entries(activePcNode.args ?? {}).map(([name, val]) => {
          const cls = classifyPcOrigin(val);
          return { name, displayValue: formatPcValue(val), originSummary: cls.summary };
        })
      : [];

    const pcTokenSuggestions = (pcInterface?.tokens ?? []).map((t) => t.name);

    const handleInspectorChange = (
      targetId: string | null,
      controlId: string,
      value: InspectorControlValue,
      coalesceKey?: string,
    ) =>
      studio.actions.changeInspectorControl({
        targetId,
        controlId,
        value,
        ...(coalesceKey ? { coalesceKey } : {}),
      });

    const isEntityScope = scope.kind === 'focusedEntity' || scope.kind === 'selectedEntity';
    let entityStates: EntityStatesScope | null = null;
    let liftedControlId: string | null = null;
    if (isEntityScope) {
      for (const sec of inspectorSections) {
        const primaryCtrl = sec.controls.find(
          (c) => c.kind === 'select' && c.placement === 'primary',
        );
        if (primaryCtrl && primaryCtrl.kind === 'select' && primaryCtrl.options.length > 0) {
          liftedControlId = primaryCtrl.id;
          entityStates = {
            title: primaryCtrl.label,
            scopeLabel: scope.entity.name,
            activeValue: primaryCtrl.value,
            options: primaryCtrl.options,
            onSelect: (val) =>
              handleInspectorChange(sec.targetId ?? targetEntityId, primaryCtrl.id, val),
          };
          break;
        }
      }
    }

    const allControlSections = inspectorSections
      .filter((s) => !s.role || s.role === 'inputs' || s.role === 'dials')
      .map((sec) => {
        if (!liftedControlId) return sec;
        const remaining = sec.controls.filter((c) => c.id !== liftedControlId);
        return remaining.length === sec.controls.length ? sec : { ...sec, controls: remaining };
      })
      .filter((sec) => sec.controls.length > 0 || Boolean(sec.optional));

    const designSections = allControlSections.filter(
      (sec) =>
        sec.tab === 'design' || (!sec.tab && (Boolean(sec.replacesRawStyles) || sec.role === 'dials')),
    );
    const propertiesSections = allControlSections.filter(
      (sec) =>
        sec.tab === 'properties' || (!sec.tab && !sec.replacesRawStyles && sec.role !== 'dials'),
    );
    const hasStructuredStyleSections = designSections.some((s) => Boolean(s.replacesRawStyles));
    const transitionSections = inspectorSections.filter((s) => s.role === 'transition');
    const stateSections = inspectorSections.filter((s) => s.role === 'state');
    const transitionSummary =
      transitionSections.length === 0 ? null : (transitionSections[0]?.summary ?? 'Edit');
    const transitionTitle = isEntityScope ? `Transition · ${scope.entity.name}` : 'Transition';

    const crossingFlash = lastCueFlash?.source === 'crossing';
    const playbackDrivers = playtest?.drivers ?? [];
    const playbackCues = playtest?.cues ?? [];
    const hasPlaybackSection =
      stateSections.length > 0 || playbackDrivers.length > 0 || playbackCues.length > 0;

    const activeEntryFile =
      env.getActivePcPagePath() ?? st.session.activePcPath ?? pcTree?.entry ?? pcInterface?.entry ?? null;
    const selectedPcNode = selectedEntityId
      ? resolvePcNodeByRuntimeId(pcTree, selectedEntityId, activeSceneIndex)
      : null;
    const selectedComponentNode = (() => {
      if (!pcTree || !selectedPcNode) return null;
      const containsVirt = (node: typeof selectedPcNode, targetVirt: string): boolean => {
        if (node.virtId === targetVirt) return true;
        return (node.children ?? []).some((ch) => containsVirt(ch, targetVirt));
      };
      return (
        pcTree.nodes.find(
          (n) =>
            n.kind === 'component' &&
            !n.isDocumentRoot &&
            containsVirt(n, selectedPcNode.virtId),
        ) ?? null
      );
    })();
    const selectedComponentInterface =
      (activeCompScope?.componentName
        ? pcInterface?.components?.find((c) => c.name === activeCompScope.componentName) ?? null
        : null) ??
      (selectedComponentNode
        ? pcInterface?.components?.find((c) => c.name === selectedComponentNode.label) ?? null
        : null);
    const activeCompVariants =
      activeCompScope &&
      selectedComponentInterface &&
      activeCompScope.componentName === selectedComponentInterface.name
        ? (activeCompScope.activeVariants ?? [])
        : [];

    const ensureComponentWorkshopEntered = (
      compName: string,
      compSourceId?: string | null,
      returnEntityId?: string | null,
    ) => {
      if (activeCompScope?.componentName === compName) return;
      enterComponentWorkshop({
        componentName: compName,
        componentSourceId: compSourceId,
        returnEntityId,
        activePcPath: activeEntryFile,
        pcTree,
        pcInterface,
        entityRows,
        project,
        stageRects,
        studio,
      });
    };

    const instanceComponent = (() => {
      const extractShadowOwnerId = (): string | null => {
        if (pcInspectedNode?.ownerInstanceSourceId) return pcInspectedNode.ownerInstanceSourceId;
        if (!selectedEntityId) return null;
        const afterScope = selectedEntityId.includes('::')
          ? selectedEntityId.slice(selectedEntityId.indexOf('::') + 2)
          : selectedEntityId;
        if (afterScope.includes('/')) return afterScope.split('/')[0]!.replace(/@\d+$/, '');
        if (afterScope.includes('.')) return afterScope.split('.')[0]!.replace(/@\d+$/, '');
        return null;
      };
      const shadowOwnerId = extractShadowOwnerId();
      const ownerNode =
        selectedPcNode &&
        (selectedPcNode.kind === 'instance' || selectedPcNode.kind === 'component') &&
        selectedPcNode.componentRef
          ? selectedPcNode
          : shadowOwnerId
            ? resolvePcNodeByRuntimeId(pcTree, shadowOwnerId, activeSceneIndex)
            : null;
      if (
        !ownerNode ||
        (ownerNode.kind !== 'instance' && ownerNode.kind !== 'component') ||
        !ownerNode.componentRef
      ) {
        return null;
      }
      const compName = ownerNode.componentRef;
      const bareName = bareComponentName(compName);
      const compMeta = pcInterface?.components?.find(
        (c) => c.name === bareName || c.name === compName,
      );
      const inspectedMatches =
        pcInspectedNode &&
        (pcInspectedNode.virtId === ownerNode.virtId ||
          pcInspectedNode.ownerInstanceVirtId === ownerNode.virtId);
      const resolvedFile =
        (inspectedMatches ? pcInspectedNode.componentFile : null) ??
        compMeta?.file ??
        ownerNode.sourceFile ??
        activeEntryFile ??
        null;
      return {
        name: compName,
        file: resolvedFile,
        propCount: compMeta?.props?.length ?? 0,
        variantCount: compMeta?.variants?.length ?? 0,
        onGoToComponent: () => {
          enterComponentWorkshop({
            componentName: compName,
            componentSourceId: ownerNode.componentSourceId,
            componentFile:
              (inspectedMatches ? pcInspectedNode.componentFile : null) ?? ownerNode.sourceFile,
            returnEntityId: selectedEntityId,
            activeVariants:
              inspectedMatches && pcInspectedNode.activeVariants?.length
                ? pcInspectedNode.activeVariants
                : undefined,
            activePcPath: activeEntryFile,
            pcTree,
            pcInterface,
            entityRows,
            project,
            stageRects,
            studio,
            onSelectPcPage: env.onSelectPcPage,
            fallbackSelectEntity: true,
          });
        },
      };
    })();

    const docVariants = pcInterface?.docVariants ?? [];
    const baseVariants = playtest?.variants ?? [];
    const componentVariants: VariantItem[] = selectedComponentInterface
      ? (selectedComponentInterface.variants ?? []).flatMap((v): VariantItem[] => {
          if (v.kind === 'exclusive' && v.states && v.states.length > 0) {
            return v.states.map((stName): VariantItem => ({
              id: `compVariant:${stName}`,
              label: stName,
              group: v.group ?? v.name,
              lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
              active: activeCompVariants.includes(stName),
            }));
          }
          return [
            {
              id: `compVariant:${v.name}`,
              label: v.name,
              lifecycle: selectedComponentInterface.readOnly ? 'builtIn' : 'saved',
              kind: 'flag',
              active: activeCompVariants.includes(v.name),
              triggers: v.triggers,
            },
          ];
        })
      : [];

    const mergedVariants = selectedComponentInterface
      ? [
          ...componentVariants,
          ...docVariants
            .filter((dv) => !componentVariants.some((cv) => cv.label === dv.name))
            .map((dv) => ({
              id: `docVariant:${dv.name}`,
              label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
              lifecycle: 'builtIn' as const,
              kind: 'flag' as const,
              active: activeDocVariants.includes(dv.name),
            })),
        ]
      : [
          ...baseVariants,
          ...docVariants
            .filter(
              (dv) => !baseVariants.some((v) => v.id === dv.name || v.id === `docVariant:${dv.name}`),
            )
            .map((dv) => ({
              id: `docVariant:${dv.name}`,
              label: dv.name.charAt(0).toUpperCase() + dv.name.slice(1),
              lifecycle: 'builtIn' as const,
              kind: 'flag' as const,
              active: activeDocVariants.includes(dv.name),
            })),
        ];

    const stripPrefixLabel = (name: string, prefix: string): string => {
      const rest = name.startsWith(prefix) ? name.slice(prefix.length) : name;
      return rest ? rest.charAt(0).toUpperCase() + rest.slice(1) : name;
    };
    const isPaperclipTarget = Boolean(pcInterface || pcPages.length > 0);
    const previewEnv: PreviewEnvProps | null = isPaperclipTarget
      ? {
          activeDocVariants,
          hasDarkVariant: docVariants.some((dv) => dv.name === 'dark'),
          pageVariants: docVariants
            .filter((dv) => /^page[A-Z]/.test(dv.name) && dv.name !== 'pageWhite')
            .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'page') })),
          accentVariants: docVariants
            .filter((dv) => /^accent[A-Z]/.test(dv.name) && dv.name !== 'accentWhite')
            .map((dv) => ({ id: dv.name, label: stripPrefixLabel(dv.name, 'accent') })),
          previewViewportWidth,
          onToggleDocVariant: (name, exclusivePeers) =>
            studio.contexts.stage.in.docVariantToggled({
              name,
              exclusivePeers: exclusivePeers ?? null,
            }),
          onSelectViewportWidth: (widthPx) =>
            studio.contexts.stage.in.previewViewportWidthSelected({ widthPx: widthPx ?? null }),
        }
      : null;

    const statesConfig: RightPanelStatesConfig = {
      isEntityScope: isEntityScope && !selectedComponentInterface,
      scopeLabel: selectedComponentInterface?.name ?? null,
      previewEnv,
      instanceComponent:
        instanceComponent &&
        !pcInspectedNode?.isExternal &&
        bareComponentName(instanceComponent.name) !== selectedComponentInterface?.name
          ? instanceComponent
          : null,
      entityStates: selectedComponentInterface ? null : entityStates,
      variants: mergedVariants,
      variantCombos: selectedComponentInterface ? [] : (playtest?.variantCombos ?? []),
      supportsExplore: selectedComponentInterface
        ? false
        : Boolean(playtest && (playtest.supportsRoll || playtest.supportsSweep)),
      supportsSave: selectedComponentInterface
        ? Boolean(env.onPcLayerMutate) && !selectedComponentInterface.readOnly
        : Boolean(playtest?.supportsSaveVariant),
      supportsMultiSurface: selectedComponentInterface
        ? false
        : Boolean(playtest?.supportsMultiSurface),
      activePopover: designPopover,
      onTogglePopover: (popover) =>
        studio.contexts.studioShell.in.designPopoverToggled({ popover }),
      onSelectVariant: (variantIndex) => studio.actions.tapScene(variantIndex),
      onToggleVariant: (variantId, active, grp) => {
        if (variantId.startsWith('compVariant:') && selectedComponentInterface) {
          const name = variantId.slice('compVariant:'.length);
          const groupDecl = grp
            ? (selectedComponentInterface.variants ?? []).find(
                (v) => v.kind === 'exclusive' && (v.group === grp || v.name === grp),
              )
            : undefined;
          ensureComponentWorkshopEntered(
            selectedComponentInterface.name,
            selectedComponentNode?.sourceId ?? null,
            selectedEntityId,
          );
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: groupDecl?.states?.length ? groupDecl.states : null,
            stack: false,
          });
          return;
        }
        if (variantId.startsWith('docVariant:')) {
          studio.contexts.stage.in.docVariantToggled({
            name: variantId.slice('docVariant:'.length),
            exclusivePeers: null,
          });
          return;
        }
        studio.actions.toggleVariant(variantId, active, grp ?? undefined);
      },
      onSelectVariantCombo: (variantIds) => {
        const compNames = variantIds
          .filter((id) => id.startsWith('compVariant:'))
          .map((id) => id.slice('compVariant:'.length));
        const docNames = variantIds
          .filter((id) => id.startsWith('docVariant:'))
          .map((id) => id.slice('docVariant:'.length));
        if (compNames.length > 0 || docNames.length > 0 || selectedComponentInterface) {
          if (selectedComponentInterface) {
            ensureComponentWorkshopEntered(
              selectedComponentInterface.name,
              selectedComponentNode?.sourceId ?? null,
              selectedEntityId,
            );
            studio.contexts.selection.in.componentVariantsReset();
            for (const name of compNames) {
              studio.contexts.selection.in.componentVariantToggled({
                name,
                exclusiveGroupStates: null,
                stack: true,
              });
            }
          }
          if (docNames.length > 0) {
            studio.actions.resetVariants();
            for (const name of docNames) {
              studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
            }
          }
          return;
        }
        studio.actions.selectVariantCombo(variantIds);
      },
      onRemoveVariantCombo: (comboId) => studio.actions.removeVariantCombo(comboId),
      onResetVariants: () => {
        if (activeCompScope) studio.contexts.selection.in.componentVariantsReset();
        studio.actions.resetVariants();
      },
      onSaveCurrentVariant: (label) => {
        if (selectedComponentInterface && env.onPcLayerMutate) {
          const name = toVariantIdentifier(
            label,
            selectedComponentInterface.variants?.length ?? 0,
          );
          env.onPcLayerMutate(
            { op: 'addVariant', component: selectedComponentInterface.name, name },
            `Add variant ${name}`,
          );
          ensureComponentWorkshopEntered(
            selectedComponentInterface.name,
            selectedComponentNode?.sourceId ?? null,
            selectedEntityId,
          );
          if (!activeCompVariants.includes(name)) {
            studio.contexts.selection.in.componentVariantToggled({
              name,
              exclusiveGroupStates: null,
              stack: false,
            });
          }
          return;
        }
        studio.actions.saveVariant(label);
      },
      onRenameVariant: selectedComponentInterface
        ? undefined
        : (variantId, label) => studio.actions.renameVariant(variantId, label),
      onRemoveVariant: (variantId) => {
        if (selectedComponentInterface && variantId.startsWith('compVariant:') && env.onPcLayerMutate) {
          const clicked = variantId.slice('compVariant:'.length);
          const ownerDecl = (selectedComponentInterface.variants ?? []).find(
            (v) =>
              v.name === clicked ||
              (v.kind === 'exclusive' && Array.isArray(v.states) && v.states.includes(clicked)),
          );
          const declName = ownerDecl?.name ?? clicked;
          env.onPcLayerMutate(
            { op: 'removeVariant', component: selectedComponentInterface.name, name: declName },
            `Remove variant ${declName}`,
          );
          const toDeactivate =
            ownerDecl?.kind === 'exclusive' && Array.isArray(ownerDecl.states)
              ? ownerDecl.states
              : [declName];
          for (const activeName of toDeactivate) {
            if (activeCompVariants.includes(activeName)) {
              studio.contexts.selection.in.componentVariantToggled({
                name: activeName,
                exclusiveGroupStates: null,
                stack: true,
              });
            }
          }
          return;
        }
        studio.actions.removeVariant(variantId);
      },
      onOpenVariantAsCanvas: (variantId) => studio.actions.openVariantAsCanvas(variantId),
    };

    const transitionConfig: RightPanelTransitionConfig | null =
      transitionSections.length > 0
        ? { title: transitionTitle, summary: transitionSummary, sections: transitionSections }
        : null;

    const triggersConfig: RightPanelTriggersConfig | null =
      playtest && hasPlaybackSection
        ? {
            stateSections,
            drivers: playbackDrivers,
            cues: playbackCues,
            crossingFlash,
            flashedCueId: lastCueFlash?.cueId ?? null,
            onDriverChange: (driver, value) => studio.actions.changeDriver(driver, value),
            onFireCue: (cueId) => studio.actions.fireCue(cueId),
          }
        : null;

    const popoverConfig: RightPanelPopoverConfig | null =
      designPopover && (designPopover === 'explore' || transitionSections.length > 0)
        ? {
            kind: designPopover,
            playtest,
            rollMode,
            morphAlpha,
            transitionSections,
            transitionTitle,
            onClose: () => studio.contexts.studioShell.in.designPopoverToggled({ popover: null }),
            onChangeRollMode: (m) => studio.contexts.stage.in.rollModeChanged({ mode: m }),
            onRoll: () => studio.actions.rollParams(rollMode),
            onSweep: (count, explore) => studio.actions.sweepCandidates(count, explore),
            onPreviewCandidate: (cid) => studio.actions.previewCandidate(cid),
            onApplyCandidate: (cid, subset) => studio.actions.applyCandidate(cid, subset),
            onPromoteCandidate: (cid, label) => studio.actions.promoteCandidate(cid, label),
            onMorphCandidates: (fromId, toId, t) => studio.actions.morphCandidates(fromId, toId, t),
            onSaveCurrentVariant: (label) => studio.actions.saveVariant(label),
          }
        : null;

    const canonicalColorTarget = resolveCanonicalColorTokenTarget(
      pcInterface,
      pcPages,
      activeEntryFile,
    );
    const colorTokenTargetLabel = canonicalColorTarget?.displayFile ?? null;
    const activePcSourceId = activePcNode?.sourceId ?? null;
    const pcSlotInfo = pcInspectedNode?.slotInfo ?? null;
    const pcTextValue =
      pcInspectedNode?.text !== undefined && pcInspectedNode?.text !== null
        ? formatPcValue(pcInspectedNode.text)
        : null;

    const handleActivateVariant = (variantNames: string[]) => {
      for (const rawName of variantNames) {
        const name = rawName.includes('.') ? rawName.split('.').pop()! : rawName;
        if (!name) continue;
        const isCompVariant = Boolean(
          selectedComponentInterface?.variants?.some(
            (v) => v.name === name || (v.states ?? []).includes(name),
          ),
        );
        if (isCompVariant) {
          if (!activeCompVariants.includes(name)) {
            studio.contexts.selection.in.componentVariantToggled({
              name,
              exclusiveGroupStates: null,
              stack: variantNames.length > 1,
            });
          }
        } else if (docVariants.some((dv) => dv.name === name) || !selectedComponentInterface) {
          if (!activeDocVariants.includes(name)) {
            studio.contexts.stage.in.docVariantToggled({ name, exclusivePeers: null });
          }
        } else if (!activeCompVariants.includes(name)) {
          studio.contexts.selection.in.componentVariantToggled({
            name,
            exclusiveGroupStates: null,
            stack: variantNames.length > 1,
          });
        }
      }
    };

    const pcGlobalTargetSuggestions: string[] =
      pcInterface?.target === 'swiftui'
        ? ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView']
        : pcInterface?.target === 'compose'
          ? ['Text', 'Link']
          : ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button'];

    const selectedFrameRect =
      targetEntityId && stageRects[targetEntityId] ? stageRects[targetEntityId] : null;
    const isRootFrameSelection = Boolean(targetEntityId && /^frame:\d+$/.test(targetEntityId));
    const effectivePcProjectIndex = env.getPcProjectIndex() ?? st.session.pcProjectIndex;

    const pcUsedBy: PcInspectorUsedByItem[] = (() => {
      const out: PcInspectorUsedByItem[] = [];
      if (!activeEntryFile) return out;
      const selectedCompName =
        pcTree?.nodes.find((n) => n.sourceId === activePcSourceId)?.label ??
        (activePcNode?.tag && /^[A-Z]/.test(activePcNode.tag) ? activePcNode.tag : null);
      if (selectedCompName && effectivePcProjectIndex?.componentUsedBy) {
        const hits =
          effectivePcProjectIndex.componentUsedBy[`${activeEntryFile}::${selectedCompName}`];
        for (const h of hits ?? []) {
          out.push({ file: h.file, component: h.component, nodeId: h.nodeId ?? null });
        }
      }
      if (out.length === 0 && effectivePcProjectIndex?.importersByFile) {
        for (const importer of effectivePcProjectIndex.importersByFile[activeEntryFile] ?? []) {
          out.push({ file: importer, component: null });
        }
      }
      return out;
    })();

    const activeImplementsContract =
      pcInspectedNode?.implementsContract ?? selectedComponentInterface?.implements ?? null;
    const activeComponentNameForSwitch =
      selectedComponentInterface?.name ?? pcInspectedNode?.componentRef ?? pcInspectedNode?.name ?? '';
    const TARGET_DISPLAY_LABELS: Record<string, string> = {
      html: 'Web',
      swiftui: 'iOS',
      compose: 'Android',
    };
    const pcTargetSiblings: PcTargetSibling[] = activeImplementsContract
      ? pcPages
          .filter((p) => Boolean(p.target) && p.target in TARGET_DISPLAY_LABELS)
          .map((p) => ({
            target: p.target,
            label: TARGET_DISPLAY_LABELS[p.target] ?? p.label ?? p.target,
            file: p.path,
            componentName: activeComponentNameForSwitch,
            active: p.active || p.path === activeEntryFile,
            errorCount: pcDiagnostics.filter(
              (d) =>
                d.severity === 'error' &&
                (d.file === p.path || d.file.endsWith(`/${p.path}`)),
            ).length,
          }))
      : [];

    const supportsComputed =
      env.engineRegistry.get(project.targetId ?? pcInterface?.target ?? '')?.capabilities
        .supportsComputedProps ??
      getEngineCapabilities(project.targetId ?? pcInterface?.target)?.supportsComputedProps ??
      true;

    const pcPanelDataBase = {
      nodeId: activePcSourceId,
      nodeName: activePcNode?.name ?? '',
      nodeTag: activePcNode?.tag ?? null,
      activeVariantCombo: variantComboForEdit,
      implementsContract: activeImplementsContract,
      targetSiblings: pcTargetSiblings,
      modes: pcInspectedNode?.modes ?? [],
      availableModes: pcInspectedNode?.availableModes ?? [],
      frameBounds: isRootFrameSelection ? selectedFrameRect : null,
      styles: pcStyles,
      inheritedAndInactiveStyles: pcInheritedAndInactiveStyles,
      pseudoStyles: pcPseudoStyles,
      globalStyles: pcGlobalStyles,
      globalTargetSuggestions: pcGlobalTargetSuggestions,
      attributes: pcAttrs,
      usedBy: pcUsedBy,
      tokenSuggestions: pcTokenSuggestions,
      isReadOnly: pcStyleIsReadOnly,
      isFallbackPreview: pcIsFallbackPreview,
      externalInfo: activePcNode?.isExternal
        ? {
            source: activePcNode.externalSource || activePcNode.componentFile || 'External library',
            editableStyleGroups: activePcNode.editableStyleGroups ?? [],
          }
        : null,
      slotInfo: pcSlotInfo,
      textValue:
        pcInspectedNode?.kind === 'text' && hasStructuredStyleSections ? null : pcTextValue,
      warnings: [],
      diagnostics: [],
      suppressDiagnosticsCard: true,
      styleSectionTitle:
        activePcNode?.kind === 'slot'
          ? 'Ambient Style'
          : hasStructuredStyleSections
            ? 'All Declarations'
            : 'Style',
      defaultStyleCollapsed: activePcNode?.kind === 'slot' ? false : hasStructuredStyleSections,
    };

    const pcCallbacks: PcPropertiesPanelCallbacks = {
      onRenameNode:
        env.onPcLayerMutate && !pcIsReadOnly
          ? (nodeId, nextName) =>
              env.onPcLayerMutate!(
                { op: 'renameNode', nodeId, name: nextName },
                `Rename to ${nextName}`,
              )
          : undefined,
      onSwitchTarget: env.onSelectPcPage
        ? (file, compName) => env.onSelectPcPage!(file, compName || undefined)
        : undefined,
      onSetModes:
        env.onPcLayerMutate && !pcIsReadOnly
          ? (elementId, nextModes) => {
              if (nextModes.length === 0) {
                env.onPcLayerMutate!(
                  { op: 'removeElementArg', elementId, arg: 'mode' },
                  'Clear frame mode',
                );
                return;
              }
              const toModeExpr = (ref: string): PcExpr => ({
                kind: 'var',
                value: { segments: ref.split('.').filter(Boolean) },
              });
              const value: PcExpr =
                nextModes.length === 1
                  ? toModeExpr(nextModes[0]!)
                  : { kind: 'list', value: nextModes.map(toModeExpr) };
              env.onPcLayerMutate!(
                { op: 'setElementArg', elementId, arg: 'mode', value },
                `Set mode: ${nextModes.join(', ')}`,
              );
            }
          : undefined,
      onSetFrameBounds:
        env.onPcLayerMutate && !pcIsReadOnly
          ? (nodeId, bounds) =>
              env.onPcLayerMutate!(
                {
                  op: 'setFrameBounds',
                  targetId: nodeId,
                  x: bounds.x,
                  y: bounds.y,
                  width: bounds.width,
                  height: bounds.height,
                },
                'Resize frame',
              )
          : undefined,
      onOverrideSlot: env.onOverridePcSlot,
      onResetSlot: env.onPcLayerMutate
        ? (insertId, slotName) =>
            env.onPcLayerMutate!({ op: 'deleteNode', nodeId: insertId }, `Reset ${slotName} slot`)
        : undefined,
      onSetTextValue:
        env.onPcLayerMutate && pcInspectedNode?.kind === 'text'
          ? (textId, nextText) =>
              env.onPcLayerMutate!(
                { op: 'setTextValue', textId, value: { kind: 'str', value: nextText } },
                'Edit text',
              )
          : undefined,
      onSetStyleDecl: env.onPcLayerMutate
        ? (elementId, property, rawValue) => {
            const existingDecl = activePcNode?.styles?.[property];
            const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
            const overridePath =
              existingDecl?.origin.kind === 'override'
                ? existingDecl.origin.path
                : ownerInstId && activePcNode?.name
                  ? [activePcNode.name]
                  : null;
            if (ownerInstId && overridePath && overridePath.length > 0) {
              env.onPcLayerMutate!(
                {
                  op: 'setOverrideStyleDecl',
                  instanceId: ownerInstId,
                  path: overridePath,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  property,
                  value: parseRawToPcExpr(rawValue),
                },
                `Override ${property}`,
              );
              return;
            }
            if (activePcNode?.kind === 'slot') {
              env.onPcLayerMutate!(
                {
                  op: 'setSlotStyleDecl',
                  slotId: elementId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  property,
                  value: parseRawToPcExpr(rawValue),
                },
                `Set slot ${property}`,
              );
              return;
            }
            env.onPcLayerMutate!(
              {
                op: 'setElementStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
                value: parseRawToPcExpr(rawValue),
              },
              `Set ${property}`,
            );
          }
        : undefined,
      onRemoveStyleDecl: env.onPcLayerMutate
        ? (elementId, property) => {
            const existingDecl = activePcNode?.styles?.[property];
            const ownerInstId = activePcNode?.ownerInstanceSourceId ?? null;
            if (ownerInstId && existingDecl?.origin.kind === 'override') {
              env.onPcLayerMutate!(
                {
                  op: 'removeOverrideStyleDecl',
                  instanceId: ownerInstId,
                  path: existingDecl.origin.path,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  property,
                },
                `Reset override ${property}`,
              );
              return;
            }
            if (activePcNode?.kind === 'slot') {
              env.onPcLayerMutate!(
                {
                  op: 'removeSlotStyleDecl',
                  slotId: elementId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  property,
                },
                `Remove slot ${property}`,
              );
              return;
            }
            env.onPcLayerMutate!(
              {
                op: 'removeElementStyleDecl',
                elementId,
                ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                property,
              },
              `Remove ${property}`,
            );
          }
        : undefined,
      onSetPseudoStyleDecl:
        env.onPcLayerMutate && !activePcNode?.isExternal && supportsComputed
          ? (elementId, pseudo, property, rawValue) =>
              env.onPcLayerMutate!(
                {
                  op: 'setElementPseudoStyleDecl',
                  elementId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  pseudo,
                  property,
                  value: parseRawToPcExpr(rawValue),
                },
                `Set ${pseudo} ${property}`,
              )
          : undefined,
      onRemovePseudoStyleDecl:
        env.onPcLayerMutate && !activePcNode?.isExternal && supportsComputed
          ? (elementId, pseudo, property) =>
              env.onPcLayerMutate!(
                {
                  op: 'removeElementPseudoStyleDecl',
                  elementId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  pseudo,
                  property,
                },
                `Remove ${pseudo} ${property}`,
              )
          : undefined,
      onSetGlobalStyleDecl:
        env.onPcLayerMutate && !activePcNode?.isExternal
          ? (nodeId, globalTarget, property, rawValue) =>
              env.onPcLayerMutate!(
                {
                  op: 'setNodeGlobalStyleDecl',
                  nodeId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  globalTarget,
                  property,
                  value: parseRawToPcExpr(rawValue),
                },
                `Set global "${globalTarget}" ${property}`,
              )
          : undefined,
      onRemoveGlobalStyleDecl:
        env.onPcLayerMutate && !activePcNode?.isExternal
          ? (nodeId, globalTarget, property) =>
              env.onPcLayerMutate!(
                {
                  op: 'removeNodeGlobalStyleDecl',
                  nodeId,
                  ...(variantComboForEdit.length > 0 ? { variantCombo: variantComboForEdit } : {}),
                  globalTarget,
                  property,
                },
                `Remove global "${globalTarget}" ${property}`,
              )
          : undefined,
      onSetAttr: env.onPcLayerMutate
        ? (elementId, arg, rawValue) =>
            env.onPcLayerMutate!(
              { op: 'setElementArg', elementId, arg, value: parseRawToPcExpr(rawValue) },
              `Set ${arg}`,
            )
        : undefined,
      onRemoveAttr: env.onPcLayerMutate
        ? (elementId, arg) =>
            env.onPcLayerMutate!({ op: 'removeElementArg', elementId, arg }, `Remove ${arg}`)
        : undefined,
      onJumpToUsedBy: env.onSelectPcPage
        ? (item) => env.onSelectPcPage!(item.file, item.component ?? undefined, item.nodeId ?? undefined)
        : undefined,
      onActivateVariant: handleActivateVariant,
      onJumpToSource: env.onSelectPcPage
        ? (file, comp) => env.onSelectPcPage!(file, comp ?? undefined)
        : undefined,
    };

    const pcDesignData: PcPropertiesPanelData | null = activePcNode
      ? { ...pcPanelDataBase, mode: 'design' }
      : null;
    const pcPropsData: PcPropertiesPanelData | null =
      activePcNode || pcUsedBy.length > 0 ? { ...pcPanelDataBase, mode: 'properties' } : null;

    const styleMixinBundle: {
      data: PcStyleMixinInspectorData;
      callbacks: PcStyleMixinInspectorCallbacks;
    } | null =
      selectedStyleMixin && pcInspectedStyleMixin
        ? (() => {
            const mixin = pcInspectedStyleMixin;
            const activeVar = selectedStyleMixin.activeVariant ?? null;
            const activeCombo = activeVar ? activeVar.split('+').filter(Boolean) : [];
            const mapDecls = (rec: Record<string, PcEvaluatedValue>): PcInspectorStyleItem[] =>
              Object.entries(rec).map(([property, val]) => {
                const cls = classifyPcOrigin(val);
                return {
                  property,
                  displayValue: formatPcValue(val),
                  originKind: cls.kind,
                  originSummary: cls.summary,
                  removable: val.origin.kind === 'baseStyle' || val.origin.kind === 'variantStyle',
                };
              });
            const portableTriggers = [
              'hover', 'focus', 'active', 'focusVisible', 'focusWithin', 'disabled',
              'checked', 'open', 'dark', 'highContrast', 'reducedMotion', 'reducedTransparency', 'rtl',
            ];
            const availableStateOptions = Array.from(
              new Set([...portableTriggers, ...docVariants.map((v) => v.name)]),
            );
            const previewCss: Record<string, string | number> = {};
            const previewKeys: Record<string, string> = {
              background: 'background', backgroundColor: 'backgroundColor', 'background-color': 'backgroundColor',
              color: 'color', border: 'border', borderColor: 'borderColor', 'border-color': 'borderColor',
              borderWidth: 'borderWidth', 'border-width': 'borderWidth', borderStyle: 'borderStyle',
              borderRadius: 'borderRadius', 'border-radius': 'borderRadius', padding: 'padding',
              fontSize: 'fontSize', 'font-size': 'fontSize', fontWeight: 'fontWeight', 'font-weight': 'fontWeight',
              letterSpacing: 'letterSpacing', lineHeight: 'lineHeight', boxShadow: 'boxShadow',
              'box-shadow': 'boxShadow', opacity: 'opacity',
            };
            for (const [k, val] of Object.entries(mixin.styles ?? {})) {
              const cssKey = previewKeys[k];
              if (!cssKey) continue;
              const raw = val.value;
              if (typeof raw === 'string' && raw.trim()) previewCss[cssKey] = raw;
              else if (typeof raw === 'number' && Number.isFinite(raw)) previewCss[cssKey] = raw;
            }
            if (previewCss.borderColor && !previewCss.borderStyle) {
              previewCss.borderStyle = 'solid';
              if (!previewCss.borderWidth) previewCss.borderWidth = '1px';
            }
            return {
              data: {
                name: mixin.name,
                sourceFile: mixin.sourceFile,
                isPublic: mixin.isPublic,
                target: mixin.target,
                reuseCount: mixin.reuseCount,
                extendsList: mixin.extends,
                activeVariant: activeVar,
                nestedVariants: mixin.nestedVariants ?? [],
                availableStateOptions,
                styles: mapDecls(mixin.styles ?? {}),
                pseudoStyles: Object.entries(mixin.pseudoStyles ?? {}).map(([pseudo, decls]) => ({
                  pseudo,
                  styles: mapDecls(decls),
                })),
                globalStyles: Object.entries(mixin.globalStyles ?? {}).map(([target, decls]) => ({
                  target,
                  styles: mapDecls(decls),
                })),
                globalTargetSuggestions:
                  mixin.target === 'swiftui'
                    ? ['Button', 'TextField', 'Toggle', 'Label', 'Picker', 'List', 'ProgressView']
                    : mixin.target === 'compose'
                      ? ['Text', 'Link']
                      : ['a', 'h1, h2', 'blockquote', 'code', 'p', 'button', '> li'],
                tokenSuggestions: pcTokenSuggestions,
                previewCss,
              },
              callbacks: {
                onSelectVariant: (nextVar) =>
                  studio.contexts.stage.in.styleMixinSelected({
                    mixin: { ...selectedStyleMixin, activeVariant: nextVar },
                  }),
                onClose: () => studio.contexts.stage.in.styleMixinSelected({ mixin: null }),
                onSetDecl: env.onPcLayerMutate
                  ? (property, rawValue) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name}.${property}`,
                      )
                  : undefined,
                onRemoveDecl: env.onPcLayerMutate
                  ? (property) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          property,
                        },
                        `Remove ${mixin.name}.${property}`,
                      )
                  : undefined,
                onSetPseudoDecl: env.onPcLayerMutate
                  ? (pseudo, property, rawValue) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          pseudo,
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name}${pseudo}.${property}`,
                      )
                  : undefined,
                onRemovePseudoDecl: env.onPcLayerMutate
                  ? (pseudo, property) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          pseudo,
                          property,
                        },
                        `Remove ${mixin.name}${pseudo}.${property}`,
                      )
                  : undefined,
                onSetGlobalDecl: env.onPcLayerMutate
                  ? (globalTarget, property, rawValue) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'setStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          globalTarget,
                          property,
                          value: parseRawToPcExpr(rawValue),
                        },
                        `Set ${mixin.name} global "${globalTarget}".${property}`,
                      )
                  : undefined,
                onRemoveGlobalDecl: env.onPcLayerMutate
                  ? (globalTarget, property) =>
                      env.onPcLayerMutate!(
                        {
                          op: 'removeStyleMixinNestedDecl',
                          mixinName: mixin.name,
                          ...(activeCombo.length > 0 ? { variantCombo: activeCombo } : {}),
                          globalTarget,
                          property,
                        },
                        `Remove ${mixin.name} global "${globalTarget}".${property}`,
                      )
                  : undefined,
              },
            };
          })()
        : null;

    const batchSummary = isMultiSelect
      ? resolveEditableBatchPcTargets(pcTree, selectedEntityIds, activeSceneIndex)
      : { targets: [], skippedCount: 0 };
    const nonPcDeletableIds =
      isMultiSelect && !pcTree
        ? selectedEntityIds.filter((id) => entityRows.some((e) => e.id === id))
        : [];
    const batchDeleteCount = batchSummary.targets.length || nonPcDeletableIds.length;
    const multiSelectConfig: RightPanelMultiSelectConfig | null = isMultiSelect
      ? {
          items: multiSelectedItems,
          hideChat,
          duplicateCount: env.onPcLayerMutate ? batchSummary.targets.length : 0,
          deleteCount: batchDeleteCount,
          skippedCount: batchSummary.skippedCount,
          onClear: () => studio.actions.selectEntity(null),
          onSoloSelect: (id) => studio.actions.selectEntity(id),
          onRemoveItem: (id) => studio.actions.removeEntitySelection(id),
          onAskAi: () => studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' }),
          onDuplicate:
            batchSummary.targets.length > 0 && env.onPcLayerMutate
              ? () => {
                  env.onPcLayerMutate!(
                    batchSummary.targets.map((t) => ({ op: 'duplicateNode', nodeId: t.sourceId })),
                    `Duplicate ${batchSummary.targets.length} items`,
                  );
                }
              : undefined,
          onDelete:
            batchDeleteCount > 0
              ? () => {
                  if (batchSummary.targets.length > 0 && env.onPcLayerMutate) {
                    env.onPcLayerMutate(
                      batchSummary.targets.map((t) => ({ op: 'deleteNode', nodeId: t.sourceId })),
                      `Delete ${batchSummary.targets.length} items`,
                    );
                    studio.actions.selectEntity(null);
                  } else {
                    for (const id of nonPcDeletableIds) studio.actions.deleteEntity(id);
                  }
                }
              : undefined,
        }
      : null;

    const normPcPath = (p?: string | null) => (p ?? '').replace(/^\/+/, '').replace(/^pc\//, '');
    const activeNormEntry = normPcPath(activeEntryFile);
    const ifaceNormEntry = normPcPath(pcInterface?.entry);
    const treeRootComps =
      pcTree && (!activeNormEntry || normPcPath(pcTree.entry) === activeNormEntry)
        ? pcTree.nodes.filter((n) => n.kind === 'component')
        : [];
    const ifaceMatchesActive =
      !activeNormEntry || !ifaceNormEntry || ifaceNormEntry === activeNormEntry;
    const rawPageComps = ifaceMatchesActive
      ? (pcInterface?.components ?? [])
          .filter((c) => {
            if (!c.file) return true;
            const cf = normPcPath(c.file);
            return activeNormEntry ? cf === activeNormEntry : !ifaceNormEntry || cf === ifaceNormEntry;
          })
          .map((c) => c.name)
      : treeRootComps.map((n) => bareComponentName(n.label) ?? n.label);
    const pageCompNames =
      rawPageComps.length > 0
        ? rawPageComps
        : treeRootComps.map((n) => bareComponentName(n.label) ?? n.label);
    const pageArtboards = pageCompNames.map((name, idx) => {
      const frameId = `frame:${idx}`;
      const rect = stageRects[frameId] ?? null;
      return {
        id: frameId,
        name,
        width: rect ? Math.round(rect.width) : null,
        height: rect ? Math.round(rect.height) : null,
        rect,
      };
    });
    const pageColorTokens = extractColorTokenSwatches(pcInterface).slice(0, 18);
    const pageOverview: PageOverviewData | null =
      !isMultiSelect &&
      !pcDesignData &&
      designSections.length === 0 &&
      (pageArtboards.length > 0 || pageColorTokens.length > 0)
        ? {
            fileLabel: (activeEntryFile ?? project.title).replace(/^pc\//, ''),
            artboards: pageArtboards.map((a) => ({
              id: a.id,
              name: a.name,
              width: a.width,
              height: a.height,
            })),
            swatches: pageColorTokens.map((t) => ({ name: t.name, value: t.value })),
          }
        : null;

    const hideNormalInspector = isMultiSelect || Boolean(styleMixinBundle);

    return {
      width,
      onResize: (nextWidth) =>
        studio.contexts.studioShell.in.panelResized({ side: 'right', width: nextWidth }),
      activeTab,
      hideChat,
      scopeTitle: isMultiSelect
        ? `${selectedEntityIds.length} items selected`
        : selectedStyleMixin
          ? `style ${selectedStyleMixin.name}`
          : scopeTitle,
      canStepBack: isMultiSelect || Boolean(selectedStyleMixin) || scope.kind !== 'project',
      onSelectTab: (tab) => studio.contexts.studioShell.in.rightTabSelected({ tab }),
      onToggleOpen: () => studio.contexts.studioShell.in.panelToggled({ side: 'right' }),
      onStepBack: () => {
        if (selectedStyleMixin) studio.contexts.stage.in.styleMixinSelected({ mixin: null });
        else studio.contexts.selection.in.unwindRequested();
      },
      diagnostics: pcDiagnostics,
      designSections: hideNormalInspector ? EMPTY_INSPECTOR_SECTIONS : designSections,
      propertiesSections: hideNormalInspector ? EMPTY_INSPECTOR_SECTIONS : propertiesSections,
      inspectorCallbacks: {
        onChange: handleInspectorChange,
        onReset: (targetId, controlId) =>
          studio.actions.resetInspectorControl(targetId, controlId),
        onToggleLock: (_targetId, controlId, locked) =>
          studio.actions.toggleInspectorLock(controlId, locked),
        onActivateVariant: handleActivateVariant,
        onJumpToSource: env.onSelectPcPage
          ? (file, comp) => env.onSelectPcPage!(file, comp ?? undefined)
          : undefined,
        onControlDragStateChange: env.onControlDragStateChange,
        onSaveColorToken: env.onSaveColorToken,
        colorTokenTargetLabel,
      },
      statesConfig: hideNormalInspector ? null : statesConfig,
      multiSelectConfig,
      transitionConfig: hideNormalInspector ? null : transitionConfig,
      triggersConfig: isMultiSelect ? null : triggersConfig,
      popoverConfig: hideNormalInspector ? null : popoverConfig,
      pcDesignData: isMultiSelect ? null : pcDesignData,
      pcPropsData: isMultiSelect ? null : pcPropsData,
      pcCallbacks,
      styleMixinData: isMultiSelect ? null : (styleMixinBundle?.data ?? null),
      styleMixinCallbacks: styleMixinBundle?.callbacks,
      pageOverview,
      onFitAll: () => studio.actions.resetZoom(),
      onSelectArtboard: (id) => {
        studio.actions.selectEntity(id);
        const art = pageArtboards.find((a) => a.id === id);
        if (art?.rect) studio.actions.centerBox(art.rect, true);
      },
      messages: EMPTY_MESSAGES,
      pendingAttachments: EMPTY_ATTACHMENTS,
      workingPhase: null,
      onSendFeedback: env.onSendFeedback,
    };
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

    const nextSnap = buildSnapshot();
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
