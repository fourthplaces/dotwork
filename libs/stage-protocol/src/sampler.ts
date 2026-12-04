// Zero-dependency deterministic clamped sampler for any engine's ControlGroup[] / InspectorSection[].
// Gives Render Modules, Particle/Storybook engines, and future AI/vibe-coded styles identical
// Roll (Sweet | Explore 15% | Wild), Sweep 4, per-group Roll, Lock, and A <-> B Morph behavior.

import type {
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
  RollMode,
  VariantPatchItem,
} from './protocol.ts';

function fnv1a32(input: string): number {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function quantize(value: number, min: number, max: number, step: number): number {
  const clamped = Math.max(min, Math.min(max, value));
  if (!Number.isFinite(step) || step <= 0) return clamped;
  const snapped = Math.round((clamped - min) / step) * step + min;
  const decimals = Math.max(0, Math.min(4, Math.ceil(-Math.log10(step))));
  return Number(Math.max(min, Math.min(max, snapped)).toFixed(decimals));
}

function formatPatchValue(val: InspectorControlValue): string {
  if (typeof val === 'number') {
    return Math.abs(val) >= 10
      ? String(Math.round(val * 10) / 10)
      : String(Math.round(val * 100) / 100);
  }
  if (typeof val === 'boolean') return val ? 'On' : 'Off';
  return String(val);
}

export type SampledTake = {
  id: string;
  label: string;
  exploredOutsideSweet: boolean;
  values: Record<string, InspectorControlValue>;
  patches: VariantPatchItem[];
};

export type ExploreControlsOptions = {
  count: number;
  mode: RollMode;
  seed: string;
  groupId?: string | null;
  labelPrefix?: string;
};

/**
 * Deterministically sample `count` takes across all unlocked dial controls in `sections`.
 * Honors `sweetRange`, `swatches`, `rollMode` (`sweet_only` | `explore15` | `full_range`),
 * `lockedIds`, and optional `groupId` filter. Never reads wall clock or `Math.random()`.
 */
export function exploreControls(
  sections: InspectorSection[],
  lockedIds: ReadonlySet<string>,
  options: ExploreControlsOptions,
): SampledTake[] {
  const count = Math.max(1, Math.min(12, Math.round(options.count || 1)));
  const eligible: Array<{ section: InspectorSection; ctrl: InspectorControlSpec }> = [];

  for (const sec of sections) {
    if (sec.role && sec.role !== 'dials') continue;
    if (options.groupId && sec.id !== options.groupId && sec.title !== options.groupId) continue;
    for (const ctrl of sec.controls) {
      if (lockedIds.has(ctrl.id)) continue;
      if ('locked' in ctrl && ctrl.locked) continue;
      if (ctrl.kind === 'slider') {
        if (ctrl.lockable === false) continue;
        eligible.push({ section: sec, ctrl });
      } else if (ctrl.kind === 'color') {
        if (ctrl.swatches && ctrl.swatches.length > 1) eligible.push({ section: sec, ctrl });
      } else if (ctrl.kind === 'seed') {
        eligible.push({ section: sec, ctrl });
      }
    }
  }

  const out: SampledTake[] = [];
  const prefix = options.labelPrefix ?? 'Sweep';

  for (let i = 0; i < count; i++) {
    const rng = mulberry32(fnv1a32(`${options.seed}:take:${i}`));
    const values: Record<string, InspectorControlValue> = {};
    const patches: VariantPatchItem[] = [];
    let exploredOutsideSweet = false;

    for (const { ctrl } of eligible) {
      if (ctrl.kind === 'slider') {
        const hardMin = ctrl.min;
        const hardMax = ctrl.max;
        const hasSweet =
          Array.isArray(ctrl.sweetRange) &&
          ctrl.sweetRange.length === 2 &&
          ctrl.sweetRange[1] > ctrl.sweetRange[0];

        let lo = hardMin;
        let hi = hardMax;
        if (hasSweet && options.mode === 'sweet_only') {
          lo = Math.max(hardMin, ctrl.sweetRange![0]);
          hi = Math.min(hardMax, ctrl.sweetRange![1]);
        } else if (hasSweet && options.mode === 'explore15') {
          const sLo = Math.max(hardMin, ctrl.sweetRange![0]);
          const sHi = Math.min(hardMax, ctrl.sweetRange![1]);
          if (rng() < 0.15) {
            const span = Math.max(ctrl.step, sHi - sLo);
            lo = Math.max(hardMin, sLo - span * 0.35);
            hi = Math.min(hardMax, sHi + span * 0.35);
            exploredOutsideSweet = true;
          } else {
            lo = sLo;
            hi = sHi;
          }
        }
        const raw = lo + rng() * (hi - lo);
        const nextVal = quantize(raw, hardMin, hardMax, ctrl.step);
        values[ctrl.id] = nextVal;
        patches.push({
          paramId: ctrl.id,
          label: ctrl.label,
          valueText: formatPatchValue(nextVal),
        });
      } else if (ctrl.kind === 'color' && ctrl.swatches && ctrl.swatches.length > 1) {
        const pick = ctrl.swatches[Math.floor(rng() * ctrl.swatches.length)] ?? ctrl.value;
        values[ctrl.id] = pick;
        patches.push({
          paramId: ctrl.id,
          label: ctrl.label,
          valueText: pick,
        });
      } else if (ctrl.kind === 'seed') {
        const nextSeed = `r${(fnv1a32(`${options.seed}:${ctrl.id}:${i}:${rng()}`) % 999983).toString(36)}`;
        values[ctrl.id] = nextSeed;
        patches.push({
          paramId: ctrl.id,
          label: ctrl.label,
          valueText: nextSeed,
        });
      }
    }

    out.push({
      id: `${prefix.toLowerCase()}-${fnv1a32(`${options.seed}:${i}`).toString(36).slice(0, 6)}`,
      label: `${prefix} #${i + 1}`,
      exploredOutsideSweet,
      values,
      patches,
    });
  }

  return out;
}

function parseHexRgb(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function formatHexRgb(r: number, g: number, b: number): string {
  const c = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0');
  return `#${c(r)}${c(g)}${c(b)}`;
}

/** Smoothly interpolate between two sampled control maps (numbers linearly, hex colors in RGB, discrete at 0.5). */
export function interpolateControlMaps(
  a: Record<string, InspectorControlValue>,
  b: Record<string, InspectorControlValue>,
  t: number,
): Record<string, InspectorControlValue> {
  const alpha = Math.max(0, Math.min(1, t));
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  const out: Record<string, InspectorControlValue> = {};
  for (const k of keys) {
    const va = a[k];
    const vb = b[k];
    if (typeof va === 'number' && typeof vb === 'number') {
      out[k] = Number((va + (vb - va) * alpha).toFixed(4));
    } else if (typeof va === 'string' && typeof vb === 'string') {
      const ca = parseHexRgb(va);
      const cb = parseHexRgb(vb);
      if (ca && cb) {
        out[k] = formatHexRgb(
          ca[0] + (cb[0] - ca[0]) * alpha,
          ca[1] + (cb[1] - ca[1]) * alpha,
          ca[2] + (cb[2] - ca[2]) * alpha,
        );
      } else {
        out[k] = alpha < 0.5 ? va : vb;
      }
    } else {
      out[k] = alpha < 0.5 ? (va ?? vb) : (vb ?? va);
    }
  }
  return out;
}
