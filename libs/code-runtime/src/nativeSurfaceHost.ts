// Decoupled, target-agnostic streaming & snapshot `StageHost` (`Surface::Native` / `Surface::Stream`).
//
// Implements Dotwork's universal `RenderEnginePlugin` / `StageHost` contract with ZERO React,
// ZERO Studio imports, and ZERO platform/toolchain assumptions:
//  - Universal 12-byte binary WebSocket wire protocol:
//      0x01 VideoConfig (`avcC` box -> synchronous WebCodecs `VideoDecoder.configure`)
//      0x02 LosslessPng (instant first-paint, idle-settle sharpness, & PNG-only runners)
//      0x03 H264Chunk   (AVCC length-prefixed NALUs -> 60 fps HW `VideoDecoder.decode`)
//      JSON `hello` / `rects` / `stats` <-> `pointer` / `wheel` / `key` / `resize` / `colorScheme` / `component`
//  - Graceful fallback to HTTP PNG + `rects` snapshots when `buildStreamUrl` is omitted or offline.

export {
  computeNativeFramesLayout,
  NATIVE_DEVICE_PRESETS,
  parseNativeArtboardFrames,
  projectNativeRectsToContainer,
  type NativeArtboardFrame,
  type NativeDevicePreset,
  type NativeFramesViewportState,
  type NativePreviewDiagnostic,
  type NativePreviewPayload,
  type NativePreviewResponse,
  type NativePreviewRect,
  type NativeSurfaceHostOptions,
  type NativeSurfacePluginSpec,
  type SurfacePrimitivesDescriptor,
  type SurfaceRunnerDescriptor,
  type SurfaceUrlParams,
} from './nativeSurface/typesAndLayout.ts';

export { createNativeSurfaceHost } from './nativeSurface/host.ts';

export {
  buildCanvasToolsFromPrimitives,
  createNativeSelectionManipulator,
  NATIVE_CANVAS_TOOLS,
} from './nativeSurface/manipulator.ts';

export {
  buildNativeToolGestureOps,
  createNativeContainerStyleSchema,
} from './nativeSurface/styleAndTools.ts';

export {
  createStreamSurfacePluginFromDescriptor,
  defineNativeSurfacePlugin,
  defineStreamSurfacePlugin,
} from './nativeSurface/plugin.ts';
