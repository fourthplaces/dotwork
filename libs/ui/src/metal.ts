// Zero-React Direct-DOM entrypoint for `@dotwork/ui/metal`.
// Exports `createStudioWorkspace`, all 21 compiled `.pcm` Metal mounts, pure Wall-25b DOM widgets,
// models, and pure utilities with ZERO React imports.

export {
  createStudioViewportShell,
  createStudioWorkspace,
  type PcDomHandle,
} from './studio-ui.dotproj/pc/studio-workspace.pc.dom.ts';
export {
  createPanelRevealRail,
  createViewportDropOverlay,
} from './studio-ui.dotproj/pc/stage-overlays.pc.dom.ts';
export {
  createDesktopBlankCanvas,
  createDesktopContextMenu,
  createDesktopContextMenuDivider,
  createDesktopContextMenuRow,
  createDesktopDocTabItem,
  createDesktopDropActionBar,
  createDesktopDropActionItem,
  createDesktopEmbedLauncher,
  createDesktopEmbedSessionRow,
  createDesktopEmbedStageRoot,
  createDesktopEmbedStatus,
  createDesktopExportGroup,
  createDesktopExportPopover,
  createDesktopExportProgressToast,
  createDesktopFormatChip,
  createDesktopGalleryShell,
  createDesktopIngestModal,
  createDesktopMiniPill,
  createDesktopPipelineBar,
  createDesktopPipelineStepChip,
  createDesktopProjectCard,
  createDesktopShellRoot,
  createDesktopStarterBtn,
  createDesktopTabPane,
  createDesktopTabStrip,
} from './studio-ui.dotproj/pc/desktop-shell.pc.dom.ts';
export {
  createDesktopHistoryRow,
  createDesktopLogEntryRow,
  createDesktopPcDiagRow,
  createDesktopProjectDrawer,
  createDesktopSourceRow,
  createDesktopStyleCard,
  createDesktopStylePickerModal,
  createDesktopSynthesisModal,
  createDesktopSynthStepRow,
} from './studio-ui.dotproj/pc/desktop-media-panels.pc.dom.ts';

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
export { mountStageContextMenuView } from './mounts/stageContextMenu/index.ts';
export { mountInlineSelectionPromptView } from './mounts/inlineSelectionPrompt/index.ts';
export { mountCodeExportDrawerView } from './mounts/codeExportDrawer/index.ts';
export { mountVariationsGalleryView } from './mounts/variationsGallery/index.ts';
export { mountStageDockTraysView } from './mounts/stageDockTrays/index.ts';
export { mountPcPropertiesView } from './mounts/pcProperties/index.ts';
export { mountInspectorEngineView } from './mounts/inspectorEngine/index.ts';
export { mountChatThreadStreamView } from './mounts/chatThreadStream/index.ts';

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
  createColorPickerLeafExtern,
  createColorPickerWidget,
  type ColorPickerLeafCallbacks,
  type ColorPickerLeafData,
  type ColorPickerWidgetOptions,
} from './widgets/colorPicker.ts';
export {
  createDoodleCanvasExtern,
  type DoodleCanvasController,
  type DoodleCanvasHandle,
} from './widgets/doodleCanvas.ts';
export {
  createLayerTreeInteractionsExtern,
  createNestedMountExtern,
  createPanelResizeGripExtern,
  type LayerTreeInteractionsHandlers,
} from './widgets/panelChrome.ts';
export {
  createDoodlePreviewSvgExtern,
  createThreadFileAttachExtern,
  type DoodlePreviewLeafData,
} from './widgets/threadRichBody.ts';

export * from './models.ts';
