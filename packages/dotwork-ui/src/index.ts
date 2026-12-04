// Single public front door for @dotwork/ui (enforced by scripts/check-walls.mjs).

export { FloatingPanel, type FloatingPanelProps } from './primitives/FloatingPanel.tsx';
export { IconButton, type IconButtonProps } from './primitives/IconButton.tsx';
export { SegmentedControl, type SegmentedOption } from './primitives/SegmentedControl.tsx';
export { MotesSpinner } from './primitives/MotesSpinner.tsx';
export { Modal } from './primitives/Modal.tsx';
export { StatusToast } from './primitives/StatusToast.tsx';

export { StageShell, type StageWheelPayload } from './views/stage/StageShell.tsx';
export { ToolsLayer, type ToolsLayerProps, type StagePinItem, type StageDraftPin } from './views/stage/ToolsLayer.tsx';
export { Selectable, type SelectableProps } from './views/stage/Selectable.tsx';
export { StageChrome, type StageChromeProps, type HistoryStepItem } from './views/stage/StageChrome.tsx';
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

export { LeftEntitiesPanel, type LeftEntitiesPanelProps, type LeftEntityItem } from './views/panels/LeftEntitiesPanel.tsx';
export {
  RightDesignerPanel,
  type RightDesignerPanelProps,
  type ThreadMessage,
  type ChatAttachmentItem,
  type ChatChoiceItem,
} from './views/panels/RightDesignerPanel.tsx';
export { InspectorView, type InspectorViewProps } from './views/panels/InspectorView.tsx';
export {
  StatesSection,
  type StatesSectionProps,
  type EntityStatesScope,
  type EntityStateOption,
} from './views/panels/StatesSection.tsx';
export { DesignPopover, type DesignPopoverProps } from './views/panels/DesignPopover.tsx';
export { HomeLibrary, type HomeProjectCard } from './views/panels/HomeLibrary.tsx';

export { ColoursModal } from './views/modals/ColoursModal.tsx';
export { JsonDrawer } from './views/modals/JsonDrawer.tsx';
export { DoodleOverlay } from './views/modals/DoodleOverlay.tsx';
export { NewProjectModal } from './views/modals/NewProjectModal.tsx';
export { RefinementsModal, type RefinementItem } from './views/modals/RefinementsModal.tsx';
