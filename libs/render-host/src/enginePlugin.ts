// First-party `RenderEnginePlugin` for `target dotwork/skin` (GPU WGSL shader skins).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/brushwork`.

import type {
  AuthoringHost,
  CanvasToolSpec,
  CapturedFrameResult,
  DropActionSpec,
  DropSourceKind,
  EngineAiManifest,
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
  categoryLabel: 'Skin',
  pluralLabel: 'Skins',
  surfaceKind: 'canvas',
  defaultEntryFile: 'skin.pc',
  clockModel: 'scrubbable',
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

export const SKIN_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', shortcut: 'V', cursor: 'default' },
  { id: 'pan', label: 'Pan', shortcut: 'H', cursor: 'grab' },
  { id: 'roll', label: 'Explore Roll', shortcut: 'R', cursor: 'pointer' },
];

export function skinDropActions(kind: DropSourceKind): DropActionSpec[] {
  if (kind === 'image' || kind === 'pdf' || kind === 'video') {
    return [
      {
        id: 'bind-slot',
        label: 'Bind to Shader Surface',
        description: 'Feed this media directly into the live WGSL/Metal shader surface & palette',
        defaultAction: true,
        pipelineStages: ['Ingest & Palette', 'Bind Surface Slot', 'Live GPU Shader'],
        styleId: 'gpu-skin',
      },
      {
        id: 'palette-ref',
        label: 'Extract Palette Tokens Only',
        description: 'Add extracted colors to theme.pc without replacing the active surface',
      },
    ];
  }
  if (kind === 'audio') {
    return [
      {
        id: 'bind-audio-driver',
        label: 'Drive Shader with Audio',
        description: 'Attach audio energy signal to shader drivers',
        defaultAction: true,
      },
    ];
  }
  return [];
}

export const SKIN_AI_MANIFEST: EngineAiManifest = {
  targetId: 'dotwork/skin',
  label: 'Dotwork GPU Skin',
  summary:
    'Scrubbable WGSL/Metal/GLSL multi-pass GPU shader surface with typed parameters, color roles, cues, and generative roll exploration.',
  exportFormats: ['dotwork', 'portable-html', 'mp4', 'mov', 'gif', 'png', 'pc'],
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
    canvasTools: SKIN_CANVAS_TOOLS,
    dropActions: skinDropActions,
    aiManifest: SKIN_AI_MANIFEST,
    createHost(ctx: RenderEngineHostContext): StageHost {
      const moduleId = resolveSkinModuleId(ctx, defaultModuleId);
      const ownedCanvases = new Map<SurfaceId, HTMLCanvasElement>();
      const inner = createRenderBoardHost({
        moduleId,
        ensureWasm: options?.ensureWasm,
        loadModule: options?.loadModule,
      });
      const unsubSignals = ctx.signals?.subscribe('*', () => {
        const snap = ctx.signals?.snapshot() ?? {};
        for (const [driver, value] of Object.entries(snap)) {
          if (typeof value === 'number' || typeof value === 'boolean') {
            inner.send({ kind: 'setDriver', driver, value });
          }
        }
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

      const captureFrame = async (): Promise<CapturedFrameResult | null> => {
        const first = ownedCanvases.values().next().value;
        if (!first || first.width === 0 || first.height === 0) return null;
        try {
          return {
            dataUrl: first.toDataURL('image/png'),
            width: first.width,
            height: first.height,
            format: 'png',
          };
        } catch {
          return null;
        }
      };

      return {
        send: inner.send,
        subscribe: inner.subscribe,
        captureFrame,
        dispose() {
          unsubSignals?.();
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
