// First-party `RenderEnginePlugin` for `target dotwork/skin` (GPU WGSL shader skins).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/brushwork`.

import {
  createStageGeometryChannel,
  evaluateDropCompatibility,
  type AuthoringHost,
  type Box,
  type CanvasToolSpec,
  type CapturedFrameResult,
  type DropActionSpec,
  type DropSourceKind,
  type DropTarget,
  type DropZoneSpec,
  type EngineCapabilities,
  type HitCandidate,
  type NodeRef,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererFact,
  type StageHost,
  type StageInteractionHost,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import { createSkinStageHost, type SkinStageHostOptions } from './skinHost.ts';

export const SKIN_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/skin',
  label: 'Dotwork GPU Skin',
  categoryLabel: 'Skin',
  pluralLabel: 'Skins',
  surfaceKind: 'canvas',
  rectSpace: 'normalized',
  defaultEntryFile: 'skin.pc',
  defaultElementTag: 'Layer',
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
  { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  { id: 'pan', label: 'Pan', icon: 'hand', shortcut: 'H', cursor: 'grab' },
  { id: 'roll', label: 'Explore Roll', icon: 'roll', shortcut: 'R', cursor: 'pointer' },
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
  if (typeof ctx.moduleId === 'string' && ctx.moduleId.trim().length > 0) {
    return ctx.moduleId.trim();
  }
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
  ensureWasm?: SkinStageHostOptions['ensureWasm'];
  loadModule?: SkinStageHostOptions['loadModule'];
  /** Optional host factory override for static poster captures (defaults to `createSkinStageHost`). */
  createPreviewHost?: typeof createSkinStageHost;
}

export function createSkinEnginePlugin(options?: SkinEnginePluginOptions): RenderEnginePlugin {
  const defaultModuleId = options?.defaultModuleId ?? 'currents-wgsl';
  return {
    targetId: 'dotwork/skin',
    capabilities: SKIN_ENGINE_CAPABILITIES,
    canvasTools: SKIN_CANVAS_TOOLS,
    dropActions: skinDropActions,
    createPreviewProvider() {
      const MAX_POSTER_CACHE = 32;
      const activeHosts = new Set<StageHost>();
      const posterCache = new Map<
        string,
        { dataUrl: string; width: number; height: number; format: 'png' | 'webp' | 'svg' }
      >();
      const putCache = (
        key: string,
        entry: { dataUrl: string; width: number; height: number; format: 'png' | 'webp' | 'svg' },
      ) => {
        if (posterCache.has(key)) posterCache.delete(key);
        posterCache.set(key, entry);
        if (posterCache.size > MAX_POSTER_CACHE) {
          const oldest = posterCache.keys().next().value;
          if (oldest !== undefined) posterCache.delete(oldest);
        }
      };
      return {
        acquire(req, onFrame) {
          const w = Math.max(80, Math.round(req.width));
          const h = Math.max(48, Math.round(req.height));
          const compKey = req.name.toLowerCase().replace(/[^a-z0-9]/g, '');
          const moduleId = COMPONENT_MODULE_ALIASES[compKey] ?? defaultModuleId;
          const cacheKey = `${moduleId}|${w}x${h}|${req.compiledRevision}|${req.environmentKey ?? ''}`;
          let released = false;

          const cached = posterCache.get(cacheKey);
          if (cached) {
            // Refresh LRU order and publish immediately with zero GPU host allocation.
            putCache(cacheKey, cached);
            onFrame({
              ...cached,
              revision: req.compiledRevision,
              environmentKey: req.environmentKey,
            });
            return {
              update() {},
              release() {
                released = true;
              },
            };
          }

          if (typeof document !== 'undefined') {
            const canvas = document.createElement('canvas');
            canvas.width = w;
            canvas.height = h;
            const hostFactory = options?.createPreviewHost ?? createSkinStageHost;
            const previewHost = hostFactory({
              moduleId,
              useSharedContext: true,
              transparent: false,
              preserveDrawingBuffer: true,
              playing: false,
              ensureWasm: options?.ensureWasm,
              loadModule: options?.loadModule,
            });
            activeHosts.add(previewHost);
            let hostDisposed = false;
            const disposePreviewHost = () => {
              if (hostDisposed) return;
              hostDisposed = true;
              activeHosts.delete(previewHost);
              previewHost.dispose();
            };
            previewHost.authoring?.attachCanvasElement?.(`preview-${req.componentId}`, canvas);
            previewHost.send({ kind: 'mount', width: w, height: h, dpr: 1 });
            void previewHost
              .captureFrame?.({ width: w, height: h, time: 1.5, format: 'png' })
              .then((captured) => {
                if (!captured) return;
                const entry = {
                  dataUrl: captured.dataUrl,
                  width: captured.width,
                  height: captured.height,
                  format: captured.format,
                };
                putCache(cacheKey, entry);
                if (released) return;
                onFrame({
                  ...entry,
                  revision: req.compiledRevision,
                  environmentKey: req.environmentKey,
                });
              })
              .catch(() => {
                /* headless fallback */
              })
              .finally(() => {
                // Static poster capture is complete: dispose immediately so zero idle GPU/RAF hosts linger.
                disposePreviewHost();
              });
            return {
              update() {},
              release() {
                released = true;
                disposePreviewHost();
              },
            };
          }

          return {
            update() {},
            release() {
              released = true;
            },
          };
        },
        dispose() {
          for (const h of activeHosts) h.dispose();
          activeHosts.clear();
          posterCache.clear();
        },
      };
    },
    createHost(ctx: RenderEngineHostContext): StageHost {
      const compiledMeta = extractSkinPayloadMeta(ctx.mount?.compiledPayload ?? ctx.initialPayload);
      const moduleId = resolveSkinModuleId(ctx, defaultModuleId);
      const inner = createSkinStageHost({
        moduleId,
        initialSnapshot:
          (ctx.initialSnapshot as import('@dotwork/stage-protocol').PersistedBoardSnapshot | null | undefined) ??
          null,
        useSharedContext: Boolean(ctx.mount),
        transparent: Boolean(compiledMeta.transparent),
        preserveDrawingBuffer: Boolean(ctx.mount),
        ensureWasm: options?.ensureWasm,
        loadModule: options?.loadModule,
      });
      const skinListeners = new Set<(fact: RendererFact) => void>();
      const emitSkinFact = (fact: RendererFact) => {
        for (const fn of skinListeners) fn(fact);
      };
      let skinWidth = 640;
      let skinHeight = 400;
      let skinGeomRev = 0;
      const skinGeometry = createStageGeometryChannel({
        targetId: 'dotwork/skin',
        space: 'normalized',
        emit: emitSkinFact,
        toStageCssBox: (nr: Box): Box => ({
          x: nr.x * skinWidth,
          y: nr.y * skinHeight,
          width: nr.width * skinWidth,
          height: nr.height * skinHeight,
        }),
      });
      const emitSkinSurfaceRect = (surfaceId: SurfaceId = 'main') => {
        skinGeometry.commit({
          revision: ++skinGeomRev,
          epoch: skinGeometry.getEpoch(),
          surfaceId,
          nodes: [
            {
              nodeId: moduleId,
              sourceId: moduleId,
              label: moduleId,
              role: 'surface',
              bounds: { x: 0, y: 0, width: 1, height: 1 },
              zOrder: 0,
            },
          ],
        });
      };
      const innerUnsub = inner.subscribe((fact) => emitSkinFact(fact));
      const unsubSignals = ctx.signals?.subscribe('*', () => {
        const snap = ctx.signals?.snapshot() ?? {};
        for (const [driver, value] of Object.entries(snap)) {
          if (typeof value === 'number' || typeof value === 'boolean') {
            inner.send({ kind: 'setDriver', driver, value });
          }
        }
      });

      const attachSurfaceElement = (surfaceId: SurfaceId, container: HTMLElement | null) => {
        inner.authoring?.attachSurfaceElement?.(surfaceId, container);
        if (!container) {
          skinGeometry.resetEpoch(surfaceId);
          return;
        }

        const localW = container.clientWidth || container.offsetWidth || 0;
        const localH = container.clientHeight || container.offsetHeight || 0;
        const rect = localW > 0 && localH > 0 ? null : container.getBoundingClientRect?.();
        const width = Math.max(120, Math.round((localW > 0 ? localW : rect?.width) || 320));
        const height = Math.max(120, Math.round((localH > 0 ? localH : rect?.height) || 180));
        skinWidth = width;
        skinHeight = height;
        const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
        inner.send({ kind: 'mount', width, height, dpr });
        emitSkinSurfaceRect(surfaceId);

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
        return (await inner.captureFrame?.(opts)) ?? null;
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
            revision: skinGeometry.getRevision(),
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

      const appliedPayloadParamKeys = new Set<string>();
      return {
        send(command) {
          if (command.kind === 'applyPayload') {
            const meta = extractSkinPayloadMeta(command.payload);
            const nextKeys = new Set(Object.keys(meta.initialParams ?? {}));
            // Idempotent full-state reconciliation: clear omitted params from prior beats so
            // scrubbing History Mode never bleeds stale parameter values across revisions.
            const hasRemovedKeys = [...appliedPayloadParamKeys].some((k) => !nextKeys.has(k));
            if (hasRemovedKeys) {
              void inner.invokeAction?.('reset');
              appliedPayloadParamKeys.clear();
            }
            if (meta.initialParams) {
              for (const [k, v] of Object.entries(meta.initialParams)) {
                inner.authoring?.setParam?.(k, v);
                appliedPayloadParamKeys.add(k);
              }
            }
            emitSkinSurfaceRect();
            return;
          }
          if (command.kind === 'resize') {
            skinWidth = Math.max(1, command.width);
            skinHeight = Math.max(1, command.height);
            skinGeometry.notifyObservers();
          }
          if (command.kind === 'applyControl' && command.control.kind === 'surface') {
            const { width, height, backingScale } = command.control.surface;
            skinWidth = Math.max(1, width);
            skinHeight = Math.max(1, height);
            const dpr = backingScale ?? 1;
            inner.send({ kind: 'resize', width, height, dpr });
            inner.send({
              kind: 'resizeSurface',
              surfaceId: 'canvas-1',
              viewport: { width, height, dpr },
            });
            emitSkinSurfaceRect();
            return;
          }
          inner.send(command);
        },
        subscribe(listener) {
          skinListeners.add(listener);
          if (skinGeomRev > 0) {
            listener({ kind: 'rectsUpdated', rects: skinGeometry.getFlatRects() });
            listener({ kind: 'nodeRectsUpdated', rects: skinGeometry.getNodeRects() });
          }
          return () => {
            skinListeners.delete(listener);
          };
        },
        applyDocument: inner.applyDocument,
        setControl: inner.setControl,
        invokeAction: inner.invokeAction,
        captureFrame,
        dispose() {
          innerUnsub();
          unsubSignals?.();
          skinGeometry.dispose();
          skinListeners.clear();
          inner.dispose();
        },
        authoring,
        interaction,
      };
    },
  };
}

export const skinEnginePlugin: RenderEnginePlugin = createSkinEnginePlugin();
