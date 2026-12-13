/* ============================================================
   THE PICTURE FIELD: any illustration, repainted as real dabs and set moving by what it shows.

   Pure: no DOM, no canvas. It is handed 480 x 360 RGB samples and one gallery spec, settles every
   dab once (place, colour, direction by the local structure tensor, and WHAT IT IS: sky, grass,
   hill, crown, water, glow, spiral, leaf), and at each asking writes the same ONE reusable stroke
   frame as river-scene.js ({ n, places, path, keys, long, now }). Design space 960 x 720, y down.
   ============================================================ */
import { dots } from '../../src/dots.js';
import { riverWind } from './river-wind.js';
import { GUIDED, riverGuide, flowNoise, flowSurge } from './picture-river.js';
import { cloudSky, CLOUD, SKYBED, PERIOD, BED_CAP, SEAM_CAP } from './picture-clouds.js';
import { passingBreeze } from './passing-breeze.js';
import { sailing, HULL, CANVAS } from './sailing.js';
import { groupedStalks } from './stems.js';
import { behindSails } from './hidden-clouds.js';
import { cloudMotion } from './cloud-motion.js';
import { cloudFormation } from './cloud-formation.js';
import { gull, BODY, WING, FAR_WING } from './gull.js';
import { boughs } from './boughs.js';
import { mantle as mantleOf, CLOAK, SMOKE } from './mantle.js';
import { rainbow } from './rainbow.js';
import { pond } from './pond.js';
import { nightMotion } from './night-motion.js';
import { surf } from './surf.js';
import { atmosphere } from './atmosphere.js';
import { beacon } from './beacon.js';
import { flock } from './flock.js';
import { bindParticleBehaviors } from '../../src/motion/behaviors.js';

// (opt-in behaviours, each configured at spec[name]; where two want one mark, the first listed has it)
const BEHAVIORS = [['flock', flock], ['beacon', beacon], ['surf', surf], ['atmosphere', atmosphere]];

const { TREE, TRUNK, RIVER } = GUIDED;
// (the gull's extra small rows: all over it, then about the eye and bill, then on the eye itself)
const GULL_DETAIL = 5000, GULL_FACE = 500, GULL_EYE = 140;
// (the mantle's added source marks, and the role of the paint laid beneath what moves)
const CLOAK_FOLDS = 2200, SMOKE_FILL = 400, UNDERPAINT = 23;
// (the role of a building held where it was painted)
const ANCHOR = 24;
const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};

const SW = 480, SH = 360, NP = SW * SH, PX = 2, PLACES = 3, CELL = 40, GW = 25, GH = 19;
// (how many: the coarse underpainting, the finer marks, and the few that float free)
const UNDER = 13000, FINE = 31000, FLOAT = 96, BASE = UNDER + FINE + FLOAT;
// (what a dab is)
const STILL = 0, SKY = 1, GRASS = 2, HILL = 3, CROWN = 4, WATER = 5, GLOW = 6, SPIRAL = 7, LEAF = 8,
  FLOATER = 9, MAYBE = 255;
// (by what it is: how far drawn wind carries it, and how fast it runs along its stream, px/s)
// (guided trees and water are never pushed off their places)
const PUSH = [0.03, 0.22, 0.02, 0.04, 0.08, 0.2, 0.1, 0.12, 0.06, 0.3, 0, 0, 0],
  FLOW = [0, 7, 0, 0, 0, 24, 0, 0, 0, 0, 0, 0, 0];
const TUNE = {
  edgeNorm: 36, skyEdge: 0.6, glowL: 165, stipple: 0.62, sat: 1.16, lift: 0.2, opacity: 0.92,
  reach: 28, minSpan: 8, wave: 2.2, breeze: 17.5, comb: 0.05,
  leafTilt: 0.06, leafBob: 2.5
};
const R2X = 0.7548776662466927, R2Y = 0.5698402909980532;
// (the clear sky's pigments, about the blue asked for)
const BLUES = [[0, 0, 0], [-4, -2, 3], [3, 2, 1], [-2, 1, -2]];

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  fract = v => v - Math.floor(v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453),
  // (odd multiplier permutes 24-bit integers exactly in Float32)
  markKey = i => ((Math.imul(i, 0x9e3779b1) + 17357) & 0xffffff) / 0x1000000;

// (a box blur, across then down: only ever at the making)
const blur = (src, r) => {
  const tmp = new Float32Array(NP), out = new Float32Array(NP);
  for (let pass = 0; pass < 2; pass++) {
    const a = pass ? tmp : src, o = pass ? out : tmp,
      step = pass ? SW : 1, len = pass ? SH : SW, lines = pass ? SW : SH;
    for (let l = 0; l < lines; l++) {
      const base = pass ? l : l * SW;
      let s = 0;
      for (let k = -r; k <= r; k++) s += a[base + clamp(k, 0, len - 1) * step];
      for (let k = 0; k < len; k++) {
        o[base + k * step] = s / (2 * r + 1);
        s += a[base + clamp(k + r + 1, 0, len - 1) * step] - a[base + clamp(k - r, 0, len - 1) * step];
      }
    }
  }
  return out;
};

/* `extras` (optional): an author's own recipes, beside the ones above, which keep their priority.
     { behaviors: [recipe], modifiers: [recipe], constraints: [recipe] }
     recipe: { name, make(config, rows, count), config?, eligible? }
   `make` returns a behaviour or a reaction as src/motion/behaviors.js says; `rows` holds the settled
   marks (HX, HY, CL, CR, CG, CB, KEY, SZ, LN, TX, TY, AL). The environment given to `begin` is
   { gain, breeze, drawnAt, boat }. A mark is posed as
   { x, y, r, g, b, size, opacity, dx, dy, bend, calm }. */
export function pictureField(rgb, spec, extras = {}) {
  const { behaviors: added = [], modifiers = [], constraints = [], ...unknown } = extras;
  if (Object.keys(unknown).length) throw new TypeError('unknown extras: ' + Object.keys(unknown).join(', '));
  if (![added, modifiers, constraints].every(Array.isArray))
    throw new TypeError('extras must be lists of recipes');
  for (const recipe of [...added, ...modifiers, ...constraints]) {
    if (typeof recipe?.make !== 'function') throw new TypeError('a recipe must give { name, make }');
    if (BEHAVIORS.some(([name]) => name === recipe.name))
      throw new TypeError('the name "' + recipe.name + '" is taken by the field');
  }
  const kind = spec.kind, lineS = spec.line * SH, lineY = spec.line * 720,
    night = /beacon|lights|stars|spiral/.test(kind), trees = /orchard|maple|poplar|gull/.test(kind),
    seas = /sea|sail|beacon/.test(kind), meadow = /grass|field/.test(kind),
    // (cloud whites carry hard edges: in the open-sky pictures the sky may flow through them)
    skyEdge = kind === 'grass' || kind === 'clouds' ? 0.95 : TUNE.skyEdge,
    wind = riverWind(),
    // (layered scenes: the hill ridges hold still, so land roots neither roll nor drift)
    layered = spec.planes?.length > 0,
    // (opt in: a travelling cloud bank, with rows of its own beyond the usual ones)
    sky = spec.clouds?.ridge?.length ? cloudSky(rgb, spec.clouds, SW, SH, blur) : null,
    // (opt in: a boat seated in the water; its marks are its own, never sky, grass or stream)
    boat = spec.sailboat ? sailing(spec.sailboat) : null,
    // (opt in: a winged gull, its marks its own; and the sea under it, if its outline is given)
    bird = spec.gull ? gull(spec.gull) : null,
    sea = spec.gull?.sea?.length > 2 ? spec.gull.sea : null,
    // (opt in: a cloak and chimney smoke that move as painted masses before a held figure)
    mantle = spec.mantle ? mantleOf(spec.mantle) : null,
    // (by kind: the turning disc, real stars and their lake, the still painting under lanterns)
    dark = nightMotion(spec, rgb, SW, SH, blur);
  let wingShare = 0;
  if (bird) {
    for (let y = 0; y < SH; y++)
      for (let x = 0; x < SW; x++) if (bird.role(x * PX + 1, y * PX + 1) === WING) wingShare++;
    wingShare /= NP;
  }
  // (and, if asked, rows for the cloud hidden behind the sails; for the gull, its detail and far wing)
  const CAP = BASE + (sky ? BED_CAP + SEAM_CAP + (spec.sailboat?.fillClouds ? 9000 : 0) : 0) +
    (bird ? GULL_DETAIL + Math.min(UNDER + FINE + GULL_DETAIL,
      Math.ceil(wingShare * (UNDER + FINE) * 2.5) + GULL_DETAIL + 200) : 0) +
    (mantle ? CLOAK_FOLDS + SMOKE_FILL + BASE : 0) + (dark?.rows ?? 0);
  // (the gull's part at a place; an obviously blue sliver inside its outline is left to the sky)
  const birdAt = (x, y) => {
    const part = bird.role(x, y);
    if (!part) return 0;
    const o = (((y / PX) | 0) * SW + ((x / PX) | 0)) * 3, r = rgb[o], g = rgb[o + 1], b = rgb[o + 2],
      blue = sky
        ? b - r > 40 && Math.abs(r - sky.blue(y, 0)) + Math.abs(g - sky.blue(y, 1)) +
          Math.abs(b - sky.blue(y, 2)) < 40
        : b - r > 80 && b - g > 20;
    return blue ? 0 : part;
  };
  // (within a few px of the gull: no edge colour of its own may drift off with the sky)
  const byBird = (x, y) => {
    for (let dy = -6; dy <= 6; dy += 6)
      for (let dx = -6; dx <= 6; dx += 6) if (bird.role(x + dx, y + dy)) return true;
    return false;
  };
  // (beside the gull only the sea, the sky and the guided shrubs travel: all else stays where painted)
  const settled = (x, y, c) => {
    if (sea && inPolygon(sea, x, y)) return WATER;
    if (c === GRASS || c === HILL || c === CROWN || c === GLOW || (sea && c === WATER)) return STILL;
    return c;
  };
  // (within a few px of the boat: its own colours must not be carried off by a cloud)
  const beside = (x, y) => {
    for (let dy = -8; dy <= 8; dy += 8)
      for (let dx = -8; dx <= 8; dx += 8) if (boat.role(x + dx, y + dy)) return true;
    return false;
  };

  // ------------------------------------------------------------ THE PICTURE, read once
  const lum = new Float32Array(NP), jxx = new Float32Array(NP), jyy = new Float32Array(NP),
    jxy = new Float32Array(NP), edge = new Float32Array(NP), cls = new Uint8Array(NP);
  let gr = 0, gg = 0, gb = 0;
  for (let i = 0, o = 0; i < NP; i++, o += 3) {
    lum[i] = rgb[o] * 0.3 + rgb[o + 1] * 0.59 + rgb[o + 2] * 0.11;
    gr += rgb[o];
    gg += rgb[o + 1];
    gb += rgb[o + 2];
  }
  const ground = [Math.round(gr / NP), Math.round(gg / NP), Math.round(gb / NP)];
  for (let y = 1; y < SH - 1; y++)
    for (let x = 1, i = y * SW + 1; x < SW - 1; x++, i++) {
      const gx = lum[i + 1] - lum[i - 1], gy = lum[i + SW] - lum[i - SW];
      jxx[i] = gx * gx;
      jyy[i] = gy * gy;
      jxy[i] = gx * gy;
    }
  const sxx = blur(jxx, 3), syy = blur(jyy, 3), sxy = blur(jxy, 3);
  for (let i = 0; i < NP; i++) edge[i] = clamp(Math.sqrt(sxx[i] + syy[i]) / TUNE.edgeNorm, 0, 1);

  // WHAT EACH PLACE IS, by its colour, its side of the line, and the kind of picture.
  for (let y = 0, i = 0; y < SH; y++)
    for (let x = 0; x < SW; x++, i++) {
      const o = i * 3, r = rgb[o], g = rgb[o + 1], b = rgb[o + 2],
        mx = Math.max(r, g, b), mn = Math.min(r, g, b), low = y >= lineS,
        // (blue or teal by its hue, not its light: so water in shadow is still water)
        wet = Math.min(g, b) - r > 0.07 * mx + 4 && b >= g * 0.85,
        green = g > b + 10 && g >= r * 0.9,
        gold = r > b + 40 && g > b + 25 && g > r * 0.62,
        // (the warm peach of an alpine morning, high in the picture: sky too)
        peach = kind === 'mountain' && y < 0.25 * SH && r > 170 && g > 105 && r > g && g > b - 10;
      let c = STILL;
      if (kind === 'leaf') c = r > g * 1.35 && r > b * 1.35 && r > 90 ? LEAF : WATER;
      else if (night)
        c = lum[i] > TUNE.glowL && (!low || kind === 'lights') ? GLOW
          : low && wet && kind === 'beacon' ? WATER : STILL;
      else if (!low)
        c = (wet || peach || (mn > 165 && mx - mn < 70)) && edge[i] < skyEdge ? MAYBE
          : green || (trees && r > 150 && mx - mn > 70) ? (trees ? CROWN : HILL)
          : kind === 'field' && r > 215 && g > 160 && b < 190 && x > SW / 2 ? GLOW : STILL;
      else if (wet) c = seas || kind === 'river' ? WATER : STILL;
      // (red poppy heads roll slightly with the land)
      else if (kind === 'grass' && r > g * 1.6 && r > 120) c = HILL;
      else if (green || (meadow && gold)) c = seas ? STILL : GRASS;
      cls[i] = c;
    }
  // (sky is only what joins the top of the picture: no cloud ever rolls over a peak or a sail)
  const stack = new Int32Array(NP);
  let sp = 0;
  const seed = i => {
    if (cls[i] === MAYBE) {
      cls[i] = SKY;
      stack[sp++] = i;
    }
  };
  for (let i = 0; i < SW * 8; i++) seed(i);
  while (sp) {
    const i = stack[--sp], x = i % SW;
    if (x) seed(i - 1);
    if (x < SW - 1) seed(i + 1);
    if (i >= SW) seed(i - SW);
    if (i < NP - SW) seed(i + SW);
  }
  for (let i = 0; i < NP; i++) if (cls[i] === MAYBE) cls[i] = STILL;

  // THE GUIDES, where given, overrule the colours: banks say where water is, ellipses where trees.
  const river = kind === 'river' && spec.banks?.length > 1 ? riverGuide(spec.banks) : null,
    crowns = spec.crowns ?? [];
  // (the ellipse a place lies in, or -1)
  const crownAt = (x, y) => {
    for (let j = 0; j < crowns.length; j++) {
      const [cx, cy, rx, ry] = crowns[j];
      if (((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1) return j;
    }
    return -1;
  };
  const guided = (x, y, c) => {
    if (river) {
      if (river.inside(x, y)) return RIVER;
      if (c === RIVER || c === WATER) c = STILL;
    }
    if (crownAt(x, y) >= 0) {
      const o = (((y / PX) | 0) * SW + ((x / PX) | 0)) * 3, r = rgb[o], g = rgb[o + 1], b = rgb[o + 2];
      return r < 175 && r > b + 12 && r > g * 1.05 && g >= b * 0.85 ? TRUNK : TREE;
    }
    return c === TREE || c === TRUNK ? STILL : c;
  };
  if (river || crowns.length)
    for (let y = 0, i = 0; y < SH; y++)
      for (let x = 0; x < SW; x++, i++) cls[i] = guided(x * PX + 1, y * PX + 1, cls[i]);
  // (sky keeps its name here, so the finer marks still fill it; put() settles what lies below it)
  if (bird)
    for (let y = 0, i = 0; y < SH; y++)
      for (let x = 0; x < SW; x++, i++) cls[i] = settled(x * PX + 1, y * PX + 1, cls[i]);

  // (under a mantle no sky flows: it would veil the sun, the tree and the figure)
  if (mantle)
    for (let i = 0; i < NP; i++) if (cls[i] === SKY) cls[i] = STILL;

  // (opt in: outlines that overrule every other reading. Anchored buildings; the pond's one leaf, all
  // else there being water. Marked before any stroke reaches, so movement stops at their edges)
  const anchors = spec.anchors?.length ? spec.anchors : null,
    pondShapes = kind === 'leaf' ? [spec.pond?.leaf, spec.pond?.stem].filter(p => p?.length > 2) : [],
    forced = anchors || pondShapes.length
      ? (x, y) => anchors?.some(p => inPolygon(p, x, y)) ? ANCHOR
        : pondShapes.length ? (pondShapes.some(p => inPolygon(p, x, y)) ? LEAF : WATER) : 0
      : null;
  if (forced)
    for (let y = 0, i = 0; y < SH; y++)
      for (let x = 0; x < SW; x++, i++) cls[i] = forced(x * PX + 1, y * PX + 1) || cls[i];
  // (the night kinds say for themselves what every place is: no colour reading stands behind them)
  if (dark)
    for (let y = 0, i = 0; y < SH; y++)
      for (let x = 0; x < SW; x++, i++) if (cls[i] !== ANCHOR) cls[i] = dark.role(x * PX + 1, y * PX + 1);

  // THE RIVER'S MIDDLE, row by row from its own blue, then smoothed; and the leaf's own middle.
  let mid = new Float32Array(SH), lcx = 0, lcy = 0, leafR = 0;
  for (let y = 0, i = 0, prev = SW / 2; y < SH; y++) {
    let sum = 0, cnt = 0;
    for (let x = 0; x < SW; x++, i++)
      if (cls[i] === WATER) {
        sum += x;
        cnt++;
      } else if (cls[i] === LEAF) {
        lcx += x * PX;
        lcy += y * PX;
        leafR++;
      }
    if (cnt > 3) prev = sum / cnt;
    mid[y] = prev;
  }
  if (leafR) {
    lcx /= leafR;
    lcy /= leafR;
    leafR = Math.sqrt(leafR / Math.PI) * PX;
  }
  for (let pass = 0; pass < 2; pass++) {
    const next = new Float32Array(SH);
    for (let y = 0; y < SH; y++) {
      for (let k = -6; k <= 6; k++) next[y] += mid[clamp(y + k, 0, SH - 1)] / 13;
    }
    mid = next;
  }

  // ------------------------------------------------------------ EVERY DAB, settled once
  const f32 = () => new Float32Array(CAP),
    HX = f32(), HY = f32(), TX = f32(), TY = f32(), LN = f32(), SZ = f32(), AL = f32(),
    CR = f32(), CG = f32(), CB = f32(), A0 = f32(), A1 = f32(), KEY = f32(), CL = new Uint8Array(CAP),
    mark = { x: 0, y: 0, dx: 0, dy: 0, r: 0, g: 0, b: 0, size: 1, al: 1, calm: 0 };
  let m = 0, fx = 1, fy = 0;
  // (optional: the top of the foreground grass, [x, y] with x increasing. How far below it each dab lies.)
  const contour = /^(grass|orchard|maple)$/.test(kind) && spec.grassEdge?.length ? spec.grassEdge : null,
    DEPTH = contour ? f32() : null;
  const contourY = x => {
    let j = 1;
    while (j < contour.length - 1 && x > contour[j][0]) j++;
    const [x0, y0] = contour[j - 1], [x1, y1] = contour[j] ?? contour[j - 1];
    return x1 > x0 ? y0 + (y1 - y0) * clamp((x - x0) / (x1 - x0), 0, 1) : y0;
  };
  // (guided water only: which marks glint, and how much further drawn wind has hurried each)
  const GLINT = river ? new Uint8Array(CAP) : null, extra = river ? new Float64Array(CAP) : null,
    PH = river ? new Float32Array(CAP) : null,
    // (the tail, middle and head of the one dab being bent: written over)
    tail = { x: 0, y: 0 }, mid3 = { x: 0, y: 0 }, head = { x: 0, y: 0 };
  let lastT = null;
  // (how far a dab may run along its stream, either way, before it would leave what it is)
  const reach = (x, y, c, sgn) => {
    let d = 0;
    while (d < TUNE.reach) {
      const X = x + fx * (d + 4) * sgn, Y = y + fy * (d + 4) * sgn;
      if (X < 0 || X >= 960 || Y < 0 || Y >= 720 || cls[((Y / PX) | 0) * SW + ((X / PX) | 0)] !== c ||
        boat?.role(X, Y) || bird?.role(X, Y)) break;
      d += 4;
    }
    return d * sgn;
  };
  const put = (x, y, fine) => {
    const sy = (y / PX) | 0, i = sy * SW + ((x / PX) | 0), o = i * 3,
      // (an opted-in outline, then the mantle's say, come above all else)
      fixed = forced ? forced(x, y) : 0,
      held = !fixed && mantle ? mantle.role(x, y) : 0,
      part = fixed || held ? 0 : boat ? boat.role(x, y) : bird ? birdAt(x, y) : 0,
      // (the gull's sky: everything above the skyline that is neither gull nor sea)
      open = !!(bird && sky && !part && y < sky.line(x) && !(sea && inPolygon(sea, x, y))),
      was = part || held ? STILL : river || crowns.length ? guided(x, y, cls[i]) : cls[i],
      c = dark ? (fixed === ANCHOR ? ANCHOR : dark.role(x, y))
        : fixed || (!bird || part ? was : open && was === SKY ? SKY : settled(x, y, was === SKY ? STILL : was)),
      e = edge[i],
      k = markKey(m), k2 = hash(m, 17), k3 = hash(m, 29), L = lum[i], l = L / 255,
      // (above the skyline: -1 not ours, 0 clear sky, else cloud. About the gull nothing is left painted
      // in place, and its rim is clear sky)
      cloud = fixed || held ? -1 : bird
        ? open ? (byBird(x, y) ? 0 : Math.max(0, sky.member(x, y))) : -1
        : sky && y < sky.line(x) && !(boat && beside(x, y)) ? sky.member(x, y) : -1,
      dot = fine && c !== SKY && cloud <= 0 && k3 > TUNE.stipple,
      // (the way a dab lies where nothing tells it: clouds along, blades up, the rest aslant)
      ang = c === SKY ? 0 : c === GRASS ? -1.57 + (k2 - 0.5) * 0.6 : -0.6 + (k2 - 0.5) * 1.3;
    fx = Math.cos(ang);
    fy = Math.sin(ang);
    if (c === WATER && kind === 'river') {
      // (the river descends, following its middle round each bend)
      const d = clamp((mid[Math.min(SH - 1, sy + 3)] - mid[Math.max(0, sy - 3)]) / 6, -4, 4),
        dl = Math.hypot(d, 1);
      fx = d / dl;
      fy = 1 / dl;
    } else if (c === WATER) {
      fx = 1;
      fy = 0;
    }
    if (c !== SKY) {
      // (and where there is an edge, along it: the structure tensor's tangent, turned our way)
      const a = 0.5 * Math.atan2(2 * sxy[i], sxx[i] - syy[i]) + Math.PI / 2,
        ux = Math.cos(a), uy = Math.sin(a),
        w = clamp(e * (c === GRASS || c === WATER ? 0.6 : 1.6), 0, 1),
        s = ux * fx + uy * fy < 0 ? -w : w;
      fx = fx * (1 - w) + ux * s;
      fy = fy * (1 - w) + uy * s;
      const fl = Math.hypot(fx, fy) || 1;
      fx /= fl;
      fy /= fl;
    }
    // (edges are painted smaller; stipples are tiny and crisp; clouds short and round; water long)
    let size = fine ? (1.05 + 0.75 * k2) * (1 - 0.4 * e) : (1.9 + 0.65 * k2) * (1 - 0.15 * e),
      len = fine ? (4 + 7 * k) * (1 - 0.35 * e) : 7 + 7 * k3,
      a0 = 0, a1 = 0;
    if (dot) {
      size = 0.55 + 0.5 * k2;
      len = 0.6 + 1.2 * k;
    } else if (c === SKY) {
      if (fine) {
        size = 1.35 + 0.7 * k2;
        len = 2 + 2.5 * k;
      } else size *= 1.12;
    } else if (c === WATER) len = fine ? 9 + 9 * k : 10 + 6 * k3;
    else if (c === RIVER) len = fine ? 6 + 8 * k : 7 + 5 * k3;
    else if (c === GRASS && fine) {
      len = 6 + 8 * k;
      size *= 0.8;
    }
    if (fine && (c === WATER || c === SKY)) {
      a0 = reach(x, y, c, -1);
      a1 = reach(x, y, c, 1);
    } else if (c === GRASS || c === HILL) {
      a0 = x * 0.011 + y * 0.007 + k * 0.6;
      a1 = fine ? 0.6 + 0.8 * k2 : 0.35;
    } else if (c === CROWN) {
      a0 = hash(((x / 56) | 0) + ((y / 56) | 0) * 31, 3) * 6.283 + x * 0.05 + y * 0.04;
      a1 = 1.2 + 2 * k2;
    }
    // (the source colour, kept bright: more chroma, shadows lifted, each dab a touch its own)
    const lift = 1 + TUNE.lift * (1 - l) * (1 - l),
      tone = (k2 - 0.5) * (fine ? 16 : 9) + (dot ? (k > 0.5 ? 16 : -10) : 0) +
        (c === SKY && fine ? 30 * l * l * k : 0);
    // (broken foam, ivory or mint: flecks gathered in bunches, long enough to bend with the river.
    // A bunch is a small patch of one stretch of a few lanes, and travels as one.)
    let bunch = -1, glint = false;
    if (c === RIVER && cloud < 0 && fine) {
      const f = clamp((x - river.left(y)) / (river.right(y) - river.left(y)), 0, 1),
        patch = ((river.arc(river.lane(f), y) / 30) | 0) * 7 + Math.min(4, (f * 5) | 0),
        thick = hash(patch, 89) < 0.25;
      glint = hash(m, 61) < (thick ? 0.2 : 0.018);
      if (glint && thick) bunch = patch;
    }
    if (glint) {
      size = 1.05 + 0.5 * k2;
      len = 9 + 9 * k;
    }
    HX[m] = x; HY[m] = y; TX[m] = fx; TY[m] = fy; LN[m] = len; SZ[m] = size;
    AL[m] = fine ? (dot ? 0.95 : 0.84 + 0.1 * k2) : TUNE.opacity;
    CR[m] = (L + (rgb[o] - L) * TUNE.sat) * lift + tone;
    CG[m] = (L + (rgb[o + 1] - L) * TUNE.sat) * lift + tone;
    CB[m] = (L + (rgb[o + 2] - L) * TUNE.sat) * lift + tone;
    if (glint) {
      const mint = k3 > 0.55, mix = 0.46;
      GLINT[m] = 1;
      AL[m] = 0.8;
      CR[m] += ((mint ? 196 : 240) - CR[m]) * mix;
      CG[m] += ((mint ? 238 : 242) - CG[m]) * mix;
      CB[m] += ((mint ? 216 : 218) - CB[m]) * mix;
    }
    if (c === RIVER) {
      // (TX: fraction across the width. TY: px/s, slower far off. A0, A1: its own reach of the lane)
      const w = river.right(y) - river.left(y), rim = Math.min(0.2, 3 / w),
        f = clamp((x - river.left(y)) / w, rim, 1 - rim), l = river.lane(f), total = river.length(l),
        near = clamp((y - river.y0) / (Math.min(720, river.y1) - river.y0 || 1), 0, 1),
        // (the broad paint runs short and slow; fine runs are long enough to turn; a rare loose
        // glint goes the whole way)
        whole = glint && bunch < 0 && hash(m, 97) < 0.08,
        // (pace is shared by a patch of neighbouring lanes, hardly at all each fleck's own)
        u = 0.92 * flowNoise(river.arc(l, y) / 110, f * 4, 0.5) + 0.08 * hash(m, 67),
        span = whole ? total : Math.min(total,
          !fine ? 44 + 14 * k2 : glint ? 130 + 60 * (bunch < 0 ? k2 : u) : 70 + 60 * k2);
      TX[m] = f;
      // (quicker in mid-stream than by the banks, and slower far off)
      TY[m] = (38 + 22 * u) * (0.65 + 0.55 * 4 * f * (1 - f)) * (0.4 + 0.6 * near) * (fine ? 1 : 0.5);
      a0 = whole ? 0 : clamp(river.arc(l, y) - span / 2, 0, total - span);
      a1 = span;
      // (each mark starts its run at its own moment; a bunch shares one, loosely)
      PH[m] = bunch < 0 ? hash(m, 71) : fract(hash(bunch, 71) + 0.05 * hash(m, 71));
    } else if (c === TREE) {
      // (a phase that drifts smoothly over the crown, so neighbouring leaves go together)
      const j = crownAt(x, y), [, cy, , ry] = crowns[j],
        root = smooth(0, 0.8, (cy + ry - y) / ry);
      a0 = x * 0.031 + y * 0.027 + j * 2.1 + 0.8 * Math.sin(x * 0.017 - y * 0.023);
      a1 = (3 + 3 * clamp(ry / 120, 0, 1)) * (0.5 + 0.5 * root);
    }
    A0[m] = a0; A1[m] = a1; KEY[m] = k; CL[m] = held || part || c;
    if (bird && part) {
      // (the gull keeps the painting's own pigment, in strokes short enough to hold its drawing)
      CR[m] = rgb[o]; CG[m] = rgb[o + 1]; CB[m] = rgb[o + 2];
      LN[m] = Math.min(len, fine ? 6 : 8);
    }
    if (DEPTH) DEPTH[m] = y - contourY(x);
    if (cloud > 0) {
      // (its own colour, solid at the heart; A0: its place along the bank)
      CL[m] = CLOUD;
      A0[m] = x;
      AL[m] = fine ? 0.8 + 0.18 * cloud : 0.88 + 0.12 * cloud;
      if (!fine) {
        // (the broad paint closes up at the heart)
        SZ[m] *= 1 + 0.2 * cloud;
        LN[m] *= 1 + 0.12 * cloud;
      }
    } else if (cloud === 0) {
      // (nothing of the picture's own place or stroke is kept: else the bed's thinning, where the
      // cloud was, would still draw its shape)
      let X, Y;
      do {
        cleared++;
        X = fract(0.61 + cleared * R2X) * 960;
        Y = fract(0.13 + cleared * R2Y) * sky.horizon;
      } while (Y >= sky.line(X) - 2 && cleared < CAP * 12);
      SZ[m] = fine ? 1.35 + 0.7 * k2 : 2.15 + 0.6 * k2;
      LN[m] = fine ? 3 + 3 * k : 8 + 6 * k;
      bed(m, X, Y, fine ? 0.94 : 1);
    } else if (sky && c === SKY && !part) CL[m] = STILL;
    m++;
  };
  // (how far along its own sequence the clear sky's marks have been spread)
  let cleared = 0;
  // (one mark of clear sky, lying nearly level, in one of a few close blue pigments)
  const bed = (i, x, y, al) => {
    const [dr, dg, db] = BLUES[(hash(i, 73) * BLUES.length) | 0], tilt = (hash(i, 79) - 0.5) * 0.3;
    HX[i] = x; HY[i] = y; TX[i] = Math.cos(tilt); TY[i] = Math.sin(tilt);
    CR[i] = sky.blue(y, 0) + dr;
    CG[i] = sky.blue(y, 1) + dg;
    CB[i] = sky.blue(y, 2) + db;
    AL[i] = al; A0[i] = 0; A1[i] = 0; CL[i] = SKYBED;
  };
  // (places from a low-discrepancy sequence, jittered: even cover and no grid)
  const place = (j, jit, fine) =>
    put(
      clamp(fract(0.5 + j * R2X) * 960 + (hash(j, 51) - 0.5) * jit, 0, 959.9),
      clamp(fract(0.5 + j * R2Y) * 720 + (hash(j, 53) - 0.5) * jit, 0, 719.9),
      fine
    );
  for (let j = 0; j < UNDER; j++) place(j, 5, false);
  for (let j = UNDER; m < UNDER + FINE && j < FINE * 6; j++) {
    // (the finer marks gather on edges, and fill the sky)
    const i = ((fract(0.5 + j * R2Y) * SH) | 0) * SW + ((fract(0.5 + j * R2X) * SW) | 0);
    if (hash(j, 41) <= (cls[i] === SKY ? 0.95 : 0.45 + 0.55 * edge[i])) place(j, 6, true);
  }
  // THE FEW THAT FLOAT FREE: warm fireflies about the line.
  if (kind === 'lights' && !dark)
    for (let j = 0; j < FLOAT; j++, m++) {
      const k = markKey(m), k2 = hash(m, 17), k3 = hash(m, 29);
      HX[m] = 60 + 840 * k2;
      HY[m] = lineY - 150 + 230 * k3;
      A0[m] = 10 + 26 * k;
      A1[m] = k3 * 6.283;
      TX[m] = (0.25 + 0.4 * k2) * (k3 > 0.5 ? 1 : -1);
      CR[m] = 255; CG[m] = 212; CB[m] = 118;
      SZ[m] = 0.9 + 0.6 * k;
      AL[m] = 0.95; LN[m] = 3; KEY[m] = k; CL[m] = FLOATER;
    }
  if (sky) {
    const painted = m;
    // THE BED UNDER EVERYTHING: broad blue dabs over the whole sky, cloud or not.
    const want = Math.min(BED_CAP, Math.ceil(sky.area / 36));
    for (let j = 0, laid = 0; laid < want && j < want * 12; j++) {
      const x = fract(0.25 + j * R2X) * 960, y = fract(0.75 + j * R2Y) * sky.horizon;
      if (y >= sky.line(x) - 2) continue;
      const k = markKey(m), k2 = hash(m, 17);
      KEY[m] = k;
      SZ[m] = 3 + 0.7 * k2;
      LN[m] = 12 + 7 * k;
      bed(m, x, y, 1);
      m++;
      laid++;
    }
    // THE BANK'S TWO ENDS, JOINED: past the right edge lies a gap, filled with both edges' paint
    // turned back on itself, thinning one into the other, so no straight cut ever crosses.
    const gap = PERIOD - 960;
    for (let i = 0; i < painted && m < CAP; i++) {
      if (CL[i] !== CLOUD) continue;
      const left = HX[i] <= gap;
      if (!left && HX[i] < 960 - gap) continue;
      const u = left ? PERIOD - HX[i] : 1920 - HX[i],
        share = smooth(0, gap, u - 960);
      if (hash(i, 83) >= (left ? share : 1 - share)) continue;
      HX[m] = u; HY[m] = HY[i]; TX[m] = -TX[i]; TY[m] = TY[i]; LN[m] = LN[i]; SZ[m] = SZ[i];
      AL[m] = AL[i]; CR[m] = CR[i]; CG[m] = CG[i]; CB[m] = CB[i];
      A0[m] = u; A1[m] = 0; KEY[m] = markKey(m); CL[m] = CLOUD;
      m++;
    }
  }
  // (opt in: cloud behind the sails too, so no sail-shaped hole travels off with the bank)
  if (boat && sky && spec.sailboat.fillClouds)
    m += behindSails(boat, sky, m, CAP - m, { HX, HY, TX, TY, LN, SZ, AL, CR, CG, CB, CL, KEY, A0, A1 });
  // (opt in: the bank's own marks reshaped, before the air reads where its water is)
  if (sky && spec.clouds.formation)
    cloudFormation({ HX, HY, TX, TY, LN, SZ, AL, CR, CG, CB, CL, A0, A1 }, m, UNDER, spec.clouds.formation);
  if (bird) {
    // (one small true-coloured mark inside the outline, sampled from the painting itself)
    const fleck = (x, y) => {
      if (x < 0 || x >= 960 || y < 0 || y >= 720) return false;
      const part = birdAt(x, y);
      if (!part) return false;
      const i = ((y / PX) | 0) * SW + ((x / PX) | 0), o = i * 3, k2 = hash(m, 17),
        a = 0.5 * Math.atan2(2 * sxy[i], sxx[i] - syy[i]) + Math.PI / 2;
      HX[m] = x; HY[m] = y; TX[m] = Math.cos(a); TY[m] = Math.sin(a);
      KEY[m] = markKey(m); SZ[m] = 0.6 + 0.25 * k2; LN[m] = 0.6 + 1.2 * KEY[m]; AL[m] = 0.97;
      CR[m] = rgb[o]; CG[m] = rgb[o + 1]; CB[m] = rgb[o + 2];
      A0[m] = 0; A1[m] = 0; CL[m] = part;
      m++;
      return true;
    };
    const eye = spec.gull.eye,
      // (rows about one place, evenly over an ellipse)
      about = (cx, cy, rx, ry, count) => {
        for (let j = 0, laid = 0; laid < count && j < count * 4; j++) {
          const r = Math.sqrt(fract(0.5 + j * R2X)), a = fract(0.5 + j * R2Y) * 2 * Math.PI;
          if (fleck(cx + r * rx * Math.cos(a), cy + r * ry * Math.sin(a))) laid++;
        }
      };
    const start = m;
    if (eye) {
      about(eye[0], eye[1], 7, 7, GULL_EYE);
      about(eye[0] + 18, eye[1] + 7, 40, 22, GULL_FACE - GULL_EYE);
    }
    const all = [...spec.gull.body, ...spec.gull.wing], xs = all.map(p => p[0]), ys = all.map(p => p[1]),
      x0 = Math.min(...xs), y0 = Math.min(...ys), w = Math.max(...xs) - x0, h = Math.max(...ys) - y0;
    for (let j = 0; m - start < GULL_DETAIL && j < GULL_DETAIL * 12; j++)
      fleck(x0 + fract(0.31 + j * R2X) * w, y0 + fract(0.67 + j * R2Y) * h);
    // (the far wing: every near-wing mark once more, at the same rest, in a cooler shadow)
    for (let i = 0, end = m; i < end && m < CAP; i++) {
      if (CL[i] !== WING) continue;
      HX[m] = HX[i]; HY[m] = HY[i]; TX[m] = TX[i]; TY[m] = TY[i]; LN[m] = LN[i]; SZ[m] = SZ[i];
      AL[m] = AL[i]; CR[m] = CR[i] * 0.81; CG[m] = CG[i] * 0.85; CB[m] = CB[i] * 0.91;
      A0[m] = 0; A1[m] = 0; KEY[m] = markKey(m); CL[m] = FAR_WING;
      m++;
    }
  }
  if (mantle) {
    const painted = m;
    // (more fine marks from the source, evenly inside one shape alone, to keep its folds)
    const fill = (poly, role, count) => {
      const xs = poly.map(p => p[0]), ys = poly.map(p => p[1]),
        x0 = Math.min(...xs), y0 = Math.min(...ys), w = Math.max(...xs) - x0, h = Math.max(...ys) - y0;
      for (let j = 0, laid = 0; laid < count && j < count * 20; j++) {
        const x = x0 + fract(0.37 + j * R2X) * w, y = y0 + fract(0.81 + j * R2Y) * h;
        if (x < 0 || x >= 960 || y < 0 || y >= 720 || mantle.role(x, y) !== role) continue;
        put(x, y, true);
        laid++;
      }
    };
    fill(spec.mantle.cloak, CLOAK, CLOAK_FOLDS);
    fill(spec.mantle.smoke, SMOKE, SMOKE_FILL);
    // (beneath each first dab of cloak and smoke, a still one of what lies behind, so none leaves a hole)
    for (let i = 0; i < painted; i++) {
      const role = CL[i];
      if (role !== CLOAK && role !== SMOKE) continue;
      const [r, g, b] = role === SMOKE ? [204, 209, 199] : HY[i] < 496 ? [216, 210, 183] : [184, 167, 67],
        tone = (hash(m, 17) - 0.5) * 12;
      HX[m] = HX[i]; HY[m] = HY[i]; TX[m] = TX[i]; TY[m] = TY[i];
      LN[m] = Math.max(LN[i], 7); SZ[m] = Math.max(SZ[i], 2.1); AL[m] = TUNE.opacity;
      CR[m] = r + tone; CG[m] = g + tone; CB[m] = b + tone;
      A0[m] = 0; A1[m] = 0; KEY[m] = markKey(m); CL[m] = UNDERPAINT;
      m++;
    }
  }
  const rows = { HX, HY, CL, CR, CG, CB, KEY, SZ, LN, TX, TY, AL };
  if (dark) m = dark.bind(m, rows);
  const M = m, FY = 0.6, FF = 1.7;  // (how far the bank has been hurried by drawn wind, px)
  // (opt in: a rainbow and its mist, and a rippling pond: each poses marks already laid)
  const
    // (the rainbow reads TX, TY as the whole stroke, so it is handed them at their full length)
    bow = spec.rainbow
      ? rainbow(spec.rainbow, { ...rows, TX: TX.map((v, i) => v * LN[i]), TY: TY.map((v, i) => v * LN[i]) }, M)
      : null,
    pool = spec.pond && kind === 'leaf' ? pond(spec.pond, rows, M) : null,
    washed = { x: 0, y: 0, r: 0, g: 0, b: 0, dx: 0, dy: 0, size: 1, opacity: 1 },
    rippled = { x: 0, y: 0, dx: 0, dy: 0, bend: 0, opacity: 1, size: 1, light: 0 };
  let gust = 0;
  // (opt in: the bank as moist air, each mark displaced from its drifting home)
  const air = sky && spec.clouds.physics
      ? cloudMotion({ roles: CL, x: HX, y: HY, count: M, config: spec.clouds.physics })
      : null,
    puff = { x: 0, y: 0, turn: 0, opacity: 1, size: 1 }, gale = { vx: 0, vy: 0, strength: 0 };

  // (the cloud layer, for comparing: 'air' the moist model, 'drift' a straight slide, 'solo' the air's
  // cloud marks alone. The air is stepped in all three, so switching never restarts it.)
  let cloudMode = 'air';
  const setCloudMode = mode => {
    if (mode === 'air' || mode === 'drift' || mode === 'solo') cloudMode = mode;
  };

  // (opt in: the one passing gust, and how strongly it blows just now)
  const breeze = spec.breeze ? passingBreeze(spec.breeze) : null;
  let gain = breeze ? clamp(spec.breeze.strength ?? 1, 0, 1.6) : 0;
  const setBreeze = amount => {
    if (breeze && Number.isFinite(amount)) gain = clamp(amount, 0, 1.6);
  };
  // (opt in: the snowy boughs, bound once to the marks already laid)
  const bough = spec.boughs && breeze
    ? boughs(spec.boughs, breeze, { HX, HY, CL, KEY, CR, CG, CB, SZ, LN }, M)
    : null;
  // (opt in: registered behaviours and then the author's own, bound once to the marks already laid;
  // each mark has at most one)
  const made = recipes =>
      recipes.map(({ name, make, config, eligible }) => ({ name, eligible, part: make(config, rows, M) })),
    configured = BEHAVIORS.filter(([name]) => spec[name])
      .map(([name, make]) => ({ name, make, config: spec[name] })),
    entries = made([...configured, ...added]),
    composed = entries.length || modifiers.length || constraints.length
      ? bindParticleBehaviors(M, entries, {
        modifiers: made(modifiers),
        constraints: made(constraints),
        eligible: (i, name) => {
          const c = CL[i];
          if (c === RIVER || bow?.bound[i] || bough?.bound[i]) return false;
          // (roles 13 to 24 are spoken for, save the sky's bed, which the air or a flock may take)
          return !(c >= CLOUD && c <= ANCHOR) || (c === SKYBED && (name === 'atmosphere' || name === 'flock'));
        }
      })
      : null,
    // (owner: 0 for none, else one past the behaviour's place in the list)
    owner = entries.length ? composed.owner : null,
    depth = composed?.depth;
  const env = { gain: 1, breeze: null, drawnAt: null, boat: null },
    owned = { x: 0, y: 0, r: 0, g: 0, b: 0, size: 1, opacity: 1, dx: 0, dy: 0, bend: 0, calm: 0.1 };

  // (a few golden specks near the wheat tips that the gust may carry off: their own marks)
  const CHAFF = breeze && DEPTH && spec.breeze.chaff > 0 ? new Uint8Array(CAP) : null;
  if (CHAFF) {
    const loose = [];
    for (let i = UNDER; i < M; i++)
      if ((CL[i] === GRASS || CL[i] === STILL) && LN[i] < 3 && DEPTH[i] >= 0 && DEPTH[i] < 60 &&
        CR[i] > CB[i] + 40 && CG[i] > CB[i] + 25 && CG[i] > CR[i] * 0.62) loose.push(i);
    loose.sort((a, b) => hash(a, 91) - hash(b, 91));
    for (let j = 0; j < Math.min(loose.length, spec.breeze.chaff); j++) CHAFF[loose[j]] = 1;
  }
  // (opt in: the marks of each large head, bound once to the stalk that carries them)
  const stalks = breeze && DEPTH && spec.stems?.length ? groupedStalks(spec.stems, breeze) : null,
    STEM = stalks ? new Int16Array(CAP) : null, HOLD = stalks ? f32() : null, ALONG = stalks ? f32() : null,
    carried = { x: 0, y: 0 };
  if (stalks)
    for (let i = 0; i < M; i++) {
      // (only what is painted as meadow, below the top of the grass)
      const c = CL[i];
      if (c === ANCHOR || c === SKY || c === SKYBED || c === CLOUD || c === TREE || c === TRUNK || c === HULL ||
        c === CANVAS || DEPTH[i] < 0 || (mantle && c >= CLOAK)) continue;
      const bound = stalks.bind(HX[i], HY[i]);
      if (!bound) continue;
      STEM[i] = bound.stem;
      HOLD[i] = bound.weight * smooth(0, 12, DEPTH[i]);
      ALONG[i] = bound.along;
    }

  // (land and wood hardly stir where the gust is what moves the picture)
  const stillness = c => (breeze && (c === STILL || c === GRASS || c === HILL || c === TRUNK) ? 0.15 : 1);

  // ------------------------------------------------------------ THE ONE FRAME, written over
  const frame = {
    n: 0, places: PLACES, path: new Float32Array(CAP * PLACES * 2),
    keys: new Float32Array(CAP), long: new Float32Array(CAP), now: dots(CAP)
  };
  const { path, keys, long, now } = frame;
  let n = 0, still = false, sceneT = 0;
  // ONE REAL DOT: its head at (x, y), the way it came from (x - dx, y - dy).
  const dab = (x, y, r, g, b, size, opacity, z, dx, dy, key, calm = 1) => {
    if (n >= CAP) return;
    keys[n] = key;
    if (still) dx = dy = 0;
    // (nothing painted is ever quite still: each dab turns a tiny ellipse of its own, by its key;
    // guided water already moves, and must not be shaken over its banks. Its two ends are then
    // laid along the current by the caller.)
    if (CL[n] !== RIVER) {
      const oa = sceneT * (0.8 + 0.65 * key) + key * 628.3, ok = (key * 37) % 1;
      x += calm * (0.6 + 0.35 * ok) * Math.cos(oa);
      y += calm * (0.45 + 0.3 * ok) * Math.sin(oa);
    }
    const hx = (x - 480) / 400, hy = (y - 360) / 400, tx = dx / 400, ty = dy / 400, o = n * 6;
    path[o] = hx - tx;
    path[o + 1] = hy - ty;
    path[o + 2] = hx - tx * 0.5;
    path[o + 3] = hy - ty * 0.5;
    path[o + 4] = hx;
    path[o + 5] = hy;
    long[n] = Math.hypot(tx, ty);
    now.x[n] = hx;
    now.y[n] = hy;
    now.z[n] = z;
    now.r[n] = r < 0 ? 0 : r > 255 ? 255 : r;
    now.g[n] = g < 0 ? 0 : g > 255 ? 255 : g;
    now.b[n] = b < 0 ? 0 : b > 255 ? 255 : b;
    now.size[n] = size;
    now.seen[n] = opacity > 1 ? 1 : opacity > 0 ? opacity : 0;
    now.here[n] = 1;
    now.id[n] = 0;
    n++;
  };

  // (one mark placed by its centre; `bend` px across its chord bows the stroke)
  const centred = (x, y, r, g, b, size, opacity, z, dx, dy, key, calm, bend) => {
    const half = still ? 0 : 0.5, at = n;
    dab(x + dx * half, y + dy * half, r, g, b, size, opacity, z, dx, dy, key, calm);
    const chord = Math.hypot(dx, dy);
    if (still || !bend || !chord || n === at) return;
    // (the quadratic's control goes out by the sagitta and both ends back by it, so the middle of
    // the stroke stays where the dot is)
    const o = at * 6, ox = (-dy / chord) * bend / 400, oy = (dx / chord) * bend / 400,
      mx = path[o + 2], my = path[o + 3];
    path[o] -= ox;
    path[o + 1] -= oy;
    path[o + 2] = mx + ox;
    path[o + 3] = my + oy;
    path[o + 4] -= ox;
    path[o + 5] -= oy;
    now.x[at] = path[o + 4];
    now.y[at] = path[o + 5];
  };

  // ------------------------------------------------------------ THE WIND, cached on a grid
  const W = { vx: 18, vy: 0, strength: 0 },
    gvx = new Float32Array(GW * GH), gvy = new Float32Array(GW * GH), gst = new Float32Array(GW * GH);
  let wx = 0, wy = 0, ws = 0;
  const gridWind = t => {
    for (let j = 0, c = 0; j < GH; j++)
      for (let i = 0; i < GW; i++, c++) {
        wind.sample(i * CELL, j * CELL, t, W);
        gvx[c] = W.vx || 0;
        gvy[c] = W.vy || 0;
        gst[c] = W.strength || 0;
      }
  };
  // (the wind at a place, between the four corners of its cell: left in wx, wy, ws)
  const windAt = (x, y) => {
    const px = clamp(x / CELL, 0, GW - 1.001), py = clamp(y / CELL, 0, GH - 1.001),
      i = px | 0, j = py | 0, u = px - i, v = py - j, c = j * GW + i,
      a = (1 - u) * (1 - v), b = u * (1 - v), d = (1 - u) * v, e = u * v;
    wx = gvx[c] * a + gvx[c + 1] * b + gvx[c + GW] * d + gvx[c + GW + 1] * e;
    wy = gvy[c] * a + gvy[c + 1] * b + gvy[c + GW] * d + gvy[c + GW + 1] * e;
    ws = gst[c] * a + gst[c + 1] * b + gst[c + GW] * d + gst[c + GW + 1] * e;
  };

  // (the drawn wind as the moist air asks for it: one object, written over)
  const galeAt = (x, y) => {
    windAt(x, y);
    gale.vx = wx;
    gale.vy = wy;
    gale.strength = ws;
    return gale;
  };

  // ------------------------------------------------------------ WHAT THE GUST MOVES
  // (the drawn wind's own say at the last place asked: rightward positive, a reversed arrow negative)
  const drawn = () => clamp(ws, 0, 1) * clamp(wx / 60, -1, 1);

  // (a loose speck: up in a small arc and off to the right, fading; then softly home again)
  const flight = { x: 0, y: 0, al: 1 }, AIR = 2.8, BACK = 0.8;
  const chaffFlight = (i, t) => {
    flight.x = 0; flight.y = 0; flight.al = 1;
    const u = breeze.since(HX[i], HY[i], t - (0.9 * hash(i, 93) - 0.2)), much = Math.min(1, gain);
    if (!much || u >= AIR + BACK) return;
    if (u < AIR) {
      const p = u / AIR;
      flight.x = (35 + 35 * hash(i, 95)) * Math.min(1.2, gain) * smooth(0, 1, p);
      flight.y = -(10 + 14 * hash(i, 97)) * much * Math.sin(Math.PI * p);
      flight.al = 1 - much * smooth(0.7, 1, p);
    } else flight.al = 1 - much * (1 - smooth(AIR, AIR + BACK, u));
  };

  // (one mark of an opted-in meadow: a planted blade bends in two parts, the tip after the base;
  // specks and poppy heads ride along; everything else stays where it was painted)
  const meadowMark = (i, t) => {
    let hx = HX[i], hy = HY[i];
    const c = CL[i], k = KEY[i], len = LN[i], fade = smooth(0, 28, DEPTH[i]),
      r = CR[i], g = CG[i], b = CB[i], z = i < UNDER ? 1 : 0.5,
      red = r > 120 && r > g * 1.4,
      // (gold, olive and their shades are stalks too, whatever the colours first called them)
      stalk = c === GRASS || c === HILL || (c === STILL && g > b + 14 && g > r * 0.68);
    let ux = TX[i], uy = TY[i], al = AL[i], low = 0, high = 0;
    if (fade > 0 && (stalk || red)) {
      const patch = 0.5 + 0.5 * Math.sin(hx * 0.021 + 1.7 * Math.sin(hy * 0.017)),
        ph = hx * 0.013 + 1.6 * Math.sin(hx * 0.031 + hy * 0.023),
        ambient = 0.025 * (Math.sin(t * 1.25 + ph) + 0.3 * Math.sin(t * 2.1 + ph * 1.7)) + 0.25 * drawn(),
        lean = gain * (0.46 + 0.1 * patch), lag = 0.18 * patch;
      low = clamp(fade * (lean * breeze.sample(hx, hy, t, lag) + ambient) * 0.65, -0.55, 0.55);
      high = clamp(fade * (lean * breeze.sample(hx, hy, t, lag + 0.3) * 1.08 + ambient), -0.85, 0.85);
    }
    // (a mark held by a stalk goes where the stalk goes, and bends the less on its own)
    if (stalks && HOLD[i] > 0) {
      stalks.shift(STEM[i], HOLD[i], ALONG[i], carried);
      hx += carried.x;
      hy += carried.y;
      low *= 1 - HOLD[i];
      high *= 1 - HOLD[i];
    }
    let x = hx, y = hy;
    if (!red && stalk && len >= 3 && fade > 0) {
      // (rooted at its lower end)
      if (uy > 0) {
        ux = -ux;
        uy = -uy;
      }
      const upright = smooth(0.2, 0.8, -uy), half = len * 0.5,
        a = low * upright, d = high * upright,
        rx = hx - ux * half, ry = hy - uy * half,
        jx = rx + (ux * Math.cos(a) - uy * Math.sin(a)) * half,
        jy = ry + (ux * Math.sin(a) + uy * Math.cos(a)) * half,
        ex = jx + (ux * Math.cos(d) - uy * Math.sin(d)) * half,
        ey = jy + (ux * Math.sin(d) + uy * Math.cos(d)) * half;
      if (still) {
        dab(jx, jy, r, g, b, SZ[i], al, z, 0, 0, k, 0.1);
        return;
      }
      dab(ex, ey, r, g, b, SZ[i], al, z, ex - rx, ey - ry, k, 0.1);
      const o = (n - 1) * 6;
      path[o + 2] = path[o + 4] + (jx - ex) / 400;
      path[o + 3] = path[o + 5] + (jy - ey) / 400;
      long[n - 1] = len / 400;
      return;
    }
    x += 10 * Math.sin(high);
    y += 10 * (1 - Math.cos(high));
    if (CHAFF && CHAFF[i]) {
      chaffFlight(i, t);
      x += flight.x;
      y += flight.y;
      al *= flight.al;
    }
    const dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
    dab(x + dx * half, y + dy * half, r, g, b, SZ[i], al, z, dx, dy, k, 0.1);
  };

  // (where drawn wind is asked for the boat: the middle of its sails' corners)
  const corners = spec.sailboat?.cloth?.flat() ?? [],
    [sailX, sailY] = corners.length
      ? corners.reduce(([sx, sy], [x, y]) => [sx + x / corners.length, sy + y / corners.length], [0, 0])
      : spec.sailboat?.pivot ?? [0, 0],
    posed = { x: 0, y: 0 };

  // (the drawn wind's say at a place)
  const drawnAt = (x, y) => {
    windAt(x, y);
    return drawn();
  };
  // (one mark of a bough or of the mantle, where its pose has it: placed by its centre, turned, faded)
  const carry = i => {
    const co = Math.cos(posed.turn), si = Math.sin(posed.turn),
      dx = (TX[i] * co - TY[i] * si) * LN[i], dy = (TX[i] * si + TY[i] * co) * LN[i], half = still ? 0 : 0.5;
    dab(posed.x + dx * half, posed.y + dy * half, CR[i], CG[i], CB[i], SZ[i], AL[i] * posed.opacity,
      i < UNDER ? 1 : 0.5, dx, dy, KEY[i], 0.12);
  };

  // ------------------------------------------------------------ THE PAINTING AT A TIME (seconds)
  function at(t, dotsOnly = false) {
    wind.step(t);
    gridWind(t);
    n = 0;
    still = !!dotsOnly;
    sceneT = t;
    if (boat) {
      windAt(sailX, sailY);
      boat.begin(t, breeze, gain, drawn());
    }
    if (bird) {
      windAt(spec.gull.shoulder[0], spec.gull.shoulder[1]);
      bird.begin(t, drawn());
    }
    // (time run backwards forgets the hurrying; a long gap counts as one short step)
    if (extra && t < lastT) extra.fill(0);
    const dt = lastT === null ? 0 : clamp(t - lastT, 0, 0.1);
    let drift = 0;
    if (sky) {
      if (t < lastT) gust = 0;
      // (one nudge for the whole bank, so it stays one bank; never backwards. Moist air is instead
      // pushed only where the wind was drawn, inside its own solver)
      let push = 0;
      if (!air) for (let c = 0; c < GW * 10; c++) push += gst[c];
      gust += dt * sky.speed * 0.6 * clamp((push / (GW * 10)) * 4, 0, 1);
      drift = sky.speed * t + gust;
      air?.begin(t, drift, breeze, gain, gst.some(s => s > 0) ? galeAt : null);
    }
    lastT = t;
    stalks?.begin(t, gain, drawnAt);
    bough?.begin(t, gain, drawnAt);
    mantle?.begin(t, breeze, gain, drawnAt);
    // (the mist has a life of its own: no wind config gives the standard motion, calm only quiets it)
    bow?.begin(t, breeze, breeze ? 0.45 + 0.55 * gain : 1, drawnAt);
    pool?.begin(t);
    if (composed) {
      env.gain = breeze ? gain : 1;
      env.breeze = breeze;
      env.drawnAt = drawnAt;
      env.boat = boat;
      composed.begin(t, env);
    }
    const la = TUNE.leafTilt * Math.sin(t * 0.5), lc = Math.cos(la), ls = Math.sin(la),
      bob = TUNE.leafBob * Math.sin(t * 0.8), ripple = leafR * 2.6;
    for (let i = 0; i < M; i++) {
      // (a mark owned by a behaviour is wholly its own: nothing else moves it)
      if (owner?.[i]) {
        owned.x = HX[i]; owned.y = HY[i]; owned.r = CR[i]; owned.g = CG[i]; owned.b = CB[i];
        owned.size = SZ[i]; owned.opacity = AL[i]; owned.dx = TX[i] * LN[i]; owned.dy = TY[i] * LN[i];
        owned.bend = 0; owned.calm = 0.1;
        composed.pose(i, owned);
        centred(owned.x, owned.y, owned.r, owned.g, owned.b, owned.size, owned.opacity, i < UNDER ? 1 : 0.5,
          owned.dx, owned.dy, KEY[i], owned.calm, owned.bend);
        continue;
      }
      // (a mark of the rainbow is wholly the rainbow's: placed by its centre, in its own colour)
      if (bow?.bound[i]) {
        bow.pose(i, washed);
        const half = still ? 0 : 0.5;
        dab(washed.x + washed.dx * half, washed.y + washed.dy * half, washed.r, washed.g, washed.b,
          SZ[i] * washed.size, AL[i] * washed.opacity, i < UNDER ? 1 : 0.5, washed.dx, washed.dy, KEY[i], 0.13);
        continue;
      }
      // (a building, and the rest of a rainbow's sky, stay where painted)
      if (CL[i] === ANCHOR || (bow && CL[i] === SKY)) {
        const dx = TX[i] * LN[i], dy = TY[i] * LN[i], half = still ? 0 : 0.5;
        dab(HX[i] + dx * half, HY[i] + dy * half, CR[i], CG[i], CB[i], SZ[i], AL[i], i < UNDER ? 1 : 0.5,
          dx, dy, KEY[i], CL[i] === ANCHOR ? 0.06 : 0.2);
        continue;
      }
      if (dark?.owns(CL[i])) {
        dark.pose(i, t, rows, mark);
        const half = still ? 0 : 0.5;
        dab(mark.x + mark.dx * half, mark.y + mark.dy * half, mark.r, mark.g, mark.b, mark.size, mark.al,
          // (the paint added past the frame is underpainting too)
          i < UNDER || (CL[i] === SPIRAL && i >= UNDER + FINE) ? 1 : 0.5, mark.dx, mark.dy, KEY[i],
          mark.calm);
        continue;
      }
      if (pool && CL[i] === WATER) {
        rippled.bend = 0;
        rippled.light = 0;
        pool.pose(i, rippled);
        const { x, y, dx, dy, light } = rippled;
        centred(x, y, CR[i] + light, CG[i] + light, CB[i] + light * 0.5, SZ[i] * rippled.size,
          AL[i] * rippled.opacity, i < UNDER ? 1 : 0.5, dx, dy, KEY[i], 0.08, rippled.bend);
        continue;
      }
      if (bough?.bound[i]) {
        bough.pose(i, posed);
        carry(i);
        continue;
      }
      if (mantle && CL[i] >= CLOAK) {
        if (CL[i] === UNDERPAINT) {
          // (what lies behind stays put)
          posed.x = HX[i]; posed.y = HY[i]; posed.turn = 0; posed.opacity = 1;
        } else mantle.pose(CL[i], HX[i], HY[i], posed);
        carry(i);
        if (CL[i] === UNDERPAINT) now.z[n - 1] = 1.5;
        continue;
      }
      const c = CL[i], k = KEY[i], hx = HX[i], hy = HY[i], a0 = A0[i], a1 = A1[i], len = LN[i];
      let x = hx, y = hy, ux = TX[i], uy = TY[i], size = SZ[i], al = AL[i], bend = 0;
      // (the sky's own marks come before every other motion; placed by their centres)
      if (c === CLOUD || c === SKYBED) {
        const moving = c === CLOUD;
        if (moving && air && cloudMode === 'drift') {
          // (the same marks at the same speed, with nothing of their own)
          x = sky.wrap(hx + drift);
          al *= smooth(-4, 1, sky.line(x) - y);
        } else if (moving && air) {
          air.pose(i, puff);
          // (wrapped after its local motion, then passed behind the skyline)
          x = sky.wrap(hx + drift + puff.x);
          y += puff.y;
          al *= puff.opacity * smooth(-4, 1, sky.line(x) - y);
          size *= puff.size;
          const co = Math.cos(puff.turn), si = Math.sin(puff.turn), vx = ux;
          ux = vx * co - uy * si;
          uy = vx * si + uy * co;
        } else if (moving) {
          // (a slow billow shared by neighbours, the same across the bank's wrap)
          const ph = (a0 / PERIOD) * 2 * Math.PI;
          x = sky.wrap(a0 + drift) + sky.roll * 1.8 * Math.sin(3 * ph + hy * 0.017 + t * 0.23);
          y += sky.roll * 1.4 * Math.sin(2 * ph - hy * 0.013 + t * 0.19);
          // (and it passes behind the skyline)
          al *= smooth(-4, 1, sky.line(x) - y);
          if (breeze) {
            // (caught where it is now; never so far that easing back would turn it leftward)
            const caught = breeze.sample(x, hy, t);
            x += Math.min(6 * gain, 0.8 * Math.max(0, sky.speed)) * caught;
            y -= 2 * gain * caught;
          }
        }
        const dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
        dab(x + dx * half, y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, dx, dy, k,
          moving ? 0.18 : 0.08);
        continue;
      }
      // (the boat moves only as one boat: no wind push or stream of the place reaches it)
      if (c === HULL || c === CANVAS) {
        boat.pose(c, hx, hy, posed);
        const dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
        dab(posed.x + dx * half, posed.y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5,
          dx, dy, k, 0.2);
        continue;
      }
      // (the gull moves only by its own bones; placed by their centres, so dots and strokes agree)
      if (c === BODY || c === WING || c === FAR_WING) {
        posed.x = hx; posed.y = hy; posed.turn = 0;
        bird.pose(c, hx, hy, posed);
        const co = Math.cos(posed.turn), si = Math.sin(posed.turn),
          dx = (ux * co - uy * si) * len, dy = (ux * si + uy * co) * len, half = still ? 0 : 0.5;
        dab(posed.x + dx * half, posed.y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5,
          dx, dy, k, 0.14);
        continue;
      }
      // (where the air or the surf is told, what neither has taken stays as painted: no runs, no
      // fading and reborn marks, no skittering lights to shimmer over sky or land)
      if ((spec.atmosphere || spec.surf) && ((c === SKY && !sky) || c === WATER || c === GLOW)) {
        const dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
        if (boat && c === WATER && hy >= lineY) y += boat.swell(x, y);
        dab(x + dx * half, y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, dx, dy, k, 0.12);
        continue;
      }
      windAt(hx, hy);
      // (with a grass contour the land never rolls: it stays painted where it is, and only the
      // near blades and poppies stir. Marks are placed by their centres, so dots and strokes agree.)
      if (DEPTH && c !== SKY && !((breeze || kind !== 'grass') && (c === TREE || c === TRUNK)) &&
        (c === GRASS || c === HILL || hy >= lineY || DEPTH[i] >= 0)) {
        if (breeze) {
          meadowMark(i, t);
          continue;
        }
        let dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
        const fade = smooth(0, 70, DEPTH[i]), red = CR[i] > 120 && CR[i] > CG[i] * 1.4;
        if (fade > 0 && (c === GRASS || c === HILL)) {
          // (patches of their own strength and phase; near neighbours, heads too, lean together)
          const patch = 0.5 + 0.5 * Math.sin(hx * 0.021 + 1.7 * Math.sin(hy * 0.017)),
            ph = hx * 0.013 + 1.6 * Math.sin(hx * 0.031 + hy * 0.023),
            sway = fade * ((0.7 + 1.3 * patch) * (Math.sin(t * 1.25 + ph) + 0.3 * Math.sin(t * 2.1 + ph * 1.7)) +
              1.8 * clamp(ws, 0, 1) * clamp(wx / 60, -1, 1));
          if (red) x += 0.7 * sway;
          else if (i >= UNDER && len >= 3) {
            // (a blade: rooted at its lower end, turned about it, never stretched)
            if (uy > 0) {
              ux = -ux;
              uy = -uy;
            }
            const turn = clamp((sway * smooth(0.2, 0.8, -uy)) / len, -0.45, 0.45),
              co = Math.cos(turn), si = Math.sin(turn),
              rx = hx - ux * len * 0.5, ry = hy - uy * len * 0.5;
            dx = (ux * co - uy * si) * len;
            dy = (ux * si + uy * co) * len;
            x = rx + dx * 0.5;
            y = ry + dy * 0.5;
          }
        }
        dab(x + dx * half, y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, dx, dy, k, 0.2);
        continue;
      }
      if (c === RIVER) {
        const f = TX[i];
        extra[i] += dt * TY[i] * 0.5 * clamp(ws, 0, 1);
        // (arc grows as time goes: downstream, from the far hills to the foreground, toward larger y;
        // a run fades out before it begins again, each at its own moment)
        // (the gust swells a mark on along its own lane, by less than it would take to stall it)
        // (patches quicken and slacken as one: an offset in the mark's own travel, so its phase never
        // jumps; `quick` is how fast that offset is changing, and lengthens or shortens the dab)
        const home = river.arc(river.lane(f), hy), surge = flowSurge(home, f, t),
          quick = (flowSurge(home, f, t + 0.05) - flowSurge(home, f, t - 0.05)) * 10,
          ph = fract((t * TY[i] + TY[i] * surge + extra[i]) / a1 + PH[i]),
          s = a0 + a1 * ph + (breeze ? Math.min(8 * gain, 0.7 * TY[i]) * breeze.sample(hx, hy, t) : 0);
        al *= smooth(0, 0.13, ph) * smooth(0, 0.13, 1 - ph);
        if (GLINT[i]) al *= 0.92 + 0.08 * Math.sin(t * 1.4 + k * 50);
        river.current(f, s, t, mid3);
        const near = clamp((mid3.y - river.y0) / (Math.min(720, river.y1) - river.y0 || 1), 0, 1);
        if (i >= UNDER) size *= 0.84 + 0.28 * near;
        dab(mid3.x, mid3.y, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, 0, 0, k);
        if (!still) {
          // (longer near and in quicker water, stretching and easing with its patch; its ends are
          // taken along the river itself, so the dab bends where the river does)
          const half = len * 0.5 * (0.65 + 0.65 * near) * (0.88 + TY[i] / 240) * (1 + 0.45 * quick),
            o = (n - 1) * 6;
          river.current(f, s - half, t, tail);
          river.current(f, s + half, t, head);
          // (where the two halves would fold into a hook, draw both ends in along the same way,
          // smoothly, until it is only a dab; looked at twice, as the nearer ends may fold still)
          for (let pass = 0, reachOf = half; pass < 2; pass++) {
            const ax = mid3.x - tail.x, ay = mid3.y - tail.y, bx = head.x - mid3.x, by = head.y - mid3.y,
              d = Math.hypot(ax, ay) * Math.hypot(bx, by),
              fold = d > 1e-9 ? smooth(0.8, 0.3, (ax * bx + ay * by) / d) : 0;
            if (!fold) break;
            reachOf *= 1 - 0.8 * fold;
            river.current(f, s - reachOf, t, tail);
            river.current(f, s + reachOf, t, head);
          }
          path[o] = (tail.x - 480) / 400;
          path[o + 1] = (tail.y - 360) / 400;
          path[o + 4] = (head.x - 480) / 400;
          path[o + 5] = (head.y - 360) / 400;
          now.x[n - 1] = path[o + 4];
          now.y[n - 1] = path[o + 5];
          long[n - 1] = (Math.hypot(mid3.x - tail.x, mid3.y - tail.y) +
            Math.hypot(head.x - mid3.x, head.y - mid3.y)) / 400;
        }
        continue;
      }
      if (c >= TREE) {
        // (guided marks are placed by their centres, so dots and strokes agree)
        if (c === TREE && breeze) {
          // (clumps give to the gust a little late, the lower ones least; at rest they barely stir)
          const caught = breeze.sample(hx, hy, t, 0.3 + 0.15 * Math.sin(a0)),
            sway = gain * Math.min(6, a1 * 1.15) * caught + a1 * 0.7 * drawn(),
            idle = Math.sin(t * 1.15 + a0), tr = 0.22 * Math.sin(t * (2 + k) + k * 97);
          x += sway + a1 * 0.1 * idle + tr;
          y += Math.abs(sway) * 0.2 + tr * 0.6;
          ux += 0.025 * sway + 0.03 * idle;
        } else if (c === TREE) {
          // (a shared sway, a travelling gust now and then, and each leaf's own quick tremble)
          const gust = clamp(Math.max(0, Math.sin(t * 0.45 - hx * 0.006)) ** 8 + ws, 0, 1),
            tr = 0.7 * Math.sin(t * (5 + 3 * k) + k * 97);
          x += a1 * (0.62 * Math.sin(t * 1.15 + a0) + 0.38 * gust) + tr;
          y += a1 * 0.3 * Math.sin(t * 0.9 + a0 * 1.3) + tr * 0.6;
          ux += 0.15 * Math.sin(t * 1.15 + a0);
        }
        const dx = ux * len, dy = uy * len, half = still ? 0 : 0.5;
        dab(x + dx * half, y + dy * half, CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, dx, dy, k,
          stillness(c));
        continue;
      }
      if (c === WATER || c === SKY) {
        // (run along the stream within what it is, fading in and out, each at its own moment)
        const span = a1 - a0, runs = span > TUNE.minSpan;
        if (runs) {
          const ph = fract((t * FLOW[c]) / span + k * 9.7), s = a0 + ph * span;
          x += ux * s;
          y += uy * s;
          al *= Math.min(1, 6 * ph * (1 - ph));
        }
        if (c === WATER) {
          // (waves travel down the stream: the dab rides across it and lies along the slope)
          const wp = (x * ux + y * uy) * 0.045 + (x * uy - y * ux) * 0.013 - t * 1.5,
            wv = TUNE.wave * Math.sin(wp), sl = 0.22 * Math.cos(wp), nx = ux - uy * sl;
          x -= uy * wv;
          y += ux * wv;
          uy += ux * sl;
          ux = nx;
          if (leafR) {
            // (rings going out from the floating leaf)
            const rx = x - lcx, ry = y - lcy - bob, d = Math.hypot(rx, ry) || 1;
            if (d < ripple) {
              const rp = (2.4 * (1 - d / ripple) * Math.sin(d * 0.11 - t * 2.2)) / d;
              x += rx * rp;
              y += ry * rp;
            }
          }
        } else {
          // (cloud dabs roll about their neighbours on a slow ellipse, and lie the way they go)
          const ea = t * 0.45 + hx * 0.012 + hy * 0.02 + k * 1.2,
            er = (runs ? 5 : 1.8) * (0.6 + 0.4 * Math.sin(t * 0.13 + hx * 0.005 + k * 6.283)),
            ec = Math.cos(ea), es = Math.sin(ea),
            vx = FLOW[SKY] - er * 0.45 * es, vy = er * 0.27 * ec, vl = Math.hypot(vx, vy) || 1;
          x += er * ec;
          y += er * 0.6 * es;
          ux = vx / vl;
          uy = vy / vl;
        }
      } else if (c === GRASS || c === HILL) {
        // (the land rolls slowly; a blade keeps its root and bends its tip to the travelling wind)
        const roll = layered || breeze ? 0 :Math.sin(hx * 0.006 + hy * 0.009 - t * 0.5), grass = c === GRASS;
        x += (grass ? 1.4 : 1.1) * roll;
        y += (grass ? 3.5 : 2.6) * roll;
        if (grass)
          bend = a1 * (4 * Math.sin(a0 - t * 1.1) * (0.55 + 0.45 * Math.sin(hx * 0.004 + hy * 0.003 - t * 0.27)) +
            (wx - TUNE.breeze) * 0.25 + wx * ws * 0.12);
        if (breeze) bend *= 0.15;
      } else if (c === CROWN && breeze) {
        // (the canopy takes the gust as one, neighbours a moment apart; each leaf keeps a small life)
        const ea = t * (1 + 0.8 * k) + a0, er = a1 * 0.3,
          s = 5 * gain * breeze.sample(hx, hy, t, 0.3 + 0.15 * Math.sin(hx * 0.02 + hy * 0.015));
        x += s + er * Math.cos(ea);
        y += s * 0.25 + er * 0.7 * Math.sin(ea);
        ux += 0.08 * Math.sin(ea) + 0.02 * s;
      } else if (c === CROWN) {
        // (leafage rustles in tiny eddies, each clump its own, and sways a little as one)
        const ea = t * (1 + 0.8 * k) + a0, er = a1 * (1 + 0.6 * Math.sin(t * 0.31 + a0));
        x += er * Math.cos(ea) + 1.5 * Math.sin(t * 0.7 + hx * 0.01 + hy * 0.013);
        y += er * 0.7 * Math.sin(ea);
        ux += 0.25 * Math.sin(ea);
      } else if (c === GLOW) {
        const pu = 0.5 + 0.5 * Math.sin(t * (1 + 2 * k) + k * 50);
        al *= 0.55 + 0.45 * pu;
        size *= 0.85 + 0.4 * pu;
        x += 1.5 * Math.sin(t * 0.6 + k * 30);
        y += 1.5 * Math.cos(t * 0.5 + k * 40);
      } else if (c === LEAF) {
        // (the one leaf, afloat: tilting and bobbing whole)
        const rx = hx - lcx, ry = hy - lcy;
        x = lcx + rx * lc - ry * ls;
        y = lcy + rx * ls + ry * lc + bob;
      } else if (c === FLOATER) {
        const a = a1 + t * ux, dir = ux < 0 ? -1 : 1, vy = FY * FF * Math.cos(a * FF),
          vx = -Math.sin(a), vl = Math.hypot(vx, vy) || 1;
        x = hx + a0 * Math.cos(a);
        y = hy + a0 * FY * Math.sin(a * FF);
        al *= 0.45 + 0.55 * Math.sin(t * (0.8 + 2 * k) + k * 50) ** 2;
        ux = (dir * vx) / vl;
        uy = (dir * vy) / vl;
      }
      // (the water, its still foam too, rises and falls with what floats on it: up and down only)
      if (boat && hy >= lineY && (c === WATER || c === STILL)) y += boat.swell(x, y);
      // (drawn wind carries every dab a little and combs its stroke; the tail keeps its place)
      const push = layered && (c === GRASS || c === HILL) ? 0 : ws * PUSH[c], dx = ux * len + bend + wx * ws * TUNE.comb,
        dy = uy * len + wy * ws * TUNE.comb;
      dab(
        x + wx * push + dx - ux * len * 0.5, y + wy * push + dy - uy * len * 0.5,
        CR[i], CG[i], CB[i], size, al, i < UNDER ? 1 : 0.5, dx, dy, k, bird && c === STILL ? 0.25 : stillness(c)
      );
    }
    // (every mark lays one dab, in order; each frame writes `seen` anew, so nothing needs restoring)
    if (air && cloudMode === 'solo')
      for (let i = 0; i < n; i++) if (CL[i] !== CLOUD) now.seen[i] = 0;
    frame.n = n;
    return frame;
  }

  // (the flock's birds, only those wholly its own)
  const flockAt = entries.findIndex(b => b.name === 'flock'),
    flockGroups = entries[flockAt]?.part.groups?.filter(g => g.every(i => owner[i] === flockAt + 1));

  // (roles and homes: what each mark of the frame is, and where it was settled)
  return {
    ...(flockGroups && { flockGroups }),
    frame: at, setStrokes: list => wind.setStrokes(list), setBreeze, setCloudMode, wind, ground,
    roles: CL.subarray(0, M), homes: { x: HX.subarray(0, M), y: HY.subarray(0, M) },
    // (only where behaviours are configured: which marks they own, and any depths they ask for)
    ...(owner && { owner, behaviorNames: composed.names }), ...(depth && { depth })
  };
}
