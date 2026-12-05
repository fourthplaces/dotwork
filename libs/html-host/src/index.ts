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
  type HtmlPatchSurfaceOptions,
  type LiveChildMount,
} from './patcher.ts';
