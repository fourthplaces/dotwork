import {
  defineWebEngine,
  type Box,
  type WebEngineNode,
  type WebEngineScene,
  type WebEngineViewport,
} from '@dotwork/engine-kit';
import {
  arcShare,
  CIRCLE_DEFAULTS,
  hashString,
  markerShape,
  ribbonRevealFraction,
  UNDERLINE_DEFAULTS,
  type LineBox,
  type MarkerRibbon,
  type MarkerTuning,
  type MarkerVariant,
  type Point,
} from './kernel.ts';
import schema from './schema.json';

interface MarkerEngineState {
  elapsed: number;
  seekTime: number | null;
  maskCanvas: HTMLCanvasElement | null;
  lastBounds: Record<string, Box>;
}

const FONT_STACK = 'Georgia, "Iowan Old Style", "Instrument Serif", ui-serif, serif';

function strArg(node: WebEngineNode | undefined, key: string, fallback: string): string {
  const v = node?.args[key];
  return typeof v === 'string' && v.trim().length > 0 ? v : fallback;
}

function numArg(node: WebEngineNode | undefined, key: string, fallback: number): number {
  const v = node?.args[key];
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  if (typeof v === 'string') {
    const n = parseFloat(v);
    if (Number.isFinite(n)) return n;
  }
  return fallback;
}

function boolArg(node: WebEngineNode | undefined, key: string, fallback: boolean): boolean {
  const v = node?.args[key];
  return typeof v === 'boolean' ? v : fallback;
}

function variantArg(node: WebEngineNode | undefined): MarkerVariant {
  const v = strArg(node, 'variant', 'underline');
  if (v === 'highlight' || v === 'underline' || v === 'circle') return v;
  return 'underline';
}

function resolveColorToken(raw: string, tokens: Record<string, unknown>, fallback: string): string {
  const s = raw.trim();
  if (!s) return fallback;
  const direct = tokens[s];
  if (typeof direct === 'string' && direct.trim()) return direct;
  const varMatch = /^var\(\s*([a-zA-Z0-9_.-]+)\s*\)$/.exec(s);
  if (varMatch) {
    const k = varMatch[1]!;
    const hit = tokens[k] ?? tokens[k.split('.').pop() ?? ''];
    if (typeof hit === 'string' && hit.trim()) return hit;
  }
  return s;
}

function traceSmoothPoints(ctx: CanvasRenderingContext2D, pts: readonly Point[], fraction: number): void {
  if (pts.length < 2 || fraction <= 0) return;
  const shares = arcShare(pts);
  ctx.beginPath();
  ctx.moveTo(pts[0]![0], pts[0]![1]);
  for (let i = 1; i < pts.length; i++) {
    const prevS = shares[i - 1] ?? 0;
    const curS = shares[i] ?? 1;
    const a = pts[i - 1]!;
    const b = pts[i]!;
    if (curS <= fraction) {
      ctx.lineTo(b[0], b[1]);
    } else {
      const span = Math.max(1e-6, curS - prevS);
      const local = Math.max(0, Math.min(1, (fraction - prevS) / span));
      ctx.lineTo(a[0] + (b[0] - a[0]) * local, a[1] + (b[1] - a[1]) * local);
      break;
    }
  }
}

function drawPolygon(ctx: CanvasRenderingContext2D, pts: readonly Point[]): void {
  if (pts.length < 3) return;
  ctx.beginPath();
  ctx.moveTo(pts[0]![0], pts[0]![1]);
  for (let i = 1; i < pts.length; i++) {
    ctx.lineTo(pts[i]![0], pts[i]![1]);
  }
  ctx.closePath();
}

function ensureMaskCanvas(state: MarkerEngineState, w: number, h: number): HTMLCanvasElement | null {
  if (typeof document === 'undefined') return null;
  if (!state.maskCanvas) {
    state.maskCanvas = document.createElement('canvas');
  }
  const cw = Math.max(1, Math.ceil(w));
  const ch = Math.max(1, Math.ceil(h));
  if (state.maskCanvas.width !== cw || state.maskCanvas.height !== ch) {
    state.maskCanvas.width = cw;
    state.maskCanvas.height = ch;
  }
  return state.maskCanvas;
}

/** Paint one non-overlapping MarkerRibbon revealed strictly along its own centerline brush mask. */
function drawMaskedRibbon(
  ctx: CanvasRenderingContext2D,
  state: MarkerEngineState,
  dpr: number,
  canvasW: number,
  canvasH: number,
  ribbon: MarkerRibbon,
  reveal: number,
  fillColor: string,
): void {
  if (reveal <= 0.001) return;
  if (reveal >= 0.999) {
    ctx.save();
    ctx.fillStyle = fillColor;
    drawPolygon(ctx, ribbon.fillPoints);
    ctx.fill();
    ctx.restore();
    return;
  }
  const maskCanvas = ensureMaskCanvas(state, canvasW * dpr, canvasH * dpr);
  const mctx = maskCanvas?.getContext('2d');
  if (!maskCanvas || !mctx) {
    // Headless fallback without offscreen canvas: stroke partial centerline
    ctx.save();
    ctx.strokeStyle = fillColor;
    ctx.lineWidth = Math.max(1.5, ribbon.brush - 3);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    traceSmoothPoints(ctx, ribbon.centerPoints, reveal);
    ctx.stroke();
    ctx.restore();
    return;
  }

  mctx.save();
  mctx.setTransform(1, 0, 0, 1, 0, 0);
  mctx.clearRect(0, 0, maskCanvas.width, maskCanvas.height);
  mctx.scale(dpr, dpr);

  // 1. Paint the ribbon's filled pressure polygon
  mctx.globalCompositeOperation = 'source-over';
  mctx.fillStyle = fillColor;
  drawPolygon(mctx, ribbon.fillPoints);
  mctx.fill();

  // 2. Mask with its own centerline brush revealed to `reveal` so overlapping return passes
  //    or circle tails NEVER bleed through early!
  mctx.globalCompositeOperation = 'destination-in';
  mctx.strokeStyle = '#000000';
  mctx.lineWidth = ribbon.brush;
  mctx.lineCap = 'round';
  mctx.lineJoin = 'round';
  traceSmoothPoints(mctx, ribbon.centerPoints, reveal);
  mctx.stroke();
  mctx.restore();

  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(maskCanvas, 0, 0);
  ctx.restore();
}

function measureSingleLine(
  ctx: CanvasRenderingContext2D,
  text: string,
  centerX: number,
  baselineY: number,
  em: number,
): LineBox {
  const m = ctx.measureText(text);
  const w = Math.max(em * 0.8, m.width);
  const left = centerX - w / 2;
  const right = centerX + w / 2;
  const ascent = m.fontBoundingBoxAscent || em * 0.82;
  const descent = m.fontBoundingBoxDescent || em * 0.22;
  const inkAscent = m.actualBoundingBoxAscent || em * 0.72;
  const inkDescent = m.actualBoundingBoxDescent || em * 0.14;
  return {
    left,
    right,
    top: baselineY - ascent,
    bottom: baselineY + descent,
    inkLeft: left - (m.actualBoundingBoxLeft || 0),
    inkRight: Math.min(right, left + (m.actualBoundingBoxRight || w)),
    inkTop: baselineY - inkAscent,
    inkBottom: baselineY + inkDescent,
  };
}

function computeMarkLayout(
  marks: readonly WebEngineNode[],
  width: number,
  height: number,
): Array<{ node: WebEngineNode; x: number; y: number }> {
  const count = Math.max(1, marks.length);
  return marks.map((node, i) => {
    const defaultX = width / 2;
    const defaultY = (height / (count + 1)) * (i + 1) + 12;
    const x = typeof node.args.x === 'number' ? node.args.x : defaultX;
    const y = typeof node.args.y === 'number' ? node.args.y : defaultY;
    return { node, x, y };
  });
}

export const plugin = defineWebEngine<MarkerEngineState>({
  schema,
  clockModel: 'simulation',
  animate: true,
  init() {
    return { elapsed: 0, seekTime: null, maskCanvas: null, lastBounds: {} };
  },
  onModeChange(mode, _scene, state) {
    if (mode === 'preview') {
      state.elapsed = 0;
      state.seekTime = null;
    }
  },
  onSeek(timeSeconds, _scene, state) {
    state.seekTime = Math.max(0, timeSeconds);
    state.elapsed = state.seekTime;
  },
  render({ ctx2d, width, height, dpr, dt, mode, isScrubbed, scene, state }) {
    if (!ctx2d) return;
    const stage = scene.firstTag('Stage');
    const bg = resolveColorToken(strArg(stage, 'background', '#fbfaf8'), scene.tokens, '#fbfaf8');
    const ink = resolveColorToken(strArg(stage, 'ink', '#1c1917'), scene.tokens, '#1c1917');
    const em = Math.max(14, Math.min(96, numArg(stage, 'fontSize', 36)));
    const autoAnimate = boolArg(stage, 'animate', true);
    const showGuides = boolArg(stage, 'showGuides', false);

    if (mode === 'preview' && autoAnimate && !isScrubbed) {
      state.elapsed += Math.min(dt, 0.05);
    }

    ctx2d.save();
    ctx2d.fillStyle = bg;
    ctx2d.fillRect(0, 0, width, height);

    const marks = scene.byTag('Mark');
    const laidOut = computeMarkLayout(marks, width, height);
    const nextBounds: Record<string, Box> = {};

    ctx2d.font = `500 ${em}px ${FONT_STACK}`;
    ctx2d.textAlign = 'left';
    ctx2d.textBaseline = 'alphabetic';

    laidOut.forEach(({ node, x, y }, idx) => {
      const text = strArg(node, 'text', 'every time');
      const variant = variantArg(node);
      const seedStr = strArg(node, 'seed', `prism-${idx + 1}`);
      const authoredProgress = Math.max(0, Math.min(1, numArg(node, 'progress', 1.0)));
      const tintRaw = typeof node.args.tint === 'string' ? node.args.tint.trim() : '';
      const defaultColor = variant === 'highlight' ? '#feea74' : '#b65a18';
      const baseColor = resolveColorToken(
        tintRaw || strArg(node, 'color', defaultColor),
        scene.tokens,
        defaultColor,
      );

      const tuning: MarkerTuning = {
        width:
          typeof node.args.width === 'number'
            ? node.args.width
            : variant === 'circle'
              ? CIRCLE_DEFAULTS.width
              : UNDERLINE_DEFAULTS.width,
        taperStart:
          typeof node.args.taperStart === 'number'
            ? node.args.taperStart
            : variant === 'circle'
              ? CIRCLE_DEFAULTS.taperStart
              : UNDERLINE_DEFAULTS.taperStart,
        taperEnd:
          typeof node.args.taperEnd === 'number'
            ? node.args.taperEnd
            : variant === 'circle'
              ? CIRCLE_DEFAULTS.taperEnd
              : UNDERLINE_DEFAULTS.taperEnd,
        overshoot: typeof node.args.overshoot === 'number' ? node.args.overshoot : undefined,
        bendMiddle: typeof node.args.bendMiddle === 'number' ? node.args.bendMiddle : undefined,
        returnLength: typeof node.args.returnLength === 'number' ? node.args.returnLength : undefined,
        returnDrift: typeof node.args.returnDrift === 'number' ? node.args.returnDrift : undefined,
      };

      const line = measureSingleLine(ctx2d, text, x, y, em);
      const seedNum = hashString(`${variant}:${text}:${seedStr}`);
      const shape = markerShape(variant, [line], em, seedNum, tuning);

      // Compute active progress: in Preview/Scrub, animate smoothly across a 2.2s cycle; in Design, honor `progress` knob directly.
      const piece = shape.pieces[0];
      let effectiveProgress = authoredProgress;
      if (isScrubbed && state.seekTime !== null && piece) {
        const pieceStart = idx * 0.28;
        const pieceDur = Math.max(0.25, piece.duration / 1000);
        effectiveProgress = Math.max(0, Math.min(1, (state.seekTime - pieceStart) / pieceDur));
      } else if (mode === 'preview' && autoAnimate && piece) {
        const cycle = 2.6;
        const tLocal = state.elapsed % cycle;
        const pieceStart = 0.15 + idx * 0.3;
        const pieceDur = Math.max(0.25, piece.duration / 1000);
        effectiveProgress = Math.max(0, Math.min(1, (tLocal - pieceStart) / pieceDur));
      }

      // 1. Paint highlight behind glyphs
      if (variant === 'highlight' && piece?.polygon) {
        ctx2d.save();
        const box = piece.box;
        ctx2d.beginPath();
        ctx2d.rect(box.x, box.y - 4, box.width * effectiveProgress, box.height + 8);
        ctx2d.clip();
        ctx2d.fillStyle = baseColor;
        if (tintRaw) ctx2d.globalAlpha = 0.34;
        drawPolygon(ctx2d, piece.polygon);
        ctx2d.fill();
        ctx2d.restore();
      }

      // 2. Paint glyphs
      ctx2d.fillStyle = ink;
      ctx2d.fillText(text, line.left, y);

      // 3. Paint non-overlapping pen ribbons (underline / circle)
      if (piece?.ribbons) {
        for (const ribbon of piece.ribbons) {
          const rev = ribbonRevealFraction(ribbon, effectiveProgress, piece.pace);
          drawMaskedRibbon(ctx2d, state, dpr, width, height, ribbon, rev, baseColor);
        }
      }

      // 4. Optional tuning guides (glyph ink box + ribbon seams)
      if (showGuides) {
        ctx2d.save();
        ctx2d.strokeStyle = 'rgba(24, 135, 246, 0.45)';
        ctx2d.lineWidth = 1;
        ctx2d.setLineDash([3, 3]);
        ctx2d.strokeRect(
          line.inkLeft,
          line.inkTop,
          line.inkRight - line.inkLeft,
          line.inkBottom - line.inkTop,
        );
        ctx2d.restore();
      }

      const b = piece?.box ?? {
        x: line.left - 10,
        y: line.top - 10,
        width: line.right - line.left + 20,
        height: line.bottom - line.top + 20,
      };
      const nodeKey = node.sourceId ?? node.id;
      nextBounds[nodeKey] = {
        x: Math.min(line.left, b.x) - 8,
        y: Math.min(line.top, b.y) - 8,
        width: Math.max(line.right, b.x + b.width) - Math.min(line.left, b.x) + 16,
        height: Math.max(line.bottom, b.y + b.height) - Math.min(line.top, b.y) + 16,
      };
    });

    state.lastBounds = nextBounds;
    ctx2d.restore();
  },
  getNodeBounds(_scene: WebEngineScene, state: MarkerEngineState, _viewport: WebEngineViewport) {
    return state.lastBounds;
  },
  describeNodeTransform(node) {
    if (node.tag === 'Mark') {
      return { canMove: true };
    }
    return {};
  },
  planNodeTransform(gesture, node, _scene, state) {
    if (node.tag !== 'Mark' || !node.sourceId || gesture.kind !== 'move') return null;
    const bounds = state.lastBounds[node.sourceId ?? node.id];
    const baseX =
      typeof node.args.x === 'number'
        ? node.args.x
        : bounds
          ? bounds.x + bounds.width / 2
          : 360;
    const baseY =
      typeof node.args.y === 'number'
        ? node.args.y
        : bounds
          ? bounds.y + bounds.height / 2
          : 160;
    const nextX = Math.round(baseX + gesture.dx);
    const nextY = Math.round(baseY + gesture.dy);
    return {
      kind: 'pcMutate',
      label: `Move ${node.name ?? 'Mark'}`,
      coalesceKey: gesture.coalesceKey,
      ops: [
        { op: 'setElementArg', elementId: node.sourceId, arg: 'x', value: { kind: 'number', value: nextX } },
        { op: 'setElementArg', elementId: node.sourceId, arg: 'y', value: { kind: 'number', value: nextY } },
      ],
    };
  },
  snapshot(state) {
    return { elapsed: state.elapsed, seekTime: state.seekTime };
  },
  restore(saved, state) {
    if (saved && typeof saved === 'object') {
      const s = saved as { elapsed?: unknown; seekTime?: unknown };
      if (typeof s.elapsed === 'number') state.elapsed = s.elapsed;
      if (typeof s.seekTime === 'number' || s.seekTime === null) state.seekTime = s.seekTime;
    }
  },
});

export default plugin;
