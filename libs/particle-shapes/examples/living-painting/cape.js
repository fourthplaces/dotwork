/* ============================================================
   CAPE FLOW: a few flicks of gold paint running down a traveler's cloak.

   Pure (no DOM, no state between calls). interpret.js reads one character layer's cloak samples
   and pivots into page units (y down), and calls:

     capeFolds({ neck, pivot, joints, xs, ys, vs, rgb })  -> folds (2-3), or [] without a cloak
     capeMarks(folds, { count, seed, period })              -> marks (fixed count, fixed order)
     capeFlick(mark, fold, t, unit, out)                    -> the mark's 3 places, fade, colour

   A fold is a piecewise cubic through four via points (the neck, two points down a fold of the
   cloth guided by the cloak's pivot/joints and samples, the hem), plus a short drift curling
   off the hem, sampled once into an arc-length table. A mark travels its fold once per `period`
   (slowing as it goes), over its own `life` (6.5-9 s); outside its life it waits unseen at the
   neck, so the loop has no seam. Everything is a function of t: seekable and deterministic.
   ============================================================ */

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const lerp = (a, b, t) => a + (b - a) * t;
const frac = v => v - Math.floor(v);
const hash = (a, b, c = 0) => {
  let h = Math.imul(a | 0, 0x2c1b3c6d) ^ Math.imul(b | 0, 0x297a2d39) ^ Math.imul(c | 0, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const mix2 = (p, q, t) => [lerp(p[0], q[0], t), lerp(p[1], q[1], t)];
const unitv = (x, y) => { const l = Math.hypot(x, y) || 1; return [x / l, y / l]; };

const CUBIC = 40; // stations on the cubic
const TAIL = 10; // stations on the drift off the hem

/**
 * The cloak's folds, read from its samples and the figure's pivots (page units, y down).
 *   neck    [x, y]  where the cloak is fastened (the head pivot)
 *   pivot   [x, y]  the cloak's own swing pivot (optional: the top of the cloak)
 *   joints  [[x, y], ...] the cloak's swing joints, top to bottom (optional)
 *   xs, ys  cloak sample positions; vs: their relative brightness 0..1; rgb: [r, g, b] each (opt.)
 * Returns up to three folds: the outer sweep to the trailing edge, the long roll to the hem, and
 * one between them; [] without enough cloak.
 */
export function capeFolds({ neck, pivot, joints = [], xs, ys, vs, rgb } = {}) {
  const n = Math.min(xs?.length || 0, ys?.length || 0);
  if (n < 8 || !neck) return [];
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, cx = 0;
  for (let i = 0; i < n; i++) {
    x0 = Math.min(x0, xs[i]); x1 = Math.max(x1, xs[i]); y0 = Math.min(y0, ys[i]); y1 = Math.max(y1, ys[i]);
    cx += xs[i] / n;
  }
  const bw = Math.max(1e-6, x1 - x0), bh = Math.max(1e-6, y1 - y0);
  const side = cx < neck[0] ? -1 : 1; // the cloak trails to this side of the neck
  const band = keep => {
    let sx = 0, sy = 0, c = 0;
    for (let i = 0; i < n; i++) if (keep(i)) { sx += xs[i]; sy += ys[i]; c++; }
    return c ? [sx / c, sy / c] : null;
  };
  const N = [neck[0], neck[1]];
  // trailing edge (the outermost band) and hem (the lowest band)
  const E = band(i => (side < 0 ? xs[i] <= x0 + 0.12 * bw : xs[i] >= x1 - 0.12 * bw));
  const B = band(i => ys[i] >= y1 - 0.12 * bh);
  const C = pivot || band(i => ys[i] <= y0 + 0.15 * bh);
  const span = Math.hypot(E[0] - N[0], E[1] - N[1]) || bh;
  const EB = mix2(E, B, 0.5);
  const js = (joints || []).filter(q => Array.isArray(q));
  const J1 = js[0] || mix2(C, EB, 0.45);
  const J2 = js[1] || (js[0] ? mix2(J1, B, 0.5) : mix2(C, EB, 0.8));

  // keep a control point on the fabric: pulled most of the way to the nearest sample if it is off
  const onCloth = p => {
    let best = Infinity, bx = p[0], by = p[1];
    for (let i = 0; i < n; i++) {
      const d = Math.hypot(xs[i] - p[0], ys[i] - p[1]);
      if (d < best) { best = d; bx = xs[i]; by = ys[i]; }
    }
    return best > 0.06 * span ? mix2(p, [bx, by], 0.7) : p;
  };
  const off = (p, ax, ay) => [p[0] + side * ax * span, p[1] + ay * span]; // ax > 0: outward
  // A: down the outer sweep, out to the trailing edge, then curling off beyond the hem
  const A = [N, onCloth(off(mix2(N, C, 0.75), 0, 0.1)), onCloth(off(J1, -0.07, 0.06)), onCloth(E)];
  // B: the long roll, nearly straight down from the neck, then out along the hem
  const Bf = [off(N, 0.03, 0.07), onCloth(off(N, 0.065, 0.44)), onCloth(off(J2, -0.09, 0.15)), onCloth(B)];
  // between: a third fold, set a little lower at the neck (staggered)
  const M = [0, 1, 2, 3].map(k => (k ? onCloth(mix2(A[k], Bf[k], 0.5)) : off(mix2(A[0], Bf[0], 0.5), 0, 0.035)));

  const folds = [];
  for (const [P, tail] of [[A, 0.22], [Bf, 0.18], [M, 0.2]]) folds.push(route(P, tail * span, { n, xs, ys, vs, rgb, r: 0.05 * span }));
  return folds;
}

// one fold: a piecewise cubic (Hermite, Catmull-Rom tangents) through its four via points, then
// its drift, sampled into stations with cumulative length, local brightness and source colour
function route(Q, tailLen, cloth) {
  const [p0, p1, p2, p3] = Q;
  const K = CUBIC + TAIL, pts = new Float64Array(K * 2);
  const seg = [0, 1, 2].map(i => Math.hypot(Q[i + 1][0] - Q[i][0], Q[i + 1][1] - Q[i][1]));
  const tangent = i => {
    const a = Q[Math.max(0, i - 1)], b = Q[Math.min(3, i + 1)], s = i === 0 || i === 3 ? 1 : 0.5;
    let tx = (b[0] - a[0]) * s, ty = (b[1] - a[1]) * s;
    // never longer than the shorter neighbouring segment (no loops where segments differ a lot)
    const cap = 1.2 * Math.min(seg[Math.max(0, i - 1)], seg[Math.min(2, i)]), l = Math.hypot(tx, ty);
    if (l > cap && l > 0) { tx *= cap / l; ty *= cap / l; }
    return [tx, ty];
  };
  const M = [0, 1, 2, 3].map(tangent);
  for (let k = 0; k < CUBIC; k++) {
    const g = (k / (CUBIC - 1)) * 3, i = Math.min(2, Math.floor(g)), s = g - i, s2 = s * s, s3 = s2 * s;
    const h00 = 2 * s3 - 3 * s2 + 1, h10 = s3 - 2 * s2 + s, h01 = -2 * s3 + 3 * s2, h11 = s3 - s2;
    for (let q = 0; q < 2; q++) pts[k * 2 + q] = h00 * Q[i][q] + h10 * M[i][q] + h01 * Q[i + 1][q] + h11 * M[i + 1][q];
  }
  // off the hem: along the end tangent turned toward the ground, falling a little as it goes
  const [ex, ey] = unitv(p3[0] - p2[0], p3[1] - p2[1]);
  const [dx, dy] = unitv(ex, ey + 0.9);
  for (let q = 1; q <= TAIL; q++) {
    const e = q / TAIL, k = CUBIC - 1 + q;
    pts[k * 2] = p3[0] + dx * e * tailLen;
    pts[k * 2 + 1] = p3[1] + dy * e * tailLen + 0.3 * tailLen * e * e;
  }
  const cum = new Float64Array(K);
  for (let k = 1; k < K; k++) cum[k] = cum[k - 1] + Math.hypot(pts[k * 2] - pts[k * 2 - 2], pts[k * 2 + 1] - pts[k * 2 - 1]);
  // the cloth under each station (the drift keeps the hem's): brightness 0..1 and source colour
  const shade = new Float32Array(K), col = new Float32Array(K * 3);
  const { n, xs, ys, vs, rgb, r } = cloth;
  for (let k = 0; k < K; k++) {
    if (k >= CUBIC) { shade[k] = shade[CUBIC - 1]; for (let c = 0; c < 3; c++) col[k * 3 + c] = col[(CUBIC - 1) * 3 + c]; continue; }
    const x = pts[k * 2], y = pts[k * 2 + 1];
    let s = 0, w = 0, cr = 0, cg = 0, cb = 0, best = Infinity, bi = 0;
    for (let i = 0; i < n; i++) {
      const d = Math.hypot(xs[i] - x, ys[i] - y);
      if (d < best) { best = d; bi = i; }
      if (d > r) continue;
      const q = 1 - d / r;
      s += q * (vs?.[i] ?? 0.5); w += q;
      const c3 = rgb?.[i] || [200, 140, 40];
      cr += q * c3[0]; cg += q * c3[1]; cb += q * c3[2];
    }
    if (w > 0) { shade[k] = s / w; col[k * 3] = cr / w; col[k * 3 + 1] = cg / w; col[k * 3 + 2] = cb / w; }
    else {
      shade[k] = vs?.[bi] ?? 0.5;
      const c3 = rgb?.[bi] || [200, 140, 40];
      col[k * 3] = c3[0]; col[k * 3 + 1] = c3[1]; col[k * 3 + 2] = c3[2];
    }
  }
  return { pts, cum, on: cum[CUBIC - 1], total: cum[K - 1], shade, col, stations: K, ends: [p0, p1, p2, p3] };
}

// a fold at distance d along it -> RO = [x, y, tangent x, y, shade, r, g, b]
const RO = new Float64Array(8);
export function routeAt(fold, d, out = RO) {
  const { pts, cum, stations: K } = fold;
  d = clamp(d, 0, cum[K - 1]);
  let lo = 0, hi = K - 1;
  while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (cum[mid] <= d) lo = mid; else hi = mid; }
  const seg = cum[hi] - cum[lo] || 1, u = clamp((d - cum[lo]) / seg, 0, 1);
  const ax = pts[lo * 2], ay = pts[lo * 2 + 1], bx = pts[hi * 2], by = pts[hi * 2 + 1];
  out[0] = lerp(ax, bx, u); out[1] = lerp(ay, by, u);
  const tl = Math.hypot(bx - ax, by - ay) || 1;
  out[2] = (bx - ax) / tl; out[3] = (by - ay) / tl;
  out[4] = lerp(fold.shade[lo], fold.shade[hi], u);
  for (let c = 0; c < 3; c++) out[5 + c] = lerp(fold.col[lo * 3 + c], fold.col[hi * 3 + c], u);
  return out;
}

/**
 * The marks: `count` flicks shared over the folds (the outer sweep gets the most), each with its
 * own life (6.5-9 s), staggered phase, length (3-8 px) and width (1.8-3.6 px), a highlight or a
 * deeper ochre shadow. Lengths and widths are in viewer px; capeFlick scales them by `unit`.
 */
export function capeMarks(folds, { count = 26, seed = 0, period = 12 } = {}) {
  if (!folds?.length) return [];
  const order = folds.length >= 3 ? [0, 1, 0, 2] : folds.length === 2 ? [0, 1] : [0];
  const marks = [];
  for (let j = 0; j < count; j++) {
    const h = q => hash(seed, j, q);
    marks.push({
      fold: order[j % order.length],
      period,
      life: 6.5 + 2.5 * h(1),
      phase: frac(j * 0.6180339887 + 0.07 * h(2)),
      len: 3 + 5 * h(3),
      wid: 1.8 + 1.8 * h(4),
      shadow: h(5) < 0.3, // a deeper ochre stroke among the highlights
      peak: 0.78 + 0.22 * h(6),
      start: 0.05 * h(7), // share of the fold it begins at (not all exactly at the neck)
      side: (h(8) - 0.5) * 2.4, // px off the fold's centre line
      tone: h(9),
    });
  }
  return marks;
}

// slowing as it goes: speed 1.3 at the neck, 0.7 at the end of its life
const ease = s => s * (1.3 - 0.3 * s);

/**
 * One mark at time t: out = [x0, y0, x1, y1, x2, y2 (tail .. dot), fade, shade, ax, ay, r, g, b]
 * (ax, ay: where it sits on the cloth, clamped to the hem, for the cloth's own motion; r, g, b:
 * the cloth's source colour under it). Unseen outside its life, waiting at its start.
 */
export function capeFlick(mark, fold, t, unit, out) {
  const u = frac(t / mark.period + mark.phase), s = (u * mark.period) / mark.life;
  const live = s < 1;
  const d = fold.total * (mark.start + (1 - mark.start) * (live ? ease(s) : 0));
  out[6] = live ? mark.peak * smooth(0, 0.12, s) * (1 - smooth(0.8, 1, s)) : 0;
  const half = (mark.len * unit) / 2, side = mark.side * unit;
  for (let k = 0; k < 3; k++) {
    const p = routeAt(fold, d - (2 - k) * half);
    out[k * 2] = p[0] - p[3] * side;
    out[k * 2 + 1] = p[1] + p[2] * side;
    if (k === 2) { out[7] = p[4]; out[10] = p[5]; out[11] = p[6]; out[12] = p[7]; }
  }
  const a = routeAt(fold, Math.min(d, fold.on));
  out[8] = a[0]; out[9] = a[1];
  return out;
}
