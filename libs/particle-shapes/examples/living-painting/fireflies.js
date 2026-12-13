// Fireflies for the living painting: a few tiny real 3D spheres of light drifting through the
// dusk hillside at different depths.
//
//   withFireflies(scene, options) -> { ...scene, frame(t) }
//
// frame(t) calls scene.frame(t), copies its rows into reusable buffers and appends the firefly
// rows after them, in the same row format ({ n, now: { r, g, b, size, seen, here, z }, places,
// path, long }). Ordering is left to the camera, which depth sorts once by now.z and projects.
//
// Each firefly is a Fibonacci sphere shell (SHELL dots, each with an xyz normal) projected around
// its centre, simply shaded by one directional light and brightest on the near hemisphere, with a
// warm-white core and a soft larger glow made of the same painter dots. Every row's z
// is the firefly's constant centre depth plus a fixed local offset from its normal (smaller z is
// nearer: far .33, cottage .24, tree .14, character .07, grass -.01), so the sphere has real
// depth extent and no row's z ever changes between frames.
//
// options: frameWidth 2.4, frameHeight 1.8 (painter units, centred, y down), mix 0..1 (0 is the
// original daylight: the scene is returned untouched; 1 is dusk), seed (phase jitter only; the
// positions are art directed), pxPerUnit (default 960 / frameWidth = 400), pxPerSize (painter dot
// diameter in px per unit of now.size, default 7.5).
//
// Everything is a pure function of t mod 12 (integer cycles per loop): deterministic, seekable,
// and the loop has no seam. Nothing is allocated per frame (buffers only grow when the scene's own
// row count first exceeds them).

const DURATION = 12;
const TAU = Math.PI * 2;
const SHELL = 18; // dots on each sphere's shell
const GLOWS = 2; // faint halo dots behind each sphere
const ROWS = GLOWS + SHELL + 1; // + the core
const FOCAL = 0.24; // perspective: radius scales as FOCAL / (FOCAL + z)
const R_REF = 2.4; // px radius at z = 0 (so ~1.3px at z .20, ~2.8px at z -.035)
const Z_EXTENT = 0.006; // the sphere's local depth radius, in now.z units

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const k = clamp((x - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const frac = v => v - Math.floor(v);
const hash = (a, b) => {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul(b | 0, 0x165667b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};

const GOLD = [255, 192, 64], LEMON = [255, 234, 104], LIME = [208, 255, 104];
const CORE = [255, 250, 226];

// Art directed, in the 2.4 x 1.8 frame (y down). Landmarks: traveler (-.57, .34), trunk (-.28, 0),
// ground y .64, cottage window (.54, .20) kept clear. amp: peak-to-peak flight in px (10..42).
// cx, cy: integer cycles per loop of the flight's two harmonics; pk: pulse cycles per loop.
export const FIREFLIES = [
  // drifts left and right across the trunk, behind the tree (tree .14)
  { x: -0.29, y: 0.07, z: 0.2, col: GOLD, ampX: 42, ampY: 16, pk: 2 },
  // under the boughs on the right, between cottage and tree
  { x: 0.06, y: 0.11, z: 0.185, col: LEMON, ampX: 22, ampY: 18, pk: 3 },
  // behind the traveler (character .07), in front of the tree
  { x: -0.56, y: 0.31, z: 0.11, col: LIME, ampX: 40, ampY: 20, pk: 2 },
  // low meadow, middle distance
  { x: -0.06, y: 0.42, z: 0.105, col: GOLD, ampX: 26, ampY: 14, pk: 4 },
  // in front of the traveler's depth; up in the darker air above the meadow
  { x: 0.24, y: 0.08, z: 0.045, col: LEMON, ampX: 30, ampY: 12, pk: 3 },
  // in front of the traveler, behind the grass
  { x: -0.83, y: 0.47, z: 0.035, col: GOLD, ampX: 20, ampY: 14, pk: 2 },
  // the nearest two, in front of the grass: one high in the dark air, one low
  { x: 0.82, y: 0.13, z: -0.025, col: LIME, ampX: 34, ampY: 22, pk: 3 },
  { x: 0.4, y: 0.57, z: -0.035, col: LEMON, ampX: 24, ampY: 10, pk: 2 },
];

/** pixel radius of a firefly at centre depth z (nearer is larger) */
export const fireflyRadiusPx = z => (R_REF * FOCAL) / (FOCAL + z);

// unit normals of a Fibonacci sphere: [nx, ny, nz] * SHELL (ny down, nz toward the viewer)
const NORMALS = new Float64Array(SHELL * 3);
{
  const ga = Math.PI * (3 - Math.sqrt(5));
  for (let i = 0; i < SHELL; i++) {
    const v = 1 - (2 * (i + 0.5)) / SHELL, r = Math.sqrt(1 - v * v), a = i * ga;
    NORMALS[i * 3] = r * Math.cos(a);
    NORMALS[i * 3 + 1] = r * Math.sin(a);
    NORMALS[i * 3 + 2] = v;
  }
}
// light from upper left, toward the viewer (y down: up is -y)
const LIGHT = (() => { const l = [-0.45, -0.55, 0.7], m = Math.hypot(...l); return l.map(c => c / m); })();

export function withFireflies(scene, options = {}) {
  const fw = Number(options.frameWidth) || 2.4, fh = Number(options.frameHeight) || 1.8;
  const mix = options.mix == null ? 1 : clamp(Number(options.mix) || 0, 0, 1);
  const seed = Number(options.seed) || 0;
  const pxPerUnit = Number(options.pxPerUnit) || 960 / fw;
  const pxPerSize = Number(options.pxPerSize) || 7.5;
  const sx = fw / 2.4, sy = fh / 1.8;
  const dusk = smooth(0, 1, mix);
  if (!(dusk > 0) || !scene || typeof scene.frame !== 'function') return { ...scene };

  // per firefly, everything that does not depend on t
  const flies = FIREFLIES.map((f, k) => {
    const h = i => hash(seed * 7919 + k * 31 + 1, i);
    const R = fireflyRadiusPx(f.z) / pxPerUnit; // painter units
    const rPx = fireflyRadiusPx(f.z);
    return {
      x: f.x * sx, y: f.y * sy, z: f.z, col: f.col, R, rPx,
      // half amplitudes in painter units; harmonics of weight .7/.3 keep the flight within amp
      ax: f.ampX / 2 / pxPerUnit, ay: f.ampY / 2 / pxPerUnit,
      p: [h(1), h(2), h(3), h(4), h(5)].map(v => v * TAU),
      kx: 1 + (k % 2), ky: 2 + (k % 3), pk: f.pk,
    };
  });

  // per shell dot: shading (0..~1.15), and visibility (near hemisphere brighter)
  const SHADE = new Float64Array(SHELL), SEEN = new Float64Array(SHELL);
  for (let i = 0; i < SHELL; i++) {
    const nx = NORMALS[i * 3], ny = NORMALS[i * 3 + 1], nz = NORMALS[i * 3 + 2];
    const lam = Math.max(0, nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2]);
    SHADE[i] = 0.5 + 0.3 * Math.max(0, nz) + 0.35 * lam;
    SEEN[i] = nz >= 0 ? 0.7 + 0.3 * nz : 0.45 + 0.25 * (1 + nz);
  }

  // per row: constant z (centre + fixed local offset; smaller is nearer)
  const extra = flies.length * ROWS;
  const ZROW = new Float32Array(extra);
  flies.forEach((f, k) => {
    const o = k * ROWS;
    ZROW[o] = f.z + Z_EXTENT * 1.2; // outer glow, behind the sphere
    ZROW[o + 1] = f.z + Z_EXTENT * 1.1; // inner halo
    for (let i = 0; i < SHELL; i++) ZROW[o + GLOWS + i] = f.z - NORMALS[i * 3 + 2] * Z_EXTENT;
    ZROW[o + GLOWS + SHELL] = f.z - Z_EXTENT * 1.05; // core, at the front
  });

  const KEYS = ['r', 'g', 'b', 'size', 'seen', 'here', 'z'];
  let cap = 0, places = 0;
  const now = {};
  let path = null, long = null;
  const out = { n: 0, now, places: 0, path: null, long: null };
  const grow = (need, pl) => {
    if (need <= cap && pl === places) return;
    cap = Math.max(need, Math.ceil(cap * 1.25));
    places = pl;
    for (const k of KEYS) now[k] = new Float32Array(cap);
    path = new Float32Array(cap * places * 2);
    long = new Float32Array(cap);
    out.path = path; out.long = long; out.places = places;
  };

  function frame(seconds) {
    const base = scene.frame(seconds);
    const bn = Math.max(0, base?.n | 0);
    const pl = Math.max(1, Number(base?.places) | 0 || 3);
    grow(bn + extra, pl);
    // copy the scene's rows unchanged (loops: no subarray views)
    const bnow = base?.now || {};
    for (const k of KEYS) {
      const src = bnow[k], dst = now[k];
      if (src) for (let i = 0; i < bn; i++) dst[i] = src[i];
      else { const d = k === 'here' ? 1 : 0; for (let i = 0; i < bn; i++) dst[i] = d; }
    }
    const bp = base?.path, bl = base?.long, stride = pl * 2;
    if (bp) for (let i = 0, m = bn * stride; i < m; i++) path[i] = bp[i];
    if (bl) for (let i = 0; i < bn; i++) long[i] = bl[i];
    else for (let i = 0; i < bn; i++) long[i] = 0;

    const t = frac((Number(seconds) || 0) / DURATION) * DURATION;
    const w = (TAU * t) / DURATION;
    let j = bn;
    const put = (x, y, r, g, b, diamPx, seen) => {
      for (let q = 0, o = j * stride; q < pl; q++, o += 2) { path[o] = x; path[o + 1] = y; }
      long[j] = 0;
      now.r[j] = r > 255 ? 255 : r; now.g[j] = g > 255 ? 255 : g; now.b[j] = b > 255 ? 255 : b;
      now.size[j] = diamPx / pxPerSize; now.seen[j] = seen; now.here[j] = 1; now.z[j] = ZROW[j - bn];
      j++;
    };
    for (let k = 0; k < flies.length; k++) {
      const f = flies[k], p = f.p;
      // the tiny organic flight: two integer harmonics per axis, plus a slow bob
      const cx = f.x + f.ax * (0.7 * Math.sin(f.kx * w + p[0]) + 0.3 * Math.sin((f.kx + 2) * w + p[1]));
      const cy = f.y + f.ay * (0.6 * Math.sin(f.ky * w + p[2]) + 0.4 * Math.sin((2 * f.ky + 1) * w + p[3]));
      // slow independent pulse: dim, swell, ease off
      const s = 0.5 + 0.5 * Math.sin(f.pk * w + p[4]);
      const pulse = 0.3 + 0.7 * s * s;
      const c = f.col, R = f.R, rPx = f.rPx;
      put(cx, cy, c[0], c[1], c[2], rPx * 9, 0.13 * pulse * dusk);
      put(cx, cy, c[0], c[1], c[2], rPx * 4.4, 0.32 * pulse * dusk);
      const lit = 0.55 + 0.45 * pulse;
      for (let i = 0; i < SHELL; i++) {
        const b = SHADE[i] * lit;
        put(cx + NORMALS[i * 3] * R, cy + NORMALS[i * 3 + 1] * R, c[0] * b, c[1] * b, c[2] * b, rPx * 0.9, SEEN[i] * (0.4 + 0.6 * pulse) * dusk);
      }
      put(cx, cy, CORE[0], CORE[1], CORE[2], rPx * 1.8,(0.55 + 0.45 * pulse) * dusk);
    }
    out.n = j;
    return out;
  }

  return { ...scene, frame, fireflies: flies.length, fireflyRows: extra };
}
