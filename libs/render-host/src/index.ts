// Public front door for @dotwork/render-host.
// Exposes the starter Render Module catalog, multi-canvas RenderBoardHost, RenderWasmSession, and pure Inspector mapper.

export {
  STARTER_RENDER_PROJECTS,
  buildDefaultRenderDocument,
  loadStarterRenderModule,
  type LoadedRenderModule,
  type StarterRenderModuleId,
  type StarterRenderProjectSpec,
} from './modules.ts';
export {
  buildRenderInspectorSections,
  extractRenderParamId,
  translateRenderControlChange,
  type RenderControlAction,
  type RenderInspectorContext,
} from './inspector.ts';
export { RenderWasmSession, type EvalClockInput } from './wasmSession.ts';
export { resolveBlendedPass } from './runtime/utils.ts';
export { exportStudioBundle, type BundleExportResult } from './bundleExport.ts';
export {
  createRenderBoardHost,
  createRenderStageHost,
  ensureStudioWasmReady,
  upgradeLegacyModuleJson,
  upgradeProjectJson,
  type RenderBoardHostOptions,
} from './renderBoardHost.ts';
export {
  SKIN_ENGINE_CAPABILITIES,
  createSkinEnginePlugin,
  skinEnginePlugin,
  type SkinEnginePluginOptions,
} from './enginePlugin.ts';
