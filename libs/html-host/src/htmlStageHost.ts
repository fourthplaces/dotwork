// Encapsulated Paperclip `target html` StageHost + AuthoringHost implementation.
// Plugs into any `RenderEngineRegistry` identically to GPU Skins and Brushwork.

import type {
  BackingComponentModule,
  CodeRuntimeError,
  RenderMode,
} from '@dotwork/code-runtime';
import type {
  AuthoringHost,
  EngineCapabilities,
  InspectorControlValue,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import { HtmlPatchSurface } from './patcher.ts';
import type { HtmlCssOutput, HtmlPatch } from './types.ts';

export const HTML_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'html',
  label: 'HTML / CSS / React',
  supportsNodeRects: true,
  supportsComputedProps: true,
  supportsVariants: true,
  supportsTimeline: false,
  supportsScenes: false,
  supportsDrivers: true,
  supportsCues: false,
  supportsRollSweep: false,
  supportsCutout: false,
  supportsMultiSurface: true,
  supportsChildMounts: true,
  supportsBundleExport: true,
};

export interface HtmlStageHostOptions {
  useShadowDom?: boolean;
  renderMode?: RenderMode;
  resolveBackingModule?: (
    src: string,
    target: string,
  ) => Promise<BackingComponentModule | null> | BackingComponentModule | null;
  onCodeError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
}

export function createHtmlStageHost(
  ctx: RenderEngineHostContext,
  options?: HtmlStageHostOptions,
): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const surfaces = new Map<SurfaceId, HtmlPatchSurface>();
  const observers = new Map<SurfaceId, ResizeObserver>();
  let latestPayload: HtmlCssOutput | null = isHtmlCssOutput(ctx.initialPayload)
    ? ctx.initialPayload
    : null;
  let forcedVariants: Record<string, boolean> = {};
  let selectedNodeId: string | null = null;
  let disposed = false;

  const emit = (fact: RendererFact) => {
    if (disposed) return;
    for (const fn of listeners) fn(fact);
  };

  const emitRectsForSurface = (surface: HtmlPatchSurface) => {
    const { nodeRects, boxes } = surface.measureNodeRects();
    emit({ kind: 'nodeRectsUpdated', rects: nodeRects });
    emit({ kind: 'rectsUpdated', rects: boxes });
    if (selectedNodeId) {
      const { computed, sections } = surface.inspectNode(selectedNodeId);
      if (computed) emit({ kind: 'computedUpdated', state: computed });
      if (sections.length > 0) emit({ kind: 'inspectorUpdated', sections });
    }
  };

  const emitRectsAll = () => {
    for (const s of surfaces.values()) {
      emitRectsForSurface(s);
    }
  };

  const attachSurfaceElement = (surfaceId: SurfaceId, container: HTMLElement | null) => {
    const existing = surfaces.get(surfaceId);
    if (existing) {
      existing.dispose();
      surfaces.delete(surfaceId);
    }
    const existingObs = observers.get(surfaceId);
    if (existingObs) {
      existingObs.disconnect();
      observers.delete(surfaceId);
    }
    if (!container || disposed) return;

    const surface = new HtmlPatchSurface(container, {
      registry: ctx.registry,
      useShadowDom: options?.useShadowDom,
      renderMode: options?.renderMode,
      resolveBackingModule: options?.resolveBackingModule,
      onCodeError: options?.onCodeError,
      onRequestAiFix: options?.onRequestAiFix,
    });
    surfaces.set(surfaceId, surface);

    if (latestPayload) {
      surface.renderInitial(latestPayload);
      surface.setForcedVariants(forcedVariants);
      emitRectsForSurface(surface);
    }

    if (typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(() => emitRectsForSurface(surface));
      ro.observe(container);
      observers.set(surfaceId, ro);
    }
  };

  const authoring: AuthoringHost = {
    setControl: (controlId: string, value: InspectorControlValue) => {
      if (controlId === 'renderMode' && (value === 'canvas' || value === 'preview' || value === 'export')) {
        for (const s of surfaces.values()) {
          s.setRenderMode(value);
        }
        return;
      }
      if (controlId.startsWith('variant:')) {
        const name = controlId.slice('variant:'.length);
        forcedVariants = { ...forcedVariants, [name]: Boolean(value) };
        for (const s of surfaces.values()) {
          s.setForcedVariants(forcedVariants);
        }
        emitRectsAll();
      }
    },
    setLayerState: (layerId, stateId) => {
      forcedVariants = { ...forcedVariants, [layerId]: stateId === 'on' || stateId === 'true' };
      for (const s of surfaces.values()) s.setForcedVariants(forcedVariants);
      emitRectsAll();
    },
    attachSurfaceElement,
  };

  const send = (command: RendererCommand) => {
    if (disposed) return;
    switch (command.kind) {
      case 'applyPayload': {
        if (isHtmlCssOutput(command.payload)) {
          latestPayload = command.payload;
          for (const s of surfaces.values()) {
            s.renderInitial(latestPayload);
            s.setForcedVariants(forcedVariants);
          }
          emitRectsAll();
        }
        break;
      }
      case 'applyPatches': {
        const patches = command.patches as HtmlPatch[];
        for (const s of surfaces.values()) {
          s.applyPatches(patches);
        }
        emitRectsAll();
        break;
      }
      case 'setVariants': {
        forcedVariants = { ...forcedVariants, ...command.variants };
        for (const s of surfaces.values()) {
          s.setForcedVariants(forcedVariants);
        }
        emitRectsAll();
        break;
      }
      case 'inspectNode': {
        selectedNodeId = command.nodeId;
        for (const s of surfaces.values()) {
          const { computed, sections } = s.inspectNode(command.nodeId);
          if (computed) emit({ kind: 'computedUpdated', state: computed });
          if (sections.length > 0) emit({ kind: 'inspectorUpdated', sections });
        }
        break;
      }
      case 'setControl': {
        authoring.setControl?.(command.controlId, command.value);
        break;
      }
      case 'dispose': {
        dispose();
        break;
      }
      default:
        break;
    }
  };

  const dispose = () => {
    if (disposed) return;
    disposed = true;
    for (const ro of observers.values()) ro.disconnect();
    observers.clear();
    for (const s of surfaces.values()) s.dispose();
    surfaces.clear();
    listeners.clear();
  };

  return {
    send,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    dispose,
    authoring,
  };
}

export const htmlEnginePlugin: RenderEnginePlugin = {
  targetId: 'html',
  capabilities: HTML_ENGINE_CAPABILITIES,
  createHost: (ctx) => createHtmlStageHost(ctx),
};

function isHtmlCssOutput(val: unknown): val is HtmlCssOutput {
  if (!val || typeof val !== 'object') return false;
  const obj = val as Record<string, unknown>;
  return Array.isArray(obj['components']) && Array.isArray(obj['rules']);
}
