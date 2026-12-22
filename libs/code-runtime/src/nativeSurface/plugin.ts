import type {
  EngineCapabilities,
  RenderEngineHostContext,
  RenderEnginePlugin,
  StageHost,
} from '@dotwork/stage-protocol';
import {
  EMPTY_FRAMES_VIEWPORT,
  type NativeFramesViewportState,
  type NativeSurfacePluginSpec,
  type SurfaceRunnerDescriptor,
  type SurfaceUrlParams,
} from './typesAndLayout.ts';
import { createNativeSurfaceHost } from './host.ts';
import {
  buildCanvasToolsFromPrimitives,
  createNativeSelectionManipulator,
} from './manipulator.ts';
import {
  buildNativeToolGestureOps,
  createNativeContainerStyleSchema,
} from './styleAndTools.ts';

/**
 * Wrap any external native/streaming runner into a universal, target-agnostic
 * `RenderEnginePlugin` — zero Studio core coupling and zero hardcoded target IDs.
 */
export function defineStreamSurfacePlugin(spec: NativeSurfacePluginSpec): RenderEnginePlugin {
  const label = spec.label ?? spec.targetId;
  const declaredPrimitives = spec.primitives;
  const derivedTools = spec.canvasTools ?? buildCanvasToolsFromPrimitives(declaredPrimitives);
  let activeLogicalScale = { x: 1, y: 1 };
  let activeFramesState: NativeFramesViewportState = EMPTY_FRAMES_VIEWPORT;
  const derivedGestureHandler =
    spec.buildToolGestureOps ??
    (declaredPrimitives
      ? (gesture, context) =>
          buildNativeToolGestureOps(gesture, context, declaredPrimitives, activeFramesState)
      : undefined);
  const capabilities: EngineCapabilities = {
    targetId: spec.targetId,
    label,
    categoryLabel: spec.categoryLabel ?? 'Native',
    pluralLabel: spec.pluralLabel ?? 'Views',
    surfaceKind: 'dom',
    rectSpace: 'world-px',
    ...(declaredPrimitives?.stack ? { defaultElementTag: declaredPrimitives.stack } : {}),
    interaction: {
      hitTest: true,
      drillIn: false,
      geometryCadence: 'on-layout',
      measurements: [],
      dropPlacements: [],
    },
    clockModel: 'simulation',
    supportsNodeRects: true,
    supportsComputedProps: false,
    supportsVariants: true,
    supportsTimeline: false,
    supportsScenes: false,
    supportsDrivers: false,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
    ...spec.capabilities,
  };

  return {
    targetId: spec.targetId,
    capabilities,
    ...(declaredPrimitives
      ? { pcStyleSchema: createNativeContainerStyleSchema(declaredPrimitives) }
      : {}),
    selectionManipulator: createNativeSelectionManipulator(
      () => activeLogicalScale,
      () => activeFramesState,
      declaredPrimitives,
    ),
    ...(declaredPrimitives
      ? {
          buildStarterPage: (compName: string) =>
            `target ${spec.targetId}\n\n/** @frame(x: 0, y: 0, width: 393, height: 852) */\npublic component ${compName} {\n  render ${declaredPrimitives.stack} {\n    style {\n      width: 100%\n      height: 100%\n      padding: 20px\n      gap: 14px\n      background: #0b0e14\n    }\n    ${declaredPrimitives.text} {\n      style {\n        color: #f8fafc\n        fontSize: 26px\n        fontWeight: 700\n      }\n      text "${compName}"\n    }\n  }\n}\n`,
        }
      : {}),
    ...(derivedTools ? { canvasTools: derivedTools } : {}),
    ...(derivedGestureHandler ? { buildToolGestureOps: derivedGestureHandler } : {}),
    createHost(ctx: RenderEngineHostContext): StageHost {
      const resolved = spec.resolvePreview(ctx);
      return createNativeSurfaceHost({
        targetId: spec.targetId,
        displayLabel: label,
        initialPcPath: resolved.initialPcPath,
        initialPayload: ctx.initialPayload,
        presets: resolved.presets ?? spec.presets,
        primitives: declaredPrimitives,
        buildPreviewUrl: resolved.buildPreviewUrl,
        buildStreamUrl: resolved.buildStreamUrl,
        initialDevice: resolved.initialDevice,
        initialColorScheme: resolved.initialColorScheme,
        fetchImpl: resolved.fetchImpl,
        onError: spec.onError,
        onLogicalScaleChange: (scale) => {
          activeLogicalScale = scale;
        },
        onFramesStateChange: (state) => {
          activeFramesState = state;
        },
      });
    },
  };
}

/** Backwards-compatible alias for `defineStreamSurfacePlugin`. */
export const defineNativeSurfacePlugin = defineStreamSurfacePlugin;

/**
 * Create a `RenderEnginePlugin` directly from a server-advertised `surfaceRunner` descriptor
 * so thin Studio shells (`dotwork-web`, `dotwork-desktop`) never hardcode target IDs or device presets.
 */
export function createStreamSurfacePluginFromDescriptor(
  descriptor: SurfaceRunnerDescriptor,
  sessionEndpoint: string,
  activePcPath: string,
): RenderEnginePlugin {
  const encodePcPath = (rawPath: string) =>
    rawPath
      .replace(/^\/+/, '')
      .split('/')
      .map((seg) => encodeURIComponent(seg))
      .join('/');
  const base = sessionEndpoint.replace(/\/$/, '');
  const buildQs = ({
    component,
    width,
    height,
    scale,
    colorScheme,
    beatId,
    spliceElement,
    spliceFile,
  }: SurfaceUrlParams) => {
    const qs = new URLSearchParams({
      width: String(width),
      height: String(height),
      scale: String(scale),
      colorScheme,
    });
    if (component) qs.set('component', component);
    if (beatId) qs.set('beatId', beatId);
    if (spliceElement) qs.set('spliceElement', spliceElement);
    if (spliceFile) qs.set('spliceFile', spliceFile);
    return qs.toString();
  };
  return defineStreamSurfacePlugin({
    targetId: descriptor.targetId,
    label: descriptor.label,
    categoryLabel: descriptor.categoryLabel,
    pluralLabel: descriptor.pluralLabel,
    presets: descriptor.presets && descriptor.presets.length > 0 ? descriptor.presets : undefined,
    primitives: descriptor.primitives,
    resolvePreview: () => ({
      initialPcPath: activePcPath,
      buildPreviewUrl: (p) => `${base}/native-preview/${encodePcPath(p.pcPath ?? activePcPath)}?${buildQs(p)}`,
      buildStreamUrl:
        descriptor.supportsStream !== false
          ? (p) => `${base}/surface-stream/${encodePcPath(p.pcPath ?? activePcPath)}?${buildQs(p)}`
          : undefined,
    }),
  });
}
