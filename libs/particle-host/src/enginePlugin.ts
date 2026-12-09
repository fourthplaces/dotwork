// First-party `RenderEnginePlugin` for `target dotwork/brushwork` (painterly particle books).
// Plugs into any `RenderEngineRegistry` identically to `html` and `dotwork/skin`.

import {
  attachWebGlContextRecovery,
  evaluateDropCompatibility,
  type AuthoringHost,
  type BookDocument,
  type Box,
  type CanvasToolCommitPlan,
  type CanvasToolGesture,
  type CanvasToolSpec,
  type CapturedFrameResult,
  type DropActionSpec,
  type DropSourceKind,
  type DropTarget,
  type DropZoneSpec,
  type EngineAiManifest,
  type EngineCapabilities,
  type EngineSelectionManipulator,
  type HitCandidate,
  type InspectorSection,
  type NodeRef,
  type OverlayPrimitive,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type RendererFact,
  type StageHost,
  type StageInteractionHost,
  type SurfaceId,
} from '@dotwork/stage-protocol';
import { createMainStageHost, type MainStageHostOptions } from './mainHost.ts';
import { particleInspectorAdapter } from './inspector.ts';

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

export const BRUSHWORK_AI_MANIFEST: EngineAiManifest = {
  targetId: 'dotwork/brushwork',
  label: 'Dotwork Brushwork',
  summary:
    'Stateful painterly particle simulation with multi-layer depth decomposition, scenes, holds, spring transitions, and portable behavior.js scripting.',
  exportFormats: ['dotwork', 'portable-html', 'mp4', 'mov', 'gif', 'sprite-sheet', 'png', 'svg-glyph', 'pc'],
};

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
  let moveStart: { x: number; y: number } | null = null;
  let sizeStart: number | null = null;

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
          const curX = findSliderValue(ctx.inspectorSections, 'entity.x');
          const curY = findSliderValue(ctx.inspectorSections, 'entity.y');
          if (curX === null || curY === null) return null;
          if (gesture.phase === 'start') {
            moveStart = { x: curX, y: curY };
            return null;
          }
          const base = moveStart ?? { x: curX, y: curY };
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
          if (gesture.phase === 'end') moveStart = null;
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
          const curSize = findSliderValue(ctx.inspectorSections, 'entity.size');
          if (curSize === null) return null;
          if (gesture.phase === 'start') {
            sizeStart = curSize;
            return null;
          }
          const baseSize = sizeStart ?? curSize;
          const nextSize = Math.max(
            0.05,
            Math.min(2.2, Number((baseSize * gesture.scaleRatio).toFixed(2))),
          );
          if (gesture.phase === 'end') sizeStart = null;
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

export function createBrushworkEnginePlugin(options?: MainStageHostOptions): RenderEnginePlugin {
  return {
    targetId: 'dotwork/brushwork',
    capabilities: BRUSHWORK_ENGINE_CAPABILITIES,
    inspectorAdapter: particleInspectorAdapter as RenderEnginePlugin['inspectorAdapter'],
    selectionManipulator: createBrushworkSelectionManipulator(),
    canvasTools: BRUSHWORK_CANVAS_TOOLS,
    buildToolGestureOps: buildBrushworkToolGestureOps,
    dropActions: brushworkDropActions,
    aiManifest: BRUSHWORK_AI_MANIFEST,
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
      let ownedCanvas: HTMLCanvasElement | null = null;
      let contextRecoveryCleanup: (() => void) | null = null;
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
      let frameSeq = 0;
      const selectionObservers = new Set<{
        refs: readonly NodeRef[];
        listener: (update: {
          surfaceId: SurfaceId;
          revision: number;
          frameId?: number;
          overlays: OverlayPrimitive[];
        }) => void;
      }>();

      const normToCssBox = (nr: Box): Box => ({
        x: nr.x * stageWidth,
        y: nr.y * stageHeight,
        width: nr.width * stageWidth,
        height: nr.height * stageHeight,
      });

      const notifySelectionObservers = () => {
        if (selectionObservers.size === 0) return;
        frameSeq += 1;
        for (const sub of selectionObservers) {
          const overlays: OverlayPrimitive[] = [];
          for (const ref of sub.refs) {
            const nr =
              latestNormRects[ref.runtimeId] ??
              latestEntities.find((e) => e.id === ref.runtimeId)?.normRect;
            if (!nr) continue;
            const ent = latestEntities.find((e) => e.id === ref.runtimeId);
            overlays.push({
              id: `bw-sel-${ref.runtimeId}`,
              tone: 'selection',
              shape: { kind: 'rect', box: normToCssBox(nr) },
              label: ent?.name ?? ref.runtimeId,
            });
          }
          sub.listener({
            surfaceId: sub.refs[0]?.surfaceId ?? 'main',
            revision: documentRevision,
            frameId: frameSeq,
            overlays,
          });
        }
      };

      const observeFact = (fact: RendererFact) => {
        if (fact.kind === 'rectsUpdated') {
          latestNormRects = fact.rects;
          notifySelectionObservers();
        } else if (fact.kind === 'bookLoaded') {
          latestNormRects = fact.rects;
          latestEntities = fact.entities.map((e) => ({
            id: e.id,
            name: e.name,
            isBackdrop: e.isBackdrop,
            depth: e.depth,
            normRect: e.normRect,
          }));
          notifySelectionObservers();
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

      const attachSurfaceElement = (_surfaceId: SurfaceId, container: HTMLElement | null) => {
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
        if (!container) return;

        const doc = container.ownerDocument;
        const canvas = doc.createElement('canvas');
        canvas.style.width = '100%';
        canvas.style.height = '100%';
        canvas.style.minHeight = '140px';
        canvas.style.display = 'block';
        container.appendChild(canvas);
        ownedCanvas = canvas;

        const isTransparent = Boolean(
          options?.transparent ||
            (pendingBook &&
              (pendingBook as unknown as Record<string, unknown>)['transparent'] === true),
        );
        inner = createMainStageHost(canvas, { ...options, transparent: isTransparent });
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
        innerUnsub = inner.subscribe((fact) => {
          observeFact(fact);
          for (const l of listeners) l(fact);
        });
        const rect = container.getBoundingClientRect?.();
        const width = Math.max(
          120,
          Math.round(container.clientWidth || container.offsetWidth || rect?.width || 320),
        );
        const height = Math.max(
          120,
          Math.round(container.clientHeight || container.offsetHeight || rect?.height || 180),
        );
        stageWidth = width;
        stageHeight = height;
        const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
        inner.send({ kind: 'mount', width, height, dpr });
        if (pendingBook) {
          inner.send({ kind: 'setBook', book: pendingBook });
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

      const authoring: AuthoringHost = {
        attachSurfaceElement,
        setParam(paramId, value) {
          pendingParamOverrides.set(paramId, value);
          inner?.send({ kind: 'applyControl', control: { kind: 'param', id: paramId, value } });
        },
        setControl(controlId, value, targetEntityId) {
          inner?.authoring?.setControl?.(controlId, value, targetEntityId);
        },
        previewControl(controlId, value) {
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
        undo() {
          inner?.authoring?.undo?.();
        },
        redo() {
          inner?.authoring?.redo?.();
        },
      };

      const captureFrame = async (opts?: {
        width?: number;
        height?: number;
        format?: 'png' | 'webp' | 'svg';
        time?: number;
      }): Promise<CapturedFrameResult | null> => {
        if (typeof opts?.time === 'number' && Number.isFinite(opts.time)) {
          inner?.send({ kind: 'seek', timeSeconds: opts.time });
        }
        if (!ownedCanvas || ownedCanvas.width === 0 || ownedCanvas.height === 0) return null;
        try {
          return {
            dataUrl: ownedCanvas.toDataURL('image/png'),
            width: ownedCanvas.width,
            height: ownedCanvas.height,
            format: 'png',
          };
        } catch {
          return null;
        }
      };

      const interaction: StageInteractionHost = {
        async hitTest(req) {
          const hits: Array<{ cand: HitCandidate; area: number; isAmbient: boolean }> = [];
          for (const ent of latestEntities) {
            const nr = latestNormRects[ent.id] ?? ent.normRect;
            if (!nr) continue;
            const box = normToCssBox(nr);
            if (
              req.point.x >= box.x &&
              req.point.x <= box.x + box.width &&
              req.point.y >= box.y &&
              req.point.y <= box.y + box.height
            ) {
              const normArea = Math.max(0, nr.width) * Math.max(0, nr.height);
              const isAmbient = Boolean(
                ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05),
              );
              const ref: NodeRef = {
                targetId: 'dotwork/brushwork',
                surfaceId: req.surfaceId,
                mountPath: [],
                runtimeId: ent.id,
                sourceId: ent.id,
              };
              hits.push({
                area: Math.max(0, box.width) * Math.max(0, box.height),
                isAmbient,
                cand: {
                  ref,
                  label: ent.name,
                  role: isAmbient ? 'ambient' : 'object',
                  selectable: !isAmbient,
                  drillable: false,
                  overlays: [
                    {
                      id: `bw-hit-${ent.id}`,
                      tone: req.intent === 'hover' ? 'hover' : 'selection',
                      shape: { kind: 'rect', box },
                      label: ent.name,
                    },
                  ],
                },
              });
            }
          }
          hits.sort((a, b) => {
            if (a.isAmbient !== b.isAmbient) return a.isAmbient ? 1 : -1;
            return a.area - b.area;
          });
          const fg = hits.filter((h) => !h.isAmbient);
          const target = fg[0]?.cand ?? null;
          return {
            requestId: req.requestId,
            revision: documentRevision,
            frameId: frameSeq,
            target,
            path: fg.map((h) => h.cand),
          };
        },
        observeSelection(refs, listener) {
          const entry = { refs, listener };
          selectionObservers.add(entry);
          notifySelectionObservers();
          return () => {
            selectionObservers.delete(entry);
          };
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
            pendingBook = command.payload;
            inner?.send({ kind: 'setBook', book: pendingBook });
            return;
          } else if (command.kind === 'setBook') {
            documentRevision += 1;
            pendingBook = command.book;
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
              notifySelectionObservers();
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
          unsubSignals?.();
          contextRecoveryCleanup?.();
          contextRecoveryCleanup = null;
          if (innerUnsub) innerUnsub();
          inner?.dispose();
          inner = null;
          ownedCanvas?.remove();
          ownedCanvas = null;
          selectionObservers.clear();
          listeners.clear();
        },
        authoring,
        interaction,
      };
    },
  };
}

export const brushworkEnginePlugin: RenderEnginePlugin = createBrushworkEnginePlugin();

function isBookDocument(val: unknown): val is BookDocument {
  if (!val || typeof val !== 'object') return false;
  const obj = val as Record<string, unknown>;
  return Array.isArray(obj['scenes']) && typeof obj['entities'] === 'object';
}
