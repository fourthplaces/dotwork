// BRUSHWORK FILTERS: named looks for the stroke painter. The four paint studies, the registry of every
// filter, a filter laid on a scene's own ground, and one look moved gradually into another.
// It takes from: styles.js.
import { STYLES } from './styles.js';

// Four full multipass painterly treatments (Painting 9 inspired), reusable by any scene:
// strokePainter(canvas).wear(PAINT_STUDIES.fine). Each is STYLES['oil painting'] plus overrides and
// holds only style words (styles.js PLAIN). fine / flowing / impasto repaint every frame (accumulate 0);
// living keeps its history and refreshes selectively (accumulate 1). Scenes that want drifting
// particles under them take STUDY_SCENE: flecks on, trails 3.6.
const SHARED = {
  mark: 'brush', blend: 'paint', framed: 0, outlines: 0, trail: 0, twinkle: 0, glow: 0,
  flowOrient: 1.0, depthBrush: 0.66, pigmentMix: 0.92, bend: 0.15, vivid: 1.18,
};
const study = (over) => Object.freeze({ ...STYLES['oil painting'], ...SHARED, ground: Object.freeze([7, 12, 20]), ...over });

export const PAINT_STUDIES = Object.freeze({
  // fine individual dabs, thin paint, little relief
  fine: study({ accumulate: 0, painterly: 0.33, brushScale: 0.63, relief: 0.28, paper: 0.10, fat: 1.12, big: 1.12, wideBy: 0.86,
    vary: 0.49, grain: 0.63, dry: 0.58, bristles: 5, dab: 0.78, longest: 1.65, strength: 1.34 }),
  // long strokes laid along the flow
  flowing: study({ accumulate: 0, painterly: 0.55, brushScale: 0.84, relief: 0.50, paper: 0.14, fat: 1.42, big: 1.15, wideBy: 0.94,
    vary: 0.54, grain: 0.80, dry: 0.78, bristles: 7, dab: 0.74, longest: 16, strength: 1.24 }),
  // thick raked impasto under a low light
  impasto: study({ accumulate: 0, painterly: 0.74, brushScale: 1.22, relief: 1, paper: 0.25, lightHeight: 0.32, fat: 2, big: 1.33,
    wideBy: 1.35, vary: 0.57, grain: 0.95, dry: 0.68, bristles: 10, dab: 0.83, longest: 6.25, strength: 1.12 }),
  // progressive: history kept, stale strokes refreshed selectively
  living: study({ accumulate: 1, painterly: 0.65, brushScale: 0.88, relief: 0.55, paper: 0.14, fat: 1.34, big: 1.20, wideBy: 1,
    vary: 0.54, grain: 0.75, dry: 0.74, bristles: 6, dab: 0.78, longest: 14, strength: 1.23 }),
});

// the scene the studies are tuned over: drifting particles and their trails
export const STUDY_SCENE = Object.freeze({ flecks: true, trailScale: 3.6 });

export const LOOKS = {
  paint: { tail: 6, wear: { ...PAINT_STUDIES.flowing, wideBy: 1.35, strength: 1.48 } },
  dots: { tail: 0, wear: { ...STYLES.painted, ground: [7, 12, 20] } },
};

const STYLE_GROUPS = [
  ['Brush', ['painted', 'brushed', 'flat brush', 'pointillist', 'fluid dust', 'natural layered']],
  ['Oil & gouache', ['impasto', 'oil on linen', 'oil painting', 'oil framed', 'gallery oil', 'matted blend', 'gouache studio', 'fine gouache']],
  ['Ink & paper', ['ink', 'sumi-e', 'watercolour', 'chalk', 'blueprint']],
  ['Light', ['glow', 'luminous', 'neon', 'long exposure', 'prism', 'ember', 'moonlight', 'phosphor', 'deep']],
  ['Shapes', ['stardust', 'bokeh', 'bubbles', 'mosaic']],
];
const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);
// ('maple' is the first filter's key from before it was shared, kept so saved choices still name it)
export const DEFAULT_FILTER = 'maple';
export const FILTERS = {}, FILTER_GROUPS = [];
{
  const group = (label, entries) => {
    if (!entries.length) return;
    FILTER_GROUPS.push({ label, keys: entries.map(([key]) => key) });
    for (const [key, name, wear] of entries) FILTERS[key] = { label: name, wear };
  };
  group('Maple', [[DEFAULT_FILTER, 'Maple brush', LOOKS.paint.wear]]);
  group('Paint studies', Object.keys(PAINT_STUDIES).map((n) => ['study:' + n, capital(n), PAINT_STUDIES[n]]));
  const placed = new Set([DEFAULT_FILTER]);
  const styled = (keys) => keys.filter((k) => Object.hasOwn(STYLES, k) && !placed.has(k) && !k.startsWith('study:'))
    .map((k) => (placed.add(k), [k, capital(k), STYLES[k]]));
  for (const [label, keys] of STYLE_GROUPS) group(label, styled(keys));
  // (a style added later, and in no group above, is here)
  group('More styles', styled(Object.keys(STYLES)));
}
export const FILTER_KEYS = FILTER_GROUPS.flatMap((g) => g.keys);

// numbers of a look that can move gradually from one look to the next, with what each is if unsaid
const BLENDED = {
  wideBy: 1, fat: 1, big: 1, vary: 0, dab: 0, dry: 0.5, grain: 1, bristles: 6, strength: 1, vivid: 1,
  longest: 0, glow: 0, glowWide: 5, relief: 0, paper: 0, bend: 0, painterly: 0, brushScale: 1, tone: 0, rainbow: 0,
};

const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const luminance = (c) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];

// a filter's colour, moved away from the ground until it can be read on it
function readable(colour, ground) {
  const g = luminance(ground), own = luminance(colour);
  if (Math.abs(own - g) >= 80) return colour;
  if (g > 128) {
    const by = Math.max(0, g - 110) / Math.max(1, own);
    return colour.map((v) => Math.round(v * Math.min(1, by)));
  }
  const by = clamp((g + 100 - own) / Math.max(1, 255 - own), 0, 1);
  return colour.map((v) => Math.round(v + (255 - v) * by));
}

// any filter laid on a scene's own ground, without history. The wear given is not written.
export function onStrokeGround(wear, ground) {
  const light = luminance(ground) > 128;
  const look = { ...wear, ground, accumulate: 0, trail: 0, twinkle: 0, framed: 0 };
  if (look.blend === 'ink' && !light) look.blend = 'paint';
  if (look.blend === 'light' && light) {
    look.blend = 'paint';
    look.wideBy = Math.max(0.7, look.wideBy ?? 1);
    look.strength = Math.max(0.5, look.strength ?? 1);
  }
  if (light) look.glow = 0; // light added to a pale page only washes it out
  if (look.tone > 0) {
    look.low = readable(look.low ?? [0, 0, 0], ground);
    look.high = readable(look.high ?? [255, 255, 255], ground);
  }
  return look;
}

// one look on the way to another, u from 0 to 1. Words that are not numbers change half way.
// With nothing to come from, or at the end, the look given as `to` is returned itself.
export function mixStrokeLook(from, to, u) {
  if (!from || u >= 1) return to;
  const look = { ...(u < 0.5 ? from : to) };
  for (const [key, unsaid] of Object.entries(BLENDED)) {
    let a = from[key] ?? unsaid, b = to[key] ?? unsaid;
    if (key === 'longest') { a ||= 60; b ||= 60; } // 0 means no limit
    look[key] = a + (b - a) * u;
  }
  look.ground = from.ground.map((v, k) => Math.round(v + (to.ground[k] - v) * u));
  return look;
}
