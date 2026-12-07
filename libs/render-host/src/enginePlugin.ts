// First-party `RenderEnginePlugin` for `target dotwork/skin` (GPU WGSL shader skins).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/brushwork`.

import {
  evaluateDropCompatibility,
  type AuthoringHost,
  type CanvasToolSpec,
  type CapturedFrameResult,
  type DropActionSpec,
  type DropSourceKind,
  type DropTarget,
  type DropZoneSpec,
  type EngineAiManifest,
  type EngineCapabilities,
  type HitCandidate,
  type NodeRef,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type StageHost,
  type StageInteractionHost,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import { createRenderBoardHost, type RenderBoardHostOptions } from './renderBoardHost.ts';

export const SKIN_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/skin',
  label: 'Dotwork GPU Skin',
  categoryLabel: 'Skin',
  pluralLabel: 'Skins',
  surfaceKind: 'canvas',
  defaultEntryFile: 'skin.pc',
  defaultElementTag: 'Layer',
  documentRootTag: 'Skin',
  clockModel: 'scrubbable',
  modes: [
    { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
    { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
  ],
  interaction: {
    hitTest: true,
    drillIn: true,
    geometryCadence: 'static',
    measurements: [],
    dropPlacements: ['port'],
  },
  composition: {
    mountable: true,
    acceptsChildTargets: ['dotwork/skin'],
    intrinsicAspect: 16 / 9,
  },
  previewPolicy: {
    poster: 'atTime',
    posterTime: 1.5,
    cost: 'gpu',
  },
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

function extractSkinPayloadMeta(payload: unknown): {
  moduleId?: string;
  transparent?: boolean;
  initialParams?: Record<string, unknown>;
} {
  if (!payload || typeof payload !== 'object') return {};
  const obj = payload as Record<string, unknown>;
  const out: {
    moduleId?: string;
    transparent?: boolean;
    initialParams?: Record<string, unknown>;
  } = {};
  if (typeof obj['moduleId'] === 'string' && obj['moduleId']) {
    out.moduleId = obj['moduleId'];
  } else if (typeof obj['id'] === 'string' && obj['id']) {
    const rawId = obj['id'].trim();
    const aliasKey = rawId.toLowerCase().replace(/[^a-z0-9]/g, '');
    if (Object.values(COMPONENT_MODULE_ALIASES).includes(rawId)) {
      out.moduleId = rawId;
    } else if (COMPONENT_MODULE_ALIASES[aliasKey]) {
      out.moduleId = COMPONENT_MODULE_ALIASES[aliasKey];
    }
  }
  if (typeof obj['transparent'] === 'boolean') {
    out.transparent = obj['transparent'];
  }
  // Check lowered `dotwork/skin` document (`skin.document.nodes` or `nodes[]`)
  const doc =
    (obj['document'] as Record<string, unknown> | undefined) ??
    ((obj['skin'] as Record<string, unknown> | undefined)?.['document'] as
      | Record<string, unknown>
      | undefined) ??
    obj;
  const nodes = Array.isArray(doc?.['nodes']) ? (doc['nodes'] as Array<Record<string, unknown>>) : [];
  if (!out.moduleId && nodes.length > 0) {
    const firstMod = nodes[0]?.['module'];
    if (typeof firstMod === 'string' && firstMod) {
      out.moduleId = firstMod;
    }
  }
  if (nodes.length > 0) {
    const merged: Record<string, unknown> = {};
    for (const node of nodes) {
      const p = node['params'];
      if (p && typeof p === 'object') {
        Object.assign(merged, p as Record<string, unknown>);
      }
    }
    if (Object.keys(merged).length > 0) {
      out.initialParams = merged;
    }
  }
  return out;
}

function resolveSkinModuleId(ctx: RenderEngineHostContext, fallbackModuleId: string): string {
  const fromCompiled = extractSkinPayloadMeta(ctx.mount?.compiledPayload);
  if (fromCompiled.moduleId) return fromCompiled.moduleId;
  const fromInitial = extractSkinPayloadMeta(ctx.initialPayload);
  if (fromInitial.moduleId) return fromInitial.moduleId;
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
    createPreviewProvider() {
      return {
        acquire(req, onFrame) {
          const w = Math.max(80, Math.round(req.width));
          const h = Math.max(48, Math.round(req.height));
          const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="s" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="#38bdf8" stop-opacity="0.5"/><stop offset="50%" stop-color="#a78bfa" stop-opacity="0.35"/><stop offset="100%" stop-color="#0f1116" stop-opacity="1"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#s)"/></svg>`;
          onFrame({
            dataUrl: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`,
            width: w,
            height: h,
            format: 'svg',
            revision: req.compiledRevision,
            environmentKey: req.environmentKey,
          });
          return { update() {}, release() {} };
        },
        dispose() {},
      };
    },
    createHost(ctx: RenderEngineHostContext): StageHost {
      const compiledMeta = extractSkinPayloadMeta(ctx.mount?.compiledPayload ?? ctx.initialPayload);
      const moduleId = resolveSkinModuleId(ctx, defaultModuleId);
      const ownedCanvases = new Map<SurfaceId, HTMLCanvasElement>();
      const inner = createRenderBoardHost({
        moduleId,
        useSharedContext: Boolean(ctx.mount),
        transparent: Boolean(compiledMeta.transparent),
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

        if (compiledMeta.initialParams) {
          for (const [k, v] of Object.entries(compiledMeta.initialParams)) {
            inner.authoring?.setParam?.(k, v);
          }
        }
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

      const captureFrame = async (opts?: {
        width?: number;
        height?: number;
        format?: 'png' | 'webp' | 'svg';
        time?: number;
      }): Promise<CapturedFrameResult | null> => {
        if (typeof opts?.time === 'number' && Number.isFinite(opts.time)) {
          inner.send({ kind: 'seek', timeSeconds: opts.time });
        }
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

      const interaction: StageInteractionHost = {
        async hitTest(req) {
          const ref: NodeRef = {
            targetId: 'dotwork/skin',
            surfaceId: req.surfaceId,
            mountPath: [],
            runtimeId: moduleId,
            sourceId: moduleId,
          };
          const cand: HitCandidate = {
            ref,
            label: moduleId,
            role: 'surface',
            selectable: true,
            drillable: false,
            overlays: [
              {
                id: `skin-surface-${req.surfaceId}`,
                tone: req.intent === 'hover' ? 'hover' : 'selection',
                shape: { kind: 'fullSurface' },
                label: moduleId,
              },
            ],
          };
          return {
            requestId: req.requestId,
            revision: 1,
            target: cand,
            path: [cand],
          };
        },
        async resolveDropTargets(req): Promise<DropTarget[]> {
          const ownerRef: NodeRef = {
            targetId: 'dotwork/skin',
            surfaceId: req.surfaceId,
            mountPath: [],
            runtimeId: moduleId,
          };
          const zone: DropZoneSpec = {
            id: `skin-port:${req.surfaceId}:source`,
            owner: ownerRef,
            targetId: 'dotwork/skin',
            acceptsTargets: ['dotwork/skin'],
            acceptsChildMounts: false,
          };
          const compat = evaluateDropCompatibility(req.source, zone, ctx.registry);
          return [
            {
              id: zone.id,
              label: `Bind to ${moduleId} input`,
              surfaceId: req.surfaceId,
              revision: req.documentRevision,
              zone,
              placement: { kind: 'port', owner: ownerRef, portId: 'source' },
              overlays: [
                {
                  id: `skin-drop-${req.surfaceId}`,
                  tone: 'drop',
                  shape: { kind: 'fullSurface' },
                  label: compat.ok ? `Bind ${req.source.name} → ${moduleId}` : compat.reason,
                  dashed: true,
                },
              ],
              acceptance: compat.ok
                ? {
                    status: 'accepted',
                    composition: compat.mode,
                    commitToken: `skin-port:${req.documentRevision}:${moduleId}:source`,
                  }
                : { status: 'rejected', reason: compat.reason },
            },
          ];
        },
      };

      return {
        send(command) {
          if (command.kind === 'applyPayload') {
            const meta = extractSkinPayloadMeta(command.payload);
            if (meta.initialParams) {
              for (const [k, v] of Object.entries(meta.initialParams)) {
                inner.authoring?.setParam?.(k, v);
              }
            }
            return;
          }
          if (command.kind === 'applyControl' && command.control.kind === 'surface') {
            const { width, height, backingScale } = command.control.surface;
            const dpr = backingScale ?? 1;
            inner.send({ kind: 'resize', width, height, dpr });
            inner.send({
              kind: 'resizeSurface',
              surfaceId: 'canvas-1',
              viewport: { width, height, dpr },
            });
            return;
          }
          inner.send(command);
        },
        subscribe: inner.subscribe,
        captureFrame,
        dispose() {
          unsubSignals?.();
          for (const canvas of ownedCanvases.values()) canvas.remove();
          ownedCanvases.clear();
          inner.dispose();
        },
        authoring,
        interaction,
      };
    },
  };
}

export const skinEnginePlugin: RenderEnginePlugin = createSkinEnginePlugin();
