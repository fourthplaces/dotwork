// Narrow `@dotwork/ui/live-bar` entry point so `@dotwork/live-bar` bundles only
// the UI primitives and overlays it renders instead of the full Studio IDE surface.
export { StatusToast, type StatusToastProps } from './primitives/StatusToast.tsx';
export { MetalMount } from './primitives/MetalMount.tsx';
export { mountImpactGalleryView } from './mounts/impactGallery/index.ts';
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
  AttentionOverlay,
  type AttentionHaloSpec,
  type AttentionOverlayProps,
} from './views/stage/AttentionOverlay.tsx';
export {
  type ImpactGalleryCardItem,
  type ImpactGateBanner,
  type ImpactGraftStrategy,
} from './models.ts';
export {
  PinOverlayLayer,
  type PinOverlayLayerProps,
  type StageDraftPin,
  type StagePinItem,
} from './views/stage/PinOverlayLayer.tsx';
