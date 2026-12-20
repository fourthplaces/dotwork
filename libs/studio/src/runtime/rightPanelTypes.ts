// Shared Right Panel snapshot types & empty sentinel constants.

import type {
  InspectorSection,
  PlaytestStateSnapshot,
  RollMode,
  VariantComboItem,
  VariantItem,
} from '@dotwork/stage-protocol';
import type {
  ActiveSwarmView,
  ChatAgentStepItem,
  ChatAttachmentItem,
  EntityStatesScope,
  InspectorViewCallbacks,
  LiveChatOptionsProps,
  MultiSelectionItem,
  PageOverviewData,
  PcPropertiesPanelCallbacks,
  PcPropertiesPanelData,
  PcStyleMixinInspectorCallbacks,
  PcStyleMixinInspectorData,
  PlaybackCueItem,
  PlaybackDriverItem,
  PreviewEnvProps,
  ProjectSourceChip,
  QueuedMessageItem,
  SwarmModelOptionView,
  SwarmRunSettingsView,
  ThreadBlockActionCallbacks,
  ThreadMessage,
  ThreadViewActivePeer,
  ThreadViewEntry,
} from '@dotwork/ui/metal';
import type { ResponderMode } from '../domains/designer/state.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import type { PcDiagnosticItem } from '../session/types.ts';
import type { StudioMountEnv } from './studioBindingsTypes.ts';

export const EMPTY_INSPECTOR_SECTIONS: InspectorSection[] = [];
export const EMPTY_DIAGNOSTICS: PcDiagnosticItem[] = [];
export const EMPTY_MESSAGES: ThreadMessage[] = [];
export const EMPTY_ATTACHMENTS: ChatAttachmentItem[] = [];
export const NOOP_INSPECTOR_CHANGE = () => {};

export interface RightPanelStatesConfig {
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

export interface RightPanelMultiSelectConfig {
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

export interface RightPanelTransitionConfig {
  title?: string;
  summary?: string | null;
  sections: InspectorSection[];
  defaultOpen?: boolean;
}

export interface RightPanelTriggersConfig {
  stateSections: InspectorSection[];
  drivers: PlaybackDriverItem[];
  cues: PlaybackCueItem[];
  crossingFlash?: boolean;
  flashedCueId?: string | null;
  onDriverChange: (driverId: string, value: number) => void;
  onFireCue: (cueId: string) => void;
}

export interface RightPanelPopoverConfig {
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

export interface RightPanelPinnedThreadConfig {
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

export interface RightPanelSnapshot {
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
