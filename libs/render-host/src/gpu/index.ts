// Shared GPU renderer entry (`@dotwork/render-host/gpu`):
// Used identically by `@dotwork/player` and Dotwork Studio's `dotwork/skin` host.

export {
  GpuRendererError,
  type FrameSize,
  type GpuBundleLike,
  type GpuErrorCode,
  type GraphRendererOptions,
  type LiveMedia,
  type PassGraph,
  type PassNode,
  type PassSource,
} from './types.ts';
export {
  buildGraph,
  buildGraphFromModule,
  GraphRenderer,
  hasWebGL2,
  passesOf,
  VERT,
} from './gl.ts';
export { acquireWebGPU, WebGpuRenderer, type SharedGpu } from './webgpu.ts';
export { createDemoSourceMedia, type DemoSourceSample } from './demoSources.ts';
export {
  computePortablePassSignature,
  MAX_PORTABLE_TEXTURE_DIM,
  PortableGpuWebGL2Runner,
  resolvePassInstanceLayout,
  type PortableGpuBlendMode,
  type PortableGpuDrawInput,
  type PortableGpuInstanceAttr,
  type PortableGpuInstanceFormat,
  type PortableGpuInstanceLayout,
  type PortableGpuLoadOp,
  type PortableGpuPassDrawSlice,
  type PortableGpuPassSpec,
  type PortableGpuStaticTextureSpec,
} from './portableGpu.ts';
export { PortableGpuWebGPURunner } from './portableWebGpu.ts';
