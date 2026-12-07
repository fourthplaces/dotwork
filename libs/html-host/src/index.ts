// Public front door for `@dotwork/html-host`.
export {
  HTML_AI_MANIFEST,
  HTML_CANVAS_TOOLS,
  HTML_ENGINE_CAPABILITIES,
  createHtmlStageHost,
  htmlDropActions,
  htmlEnginePlugin,
  type HtmlStageHostOptions,
} from './htmlStageHost.ts';
export {
  HtmlPatchSurface,
  formatCssRuleText,
  rewriteArtboardMediaRule,
  type HtmlPatchSurfaceOptions,
  type LiveChildMount,
} from './patcher.ts';
export {
  HtmlMountManager,
  normalizeCssColorPreservingAlpha,
  type MountSpec,
} from './mountManager.ts';
export {
  computeElementMatrixToRoot,
  transformOverlayShape,
  transformPoint2D,
  invertPoint2D,
  type Affine2D,
} from './interaction.ts';
export {
  htmlPcStyleSchema,
  buildHtmlStyleSections,
  buildHtmlStyleMutation,
  buildHtmlStyleResetMutation,
  extractHtmlTokenChips,
  isHtmlStyleControlId,
  type HtmlTokenChipBuckets,
} from './htmlStyleSchema.ts';
export {
  htmlSelectionManipulator,
  resolveHtmlFrameTargetId,
} from './selectionManipulator.ts';
export {
  createHtmlPreviewProvider,
  renderHtmlComponentPreviewSvg,
  type HtmlPreviewProviderOptions,
} from './previewProvider.ts';
export type {
  HtmlCssOutput,
  HtmlCssRule,
  HtmlFrameBounds,
  HtmlLoweredComponent,
  HtmlNode,
  HtmlPatch,
} from './types.ts';
