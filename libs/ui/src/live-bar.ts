// Narrow `@dotwork/ui/live-bar` entry point so `@dotwork/live-bar` bundles only
// the UI primitives and overlays it renders instead of the full Studio IDE surface.
export { StatusToast, type StatusToastProps } from './primitives/StatusToast.tsx';
export { MetalMount } from './primitives/MetalMount.tsx';
export { mountImpactGalleryView } from './mounts/impactGallery/index.ts';
export { mountAttentionOverlayView } from './mounts/attentionOverlay/index.ts';
export {
  mountPinOverlayStandalone,
  type PinOverlayStandaloneCtx,
  type PinOverlayWidgetOptions,
} from './widgets/pinOverlay.ts';
export {
  KitButton,
  KitDot,
  KitIconButton,
  KitText,
} from './studio-ui.dotproj/pc/kit-atoms.pc.tsx';
export { KitFloatingPill } from './studio-ui.dotproj/pc/kit-chrome.pc.tsx';
export {
  IconArrowUpRight,
  IconClose,
  IconComment,
  IconSparkles,
  IconSplit,
  IconUndo,
} from './studio-ui.dotproj/pc/kit-icons.pc.tsx';
export {
  type AttentionHaloSpec,
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
  type PinOverlayData,
  type StageDraftPin,
  type StagePinItem,
} from './models.ts';
