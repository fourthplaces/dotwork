// Shared pure helpers for @dotwork/render-host (strict TypeScript).

import type { EvaluatedPass, ParamValue, RenderPlan } from './types.js';

const SHADER_LIB_URLS: Record<string, string> = {
  'blend.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/blend.glsl', import.meta.url).href,
  'color.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/color.glsl', import.meta.url).href,
  'dither.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/dither.glsl', import.meta.url).href,
  'halftone.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/halftone.glsl', import.meta.url).href,
  'hash.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/hash.glsl', import.meta.url).href,
  'noise.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/noise.glsl', import.meta.url).href,
  'paper.glsl': new URL(/* @vite-ignore */ '../../assets/shader-lib/paper.glsl', import.meta.url).href,
};

const SHADER_LIB_CACHE = new Map<string, string>();

export async function loadShaderLibs(names: readonly string[]): Promise<Record<string, string>> {
  const out: Record<string, string> = {};
  for (const name of names) {
    let cached = SHADER_LIB_CACHE.get(name);
    if (cached === undefined) {
      const inEmbed =
        typeof location !== 'undefined' && location.pathname.startsWith('/render-embed');
      const url = inEmbed ? `/shader-lib/${name}` : (SHADER_LIB_URLS[name] ?? `/shader-lib/${name}`);
      const res = await fetch(url);
      if (!res.ok) throw new Error(`Failed to load shader lib '${name}' (${res.status})`);
      cached = await res.text();
      SHADER_LIB_CACHE.set(name, cached);
    }
    out[name] = cached;
  }
  return out;
}

export function flatParamsFromPass(pass: EvaluatedPass | undefined): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  if (!pass?.values) return out;
  for (const [key, tagged] of Object.entries(pass.values)) {
    out[key] = tagged.value;
  }
  return out;
}

export function hexToRgb01(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '');
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16) / 255;
    const g = parseInt(clean[1] + clean[1], 16) / 255;
    const b = parseInt(clean[2] + clean[2], 16) / 255;
    return [r, g, b];
  }
  if (clean.length >= 6) {
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    return [r, g, b];
  }
  return [0, 0, 0];
}

function rgb01ToHex(r: number, g: number, b: number): string {
  const ch = (v: number) =>
    Math.max(0, Math.min(255, Math.round(v * 255)))
      .toString(16)
      .padStart(2, '0');
  return `#${ch(r)}${ch(g)}${ch(b)}`;
}

function lerpHexColor(aHex: string, bHex: string, t: number): string {
  const tc = Math.max(0, Math.min(1, t));
  const [ar, ag, ab] = hexToRgb01(aHex);
  const [br, bg, bb] = hexToRgb01(bHex);
  return rgb01ToHex(ar + (br - ar) * tc, ag + (bg - ag) * tc, ab + (bb - ab) * tc);
}

/**
 * Resolve the live EvaluatedPass for a RenderPlan, smoothly interpolating `from_passes[0] -> to_passes[0]`
 * along Rust's exact `plan.transition.progress` (preserving natural spring overshoot on numeric scalars
 * while clamping colors cleanly in [0, 1] and snapping discrete seeds/choices at midpoint).
 */
export function resolveBlendedPass(plan: RenderPlan | null | undefined): EvaluatedPass | null {
  if (!plan) return null;
  const tr = plan.transition;
  const fromPass = tr?.from_passes?.[0];
  const toPass = tr?.to_passes?.[0];
  if (!tr || !fromPass || !toPass || typeof tr.progress !== 'number' || !Number.isFinite(tr.progress)) {
    return plan.passes[0] ?? null;
  }

  const p = tr.progress;
  const pClamped = Math.max(0, Math.min(1, p));
  if (p === 0) return fromPass;

  // 1. Interpolate packed UBO floats (used directly by all WGSL shaders: Currents, Tide, Screen, Omono, Specks)
  const fromFloats = fromPass.packed?.floats ?? [];
  const toFloats = toPass.packed?.floats ?? [];
  const layout = toPass.packed?.layout ?? fromPass.packed?.layout ?? [];
  const blendedFloats = toFloats.slice();

  if (fromFloats.length === toFloats.length && layout.length > 0) {
    for (const field of layout) {
      const { param, offset, width } = field;
      if (offset < 0 || offset + width > blendedFloats.length) continue;
      if (param === 'seed') {
        for (let k = 0; k < width; k++) {
          blendedFloats[offset + k] = p >= 0.5 ? toFloats[offset + k] : fromFloats[offset + k];
        }
      } else if (width === 4) {
        // RGBA color vector: clamp progress to [0, 1] so bouncy spring overshoot never clips colors
        for (let k = 0; k < 4; k++) {
          const a = fromFloats[offset + k];
          const b = toFloats[offset + k];
          blendedFloats[offset + k] = Math.max(0, Math.min(1, a + (b - a) * pClamped));
        }
      } else {
        // Scalar/vector numeric dials: preserve true spring physics overshoot (`p` may exceed 1.0!)
        for (let k = 0; k < width; k++) {
          const a = fromFloats[offset + k];
          const b = toFloats[offset + k];
          let v = a + (b - a) * p;
          if (a > 0 && b > 0 && v <= 0) v = 1e-4;
          blendedFloats[offset + k] = v;
        }
      }
    }
  }

  // 2. Interpolate typed `values` map (used by Canvas2D engines: Riso, Pop, Poster & live Inspector readouts)
  const blendedValues: Record<string, ParamValue> = { ...toPass.values };
  for (const [key, toVal] of Object.entries(toPass.values ?? {})) {
    const fromVal = fromPass.values?.[key];
    if (!fromVal || fromVal.kind !== toVal.kind) {
      blendedValues[key] = p >= 0.5 ? toVal : (fromVal ?? toVal);
      continue;
    }
    switch (toVal.kind) {
      case 'float': {
        const a = (fromVal as { kind: 'float'; value: number }).value;
        const b = toVal.value;
        let v = a + (b - a) * p;
        if (a > 0 && b > 0 && v <= 0) v = 1e-4;
        blendedValues[key] = { kind: 'float', value: v };
        break;
      }
      case 'color': {
        const aHex = (fromVal as { kind: 'color'; value: string }).value;
        blendedValues[key] = { kind: 'color', value: lerpHexColor(aHex, toVal.value, pClamped) };
        break;
      }
      case 'vec2': {
        const a = (fromVal as { kind: 'vec2'; value: [number, number] }).value;
        blendedValues[key] = {
          kind: 'vec2',
          value: [a[0] + (toVal.value[0] - a[0]) * p, a[1] + (toVal.value[1] - a[1]) * p],
        };
        break;
      }
      case 'vec3': {
        const a = (fromVal as { kind: 'vec3'; value: [number, number, number] }).value;
        blendedValues[key] = {
          kind: 'vec3',
          value: [
            a[0] + (toVal.value[0] - a[0]) * p,
            a[1] + (toVal.value[1] - a[1]) * p,
            a[2] + (toVal.value[2] - a[2]) * p,
          ],
        };
        break;
      }
      default:
        blendedValues[key] = p >= 0.5 ? toVal : fromVal;
        break;
    }
  }

  return {
    ...(p >= 0.5 ? toPass : fromPass),
    values: blendedValues,
    packed: {
      floats: blendedFloats,
      layout,
    },
  };
}

export const DEMO_SAMPLES: ReadonlyArray<{ id: 'portrait' | 'arch' | 'flower'; label: string }> = [
  { id: 'portrait', label: 'Portrait' },
  { id: 'arch', label: 'Arch' },
  { id: 'flower', label: 'Flower' },
];

/** Built-in high-contrast demo illustrations for testing photo-driven modules & Core ML foreground cutout. */
export function createDemoSourceCanvas(
  width = 720,
  height = 720,
  variant: number | 'portrait' | 'arch' | 'flower' = 'portrait',
): HTMLCanvasElement {
  const kind =
    variant === 'arch' || variant === 1
      ? 'arch'
      : variant === 'flower' || variant === 2
        ? 'flower'
        : 'portrait';

  const c = document.createElement('canvas');
  c.width = width;
  c.height = height;
  const ctx = c.getContext('2d');
  if (!ctx) return c;

  if (kind === 'arch') {
    // Sunlit stone archway with crisp shadows & foreground silhouette
    const bg = ctx.createLinearGradient(0, 0, 0, height);
    bg.addColorStop(0, '#c8dff0');
    bg.addColorStop(0.55, '#f2d9b8');
    bg.addColorStop(1, '#314468');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, width, height);

    // Distant warm sun inside arch opening
    ctx.fillStyle = '#e5623c';
    ctx.beginPath();
    ctx.arc(width * 0.5, height * 0.44, width * 0.14, 0, Math.PI * 2);
    ctx.fill();

    // Stone wall & arched doorway cutout
    ctx.fillStyle = '#243047';
    ctx.beginPath();
    ctx.rect(width * 0.14, height * 0.16, width * 0.72, height * 0.78);
    ctx.moveTo(width * 0.3, height * 0.94);
    ctx.lineTo(width * 0.3, height * 0.48);
    ctx.arc(width * 0.5, height * 0.48, width * 0.2, Math.PI, 0, false);
    ctx.lineTo(width * 0.7, height * 0.94);
    ctx.closePath();
    ctx.fill('evenodd');

    // Warm stone highlight rim
    ctx.strokeStyle = '#f6e7cf';
    ctx.lineWidth = Math.max(6, width * 0.014);
    ctx.beginPath();
    ctx.moveTo(width * 0.3, height * 0.92);
    ctx.lineTo(width * 0.3, height * 0.48);
    ctx.arc(width * 0.5, height * 0.48, width * 0.2, Math.PI, 0, false);
    ctx.lineTo(width * 0.7, height * 0.92);
    ctx.stroke();

    // Stepped plinth
    ctx.fillStyle = '#141c2c';
    ctx.fillRect(width * 0.08, height * 0.86, width * 0.84, height * 0.14);
    return c;
  }

  if (kind === 'flower') {
    // Bold botanical lotus / tulip bloom on calm twilight ground
    const bg = ctx.createLinearGradient(0, 0, 0, height);
    bg.addColorStop(0, '#ebe7db');
    bg.addColorStop(0.62, '#d3dfd6');
    bg.addColorStop(1, '#223836');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, width, height);

    // Stem & leaves
    ctx.strokeStyle = '#1f5a43';
    ctx.lineWidth = Math.max(10, width * 0.02);
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(width * 0.5, height * 0.88);
    ctx.quadraticCurveTo(width * 0.47, height * 0.68, width * 0.5, height * 0.48);
    ctx.stroke();

    const drawLeaf = (sign: number) => {
      ctx.fillStyle = '#256b4e';
      ctx.beginPath();
      ctx.moveTo(width * 0.5, height * 0.73);
      ctx.quadraticCurveTo(width * (0.5 + sign * 0.24), height * 0.68, width * (0.5 + sign * 0.22), height * 0.56);
      ctx.quadraticCurveTo(width * (0.5 + sign * 0.1), height * 0.62, width * 0.5, height * 0.73);
      ctx.fill();
    };
    drawLeaf(-1);
    drawLeaf(1);

    // Outer petals
    const petals: Array<[number, string]> = [
      [-0.42, '#d9483b'],
      [0.42, '#d9483b'],
      [-0.2, '#eb6b42'],
      [0.2, '#eb6b42'],
      [0, '#f4b942'],
    ];
    for (const [ang, col] of petals) {
      ctx.save();
      ctx.translate(width * 0.5, height * 0.5);
      ctx.rotate(ang);
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.ellipse(0, -height * 0.14, width * 0.085, height * 0.16, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = '#19222b';
      ctx.lineWidth = Math.max(3, width * 0.006);
      ctx.stroke();
      ctx.restore();
    }
    return c;
  }

  // Default ('portrait'): Warm sunset gull & coral sun disc over layered sea
  const sky = ctx.createLinearGradient(0, 0, 0, height);
  sky.addColorStop(0, '#f3d8b0');
  sky.addColorStop(0.55, '#e89d6c');
  sky.addColorStop(1, '#263859');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, width, height);

  ctx.fillStyle = '#d94b2b';
  ctx.beginPath();
  ctx.arc(width * 0.56, height * 0.36, Math.min(width, height) * 0.19, 0, Math.PI * 2);
  ctx.fill();

  const hill = (yBase: number, amp: number, freq: number, phase: number, color: string) => {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.moveTo(0, height);
    for (let x = 0; x <= width; x += 12) {
      const y = yBase + Math.sin(x * freq + phase) * amp + Math.cos(x * freq * 0.5) * amp * 0.4;
      ctx.lineTo(x, y);
    }
    ctx.lineTo(width, height);
    ctx.closePath();
    ctx.fill();
  };
  hill(height * 0.58, height * 0.045, 0.0055, 0.4, '#3c527a');
  hill(height * 0.69, height * 0.05, 0.0042, 2.1, '#1d2d4f');
  hill(height * 0.81, height * 0.035, 0.007, 4.0, '#101829');

  ctx.strokeStyle = '#121520';
  ctx.lineWidth = Math.max(4, width * 0.009);
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(width * 0.32, height * 0.34);
  ctx.quadraticCurveTo(width * 0.39, height * 0.28, width * 0.45, height * 0.35);
  ctx.quadraticCurveTo(width * 0.51, height * 0.27, width * 0.59, height * 0.32);
  ctx.stroke();

  return c;
}
