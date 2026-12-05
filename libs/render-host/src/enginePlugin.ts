// First-party `RenderEnginePlugin` for `target dotwork/skin` (GPU WGSL shader skins).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/brushwork`.

import type {
  AuthoringHost,
  EngineCapabilities,
  RenderEngineHostContext,
  RenderEnginePlugin,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import { createRenderBoardHost, type RenderBoardHostOptions } from './renderBoardHost.ts';

export const SKIN_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/skin',
  label: 'Dotwork GPU Skin',
  supportsNodeRects: true,
  supportsComputedProps: true,
  supportsVariants: true,
  supportsTimeline: true,
  supportsScenes: false,
  supportsDrivers: true,
  supportsCues: true,
  supportsRollSweep: true,
  supportsCutout: true,
  supportsMultiSurface: true,
  supportsChildMounts: false,
  supportsBundleExport: true,
};

const COMPONENT_MODULE_ALIASES: Record<string, string> = {
  currents: 'currents-wgsl',
  tide: 'tide-wgsl',
  screen: 'screen-wgsl',
  poster: 'poster',
  omono: 'omono-icon-wgsl',
  specks: 'specks-wgsl',
  riso: 'riso-print',
  risoprint: 'riso-print',
  pop: 'pop',
};

function resolveSkinModuleId(ctx: RenderEngineHostContext, fallbackModuleId: string): string {
  const payload = ctx.initialPayload as Record<string, unknown> | null | undefined;
  if (payload && typeof payload['moduleId'] === 'string' && payload['moduleId']) {
    return payload['moduleId'];
  }
  const comp = ctx.mount?.componentName?.toLowerCase().replace(/[^a-z0-9]/g, '');
  if (comp && COMPONENT_MODULE_ALIASES[comp]) {
    return COMPONENT_MODULE_ALIASES[comp];
  }
  return fallbackModuleId;
}

export interface SkinEnginePluginOptions {
  defaultModuleId?: string;
  ensureWasm?: RenderBoardHostOptions['ensureWasm'];
  loadModule?: RenderBoardHostOptions['loadModule'];
}

export function createSkinEnginePlugin(options?: SkinEnginePluginOptions): RenderEnginePlugin {
  const defaultModuleId = options?.defaultModuleId ?? 'currents-wgsl';
  return {
    targetId: 'dotwork/skin',
    capabilities: SKIN_ENGINE_CAPABILITIES,
    createHost(ctx: RenderEngineHostContext): StageHost {
      const moduleId = resolveSkinModuleId(ctx, defaultModuleId);
      const ownedCanvases = new Map<SurfaceId, HTMLCanvasElement>();
      const inner = createRenderBoardHost({
        moduleId,
        ensureWasm: options?.ensureWasm,
        loadModule: options?.loadModule,
      });

      const attachSurfaceElement = (surfaceId: SurfaceId, container: HTMLElement | null) => {
        const prev = ownedCanvases.get(surfaceId);
        if (prev) {
          inner.authoring?.attachCanvasElement?.('canvas-1', null);
          prev.remove();
          ownedCanvases.delete(surfaceId);
        }
        if (!container) return;

        const doc = container.ownerDocument;
        const canvas = doc.createElement('canvas');
        canvas.style.width = '100%';
        canvas.style.height = '100%';
        canvas.style.minHeight = '140px';
        canvas.style.display = 'block';
        canvas.style.borderRadius = 'inherit';
        container.appendChild(canvas);
        ownedCanvases.set(surfaceId, canvas);

        inner.authoring?.attachCanvasElement?.('canvas-1', canvas);

        const rect = container.getBoundingClientRect?.();
        const width = Math.max(120, Math.round(rect?.width || 320));
        const height = Math.max(120, Math.round(rect?.height || 180));
        const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
        inner.send({ kind: 'mount', width, height, dpr });

        if (ctx.mount?.params) {
          for (const [k, v] of Object.entries(ctx.mount.params)) {
            inner.authoring?.setParam?.(k, v);
          }
        }
      };

      const authoring: AuthoringHost = {
        ...inner.authoring,
        attachSurfaceElement,
      };

      return {
        send: inner.send,
        subscribe: inner.subscribe,
        dispose() {
          for (const canvas of ownedCanvases.values()) canvas.remove();
          ownedCanvases.clear();
          inner.dispose();
        },
        authoring,
      };
    },
  };
}

export const skinEnginePlugin: RenderEnginePlugin = createSkinEnginePlugin();
