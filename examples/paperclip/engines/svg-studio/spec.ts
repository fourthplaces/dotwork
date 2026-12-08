import type { WebEngineNode, WebEngineScene, WebEngineSpec } from '@dotwork/code-runtime';
import type { Box, InspectorSection, LayerNode, PcExpr, PcMutationOp } from '@dotwork/stage-protocol';
import {
  applyOverridesAndStyle,
  exportCleanSvg,
  exportReactSvgComponent,
  parseSvgMarkup,
  resolveSvgDocument,
  SVG_STYLE_MODES,
  type SvgLayerOverride,
  type SvgLineCap,
  type SvgStyleMode,
  type SvgVectorDocument,
  type SvgVectorLayer,
} from './model.ts';

export interface SvgStudioState {
  doc: SvgVectorDocument;
  srcKey: string;
  styleMode: SvgStyleMode;
  strokeWidth: number;
  lineCap: SvgLineCap;
  accent: string;
  background: string;
  width: number;
  height: number;
  padding: number;
  showGrid: boolean;
  overrides: SvgLayerOverride[];
  hostNodeId: string;
  hostSourceId: string;
  droppedSvgRaw: string | null;
  dragBaseline: Record<string, { dx: number; dy: number; scale: number; rotation: number }>;
}

const LAYER_PREFIX = 'svg-layer:';

function wrapAngle180(deg: number): number {
  const wrapped = ((((deg + 180) % 360) + 360) % 360) - 180;
  return Math.round(wrapped * 10) / 10;
}

function makeLayerId(layerId: string): string {
  return `${LAYER_PREFIX}${layerId}`;
}

function parseLayerId(id: string): string | null {
  return id.startsWith(LAYER_PREFIX) ? id.slice(LAYER_PREFIX.length) : null;
}

function findCanvasNode(scene: WebEngineScene): WebEngineNode | null {
  const walk = (nodes: readonly WebEngineNode[]): WebEngineNode | null => {
    for (const n of nodes) {
      if (n.tag === 'SvgCanvas') return n;
      if (n.children.length > 0) {
        const hit = walk(n.children);
        if (hit) return hit;
      }
    }
    return null;
  };
  return walk(scene.nodes);
}

function strArg(args: Record<string, unknown>, key: string, fallback: string): string {
  const v = args[key];
  return typeof v === 'string' && v.trim() ? v.trim() : fallback;
}

function numArg(args: Record<string, unknown>, key: string, fallback: number): number {
  const v = Number(args[key]);
  return Number.isFinite(v) ? v : fallback;
}

function boolArg(args: Record<string, unknown>, key: string, fallback: boolean): boolean {
  const v = args[key];
  return typeof v === 'boolean' ? v : fallback;
}

function extractOverrides(canvasNode: WebEngineNode | null): SvgLayerOverride[] {
  if (!canvasNode) return [];
  const out: SvgLayerOverride[] = [];
  for (const ch of canvasNode.children) {
    if (ch.tag !== 'LayerOverride') continue;
    const match = strArg(ch.args, 'match', '');
    if (!match) continue;
    const ov: SvgLayerOverride = { match };
    if (typeof ch.args.fill === 'string') ov.fill = ch.args.fill;
    if (typeof ch.args.stroke === 'string') ov.stroke = ch.args.stroke;
    if (typeof ch.args.strokeWidth === 'number') ov.strokeWidth = ch.args.strokeWidth;
    if (typeof ch.args.opacity === 'number') ov.opacity = ch.args.opacity;
    if (typeof ch.args.dx === 'number') ov.dx = ch.args.dx;
    if (typeof ch.args.dy === 'number') ov.dy = ch.args.dy;
    if (typeof ch.args.scale === 'number') ov.scale = ch.args.scale;
    if (typeof ch.args.rotation === 'number') ov.rotation = ch.args.rotation;
    if (typeof ch.args.visible === 'boolean') ov.visible = ch.args.visible;
    out.push(ov);
  }
  return out;
}

function syncFromScene(scene: WebEngineScene, state: SvgStudioState): void {
  const canvasNode = findCanvasNode(scene);
  const args = canvasNode?.args ?? {};
  state.hostNodeId = canvasNode?.id ?? 'svg-stage';
  state.hostSourceId = canvasNode?.sourceId ?? state.hostNodeId;

  const src = state.droppedSvgRaw ?? strArg(args, 'src', 'spark-mark');
  if (src !== state.srcKey) {
    state.srcKey = src;
    state.doc = resolveSvgDocument(src);
  }

  const rawMode = strArg(args, 'styleMode', 'default') as SvgStyleMode;
  state.styleMode = SVG_STYLE_MODES.some((m) => m.id === rawMode) ? rawMode : 'default';
  state.strokeWidth = numArg(args, 'strokeWidth', 2.25);
  const cap = strArg(args, 'lineCap', 'round') as SvgLineCap;
  state.lineCap = cap === 'square' || cap === 'butt' ? cap : 'round';
  state.accent = strArg(args, 'accent', '#818cf8');
  state.background = strArg(args, 'background', '#11121a');
  state.width = numArg(args, 'width', 256);
  state.height = numArg(args, 'height', 256);
  state.padding = numArg(args, 'padding', 28);
  state.showGrid = boolArg(args, 'showGrid', true);
  if (Object.keys(state.dragBaseline).length === 0) {
    state.overrides = extractOverrides(canvasNode);
  }
}

function computeArtboardTransform(
  doc: SvgVectorDocument,
  viewport: { width: number; height: number },
  padding: number,
): { ox: number; oy: number; scale: number; boardRect: Box } {
  const safePad = Math.max(12, padding);
  const availW = Math.max(32, viewport.width - safePad * 2);
  const availH = Math.max(32, viewport.height - safePad * 2);
  const scale = Math.min(availW / doc.viewBox.width, availH / doc.viewBox.height);
  const drawW = doc.viewBox.width * scale;
  const drawH = doc.viewBox.height * scale;
  const ox = (viewport.width - drawW) / 2 - doc.viewBox.x * scale;
  const oy = (viewport.height - drawH) / 2 - doc.viewBox.y * scale;
  return {
    ox,
    oy,
    scale,
    boardRect: {
      x: (viewport.width - drawW) / 2,
      y: (viewport.height - drawH) / 2,
      width: drawW,
      height: drawH,
    },
  };
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  const rad = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.lineTo(x + w - rad, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + rad);
  ctx.lineTo(x + w, y + h - rad);
  ctx.quadraticCurveTo(x + w, y + h, x + w - rad, y + h);
  ctx.lineTo(x + rad, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - rad);
  ctx.lineTo(x, y + rad);
  ctx.quadraticCurveTo(x, y, x + rad, y);
  ctx.closePath();
}

function effectiveLayerBbox(layer: SvgVectorLayer): Box {
  const dx = layer.dx ?? 0;
  const dy = layer.dy ?? 0;
  const scale = layer.scale ?? 1;
  const cx = layer.bbox.x + layer.bbox.width / 2 + dx;
  const cy = layer.bbox.y + layer.bbox.height / 2 + dy;
  const w = Math.max(4, layer.bbox.width * scale);
  const h = Math.max(4, layer.bbox.height * scale);
  return { x: cx - w / 2, y: cy - h / 2, width: w, height: h };
}

function drawVectorLayer(
  ctx: CanvasRenderingContext2D,
  layer: SvgVectorLayer,
  lineCap: SvgLineCap,
  baseStrokeWidth: number,
): void {
  if (layer.visible === false) return;
  ctx.save();
  ctx.globalAlpha *= Math.max(0, Math.min(1, layer.opacity ?? 1));

  const dx = layer.dx ?? 0;
  const dy = layer.dy ?? 0;
  if (Math.abs(dx) > 1e-3 || Math.abs(dy) > 1e-3) {
    ctx.translate(dx, dy);
  }
  const scale = layer.scale ?? 1;
  const rot = ((layer.rotation ?? 0) * Math.PI) / 180;
  if (Math.abs(scale - 1) > 1e-4 || Math.abs(rot) > 1e-4) {
    const cx = layer.bbox.x + layer.bbox.width / 2;
    const cy = layer.bbox.y + layer.bbox.height / 2;
    ctx.translate(cx, cy);
    if (Math.abs(rot) > 1e-4) ctx.rotate(rot);
    if (Math.abs(scale - 1) > 1e-4) ctx.scale(scale, scale);
    ctx.translate(-cx, -cy);
  }

  ctx.lineCap = lineCap;
  ctx.lineJoin = 'round';
  const sw = layer.strokeWidth ?? baseStrokeWidth;

  if (layer.kind === 'path' && layer.d && typeof Path2D !== 'undefined') {
    const p2d = new Path2D(layer.d);
    if (layer.fill) {
      ctx.fillStyle = layer.fill;
      ctx.fill(p2d);
    }
    if (layer.stroke && sw > 0) {
      ctx.strokeStyle = layer.stroke;
      ctx.lineWidth = sw;
      ctx.stroke(p2d);
    }
    ctx.restore();
    return;
  }

  if (layer.kind === 'circle') {
    ctx.beginPath();
    ctx.arc(layer.cx ?? 0, layer.cy ?? 0, Math.max(1, layer.r ?? 10), 0, Math.PI * 2);
  } else if (layer.kind === 'rect') {
    drawRoundedRect(ctx, layer.x ?? 0, layer.y ?? 0, layer.width ?? 10, layer.height ?? 10, layer.rx ?? 0);
  } else if (layer.kind === 'polygon' && layer.points && layer.points.length >= 2) {
    ctx.beginPath();
    ctx.moveTo(layer.points[0]![0], layer.points[0]![1]);
    for (let i = 1; i < layer.points.length; i += 1) {
      ctx.lineTo(layer.points[i]![0], layer.points[i]![1]);
    }
    ctx.closePath();
  }

  if (layer.fill) {
    ctx.fillStyle = layer.fill;
    ctx.fill();
  }
  if (layer.stroke && sw > 0) {
    ctx.strokeStyle = layer.stroke;
    ctx.lineWidth = sw;
    ctx.stroke();
  }
  ctx.restore();
}

function toPcExpr(value: unknown): PcExpr {
  if (typeof value === 'boolean') return { kind: 'bool', value };
  if (typeof value === 'number' && Number.isFinite(value)) return { kind: 'number', value };
  if (typeof value === 'string') {
    const trimmed = value.trim();
    const varMatch = /^var\(\s*([a-zA-Z_][\w.-]*)\s*\)$/.exec(trimmed);
    if (varMatch) return { kind: 'var', value: { segments: varMatch[1]!.split('.') } };
    if (/^#[0-9a-fA-F]{3,8}$/.test(trimmed)) return { kind: 'hexColor', value: trimmed };
    return { kind: 'str', value };
  }
  return { kind: 'str', value: String(value ?? '') };
}

function upsertLayerOverrideMutation(
  scene: WebEngineScene,
  layer: SvgVectorLayer,
  patch: Record<string, unknown>,
  mutate: (ops: PcMutationOp[], label?: string) => void,
  label: string,
): void {
  const canvasNode = findCanvasNode(scene);
  if (!canvasNode) return;
  const existing = canvasNode.children.find(
    (ch) =>
      ch.tag === 'LayerOverride' &&
      strArg(ch.args, 'match', '').toLowerCase() === layer.name.toLowerCase(),
  );
  if (existing?.sourceId) {
    const ops: PcMutationOp[] = Object.entries(patch).map(([arg, value]) => ({
      op: 'setElementArg',
      elementId: existing.sourceId,
      arg,
      value: toPcExpr(value),
    }));
    mutate(ops, label);
    return;
  }
  const args: Array<[string, PcExpr]> = Object.entries({ match: layer.name, ...patch }).map(
    ([k, v]) => [k, toPcExpr(v)],
  );
  mutate(
    [
      {
        op: 'insertChildElement',
        parentId: canvasNode.sourceId,
        element: {
          id: `svg-override-${layer.id}-${Math.random().toString(36).slice(2, 8)}`,
          tag: 'LayerOverride',
          name: null,
          args,
          styles: [],
          overrides: [],
          children: [],
        },
      },
    ],
    label,
  );
}

const BADGE_BY_KIND: Record<SvgVectorLayer['kind'], string> = {
  path: 'Path',
  circle: 'Circle',
  rect: 'Rect',
  polygon: 'Poly',
};

export function createSvgStudioSpec(
  schema: WebEngineSpec<SvgStudioState>['schema'],
): WebEngineSpec<SvgStudioState> {
  return {
    schema,
    animate: false,
    clockModel: 'static',
    exportFormats: [
      { id: 'svg', label: 'SVG', filename: 'artwork.svg', language: 'xml', mimeType: 'image/svg+xml' },
      { id: 'react-svg', label: 'React TSX', filename: 'VectorMark.tsx', language: 'tsx', mimeType: 'text/typescript' },
      { id: 'embed', label: 'Embed', filename: 'embed.pc', language: 'paperclip', mimeType: 'text/plain' },
    ],
    init(scene) {
      const state: SvgStudioState = {
        doc: resolveSvgDocument('spark-mark'),
        srcKey: 'spark-mark',
        styleMode: 'default',
        strokeWidth: 2.25,
        lineCap: 'round',
        accent: '#818cf8',
        background: '#11121a',
        width: 256,
        height: 256,
        padding: 28,
        showGrid: true,
        overrides: [],
        hostNodeId: 'svg-stage',
        hostSourceId: 'svg-stage',
        droppedSvgRaw: null,
        dragBaseline: {},
      };
      syncFromScene(scene, state);
      return state;
    },
    onSceneUpdate(scene, state) {
      syncFromScene(scene, state);
    },
    render({ canvas, width, height, dpr, state }) {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const safeDpr = dpr && dpr > 0 ? dpr : 1;
      const cssW = width / safeDpr;
      const cssH = height / safeDpr;
      ctx.save();
      ctx.setTransform(safeDpr, 0, 0, safeDpr, 0, 0);
      ctx.fillStyle = state.background;
      ctx.fillRect(0, 0, cssW, cssH);

      const { ox, oy, scale, boardRect } = computeArtboardTransform(
        state.doc,
        { width: cssW, height: cssH },
        state.padding,
      );

      if (state.showGrid) {
        ctx.save();
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.05)';
        ctx.lineWidth = 1;
        const step = 32 * scale;
        if (step >= 8) {
          ctx.beginPath();
          for (let x = boardRect.x; x <= boardRect.x + boardRect.width + 0.5; x += step) {
            ctx.moveTo(Math.round(x) + 0.5, boardRect.y);
            ctx.lineTo(Math.round(x) + 0.5, boardRect.y + boardRect.height);
          }
          for (let y = boardRect.y; y <= boardRect.y + boardRect.height + 0.5; y += step) {
            ctx.moveTo(boardRect.x, Math.round(y) + 0.5);
            ctx.lineTo(boardRect.x + boardRect.width, Math.round(y) + 0.5);
          }
          ctx.stroke();
        }
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.12)';
        ctx.strokeRect(boardRect.x + 0.5, boardRect.y + 0.5, boardRect.width, boardRect.height);
        ctx.restore();
      }

      ctx.save();
      ctx.translate(ox, oy);
      ctx.scale(scale, scale);
      for (const rawLayer of state.doc.layers) {
        const styled = applyOverridesAndStyle(rawLayer, state.overrides, {
          styleMode: state.styleMode,
          accent: state.accent,
          baseStrokeWidth: state.strokeWidth,
        });
        drawVectorLayer(ctx, styled, state.lineCap, state.strokeWidth);
      }
      ctx.restore();
      ctx.restore();
    },
    getNodeBounds(_scene, state, viewport) {
      const { ox, oy, scale, boardRect } = computeArtboardTransform(
        state.doc,
        viewport,
        state.padding,
      );
      const rects: Record<string, Box> = {
        [state.hostSourceId]: boardRect,
      };
      for (const layer of state.doc.layers) {
        const styled = applyOverridesAndStyle(layer, state.overrides, {
          styleMode: state.styleMode,
          accent: state.accent,
          baseStrokeWidth: state.strokeWidth,
        });
        const eb = effectiveLayerBbox(styled);
        rects[makeLayerId(layer.id)] = {
          x: ox + eb.x * scale,
          y: oy + eb.y * scale,
          width: Math.max(12, eb.width * scale),
          height: Math.max(12, eb.height * scale),
        };
      }
      return rects;
    },
    getPrimaryInspectorArgs(_scene, state) {
      return {
        styleMode: state.styleMode,
        strokeWidth: state.strokeWidth,
        lineCap: state.lineCap,
        accent: state.accent,
        background: state.background,
      };
    },
    getLayers(_scene, state, viewport): LayerNode[] {
      const { ox, oy, scale } = computeArtboardTransform(state.doc, viewport, state.padding);
      return state.doc.layers.map((raw) => {
        const hasOverride = state.overrides.some(
          (o) => o.match.toLowerCase() === raw.name.toLowerCase(),
        );
        const styled = applyOverridesAndStyle(raw, state.overrides, {
          styleMode: state.styleMode,
          accent: state.accent,
          baseStrokeWidth: state.strokeWidth,
        });
        const eb = effectiveLayerBbox(styled);
        return {
          id: makeLayerId(raw.id),
          parentId: state.hostSourceId,
          name: raw.name,
          kind: 'element',
          badge: BADGE_BY_KIND[raw.kind],
          color: styled.fill || styled.stroke || state.accent,
          hidden: styled.visible === false,
          toggleable: true,
          virtual: true,
          modified: hasOverride,
          rotationDeg: styled.rotation ?? 0,
          transformCaps: {
            canMove: true,
            canScale: true,
            canRotate: true,
          },
          normRect: {
            x: (ox + eb.x * scale) / Math.max(1, viewport.width),
            y: (oy + eb.y * scale) / Math.max(1, viewport.height),
            width: (eb.width * scale) / Math.max(1, viewport.width),
            height: (eb.height * scale) / Math.max(1, viewport.height),
          },
          meta: {
            svgId: raw.id,
            svgTag: raw.kind,
            fill: styled.fill,
            stroke: styled.stroke,
            strokeWidth: styled.strokeWidth ?? state.strokeWidth,
            opacity: styled.opacity ?? 1,
            dx: styled.dx ?? 0,
            dy: styled.dy ?? 0,
            scale: styled.scale ?? 1,
          },
        };
      });
    },
    onToggleLayer(layerId, scene, state, mutate) {
      const rawId = parseLayerId(layerId);
      if (!rawId) return;
      const raw = state.doc.layers.find((l) => l.id === rawId);
      if (!raw) return;
      const styled = applyOverridesAndStyle(raw, state.overrides, {
        styleMode: state.styleMode,
        accent: state.accent,
        baseStrokeWidth: state.strokeWidth,
      });
      const nextVisible = styled.visible === false;
      state.overrides = [
        ...state.overrides.filter((o) => o.match.toLowerCase() !== raw.name.toLowerCase()),
        { match: raw.name, visible: nextVisible },
      ];
      upsertLayerOverrideMutation(
        scene,
        raw,
        { visible: nextVisible },
        mutate,
        `${nextVisible ? 'Show' : 'Hide'} ${raw.name}`,
      );
    },
    onInspectLayer(layerId, _scene, state): InspectorSection[] {
      const rawId = parseLayerId(layerId);
      if (!rawId) return [];
      const raw = state.doc.layers.find((l) => l.id === rawId);
      if (!raw) return [];
      const styled = applyOverridesAndStyle(raw, state.overrides, {
        styleMode: state.styleMode,
        accent: state.accent,
        baseStrokeWidth: state.strokeWidth,
      });
      return [
        {
          id: `svg-layer-appearance:${raw.id}`,
          title: `${raw.name} · Appearance`,
          scope: 'entity',
          tab: 'design',
          controls: [
            {
              id: 'svg.fill',
              label: 'Fill',
              kind: 'color',
              value: styled.fill || '#ffffff',
              supportsTokenRef: true,
            },
            {
              id: 'svg.stroke',
              label: 'Stroke',
              kind: 'color',
              value: styled.stroke || state.accent,
              supportsTokenRef: true,
            },
            {
              id: 'svg.strokeWidth',
              label: 'Width',
              kind: 'slider',
              value: styled.strokeWidth ?? state.strokeWidth,
              min: 0,
              max: 14,
              step: 0.25,
              unit: 'px',
            },
            {
              id: 'svg.opacity',
              label: 'Opacity',
              kind: 'slider',
              value: styled.opacity ?? 1,
              min: 0,
              max: 1,
              step: 0.05,
            },
          ],
        },
        {
          id: `svg-layer-transform:${raw.id}`,
          title: 'Transform',
          scope: 'entity',
          tab: 'design',
          controls: [
            {
              id: 'svg.dx',
              label: 'Offset X',
              prefix: 'X',
              kind: 'number',
              rowGroup: 'offset',
              value: Math.round((styled.dx ?? 0) * 10) / 10,
              min: -256,
              max: 256,
              step: 1,
            },
            {
              id: 'svg.dy',
              label: 'Offset Y',
              prefix: 'Y',
              kind: 'number',
              rowGroup: 'offset',
              value: Math.round((styled.dy ?? 0) * 10) / 10,
              min: -256,
              max: 256,
              step: 1,
            },
            {
              id: 'svg.scale',
              label: 'Scale',
              kind: 'slider',
              value: styled.scale ?? 1,
              min: 0.25,
              max: 2.5,
              step: 0.05,
              unit: '×',
            },
            {
              id: 'svg.rotation',
              label: 'Rotate',
              kind: 'angle',
              value: styled.rotation ?? 0,
              step: 1,
            },
          ],
        },
      ];
    },
    onLayerControl(layerId, controlId, value, scene, state, mutate) {
      const rawId = parseLayerId(layerId);
      if (!rawId || !controlId.startsWith('svg.')) return false;
      const raw = state.doc.layers.find((l) => l.id === rawId);
      if (!raw) return false;
      const prop = controlId.slice('svg.'.length);
      const existing = state.overrides.find(
        (o) => o.match.toLowerCase() === raw.name.toLowerCase(),
      );
      const merged: SvgLayerOverride = { ...(existing ?? { match: raw.name }), [prop]: value };
      state.overrides = [
        ...state.overrides.filter((o) => o.match.toLowerCase() !== raw.name.toLowerCase()),
        merged,
      ];
      upsertLayerOverrideMutation(
        scene,
        raw,
        { [prop]: value },
        mutate,
        `Update ${raw.name} ${prop}`,
      );
      return true;
    },
    onLayerTransform(layerId, gesture, scene, state, viewport, mutate) {
      const rawId = parseLayerId(layerId);
      if (!rawId) return null;
      const raw = state.doc.layers.find((l) => l.id === rawId);
      if (!raw) return null;
      const styled = applyOverridesAndStyle(raw, state.overrides, {
        styleMode: state.styleMode,
        accent: state.accent,
        baseStrokeWidth: state.strokeWidth,
      });
      const { scale: boardScale } = computeArtboardTransform(state.doc, viewport, state.padding);
      const zoom = Math.max(0.1, viewport.zoom ?? 1);
      const pxToViewBox = 1 / Math.max(0.05, boardScale * zoom);

      const upsertLocal = (patch: Partial<SvgLayerOverride>) => {
        const existing = state.overrides.find(
          (o) => o.match.toLowerCase() === raw.name.toLowerCase(),
        );
        const merged: SvgLayerOverride = { ...(existing ?? { match: raw.name }), ...patch };
        state.overrides = [
          ...state.overrides.filter((o) => o.match.toLowerCase() !== raw.name.toLowerCase()),
          merged,
        ];
      };

      const cancelActiveGesture = () => {
        delete state.dragBaseline[raw.id];
        state.overrides = extractOverrides(findCanvasNode(scene));
      };

      if (gesture.kind === 'move') {
        if (gesture.phase === 'cancel') {
          cancelActiveGesture();
          return null;
        }
        if (gesture.phase === 'start' || !state.dragBaseline[raw.id]) {
          state.dragBaseline[raw.id] = {
            dx: styled.dx ?? 0,
            dy: styled.dy ?? 0,
            scale: styled.scale ?? 1,
            rotation: styled.rotation ?? 0,
          };
        }
        const base = state.dragBaseline[raw.id]!;
        const nextDx = Math.round((base.dx + gesture.dxScreen * pxToViewBox) * 10) / 10;
        const nextDy = Math.round((base.dy + gesture.dyScreen * pxToViewBox) * 10) / 10;
        upsertLocal({ dx: nextDx, dy: nextDy });
        if (gesture.phase === 'end') {
          delete state.dragBaseline[raw.id];
          upsertLayerOverrideMutation(
            scene,
            raw,
            { dx: nextDx, dy: nextDy },
            mutate,
            `Move ${raw.name}`,
          );
        }
        return null;
      }

      if (gesture.kind === 'scale') {
        if (gesture.phase === 'cancel') {
          cancelActiveGesture();
          return null;
        }
        if (gesture.phase === 'start' || !state.dragBaseline[raw.id]) {
          state.dragBaseline[raw.id] = {
            dx: styled.dx ?? 0,
            dy: styled.dy ?? 0,
            scale: styled.scale ?? 1,
            rotation: styled.rotation ?? 0,
          };
        }
        const base = state.dragBaseline[raw.id]!;
        const ratio = Number.isFinite(gesture.scaleRatio) && gesture.scaleRatio > 0 ? gesture.scaleRatio : 1;
        const nextScale = Math.round(Math.max(0.25, Math.min(2.5, base.scale * ratio)) * 100) / 100;
        upsertLocal({ scale: nextScale });
        if (gesture.phase === 'end') {
          delete state.dragBaseline[raw.id];
          upsertLayerOverrideMutation(
            scene,
            raw,
            { scale: nextScale },
            mutate,
            `Scale ${raw.name}`,
          );
        }
        return null;
      }

      if (gesture.kind === 'rotate') {
        if (gesture.phase === 'cancel') {
          cancelActiveGesture();
          return null;
        }
        if (gesture.phase === 'start' || !state.dragBaseline[raw.id]) {
          state.dragBaseline[raw.id] = {
            dx: styled.dx ?? 0,
            dy: styled.dy ?? 0,
            scale: styled.scale ?? 1,
            rotation: styled.rotation ?? 0,
          };
        }
        const base = state.dragBaseline[raw.id]!;
        const nextRotation = wrapAngle180(
          base.rotation + (Number.isFinite(gesture.deltaDeg) ? gesture.deltaDeg : 0),
        );
        upsertLocal({ rotation: nextRotation });
        if (gesture.phase === 'end') {
          delete state.dragBaseline[raw.id];
          upsertLayerOverrideMutation(
            scene,
            raw,
            { rotation: nextRotation },
            mutate,
            `Rotate ${raw.name}`,
          );
        }
        return null;
      }

      if (gesture.kind === 'nudge') {
        const stepX = typeof gesture.dxPx === 'number' ? gesture.dxPx : gesture.dxNorm * viewport.width;
        const stepY = typeof gesture.dyPx === 'number' ? gesture.dyPx : gesture.dyNorm * viewport.height;
        const nextDx = Math.round(((styled.dx ?? 0) + stepX / Math.max(0.05, boardScale)) * 10) / 10;
        const nextDy = Math.round(((styled.dy ?? 0) + stepY / Math.max(0.05, boardScale)) * 10) / 10;
        upsertLocal({ dx: nextDx, dy: nextDy });
        upsertLayerOverrideMutation(
          scene,
          raw,
          { dx: nextDx, dy: nextDy },
          mutate,
          `Nudge ${raw.name}`,
        );
        return null;
      }
      return null;
    },
    getPlaytestState(_scene, state) {
      return {
        scenes: [],
        activeSceneIndex: 0,
        cues: SVG_STYLE_MODES.map((m) => ({
          id: m.id,
          label: m.label,
          active: state.styleMode === m.id,
        })),
        drivers: [],
        calm: false,
        supportsCutout: false,
        supportsExportBundle: false,
        variants: [],
        candidates: [],
        previewCandidateId: null,
      };
    },
    onFireCue(cueId, scene, state, mutate) {
      const matched = SVG_STYLE_MODES.find((m) => m.id === cueId);
      if (!matched) return;
      state.styleMode = matched.id;
      const canvasNode = findCanvasNode(scene);
      if (canvasNode?.sourceId) {
        mutate(
          [
            {
              op: 'setElementArg',
              elementId: canvasNode.sourceId,
              arg: 'styleMode',
              value: toPcExpr(matched.id),
            },
          ],
          `Switch style mode to ${matched.label}`,
        );
      }
    },
    dropActions(kind) {
      if (kind === 'svg') {
        return [
          {
            id: 'import-svg',
            label: 'Import SVG Vector',
            description: 'Parse shapes into editable vector sub-layers',
          },
        ];
      }
      return [];
    },
    onDropAction(actionId, source, scene, state, mutate) {
      if (actionId !== 'import-svg') return;
      const raw = source.text ?? source.dataUrl ?? '';
      const title = (source.filename ?? 'Imported SVG').replace(/\.svg$/i, '');
      const parsed = parseSvgMarkup(raw, title);
      if (!parsed) return;
      state.droppedSvgRaw = raw;
      state.srcKey = raw;
      state.doc = parsed;
      const canvasNode = findCanvasNode(scene);
      if (canvasNode?.sourceId && raw.length <= 24_000) {
        mutate(
          [
            {
              op: 'setElementArg',
              elementId: canvasNode.sourceId,
              arg: 'src',
              value: toPcExpr(raw),
            },
          ],
          `Import ${title}.svg`,
        );
      }
    },
    onExportArtifact(formatId, _scene, state) {
      const exportOpts = {
        width: state.width,
        height: state.height,
        styleMode: state.styleMode,
        accent: state.accent,
        baseStrokeWidth: state.strokeWidth,
        lineCap: state.lineCap,
      };
      if (formatId === 'svg') {
        return {
          filename: `${state.doc.id}.svg`,
          language: 'xml',
          mimeType: 'image/svg+xml',
          text: exportCleanSvg(state.doc, state.overrides, exportOpts),
        };
      }
      if (formatId === 'react-svg') {
        return {
          filename: `${state.doc.id}.tsx`,
          language: 'tsx',
          mimeType: 'text/typescript',
          text: exportReactSvgComponent(state.doc, state.overrides, exportOpts),
        };
      }
      if (formatId === 'embed') {
        return {
          filename: 'embed.pc',
          language: 'paperclip',
          mimeType: 'text/plain',
          text: `import "./examples/paperclip/engines/svg-studio/scene.pc" as vec\n\n// Mount inside any Paperclip component:\n<Mount component={vec.SvgStudioShowcase} />`,
        };
      }
      return null;
    },
  };
}
