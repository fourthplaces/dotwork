// Single public front door for @dotwork/ui (enforced by scripts/check-walls.mjs).

export { FloatingPanel, type FloatingPanelProps } from './primitives/FloatingPanel.tsx';
export {
  AnchoredPopover,
  type AnchoredPopoverProps,
  type AnchoredPopoverPlacement,
} from './primitives/AnchoredPopover.tsx';
export {
  TokenAutocompleteMenu,
  type TokenAutocompleteMenuProps,
} from './primitives/TokenAutocompleteMenu.tsx';
export { IconButton, type IconButtonProps } from './primitives/IconButton.tsx';
export { SegmentedControl, type SegmentedOption } from './primitives/SegmentedControl.tsx';
export { MotesSpinner } from './primitives/MotesSpinner.tsx';
export { Modal } from './primitives/Modal.tsx';
export { IconHistory, IconMinus, IconPlus } from './primitives/Icons.tsx';
export { StatusToast } from './primitives/StatusToast.tsx';

export { StageShell, type StageWheelPayload } from './views/stage/StageShell.tsx';
export {
  ToolsLayer,
  DOTWORK_COMPONENT_DRAG_MIME,
  type ToolsLayerProps,
  type StagePinItem,
  type StageDraftPin,
  type StageDoodleStroke,
  type StageFrameHeader,
  type StageMarqueeSelectPayload,
} from './views/stage/ToolsLayer.tsx';
export {
  Selectable,
  type SelectableProps,
  type SelectableAccentColor,
} from './views/stage/Selectable.tsx';
export {
  StageChrome,
  type StageChromeProps,
  type HistoryStepItem,
  type StageFilmstripFrame,
  type StagePlaytestPill,
} from './views/stage/StageChrome.tsx';
export {
  ComponentWorkshopBar,
  type ComponentWorkshopBarProps,
  type WorkshopExclusiveGroup,
  type WorkshopFlagVariant,
} from './views/stage/ComponentWorkshopBar.tsx';
export {
  HistoryTopBanner,
  HistoryReelBar,
  type HistoryTopBannerProps,
  type HistoryReelBarProps,
  type HistoryReelBeatItem,
} from './views/stage/HistoryReelBar.tsx';
export {
  ImpactGalleryDrawer,
  type ImpactGalleryDrawerProps,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
} from './views/stage/ImpactGalleryDrawer.tsx';
export {
  PreviewHud,
  type PreviewHudProps,
  type PreviewCanvasOption,
  type PreviewViewportOption,
} from './views/stage/PreviewHud.tsx';
export { CanvasBoardLayer, type CanvasBoardLayerProps } from './views/stage/CanvasBoardLayer.tsx';
export {
  PipelineStrip,
  type PipelineStripProps,
  type PipelineStageId,
  type PipelineStudyOption,
} from './views/stage/PipelineStrip.tsx';
export {
  LayersDrawer,
  type LayersDrawerProps,
  type PipelineLayerCardItem,
} from './views/stage/LayersDrawer.tsx';

export {
  LeftFilesNavigator,
  type LeftFileDeletePolicy,
  type LeftFileRefactorPreview,
  type LeftFilesNavigatorProps,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
} from './views/panels/LeftFilesNavigator.tsx';
export {
  InspectorNoticeCard,
  InspectorNoticeActionBtn,
  type InspectorNoticeCardProps,
  type InspectorNoticeActionBtnProps,
} from './studio-ui.dotproj/pc/right-panel.pc.tsx';
export {
  LeftEntitiesPanel,
  type LeftAvailableComponent,
  type LeftComponentDefinition,
  type LeftComponentUsage,
  type LeftEntitiesPanelProps,
  type LeftEntityItem,
  type LeftEngineOption,
  type LeftLayerTreeActions,
  type LeftSidebarSection,
  type LeftSidebarSectionItem,
} from './views/panels/LeftEntitiesPanel.tsx';
export {
  ThreadView,
  type ThreadViewProps,
  type ThreadViewEntry,
  type ThreadViewStep,
  type ThreadViewActivePeer,
  type ThreadBlockActionCallbacks,
  type ThreadViewBlobRef,
  type ThreadViewBlock,
  type ThreadViewPromptKind,
  type ThreadViewPromptOption,
  type ThreadViewPromptSliderSpec,
  type ThreadViewPromptAnswer,
  type ThreadViewGalleryItem,
} from './views/room/ThreadView.tsx';
export { EntryRichBody, AttachmentBlockChip } from './views/room/ThreadBlocks.tsx';
export {
  AttentionOverlay,
  type AttentionOverlayProps,
  type AttentionHaloSpec,
  type AttentionEdgeArrowSpec,
  type AttentionTourSpec,
  type AttentionNudgeSpec,
} from './views/stage/AttentionOverlay.tsx';
export {
  RightDesignerPanel,
  type RightPanelTab,
  type RightDesignerPanelProps,
  type LiveChatOptionItem,
  type LiveChatOptionsProps,
  type ThreadMessage,
  type ChatAttachmentItem,
  type ChatChoiceItem,
  type ChatAgentStepItem,
  type QueuedMessageItem,
} from './views/panels/RightDesignerPanel.tsx';
export { InspectorView, type InspectorViewProps } from './views/panels/InspectorView.tsx';
export {
  MultiSelectionPanel,
  type MultiSelectionItem,
  type MultiSelectionPanelProps,
} from './views/panels/MultiSelectionPanel.tsx';
export {
  ColorPickerControl,
  type ColorPickerControlProps,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from './views/panels/ColorPickerControl.tsx';
export {
  PcPropertiesPanel,
  type PcPropertiesPanelMode,
  type PcPropertiesPanelProps,
  type PcTargetSibling,
  type PcInspectorStyleItem,
  type PcInspectorAttrItem,
  type PcInspectorUsedByItem,
  type PcInspectorFrameBounds,
  type PcInspectorSlotInfo,
  type PcInspectorWarningItem,
  type PcInspectorDiagnosticItem,
  type PcInspectorPseudoStyleGroup,
  type PcInspectorGlobalStyleGroup,
} from './views/panels/PcPropertiesPanel.tsx';
export {
  PcStyleMixinInspector,
  type PcStyleMixinInspectorProps,
} from './views/panels/PcStyleMixinInspector.tsx';
export {
  StatesSection,
  StatesSection as VariantsSection,
  type StatesSectionProps,
  type StatesSectionProps as VariantsSectionProps,
  type EntityStatesScope,
  type EntityStateOption,
  type PreviewEnvOption,
  type PreviewEnvProps,
} from './views/panels/StatesSection.tsx';
export {
  TransitionSection,
  type TransitionSectionProps,
} from './views/panels/TransitionSection.tsx';
export {
  TriggersPlaybackSection,
  type PlaybackCueItem,
  type PlaybackDriverItem,
  type TriggersPlaybackSectionProps,
} from './views/panels/TriggersPlaybackSection.tsx';
export {
  InspectorDiagnosticsBar,
  type InspectorDiagnosticEntry,
  type InspectorDiagnosticsBarProps,
} from './views/panels/InspectorDiagnosticsBar.tsx';
export { DesignPopover, type DesignPopoverProps } from './views/panels/DesignPopover.tsx';
export {
  HomeLibrary,
  type HomeProjectCard,
  type HomeWorkspaceCard,
  type HomeWorkspaceKind,
} from './views/panels/HomeLibrary.tsx';

export { ColoursModal } from './views/modals/ColoursModal.tsx';
export { DoodleOverlay } from './views/modals/DoodleOverlay.tsx';
export { NewProjectModal } from './views/modals/NewProjectModal.tsx';
export { RefinementsModal, type RefinementItem } from './views/modals/RefinementsModal.tsx';
export {
  ShortcutsModal,
  type ShortcutsModalProps,
  type ShortcutDisplayItem,
} from './views/modals/ShortcutsModal.tsx';
export {
  PresenceCluster,
  PresenceAvatar,
  DiagnosticsBadge,
  DiagnosticsPopover,
  DiagnosticRow,
  GlobalModePill,
  type PresenceClusterProps,
  type PresenceAvatarProps,
  type DiagnosticsBadgeProps,
  type DiagnosticsPopoverProps,
  type DiagnosticRowProps,
  type GlobalModePillProps,
} from './studio-ui.dotproj/pc/chat-room.pc.tsx';
export {
  InspectorControlRow,
  InspectorSliderBar,
  InspectorSwatchChip,
  BoardNodeCard,
  ActivityRow,
  type InspectorControlRowProps,
  type InspectorSliderBarProps,
  type InspectorSwatchChipProps,
  type BoardNodeCardProps,
  type ActivityRowProps,
} from './studio-ui.dotproj/pc/inspector-board.pc.tsx';
export {
  DesktopTabBar,
  DesktopTab,
  DesktopActionBtn,
  ExportPopoverCard,
  ExportFormatChip,
  type DesktopTabBarProps,
  type DesktopTabProps,
  type DesktopActionBtnProps,
  type ExportPopoverCardProps,
  type ExportFormatChipProps,
} from './studio-ui.dotproj/pc/desktop-chrome.pc.tsx';
export {
  StudioWorkspace,
  type StudioWorkspaceProps,
} from './studio-ui.dotproj/pc/studio-workspace.pc.tsx';
export {
  DesktopWindow,
  type DesktopWindowProps,
} from './studio-ui.dotproj/pc/desktop-window.pc.tsx';
export {
  StageToolbarPill,
  StageToolBtn,
  StageToolSep,
  StagePresenceGroup,
  StageModeSegmented,
  StageModeBtn,
  type StageToolbarPillProps,
  type StageToolBtnProps,
  type StageToolSepProps,
  type StagePresenceGroupProps,
  type StageModeSegmentedProps,
  type StageModeBtnProps,
} from './studio-ui.dotproj/pc/stage-chrome.pc.tsx';
export {
  Panel,
  PopoverSurface,
  MenuRow,
  MenuDivider,
  BadgePill,
  SidebarSectionPanel,
  type PanelProps,
  type PopoverSurfaceProps,
  type MenuRowProps,
  type BadgePillProps,
  type SidebarSectionPanelProps,
} from './studio-ui.dotproj/pc/primitives.pc.tsx';
export {
  InspectorPanelRoot,
  InspectorEmptyState,
  InspectorSection,
  InspectorRow,
  InspectorRowHeader,
  InspectorLabel,
  InspectorValue,
  InspectorLockBtn,
  InspectorProvenanceChip,
  InspectorSlider,
  InspectorNumberBox,
  InspectorPairedGrid,
  InspectorAngleField,
  InspectorSegmented,
  InspectorSegmentedOption,
  InspectorSelect,
  InspectorToggle,
  InspectorColorChip,
  InspectorSwatchGrid,
  InspectorSwatchBtn,
  InspectorTextInput,
  InspectorSeedRow,
  InspectorMicroBtn,
  InspectorPillGroup,
  InspectorPill,
  InspectorActionBtn,
  InspectorDeclRow,
  type InspectorPanelRootProps,
  type InspectorEmptyStateProps,
  type InspectorSectionProps,
  type InspectorRowProps,
  type InspectorRowHeaderProps,
  type InspectorLabelProps,
  type InspectorValueProps,
  type InspectorLockBtnProps,
  type InspectorProvenanceChipProps,
  type InspectorSliderProps,
  type InspectorNumberBoxProps,
  type InspectorPairedGridProps,
  type InspectorAngleFieldProps,
  type InspectorSegmentedProps,
  type InspectorSegmentedOptionProps,
  type InspectorSelectProps,
  type InspectorToggleProps,
  type InspectorColorChipProps,
  type InspectorSwatchGridProps,
  type InspectorSwatchBtnProps,
  type InspectorTextInputProps,
  type InspectorSeedRowProps,
  type InspectorMicroBtnProps,
  type InspectorPillGroupProps,
  type InspectorPillProps,
  type InspectorActionBtnProps,
  type InspectorDeclRowProps,
} from './studio-ui.dotproj/pc/inspector-controls.pc.tsx';
