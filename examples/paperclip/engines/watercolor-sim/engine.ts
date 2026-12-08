import { defineGpuEngine, type WebEngineScene } from '@dotwork/engine-kit';
import schema from './schema.json';

interface WashBlob {
  id: string;
  x: number;
  y: number;
  radius: number;
  color: string;
  opacity: number;
  seed: number;
}

interface WatercolorState {
  paperTint: string;
  wetness: number;
  grain: number;
  windDx: number;
  windDy: number;
  windStrength: number;
  blobs: WashBlob[];
  ticks: number;
  syncedSceneKey: string;
}

const DEFAULT_BLOBS: WashBlob[] = [
  { id: 'wash-1', x: 0.36, y: 0.48, radius: 0.22, color: '#2a9d8f', opacity: 0.42, seed: 11 },
  { id: 'wash-2', x: 0.62, y: 0.44, radius: 0.25, color: '#e76f51', opacity: 0.36, seed: 29 },
  { id: 'wash-3', x: 0.52, y: 0.62, radius: 0.2, color: '#457b9d', opacity: 0.38, seed: 47 },
];

function num(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function str(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v : fallback;
}

function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.replace('#', '').trim();
  if (clean.length === 6) {
    const n = parseInt(clean, 16);
    if (Number.isFinite(n)) {
      return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
  }
  return [42, 157, 143];
}

function syncStateFromScene(scene: WebEngineScene, state: WatercolorState): void {
  const paper = scene.firstTag('Paper');
  if (paper) {
    state.paperTint = str(paper.args.tint ?? scene.tokens.surface, state.paperTint);
    state.wetness = Math.max(0.1, Math.min(1, num(paper.args.wetness, state.wetness)));
    state.grain = Math.max(0, Math.min(1, num(paper.args.grain, state.grain)));
  } else if (typeof scene.tokens.surface === 'string') {
    state.paperTint = scene.tokens.surface;
  }

  if (typeof scene.drivers.wetness === 'number') {
    state.wetness = Math.max(0.1, Math.min(1, scene.drivers.wetness));
  }

  const wind = scene.firstTag('Wind');
  if (wind) {
    state.windDx = num(wind.args.dx, state.windDx);
    state.windDy = num(wind.args.dy, state.windDy);
    state.windStrength = num(wind.args.strength, state.windStrength);
  }

  const washes = scene.byTag('Wash');
  if (washes.length > 0) {
    const key = washes
      .map((w, i) => `${w.id ?? i}:${w.args.x}:${w.args.y}:${w.args.radius}:${w.args.color}:${w.args.opacity}`)
      .join('|');
    if (key !== state.syncedSceneKey) {
      state.syncedSceneKey = key;
      state.blobs = washes.map((w, idx) => ({
        id: w.name ?? w.id ?? `wash-${idx + 1}`,
        x: num(w.args.x, 0.35 + idx * 0.16),
        y: num(w.args.y, 0.48),
        radius: num(w.args.radius, 0.22),
        color: str(w.args.color ?? scene.tokens.accent, '#2a9d8f'),
        opacity: num(w.args.opacity, 0.4),
        seed: (idx + 1) * 17,
      }));
    }
  }
}

export const plugin = defineGpuEngine<WatercolorState>({
  schema,
  instanceLayout: [
    { name: 'pos', format: 'f32x2' },
    { name: 'radius', format: 'f32' },
    { name: 'color', format: 'unorm8x4' },
    { name: 'seed', format: 'u32' },
  ],
  maxInstances: 1024,
  fixedStepSecs: 1 / 60,
  seed: 42,
  passes: [
    {
      id: 'wash',
      wgsl: 'passes/wash.wgsl',
      blend: 'premultiplied-alpha',
      loadOp: 'load',
      onResize: 'clear',
      drawMode: 'instanced-quads',
    },
    {
      id: 'present',
      wgsl: 'passes/present.wgsl',
      blend: 'none',
      loadOp: 'clear',
      isFinalPresent: true,
    },
  ],
  init() {
    return {
      paperTint: '#f5f0e6',
      wetness: 0.72,
      grain: 0.35,
      windDx: 0.1,
      windDy: -0.04,
      windStrength: 0.35,
      blobs: DEFAULT_BLOBS.map((b) => ({ ...b })),
      ticks: 0,
      syncedSceneKey: '',
    };
  },
  update(state, doc, _dt, ctx) {
    syncStateFromScene(doc, state);
    state.ticks += 1;

    // Coalesced Apple Pencil / pointer samples spawn fresh wet pigment washes.
    for (const sample of ctx.pointerSamples) {
      if (sample.phase === 'began' || sample.phase === 'moved') {
        if (state.blobs.length < 256) {
          state.blobs.push({
            id: `stroke-${state.ticks}-${state.blobs.length}`,
            x: sample.x / Math.max(ctx.width, 1),
            y: sample.y / Math.max(ctx.height, 1),
            radius: 0.08 + sample.pressure * 0.14,
            color: '#6c5ce7',
            opacity: 0.35,
            seed: (state.ticks * 31 + state.blobs.length) >>> 0,
          });
        }
      }
    }

    const driftScale = 0.002 * state.wetness * Math.max(0.1, state.windStrength);
    const minDim = Math.min(ctx.width, ctx.height);
    const view = ctx.instances.view;
    const stride = ctx.instances.strideBytes;
    const count = Math.min(state.blobs.length, ctx.instances.capacity);

    for (let i = 0; i < count; i += 1) {
      const b = state.blobs[i]!;
      b.x = (b.x + state.windDx * driftScale + 1) % 1;
      b.y = (b.y + state.windDy * driftScale + 1) % 1;
      const [r, g, bl] = parseHexRgb(b.color);
      const base = i * stride;
      const jitter = 0.96 + ctx.rng() * 0.08;
      view.setFloat32(base + 0, b.x * ctx.width, true);
      view.setFloat32(base + 4, b.y * ctx.height, true);
      view.setFloat32(base + 8, Math.max(12, b.radius * minDim * jitter), true);
      view.setUint8(base + 12, r);
      view.setUint8(base + 13, g);
      view.setUint8(base + 14, bl);
      view.setUint8(base + 15, Math.max(0, Math.min(255, Math.round(b.opacity * 255))));
      view.setUint32(base + 16, (b.seed + state.ticks) >>> 0, true);
    }

    const [pr, pg, pb] = parseHexRgb(state.paperTint);
    ctx.setUniforms([pr / 255, pg / 255, pb / 255, state.grain, state.wetness, 0, 0, 0]);
    return count;
  },
  fallbackPaint2d(ctx2d, state, _doc, frame) {
    const [pr, pg, pb] = parseHexRgb(state.paperTint);
    ctx2d.fillStyle = `rgb(${pr}, ${pg}, ${pb})`;
    ctx2d.fillRect(0, 0, frame.width, frame.height);
    const minDim = Math.min(frame.width, frame.height);
    for (const b of state.blobs) {
      const cx = b.x * frame.width;
      const cy = b.y * frame.height;
      const r = Math.max(12, b.radius * minDim);
      const [r0, g0, b0] = parseHexRgb(b.color);
      const grad = ctx2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
      grad.addColorStop(0, `rgb(${r0}, ${g0}, ${b0})`);
      grad.addColorStop(1, `rgba(${r0}, ${g0}, ${b0}, 0)`);
      ctx2d.globalAlpha = b.opacity;
      ctx2d.fillStyle = grad;
      ctx2d.beginPath();
      ctx2d.arc(cx, cy, r, 0, Math.PI * 2);
      ctx2d.fill();
    }
    ctx2d.globalAlpha = 1;
  },
  getGizmos(nodeId, doc) {
    const washes = doc.byTag('Wash');
    const chosen = washes.find((w) => w.name === nodeId || w.id === nodeId) ?? washes[0];
    if (!chosen) return [];
    return [
      {
        kind: 'radius-ring',
        id: `${chosen.name ?? chosen.id}:radius`,
        x: num(chosen.args.x, 0.5),
        y: num(chosen.args.y, 0.5),
        radius: num(chosen.args.radius, 0.22),
        label: 'Bloom Radius',
      },
    ];
  },
  snapshot(state) {
    return {
      paperTint: state.paperTint,
      wetness: state.wetness,
      grain: state.grain,
      windDx: state.windDx,
      windDy: state.windDy,
      windStrength: state.windStrength,
      blobs: state.blobs.map((b) => ({ ...b })),
      ticks: state.ticks,
    };
  },
  restore(state, saved) {
    if (!saved || typeof saved !== 'object') return;
    const prev = saved as Partial<WatercolorState>;
    if (typeof prev.paperTint === 'string') state.paperTint = prev.paperTint;
    if (typeof prev.wetness === 'number') state.wetness = prev.wetness;
    if (typeof prev.grain === 'number') state.grain = prev.grain;
    if (typeof prev.windDx === 'number') state.windDx = prev.windDx;
    if (typeof prev.windDy === 'number') state.windDy = prev.windDy;
    if (typeof prev.windStrength === 'number') state.windStrength = prev.windStrength;
    if (Array.isArray(prev.blobs)) state.blobs = prev.blobs.map((b) => ({ ...b }));
    if (typeof prev.ticks === 'number') state.ticks = prev.ticks;
  },
});

export default plugin;
