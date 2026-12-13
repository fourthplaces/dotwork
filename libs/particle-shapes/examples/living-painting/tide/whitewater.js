// Rockfall's water: one analytic current (carry.js) painted as rough gouache.
// prepare(t) samples and colours everything once; back(put) and front(put) paint the two
// sides of the rocks. A stroke's place in the painting order comes only from what its particle
// is (layer, height up the face, index), never from where it is now, so strokes cannot flip.
// The Breakers (a flume profile) is the one exception: its barrel overlaps itself, so it also
// paints in coarse depth slices, each particle crossing a slice edge at its own place.
import { current } from './carry.js';

const COUNT = 36000, CAP = 54000;
// Painter's layers: trails, broad water, detail, lit foam, fine spray.
const TRAIL = 0, BROAD = 1, DETAIL = 2, LIGHT = 3, FINE = 4, LAYERS = 5, BANDS = 8;
// Depth slices of the profile painting.
const SLICES = 18, SLICE = 44;

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);

function lattice(x, y) {
  let h = Math.imul(x | 0, 0x27d4eb2d) ^ Math.imul((y | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
}

function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = smooth(0, 1, x - i), fy = smooth(0, 1, y - j);
  return mix(
    mix(lattice(i, j), lattice(i + 1, j), fx),
    mix(lattice(i, j + 1), lattice(i + 1, j + 1), fx),
    fy,
  );
}

function ramp(stops, q, out) {
  const p = clamp(q) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(p));
  const f = p - i;
  for (let c = 0; c < 3; c++) out[c] = mix(stops[i][c], stops[i + 1][c], f);
  return out;
}

// The same water as breaker.js: deep green teal up to transmitted jade and olive.
const WATER = [
  [18, 61, 74], [21, 72, 84], [33, 100, 105], [51, 118, 123], [88, 142, 118], [164, 180, 104],
];
const OCEAN = [48, 106, 107];
const FOAM = [
  [82, 113, 144], [124, 154, 168], [190, 197, 190], [246, 218, 196], [255, 236, 206], [255, 250, 228],
];
const PEACH = [255, 206, 170];
const SILVER = [211, 225, 224];
const HOLLOW = [13, 58, 72];
const JADE = [134, 166, 96];
const IVORY = [255, 244, 218];
// The Breakers' shadow just under the rolling edge.
const UNDERCUT = [12, 70, 80];

// Contours read off the Breakers illustration (960x720): for x, the y of the crest's
// skyline, of the underside of its foam, and of the foot of the dark face.
const CONTOURS = [
  [0, 248, 322, 392], [75, 232, 322, 392], [150, 210, 285, 390], [225, 202, 278, 384],
  [285, 158, 225, 375], [345, 98, 188, 363], [405, 90, 158, 352], [480, 82, 158, 352],
  [540, 60, 150, 358], [600, 52, 180, 368], [645, 90, 225, 372], [690, 165, 240, 375],
  [750, 210, 262, 375], [840, 232, 278, 368], [959, 270, 300, 360],
];

// Reads the illustration at a particle's own material place, so its colour never shimmers.
// `v` runs from the foot (0) through the underside of the foam (0.8) to the skyline (1).
function pigment(art, u, v, key, out) {
  const px = clamp(u + (noise(u / 17, v * 13) - 0.5) * 16 + (fract(key * 91.7) - 0.5) * 6, 0, 959);
  let i = 0;
  while (i < CONTOURS.length - 2 && px > CONTOURS[i + 1][0]) i++;
  const a = CONTOURS[i], b = CONTOURS[i + 1];
  const q = clamp((px - a[0]) / (b[0] - a[0]));
  const top = mix(a[1], b[1], q) + 8, lip = mix(a[2], b[2], q), foot = mix(a[3], b[3], q);
  const y = v >= 0.8
    ? mix(lip, top, clamp((v - 0.8) / 0.2))
    : v >= 0.57
      ? mix(mix(lip, foot, 0.26), lip, (v - 0.57) / 0.23)
      : v >= 0.36
        ? mix(mix(lip, foot, 0.58), mix(lip, foot, 0.26), (v - 0.36) / 0.21)
        : mix(foot + 24, mix(lip, foot, 0.58), v / 0.36);
  const py = clamp(y + (noise(u / 13 + 5, v * 17) - 0.5) * 12 + (fract(key * 57.3) - 0.5) * 6, 0, 719);
  const at = (Math.round(py) * 960 + Math.round(px)) * 4;
  const r = art[at], g = art[at + 1], bl = art[at + 2];
  // Never carry the salmon sky into the water.
  if (r > 190 && r - bl > 55 && r - g > 35) {
    out[0] = IVORY[0]; out[1] = IVORY[1]; out[2] = IVORY[2];
  } else {
    out[0] = r; out[1] = g; out[2] = bl;
  }
  return out;
}

export function whitewater(profile = null, art = null) {
  const flow = current(COUNT, profile);
  const total = Math.min(COUNT, flow.count ?? COUNT);
  const s = {}, past = {};
  const slices = profile ? SLICES : 1;
  const side = slices * LAYERS * BANDS;
  const buckets = 2 * side;

  const X = new Float32Array(CAP), Y = new Float32Array(CAP);
  const DX = new Float32Array(CAP), DY = new Float32Array(CAP);
  const SIZE = new Float32Array(CAP), ALPHA = new Float32Array(CAP), KEY = new Float32Array(CAP);
  const R = new Float32Array(CAP), G = new Float32Array(CAP), B = new Float32Array(CAP);
  const Z = new Float32Array(CAP);
  const next = new Int32Array(CAP);
  const head = new Int32Array(buckets), tail = new Int32Array(buckets);
  const water = [0, 0, 0], froth = [0, 0, 0], tone = [0, 0, 0], paintwork = [0, 0, 0];
  // `depth` is the slice and `far` the model depth of the parent being painted.
  let n = 0, depth = 0, far = 0;

  // Carried and free water sits before or behind the rocks by where it is.
  const before = (p) => (!profile || (p.hit > 0 && p.since > 0)
    ? p.front
    : p.z > 558 || (p.h > 65 && p.z > 470));

  function add(front, layer, band, x, y, ux, uy, length, size, rgb, alpha, key) {
    if (n >= CAP || !(alpha > 0.012)) return;
    const norm = Math.hypot(ux, uy) || 1;
    X[n] = x; Y[n] = y;
    DX[n] = (ux / norm) * length; DY[n] = (uy / norm) * length;
    SIZE[n] = size; ALPHA[n] = Math.min(1, alpha); KEY[n] = key;
    R[n] = rgb[0]; G[n] = rgb[1]; B[n] = rgb[2];
    Z[n] = far;
    next[n] = -1;
    const slot = (((front ? 1 : 0) * slices + depth) * LAYERS + layer) * BANDS + band;
    if (head[slot] < 0) head[slot] = n;
    else next[tail[slot]] = n;
    tail[slot] = n++;
  }

  function prepare(t, controls) {
    n = 0;
    head.fill(-1);
    const foamControl = clamp(controls?.foam ?? 1, 0.3, 1.4);
    const body = 0.82 + 0.18 * foamControl;

    for (let i = 0; i < total; i++) {
      flow.sample(i, t, controls, s);
      if (!(s.alpha > 0.012)) continue;
      const { key, u, v, foam, alpha, kind, age } = s;
      const front = before(s);
      far = s.z;
      const k1 = fract(key * 7.31 + 0.13), k2 = fract(key * 19.77 + 0.41);
      const k3 = fract(key * 43.13 + 0.77), k4 = fract(key * 71.9 + 0.29);
      if (profile) depth = Math.floor(clamp((s.z + (k4 - 0.5) * SLICE) / SLICE, 0, SLICES - 1));
      const band = Math.min(BANDS - 1, Math.floor(clamp(v) * BANDS));
      const jet = clamp(s.jet);
      let x = s.x, y = s.z - s.h;
      const vx = s.vx, vy = s.vz - s.vh;
      const speed = Math.hypot(vx, vy);
      const high = smooth(25, 150, s.h);
      const thrown = jet * smooth(70, 230, speed);
      const flight = clamp(age - s.release, 0, 1.6);
      const struck = s.hit > 0 && s.since > 0;
      // 1 while the water is still the standing face, easing off after the throw.
      const carried = struck ? 0 : 1 - smooth(0, 0.7, age - s.release);
      const lipZone = smooth(0.82, 0.93, v);
      // Low water some time after the throw: drainage, then the thin wash on the beach.
      const low = (1 - smooth(8, 45, s.h)) * (1 - carried);
      const landed = low * smooth(0.5, 1.7, age - s.release);
      const beach = smooth(-75, 20, s.z - (720 - 0.16 * x)) * low;
      const wash = Math.max(beach, 0.7 * landed);
      // The heavy root of a plume, where it leaves the rock.
      const foot = struck ? (1 - smooth(18, 75, s.h)) * (1 - smooth(0.45, 1.3, s.since)) : 0;
      // On the face only the lip carries foam, in thin streaks that run with the water.
      // The Breakers' light gathers in rounded gusts rather than slanting streaks.
      const streak = profile
        ? smooth(0.44, 0.7, noise(u / 29 + 2.2 * noise(u / 67, v * 7), v * 11 + age * 0.4))
        : smooth(0.56, 0.76, noise(u / 41 + v * 4, v * 34 - u / 57 + age * 0.4));
      const aerated = smooth(0.08, 0.68, foam) * mix(1, lipZone * (0.2 + 0.8 * streak), carried);

      // Clumps live in material coordinates, so light and shadow travel with the water.
      // The second reading, toward the upper right, shades each lobe's far side.
      const cu = u / 27 + 1.7 * noise(u / 71, v * 4), cv = v * 8.5 + age * 0.55;
      const lump = noise(cu, cv);
      const relief = lump - noise(cu + 0.48, cv + 0.62);
      const grain = noise(u / 8.5, v * 29 + age * 1.3);
      const wide = noise(u / 83, v * 3.2);

      // Before the throw the face heaves in cohesive lumps rather than loose grains.
      const heave = carried * smooth(0.18, 0.7, v);
      x += (lump - 0.5) * 9 * heave;
      y += relief * 13 * heave;
      // A ragged, soft root so the wave grows out of the sea.
      const root = (1 - smooth(0, 0.3, v)) * carried;
      y += root * (noise(u / 37, 7.5) * 24 - 4 + (k3 - 0.5) * 12);

      // Striations slanting along the form, shadow under the curl, jade and olive light above.
      const fibre = noise((u + 70 * v * v) / 14, v * 2.2) - 0.5;
      const under = smooth(0.8, 0.98, v) * (0.55 + 0.45 * noise(u / 38, 3.5));
      const hollow = Math.exp(-(((v - (profile ? 0.475 : 0.68)) / 0.13) ** 2));
      ramp(WATER, 0.2 + 0.16 * v + fibre * 0.55 + (wide - 0.5) * 0.42 + (grain - 0.5) * 0.16
        + relief * 0.3 * heave - 0.26 * hollow * carried + 0.56 * under
        - 0.2 * foot + (k2 - 0.5) * 0.12, water);
      const toe = (1 - smooth(0, 0.28, v)) * carried;
      for (let c = 0; c < 3; c++) water[c] = mix(water[c], OCEAN[c], toe);
      // Creamy where the clump faces the sun, blue-gray at the base and in the hollows.
      const base = (1 - smooth(0.04, 0.42, v)) * (1 - high);
      ramp(FOAM, 0.62 + relief * 1.05 + (lump - 0.5) * 0.42 + (grain - 0.5) * 0.32
        + 0.14 * high + (k3 - 0.5) * 0.18 - 0.3 * base, froth);
      const blush = smooth(0.48, 0.78, noise(u / 47 + 9, v * 5)) * smooth(0, 0.2, relief + 0.08);
      for (let c = 0; c < 3; c++) froth[c] = mix(froth[c], PEACH[c], blush * 0.52);
      // Broken water is mostly blue-green; ivory gathers only in clumped lace.
      const broken = 1 - carried;
      const patch = smooth(0.42, 0.66, noise(u / 23 + age * 0.35, v * 10 + noise(u / 57, v * 3)));
      const lace = mix(1, patch, broken * (0.45 + 0.55 * Math.max(low, struck ? 0.6 : 0)));
      const cream = aerated * mix(1, 0.14 + 0.74 * lace, broken) * (1 - 0.55 * foot);
      for (let c = 0; c < 3; c++) tone[c] = mix(water[c], froth[c], cream);

      // The illustration's own paint, its deep hollow, gold-green edge and cream billows.
      let billow = 0, form = 0;
      if (profile) {
        form = struck ? 0 : 1 - smooth(0.15, 1.3, age - s.release);
        // A thin, torn cream edge: broad swells and small bites along the wave, open between gusts.
        const edge = 0.83 + (noise(u / 61, 4.5) - 0.5) * 0.17 + (noise(u / 21, 8.2) - 0.5) * 0.11
          + (noise(u / 9, v * 23) - 0.5) * 0.07;
        const gust = smooth(0.32, 0.68,
          noise(u / 43 + 1.8 * noise(u / 27, v * 8), v * 9 + age * 0.3));
        billow = smooth(edge - 0.035, edge + 0.05, v) * smooth(-2.4, -0.7, age)
          * mix(0.28, 1, Math.max(gust, 0.7 * smooth(0.95, 1, v)))
          * (1 - low) * (1 - wash) * (struck ? 0.35 : 1);
        if (art) {
          pigment(art, u, v, key, paintwork);
          const light = 1 + relief * 0.24 + (grain - 0.5) * 0.12;
          const hold = mix(0.3, 0.82, form) * (1 - 0.6 * wash) * (struck ? 0.5 : 1);
          for (let c = 0; c < 3; c++) tone[c] = mix(tone[c], clamp(paintwork[c] * light, 0, 255), hold);
        }
        const cup = Math.exp(-(((v - 0.475) / 0.11) ** 2)) * form * (0.6 + 0.4 * wide);
        const gleam = Math.exp(-(((v - 0.71 - (wide - 0.5) * 0.08) / 0.065) ** 2)) * form
          * smooth(0.34, 0.68, noise(u / 16 + v * 3, v * 6));
        for (let c = 0; c < 3; c++) {
          tone[c] = mix(mix(tone[c], HOLLOW[c], 0.5 * cup), JADE[c], 0.6 * gleam);
        }
        const undercut = Math.exp(-(((v - edge + 0.075) / 0.055) ** 2)) * form
          * (0.6 + 0.4 * noise(u / 33, 6.5)) * (1 - billow) * (1 - wash);
        for (let c = 0; c < 3; c++) tone[c] = mix(tone[c], UNDERCUT[c], 0.72 * undercut);
        if (billow > 0) {
          ramp(FOAM, 0.79 + relief * 1.15 + (lump - 0.5) * 0.3 + (grain - 0.5) * 0.22, froth);
          for (let c = 0; c < 3; c++) tone[c] = mix(tone[c], froth[c], 0.74 * billow);
        }
      }

      // Thrown water paints as short dabs: the plunging lip, the splash and whatever leaves it.
      const contact = struck ? smooth(0, 0.18, s.since) : 0;
      const loft = Math.max(
        smooth(0.03, 0.45, jet),
        broken * smooth(10, 60, s.h),
        contact,
        lipZone * smooth(60, 190, speed),
      ) * (1 - wash);
      // On the way down it tears apart; at the top of its flight it breaks into points.
      const fall = loft * broken * smooth(10, 130, vy) * smooth(8, 40, s.h);
      const crest = loft * high * (1 - smooth(20, 100, Math.abs(vy)));
      const sparkle = smooth(0.7, 0.82, k2) * crest;
      // Neighbouring water gathers into piles: ivory on top, blue-gray underneath.
      const puff = loft * smooth(0.43, 0.66, noise(u / 21 + 3, v * 8 + age * 0.2))
        * smooth(0.08, 0.4, foam) * (1 - 0.6 * smooth(70, 200, s.h)) * (1 - 0.8 * fall);
      if (puff > 0) {
        const lit = smooth(-0.13, 0.11, relief);
        for (let c = 0; c < 3; c++) {
          tone[c] = mix(tone[c], mix(FOAM[1][c], FOAM[4][c], lit), 0.72 * puff);
        }
      }
      // The two small middle rocks throw only a soft, low spray.
      const finger = s.hit === 3 || s.hit === 4 ? contact * smooth(14, 80, s.h) : 0;

      // A very few slender silver glints.
      const glint = k4 < 0.003 && v > 0.3 && kind === 0;
      if (glint) for (let c = 0; c < 3; c++) tone[c] = mix(tone[c], SILVER[c], 0.72);

      const spindrift = kind === 2;
      const broad = !spindrift && !glint && k1 < 0.55;
      // Breaking water thins into droplets the faster and higher it goes.
      const breakup = clamp(0.62 * thrown + 0.45 * high * jet);
      let size = spindrift ? 0.55 + 0.35 * k2
        : glint ? 0.7
          : mix(broad ? 2.1 + 0.6 * k2 : 1.05 + 0.6 * k2, 0.65 + 0.4 * k3,
            breakup * smooth(0.05, 0.6, k4)) * body;
      size = mix(mix(size, 2.6 + 0.8 * k2, foot * (broad ? 1 : 0.35)), 0.65 + 0.35 * k3, wash);
      if (!spindrift && !glint) size = mix(size, 3.7 + 1.7 * k2, puff * (broad ? 1 : 0.3));
      size = mix(size, 0.6 + 0.45 * k3, Math.max(sparkle, fall * smooth(0.25, 0.75, k4)));
      if (billow > 0 && !spindrift && !glint) {
        size = mix(size, (broad ? 2.7 + 1.7 * k2 : 1.3 + 1.1 * k3) * body, billow * (1 - 0.5 * fall));
      }
      // Wider broad dabs close the pinholes where the standing face is steepest.
      if (profile && broad) {
        size *= 1 + 0.3 * form * smooth(0.34, 0.42, v) * (1 - smooth(0.74, 0.8, v));
      }
      let length = glint ? 6 + 4 * k3
        : mix(
          clamp(7 + 6 * k3 + speed * 0.04 * (0.4 + jet), 7, 22) * (spindrift ? 0.85 : 1),
          8 + 9 * k3,
          wash,
        );
      length *= 1 - 0.6 * loft;
      length = mix(length, 1.3 + 1.6 * k3, Math.max(sparkle, fall, finger));

      // Strokes follow the trajectory; on the face they lie along its curve.
      const pace = Math.hypot(vx + 8, vy - 8) || 1;
      const twist = (noise(u / 19, v * 9) - 0.5) * 0.55;
      const faceX = mix(0.72, 0.28, smooth(0, 0.8, v)) + 0.55 * lipZone;
      const faceY = mix(-0.55, -0.96, smooth(0, 0.6, v)) + 1.2 * smooth(0.86, 1, v);
      const faceNorm = Math.hypot(faceX, faceY) || 1;
      let ux = mix((vx + 8) / pace, (faceX - faceY * twist) / faceNorm, carried);
      let uy = mix((vy - 8) / pace, (faceY + faceX * twist) / faceNorm, carried);
      if (profile && form > 0) {
        // Strokes arc up the face and over the top, turning gently from clump to clump.
        const swirl = noise(u / 59, 1.5 + v * 3) - 0.5;
        const angle = mix(-1.15, 0.62, smooth(0.2, 1, v)) + swirl * 1.1 * smooth(0.35, 0.9, v)
          + twist * 0.6;
        ux = mix(ux, Math.cos(angle), 0.82 * form);
        uy = mix(uy, Math.sin(angle), 0.82 * form);
        length = mix(length, broad ? 9 + 7 * k3 : 6 + 7 * k3, form * (1 - 0.55 * billow));
      }
      // The retreating wash lies flat and curls gently.
      const curlAngle = (noise(x / 47 + age * 0.25, s.z / 29) - 0.5) * 1.7;
      ux = mix(ux, (vx < 0 ? -1 : 1) * Math.cos(curlAngle), wash);
      uy = mix(uy, Math.sin(curlAngle) * 0.45, wash);

      // Soft root and side edges; airborne mist and spent water let the painting through.
      const rootFade = mix(1, profile
        ? smooth(0, 0.36, v + (noise(u / 23, 2.5) - 0.5) * 0.24 + (noise(u / 7, v * 31) - 0.5) * 0.1)
        : smooth(-0.04, 0.27, v + (noise(u / 23, 2.5) - 0.5) * 0.16), carried);
      const edge = mix(0.18, 1, smooth(-45, 120, x) * (1 - smooth(845, 1005, x)));
      const air = broken * smooth(18, 110, s.h);
      const dissolve = struck ? 1 - 0.55 * air * smooth(0.4, 1.7, s.since) : 1;
      const open = mix(1, 0.3 + 0.7 * patch, broken * low);
      // Thin the beach by identity so strokes leave one at a time.
      const sparse = 1 - 0.75 * wash * smooth(k3 - 0.12, k3 + 0.12, 0.62);
      const presence = alpha * rootFade * edge * dissolve * sparse;
      let opacity = spindrift ? 0.3 + 0.28 * k1 : glint ? 0.45 : 0.93 - 0.1 * cream;
      opacity = mix(opacity, 0.42 + 0.22 * k1, air * (1 - foot));
      opacity = mix(opacity, 0.92, foot);
      opacity = mix(opacity, 0.3 + 0.22 * cream, wash) * open;
      opacity = mix(opacity, 0.8, puff * (broad ? 1 : 0.4));
      opacity = mix(opacity, 0.9, sparkle * 0.7);
      if (billow > 0 && !spindrift) opacity = mix(opacity, 0.92, billow * (broad ? 0.85 : 0.6));
      // Fragments leave one at a time, by identity, so no curtain falls.
      opacity *= (1 - 0.82 * fall * (1 - smooth(k1 - 0.14, k1 + 0.14, 0.34)))
        * (1 - 0.35 * fall) * (1 - 0.55 * finger);
      add(front, spindrift ? FINE : broad ? BROAD : DETAIL, band,
        x + (k2 - 0.5) * 3, y + (k3 - 0.5) * 3, ux, uy, length, size, tone,
        presence * opacity, key);

      const norm = Math.hypot(ux, uy) || 1;
      const tx = ux / norm, ty = uy / norm;

      // Ivory spindrift blown off the breaking lip by some of its own particles.
      if (profile && !struck && v > 0.84 && k3 > 0.82) {
        const blown = smooth(-1.3, -0.2, age) * (1 - smooth(0.8, 1.9, age));
        if (blown > 0.01) {
          const lift = fract(key * 113.7), sway = fract(key * 157.3);
          // Blown in clumps: some stretches of the lip stream further and thicker than others.
          const puffed = smooth(0.4, 0.72, noise(u / 34 + 12, age * 1.6));
          const reach = (7 + 58 * lift * lift) * (0.45 + 0.55 * smooth(-1, 0.5, age))
            * (0.8 + 0.6 * puffed);
          ramp(FOAM, 0.82 + 0.18 * k1, froth);
          add(front, FINE, band,
            x + (sway - 0.62) * reach * 1.5 + 16 * age * lift,
            y - reach * (0.45 + 0.55 * k2) + 14 * Math.max(0, age) * age,
            sway - 0.35, -0.65 + 0.8 * smooth(0, 1.2, age),
            1.2 + 2.6 * k1, 0.55 + 1.15 * k4 * k4 * (1 - 0.5 * lift), froth,
            alpha * blown * (0.82 - 0.4 * lift) * (0.5 + 0.7 * puffed)
              * clamp(0.3 + 0.7 * foamControl), k1);
        }
      }

      // Lit crowns and branching lace, set on the sunward side of each clump.
      if (k1 > 0.83 && aerated > 0.05) {
        const lit = smooth(-0.04, 0.2, relief) * smooth(0.05, 0.6, aerated);
        const fork = noise(u / 13 + 4, v * 11) - 0.5;
        const reach = fork * (5 + 17 * jet * smooth(0, 0.7, flight));
        const warm = noise(u / 31, v * 7 + 2);
        ramp(FOAM, 0.73 + 0.27 * k2, froth);
        if (warm > 0.57) for (let c = 0; c < 3; c++) froth[c] = mix(froth[c], PEACH[c], 0.38);
        add(front, LIGHT, band,
          x + 2.5 - ty * reach, y - 3 + tx * reach,
          tx - ty * fork * 1.7, ty + tx * fork * 1.7,
          (6 + 7 * k3) * (1 - 0.6 * loft),
          (0.65 + 0.65 * k4) * body * (1 - 0.3 * breakup) * (1 - 0.35 * wash) * (1 + 0.8 * puff), froth,
          presence * lit * lace * (1 - 0.4 * air) * (1 - 0.65 * wash) * (1 - 0.5 * foot)
            * (1 - 0.75 * fall) * (1 - 0.65 * finger)
            * clamp(0.3 + 0.45 * foamControl), k4);
      }

      // Droplets torn from airborne clumps; the spread opens from the parent's own path.
      const loose = jet * smooth(0.08, 0.55, flight) * smooth(0.08, 0.4, foam);
      if (k2 < 0.06 && loose > 0.01) {
        const angle = k3 * Math.PI * 2;
        const reach = (4 + 23 * k4 * k4) * smooth(0, 1.2, flight);
        const clump = noise(u / 21 + 8, v * 7);
        ramp(FOAM, 0.64 + 0.36 * k1, froth);
        add(front, FINE, band,
          x + Math.cos(angle) * reach + (clump - 0.5) * 18 * flight + 9 * flight * flight * k4,
          y + Math.sin(angle) * reach * 0.72 + 7 * flight * flight * k1,
          ux + Math.cos(angle) * 22, uy + Math.sin(angle) * 22 + 8 * flight,
          1.4 + 1.8 * k4 + 1.2 * thrown * (1 - fall), 0.55 + 0.35 * k1, froth,
          presence * loose * (0.3 + 0.3 * clump) * (1 - wash) * clamp(0.3 + 0.7 * foamControl)
            * (1 - 0.6 * fall) * (1 - 0.6 * finger), k1);
      }

      // The burst off a rock: a fan of fine paint that opens from the point of contact.
      if (struck && k3 < 0.065) {
        const burst = smooth(0.02, 0.22, s.since) * (1 - smooth(0.4, 1.3, s.since));
        if (burst > 0.01) {
          const angle = -Math.PI * (0.08 + 0.84 * k4);
          const reach = (9 + 38 * k1 * k1) * (1 - Math.exp(-s.since * 2.4));
          const ax = Math.cos(angle), ay = Math.sin(angle);
          ramp(FOAM, 0.68 + 0.32 * k2, froth);
          add(front, FINE, band,
            x + ax * reach, y + ay * reach + 22 * s.since * s.since,
            // Along the arc's own tangent, so each streak bends over with its fall.
            ax * (9 + 38 * k1 * k1) * 2.4 * Math.exp(-s.since * 2.4),
            ay * (9 + 38 * k1 * k1) * 2.4 * Math.exp(-s.since * 2.4) + 44 * s.since,
            mix(3.2 + 4 * k2, 1.4 + 1.4 * k2, smooth(0.3, 0.8, s.since)), 0.6 + 0.45 * k1 * k1, froth,
            alpha * burst * clamp(0.3 + 0.7 * foamControl) * 0.55 * (1 - 0.6 * finger), k3);
        }
      }

      // A few delayed trails: where the same particle was a moment ago.
      if (k4 > 0.3 && k4 < 0.37 && jet > 0.08) {
        flow.sample(i, t - 0.07 - 0.07 * k1, controls, past);
        const py = past.z - past.h;
        const near = 1 - smooth(35, 70, Math.hypot(past.x - x, py - y));
        if (near > 0 && past.alpha > 0.012) {
          add(before(past), TRAIL, band, past.x, py, x - past.x + tx, y - py + ty,
            3 + 4 * thrown, 0.55 + 0.3 * k2, tone,
            Math.min(alpha, past.alpha) * near * smooth(0.08, 0.4, jet) * dissolve * 0.45
              * (1 - fall) * (1 - finger), k2);
        }
      }
    }
  }

  function paint(which, put) {
    const first = which * side;
    for (let slot = first; slot < first + side; slot++) {
      for (let p = head[slot]; p >= 0; p = next[p]) {
        put(X[p], Y[p], DX[p], DY[p], SIZE[p], R[p], G[p], B[p], ALPHA[p], KEY[p],
          profile ? Z[p] : undefined);
      }
    }
  }

  const painter = {
    prepare,
    back: (put) => paint(0, put),
    front: (put) => paint(1, put),
  };
  // Only the flume's water knows its depth well enough for the camera.
  if (profile) painter.depth = true;
  return painter;
}
