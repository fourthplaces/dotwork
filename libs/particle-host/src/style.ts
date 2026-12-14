// Pure style resolution mapping RenderStyle (look + knobs) onto @dotwork/particle-shapes STYLES.

import { STYLES } from '@dotwork/particle-shapes';
import type { RenderStyle } from './protocol.ts';

function parseHexToRgb(hex: string): [number, number, number] | null {
  const clean = hex.trim().replace(/^#/, '');
  if (clean.length === 3) {
    const r = Number.parseInt(clean[0] + clean[0], 16);
    const g = Number.parseInt(clean[1] + clean[1], 16);
    const b = Number.parseInt(clean[2] + clean[2], 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
  } else if (clean.length === 6) {
    const r = Number.parseInt(clean.slice(0, 2), 16);
    const g = Number.parseInt(clean.slice(2, 4), 16);
    const b = Number.parseInt(clean.slice(4, 6), 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
  }
  return null;
}

const BOOK_LOOK_NUMERIC_KEYS = [
  'paper',
  'relief',
  'wideBy',
  'dab',
  'big',
  'fat',
  'bristles',
  'dry',
  'grain',
  'vary',
  'vivid',
  'strength',
  'longest',
  'bend',
  'painterly',
  'brushScale',
  'framed',
  'accumulate',
  'depthBrush',
  'flowOrient',
  'pigmentMix',
  'lightX',
  'lightY',
  'lightHeight',
  'outlines',
  'glow',
  'trail',
] as const;

const BOOK_LOOK_STRING_KEYS = ['mark', 'blend'] as const;

export function extractBookLookDefaults(bookLook: unknown): {
  preset?: string;
  overrides: Record<string, unknown>;
} {
  const overrides: Record<string, unknown> = {};
  if (typeof bookLook === 'string') {
    const trimmed = bookLook.trim();
    if (trimmed && Object.prototype.hasOwnProperty.call(STYLES, trimmed)) {
      return { preset: trimmed, overrides };
    }
    return { overrides };
  }
  if (!bookLook || typeof bookLook !== 'object') {
    return { overrides };
  }
  const rec = bookLook as Record<string, unknown>;
  let preset: string | undefined;
  const rawPreset = typeof rec.preset === 'string' ? rec.preset : typeof rec.style === 'string' ? rec.style : undefined;
  if (rawPreset && Object.prototype.hasOwnProperty.call(STYLES, rawPreset.trim())) {
    preset = rawPreset.trim();
  }
  if (typeof rec.bg === 'string') {
    const rgb = parseHexToRgb(rec.bg);
    if (rgb) overrides.ground = rgb;
  } else if (typeof rec.ground === 'string') {
    const rgb = parseHexToRgb(rec.ground);
    if (rgb) overrides.ground = rgb;
  } else if (Array.isArray(rec.ground) && rec.ground.length === 3 && rec.ground.every((v) => typeof v === 'number' && Number.isFinite(v))) {
    overrides.ground = [rec.ground[0], rec.ground[1], rec.ground[2]];
  }
  for (const key of BOOK_LOOK_NUMERIC_KEYS) {
    const val = rec[key];
    if (typeof val === 'number' && Number.isFinite(val)) {
      overrides[key] = val;
    } else if (typeof val === 'boolean') {
      overrides[key] = val ? 1 : 0;
    }
  }
  for (const key of BOOK_LOOK_STRING_KEYS) {
    const val = rec[key];
    if (typeof val === 'string' && val.trim().length > 0) {
      overrides[key] = val.trim();
    }
  }
  return { preset, overrides };
}

export function resolveRenderStyle(style: RenderStyle, bookLook?: unknown): Record<string, unknown> {
  const k = style.knobs;
  const bookDefaults = extractBookLookDefaults(bookLook);
  const rawLook = style.look || 'brushed';
  const knownStyles = STYLES as Record<string, Record<string, unknown>>;
  const isDefaultLook = rawLook === 'brushed' || !knownStyles[rawLook];
  const look = isDefaultLook && bookDefaults.preset ? bookDefaults.preset : rawLook;
  const base: Record<string, unknown> =
    look === 'brushed'
      ? { ...(STYLES.painted ?? {}), ...(STYLES.brushed ?? {}) }
      : knownStyles[look]
        ? { ...knownStyles[look] }
        : { ...(STYLES.painted ?? {}), ...(STYLES.brushed ?? {}) };

  const out: Record<string, unknown> = { ...base };
  // Apply book-authored look defaults both on the default look AND when the selected preset
  // matches the book's authored preset (so calibrated non-default presets keep their overrides).
  if ((isDefaultLook || look === bookDefaults.preset) && Object.keys(bookDefaults.overrides).length > 0) {
    Object.assign(out, bookDefaults.overrides);
  }
  if (typeof k.fat === 'number' && Number.isFinite(k.fat)) {
    out.fat = Number(out.fat ?? base.fat ?? 1.5) * k.fat;
  }
  if (typeof k.vivid === 'number' && Number.isFinite(k.vivid)) {
    out.vivid = Number(out.vivid ?? base.vivid ?? 1.0) * k.vivid;
  }
  if (style.overrides) {
    Object.assign(out, style.overrides);
  }
  return out;
}
