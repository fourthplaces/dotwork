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
