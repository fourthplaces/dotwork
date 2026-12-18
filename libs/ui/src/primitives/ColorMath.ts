// Pure, zero-dependency color space & CSS gradient math for Dotwork Studio's Figma-style color picker.
// Supports universal lossless conversions across HEX, RGB, HSL, OKLCH, HSVA, and CSS linear/radial/conic gradients.

export type RgbaColor = {
  /** 0..255 */
  r: number;
  /** 0..255 */
  g: number;
  /** 0..255 */
  b: number;
  /** 0..1 */
  a: number;
};

export type HsvaColor = {
  /** 0..360 */
  h: number;
  /** 0..1 */
  s: number;
  /** 0..1 */
  v: number;
  /** 0..1 */
  a: number;
};

export type HslaColor = {
  /** 0..360 */
  h: number;
  /** 0..100 */
  s: number;
  /** 0..100 */
  l: number;
  /** 0..1 */
  a: number;
};

export type OklchColor = {
  /** 0..1 */
  l: number;
  /** 0..~0.4 */
  c: number;
  /** 0..360 */
  h: number;
  /** 0..1 */
  a: number;
};

export type ColorFormat = 'hex' | 'rgb' | 'hsl' | 'oklch';

export type GradientKind = 'linear' | 'radial' | 'conic';

export type GradientStop = {
  id: string;
  /** 0..100 */
  position: number;
  color: RgbaColor;
};

export type ParsedGradient = {
  kind: GradientKind;
  /** Degrees 0..360 (used by linear and conic gradients). */
  angle: number;
  stops: GradientStop[];
};

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));

const round = (v: number, digits = 0): number => {
  const f = 10 ** digits;
  return Math.round(v * f) / f;
};

export function rgbaToHsva({ r, g, b, a }: RgbaColor): HsvaColor {
  const rn = clamp(r, 0, 255) / 255;
  const gn = clamp(g, 0, 255) / 255;
  const bn = clamp(b, 0, 255) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  let h = 0;
  if (d > 1e-6) {
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  const s = max <= 1e-6 ? 0 : d / max;
  return { h, s, v: max, a: clamp(a, 0, 1) };
}

export function hsvaToRgba({ h, s, v, a }: HsvaColor): RgbaColor {
  const hh = ((h % 360) + 360) % 360;
  const ss = clamp(s, 0, 1);
  const vv = clamp(v, 0, 1);
  const c = vv * ss;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = vv - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return {
    r: Math.round((r1 + m) * 255),
    g: Math.round((g1 + m) * 255),
    b: Math.round((b1 + m) * 255),
    a: clamp(a, 0, 1),
  };
}

export function rgbaToHsla({ r, g, b, a }: RgbaColor): HslaColor {
  const rn = clamp(r, 0, 255) / 255;
  const gn = clamp(g, 0, 255) / 255;
  const bn = clamp(b, 0, 255) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (d > 1e-6) {
    s = d / (1 - Math.abs(2 * l - 1));
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h: round(h), s: round(s * 100), l: round(l * 100), a: clamp(a, 0, 1) };
}

export function hslaToRgba({ h, s, l, a }: HslaColor): RgbaColor {
  const hh = ((h % 360) + 360) % 360;
  const ss = clamp(s, 0, 100) / 100;
  const ll = clamp(l, 0, 100) / 100;
  const c = (1 - Math.abs(2 * ll - 1)) * ss;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = ll - c / 2;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return {
    r: Math.round((r1 + m) * 255),
    g: Math.round((g1 + m) * 255),
    b: Math.round((b1 + m) * 255),
    a: clamp(a, 0, 1),
  };
}

function srgbToLinear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function linearToSrgb(c: number): number {
  const v = clamp(c, 0, 1);
  return v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055;
}

/** Bjorn Ottosson's canonical sRGB -> OKLCH conversion. */
export function rgbaToOklch({ r, g, b, a }: RgbaColor): OklchColor {
  const lr = srgbToLinear(clamp(r, 0, 255) / 255);
  const lg = srgbToLinear(clamp(g, 0, 255) / 255);
  const lb = srgbToLinear(clamp(b, 0, 255) / 255);

  const l_ = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m_ = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s_ = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);

  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_;
  const okA = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_;
  const okB = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_;

  const C = Math.hypot(okA, okB);
  let H = (Math.atan2(okB, okA) * 180) / Math.PI;
  if (H < 0) H += 360;
  return {
    l: round(clamp(L, 0, 1), 3),
    c: round(Math.max(0, C), 3),
    h: C < 0.0005 ? 0 : round(H, 1),
    a: clamp(a, 0, 1),
  };
}

/** Canonical OKLCH -> sRGB (clamped to sRGB gamut). */
export function oklchToRgba({ l, c, h, a }: OklchColor): RgbaColor {
  const rad = (h * Math.PI) / 180;
  const okA = c * Math.cos(rad);
  const okB = c * Math.sin(rad);

  const l_ = l + 0.3963377774 * okA + 0.2158037573 * okB;
  const m_ = l - 0.1055613458 * okA - 0.0638541728 * okB;
  const s_ = l - 0.0894841775 * okA - 1.291485548 * okB;

  const l3 = l_ ** 3;
  const m3 = m_ ** 3;
  const s3 = s_ ** 3;

  const lr = 4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3;
  const lg = -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3;
  const lb = -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3;

  return {
    r: Math.round(linearToSrgb(lr) * 255),
    g: Math.round(linearToSrgb(lg) * 255),
    b: Math.round(linearToSrgb(lb) * 255),
    a: clamp(a, 0, 1),
  };
}

function hexByte(n: number): string {
  return clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
}

/** Universal hex serializer (`#rrggbb` when opaque, `#rrggbbaa` when translucent). */
export function rgbaToHex({ r, g, b, a }: RgbaColor, forceUpper = false): string {
  const base = `#${hexByte(r)}${hexByte(g)}${hexByte(b)}`;
  const full = a < 0.996 ? `${base}${hexByte(a * 255)}` : base;
  return forceUpper ? full.toUpperCase() : full;
}

export function rgbaToCssString(c: RgbaColor): string {
  const r = clamp(Math.round(c.r), 0, 255);
  const g = clamp(Math.round(c.g), 0, 255);
  const b = clamp(Math.round(c.b), 0, 255);
  if (c.a >= 0.996) return rgbaToHex(c);
  return `rgba(${r}, ${g}, ${b}, ${round(clamp(c.a, 0, 1), 2)})`;
}

/** Format a solid color in the active display format (`hex`, `rgb`, `hsl`, `oklch`). */
export function formatColorForDisplay(c: RgbaColor, format: ColorFormat): string {
  switch (format) {
    case 'hex':
      return rgbaToHex(c, true);
    case 'rgb': {
      const r = clamp(Math.round(c.r), 0, 255);
      const g = clamp(Math.round(c.g), 0, 255);
      const b = clamp(Math.round(c.b), 0, 255);
      return c.a < 0.996
        ? `rgba(${r}, ${g}, ${b}, ${round(c.a, 2)})`
        : `rgb(${r}, ${g}, ${b})`;
    }
    case 'hsl': {
      const { h, s, l, a } = rgbaToHsla(c);
      return a < 0.996
        ? `hsla(${h}, ${s}%, ${l}%, ${round(a, 2)})`
        : `hsl(${h}, ${s}%, ${l}%)`;
    }
    case 'oklch': {
      const { l, c: ch, h, a } = rgbaToOklch(c);
      return a < 0.996
        ? `oklch(${round(l * 100, 1)}% ${ch} ${h} / ${round(a, 2)})`
        : `oklch(${round(l * 100, 1)}% ${ch} ${h})`;
    }
  }
}

function parseAlphaToken(raw: string | undefined): number {
  if (!raw) return 1;
  const s = raw.trim();
  if (s.endsWith('%')) {
    const n = parseFloat(s.slice(0, -1));
    return Number.isFinite(n) ? clamp(n / 100, 0, 1) : 1;
  }
  const n = parseFloat(s);
  return Number.isFinite(n) ? clamp(n, 0, 1) : 1;
}

/** Parse any standard CSS solid color (`#hex`, `rgb()`, `rgba()`, `hsl()`, `hsla()`, `oklch()`, `transparent`). */
export function parseCssColor(raw: string): RgbaColor | null {
  const s = raw.trim();
  if (!s) return null;
  const lower = s.toLowerCase();
  if (lower === 'transparent') return { r: 0, g: 0, b: 0, a: 0 };
  if (lower === 'white') return { r: 255, g: 255, b: 255, a: 1 };
  if (lower === 'black') return { r: 0, g: 0, b: 0, a: 1 };

  // Hex (#RGB, #RGBA, #RRGGBB, #RRGGBBAA)
  const hexMatch = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(s);
  if (hexMatch) {
    const h = hexMatch[1]!;
    if (h.length === 3 || h.length === 4) {
      const r = parseInt(h[0]! + h[0]!, 16);
      const g = parseInt(h[1]! + h[1]!, 16);
      const b = parseInt(h[2]! + h[2]!, 16);
      const a = h.length === 4 ? parseInt(h[3]! + h[3]!, 16) / 255 : 1;
      return { r, g, b, a };
    }
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    const a = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
    return { r, g, b, a };
  }

  // rgb(...) / rgba(...)
  const rgbMatch = /^rgba?\(\s*([^)]+)\s*\)$/i.exec(s);
  if (rgbMatch) {
    const inner = rgbMatch[1]!.replace(/\s*\/\s*/, ' ').trim();
    const parts = inner.includes(',')
      ? inner.split(',').map((p) => p.trim())
      : inner.split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const ch = (tok: string) =>
        tok.endsWith('%') ? (parseFloat(tok) / 100) * 255 : parseFloat(tok);
      const r = ch(parts[0]!);
      const g = ch(parts[1]!);
      const b = ch(parts[2]!);
      if ([r, g, b].every(Number.isFinite)) {
        return {
          r: clamp(Math.round(r), 0, 255),
          g: clamp(Math.round(g), 0, 255),
          b: clamp(Math.round(b), 0, 255),
          a: parseAlphaToken(parts[3]),
        };
      }
    }
  }

  // Parse CSS angle token (`180`, `180deg`, `0.5turn`, `3.14159rad`, `200grad`); reject unknown units.
  const parseCssAngleDeg = (tok: string): number => {
    const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|rad|grad|turn)?$/i.exec(tok.trim());
    if (!m) return Number.NaN;
    const val = Number.parseFloat(m[1]!);
    if (!Number.isFinite(val)) return Number.NaN;
    switch ((m[2] ?? 'deg').toLowerCase()) {
      case 'deg':
        return val;
      case 'rad':
        return (val * 180) / Math.PI;
      case 'grad':
        return val * 0.9;
      case 'turn':
        return val * 360;
      default:
        return Number.NaN;
    }
  };

  // hsl(...) / hsla(...)
  const hslMatch = /^hsla?\(\s*([^)]+)\s*\)$/i.exec(s);
  if (hslMatch) {
    const inner = hslMatch[1]!.replace(/\s*\/\s*/, ' ').trim();
    const parts = inner.includes(',')
      ? inner.split(',').map((p) => p.trim())
      : inner.split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const h = parseCssAngleDeg(parts[0]!);
      const sat = parseFloat(parts[1]!);
      const light = parseFloat(parts[2]!);
      if ([h, sat, light].every(Number.isFinite)) {
        return hslaToRgba({ h, s: sat, l: light, a: parseAlphaToken(parts[3]) });
      }
    }
  }

  // oklch(L C H [/ A])
  const okMatch = /^oklch\(\s*([^)]+)\s*\)$/i.exec(s);
  if (okMatch) {
    const [mainPart, alphaPart] = okMatch[1]!.split('/').map((p) => p.trim());
    const parts = (mainPart ?? '').split(/\s+/).filter(Boolean);
    if (parts.length >= 3) {
      const lRaw = parts[0]!;
      const l = lRaw.endsWith('%') ? parseFloat(lRaw) / 100 : parseFloat(lRaw);
      const c = parseFloat(parts[1]!);
      const h = parseCssAngleDeg(parts[2]!);
      if ([l, c, h].every(Number.isFinite)) {
        return oklchToRgba({ l, c, h, a: parseAlphaToken(alphaPart) });
      }
    }
  }

  return null;
}

/** True when a CSS value is a linear, radial, or conic gradient expression. */
export function isCssGradient(raw: string): boolean {
  return /^(linear|radial|conic)-gradient\s*\(/i.test(raw.trim());
}

/** Split top-level comma-separated arguments respecting nested parentheses (like `rgba(...)`). */
function splitTopLevelCommas(input: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < input.length; i += 1) {
    const ch = input[i];
    if (ch === '(') depth += 1;
    else if (ch === ')') depth = Math.max(0, depth - 1);
    else if (ch === ',' && depth === 0) {
      out.push(input.slice(start, i).trim());
      start = i + 1;
    }
  }
  const tail = input.slice(start).trim();
  if (tail) out.push(tail);
  return out;
}

const DIRECTION_ANGLES: Record<string, number> = {
  'to top': 0,
  'to top right': 45,
  'to right top': 45,
  'to right': 90,
  'to bottom right': 135,
  'to right bottom': 135,
  'to bottom': 180,
  'to bottom left': 225,
  'to left bottom': 225,
  'to left': 270,
  'to top left': 315,
  'to left top': 315,
};

/** Parse a CSS `linear-gradient(...)`, `radial-gradient(...)`, or `conic-gradient(...)` into editable stops. */
export function parseCssGradient(raw: string): ParsedGradient | null {
  const trimmed = raw.trim();
  const match = /^(linear|radial|conic)-gradient\s*\(([\s\S]+)\)$/i.exec(trimmed);
  if (!match) return null;

  const kind = match[1]!.toLowerCase() as GradientKind;
  const args = splitTopLevelCommas(match[2]!);
  if (args.length === 0) return null;

  let angle = kind === 'linear' ? 135 : 0;
  let stopStartIdx = 0;
  const first = args[0]!.toLowerCase();

  if (kind === 'linear') {
    const degMatch = /^(-?\d+(?:\.\d+)?)deg$/i.exec(first);
    if (degMatch) {
      angle = ((parseFloat(degMatch[1]!) % 360) + 360) % 360;
      stopStartIdx = 1;
    } else if (first in DIRECTION_ANGLES) {
      angle = DIRECTION_ANGLES[first]!;
      stopStartIdx = 1;
    }
  } else if (kind === 'radial') {
    if (!parseCssColor(args[0]!.split(/\s+/)[0] ?? '')) {
      stopStartIdx = 1;
    }
  } else if (kind === 'conic') {
    const fromMatch = /^from\s+(-?\d+(?:\.\d+)?)deg\b/i.exec(first);
    if (fromMatch) {
      angle = ((parseFloat(fromMatch[1]!) % 360) + 360) % 360;
      stopStartIdx = 1;
    } else if (first.startsWith('at ')) {
      stopStartIdx = 1;
    }
  }

  const rawStops = args.slice(stopStartIdx);
  if (rawStops.length < 2) return null;

  const parsed: Array<{ color: RgbaColor; position: number | null }> = [];
  for (const token of rawStops) {
    // Extract trailing percentage/degree if present, respecting nested parens in `rgba(...)`
    const pctMatch = /^(.*?)\s+(-?\d+(?:\.\d+)?)%\s*$/.exec(token);
    const colorPart = pctMatch ? pctMatch[1]!.trim() : token.trim();
    const pos = pctMatch ? clamp(parseFloat(pctMatch[2]!), 0, 100) : null;
    const color = parseCssColor(colorPart);
    if (!color) continue;
    parsed.push({ color, position: pos });
  }
  if (parsed.length < 2) return null;

  // Fill implicit stop positions evenly
  const stops: GradientStop[] = parsed.map((st, idx) => {
    const pos =
      st.position !== null
        ? st.position
        : round((idx / Math.max(1, parsed.length - 1)) * 100, 1);
    return {
      id: `stop-${idx}`,
      position: pos,
      color: st.color,
    };
  });

  return { kind, angle: round(angle), stops };
}

/** Serialize an editable gradient back to a clean, universal CSS gradient string. */
export function serializeCssGradient(g: ParsedGradient): string {
  const sorted = [...g.stops].sort((a, b) => a.position - b.position);
  const stopList = sorted
    .map((s) => `${rgbaToCssString(s.color)} ${round(clamp(s.position, 0, 100))}%`)
    .join(', ');
  if (g.kind === 'radial') {
    return `radial-gradient(circle, ${stopList})`;
  }
  if (g.kind === 'conic') {
    return `conic-gradient(from ${round(((g.angle % 360) + 360) % 360)}deg, ${stopList})`;
  }
  return `linear-gradient(${round(((g.angle % 360) + 360) % 360)}deg, ${stopList})`;
}

/** Interpolate an RGBA color along a gradient's stops at `position` (0..100). */
export function sampleGradientColor(stops: readonly GradientStop[], position: number): RgbaColor {
  if (stops.length === 0) return { r: 96, g: 149, b: 255, a: 1 };
  const sorted = [...stops].sort((a, b) => a.position - b.position);
  if (position <= sorted[0]!.position) return { ...sorted[0]!.color };
  const last = sorted[sorted.length - 1]!;
  if (position >= last.position) return { ...last.color };
  for (let i = 0; i < sorted.length - 1; i += 1) {
    const a = sorted[i]!;
    const b = sorted[i + 1]!;
    if (position >= a.position && position <= b.position) {
      const span = Math.max(0.0001, b.position - a.position);
      const t = clamp((position - a.position) / span, 0, 1);
      return {
        r: Math.round(a.color.r + (b.color.r - a.color.r) * t),
        g: Math.round(a.color.g + (b.color.g - a.color.g) * t),
        b: Math.round(a.color.b + (b.color.b - a.color.b) * t),
        a: round(a.color.a + (b.color.a - a.color.a) * t, 3),
      };
    }
  }
  return { ...last.color };
}

/** Create a tasteful default gradient seeded from the current solid color. */
export function createDefaultGradientFromColor(base: RgbaColor): ParsedGradient {
  const hsv = rgbaToHsva(base);
  const end = hsvaToRgba({
    h: (hsv.h + 38) % 360,
    s: clamp(hsv.s * 0.92 + 0.08, 0, 1),
    v: clamp(hsv.v * 0.55 + 0.12, 0.08, 0.96),
    a: base.a,
  });
  return {
    kind: 'linear',
    angle: 135,
    stops: [
      { id: 'stop-0', position: 0, color: { ...base } },
      { id: 'stop-1', position: 100, color: end },
    ],
  };
}

/** WCAG 2.1 sRGB relative luminance (`0.0` black .. `1.0` white). */
export function srgbRelativeLuminance(rgb: RgbaColor): number {
  const lin = (v: number) => {
    const c = clamp(v / 255, 0, 1);
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
}

/** WCAG 2.1 contrast ratio (`1.0`..`21.0`), alpha-compositing semi-transparent foregrounds over `bg`. */
export function wcagContrastRatio(fg: RgbaColor, bg: RgbaColor): number {
  const a = clamp(fg.a, 0, 1);
  const comp: RgbaColor =
    a < 0.999
      ? {
          r: fg.r * a + bg.r * (1 - a),
          g: fg.g * a + bg.g * (1 - a),
          b: fg.b * a + bg.b * (1 - a),
          a: 1,
        }
      : fg;
  const l1 = srgbRelativeLuminance(comp);
  const l2 = srgbRelativeLuminance(bg);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

/**
 * APCA-W3 0.0.98G-4g signed lightness contrast (`Lc`, roughly `-108..+106`).
 * Positive for dark text on light backgrounds; negative for light text on dark backgrounds.
 */
export function apcaContrastLc(fg: RgbaColor, bg: RgbaColor): number {
  const y = (c: RgbaColor) =>
    Math.pow(clamp(c.r / 255, 0, 1), 2.4) * 0.2126729 +
    Math.pow(clamp(c.g / 255, 0, 1), 2.4) * 0.7151522 +
    Math.pow(clamp(c.b / 255, 0, 1), 2.4) * 0.072175;
  const softClamp = (v: number) => (v > 0.022 ? v : v + Math.pow(0.022 - v, 1.414));
  const txtY = softClamp(y(fg));
  const bgY = softClamp(y(bg));
  if (Math.abs(bgY - txtY) < 0.0005) return 0;
  const sapc =
    bgY > txtY
      ? (Math.pow(bgY, 0.56) - Math.pow(txtY, 0.57)) * 1.14
      : (Math.pow(bgY, 0.65) - Math.pow(txtY, 0.62)) * 1.14;
  if (Math.abs(sapc) < 0.1) return 0;
  return sapc > 0 ? (sapc - 0.027) * 100 : (sapc + 0.027) * 100;
}

/** Compute an SVG polyline `d` path across the 0..100 2D SV square where WCAG contrast crosses `targetRatio`. */
export function buildAaCurvePath(hue: number, bg: RgbaColor, targetRatio = 4.5): string {
  const bgLum = srgbRelativeLuminance(bg);
  const needLighter = bgLum < 0.22;
  const pts: string[] = [];
  const steps = 24;
  for (let i = 0; i <= steps; i += 1) {
    const s = i / steps;
    let lo = 0;
    let hi = 1;
    const endPass =
      wcagContrastRatio(hsvaToRgba({ h: hue, s, v: needLighter ? 1 : 0, a: 1 }), bg) >= targetRatio;
    if (!endPass) continue;
    for (let iter = 0; iter < 12; iter += 1) {
      const mid = (lo + hi) * 0.5;
      const pass = wcagContrastRatio(hsvaToRgba({ h: hue, s, v: mid, a: 1 }), bg) >= targetRatio;
      if (needLighter) {
        if (pass) hi = mid;
        else lo = mid;
      } else {
        if (pass) lo = mid;
        else hi = mid;
      }
    }
    const v = needLighter ? hi : lo;
    const x = (s * 100).toFixed(1);
    const y = ((1 - v) * 100).toFixed(1);
    pts.push(`${pts.length === 0 ? 'M' : 'L'} ${x} ${y}`);
  }
  return pts.join(' ');
}

/** Find the closest HSVA value (`v`) at the current hue & saturation that meets `targetRatio` over `bg`. */
export function snapHsvaValueToContrast(
  hsva: HsvaColor,
  bg: RgbaColor,
  targetRatio = 4.6,
): number {
  let bestV = hsva.v;
  let bestDist = Infinity;
  for (let i = 0; i <= 100; i += 1) {
    const candV = i / 100;
    const ratio = wcagContrastRatio(hsvaToRgba({ ...hsva, v: candV }), bg);
    const dist = Math.abs(candV - hsva.v);
    if (ratio >= targetRatio && dist < bestDist) {
      bestDist = dist;
      bestV = candV;
    }
  }
  return bestV;
}
