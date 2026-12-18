// Zero-React Direct-DOM entrypoint for `@dotwork/ui/metal`.
// Exports `createStudioWorkspace`, all 21 compiled `.pcm` Metal mounts, pure Wall-25b DOM widgets,
// models, and pure utilities with ZERO React imports.

export { createStudioWorkspace } from './studio-ui.dotproj/pc/studio-workspace.pc.dom.ts';

export { mountQuickFindModalView } from './mounts/quickFind/index.ts';
export { mountFilesNavPanel } from './mounts/filesNav/index.ts';
export { mountHomeLibraryView } from './mounts/homeLibrary/index.ts';
export { mountStudioModalsView } from './mounts/studioModals/index.ts';
export { mountPreviewHudView } from './mounts/previewHud/index.ts';
export { mountWorkshopBarView } from './mounts/workshopBar/index.ts';
export { mountPipelineUiView } from './mounts/pipelineUi/index.ts';
export { mountHistoryTopBannerView } from './mounts/historyTopBanner/index.ts';
export { mountHistoryReelBarView } from './mounts/historyReelBar/index.ts';
export { mountImpactGalleryView } from './mounts/impactGallery/index.ts';
export { mountThreadViewRoot } from './mounts/threadView/index.ts';
export { mountLeftSidebarView } from './mounts/leftSidebar/index.ts';
export { mountMultiSelectionView } from './mounts/multiSelection/index.ts';
export { mountTransitionSectionView } from './mounts/transitionSection/index.ts';
export { mountTriggersPlaybackView } from './mounts/triggersPlayback/index.ts';
export { mountDesignPopoverView } from './mounts/designPopover/index.ts';
export { mountStatesSectionView } from './mounts/statesSection/index.ts';
export { mountRightPanelView } from './mounts/rightPanel/index.ts';
export { mountAttentionOverlayView } from './mounts/attentionOverlay/index.ts';
export { mountStageChromeView } from './mounts/stageChrome/index.ts';
export { mountStageTopBarView } from './mounts/stageTopBar/index.ts';

export {
  createCanvasMinimapWidget,
  mountCanvasMinimapStandalone,
  type CanvasMinimapStandaloneCtx,
} from './widgets/canvasMinimap.ts';
export {
  createPinOverlayWidget,
  mountPinOverlayStandalone,
  type MountPinThreadFn,
  type PinOverlayStandaloneCtx,
  type PinOverlayWidgetOptions,
} from './widgets/pinOverlay.ts';
export {
  createStageViewportWidget,
  mountStageViewportStandalone,
  type StageViewportData,
  type StageViewportStandaloneCtx,
} from './widgets/stageViewport.ts';
export {
  createPcPropertiesExtern,
  type PcPropertiesSlotBundle,
  type PcPropertiesSlotCallbacks,
} from './widgets/pcPropertiesEditor.ts';
export {
  createChatThreadStreamExtern,
  type ChatThreadStreamCallbacks,
  type ChatThreadStreamData,
} from './widgets/chatThreadStream.ts';
export {
  createColorPickerWidget,
  mountColorPickerStandalone,
  type ColorPickerStandaloneCtx,
  type ColorPickerWidgetOptions,
} from './widgets/colorPicker.ts';
export {
  createInspectorEngineExtern,
  mountInspectorEngineStandalone,
  type InspectorEngineData,
  type InspectorEngineStandaloneCtx,
} from './widgets/inspectorEngine.ts';
export {
  createDoodleCanvasExtern,
  type DoodleCanvasController,
  type DoodleCanvasHandle,
} from './widgets/doodleCanvas.ts';
export {
  createLayerTreeInteractionsExtern,
  createNestedMountExtern,
  createPanelResizeGripExtern,
  createRevealIconButton,
  type LayerTreeInteractionsHandlers,
} from './widgets/panelChrome.ts';
export {
  renderStageContextMenu,
  renderStageDockTrays,
  type StageContextMenuDivider,
  type StageContextMenuEntry,
  type StageContextMenuItem,
  type StageContextMenuSpec,
  type StageDockProgressSpec,
  type StageDockProposalItem,
  type StageDockTraysSpec,
} from './widgets/stageOverlays.ts';
export {
  createThreadFileAttachExtern,
  createThreadRichBodyExtern,
  mountThreadRichBodyStandalone,
  type ThreadRichBodyStandaloneCtx,
} from './widgets/threadRichBody.ts';

export * from './models.ts';
export {
  AI_STANDARD_ROWS,
  DEFAULT_AI_STANDARDS,
  cycleReadabilityPolicy,
  filterStandardRows,
  formatReadabilityLabel,
  formatStandardsToml,
  type AiStandardRowMeta,
  type AiStandardSwitchKey,
  type AiStandardsConfig,
  type AiStandardsPosture,
  type ContrastPolicy,
} from './views/modals/aiStandardsModel.ts';
export {
  SEARCH_BUCKETS,
  buildQuickFindIndex,
  inferItemBuckets,
  searchQuickFindIndex,
  type QuickFindIndex,
  type ScoredQuickFindResult,
  type SearchBucket,
  type SearchBucketId,
  type SearchableQuickFindItem,
} from './views/modals/quickFindIndex.ts';
