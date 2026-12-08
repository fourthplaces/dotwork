// Public front door for `@dotwork/render-host`.
// Exposes the starter Render Module catalog, shared GPU runtime, `pkg-player` skin host,
// `dotwork/skin` RenderEnginePlugin, and pure Inspector mapper.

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
export { resolveBlendedPass } from './runtime/utils.ts';
export {
  createSkinStageHost,
  type SkinStageHostOptions,
} from './skinHost.ts';
export {
  loadPlayerWasm,
  initPlayerWasmSync,
  isPlayerWasmReady,
  PlayerWasmArtwork,
  ARTWORK_STATUS,
} from './playerWasm.ts';
export {
  acquireWebGPU,
  buildGraph,
  buildGraphFromModule,
  createDemoSourceMedia,
  GraphRenderer,
  hasWebGL2,
  passesOf,
  VERT,
  WebGpuRenderer,
  type DemoSourceSample,
  type FrameSize,
  type GpuBundleLike,
  type GraphRendererOptions,
  type LiveMedia,
  type PassGraph,
  type PassNode,
  type SharedGpu,
} from './gpu/index.ts';
export {
  SKIN_ENGINE_CAPABILITIES,
  createSkinEnginePlugin,
  skinEnginePlugin,
  type SkinEnginePluginOptions,
} from './enginePlugin.ts';
