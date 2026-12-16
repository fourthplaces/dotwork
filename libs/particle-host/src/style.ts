// Pure style resolution mapping RenderStyle (concrete surface knobs) onto the single default Brushwork surface.

import { STYLES, styleOf } from '@dotwork/particle-shapes';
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

const DERIVED_STYLE_KEYS = new Set(['markAs', 'blendAs', 'still']);
const BOOK_LOOK_NUMERIC_KEYS: readonly string[] = Object.entries(
  styleOf({}) as Record<string, unknown>,
)
  .filter(([k, v]) => !DERIVED_STYLE_KEYS.has(k) && typeof v === 'number')
  .map(([k]) => k);

const BOOK_LOOK_STRING_KEYS = ['mark', 'blend'] as const;

export function extractBookLookDefaults(bookLook: unknown): {
  overrides: Record<string, unknown>;
} {
  const overrides: Record<string, unknown> = {};
  if (!bookLook || typeof bookLook !== 'object' || Array.isArray(bookLook)) {
    return { overrides };
  }
  const rec = bookLook as Record<string, unknown>;
  // Match Rust `looks.rs` precedence: explicit `ground` wins over legacy `bg`.
  if (typeof rec.ground === 'string') {
    const rgb = parseHexToRgb(rec.ground);
    if (rgb) overrides.ground = rgb;
  } else if (
    Array.isArray(rec.ground) &&
    rec.ground.length === 3 &&
    rec.ground.every((v) => typeof v === 'number' && Number.isFinite(v))
  ) {
    overrides.ground = [rec.ground[0], rec.ground[1], rec.ground[2]];
  } else if (typeof rec.bg === 'string') {
    const rgb = parseHexToRgb(rec.bg);
    if (rgb) overrides.ground = rgb;
  } else if (
    Array.isArray(rec.bg) &&
    rec.bg.length === 3 &&
    rec.bg.every((v) => typeof v === 'number' && Number.isFinite(v))
  ) {
    overrides.ground = [rec.bg[0], rec.bg[1], rec.bg[2]];
  }
  // Map canonical native aliases onto JS shader fields (matching Rust `looks.rs` precedence:
  // `grain` wins over `bristle`; `vivid` wins over `saturation`). Native-only keys like `matte`
  // and `contrast` are intentionally omitted here so JS `styleOf()` (which rejects keys outside
  // `PLAIN`) never throws when previewing AI-generated or native-styled books.
  if (typeof rec.bristle === 'number' && Number.isFinite(rec.bristle) && rec.grain === undefined) {
    overrides.grain = rec.bristle;
  }
  if (typeof rec.saturation === 'number' && Number.isFinite(rec.saturation) && rec.vivid === undefined) {
    overrides.vivid = rec.saturation;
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
  return { overrides };
}

export function resolveRenderStyle(style: RenderStyle, bookLook?: unknown): Record<string, unknown> {
  const k = style.knobs;
  const bookDefaults = extractBookLookDefaults(bookLook);
  const base: Record<string, unknown> = { ...(STYLES.painted ?? {}), ...(STYLES.brushed ?? {}) };

  const out: Record<string, unknown> = { ...base };
  if (Object.keys(bookDefaults.overrides).length > 0) {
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
