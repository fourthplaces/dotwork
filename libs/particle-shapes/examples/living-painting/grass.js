// Rooted two-bone grass blades for the living painting.
//
// Each blade is two connected segments of length `half`, hung from a root that never moves
// (x - ux*half, y - uy*half). The wind only ever turns the bones (forward kinematics), so a
// blade can bend and whip but can never slide, stretch or smear sideways.
//
// The meadow is a grid of soft patches (COLS x ROWS across x and the meadow's y band). Each patch
// is a damped angular spring chain (base bone, tip bone with inertial coupling) with its own
// gentle stiffness; the base springs are tied to their four nearest neighbours by a mild elastic
// coupling, so a pulse that bends one patch is handed on to the next instead of every patch
// wobbling on its own. The same gust travels through every patch, a little late and a little
// weaker or stronger per patch; an always-there breeze (integer cycles per loop) keeps most of
// the field barely breathing and a few patches swaying slightly more.
//
// The whole field is pre-baked once at a fixed 60 Hz and sampled per blade by a smooth bilinear
// blend of the four nearest patches. One whole loop is simulated first to settle, so the
// recorded loop starts where it ends: any time is seekable and the loop has no seam. Nothing is
// random: the same arguments bake the same field. pose() allocates nothing.
//
// Angles: in painter units y points down, so a negative rotation turns an up-and-right blade
// toward the left. The gust pushes left.

const TAU = Math.PI * 2;
const HZ = 60; // baked samples per second
const SUB = 4; // integration substeps per sample
const COLS = 16; // patches across x
const ROWS = 5; // patches across the meadow's y band
const Y0 = -0.05 / 1.2, Y1 = 0.8 / 1.2; // the meadow's y band, relative to hw
const BASE_PEAK = 0.14; // rad of base flex at wind = 1
const TIP_PEAK = 0.35; // rad of tip-segment rotation at wind = 1 (base + tip bone)
const BREEZE_QUIET = 0.045; // the breeze in most patches, relative to a full gust
const BREEZE_LIVELY = 0.11; // ... and in the few livelier ones
const COUPLE = 0.6; // how much the base's acceleration throws the tip back (lag, whip)
const NEIGHBOUR = 0.3; // elastic pull toward the 4 neighbours, as a fraction of the patch's own stiffness
const Z0 = 0.4, Z1 = 0.32; // damping ratios (base, tip)

const smooth01 = k => (k <= 0 ? 0 : k >= 1 ? 1 : k * k * (3 - 2 * k));
// smooth deterministic 0..1 field over patch coordinates (no randomness)
const field = (c, r, a, b) => 0.5 + 0.5 * Math.sin(c * 0.83 + r * 1.37 + a) * Math.sin(c * 0.31 - r * 0.71 + b);

/** the patch grid for a frame of half-width hw: centres in painter units */
export function grassPatches(hw) {
  const h = hw > 0 ? hw : 1.2;
  const span = 1.2 * h, y0 = Y0 * h, y1 = Y1 * h;
  const xs = new Float64Array(COLS), ys = new Float64Array(ROWS);
  for (let c = 0; c < COLS; c++) xs[c] = -span + (2 * span * (c + 0.5)) / COLS;
  for (let r = 0; r < ROWS; r++) ys[r] = y0 + ((y1 - y0) * (r + 0.5)) / ROWS;
  return { cols: COLS, rows: ROWS, span, y0, y1, xs, ys };
}

/**
 * @param {number} hw half frame width (painter units)
 * @param {number} wind 0 = still, 1 = the full gust
 * @param {number} duration loop length in seconds
 * @param {(x:number,t:number,lag:number,seed:number,hw:number)=>ArrayLike<number>} [gust]
 *   `[0]` is the 0..1 leftward push at x, t (arriving `lag` seconds later)
 * @param {{couple?:number, wave?:{meadow:(x:number,y:number,t:number,out:Float64Array)=>void}}} [opts]
 *   `couple` scales the neighbour coupling (default 1, 0 = none); `wave` (waves.js) adds slow
 *   rolling waves: `meadow` writes [base, extra tip] angles in radians, scaled by the blade's
 *   amp (so wind 0 adds nothing); the damped patch springs then carry ~45% of their old share
 * @returns {(mark:object,t:number,path:Float32Array|Float64Array|number[],offset?:number)=>void}
 */
export function grassRig(hw, wind = 1, duration = 12, gust, opts) {
  wind = Number(wind) || 0;
  const D = duration > 0 ? Number(duration) : 12;
  const N = Math.max(2, Math.round(D * HZ));
  const G = grassPatches(hw);
  const { span, y0, y1 } = G;
  const moving = wind !== 0 && typeof gust === 'function';
  const P = COLS * ROWS;
  const base = moving ? new Float32Array(P * N) : null;
  const tip = moving ? new Float32Array(P * N) : null;

  if (moving) bake(opts && opts.couple != null ? Math.max(0, Number(opts.couple) || 0) : 1);

  function bake(couple) {
    const px = G.xs, py = G.ys;
    const lag = new Float64Array(P), w0 = new Float64Array(P), w1 = new Float64Array(P);
    const kc = new Float64Array(P), breeze = new Float64Array(P), phase = new Float64Array(P);
    const strength = new Float64Array(P), nb = new Int32Array(P * 4).fill(-1);
    for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLS; c++) {
      const p = r * COLS + c, x = px[c], y = py[r];
      // gentle stiffness in soft clumps across x and y, not blade by blade
      w0[p] = TAU * (0.85 + 0.35 * field(c, r, 1.3, 0.4));
      w1[p] = w0[p] * 1.7;
      kc[p] = NEIGHBOUR * couple * w0[p] * w0[p];
      // the gust brushes across the field: deeper rows a touch later, plus a little local delay
      lag[p] = 0.22 * (r / (ROWS - 1)) + 0.2 * field(c, r, 2.9, 1.7);
      strength[p] = 0.95 + 0.1 * field(c, r, 0.6, 2.2);
      const lively = smooth01((field(c, r, 4.1, 0.9) - 0.62) / 0.3);
      breeze[p] = BREEZE_QUIET + (BREEZE_LIVELY - BREEZE_QUIET) * lively;
      phase[p] = x * 2.1 + y * 1.4;
      if (c > 0) nb[p * 4] = p - 1;
      if (c < COLS - 1) nb[p * 4 + 1] = p + 1;
      if (r > 0) nb[p * 4 + 2] = p - COLS;
      if (r < ROWS - 1) nb[p * 4 + 3] = p + COLS;
    }
    const a0 = new Float64Array(P), v0 = new Float64Array(P), a1 = new Float64Array(P), v1 = new Float64Array(P);
    const acc0 = new Float64Array(P), acc1 = new Float64Array(P);
    const h = D / (N * SUB), wt0 = (TAU * 3) / D, wt1 = (TAU * 7) / D;
    for (let cycle = 0; cycle < 2; cycle++) {
      for (let i = 0; i < N; i++) {
        if (cycle === 1) for (let p = 0; p < P; p++) { base[p * N + i] = a0[p]; tip[p * N + i] = a1[p]; }
        for (let s = 0; s < SUB; s++) {
          const t = ((i * SUB + s) * D) / (N * SUB);
          for (let p = 0; p < P; p++) {
            const g = Number(gust(px[p % COLS], t, lag[p], 0, hw)?.[0]) || 0;
            // integer cycles per loop: seamless
            const br = 0.6 * Math.sin(wt0 * t + phase[p]) + 0.4 * Math.sin(wt1 * t + phase[p] * 1.6 + 1.1);
            const f = g + breeze[p] * br;
            let pull = 0;
            for (let k = p * 4, e = k + 4; k < e; k++) { const q = nb[k]; if (q >= 0) pull += a0[q] - a0[p]; }
            const A0 = w0[p] * w0[p] * (f - a0[p]) - 2 * Z0 * w0[p] * v0[p] + kc[p] * pull;
            acc0[p] = A0;
            acc1[p] = w1[p] * w1[p] * (f - a1[p]) - 2 * Z1 * w1[p] * v1[p] - COUPLE * A0;
          }
          for (let p = 0; p < P; p++) {
            v0[p] += acc0[p] * h; a0[p] += v0[p] * h;
            v1[p] += acc1[p] * h; a1[p] += v1[p] * h;
          }
        }
      }
    }
    // aim each patch's gust peak at its strength (never amplify a patch the gust barely touches)
    for (let p = 0; p < P; p++) {
      const o = p * N;
      let p0 = 1, p1 = 1;
      for (let i = 0; i < N; i++) { p0 = Math.max(p0, base[o + i]); p1 = Math.max(p1, tip[o + i]); }
      const k0 = strength[p] / p0, k1 = strength[p] / p1;
      for (let i = 0; i < N; i++) { base[o + i] *= k0; tip[o + i] *= k1; }
    }
  }

  const wave = opts && opts.wave && typeof opts.wave.meadow === 'function' ? opts.wave : null;
  const WS = new Float64Array(2); // the wave's [base, extra tip] angles
  const PATCH = wave ? 0.45 : 1; // the patch springs' share under the waves

  const cols = COLS / (2 * span), rows = ROWS / (y1 - y0 || 1);
  return function pose(mark, t, path, offset = 0) {
    const half = Number(mark.half) || 0;
    const ux = Number(mark.ux) || 0, uy = Number(mark.uy) || 0;
    const seed = Number(mark.seed) || 0;
    const l = Math.hypot(ux, uy) || 1, dx = ux / l, dy = uy / l;
    const rx = mark.x - ux * half, ry = mark.y - uy * half;

    let r0 = 0, r1 = 0;
    if (moving) {
      const tm = (Number(t) || 0) - 0.12 * seed; // each blade a touch late
      const u = ((((tm % D) + D) % D) * N) / D;
      const fl = Math.floor(u), i0 = fl % N, i1 = (i0 + 1) % N, ft = u - fl;
      const bx = Math.min(COLS - 1, Math.max(0, (mark.x + span) * cols - 0.5));
      const by = Math.min(ROWS - 1, Math.max(0, (mark.y - y0) * rows - 0.5));
      const c0 = Math.floor(bx), c1 = Math.min(c0 + 1, COLS - 1), fx = smooth01(bx - c0);
      const q0 = Math.floor(by), q1 = Math.min(q0 + 1, ROWS - 1), fy = smooth01(by - q0);
      const o00 = (q0 * COLS + c0) * N, o01 = (q0 * COLS + c1) * N;
      const o10 = (q1 * COLS + c0) * N, o11 = (q1 * COLS + c1) * N;
      const w00 = (1 - fx) * (1 - fy), w01 = fx * (1 - fy), w10 = (1 - fx) * fy, w11 = fx * fy;
      r0 = w00 * at(base, o00, i0, i1, ft) + w01 * at(base, o01, i0, i1, ft) + w10 * at(base, o10, i0, i1, ft) + w11 * at(base, o11, i0, i1, ft);
      r1 = w00 * at(tip, o00, i0, i1, ft) + w01 * at(tip, o01, i0, i1, ft) + w10 * at(tip, o10, i0, i1, ft) + w11 * at(tip, o11, i0, i1, ft);
    }
    const amp = wind * (mark.kind === 'foreground' ? 1.15 : 1) * (0.92 + 0.13 * seed);
    let wb = 0, wt = 0;
    if (wave && amp) { wave.meadow(mark.x, mark.y, Number(t) || 0, WS); wb = WS[0]; wt = WS[1]; }
    const th0 = -amp * BASE_PEAK * r0 * PATCH + amp * wb;
    const th1 = restBend(seed) - amp * (TIP_PEAK - BASE_PEAK) * r1 * PATCH + amp * wt;

    const c0 = Math.cos(th0), s0 = Math.sin(th0);
    const ax = dx * c0 - dy * s0, ay = dx * s0 + dy * c0;
    const c1 = Math.cos(th1), s1 = Math.sin(th1);
    const bxd = ax * c1 - ay * s1, byd = ax * s1 + ay * c1;
    const jx = rx + ax * half, jy = ry + ay * half;
    path[offset] = rx; path[offset + 1] = ry;
    path[offset + 2] = jx; path[offset + 3] = jy;
    path[offset + 4] = jx + bxd * half; path[offset + 5] = jy + byd * half;
  };
}

// one patch's baked value between two samples
function at(arr, o, i0, i1, ft) {
  const a = arr[o + i0];
  return a + (arr[o + i1] - a) * ft;
}

/** the slight natural droop of a blade's tip at rest (rad, rightward) */
export const restBend = seed => 0.03 + 0.04 * (Number(seed) || 0);
