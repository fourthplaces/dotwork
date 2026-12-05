// Public front door for `@dotwork/html-host`.
export {
  HTML_ENGINE_CAPABILITIES,
  createHtmlStageHost,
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
export type {
  HtmlCssOutput,
  HtmlCssRule,
  HtmlFrameBounds,
  HtmlLoweredComponent,
  HtmlNode,
  HtmlPatch,
} from './types.ts';
