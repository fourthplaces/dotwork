// First-party `RenderEnginePlugin` for `target dotwork/brushwork` (painterly particle books).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/skin`.

import {
  attachWebGlContextRecovery,
  createStageGeometryChannel,
  evaluateDropCompatibility,
  type AuthoringHost,
  type Box,
  type CanvasToolCommitPlan,
  type CanvasToolGesture,
  type CanvasToolSpec,
  type CapturedFrameResult,
  type DropActionSpec,
  type DropSourceKind,
  type DropTarget,
  type DropZoneSpec,
  type EngineCapabilities,
  type EngineSelectionManipulator,
  type HitCandidate,
  type InspectorSection,
  type NodeRect,
  type NodeRef,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type RendererFact,
  type StageHost,
  type StageInteractionHost,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import type { BookDocument } from './bookTypes.ts';
import { createMainStageHost, type MainStageHostOptions } from './mainHost.ts';
import { particleInspectorAdapter } from './inspector.ts';
import { loadBrushworkWasm, type BrushworkNativeGap } from './brushworkWasm.ts';
import {
  createPortableBrushworkStageHost,
  evaluateBrushworkNativeEligibility,
  getBrushworkPortableGpuPasses,
  getBrushworkPortableGpuRunnerFactory,
  setBrushworkPortableGpuSpec,
  subscribeBrushworkPortableGpuConfig,
} from './portableStageHost.ts';

export const BRUSHWORK_ENGINE_CAPABILITIES: EngineCapabilities = {
  targetId: 'dotwork/brushwork',
  label: 'Dotwork Brushwork',
  categoryLabel: 'Brushwork',
  pluralLabel: 'Brushwork',
  surfaceKind: 'canvas',
  defaultEntryFile: 'brushwork.pc',
  defaultElementTag: 'Entity',
  clockModel: 'simulation',
  modes: [
    { id: 'design', label: 'Design', pointer: 'studio', clock: 'paused' },
    { id: 'preview', label: 'Preview', pointer: 'content', clock: 'running' },
  ],
  interaction: {
    hitTest: true,
    drillIn: true,
    geometryCadence: 'per-frame',
    measurements: ['distance', 'attachment'],
    dropPlacements: ['spatial', 'attach'],
  },
  composition: {
    mountable: true,
    acceptsChildTargets: ['dotwork/brushwork'],
    intrinsicAspect: 16 / 9,
  },
  workshop: {
    dimInContext: true,
    isolate: true,
    scopedVariants: true,
  },
  previewPolicy: {
    poster: 'settled',
    settleSteps: 24,
    cost: 'gpu',
  },
  supportsNodeRects: true,
  supportsComputedProps: true,
  supportsVariants: true,
  supportsTimeline: true,
  supportsScenes: true,
  supportsDrivers: true,
  supportsCues: true,
  supportsRollSweep: false,
  supportsCutout: true,
  supportsMultiSurface: false,
  supportsChildMounts: false,
  supportsBundleExport: true,
  supportsFrameCapture: true,
};

export const BRUSHWORK_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  { id: 'paint', label: 'Brush', icon: 'brush', shortcut: 'B', cursor: 'crosshair' },
  { id: 'flow-guide', label: 'Flow Guide', icon: 'flow', shortcut: 'G', cursor: 'crosshair' },
  { id: 'emitter', label: 'Emitter', icon: 'emitter', shortcut: 'E', cursor: 'cell' },
];

export function brushworkDropActions(kind: DropSourceKind): DropActionSpec[] {
  if (kind === 'image' || kind === 'pdf' || kind === 'svg') {
    return [
      {
        id: 'transform-pipeline',
        label: 'Transform into Brushwork',
        description: 'Decompose layers with macOS ML → stylize illustration → live painterly particles',
        defaultAction: true,
        pipelineStages: ['Ingest & Palette', 'macOS ML Layers', 'AI Illustration', 'Live Brushwork'],
        styleId: 'brushwork-painting',
      },
      {
        id: 'embed-layer',
        label: 'Embed as Image Plane',
        description: 'Add directly as a crisp backplate plane without running the ML/AI pipeline',
        styleId: 'brushwork-backplate',
      },
    ];
  }
  if (kind === 'audio') {
    return [
      {
        id: 'bind-audio-driver',
        label: 'Drive Flow with Audio',
        description: 'Map audio intensity onto Brushwork wind & drift drivers',
        defaultAction: true,
      },
    ];
  }
  return [];
}

function round3(n: number): number {
  return Math.round(n * 1000) / 1000;
}

function clamp01(n: number): number {
  return Math.max(0.04, Math.min(0.96, n));
}

function simplifyNormalizedPoints(
  pts: ReadonlyArray<readonly [number, number]>,
  maxPoints = 10,
): Array<[number, number]> {
  if (pts.length === 0) return [[0.5, 0.5]];
  if (pts.length <= maxPoints) {
    return pts.map(([x, y]) => [round3(clamp01(x)), round3(clamp01(y))]);
  }
  const out: Array<[number, number]> = [];
  for (let i = 0; i < maxPoints; i++) {
    const idx = Math.round((i / (maxPoints - 1)) * (pts.length - 1));
    const [x, y] = pts[idx]!;
    out.push([round3(clamp01(x)), round3(clamp01(y))]);
  }
  return out;
}

export function buildBrushworkToolGestureOps(
  gesture: CanvasToolGesture,
  context: { targetId: string; parentId: string; sceneIndex?: number; scopeLabel?: string },
): CanvasToolCommitPlan | null {
  const { toolId, points, start, end } = gesture;
  if (toolId !== 'paint' && toolId !== 'flow-guide' && toolId !== 'emitter') {
    return null;
  }
  const allPts = points.length > 0 ? points : [start, end];
  let minX = 1;
  let maxX = 0;
  let minY = 1;
  let maxY = 0;
  for (const [x, y] of allPts) {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  // Convert normalized [0..1] stage coordinates into Brushwork centered [-0.5..+0.5] page space.
  const cx = round3(clamp01((minX + maxX) * 0.5) - 0.5);
  const cy = round3(clamp01((minY + maxY) * 0.5) - 0.5);
  const span = Math.max(maxX - minX, maxY - minY);
  const size = round3(Math.max(0.24, Math.min(0.68, span > 0.04 ? span * 1.4 : 0.36)));
  const uid = Math.random().toString(36).slice(2, 7);

  const atExpr = {
    kind: 'list',
    value: [
      { kind: 'number', value: cx },
      { kind: 'number', value: cy },
    ],
  };

  if (toolId === 'emitter') {
    const id = `emitter_${uid}`;
    return {
      label: 'Add Brushwork Emitter',
      ops: [
        {
          op: 'insertChildElement',
          parentId: context.parentId,
          element: {
            id,
            tag: 'Entity',
            name: id,
            args: [
              ['kind', { kind: 'str', value: 'galaxy' }],
              ['label', { kind: 'str', value: 'Aura Emitter' }],
              ['at', atExpr],
              ['size', { kind: 'number', value: size }],
            ],
            styles: [],
            overrides: [],
            children: [],
          },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'arms',
          value: { kind: 'number', value: 4 },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'density',
          value: { kind: 'number', value: 2.2 },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'ink',
          value: { kind: 'hexColor', value: '#67e8f9' },
        },
        {
          op: 'setElementStyleDecl',
          elementId: id,
          property: 'core',
          value: { kind: 'hexColor', value: '#f472b6' },
        },
      ],
    };
  }

  const sampled = simplifyNormalizedPoints(allPts, 8);
  const arrowChild =
    sampled.length >= 2
      ? [
          {
            kind: 'element',
            id: `arrow_${uid}`,
            tag: 'Arrow',
            name: `path_${uid}`,
            args: [
              [
                'points',
                {
                  kind: 'list',
                  value: sampled.map(([x, y]) => ({
                    kind: 'list',
                    value: [
                      { kind: 'number', value: round3(x - 0.5) },
                      { kind: 'number', value: round3(y - 0.5) },
                    ],
                  })),
                },
              ],
              ['flowSpeed', { kind: 'number', value: toolId === 'flow-guide' ? 0.85 : 0.45 }],
              ['spread', { kind: 'number', value: toolId === 'flow-guide' ? 0.05 : 0.08 }],
            ],
            styles: [],
            overrides: [],
            children: [],
          },
        ]
      : [];

  const isFlow = toolId === 'flow-guide';
  const id = isFlow ? `flow_${uid}` : `stroke_${uid}`;
  return {
    label: isFlow ? 'Draw Flow Guide' : 'Paint Brushwork Stroke',
    ops: [
      {
        op: 'insertChildElement',
        parentId: context.parentId,
        element: {
          id,
          tag: 'Entity',
          name: id,
          args: [
            ['kind', { kind: 'str', value: isFlow ? 'galaxy' : 'ball' }],
            ['label', { kind: 'str', value: isFlow ? 'Flow Guide' : 'Painted Stroke' }],
            ['at', atExpr],
            ['size', { kind: 'number', value: size }],
          ],
          styles: [],
          overrides: [],
          children: arrowChild,
        },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'density',
        value: { kind: 'number', value: 2.1 },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'ink',
        value: { kind: 'hexColor', value: isFlow ? '#c084fc' : '#67e8f9' },
      },
      {
        op: 'setElementStyleDecl',
        elementId: id,
        property: 'core',
        value: { kind: 'hexColor', value: '#fde047' },
      },
    ],
  };
}

function findSliderValue(
  sections: readonly InspectorSection[],
  controlId: string,
): number | null {
  for (const sec of sections) {
    for (const ctrl of sec.controls) {
      if (ctrl.id === controlId && ctrl.kind === 'slider') {
        return ctrl.value;
      }
    }
  }
  return null;
}

function createBrushworkSelectionManipulator(): EngineSelectionManipulator {
  const moveStarts = new Map<string, { x: number; y: number }>();
  const sizeStarts = new Map<string, number>();

  return {
    describeSelection(ctx) {
      const x = findSliderValue(ctx.inspectorSections, 'entity.x');
      const y = findSliderValue(ctx.inspectorSections, 'entity.y');
      const size = findSliderValue(ctx.inspectorSections, 'entity.size');
      return {
        canMove: x !== null && y !== null,
        canResizeBox: false,
        canScale: size !== null,
      };
    },
    planTransform(gesture, ctx) {
      switch (gesture.kind) {
        case 'move': {
          if (gesture.phase === 'cancel') {
            moveStarts.delete(ctx.entityId);
            return null;
          }
          const curX = findSliderValue(ctx.inspectorSections, 'entity.x');
          const curY = findSliderValue(ctx.inspectorSections, 'entity.y');
          if (curX === null || curY === null) return null;
          if (gesture.phase === 'start') {
            moveStarts.set(ctx.entityId, { x: curX, y: curY });
            return null;
          }
          const base = moveStarts.get(ctx.entityId) ?? { x: curX, y: curY };
          const denomW = Math.max(120, ctx.stageSize.width * ctx.zoom);
          const denomH = Math.max(120, ctx.stageSize.height * ctx.zoom);
          const nextX = Math.max(
            -0.8,
            Math.min(0.8, Number((base.x + gesture.dxScreen / denomW).toFixed(3))),
          );
          const nextY = Math.max(
            -0.8,
            Math.min(0.8, Number((base.y + gesture.dyScreen / denomH).toFixed(3))),
          );
          if (gesture.phase === 'end') moveStarts.delete(ctx.entityId);
          return {
            kind: 'controls',
            updates: [
              {
                targetId: ctx.entityId,
                controlId: 'entity.x',
                value: nextX,
                coalesceKey: `${gesture.coalesceKey}:x`,
              },
              {
                targetId: ctx.entityId,
                controlId: 'entity.y',
                value: nextY,
                coalesceKey: `${gesture.coalesceKey}:y`,
              },
            ],
          };
        }
        case 'scale': {
          if (gesture.phase === 'cancel') {
            sizeStarts.delete(ctx.entityId);
            return null;
          }
          const curSize = findSliderValue(ctx.inspectorSections, 'entity.size');
          if (curSize === null) return null;
          if (gesture.phase === 'start') {
            sizeStarts.set(ctx.entityId, curSize);
            return null;
          }
          const baseSize = sizeStarts.get(ctx.entityId) ?? curSize;
          const nextSize = Math.max(
            0.05,
            Math.min(2.2, Number((baseSize * gesture.scaleRatio).toFixed(2))),
          );
          if (gesture.phase === 'end') sizeStarts.delete(ctx.entityId);
          return {
            kind: 'controls',
            updates: [
              {
                targetId: ctx.entityId,
                controlId: 'entity.size',
                value: nextSize,
                coalesceKey: gesture.coalesceKey,
              },
            ],
          };
        }
        case 'nudge': {
          const curX = findSliderValue(ctx.inspectorSections, 'entity.x');
          const curY = findSliderValue(ctx.inspectorSections, 'entity.y');
          if (curX === null || curY === null) return null;
          const updates: Array<{
            targetId: string;
            controlId: string;
            value: number;
          }> = [];
          if (gesture.dxNorm !== 0) {
            updates.push({
              targetId: ctx.entityId,
              controlId: 'entity.x',
              value: Math.max(-0.8, Math.min(0.8, Number((curX + gesture.dxNorm).toFixed(3)))),
            });
          }
          if (gesture.dyNorm !== 0) {
            updates.push({
              targetId: ctx.entityId,
              controlId: 'entity.y',
              value: Math.max(-0.8, Math.min(0.8, Number((curY + gesture.dyNorm).toFixed(3)))),
            });
          }
          return updates.length > 0 ? { kind: 'controls', updates } : null;
        }
        case 'resizeBox':
        default:
          return null;
      }
    },
  };
}

export type BrushworkRenderEnginePlugin = RenderEnginePlugin & {
  configureRuntime(config: Record<string, unknown>): void;
};

export function createBrushworkEnginePlugin(options?: MainStageHostOptions): BrushworkRenderEnginePlugin {
  return {
    targetId: 'dotwork/brushwork',
    capabilities: BRUSHWORK_ENGINE_CAPABILITIES,
    inspectorAdapter: particleInspectorAdapter as RenderEnginePlugin['inspectorAdapter'],
    selectionManipulator: createBrushworkSelectionManipulator(),
    canvasTools: BRUSHWORK_CANVAS_TOOLS,
    buildToolGestureOps: buildBrushworkToolGestureOps,
    dropActions: brushworkDropActions,
    configureRuntime(config: Record<string, unknown>) {
      if ('portableGpu' in config) {
        setBrushworkPortableGpuSpec(config['portableGpu']);
      }
    },
    describeCompiledPayload(payload: unknown, pcPath: string) {
      if (!isBookDocument(payload)) return null;
      return {
        document: payload,
        routePath: pcPath,
      };
    },
    createPreviewProvider() {
      return {
        acquire(req, onFrame) {
          const w = Math.max(80, Math.round(req.width));
          const h = Math.max(48, Math.round(req.height));
          const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><radialGradient id="g" cx="35%" cy="35%" r="70%"><stop offset="0%" stop-color="#e8c47a" stop-opacity="0.45"/><stop offset="60%" stop-color="#6ee7b7" stop-opacity="0.18"/><stop offset="100%" stop-color="#0f1116" stop-opacity="1"/></radialGradient></defs><rect width="${w}" height="${h}" fill="url(#g)"/><circle cx="${w * 0.34}" cy="${h * 0.45}" r="8" fill="#e8c47a" opacity="0.85"/><circle cx="${w * 0.56}" cy="${h * 0.38}" r="5" fill="#6ee7b7" opacity="0.8"/><circle cx="${w * 0.68}" cy="${h * 0.6}" r="6" fill="#93c5fd" opacity="0.7"/></svg>`;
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
      const listeners = new Set<(fact: RendererFact) => void>();
      let inner: StageHost | null = null;
      let innerUnsub: (() => void) | null = null;
      let ownedContainer: HTMLElement | null = null;
      let ownedCanvas: HTMLCanvasElement | null = null;
      let contextRecoveryCleanup: (() => void) | null = null;
      let activeEngineMode: 'rust-wasm-gpu' | 'js-fallback' | null = null;
      let latestNativeGaps: BrushworkNativeGap[] = [];
      let portableFailed = false;
      let lastSceneIndex: number | undefined;
      let lastMountBox: { width: number; height: number; dpr: number } | undefined;
      let disposed = false;
      const initialCandidate = ctx.mount?.compiledPayload ?? ctx.initialPayload;
      let pendingBook: BookDocument | null = isBookDocument(initialCandidate)
        ? initialCandidate
        : null;
      const pendingRoleOverrides = new Map<string, string>();
      const pendingParamOverrides = new Map<string, unknown>();
      if (ctx.mount?.params) {
        for (const [k, v] of Object.entries(ctx.mount.params)) {
          pendingParamOverrides.set(k, v);
        }
      }
      let latestNormRects: Record<string, Box> = {};
      let latestEntities: Array<{ id: string; name: string; isBackdrop?: boolean; depth?: number; normRect?: Box }> = [];
      let stageWidth = 640;
      let stageHeight = 400;
      let documentRevision = 0;
      let geomRevision = 0;
      let frameSeq = 0;

      const normToCssBox = (nr: Box): Box => ({
        x: nr.x * stageWidth,
        y: nr.y * stageHeight,
        width: nr.width * stageWidth,
        height: nr.height * stageHeight,
      });

      const geometry = createStageGeometryChannel({
        targetId: 'dotwork/brushwork',
        space: 'normalized',
        emit: (fact) => {
          // `mainHost` already emits `rectsUpdated` on durable commits; channel handles `nodeRectsUpdated` + 60fps `observeSelection`.
          if (fact.kind === 'nodeRectsUpdated') {
            for (const l of listeners) l(fact);
          }
        },
        toStageCssBox: normToCssBox,
      });

      const commitNormRectsToChannel = (rects: Record<string, Box>, liveOnly: boolean) => {
        latestNormRects = rects;
        frameSeq += 1;
        const nodes: NodeRect[] = [];
        let z = 0;
        const seen = new Set<string>();
        for (const ent of latestEntities) {
          const box = rects[ent.id] ?? ent.normRect;
          if (!box) continue;
          seen.add(ent.id);
          const isAmbient = Boolean(ent.isBackdrop || (typeof ent.depth === 'number' && ent.depth >= 0.85));
          nodes.push({
            nodeId: ent.id,
            sourceId: ent.id,
            label: ent.name,
            role: isAmbient ? 'surface' : 'object',
            bounds: box,
            zOrder: z++,
          });
        }
        for (const [id, box] of Object.entries(rects)) {
          if (seen.has(id)) continue;
          nodes.push({
            nodeId: id,
            sourceId: id,
            label: id,
            role: 'object',
            bounds: box,
            zOrder: z++,
          });
        }
        geometry.commit({
          revision: ++geomRevision,
          epoch: geometry.getEpoch(),
          nodes,
          liveOnly,
        });
      };

      const observeFact = (fact: RendererFact) => {
        if (fact.kind === 'rectsUpdated') {
          commitNormRectsToChannel(fact.rects, false);
        } else if (fact.kind === 'bookLoaded') {
          latestEntities = (fact.entities as import('./bookTypes.ts').RenderedEntity[]).map((e) => ({
            id: e.id,
            name: e.name,
            isBackdrop: e.isBackdrop,
            depth: e.depth,
            normRect: e.normRect,
          }));
          commitNormRectsToChannel(fact.rects, false);
        }
      };
      const unsubSignals = ctx.signals?.subscribe('*', () => {
        const snap = ctx.signals?.snapshot() ?? {};
        for (const [driver, value] of Object.entries(snap)) {
          if (typeof value === 'number' || typeof value === 'boolean') {
            inner?.send({ kind: 'setDriver', driver, value });
          }
        }
      });

      let attachedCanvas: HTMLCanvasElement | null = null;

      const chooseEngineMode = (candidateBook: BookDocument | null): 'rust-wasm-gpu' | 'js-fallback' => {
        const eligibility = evaluateBrushworkNativeEligibility(candidateBook);
        latestNativeGaps = eligibility.gaps;
        if (
          !portableFailed &&
          ownedContainer !== null &&
          eligibility.eligible &&
          getBrushworkPortableGpuPasses() !== null &&
          getBrushworkPortableGpuRunnerFactory() !== null
        ) {
          return 'rust-wasm-gpu';
        }
        return 'js-fallback';
      };

      const wireInnerHost = (
        canvas: HTMLCanvasElement,
        mode: 'rust-wasm-gpu' | 'js-fallback',
        sendMountFromBox?: { width: number; height: number; dpr: number },
      ) => {
        activeEngineMode = mode;
        const isTransparent = Boolean(
          options?.transparent ||
            (pendingBook &&
              (pendingBook as unknown as Record<string, unknown>)['transparent'] === true),
        );
        const passes = getBrushworkPortableGpuPasses();
        const runnerFactory = getBrushworkPortableGpuRunnerFactory();
        if (mode === 'rust-wasm-gpu' && passes && runnerFactory) {
          inner = createPortableBrushworkStageHost(canvas, {
            passes,
            runnerFactory,
            onLiveRects: (rects) => commitNormRectsToChannel(rects, true),
            shouldMeasureLiveRects: () => geometry.hasObservers(),
            onFatalError: () => {
              if (disposed || portableFailed) return;
              portableFailed = true;
              if (ownedContainer) {
                mountIntoOwnedContainer('js-fallback');
              }
            },
          });
        } else {
          activeEngineMode = 'js-fallback';
          inner = createMainStageHost(canvas, {
            ...options,
            transparent: isTransparent,
            onLiveRects: (rects) => commitNormRectsToChannel(rects, true),
            shouldMeasureLiveRects: () => geometry.hasObservers(),
          });
          contextRecoveryCleanup = attachWebGlContextRecovery(canvas, {
            onRestored: () => {
              if (pendingBook) {
                inner?.send({ kind: 'setBook', book: pendingBook });
              }
              for (const [role, colour] of pendingRoleOverrides.entries()) {
                inner?.send({ kind: 'applyControl', control: { kind: 'role', role, colour } });
              }
            },
          });
        }
        innerUnsub = inner.subscribe((fact) => {
          observeFact(fact);
          for (const l of listeners) l(fact);
        });
        if (sendMountFromBox) {
          lastMountBox = sendMountFromBox;
          stageWidth = sendMountFromBox.width;
          stageHeight = sendMountFromBox.height;
          inner.send({
            kind: 'mount',
            width: sendMountFromBox.width,
            height: sendMountFromBox.height,
            dpr: sendMountFromBox.dpr,
          });
        }
        if (pendingBook) {
          inner.send(
            typeof lastSceneIndex === 'number'
              ? { kind: 'setBook', book: pendingBook, sceneIndex: lastSceneIndex }
              : { kind: 'setBook', book: pendingBook },
          );
        }
        for (const [k, v] of pendingParamOverrides.entries()) {
          if (k === 'scene' && typeof v === 'string') {
            inner.send({ kind: 'applyControl', control: { kind: 'scene', id: v } });
          } else {
            inner.send({ kind: 'applyControl', control: { kind: 'param', id: k, value: v } });
          }
        }
        for (const [role, colour] of pendingRoleOverrides.entries()) {
          inner.send({ kind: 'applyControl', control: { kind: 'role', role, colour } });
        }
      };

      const mountIntoOwnedContainer = (mode: 'rust-wasm-gpu' | 'js-fallback') => {
        if (disposed || !ownedContainer) return;
        if (innerUnsub) {
          innerUnsub();
          innerUnsub = null;
        }
        if (inner) {
          inner.dispose();
          inner = null;
        }
        if (contextRecoveryCleanup) {
          contextRecoveryCleanup();
          contextRecoveryCleanup = null;
        }
        if (ownedCanvas) {
          ownedCanvas.remove();
          ownedCanvas = null;
        }
        const doc = ownedContainer.ownerDocument;
        const canvas = doc.createElement('canvas');
        canvas.style.width = '100%';
        canvas.style.height = '100%';
        canvas.style.minHeight = '140px';
        canvas.style.display = 'block';
        ownedContainer.appendChild(canvas);
        ownedCanvas = canvas;

        const rect = ownedContainer.getBoundingClientRect?.();
        const width = Math.max(
          120,
          Math.round(
            ownedContainer.clientWidth ||
              ownedContainer.offsetWidth ||
              rect?.width ||
              lastMountBox?.width ||
              320,
          ),
        );
        const height = Math.max(
          120,
          Math.round(
            ownedContainer.clientHeight ||
              ownedContainer.offsetHeight ||
              rect?.height ||
              lastMountBox?.height ||
              180,
          ),
        );
        const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : lastMountBox?.dpr ?? 1;
        wireInnerHost(canvas, mode, { width, height, dpr });
      };

      const reconcileEngineMode = (): boolean => {
        if (disposed || !ownedContainer) return false;
        const desired = chooseEngineMode(pendingBook);
        if (desired !== activeEngineMode) {
          mountIntoOwnedContainer(desired);
          return true;
        }
        return false;
      };

      const unsubPortableConfig = subscribeBrushworkPortableGpuConfig(() => {
        reconcileEngineMode();
      });

      // Warm pkg-brushwork WASM eagerly so native books route directly to Rust WASM + PortableGpu.
      void loadBrushworkWasm()
        .then(() => {
          reconcileEngineMode();
        })
        .catch(() => {
          // Headless/no-WASM test environments continue on js-fallback cleanly.
        });

      const attachCanvasElement = (canvasId: string, canvas: HTMLCanvasElement | null) => {
        if (inner && canvasId !== 'main') {
          inner.authoring?.attachCanvasElement?.(canvasId, canvas);
          return;
        }
        if (inner && canvasId === 'main' && canvas === attachedCanvas) return;
        if (innerUnsub) {
          innerUnsub();
          innerUnsub = null;
        }
        if (inner) {
          inner.dispose();
          inner = null;
        }
        if (contextRecoveryCleanup) {
          contextRecoveryCleanup();
          contextRecoveryCleanup = null;
        }
        if (ownedCanvas) {
          ownedCanvas.remove();
          ownedCanvas = null;
        }
        ownedContainer = null;
        attachedCanvas = canvas;
        if (!canvas) return;
        wireInnerHost(canvas, 'js-fallback');
      };

      const boardOwnedCanvases = new Map<string, HTMLCanvasElement>();
      const detachBoardCanvases = () => {
        for (const [id, canvas] of boardOwnedCanvases) {
          inner?.authoring?.attachCanvasElement?.(id, null);
          canvas.remove();
        }
        boardOwnedCanvases.clear();
      };

      const attachSurfaceElement = (surfaceId: SurfaceId, container: HTMLElement | null) => {
        if (surfaceId !== 'main') {
          const prevCanvas = boardOwnedCanvases.get(surfaceId);
          if (prevCanvas) {
            inner?.authoring?.attachCanvasElement?.(surfaceId, null);
            prevCanvas.remove();
            boardOwnedCanvases.delete(surfaceId);
          }
          if (!container) return;
          const doc = container.ownerDocument;
          const canvas = doc.createElement('canvas');
          canvas.style.width = '100%';
          canvas.style.height = '100%';
          canvas.style.display = 'block';
          container.appendChild(canvas);
          boardOwnedCanvases.set(surfaceId, canvas);
          inner?.authoring?.attachCanvasElement?.(surfaceId, canvas);
          return;
        }
        detachBoardCanvases();
        if (innerUnsub) {
          innerUnsub();
          innerUnsub = null;
        }
        if (inner) {
          inner.dispose();
          inner = null;
        }
        if (contextRecoveryCleanup) {
          contextRecoveryCleanup();
          contextRecoveryCleanup = null;
        }
        if (ownedCanvas) {
          ownedCanvas.remove();
          ownedCanvas = null;
        }
        attachedCanvas = null;
        ownedContainer = container;
        if (!container) {
          activeEngineMode = null;
          return;
        }
        mountIntoOwnedContainer(chooseEngineMode(pendingBook));
      };

      const authoringBase: AuthoringHost = {
        attachCanvasElement,
        attachSurfaceElement,
        setParam(paramId, value) {
          pendingParamOverrides.set(paramId, value);
          inner?.send({ kind: 'applyControl', control: { kind: 'param', id: paramId, value } });
        },
        setControl(controlId, value, targetEntityId) {
          inner?.authoring?.setControl?.(controlId, value, targetEntityId);
        },
        previewControl(controlId, value, targetEntityId) {
          if (controlId.startsWith('entity.') || controlId.startsWith('style.')) {
            return Boolean(inner?.authoring?.previewControl?.(controlId, value, targetEntityId));
          }
          const propName = controlId.startsWith('pc.prop:')
            ? controlId.slice('pc.prop:'.length)
            : controlId.startsWith('pc.arg:')
              ? controlId.slice('pc.arg:'.length)
              : null;
          if (!propName) return false;
          const rawBook = pendingBook as unknown as Record<string, unknown> | null;
          const iface = rawBook?.['interface'] as
            | { roles?: Array<{ role: string; targets?: Array<{ param?: string }> }> }
            | undefined;
          const matchedRole =
            iface?.roles?.find(
              (r) => r.role === propName || r.targets?.some((t) => t.param === propName),
            )?.role ?? null;
          if (matchedRole && typeof value === 'string' && value.startsWith('#')) {
            pendingRoleOverrides.set(matchedRole, value);
            inner?.send({ kind: 'applyControl', control: { kind: 'role', role: matchedRole, colour: value } });
            return true;
          }
          if (propName === 'scene' && typeof value === 'string') {
            pendingParamOverrides.set('scene', value);
            inner?.send({ kind: 'applyControl', control: { kind: 'scene', id: value } });
            return true;
          }
          pendingParamOverrides.set(propName, value);
          inner?.send({ kind: 'applyControl', control: { kind: 'param', id: propName, value } });
          return true;
        },
        clearPreviewControl(controlId, targetEntityId) {
          inner?.authoring?.clearPreviewControl?.(controlId, targetEntityId);
        },
        undo() {
          inner?.authoring?.undo?.();
        },
        redo() {
          inner?.authoring?.redo?.();
        },
        getActiveEngineMode() {
          return activeEngineMode;
        },
        getNativeGaps() {
          return latestNativeGaps;
        },
      } as AuthoringHost;
      // Delegate all remaining AuthoringHost methods (multi-board, variants, bundle export, etc.)
      // directly to the live inner host so root plugin mounts preserve 100% authoring parity.
      const authoring: AuthoringHost = new Proxy(authoringBase, {
        get(target, prop, receiver) {
          if (prop in target) {
            return Reflect.get(target, prop, receiver);
          }
          const innerAuthoring = inner?.authoring as Record<PropertyKey, unknown> | undefined;
          const val = innerAuthoring?.[prop];
          return typeof val === 'function' ? val.bind(innerAuthoring) : val;
        },
      });

      const captureFrame = async (opts?: {
        width?: number;
        height?: number;
        format?: 'png' | 'webp' | 'svg';
        time?: number;
      }): Promise<CapturedFrameResult | null> => {
        if (typeof opts?.time === 'number' && Number.isFinite(opts.time)) {
          inner?.send({ kind: 'seek', timeSeconds: opts.time });
        }
        const fromInner = await inner?.captureFrame?.(opts);
        if (fromInner) return fromInner;
        const targetCanvas = ownedCanvas ?? attachedCanvas;
        if (!targetCanvas || targetCanvas.width === 0 || targetCanvas.height === 0) return null;
        try {
          return {
            dataUrl: targetCanvas.toDataURL('image/png'),
            width: targetCanvas.width,
            height: targetCanvas.height,
            format: 'png',
          };
        } catch {
          return null;
        }
      };

      const interaction: StageInteractionHost = {
        async hitTest(req) {
          const res = geometry.hitTest(req, {
            filter: (node) => node.role !== 'surface',
          });
          return {
            ...res,
            revision: documentRevision,
            frameId: frameSeq,
          };
        },
        async hitTestBox(req) {
          const res = geometry.hitTestBox(req, {
            filter: (node) => node.role !== 'surface',
          });
          return {
            ...res,
            revision: documentRevision,
            frameId: frameSeq,
          };
        },
        observeSelection(refs, listener) {
          return geometry.observeSelection(refs, listener);
        },
        async measure(req) {
          const fromNr = latestNormRects[req.from.runtimeId];
          const toNr = req.to ? latestNormRects[req.to.runtimeId] : null;
          if (!fromNr || !toNr || req.from.runtimeId === req.to?.runtimeId) return [];
          const a = normToCssBox(fromNr);
          const b = normToCssBox(toNr);
          const ax = a.x + a.width / 2;
          const ay = a.y + a.height / 2;
          const bx = b.x + b.width / 2;
          const by = b.y + b.height / 2;
          const dist = Math.round(Math.hypot(bx - ax, by - ay));
          return [
            {
              id: `bw-dist-${req.from.runtimeId}-${req.to!.runtimeId}`,
              tone: 'measurement',
              shape: { kind: 'polyline', points: [{ x: ax, y: ay }, { x: bx, y: by }] },
              label: `${dist}px`,
            },
          ];
        },
        async resolveDropTargets(req): Promise<DropTarget[]> {
          const hit = await this.hitTest({
            requestId: req.requestId,
            surfaceId: req.surfaceId,
            point: req.point,
            intent: 'hover',
          });
          const ownerRef: NodeRef = hit.target?.ref ?? {
            targetId: 'dotwork/brushwork',
            surfaceId: req.surfaceId,
            mountPath: [],
            runtimeId: 'scene',
          };
          const zone: DropZoneSpec = {
            id: hit.target ? `attach:${hit.target.ref.runtimeId}` : 'spatial:scene',
            owner: ownerRef,
            targetId: 'dotwork/brushwork',
            acceptsTargets: ['dotwork/brushwork'],
            acceptsChildMounts: false,
          };
          const compat = evaluateDropCompatibility(req.source, zone, ctx.registry);
          return [
            {
              id: zone.id,
              label: hit.target
                ? `Attach to ${hit.target.label}`
                : `Place ${req.source.name} in scene`,
              surfaceId: req.surfaceId,
              revision: req.documentRevision,
              zone,
              placement: hit.target
                ? { kind: 'attach', anchor: hit.target.ref }
                : { kind: 'spatial', point: req.point },
              overlays: [
                {
                  id: `bw-drop-${zone.id}`,
                  tone: 'drop',
                  shape: { kind: 'point', x: req.point.x, y: req.point.y, radius: 14 },
                  label: compat.ok
                    ? hit.target
                      ? `Attach to ${hit.target.label}`
                      : `Place ${req.source.name}`
                    : compat.reason,
                },
              ],
              acceptance: compat.ok
                ? {
                    status: 'accepted',
                    composition: compat.mode,
                    commitToken: `bw-drop:${req.documentRevision}:${zone.id}`,
                  }
                : { status: 'rejected', reason: compat.reason },
            },
          ];
        },
      };

      return {
        send(command: RendererCommand) {
          if (command.kind === 'resize') {
            stageWidth = Math.max(1, command.width);
            stageHeight = Math.max(1, command.height);
          } else if (command.kind === 'applyPayload' && isBookDocument(command.payload)) {
            documentRevision += 1;
            // Clear stale per-beat overrides so History Mode scrubbing is 100% idempotent.
            pendingRoleOverrides.clear();
            pendingParamOverrides.clear();
            pendingBook = command.payload;
            if (reconcileEngineMode()) return;
            // Forward `applyPayload` directly so inner host preserves the active scene index.
            inner?.send({ kind: 'applyPayload', payload: pendingBook });
            return;
          } else if (command.kind === 'setScene') {
            if (typeof command.sceneIndex === 'number' && Number.isFinite(command.sceneIndex)) {
              lastSceneIndex = Math.max(0, Math.round(command.sceneIndex));
            }
          } else if (command.kind === 'setBook') {
            documentRevision += 1;
            pendingBook = command.book as BookDocument;
            if (typeof command.sceneIndex === 'number' && Number.isFinite(command.sceneIndex)) {
              lastSceneIndex = Math.max(0, Math.round(command.sceneIndex));
            }
            if (reconcileEngineMode()) return;
          } else if (command.kind === 'applyControl') {
            if (command.control.kind === 'surface') {
              const { width, height, backingScale } = command.control.surface;
              stageWidth = Math.max(1, Math.round(width));
              stageHeight = Math.max(1, Math.round(height));
              inner?.send({
                kind: 'resize',
                width: stageWidth,
                height: stageHeight,
                dpr: backingScale ?? 1,
              });
              geometry.notifyObservers();
              return;
            } else if (command.control.kind === 'role') {
              pendingRoleOverrides.set(command.control.role, command.control.colour);
            } else if (command.control.kind === 'param') {
              pendingParamOverrides.set(command.control.id, command.control.value);
            } else if (command.control.kind === 'clearParam') {
              pendingParamOverrides.delete(command.control.id);
            }
          }
          inner?.send(command);
        },
        subscribe(listener) {
          listeners.add(listener);
          return () => listeners.delete(listener);
        },
        captureFrame,
        dispose() {
          disposed = true;
          unsubPortableConfig();
          unsubSignals?.();
          contextRecoveryCleanup?.();
          contextRecoveryCleanup = null;
          detachBoardCanvases();
          if (innerUnsub) innerUnsub();
          inner?.dispose();
          inner = null;
          ownedCanvas?.remove();
          ownedCanvas = null;
          ownedContainer = null;
          activeEngineMode = null;
          attachedCanvas = null;
          geometry.dispose();
          listeners.clear();
        },
        authoring,
        interaction,
      };
    },
  };
}

export const brushworkEnginePlugin: BrushworkRenderEnginePlugin = createBrushworkEnginePlugin();

function isBookDocument(val: unknown): val is BookDocument {
  if (!val || typeof val !== 'object') return false;
  const obj = val as Record<string, unknown>;
  return Array.isArray(obj['scenes']) && typeof obj['entities'] === 'object';
}
