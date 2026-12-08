import { defineWebEngine, type WebEngineScene } from '@dotwork/engine-kit';
import schema from './schema.json';

interface WashBlob {
  id: string;
  x: number;
  y: number;
  radius: number;
  color: string;
  opacity: number;
}

interface WatercolorState {
  paperTint: string;
  wetness: number;
  windDx: number;
  windDy: number;
  windStrength: number;
  blobs: WashBlob[];
  ticks: number;
}

const DEFAULT_BLOBS: WashBlob[] = [
  { id: 'wash-1', x: 0.36, y: 0.48, radius: 0.22, color: '#2a9d8f', opacity: 0.42 },
  { id: 'wash-2', x: 0.62, y: 0.44, radius: 0.25, color: '#e76f51', opacity: 0.36 },
  { id: 'wash-3', x: 0.52, y: 0.62, radius: 0.2, color: '#457b9d', opacity: 0.38 },
];

function num(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function str(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v : fallback;
}

function syncStateFromScene(scene: WebEngineScene, state: WatercolorState): void {
  const paper = scene.firstTag('Paper');
  if (paper) {
    state.paperTint = str(paper.args.tint ?? scene.tokens.surface, state.paperTint);
    state.wetness = Math.max(0.1, Math.min(1, num(paper.args.wetness, state.wetness)));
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
    state.blobs = washes.map((w, idx) => ({
      id: w.name ?? w.id ?? `wash-${idx + 1}`,
      x: num(w.args.x, 0.35 + idx * 0.16),
      y: num(w.args.y, 0.48),
      radius: num(w.args.radius, 0.22),
      color: str(w.args.color ?? scene.tokens.accent, '#2a9d8f'),
      opacity: num(w.args.opacity, 0.4),
    }));
  }
}

export const plugin = defineWebEngine<WatercolorState>({
  schema,
  tools: [
    { id: 'select', label: 'Select', shortcut: 'V', cursor: 'default' },
    { id: 'drop-pigment', label: 'Drop Pigment', shortcut: 'B', cursor: 'crosshair' },
    { id: 'wind-arrow', label: 'Wind Vector', shortcut: 'W', cursor: 'alias' },
  ],
  dropActions(kind) {
    if (kind !== 'image' && kind !== 'pdf') return [];
    return [
      {
        id: 'absorb-palette',
        label: 'Absorb Watercolor Palette',
        description: 'Turn extracted source pigments into wet blooming watercolor washes',
        defaultAction: true,
        pipelineStages: ['Sample Pigments', 'Wet Paper Bloom'],
      },
      {
        id: 'stamp-wash',
        label: 'Stamp as Under-Drawing',
        description: 'Trace silhouette onto paper grain before pigment diffusion',
      },
    ];
  },
  init(scene) {
    const state: WatercolorState = {
      paperTint: '#f5f0e6',
      wetness: 0.72,
      windDx: 0.1,
      windDy: -0.04,
      windStrength: 0.35,
      blobs: DEFAULT_BLOBS.map((b) => ({ ...b })),
      ticks: 0,
    };
    syncStateFromScene(scene, state);
    return state;
  },
  onSceneUpdate(scene, state) {
    syncStateFromScene(scene, state);
  },
  render({ ctx2d, width, height, state }) {
    if (!ctx2d) return;
    state.ticks += 1;
    ctx2d.fillStyle = state.paperTint;
    ctx2d.fillRect(0, 0, width, height);

    const driftScale = 0.002 * state.wetness * Math.max(0.1, state.windStrength);
    const minDim = Math.min(width, height);
    for (const b of state.blobs) {
      b.x = (b.x + state.windDx * driftScale + 1) % 1;
      b.y = (b.y + state.windDy * driftScale + 1) % 1;
      const cx = b.x * width;
      const cy = b.y * height;
      const r = Math.max(12, b.radius * minDim);
      const grad = ctx2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
      grad.addColorStop(0, b.color);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx2d.globalAlpha = b.opacity;
      ctx2d.fillStyle = grad;
      ctx2d.beginPath();
      ctx2d.arc(cx, cy, r, 0, Math.PI * 2);
      ctx2d.fill();
    }
    ctx2d.globalAlpha = 1;
  },
  getGizmos(nodeId, _scene, state) {
    const blob = state.blobs.find((b) => b.id === nodeId) ?? state.blobs[0];
    if (!blob) return [];
    return [
      { kind: 'radius-ring', id: `${blob.id}:radius`, x: blob.x, y: blob.y, radius: blob.radius, label: 'Bloom Radius' },
      { kind: 'vector-arrow', id: 'wind', x: 0.5, y: 0.5, dx: state.windDx, dy: state.windDy, label: 'Wind' },
    ];
  },
  onPointer(ev, _scene, state) {
    if (ev.toolId === 'drop-pigment' && ev.phase === 'down') {
      state.blobs.push({
        id: `wash-${state.blobs.length + 1}`,
        x: ev.x,
        y: ev.y,
        radius: 0.16,
        color: '#6c5ce7',
        opacity: 0.4,
      });
    } else if (ev.toolId === 'wind-arrow' && ev.phase !== 'up') {
      state.windDx = (ev.x - 0.5) * 0.5;
      state.windDy = (ev.y - 0.5) * 0.5;
    }
  },
  onDropAction(actionId, source, _scene, state) {
    if (actionId === 'absorb-palette' && source.palette?.length) {
      state.blobs = source.palette.slice(0, 5).map((hex, idx) => ({
        id: `wash-src-${idx}`,
        x: 0.2 + idx * 0.15,
        y: 0.45 + ((idx % 2) * 0.12 - 0.06),
        radius: 0.22,
        color: hex,
        opacity: 0.4,
      }));
    }
  },
  snapshot(state) {
    return {
      paperTint: state.paperTint,
      wetness: state.wetness,
      windDx: state.windDx,
      windDy: state.windDy,
      windStrength: state.windStrength,
      blobs: state.blobs.map((b) => ({ ...b })),
      ticks: state.ticks,
    };
  },
  restore(saved, state) {
    if (!saved || typeof saved !== 'object') return;
    const prev = saved as Partial<WatercolorState>;
    if (typeof prev.paperTint === 'string') state.paperTint = prev.paperTint;
    if (typeof prev.wetness === 'number') state.wetness = prev.wetness;
    if (typeof prev.windDx === 'number') state.windDx = prev.windDx;
    if (typeof prev.windDy === 'number') state.windDy = prev.windDy;
    if (typeof prev.windStrength === 'number') state.windStrength = prev.windStrength;
    if (Array.isArray(prev.blobs)) state.blobs = prev.blobs.map((b) => ({ ...b }));
    if (typeof prev.ticks === 'number') state.ticks = prev.ticks;
  },
});

export default plugin;
