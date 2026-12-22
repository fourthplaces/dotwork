// Narrow zero-React `@dotwork/ui/live-bar` entry point so `@dotwork/live-bar` bundles only
// the Direct-DOM Paperclip Metal primitives and stage overlays it renders (0 React).
export { createStatusToast, type PcDomHandle } from './primitives/StatusToast.pc.dom.ts';
export { mountImpactGalleryView } from './mounts/impactGallery/index.ts';
export { mountAttentionOverlayView } from './mounts/attentionOverlay/index.ts';
export {
  mountPinOverlayStandalone,
  type PinOverlayStandaloneCtx,
  type PinOverlayWidgetOptions,
} from './widgets/pinOverlay.ts';
export {
  createKitButton,
  createKitDot,
  createKitIconButton,
  createKitText,
} from './studio-ui.dotproj/pc/kit-atoms.pc.dom.ts';
export { createKitFloatingPill } from './studio-ui.dotproj/pc/kit-chrome.pc.dom.ts';
export {
  createIconArrowUpRight,
  createIconClose,
  createIconComment,
  createIconSparkles,
  createIconSplit,
  createIconUndo,
} from './studio-ui.dotproj/pc/kit-icons.pc.dom.ts';
export {
  type AttentionHaloSpec,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
  type PinOverlayData,
  type StageDraftPin,
  type StagePinItem,
} from './models.ts';
