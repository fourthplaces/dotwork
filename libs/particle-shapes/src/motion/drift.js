// Gentle per-mark paint motion applied to a strokePainter frame before rendering.
//   createDabDrift({ period, seed, gain, stableKeys }) -> (frame, seconds, strength = 0.55) -> a frame
// A row has frame.places points (3 if unsaid; any whole number from 1). Every mark dances, whatever its width
// or length: (1) a slowly turning, spatially coherent shared current (2 + 3 cycles per loop) so neighbours drift
// together, plus (2) a small individual ellipse (4..7 cycles per loop, seeded phase and handedness) whose major
// axis follows the stroke's orientation (first to last point) via the doubled angle, so flipping or degenerate
// tangents never snap. All of a row's points move together, so geometry, z, width, light and colour stay intact.
// A pure function of (frame, seconds): deterministic when paused or seeking, seamless over one period (integer
// cycle counts only), including negative time.
// A mark's own motion is seeded by its row. With `stableKeys` it is seeded by its Float32 frame.keys value
// instead, so it keeps its motion when rows are reordered or offset; a row without a key is seeded by the
// painter's own chance for that row, as if that had been its key.
// The input is not written. The returned frame and path are reused from one call to the next. At strength 0
// the source frame itself is returned.

import { plainKey } from '../chance.js';

const PX = 0.0025;              // centered units per pixel
const TAU = 2 * Math.PI;
const EPS2 = (1.5 * PX) * (1.5 * PX); // tangent confidence: shorter marks fade to a round orbit

const hash = (j, s) => {
  let h = (Math.imul(j ^ 0x9e3779b9, 0x85ebca6b) ^ Math.imul(s + 1, 0xc2b2ae35)) >>> 0;
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d) >>> 0;
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b) >>> 0;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};

const keyFloat = new Float32Array(1), keyBits = new Int32Array(keyFloat.buffer);

export function createDabDrift({ period = 36, seed = 0, gain = 1, stableKeys = false } = {}) {
  const loop = Number.isFinite(period) && period > 0 ? period : 36;
  const W = (2 * Math.PI) / loop; // one cycle per loop
  const id = seed | 0;
  const HC = new Float64Array(8), HS = new Float64Array(8); // cos/sin(k W t), k = 0..7 (no per-call allocation)
  const cache = new WeakMap(); // keyed by frame.now.here (stable typed array; a zoom adapter may allocate a fresh frame.now each frame)

  // Row j's seeds, from a whole number: dance cycles (4..7), dance phase as cos/sin, handedness, current offset.
  function sow(st, j, from) {
    st.kD[j] = 4 + Math.min(3, (hash(from, id * 5 + 1) * 4) | 0);
    const a = hash(from, id * 5 + 2) * TAU;
    st.dC[j] = Math.cos(a); st.dS[j] = Math.sin(a);
    st.hand[j] = hash(from, id * 5 + 3) < 0.5 ? -1 : 1;
    st.sOff[j] = (hash(from, id * 5 + 4) - 0.5) * 0.5; // ±0.25 rad: softly out of phase, still coherent
  }

  // Keys may change under the same buffers, so they are compared at every call.
  function sowByKey(st, keys, n) {
    const { sown } = st;
    for (let j = 0; j < n; j++) {
      const keyed = keys && j < keys.length;
      if (!keyed && sown[j] === -1) continue; // already sown by its row's own chance
      keyFloat[0] = keyed ? keys[j] : plainKey(j);
      const bits = keyBits[0];
      if (keyed) {
        if (sown[j] === bits) continue;
        sown[j] = bits;
      } else sown[j] = -1;
      sow(st, j, bits);
    }
  }

  function state(frame, n, places) {
    const key = frame.now?.here || frame.now || frame;
    let st = cache.get(key);
    if (st && st.n === n && st.places === places) return st;
    st = {
      n, places,
      kD: new Uint8Array(n), dC: new Float32Array(n), dS: new Float32Array(n),
      hand: new Float32Array(n), sOff: new Float32Array(n),
      // the key bits each row is seeded by: NaN none yet, -1 the row's own chance (a key's bits are never
      // negative, a chance being 0..1)
      sown: stableKeys ? new Float64Array(n).fill(NaN) : null,
      path: new Float32Array(n * places * 2), out: {},
    };
    if (!stableKeys) for (let j = 0; j < n; j++) sow(st, j, j);
    cache.set(key, st);
    return st;
  }

  return (frame, t, strength = 0.55) => {
    if (!frame || !frame.path || !frame.now || !frame.now.size) return frame;
    const d = Number.isFinite(strength) ? strength : 0.55;
    if (d <= 0) return frame;
    const n = frame.n | 0, src = frame.path, places = frame.places ?? 3;
    if (!Number.isInteger(places) || places < 1) return frame;
    const span = places * 2, tail = span - 2;
    if (n <= 0 || src.length < n * span) return frame;
    const st = state(frame, n, places);
    if (stableKeys) sowByKey(st, frame.keys, n);
    const dst = st.path, size = frame.now.size, long = frame.long;
    const { kD, dC, dS, hand, sOff } = st;
    const mask = frame.threadMask; // thread core marks: copied untouched so the thread stays one continuous curve

    const amp = (Math.min(d, 1) / 0.55) * gain * PX; // px -> centered units folded in
    const tt = ((Number(t) || 0) % loop + loop) % loop;
    HC[0] = 1; HS[0] = 0;
    for (let k = 1; k < 8; k++) { HC[k] = Math.cos(k * W * tt); HS[k] = Math.sin(k * W * tt); }
    const c2 = HC[2], s2 = HS[2], c3 = HC[3], s3 = HS[3];

    for (let j = 0, o = 0; j < n; j++, o += span) {
      if (mask && mask[j]) {
        for (let p = 0; p < span; p++) dst[o + p] = src[o + p];
        continue;
      }
      const x0 = src[o], y0 = src[o + 1], x2 = src[o + tail], y2 = src[o + tail + 1];
      const tx = x2 - x0, ty = y2 - y0, t2 = tx * tx + ty * ty;
      const sz = size[j], w = sz > 0 ? sz * 3.08 : 0;                         // width in px
      const lj = long ? long[j] : 0, L = (lj > 0 ? lj : Math.sqrt(t2)) / PX;  // length in px

      // Gentle rooting for heavy underpaint and long threads: never below half amplitude (~0.25 px floor).
      const wr = w > 7 ? (w - 7) / 6 : 0, lr = L > 40 ? (L - 40) / 60 : 0;
      const A = amp * (0.5 + 0.5 / (1 + wr * wr + lr * lr));

      // Shared current: a vector turning 2x per loop with a 3x counter-turning wander; phase is spatial.
      const cx = (x0 + x2) * (0.5 / PX), cy = (y0 + y2) * (0.5 / PX);
      const p1 = 0.0042 * cx + 0.0029 * cy + sOff[j], p2 = 0.0031 * cy - 0.0055 * cx;
      const a1 = Math.cos(p1), b1 = Math.sin(p1), a2 = Math.cos(p2), b2 = Math.sin(p2);
      const u1c = c2 * a1 - s2 * b1, u1s = s2 * a1 + c2 * b1;   // angle 2Wt + p1
      const u2c = c3 * a2 + s3 * b2, u2s = b2 * c3 - a2 * s3;   // angle p2 - 3Wt
      let dx = 0.42 * u1c + 0.13 * u2c, dy = 0.42 * u1s + 0.13 * u2s;

      // Individual ellipse: circle (cos, ±sin) at k = 4..7 shaped by symmetric M = m I + q R(2α).
      const k = kD[j], pc = dC[j], ps = dS[j];
      const vc = HC[k] * pc - HS[k] * ps, vs = hand[j] * (HS[k] * pc + HC[k] * ps);
      const fl = w <= 2 ? 1 : w >= 6 ? 0 : (6 - w) * 0.25;      // thin marks: orbit hugs the stroke axis
      const m = 0.29 + 0.01 * fl, q = (0.06 + 0.07 * fl) / (t2 + EPS2);
      const cc = q * (tx * tx - ty * ty), ss = q * 2 * tx * ty;
      dx += (m + cc) * vc + ss * vs;
      dy += ss * vc + (m - cc) * vs;

      dx *= A; dy *= A;
      for (let p = 0; p < span; p += 2) {
        dst[o + p] = src[o + p] + dx;
        dst[o + p + 1] = src[o + p + 1] + dy;
      }
    }

    const out = st.out;
    for (const k in out) if (!(k in frame)) delete out[k];
    Object.assign(out, frame);
    out.path = dst;
    return out;
  };
}
