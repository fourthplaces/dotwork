#!/usr/bin/env node
/**
 * Prism UI `roots.json` -> Paperclip `tokens.pc` OKLCH generator (T53 / Prism v0.178.0).
 *
 * Consumes `fourthplaces/prism-ui`'s authentic `scripts/palettes/roots.json` (plus either
 * `--prism-dir <path/to/prism-ui>` to import its live `scripts/color/{rules,math}.mjs` directly,
 * or the exact bundled Prism UI v0.178.0 OKLCH solver & 19-check proof suite).
 *
 * Zero invented or approximated colors:
 *   - Solves every page × accent × mode (12 × 12 × 2 = 288 pairs) using Prism's exact rules.
 *   - Proves all 19+ WCAG contrast, sRGB gamut, status ΔE ≥ 8, and color-blind chart neighbor
 *     (CVD ΔE ≥ 6, normal ΔE ≥ 15) checks before writing anything.
 *   - Emits target-agnostic (`target any`) `tokens.pc` with exact perceptual `oklch(...)` values
 *     so Web gets native CSS `oklch()` and iOS gets Display P3 + reactive `@Environment ThemeValues`.
 *
 * Usage:
 *   node scripts/prism-roots-to-pc.mjs <roots.json> [--out path/to/tokens.pc] [--prism-dir path/to/prism-ui]
 */
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

/* ── Exact Prism UI v0.178.0 Color Math (from prism-ui/scripts/color/math.mjs) ── */
const toLin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const fromLin = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const rgbHex = (rgb) =>
  `#${rgb
    .map((v) =>
      Math.round(Math.max(0, Math.min(1, v)) * 255)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')}`;

function labFromLin([r, g, b]) {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function linFromLab([L, A, B]) {
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

const oklab = (h) => labFromLin(hexRgb(h).map(toLin));
const fromOklab = (lab) => rgbHex(linFromLab(lab).map((v) => fromLin(Math.max(0, Math.min(1, v)))));

function oklch(h) {
  const [L, a, b] = oklab(h);
  const C = Math.hypot(a, b);
  const H = C < 1e-4 ? 0 : ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360;
  return [L, C, H];
}

const labOf = (L, C, H) => [L, C * Math.cos((H * Math.PI) / 180), C * Math.sin((H * Math.PI) / 180)];
const inGamut = (lab, eps = 0.0005) => linFromLab(lab).every((v) => v >= -eps && v <= 1 + eps);

function fromOklch(L, C, H) {
  L = Math.max(0, Math.min(1, L));
  if (inGamut(labOf(L, C, H))) return fromOklab(labOf(L, C, H));
  let lo = 0;
  let hi = C;
  for (let i = 0; i < 24; i++) {
    const mid = (lo + hi) / 2;
    if (inGamut(labOf(L, mid, H))) lo = mid;
    else hi = mid;
  }
  return fromOklab(labOf(L, lo, H));
}

const oklchInGamut = (L, C, H) => inGamut(labOf(L, C, H), 0.002);

function maxChroma(L, H) {
  let lo = 0;
  let hi = 0.4;
  for (let i = 0; i < 24; i++) {
    const mid = (lo + hi) / 2;
    if (inGamut(labOf(L, mid, H), 0)) lo = mid;
    else hi = mid;
  }
  return lo;
}

const luminance = (h) => {
  const [r, g, b] = hexRgb(h).map(toLin);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

const contrast = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const mix = (a, b, pct) => {
  const [A, B] = [oklab(a), oklab(b)];
  return fromOklab(A.map((v, i) => (v * pct + B[i] * (100 - pct)) / 100));
};

const alpha = (h, a) => `rgb(${hexRgb(h).map((v) => Math.round(v * 255)).join(' ')} / ${a})`;

function over(v, under) {
  if (v.startsWith('#')) return v;
  if (v === 'transparent') return under;
  const [r, g, b, a = 1] = v.match(/[\d.]+/g).map(Number);
  return rgbHex([r / 255, g / 255, b / 255].map((c, i) => c * a + hexRgb(under)[i] * (1 - a)));
}

const deltaE = (a, b) => {
  const [A, B] = [oklab(a), oklab(b)];
  return 100 * Math.hypot(A[0] - B[0], A[1] - B[1], A[2] - B[2]);
};

const MACHADO = {
  protan: [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
  ],
  deutan: [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.01182, 0.04294, 0.968881],
  ],
};
const simulate = (h, kind) => {
  const lin = hexRgb(h).map(toLin);
  return MACHADO[kind].map((row) => Math.max(0, Math.min(1, row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2])));
};
const deltaECvd = (a, b, kind) => {
  const [A, B] = [labFromLin(simulate(a, kind)), labFromLin(simulate(b, kind))];
  return 100 * Math.hypot(A[0] - B[0], A[1] - B[1], A[2] - B[2]);
};

const builtinMath = {
  alpha,
  contrast,
  deltaE,
  deltaECvd,
  fromOklab,
  fromOklch,
  hexRgb,
  luminance,
  maxChroma,
  mix,
  oklab,
  oklch,
  oklchInGamut,
  over,
  rgbHex,
};

/* ── Exact Prism UI v0.178.0 Rules Engine (from prism-ui/scripts/color/rules.mjs) ── */
function createBuiltinRules(M) {
  const MODES = ['light', 'dark'];
  const INK_L = { light: 0.31, dark: 0.91 };
  const INK_C = { light: 0.07, dark: 0.04 };
  const TEXT_TARGETS = { textSecondary: { light: 7.2, dark: 5.65 }, textTertiary: { light: 4.5, dark: 4.5 } };
  const DARK_PAGE_C = 0.035;
  const DARK_LIFT = { L: 0.93, C: 0.012 };
  const TINT = {
    light: { dL: -0.06, floor: 0, k0: 0.03, k1: 0.5 },
    dark: { dL: 0.135, floor: 0.27, k0: 0.03, k1: 0.4 },
  };
  const TINT_HOVER = {
    light: { dL: -0.095, floor: 0, k0: 0.03, k1: 0.5 },
    dark: { dL: 0.185, floor: 0.32, k0: 0.03, k1: 0.4 },
  };
  const SELECTION = {
    light: { dL: -0.12, floor: 0, k0: 0.05, k1: 0.5 },
    dark: { dL: 0.2, floor: 0.33, k0: 0.05, k1: 0.4 },
  };
  const MIXES = { edge: 50, focusSecondary: { light: 80, dark: 80 } };
  const FLOOR = { body: 7, text: 4.5, indicator: 3, chart: 2, code: 4.6, marker: 8.8, solidLabel: 4.5, chartOther: 2 };
  const INK_TARGET = { light: 4.5, dark: 5.5 };
  const SOLID_LABEL = 7;
  const DARK_SOLID_DIM = 0.06;

  function fit(hex, surfaces, ratio) {
    const worst = (c) => Math.min(...surfaces.map((x) => M.contrast(c, x)));
    if (worst(hex) >= ratio) return hex;
    const [L0, A, B] = M.oklab(hex);
    const at = (L) => {
      for (let k = 1; k >= 0; k -= 0.01) {
        const lab = [L, A * k, B * k];
        const back = M.oklab(M.fromOklab(lab));
        if (Math.abs(back[0] - L) < 0.004 && Math.hypot(back[1] - lab[1], back[2] - lab[2]) < 0.004) return M.fromOklab(lab);
      }
      return M.fromOklab([L, 0, 0]);
    };
    const lighten = Math.max(...surfaces.map(M.luminance)) < 0.18;
    let lo = L0;
    let hi = lighten ? 1 : 0;
    for (let i = 0; i < 30; i++) {
      const mid = (lo + hi) / 2;
      if (worst(at(mid)) >= ratio) hi = mid;
      else lo = mid;
    }
    return at(hi);
  }
  const stepL = (h, d) => {
    const [L, A, B] = M.oklab(h);
    return M.fromOklab([L + d, A, B]);
  };
  const solidStep = (solid, label, d) => {
    const L = M.oklab(solid)[0];
    let dir = M.oklab(label)[0] > L ? -1 : 1;
    if ((dir < 0 && L < 0.3) || (dir > 0 && L > 0.9)) dir = -dir;
    return stepL(solid, dir * d);
  };
  const lch = (r) => M.fromOklch(r.L, r.C, r.H);
  function relative(base, { dL, floor, k0, k1 }, H, cap = Infinity) {
    const [L, C] = M.oklch(base);
    const most = typeof cap === 'object' ? cap.a + cap.b * L : cap;
    return { L: Math.max(L + dL, floor), C: Math.min(k0 + k1 * C, most), H };
  }
  const num = (n) => String(Math.round(n * 10000) / 10000);
  const resolveRelative = (base, spec, H, cap) => {
    const r = relative(base, spec, H, cap);
    return M.fromOklch(r.L, r.C, r.H);
  };
  const chromaCap = (grounds, spec, H) =>
    Math.floor(Math.min(...grounds.map((g) => M.maxChroma(Math.max(M.oklch(g)[0] + spec.dL, spec.floor), H))) * 0.97 * 10000) /
    10000;
  function chromaCapLine(grounds, specs, H) {
    const ls = grounds.map((g) => M.oklch(g)[0]);
    const lo = Math.min(...ls);
    const hi = Math.max(...ls);
    const room = (l) => Math.min(...specs.map((sp) => M.maxChroma(Math.max(l + sp.dL, sp.floor), H))) * 0.97;
    const samples = Array.from({ length: 61 }, (_, i) => lo + ((hi - lo) * i) / 60);
    const b = hi > lo ? Math.round(((room(hi) - room(lo)) / (hi - lo)) * 10000) / 10000 : 0;
    const a = Math.floor(Math.min(...samples.map((l) => room(l) - b * l)) * 10000) / 10000;
    return { a, b };
  }

  const ink = (pct) => (p) => M.mix(p.text, p.ground, pct);
  const lift = (pct) => (p) => M.mix(p.lift, p.ground, pct);
  const white = (pct) => (p) => M.mix('#ffffff', p.ground, pct);
  const black = (pct) => (p) => M.mix('#000000', p.ground, pct);
  const wash = (a) => (p) => M.alpha(p.text, a);
  const as = (token) => (p, t) => t[token];
  const both = (f) => [f, f];
  const onBlock = (token) => (p, t) => {
    const want = M.contrast(t[token], p.ground);
    for (let pct = 0; pct <= 100; pct += 0.5) {
      const c = M.mix(p.text, t.block, pct);
      if (M.contrast(c, t.block) >= want) return c;
    }
    return p.text;
  };

  const LADDER = {
    ground: both((p) => p.ground),
    text: both((p) => p.text),
    raised: [lift(72), lift(17)],
    overlay: [as('raised'), lift(22)],
    knob: [as('raised'), lift(25)],
    tooltip: [as('raised'), lift(20)],
    well: [ink(7), black(22)],
    wellHover: [ink(11), lift(4)],
    field: [as('well'), as('well')],
    fieldHover: [as('wellHover'), as('wellHover')],
    fieldButtonHover: [as('raised'), as('raised')],
    fill: [ink(7), white(12)],
    fillHover: [ink(11), white(17)],
    fillPressed: [ink(15), white(20)],
    track: [ink(12), white(15)],
    scrim: [wash(0.35), (p) => p.scrimDark],
    ghostHover: [wash(0.07), wash(0.08)],
    ghostPressed: [wash(0.11), wash(0.13)],
    menuHighlight: [as('fill'), wash(0.1)],
    choiceFill: [as('fill'), wash(0.1)],
    borderSubtle: both(ink(14)),
    borderStrong: [ink(35), ink(41)],
    tooltipBorder: [ink(16), () => 'transparent'],
    block: [(p) => (p.blockSide === 'lighter' ? M.mix(p.lift, p.ground, 39) : M.mix(p.text, p.ground, 7)), lift(8)],
    blockWell: [onBlock('well'), as('well')],
    blockWellHover: [onBlock('wellHover'), as('wellHover')],
    blockFill: [onBlock('fill'), as('fill')],
    blockFillHover: [onBlock('fillHover'), as('fillHover')],
    blockFillPressed: [onBlock('fillPressed'), as('fillPressed')],
    blockTrack: [onBlock('track'), as('track')],
    blockChoiceFill: [as('blockFill'), as('choiceFill')],
    blockBorder: [onBlock('borderSubtle'), as('borderSubtle')],
    blockField: [as('raised'), as('raised')],
    blockFieldHover: [(p, t) => M.mix(p.text, t.raised, 5), lift(21)],
    blockHover: both((p, t) => M.mix(p.text, t.block, 7)),
    blockPressed: both((p, t) => M.mix(p.text, t.block, 11)),
    overlayHover: both((p, t) => M.mix(p.text, t.overlay, 4)),
    overlayPressed: both((p, t) => M.mix(p.text, t.overlay, 8)),
    rowHover: both((p, t) => M.alpha(t.fill, 0.55)),
    tempMid: [ink(7), ink(25)],
    chartGrid: [ink(7), ink(16)],
    chartAxis: [ink(22), ink(30)],
    focusFlip: [
      (p, t) => (M.luminance(t.raised) > M.luminance(p.ground) ? t.raised : p.ground),
      (p, t) => (M.luminance(t.well) < M.luminance(p.ground) ? t.well : p.ground),
    ],
    onFocusFlip: both((p, t) => (M.contrast(p.ground, t.focusFlip) > M.contrast(p.text, t.focusFlip) ? p.ground : p.text)),
  };

  const BODY_ON = ['ground', 'raised', 'overlay', 'block', 'fill'];
  function solveText(textHex, surfaces, ratio) {
    const [L0, A, B] = M.oklab(textHex);
    const dark = M.luminance(surfaces[0]) < 0.18;
    const worst = (c) => Math.min(...surfaces.map((s) => M.contrast(c, s)));
    let lo = L0;
    let hi = dark ? 0 : 1;
    for (let i = 0; i < 30; i++) {
      const mid = (lo + hi) / 2;
      if (worst(M.fromOklab([mid, A, B])) >= ratio) lo = mid;
      else hi = mid;
    }
    return M.fromOklab([lo, A, B]);
  }

  function derivePage(root, mode, fixed) {
    const i = mode === 'light' ? 0 : 1;
    const apple = root.apple?.[mode];
    const C = mode === 'light' ? root.C : Math.min(root.C, DARK_PAGE_C);
    const inkC = Math.min(2 * C, INK_C[mode]);
    const p = apple
      ? { ground: apple.ground.toLowerCase(), text: apple.text.toLowerCase(), lift: apple.lift.toLowerCase() }
      : {
          ground: M.fromOklch(root.L[mode], C, root.H),
          text: M.fromOklch(root.inkL?.[mode] ?? INK_L[mode], inkC, root.H),
          lift: mode === 'light' ? '#ffffff' : M.fromOklch(DARK_LIFT.L, DARK_LIFT.C, root.H),
        };
    p.blockSide = root.block;
    p.scrimDark = fixed.scrimDark;
    const pins = Object.fromEntries(Object.entries(apple ?? {}).map(([k, v]) => [k, v.toLowerCase()]));
    const ladder = () => {
      const t = {};
      for (const [key, fns] of Object.entries(LADDER)) {
        if (key === 'onFocusFlip') continue;
        t[key] = pins[key] ?? fns[i](p, t);
      }
      t.onFocusFlip = LADDER.onFocusFlip[i](p, t);
      return t;
    };
    let t = ladder();
    if (!apple) {
      const fitted = fit(
        p.text,
        BODY_ON.map((k) => t[k]),
        FLOOR.body,
      );
      if (fitted !== p.text) {
        p.text = fitted;
        t = ladder();
      }
    }
    const textOn = ['ground', 'raised', 'block', 'fill'].map((k) => t[k]);
    for (const k of ['textSecondary', 'textTertiary']) t[k] = pins[k] ?? solveText(p.text, textOn, TEXT_TARGETS[k][mode]);
    t.borderControl = t.textTertiary;
    return t;
  }

  const hueDistance = (a, b) => {
    const d = Math.abs(a - b) % 360;
    return d > 180 ? 360 - d : d;
  };
  function deriveMarker(root, page, mode, markerRoot) {
    const nearYellow = root.C > 0.02 && hueDistance(root.H, markerRoot.H) < 50;
    const H = nearYellow ? (root.H + 180) % 360 : markerRoot.H;
    const L = mode === 'light' ? (nearYellow ? M.oklch(page.ground)[0] - 0.04 : 0.93) : 0.36;
    const C = Math.min(mode === 'light' ? markerRoot.C : 0.11, M.maxChroma(L, H) * 0.92);
    return { hex: fit(M.fromOklch(L, C, H), [page.text], FLOOR.marker), H };
  }

  const ON = {
    indicator: ['ground', 'raised', 'overlay', 'block', 'blockField', 'tint'],
    ink: ['ground', 'raised', 'overlay', 'block', 'blockField', 'fill', 'tint'],
    inkHover: ['tintHover'],
    code: ['ground', 'raised', 'overlay', 'block', 'well', 'fill', 'blockWell', 'blockFill'],
    chart: ['ground', 'raised', 'block'],
  };
  const tintOn = (page, mode, H, cap) => resolveRelative(page.ground, TINT[mode], H, cap);
  const tintHoverOn = (page, mode, H, cap) => resolveRelative(page.ground, TINT_HOVER[mode], H, cap);
  const surfaceOf = (pg, k, mode, H, cap) => {
    const c = typeof cap === 'function' ? cap(pg) : cap;
    return k === 'tint' ? tintOn(pg, mode, H, c) : k === 'tintHover' ? tintHoverOn(pg, mode, H, c) : pg[k];
  };
  const statusTintCap = (pg, mode, H) => chromaCap([pg.ground], TINT[mode], H);

  const DEPTH = {
    indicator: () => [[ON.indicator, FLOOR.indicator]],
    ink: (mode) => [
      [ON.ink, INK_TARGET[mode]],
      [ON.inkHover, FLOOR.text],
      [mode === 'light' ? ['thumb', 'infoSolid', 'successSolid', 'warningSolid'] : ['dangerSolid'], FLOOR.indicator],
    ],
    code: () => [[ON.code, FLOOR.code]],
  };
  const DEPTH_KINDS = Object.keys(DEPTH);
  const depthToken = (kind) => `${kind}Depth`;

  function derivePageDepths(pg, mode) {
    const gray = (L) => M.fromOklch(L, 0, 0);
    const grayOf = (k) => {
      if (k === 'tint' || k === 'tintHover') {
        const spec = k === 'tint' ? TINT[mode] : TINT_HOVER[mode];
        return gray(Math.max(M.oklch(pg.ground)[0] + spec.dL, spec.floor));
      }
      return pg[k];
    };
    const out = {};
    for (const kind of DEPTH_KINDS) {
      const limits = DEPTH[kind](mode).map(([kinds, ratio]) => {
        const surfaces = kinds.map(grayOf);
        const passes = (L) => Math.min(...surfaces.map((x) => M.contrast(gray(L), x))) >= ratio;
        let ok = mode === 'light' ? 0 : 1;
        let bad = mode === 'light' ? 1 : 0;
        for (let i = 0; i < 30; i++) {
          const mid = (ok + bad) / 2;
          if (passes(mid)) ok = mid;
          else bad = mid;
        }
        return ok;
      });
      const L = mode === 'light' ? Math.min(...limits) : Math.max(...limits);
      out[depthToken(kind)] = num(L);
    }
    return out;
  }

  function chromaLines(lo, hi, H, root) {
    const room = (L) => M.maxChroma(L, H) * 0.996;
    const mid = (lo + hi) / 2;
    const at = (L) => (root && Math.abs(L - root.L0) < 1e-6 ? root.C0 : room(L));
    const chord = (x1, x2) => {
      if (x2 - x1 < 0.001) return { a: Math.floor(Math.min(at(x1), at(x2)) * 10000) / 10000, b: 0 };
      const b = Math.round(((at(x2) - at(x1)) / (x2 - x1)) * 10000) / 10000;
      const a = (at(x1) - b * x1 + at(x2) - b * x2) / 2;
      return { a: Math.round(a * 10000) / 10000, b };
    };
    return [chord(lo, mid), chord(mid, hi)];
  }

  function depthLch(a, kind, depth, mode) {
    const L = mode === 'light' ? Math.min(a.rootL, depth + a.shift[kind]) : Math.max(a.rootL, depth + a.shift[kind]);
    const lines = a.chroma[kind];
    const C = lines ? Math.min(a.rootC, ...lines.map((l) => l.a + l.b * L)) : a.rootC;
    return { L, C, H: a.rootH };
  }
  const atDepth = (a, kind, depth, mode) => {
    const { L, C, H } = depthLch(a, kind, depth, mode);
    return M.fromOklch(L, C, H);
  };
  const checkDepth = (kind, color, pg, mode, H, tintCap) =>
    DEPTH[kind](mode).every(([kinds, ratio]) => kinds.every((k) => M.contrast(color, surfaceOf(pg, k, mode, H, tintCap)) >= ratio));

  function deriveAccent(root, mode, pages) {
    const r = root[mode];
    const H = r.H;
    const grounds = pages.map((pg) => pg.ground);
    const tintCap = chromaCapLine(grounds, [TINT[mode], TINT_HOVER[mode]], H);
    const selectionCap = chromaCapLine(grounds, [SELECTION[mode]], H);
    const rootHex = lch(r);
    const [rootL, rootC, rootH] = M.oklch(rootHex);
    const a = { root: rootHex, rootL, rootC, rootH, chroma: {}, shift: {} };
    const depthL = (kind, pg) =>
      mode === 'light'
        ? Math.min(rootL, Number(pg[depthToken(kind)]) + a.shift[kind])
        : Math.max(rootL, Number(pg[depthToken(kind)]) + a.shift[kind]);
    for (const kind of DEPTH_KINDS) {
      const passesAll = () => pages.every((pg) => checkDepth(kind, atDepth(a, kind, Number(pg[depthToken(kind)]), mode), pg, mode, H, tintCap));
      const solve = () => {
        a.shift[kind] = mode === 'light' ? 0.4 : -0.4;
        const step = mode === 'light' ? -0.001 : 0.001;
        while (!passesAll() && Math.abs(a.shift[kind]) <= 0.6) a.shift[kind] = Math.round((a.shift[kind] + step) * 1000) / 1000;
      };
      a.chroma[kind] = null;
      solve();
      for (let round = 0; round < 3; round++) {
        const ls = pages.map((pg) => depthL(kind, pg));
        const keepsRoot = ls.some((L) => Math.abs(L - rootL) < 1e-9);
        const lo = keepsRoot && mode === 'dark' ? rootL : Math.min(...ls) - 0.02;
        const hi = keepsRoot && mode === 'light' ? rootL : Math.max(...ls) + 0.02;
        a.chroma[kind] = chromaLines(lo, hi, rootH, keepsRoot ? { L0: rootL, C0: rootC } : null);
        solve();
      }
    }
    const on = (pg) => {
      const at = (kind) => atDepth(a, kind, Number(pg[depthToken(kind)]), mode);
      return { accent: at('indicator'), accentInk: at('ink'), syntaxKeyword: at('code') };
    };
    const accentEverywhere = pages.map((pg) => on(pg).accent);
    const labels = root.label === 'white' ? ['#ffffff'] : pages.map((pg) => pg.ground);
    let solid;
    if (root.solid) solid = root.solid[mode].toLowerCase();
    else if (mode === 'light') solid = fit(rootHex, ['#ffffff'], SOLID_LABEL);
    else solid = stepL(rootHex, -DARK_SOLID_DIM);
    solid = fit(solid, labels, FLOOR.solidLabel);
    const label = root.label === 'white' ? '#ffffff' : mode === 'light' ? '#ffffff' : '#000000';
    return {
      ...a,
      on,
      accentEverywhere,
      accentSolid: solid,
      accentSolidHover: solidStep(solid, label, 0.03),
      accentSolidPressed: solidStep(solid, label, 0.06),
      hue: H,
      tintCap,
      selectionCap,
      label: root.label,
    };
  }

  const PAIR = {
    accent: { resolve: (pg, a) => a.on(pg).accent },
    accentInk: { resolve: (pg, a) => a.on(pg).accentInk },
    syntaxKeyword: { resolve: (pg, a) => a.on(pg).syntaxKeyword },
    focus: { resolve: (pg, a, mode, t) => t.accentInk },
    figureInk: { resolve: (pg, a, mode, t) => t.accent },
    accentTint: { resolve: (pg, a, mode) => tintOn(pg, mode, a.hue, a.tintCap) },
    selectedTint: { resolve: (pg, a, mode, t) => t.accentTint },
    selection: { resolve: (pg, a, mode) => resolveRelative(pg.ground, SELECTION[mode], a.hue, a.selectionCap) },
    selectedEdge: { resolve: (pg, a, mode, t) => (mode === 'light' ? M.mix(t.accent, t.accentTint, MIXES.edge) : t.accent) },
    onAccentSolid: { resolve: (pg, a) => (a.label === 'white' ? '#ffffff' : pg.ground) },
    accentTintHover: { resolve: (pg, a, mode) => tintHoverOn(pg, mode, a.hue, a.tintCap) },
    accentWash: { resolve: (pg, a, mode, t) => M.alpha(t.accent, 0.14) },
    onFocus: { resolve: (pg) => pg.ground },
    onFocusSecondary: { resolve: (pg, a, mode, t) => M.mix(pg.ground, t.focus, MIXES.focusSecondary[mode]) },
    onFocusFill: { resolve: (pg) => M.alpha(pg.ground, 0.18) },
    onFocusTrack: { resolve: (pg) => M.alpha(pg.ground, 0.28) },
    onFocusBorder: { resolve: (pg) => M.alpha(pg.ground, 0.4) },
    onFocusBorderStrong: { resolve: (pg) => M.alpha(pg.ground, 0.6) },
    focusKnob: { resolve: (pg, a, mode, t) => (mode === 'light' ? t.focus : pg.focusFlip) },
    onFocusKnob: { resolve: (pg, a, mode) => (mode === 'light' ? pg.ground : pg.onFocusFlip) },
    focusDanger: { resolve: (pg, a, mode, t) => (mode === 'light' ? pg.focusFlip : t.focus) },
    onFocusDanger: { resolve: (pg, a, mode) => (mode === 'light' ? pg.onFocusFlip : pg.ground) },
  };
  const ACCENT_HEX = ['accentSolid', 'accentSolidHover', 'accentSolidPressed'];

  const STATUS_NAMES = ['info', 'success', 'warning', 'danger'];
  function deriveStatus(roots, mode, pages) {
    const out = {};
    for (const name of STATUS_NAMES) {
      const s = roots.status[name];
      const H = s[mode].H;
      const cap = (pg) => statusTintCap(pg, mode, H);
      const union = (kinds) => pages.flatMap((pg) => kinds.map((k) => surfaceOf(pg, k, mode, H, cap)));
      const ind = fit(lch(s[mode]), union(ON.indicator), FLOOR.indicator);
      const label = s.label === 'white' ? roots.labels.light.toLowerCase() : roots.labels.dark.toLowerCase();
      const solid = fit(lch(s.solid[mode]), [label], SOLID_LABEL);
      out[name] = ind;
      out[`${name}Ink`] = fit(fit(ind, union(ON.ink), INK_TARGET[mode]), union(ON.inkHover), FLOOR.text);
      out[`${name}Solid`] = solid;
      out[`on${name[0].toUpperCase()}${name.slice(1)}Solid`] = label;
      out[`${name}Hue`] = H;
      out[`${name}SolidHover`] = solidStep(solid, label, 0.03);
      if (name === 'danger') out.dangerSolidPressed = solidStep(solid, label, 0.06);
    }
    return out;
  }

  const COVER_DARK_INK = M.fromOklab([0.215, 0.006 * Math.cos(Math.PI / 3), 0.006 * Math.sin(Math.PI / 3)]);
  const coverFor = (chart) => fit(chart, [M.oklab(chart)[0] < 0.57 ? '#ffffff' : COVER_DARK_INK], 4.5);
  function deepen(h) {
    const [L, A, B] = M.oklab(h);
    for (let k = 1.25; k > 0; k -= 0.001) {
      const lab = [L * 0.725, A * k, B * k];
      const back = M.oklab(M.fromOklab(lab));
      if (Math.hypot(back[1] - lab[1], back[2] - lab[2]) < 0.002 && Math.abs(back[0] - lab[0]) < 0.002) return M.fromOklab(lab);
    }
    return M.fromOklab([L * 0.725, 0, 0]);
  }
  function deriveCharts(roots, mode, pages, light) {
    const union = (kinds) => pages.flatMap((pg) => kinds.map((k) => pg[k]));
    const set = roots.charts.map((c) => fit(lch(c[mode]), union(ON.chart), FLOOR.chart));
    const covers = (mode === 'light' ? set : light.set).map((c) => (mode === 'light' ? coverFor(c) : deepen(coverFor(c))));
    const code = set.map((c) => fit(c, union(ON.code), FLOOR.code));
    return { set, covers, code, chartOther: fit(lch(roots.chartOther[mode]), union(ON.chart), FLOOR.chartOther) };
  }
  function chartColor(root, mode, pages, lightHex) {
    const union = (kinds) => pages.flatMap((pg) => kinds.map((k) => pg[k]));
    const hex = fit(lch(root), union(ON.chart), FLOOR.chart);
    const light = mode === 'light' ? hex : lightHex;
    return { hex, cover: mode === 'light' ? coverFor(light) : deepen(coverFor(light)), code: fit(hex, union(ON.code), FLOOR.code) };
  }
  function chartTwins(set, lead) {
    return set.light
      .map((c, i) => [M.deltaE(c, lead.light) + M.deltaE(set.dark[i], lead.dark), i])
      .sort((x, y) => x[0] - y[0])
      .map(([, i]) => i);
  }
  function chartsFor(charts, lead, twin, offset = 0) {
    const n = charts.set.length;
    const order = Array.from({ length: n - 1 }, (_, i) => (twin + 1 + i) % n);
    const rest = [...order.slice(offset), ...order.slice(0, offset)];
    const colors = [lead.hex, ...rest.map((i) => charts.set[i])];
    const covers = [lead.cover, ...rest.map((i) => charts.covers[i])];
    const code = [lead.code, ...rest.map((i) => charts.code[i])];
    const out = {};
    colors.forEach((c, i) => {
      out[`chart${i + 1}`] = c;
      out[`cover${i + 1}`] = covers[i];
    });
    out.syntaxString = code[6];
    out.syntaxName = code[3];
    return out;
  }

  return {
    MODES,
    TINT,
    TINT_HOVER,
    SELECTION,
    MIXES,
    FLOOR,
    ON,
    DEPTH_KINDS,
    depthToken,
    depthLch,
    PAIR,
    ACCENT_HEX,
    STATUS_NAMES,
    derivePage,
    derivePageDepths,
    deriveAccent,
    deriveStatus,
    deriveMarker,
    deriveCharts,
    chartColor,
    chartTwins,
    chartsFor,
    tintOn,
    tintHoverOn,
    statusTintCap,
    relative,
    fit,
    oklchInGamut: M.oklchInGamut,
  };
}

/* ── CLI Argument Parsing ── */
const args = process.argv.slice(2);
if (args.length === 0 || args.includes('--help')) {
  console.log('Usage: node scripts/prism-roots-to-pc.mjs <roots.json> [--out tokens.pc] [--prism-dir path/to/prism-ui]');
  process.exit(0);
}

const inputPath = args[0];
const outIdx = args.indexOf('--out');
const outPath = outIdx >= 0 ? args[outIdx + 1] : null;
const prismDirIdx = args.indexOf('--prism-dir');
const prismDir = prismDirIdx >= 0 ? args[prismDirIdx + 1] : null;

const ROOTS = JSON.parse(fs.readFileSync(inputPath, 'utf8'));

let M = builtinMath;
let R = createBuiltinRules(M);
if (prismDir) {
  const mathUrl = pathToFileURL(path.join(prismDir, 'scripts/color/math.mjs')).href;
  const rulesUrl = pathToFileURL(path.join(prismDir, 'scripts/color/rules.mjs')).href;
  M = await import(mathUrl);
  R = await import(rulesUrl);
}

const pascal = (s) =>
  String(s)
    .replace(/[^a-zA-Z0-9]+(.)/g, (_, c) => c.toUpperCase())
    .replace(/^./, (c) => c.toUpperCase());

/** Format a solved hex or `rgb(r g b / a)` color as exact perceptual `oklch(L C H [/ A])`. */
function toExactOklch(value) {
  if (value === 'transparent') return 'transparent';
  if (value.startsWith('#')) {
    const [L, C, H] = M.oklch(value.toLowerCase());
    return `oklch(${L.toFixed(4)} ${C.toFixed(4)} ${H.toFixed(2)})`;
  }
  const m = value.match(/^rgb\(\s*(\d+)\s+(\d+)\s+(\d+)\s*\/\s*([\d.]+)\s*\)$/i);
  if (m) {
    const hex = M.rgbHex([Number(m[1]) / 255, Number(m[2]) / 255, Number(m[3]) / 255]);
    const [L, C, H] = M.oklch(hex);
    return `oklch(${L.toFixed(4)} ${C.toFixed(4)} ${H.toFixed(2)} / ${Number(m[4])})`;
  }
  throw new Error(`Unsupported color value in Prism solver: ${value}`);
}

/* ── Solve & Prove All 288 Prism UI v0.178.0 Pairs ── */
const lower = (v) => (typeof v === 'string' ? v.toLowerCase() : v);
const MODES = R.MODES;
const PAGE_NAMES_IN_FILE = Object.keys(ROOTS.pages);
const DEFAULT_PALETTE = 'coconut';
const PALETTE_NAMES = [DEFAULT_PALETTE, ...PAGE_NAMES_IN_FILE.filter((n) => n !== DEFAULT_PALETTE)];
const RETIRED = PALETTE_NAMES.filter((n) => ROOTS.pages[n].retired);
const STATUS = R.STATUS_NAMES;
const fixed = Object.fromEntries(Object.entries(ROOTS.fixed).filter(([k]) => k !== 'from'));

const D = {};
for (const mode of MODES) {
  const pages = Object.fromEntries(PALETTE_NAMES.map((n) => [n, R.derivePage(ROOTS.pages[n], mode, { scrimDark: fixed.scrimDark })]));
  const list = Object.values(pages);
  const status = R.deriveStatus(ROOTS, mode, list);
  for (const n of PALETTE_NAMES) {
    Object.assign(pages[n], {
      thumb: lower(fixed.thumb[mode === 'light' ? 0 : 1]),
      ...Object.fromEntries(['infoSolid', 'successSolid', 'warningSolid', 'dangerSolid'].map((k) => [k, status[k]])),
    });
    Object.assign(pages[n], R.derivePageDepths(pages[n], mode));
  }
  const accents = Object.fromEntries(PALETTE_NAMES.map((n) => [n, R.deriveAccent(ROOTS.accents[n], mode, list)]));
  for (const n of PALETTE_NAMES) {
    for (const s of STATUS) {
      const cap = R.statusTintCap(pages[n], mode, status[`${s}Hue`]);
      pages[n][`${s}Tint`] = R.tintOn(pages[n], mode, status[`${s}Hue`], cap);
      pages[n][`${s}TintHover`] = R.tintHoverOn(pages[n], mode, status[`${s}Hue`], cap);
    }
    pages[n].marker = R.deriveMarker(ROOTS.pages[n], pages[n], mode, ROOTS.marker).hex;
  }
  D[mode] = { pages, accents, status };
}

D.light.charts = R.deriveCharts(ROOTS, 'light', Object.values(D.light.pages));
D.dark.charts = R.deriveCharts(ROOTS, 'dark', Object.values(D.dark.pages), D.light.charts);

for (const n of PALETTE_NAMES) {
  const lead = {};
  lead.light = R.chartColor(ROOTS.pages[n].chartLead.light, 'light', Object.values(D.light.pages));
  lead.dark = R.chartColor(ROOTS.pages[n].chartLead.dark, 'dark', Object.values(D.dark.pages), lead.light.hex);
  const apart = (twin, offset) =>
    MODES.every((mode) => {
      const t = R.chartsFor(D[mode].charts, lead[mode], twin, offset);
      return [1, 2, 3, 4, 5, 6, 7].every((i) => {
        const [x, y] = [t[`chart${i}`], t[`chart${i + 1}`]];
        return Math.min(M.deltaECvd(x, y, 'protan'), M.deltaECvd(x, y, 'deutan')) >= 6 && M.deltaE(x, y) >= 15;
      });
    });
  const twins = R.chartTwins({ light: D.light.charts.set, dark: D.dark.charts.set }, { light: lead.light.hex, dark: lead.dark.hex });
  let twin = twins[0];
  let offset = 0;
  search: for (const t of twins) {
    for (let o = 0; o < 7; o++) {
      if (apart(t, o)) {
        [twin, offset] = [t, o];
        break search;
      }
    }
  }
  for (const mode of MODES) Object.assign(D[mode].pages[n], R.chartsFor(D[mode].charts, lead[mode], twin, offset));
}

for (const mode of MODES) D[mode].global = { chartOther: D[mode].charts.chartOther };
MODES.forEach((mode, i) => {
  const paper = lower(fixed.paper[i]);
  const onPaper = lower(fixed.onPaper[i]);
  D[mode].global.paperHover = M.mix(onPaper, paper, 5);
  D[mode].global.paperPressed = M.mix(onPaper, paper, 9);
  for (const n of PALETTE_NAMES) {
    const pg = D[mode].pages[n];
    const code = R.ON.code.map((k) => pg[k]);
    pg.syntaxDeleted = R.fit(M.mix(pg.chart2, pg.text, 40), code, R.FLOOR.code);
    pg.syntaxInserted = R.fit(M.mix(pg.chart1, pg.text, 40), code, R.FLOOR.code);
  }
});

// Solve dynamic mixes across all 144 pairs per mode
for (const mode of MODES) {
  const pairs = PALETTE_NAMES.flatMap((p) => PALETTE_NAMES.map((a) => [D[mode].pages[p], D[mode].accents[a]]));
  let pct = 50;
  const focusOf = (pg, a) => a.on(pg).accentInk;
  while (pct < 100 && pairs.some(([pg, a]) => M.contrast(M.mix(pg.ground, focusOf(pg, a), pct), focusOf(pg, a)) < 4.5)) pct += 1;
  R.MIXES.focusSecondary[mode] = pct;
}
{
  const pairs = PALETTE_NAMES.flatMap((p) => PALETTE_NAMES.map((a) => [D.light.pages[p], D.light.accents[a]]));
  const tint = (pg, a) => R.tintOn(pg, 'light', a.hue, a.tintCap);
  let pct = 20;
  while (pct < 100 && pairs.some(([pg, a]) => M.contrast(M.mix(a.on(pg).accent, tint(pg, a), pct), tint(pg, a)) < 2)) pct += 1;
  R.MIXES.edge = pct;
}

const FIXED_TOKENS = Object.keys(fixed).filter((k) => k !== 'scrimDark');
const PAIR_TOKENS = Object.keys(R.PAIR);
const GLOBAL_TOKENS = [...Object.keys(D.light.status).filter((k) => !k.endsWith('Hue')), ...Object.keys(D.light.global)];
const kindOf = (k) =>
  R.ACCENT_HEX.includes(k)
    ? 'accent'
    : PAIR_TOKENS.includes(k)
      ? 'pair'
      : GLOBAL_TOKENS.includes(k)
        ? 'global'
        : FIXED_TOKENS.includes(k)
          ? 'fixed'
          : 'page';

const PROOF_TOKENS = [
  'ground', 'well', 'wellHover', 'field', 'fieldHover', 'fieldButtonHover', 'raised', 'overlay', 'knob', 'thumb', 'track', 'scrim',
  'block', 'blockWell', 'blockWellHover', 'blockFill', 'blockFillHover', 'blockFillPressed', 'blockTrack', 'blockChoiceFill', 'blockBorder', 'blockField', 'blockFieldHover',
  'text', 'textSecondary', 'textTertiary', 'borderSubtle', 'borderStrong', 'borderControl', 'tooltipBorder', 'tooltip',
  'fill', 'fillHover', 'fillPressed', 'ghostHover', 'ghostPressed', 'menuHighlight', 'choiceFill',
  'blockHover', 'blockPressed', 'overlayHover', 'overlayPressed', 'rowHover',
  'accent', 'accentSolid', 'accentSolidHover', 'accentSolidPressed', 'onAccentSolid',
  'accentTint', 'accentTintHover', 'accentWash', 'accentInk',
  'focus', 'onFocus', 'onFocusSecondary', 'focusFlip', 'onFocusFlip', 'focusKnob', 'onFocusKnob', 'focusDanger', 'onFocusDanger',
  'onFocusFill', 'onFocusTrack', 'onFocusBorder', 'onFocusBorderStrong', 'selectedEdge', 'selectedTint', 'selection',
  'info', 'infoTint', 'infoTintHover', 'infoInk', 'infoSolid', 'infoSolidHover', 'onInfoSolid',
  'success', 'successSolid', 'successSolidHover', 'onSuccessSolid', 'successTint', 'successTintHover', 'successInk',
  'warning', 'warningTint', 'warningTintHover', 'warningInk', 'warningSolid', 'warningSolidHover', 'onWarningSolid',
  'danger', 'dangerSolid', 'dangerSolidHover', 'dangerSolidPressed', 'onDangerSolid', 'dangerTint', 'dangerTintHover', 'dangerInk',
  'chart1', 'chart2', 'chart3', 'chart4', 'chart5', 'chart6', 'chart7', 'chart8', 'chartOther', 'figureInk',
  'syntaxKeyword', 'syntaxString', 'syntaxName', 'syntaxDeleted', 'syntaxInserted', 'chartGrid', 'chartAxis',
  'markerYellow', 'markerPink', 'markerBlue', 'markerOrange', 'marker',
];

function pairValues(page, accent, mode) {
  const i = mode === 'light' ? 0 : 1;
  const d = D[mode];
  const a = d.accents[accent];
  const t = {};
  for (const k of PROOF_TOKENS) {
    const kind = kindOf(k);
    if (kind === 'page') t[k] = d.pages[page][k];
    else if (kind === 'accent') t[k] = a[k];
    else if (kind === 'global') t[k] = d.status[k] ?? d.global[k];
    else if (kind === 'fixed') t[k] = lower(fixed[k][i]);
  }
  for (const [k, spec] of Object.entries(R.PAIR)) t[k] = spec.resolve(d.pages[page], a, mode, t);
  return t;
}

/* ── Run All 19+ Prism Proof Checks Across All 288 Pairs ── */
const onFor = (kinds, prefix) => kinds.map((k) => (k === 'tint' ? `${prefix}Tint` : k === 'tintHover' ? `${prefix}TintHover` : k));
const STATUS_TINTS = STATUS.map((s) => `${s}Tint`);
const STATUS_TINT_HOVERS = STATUS.map((s) => `${s}TintHover`);
const CHECKS = [
  ['body', ['text'], ['ground', 'raised', 'overlay', 'block', 'fill'], 7],
  ['text', ['text', 'textSecondary', 'textTertiary'], ['ground', 'raised', 'block', 'well', 'fill', 'blockField'], 4.5],
  ['field hover', ['text', 'textSecondary'], ['blockFieldHover'], 4.5],
  ['tint text', ['text', 'textSecondary'], ['accentTint', ...STATUS_TINTS], 4.5],
  ['hover text', ['text'], ['accentTintHover', ...STATUS_TINT_HOVERS, 'accentWash', 'rowHover', 'blockHover', 'blockPressed', 'overlayHover', 'overlayPressed'], 4.5],
  ['accent', ['accent', 'figureInk'], onFor(R.ON.indicator, 'accent'), 3],
  ['accent ink', ['accentInk'], onFor([...R.ON.ink, ...R.ON.inkHover], 'accent'), 4.5],
  ['on solid', ['onAccentSolid'], ['accentSolid', 'accentSolidHover', 'accentSolidPressed'], 4.5],
  ['focus', ['focus'], ['ground', 'raised', 'overlay', 'block', 'well', 'fill', 'blockField', 'accentTint'], 3],
  ['on focus', ['onFocus', 'onFocusSecondary'], ['focus'], 4.5],
  ['flip', ['focusFlip'], ['accentSolid'], 3],
  ['on flip', ['onFocusFlip'], ['focusFlip'], 4.5],
  ['danger', ['focusDanger'], ['dangerSolid'], 3],
  ['on danger', ['onFocusDanger'], ['focusDanger'], 4.5],
  ['knob', ['focusKnob'], ['thumb', 'infoSolid', 'successSolid', 'warningSolid'], 3],
  ['on knob', ['onFocusKnob'], ['focusKnob'], 4.5],
  ['edge', ['selectedEdge'], ['accentTint'], 2],
  ['selection', ['text'], ['selection'], 4.5],
  ['marker', ['text'], ['marker'], 8.8],
  ...STATUS.map((s) => [`${s}`, [s], onFor(R.ON.indicator, s), 3]),
  ...STATUS.map((s) => [`${s} ink`, [`${s}Ink`], onFor([...R.ON.ink, ...R.ON.inkHover], s), 4.5]),
  ['status solids', ['onInfoSolid', 'onSuccessSolid', 'onWarningSolid', 'onDangerSolid'], [], 4.5],
  ['charts', ['chart1', 'chart2', 'chart3', 'chart4', 'chart5', 'chart6', 'chart7', 'chart8'], R.ON.chart, R.FLOOR.chart],
  ['chart other', ['chartOther'], R.ON.chart, 2],
  ['syntax', ['syntaxKeyword', 'syntaxString', 'syntaxName', 'syntaxDeleted', 'syntaxInserted'], R.ON.code, 4.5],
];
const SOLID_OF = {
  onInfoSolid: ['infoSolid', 'infoSolidHover'],
  onSuccessSolid: ['successSolid', 'successSolidHover'],
  onWarningSolid: ['warningSolid', 'warningSolidHover'],
  onDangerSolid: ['dangerSolid', 'dangerSolidHover', 'dangerSolidPressed'],
};

const fails = [];
let provedPairs = 0;
for (const mode of MODES) {
  for (const page of PALETTE_NAMES) {
    for (const accent of PALETTE_NAMES) {
      const v = pairValues(page, accent, mode);
      const solid = (k) => M.over(v[k], v.ground);
      for (const [col, fgs, bgs, floor] of CHECKS) {
        for (const fg of fgs) {
          for (const bg of bgs.length ? bgs : SOLID_OF[fg]) {
            const r = M.contrast(solid(fg), solid(bg));
            if (r < floor - 0.005) fails.push(`${page}+${accent} ${mode} [${col}]: ${fg} on ${bg} ${r.toFixed(2)} < ${floor}`);
          }
        }
      }
      provedPairs++;
    }
  }
}
for (const mode of MODES) {
  for (const s of STATUS) {
    for (const [sk, aks] of [
      [s, ['accent']],
      [`${s}Solid`, ['accent', 'accentSolid']],
    ]) {
      for (const a of PALETTE_NAMES.filter((n) => !RETIRED.includes(n))) {
        for (const ak of aks) {
          const ac = D[mode].accents[a];
          const d = Math.min(...(ak === 'accent' ? ac.accentEverywhere : [ac.accentSolid]).map((c) => M.deltaE(D[mode].status[sk], c)));
          if (d < 8) fails.push(`status ${mode}: ${sk} vs ${a} ${ak} ΔE ${d.toFixed(1)} < 8`);
        }
      }
    }
  }
}
for (const mode of MODES) {
  for (const n of PALETTE_NAMES) {
    const cs = [1, 2, 3, 4, 5, 6, 7, 8].map((i) => D[mode].pages[n][`chart${i}`]);
    for (let i = 0; i < 7; i++) {
      const cvd = Math.min(M.deltaECvd(cs[i], cs[i + 1], 'protan'), M.deltaECvd(cs[i], cs[i + 1], 'deutan'));
      const d = M.deltaE(cs[i], cs[i + 1]);
      if (cvd < 6) fails.push(`charts ${mode}: ${n} chart${i + 1}-${i + 2} CVD ΔE ${cvd.toFixed(1)} < 6`);
      if (d < 15) fails.push(`charts ${mode}: ${n} chart${i + 1}-${i + 2} ΔE ${d.toFixed(1)} < 15`);
    }
  }
}

if (fails.length > 0) {
  console.error(`Prism proof checks FAILED (${fails.length} misses):\n  ${fails.slice(0, 20).join('\n  ')}`);
  process.exit(1);
}

/* ── Emit Canonical Paperclip `tokens.pc` ── */
// Map Prism's `block` color token to `blockBg` in Paperclip so it never collides with `public variant block`.
const PC_COLOR_MAP = [
  // Surfaces & elevation
  ['ground', 'ground'],
  ['blockBg', 'block'],
  ['well', 'well'],
  ['wellHover', 'wellHover'],
  ['blockWell', 'blockWell'],
  ['blockWellHover', 'blockWellHover'],
  ['field', 'field'],
  ['fieldHover', 'fieldHover'],
  ['blockField', 'blockField'],
  ['blockFieldHover', 'blockFieldHover'],
  ['fill', 'fill'],
  ['fillHover', 'fillHover'],
  ['fillPressed', 'fillPressed'],
  ['blockFill', 'blockFill'],
  ['blockFillHover', 'blockFillHover'],
  ['blockFillPressed', 'blockFillPressed'],
  ['raised', 'raised'],
  ['overlay', 'overlay'],
  ['knob', 'knob'],
  ['tooltip', 'tooltip'],
  ['track', 'track'],
  ['blockTrack', 'blockTrack'],
  ['scrim', 'scrim'],
  // Text & borders
  ['text', 'text'],
  ['textSecondary', 'textSecondary'],
  ['textTertiary', 'textTertiary'],
  ['borderSubtle', 'borderSubtle'],
  ['blockBorder', 'blockBorder'],
  ['borderStrong', 'borderStrong'],
  ['borderControl', 'borderControl'],
  // Accent & focus
  ['accent', 'accent'],
  ['accentSolid', 'accentSolid'],
  ['accentSolidHover', 'accentSolidHover'],
  ['accentSolidPressed', 'accentSolidPressed'],
  ['onAccentSolid', 'onAccentSolid'],
  ['accentTint', 'accentTint'],
  ['accentTintHover', 'accentTintHover'],
  ['accentWash', 'accentWash'],
  ['accentInk', 'accentInk'],
  ['focus', 'focus'],
  ['onFocus', 'onFocus'],
  ['onFocusSecondary', 'onFocusSecondary'],
  ['focusFlip', 'focusFlip'],
  ['onFocusFlip', 'onFocusFlip'],
  ['selectedEdge', 'selectedEdge'],
  ['selection', 'selection'],
  // Status
  ['info', 'info'],
  ['infoInk', 'infoInk'],
  ['infoSolid', 'infoSolid'],
  ['onInfoSolid', 'onInfoSolid'],
  ['infoTint', 'infoTint'],
  ['success', 'success'],
  ['successInk', 'successInk'],
  ['successSolid', 'successSolid'],
  ['onSuccessSolid', 'onSuccessSolid'],
  ['successTint', 'successTint'],
  ['warning', 'warning'],
  ['warningInk', 'warningInk'],
  ['warningSolid', 'warningSolid'],
  ['onWarningSolid', 'onWarningSolid'],
  ['warningTint', 'warningTint'],
  ['danger', 'danger'],
  ['dangerInk', 'dangerInk'],
  ['dangerSolid', 'dangerSolid'],
  ['onDangerSolid', 'onDangerSolid'],
  ['dangerTint', 'dangerTint'],
  // Charts
  ['chart1', 'chart1'],
  ['chart2', 'chart2'],
  ['chart3', 'chart3'],
  ['chart4', 'chart4'],
  ['chart5', 'chart5'],
  ['chart6', 'chart6'],
  ['chart7', 'chart7'],
  ['chart8', 'chart8'],
  ['chartOther', 'chartOther'],
  ['chartGrid', 'chartGrid'],
  ['chartAxis', 'chartAxis'],
  // Marker
  ['marker', 'marker'],
  ['markerYellow', 'markerYellow'],
  ['markerPink', 'markerPink'],
  ['markerBlue', 'markerBlue'],
  ['markerOrange', 'markerOrange'],
];

const PAGE_EMIT_TOKENS = PC_COLOR_MAP.filter(([, src]) => kindOf(src) === 'page');
const ACCENT_AND_PAIR_EMIT_TOKENS = PC_COLOR_MAP.filter(([, src]) => kindOf(src) === 'accent' || kindOf(src) === 'pair');
const PAIR_EMIT_TOKENS = PC_COLOR_MAP.filter(([, src]) => kindOf(src) === 'pair');

const lines = [
  '// Authentic Proved Prism UI v0.178.0 OKLCH Tokens (Zero Approximated Colors)',
  `// Generated from @fourthplaces/prism-ui roots.json + rules.mjs (${provedPairs}/${provedPairs} page × accent × mode pairs proved`,
  '// against all 19+ WCAG contrast, sRGB gamut, status ΔE ≥ 8, and color-blind chart-neighbor checks).',
  '//',
  '// Ordering invariant (exact parity across CSS specificity & SwiftUI ThemeValues.resolve):',
  '//   1. Base Light (Coconut + Coconut Accent)',
  '//   2. Light Page Variants (`page*`) — page tokens + Coconut-accent pair values on that page',
  '//   3. Light Accent Variants (`accent*`) — accent + Coconut-page pair values',
  '//   4. Light Page × Accent Pair Deltas (`page* + accent*`)',
  '//   5. Dark Base (`dark`) — resets ALL tokens cleanly for Coconut Dark + Coconut Accent Dark',
  '//   6. Dark Page Variants (`dark + page*`)',
  '//   7. Dark Accent Variants (`dark + accent*`) — specificity (0,2,0) beats Light pair deltas',
  '//   8. Dark Page × Accent Pair Deltas (`dark + page* + accent*`) — specificity (0,3,0)',
  '//   9. Contextual Surface (`block`) — remaps well/fill/field/track/borderSubtle from active palette',
  '',
  'public variant dark',
  'public variant mobile trigger { viewport.width < 640px }',
  '',
  '// 12 Proved Prism UI Page Colors (11 active + retired White)',
  ...PALETTE_NAMES.map((n) => `public variant page${pascal(n)}`),
  '',
  '// 12 Proved Prism UI Accents',
  ...PALETTE_NAMES.map((n) => `public variant accent${pascal(n)}`),
  '',
  '// Contextual surface elevation (Prism UI surfaces.block)',
  'public variant block',
  '',
  '// ── 1. Base Light (Coconut Page + Coconut Apricot Accent) ─────────────────',
];

const baseLight = pairValues(DEFAULT_PALETTE, DEFAULT_PALETTE, 'light');
for (const [pcName, srcName] of PC_COLOR_MAP) {
  lines.push(`public token ${pcName}: color = ${toExactOklch(baseLight[srcName])}`);
}

lines.push(
  '',
  '// Spacing (4pt / 4px grid)',
  'public token s1: length = 4px',
  'public token s2: length = 8px',
  'public token s3: length = 12px',
  'public token s4: length = 16px',
  'public token s5: length = 20px',
  'public token s6: length = 24px',
  '',
  '// Radii (pure length tokens — pair with CSS Borders 4 `cornerShape: squircle`)',
  'public token radiusSm: length = 10px',
  'public token radiusMd: length = 14px',
  'public token radiusLg: length = 20px',
  'public token radiusXl: length = 28px',
  'public token radiusPill: length = 9999px',
  '',
  '// Adaptive Typography Scale (Desktop 14/20 -> Mobile 17/22 via universal `viewport.width < 640px`)',
  'public token bodySize: length = 14px',
  'public token bodyLine: length = 20px',
  'public token footnoteSize: length = 13px',
  'public token footnoteLine: length = 18px',
  'public token titleSize: length = 20px',
  'public token titleLine: length = 26px',
  '',
  '// Target-keyed Iconography via universal `select(...)`',
  'public token iconFeed = select(swiftui: "newspaper", html: "feed", fallback: "feed")',
  'public token iconAsk = select(swiftui: "sparkles", html: "auto_awesome", fallback: "auto_awesome")',
  'public token iconFilter = select(swiftui: "line.3.horizontal.decrease", html: "tune", fallback: "tune")',
  'public token iconSearch = select(swiftui: "magnifyingglass", html: "search", fallback: "search")',
  'public token iconBookmark = select(swiftui: "bookmark", html: "bookmark", fallback: "bookmark")',
  'public token iconShare = select(swiftui: "square.and.arrow.up", html: "ios_share", fallback: "ios_share")',
  'public token iconSend = select(swiftui: "arrow.up.circle.fill", html: "arrow_circle_up", fallback: "arrow_circle_up")',
  'public token iconChevron = select(swiftui: "chevron.right", html: "chevron_right", fallback: "chevron_right")',
  '',
  '// Mobile Web Typography Override (17/22 rhythm matching iOS Dynamic Type Body)',
  'token variant mobile {',
  '  bodySize: 17px',
  '  bodyLine: 22px',
  '  footnoteSize: 15px',
  '  footnoteLine: 20px',
  '  titleSize: 22px',
  '  titleLine: 28px',
  '}',
  '',
  '// ── 2. Light Page Variants (applied before `dark` so Light values never leak into Dark!) ──',
);

const NON_DEFAULT = PALETTE_NAMES.filter((n) => n !== DEFAULT_PALETTE);

// Group 2: Light Pages
for (const page of NON_DEFAULT) {
  const vals = pairValues(page, DEFAULT_PALETTE, 'light');
  lines.push(`token variant page${pascal(page)} {`);
  for (const [pcName, srcName] of [...PAGE_EMIT_TOKENS, ...PAIR_EMIT_TOKENS]) {
    if (vals[srcName] !== baseLight[srcName]) {
      lines.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
    }
  }
  lines.push('}');
}

lines.push('', '// ── 3. Light Accent Variants (applied on Coconut page) ────────────────────');
// Group 3: Light Accents
for (const accent of NON_DEFAULT) {
  const vals = pairValues(DEFAULT_PALETTE, accent, 'light');
  lines.push(`token variant accent${pascal(accent)} {`);
  for (const [pcName, srcName] of ACCENT_AND_PAIR_EMIT_TOKENS) {
    lines.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
  }
  lines.push('}');
}

lines.push('', '// ── 4. Light Page × Accent Pair Deltas (exact contrast-proved depth & tint) ──');
// Group 4: Light Page × Accent Pair Deltas
for (const page of NON_DEFAULT) {
  for (const accent of NON_DEFAULT) {
    const vals = pairValues(page, accent, 'light');
    const accentOnDefault = pairValues(DEFAULT_PALETTE, accent, 'light');
    const deltas = [];
    for (const [pcName, srcName] of PAIR_EMIT_TOKENS) {
      if (vals[srcName] !== accentOnDefault[srcName]) {
        deltas.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
      }
    }
    if (deltas.length > 0) {
      lines.push(`token variant page${pascal(page)} + accent${pascal(accent)} {`);
      lines.push(...deltas);
      lines.push('}');
    }
  }
}

lines.push('', '// ── 5. Dark Base (Coconut Dark + Coconut Accent Dark — resets ALL tokens) ──');
// Group 5: Dark Base
const baseDark = pairValues(DEFAULT_PALETTE, DEFAULT_PALETTE, 'dark');
lines.push('token variant dark {');
for (const [pcName, srcName] of PC_COLOR_MAP) {
  lines.push(`  ${pcName}: ${toExactOklch(baseDark[srcName])}`);
}
lines.push('}');

lines.push('', '// ── 6. Dark Page Variants (`dark + page*`) ───────────────────────────────');
// Group 6: Dark Pages
for (const page of NON_DEFAULT) {
  const vals = pairValues(page, DEFAULT_PALETTE, 'dark');
  lines.push(`token variant dark + page${pascal(page)} {`);
  for (const [pcName, srcName] of [...PAGE_EMIT_TOKENS, ...PAIR_EMIT_TOKENS]) {
    if (vals[srcName] !== baseDark[srcName]) {
      lines.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
    }
  }
  lines.push('}');
}

lines.push('', '// ── 7. Dark Accent Variants (`dark + accent*`, beats Light pair deltas) ────');
// Group 7: Dark Accents (emit ALL accent + pair tokens so CSS specificity 0,2,0 beats Light page+accent!)
for (const accent of NON_DEFAULT) {
  const vals = pairValues(DEFAULT_PALETTE, accent, 'dark');
  lines.push(`token variant dark + accent${pascal(accent)} {`);
  for (const [pcName, srcName] of ACCENT_AND_PAIR_EMIT_TOKENS) {
    lines.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
  }
  lines.push('}');
}

lines.push('', '// ── 8. Dark Page × Accent Pair Deltas (`dark + page* + accent*`) ─────────');
// Group 8: Dark Page × Accent Pair Deltas
for (const page of NON_DEFAULT) {
  for (const accent of NON_DEFAULT) {
    const vals = pairValues(page, accent, 'dark');
    const accentOnDefault = pairValues(DEFAULT_PALETTE, accent, 'dark');
    const deltas = [];
    for (const [pcName, srcName] of PAIR_EMIT_TOKENS) {
      if (vals[srcName] !== accentOnDefault[srcName]) {
        deltas.push(`  ${pcName}: ${toExactOklch(vals[srcName])}`);
      }
    }
    if (deltas.length > 0) {
      lines.push(`token variant dark + page${pascal(page)} + accent${pascal(accent)} {`);
      lines.push(...deltas);
      lines.push('}');
    }
  }
}

lines.push(
  '',
  '// ── 9. Contextual `surfaces.block` remapping (always runs LAST on active palette!) ──',
  'token variant block {',
  '  well: blockWell',
  '  wellHover: blockWellHover',
  '  fill: blockFill',
  '  fillHover: blockFillHover',
  '  fillPressed: blockFillPressed',
  '  field: blockField',
  '  fieldHover: blockFieldHover',
  '  track: blockTrack',
  '  borderSubtle: blockBorder',
  '}',
  '',
);

const output = lines.join('\n');
if (outPath) {
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, output, 'utf8');
  console.log(
    `Proved ${provedPairs}/${provedPairs} Prism UI v0.178.0 OKLCH pairs (0 misses) -> wrote ${outPath} (${lines.length} lines)`,
  );
} else {
  process.stdout.write(output);
}
