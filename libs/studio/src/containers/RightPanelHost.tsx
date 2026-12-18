import { useCallback, useRef } from 'react';
import {
  createChatThreadStreamExtern,
  createInspectorEngineExtern,
  createNestedMountExtern,
  createPanelResizeGripExtern,
  createPcPropertiesExtern,
  createThreadFileAttachExtern,
  createThreadRichBodyExtern,
  MetalMount,
  mountDesignPopoverView,
  mountMultiSelectionView,
  mountRightPanelView,
  mountStatesSectionView,
  mountThreadViewRoot,
  mountTransitionSectionView,
  mountTriggersPlaybackView,
  type ActiveSwarmView,
  type ChatAgentStepItem,
  type ChatAttachmentItem,
  type EntityStatesScope,
  type InspectorViewCallbacks,
  type LiveChatOptionsProps,
  type MultiSelectionItem,
  type PageOverviewData,
  type PcPropertiesPanelCallbacks,
  type PcPropertiesPanelData,
  type PcStyleMixinInspectorCallbacks,
  type PcStyleMixinInspectorData,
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
} from '@dotwork/ui';
import type {
  InspectorControlValue,
  InspectorSection,
  PlaytestStateSnapshot,
  RollMode,
  VariantComboItem,
  VariantItem,
} from '@dotwork/stage-protocol';
import type { ResponderMode } from '../domains/designer/state.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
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
  createMultiSelectionContext,
  type MultiSelectionContextHandle,
} from '../machines/contexts/multiSelection.gen.ts';
import { multiSelectionPure } from '../machines/contexts/multiSelection.pure.ts';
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
import {
  createDesignPopoverContext,
  type DesignPopoverContextHandle,
} from '../machines/contexts/designPopover.gen.ts';
import { designPopoverPure } from '../machines/contexts/designPopover.pure.ts';
import {
  createThreadViewContext,
  type ThreadViewContextHandle,
} from '../machines/contexts/threadView.gen.ts';
import { threadViewPure } from '../machines/contexts/threadView.pure.ts';

export type RightPanelHostStatesConfig = {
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
};

export type RightPanelHostMultiSelectConfig = {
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
};

export type RightPanelHostTransitionConfig = {
  title?: string;
  summary?: string | null;
  sections: InspectorSection[];
  defaultOpen?: boolean;
};

export type RightPanelHostTriggersConfig = {
  stateSections: InspectorSection[];
  drivers: PlaybackDriverItem[];
  cues: PlaybackCueItem[];
  crossingFlash?: boolean;
  flashedCueId?: string | null;
  onDriverChange: (driverId: string, value: number) => void;
  onFireCue: (cueId: string) => void;
};

export type RightPanelHostPopoverConfig = {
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
};

export type RightPanelHostPinnedThreadConfig = {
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
};

export type RightPanelMetalHostProps = {
  width: number;
  onResize: (width: number) => void;
  activeTab: RightPanelTab;
  hideChat?: boolean;
  scopeTitle: string;
  canStepBack: boolean;
  onSelectTab: (tab: RightPanelTab) => void;
  onToggleOpen: () => void;
  onStepBack: () => void;

  designSections: InspectorSection[];
  propertiesSections: InspectorSection[];
  inspectorCallbacks: InspectorViewCallbacks;

  statesConfig?: RightPanelHostStatesConfig | null;
  multiSelectConfig?: RightPanelHostMultiSelectConfig | null;
  transitionConfig?: RightPanelHostTransitionConfig | null;
  triggersConfig?: RightPanelHostTriggersConfig | null;
  popoverConfig?: RightPanelHostPopoverConfig | null;

  pcDesignData?: PcPropertiesPanelData | null;
  pcPropsData?: PcPropertiesPanelData | null;
  pcCallbacks?: PcPropertiesPanelCallbacks;
  styleMixinData?: PcStyleMixinInspectorData | null;
  styleMixinCallbacks?: PcStyleMixinInspectorCallbacks;
  pageOverview?: PageOverviewData | null;
  onFitAll?: () => void;
  onSelectArtboard?: (id: string) => void;

  // Chat tab props
  messages: ThreadMessage[];
  pinnedThread?: RightPanelHostPinnedThreadConfig | null;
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
  onUploadFile?: (file: File) => void;
  onClearSelectedLayer?: () => void;
  onClearDoodles?: () => void;
  onToggleDoodlesDimmed?: () => void;
  onUndoEdit?: () => void;
  onPickChoice?: (choiceId: string) => void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
};

interface RightPanelBundle {
  group: MachineGroup;
  rp: RightPanelContextHandle;
  states: StatesSectionContextHandle;
  multi: MultiSelectionContextHandle;
  trans: TransitionSectionContextHandle;
  trig: TriggersPlaybackContextHandle;
  pop: DesignPopoverContextHandle;
  thread: ThreadViewContextHandle;
}

export function RightPanelMetalHost(props: RightPanelMetalHostProps) {
  const propsRef = useRef(props);
  propsRef.current = props;
  const revRef = useRef(0);
  revRef.current += 1;

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const rp = createRightPanelContext({ pure: rightPanelPure, group });
    const states = createStatesSectionContext({ pure: statesSectionPure, group });
    const multi = createMultiSelectionContext({ pure: multiSelectionPure, group });
    const trans = createTransitionSectionContext({ pure: transitionSectionPure, group });
    const trig = createTriggersPlaybackContext({ pure: triggersPlaybackPure, group });
    const pop = createDesignPopoverContext({ pure: designPopoverPure, group });
    const thread = createThreadViewContext({ pure: threadViewPure, group });
    return {
      ctx: { group, rp, states, multi, trans, trig, pop, thread },
      dispose: () => group.dispose(),
    };
  }, []);

  const onSync = useCallback((b: RightPanelBundle) => {
    const p = propsRef.current;

    b.rp.in.synced({
      width: Math.round(p.width || 300),
      activeTab: p.activeTab,
      hideChat: Boolean(p.hideChat),
      scopeTitle: p.scopeTitle,
      canStepBack: p.canStepBack,
      designSections: p.designSections,
      propertiesSections: p.propertiesSections,
      hasStatesSection: Boolean(p.statesConfig),
      hasMultiSelect: Boolean(p.multiSelectConfig),
      hasPcDesignOrFooter: Boolean(p.styleMixinData || p.pcDesignData || p.pageOverview),
      hasTransitionSection: Boolean(p.transitionConfig && p.transitionConfig.sections.length > 0),
      hasPcPropsFooter: Boolean(p.pcPropsData),
      hasTriggersSection: Boolean(p.triggersConfig),
      hasDesignPopover: Boolean(p.popoverConfig),
      hasPinnedThread: Boolean(p.pinnedThread),
      messageCount: p.messages.length,
      pendingAttachments: p.pendingAttachments,
      liveAgentSteps: p.liveAgentSteps ?? [],
      workingPhase: p.workingPhase,
      agentBusy: Boolean(p.agentBusy),
      queuedMessages: p.queuedMessages ?? [],
      activeSwarm: p.activeSwarm ?? null,
      runSettings: p.runSettings ?? null,
      availableModels: p.availableModels ?? [],
      responderMode: p.responderMode ?? null,
      responderStatusLabel: p.responderStatusLabel ?? null,
      typingLabels: p.typingLabels ?? [],
      seenBy: p.seenBy ?? [],
      selectedLayerLabel: p.selectedLayerLabel ?? null,
      doodleStrokeCount: p.doodleStrokeCount ?? 0,
      doodlesDimmed: Boolean(p.doodlesDimmed),
      canSendFeedback: Boolean(p.onSendFeedback),
      slotRev: revRef.current,
    });

    if (p.statesConfig) {
      const s = p.statesConfig;
      b.states.in.synced({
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

    if (p.multiSelectConfig) {
      const m = p.multiSelectConfig;
      b.multi.in.synced({
        items: m.items,
        hideChat: Boolean(m.hideChat),
        duplicateCount: m.duplicateCount,
        deleteCount: m.deleteCount,
        skippedCount: m.skippedCount,
        canDuplicate: Boolean(m.onDuplicate),
        canDelete: Boolean(m.onDelete),
      });
    }

    if (p.transitionConfig) {
      b.trans.in.synced({
        title: p.transitionConfig.title || 'Transition',
        summary: p.transitionConfig.summary ?? null,
        sections: p.transitionConfig.sections,
        defaultOpen: Boolean(p.transitionConfig.defaultOpen),
      });
    }

    if (p.triggersConfig) {
      b.trig.in.synced({
        stateSections: p.triggersConfig.stateSections,
        drivers: p.triggersConfig.drivers,
        cues: p.triggersConfig.cues,
        crossingFlash: Boolean(p.triggersConfig.crossingFlash),
        flashedCueId: p.triggersConfig.flashedCueId ?? null,
        defaultOpen: true,
      });
    }

    if (p.popoverConfig) {
      b.pop.in.synced({
        kind: p.popoverConfig.kind,
        playtest: p.popoverConfig.playtest,
        rollMode: p.popoverConfig.rollMode,
        morphAlpha: p.popoverConfig.morphAlpha,
        transitionSections: p.popoverConfig.transitionSections,
        transitionTitle: p.popoverConfig.transitionTitle ?? null,
      });
    }

    if (p.pinnedThread) {
      const pt = p.pinnedThread;
      b.thread.in.synced({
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
      });
    }
  }, []);

  const onConnect = useCallback((b: RightPanelBundle) => {
    return b.group.bus.subscribe((fact, payload) => {
      const p = propsRef.current;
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
          if (d.emitAsFeedback && p.onSendFeedback) {
            void p.onSendFeedback(text);
          } else if (d.emitAsQueue && p.onQueueMessage) {
            p.onQueueMessage(text);
          } else {
            p.onSendMessage?.(text);
          }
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
        case 'rightPanel/rpModelSelected':
          p.onUpdateRunSettings?.({ workerModels: [String(d.emitModelId ?? '')] });
          break;
        case 'rightPanel/rpExperimentBoldToggled':
          p.onUpdateRunSettings?.({ experimentBold: Boolean(d.emitBold) });
          break;

        // Nested StatesSection facts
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

        // Nested MultiSelection facts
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

        // Nested TriggersPlayback facts
        case 'triggersPlayback/tpDriverChanged':
          p.triggersConfig?.onDriverChange(
            String(d.emitDriverId ?? ''),
            Number(d.emitDriverValue ?? 0),
          );
          break;
        case 'triggersPlayback/tpCueFired':
          p.triggersConfig?.onFireCue(String(d.emitCueId ?? ''));
          break;

        // Nested DesignPopover facts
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

        // Nested Pinned ThreadView facts
        case 'threadView/tvReplySubmitted': {
          const text = String(d.emitText ?? '').trim();
          if (text) {
            p.pinnedThread?.onTypingChange?.(false);
            p.pinnedThread?.onReply(text);
          }
          break;
        }
        case 'threadView/tvTypingChanged':
          p.pinnedThread?.onTypingChange?.(Boolean(d.emitTyping));
          break;
        case 'threadView/tvResolveToggled':
          p.pinnedThread?.onToggleResolve();
          break;
        case 'threadView/tvCancelRequested':
          p.pinnedThread?.onCancelActive?.();
          break;
        case 'threadView/tvRevertRequested': {
          const txId = String(d.emitTxId ?? '');
          if (txId) {
            p.pinnedThread?.onRevertTx?.(txId, (d.emitTxGroupId as string | null) ?? null);
          }
          break;
        }
      }
    });
  }, []);

  const mountFn = useCallback((rootEl: Element, b: RightPanelBundle) => {
    const inspExtern = createInspectorEngineExtern(() => propsRef.current.inspectorCallbacks);
    return mountRightPanelView(rootEl, b.rp, {
      externs: {
        '@dotwork/ui/RightResizeGrip': createPanelResizeGripExtern('right', () => ({
          width: propsRef.current.width,
          minWidth: 240,
          maxWidth: 560,
          onResize: (w) => propsRef.current.onResize(w),
        })),
        '@dotwork/ui/StatesSlot': createNestedMountExtern((el) =>
          mountStatesSectionView(el, b.states),
        ),
        '@dotwork/ui/InspectorEngine': inspExtern,
        '@dotwork/ui/MultiSelectSlot': createNestedMountExtern((el) =>
          mountMultiSelectionView(el, b.multi),
        ),
        '@dotwork/ui/PcDesignSlot': createPcPropertiesExtern(
          () => ({
            pcDesign: propsRef.current.pcDesignData,
            styleMixin: propsRef.current.styleMixinData,
            pageOverview: propsRef.current.pageOverview,
          }),
          () => ({
            pcCallbacks: propsRef.current.pcCallbacks,
            mixinCallbacks: propsRef.current.styleMixinCallbacks,
            onFitAll: propsRef.current.onFitAll,
            onSelectArtboard: propsRef.current.onSelectArtboard,
          }),
          'design',
        ),
        '@dotwork/ui/TransitionSlot': createNestedMountExtern((el) =>
          mountTransitionSectionView(el, b.trans, {
            externs: { '@dotwork/ui/InspectorEngine': inspExtern },
          }),
        ),
        '@dotwork/ui/PropsInspectorEngine': inspExtern,
        '@dotwork/ui/PcPropsSlot': createPcPropertiesExtern(
          () => ({ pcProperties: propsRef.current.pcPropsData }),
          () => ({ pcCallbacks: propsRef.current.pcCallbacks }),
          'properties',
        ),
        '@dotwork/ui/TriggersSlot': createNestedMountExtern((el) =>
          mountTriggersPlaybackView(el, b.trig, {
            externs: { '@dotwork/ui/InspectorEngine': inspExtern },
          }),
        ),
        '@dotwork/ui/PinnedThreadSlot': createNestedMountExtern((el) =>
          mountThreadViewRoot(el, b.thread, {
            externs: {
              '@dotwork/ui/ThreadRichBody': createThreadRichBodyExtern(
                () => propsRef.current.threadBlockCallbacks ?? {},
              ),
              '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
                () => propsRef.current.pinnedThread?.onUploadFile,
              ),
            },
          }),
        ),
        '@dotwork/ui/ChatThreadStream': createChatThreadStreamExtern(
          () => ({
            messages: propsRef.current.messages,
            projectSources: propsRef.current.projectSources,
            liveOptions: propsRef.current.liveOptions,
            canUndoEdit: propsRef.current.canUndoEdit,
            doodleStrokeCount: propsRef.current.doodleStrokeCount,
            pinResolveAction: propsRef.current.pinResolveAction
              ? {
                  resolved: propsRef.current.pinResolveAction.resolved,
                  claimedBy: propsRef.current.pinResolveAction.claimedBy,
                }
              : null,
          }),
          () => ({
            ...(propsRef.current.threadBlockCallbacks ?? {}),
            onPickChoice: (id) => propsRef.current.onPickChoice?.(id),
            onQuickReply: (prompt) => propsRef.current.onSendMessage?.(prompt),
            onOpenLightbox: (url, label) => b.rp.in.lightboxOpened({ url, label }),
            onUndoEdit: () => propsRef.current.onUndoEdit?.(),
            onClearDoodles: () => propsRef.current.onClearDoodles?.(),
            onTogglePinResolve: () => propsRef.current.pinResolveAction?.onToggle(),
          }),
        ),
        '@dotwork/ui/ThreadFileAttach': createThreadFileAttachExtern(
          () => propsRef.current.onUploadFile,
        ),
        '@dotwork/ui/DesignPopoverSlot': createNestedMountExtern((el) =>
          mountDesignPopoverView(el, b.pop, {
            externs: { '@dotwork/ui/InspectorEngine': inspExtern },
          }),
        ),
        '@dotwork/ui/BelowPanelSlot': () => {
          const el = document.createElement('div');
          return { root: el, update() {}, destroy() { el.remove(); } };
        },
      },
    });
  }, []);

  return (
    <MetalMount
      createRuntime={createRuntime}
      mount={mountFn}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}
