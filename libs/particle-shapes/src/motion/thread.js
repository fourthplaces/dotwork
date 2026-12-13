// A thin floating thread through the route orbs: centripetal Catmull-Rom spans with loops, slack and travelling waves.
// makeGoldenThread(X0, Y0, Z0, route, settings) -> { S, sample(th, ox, oy, oz, tx, ty, tz), anchorSamples }
// anchorSamples[j] is the sample index of route[j]'s centre; those samples equal the live orb centre exactly.
import { TAU, rngOf, makeInside } from './common.js';

export function makeGoldenThread(X0, Y0, Z0, route, settings) {
  const { seed } = settings;
  const N = X0.length, rnd = rngOf(seed);
  route = Array.from(route || []).filter((o) => o >= 0 && o < N);
  const d3 = (a, b) => Math.hypot(X0[a] - X0[b], Y0[a] - Y0[b], Z0[a] - Z0[b]);
  const inside = makeInside(settings);
  if (route.length < 1) return { S: 0, sample: () => {}, anchorSamples: new Int32Array(0) };
  const NS = route.length - 1, NSp = Math.max(NS, 1);
  const SLr = new Float64Array(NSp), SL3 = new Float64Array(NSp), Ssg = new Float64Array(NSp), Szs = new Float64Array(NSp);
  const Srx = new Float64Array(NSp), Sry = new Float64Array(NSp);
  // knot = orb centre (span -1) or a span-local point: A + (B-A)*f + n*v + z*w (n = stabilised in-plane normal of the span)
  const KSp = [], KOr = [], Kf = [], Kv = [], Kw = [], Ksz = [], Klp = [];
  const pushOrb = (o) => { KSp.push(-1); KOr.push(o); Kf.push(0); Kv.push(0); Kw.push(0); Ksz.push(0); Klp.push(0); };

  // one loose calligraphic loop (prolate trochoid: leaned, uneven, elongated, tilted into depth); pts in span units
  const loopKnots = (r, L, xs, span, R, sg, pts) => {
    const vv = span / TAU;
    const Ry = Math.min(R * (0.7 + 0.6 * r()), 0.6 * L, 82), Rx = Math.max(R * (0.45 + 0.9 * r()), vv * 2.3);
    const lean = (r() - 0.5) * 1.2, ecc = (r() - 0.5) * 0.7, beta = (r() - 0.5) * 2.2, rz = R * (r() - 0.5) * 1.1, kap = (r() - 0.5) * 0.9;
    const m = 6 + ((r() * 3) | 0), out = [];
    for (let j = 1; j < m; j++) {
      const p0 = (TAU * j) / m, p = p0 + kap * Math.sin(p0), y = Ry * (1 - Math.cos(p)) * (1 + ecc * Math.sin(p));
      out.push([xs + vv * p + Rx * Math.sin(p) + lean * y, sg * y * Math.cos(beta), sg * y * Math.sin(beta) + rz * Math.sin(p), R, 1]);
    }
    let lo = Infinity, hi = -Infinity;
    for (const q of out) { lo = Math.min(lo, q[0]); hi = Math.max(hi, q[0]); }
    const A = 0.1 * L, B = 0.9 * L;
    if (lo < A || hi > B) {
      const k = Math.min(1, (B - A) / (hi - lo)), c = (lo + hi) / 2, half = ((hi - lo) * k) / 2, cc = Math.min(B - half, Math.max(A + half, c));
      for (const q of out) q[0] = cc + (q[0] - c) * k;
    }
    for (const q of out) pts.push(q);
  };
  const genSpan = (i, kind, sg, sc) => {
    const r = rngOf(0xa11ce + i * 9973 + kind * 131), L = SLr[i], pts = [];
    const zj = (k) => Math.max(-60, Math.min(60, (r() - 0.5) * k * L * sc));
    if (kind === 0) { // barely-there bow (room for slack to open)
      pts.push([L * (0.4 + 0.2 * r()), sg * L * (0.03 + 0.05 * r()) * sc, zj(0.2), L * 0.06, 0]);
    } else if (kind === 1) { // slack sag, off-centre
      pts.push([L * (0.5 + (r() - 0.5) * 0.34), sg * L * (0.1 + 0.13 * r()) * sc, zj(0.4), L * 0.12 * sc, 0]);
    } else if (kind === 2) { // single loose loop, anywhere along the span
      const span = L * (0.22 + 0.3 * r()), xs = L * (0.3 + 0.4 * r()) - span / 2;
      loopKnots(r, L, xs, span, Math.min(78, Math.max(15, (0.2 + 0.22 * r()) * L)) * sc, sg, pts);
    } else if (kind === 3) { // two uneven loops, sometimes flipping side (long spans only)
      const R1 = Math.min(66, Math.max(15, (0.16 + 0.16 * r()) * L)) * sc, s2 = r() < 0.4 && L > 140 ? -sg : sg;
      loopKnots(r, L, L * (0.08 + 0.08 * r()), L * 0.26, R1, sg, pts);
      const p0 = pts.length;
      loopKnots(r, L, L * (0.52 + 0.08 * r()), L * 0.24, R1 * (0.35 + 0.45 * r()), s2, pts);
      if (pts[p0 - 1][0] > pts[p0][0]) for (let j = p0; j < pts.length; j++) pts[j][0] = Math.min(0.92 * L, pts[j][0] + (pts[p0 - 1][0] - pts[p0][0]) + 0.04 * L);
    } else if (kind === 4) { // long airy arc, asymmetric, sometimes an S
      const nk = L > 160 && r() < 0.6 ? 3 : 2, hA = Math.min(130, L * (0.14 + 0.22 * r())) * sc, flip = r() < 0.25;
      for (let j = 0; j < nk; j++) {
        const f = (j + 1) / (nk + 1) + (r() - 0.5) * 0.12, prof = Math.pow(Math.sin(Math.PI * f), 0.7) * (0.75 + 0.5 * r());
        pts.push([L * f, sg * hA * prof * (flip && j === nk - 1 ? -0.5 : 1), zj(0.45), hA, 0]);
      }
    } else if (kind === 5) { // hook / curl near one end
      const hh = Math.min(90, L * (0.16 + 0.16 * r())) * sc, atB = r() < 0.5, zz = zj(0.3);
      const H = [[0.36, 0.75], [0.78, 1.1], [0.9, 0.62], [0.7 + 0.06 * r(), 0.3 + 0.1 * r()]];
      const seq = atB ? H : H.map(([f, y]) => [1 - f, y]).reverse();
      for (const [f, y] of seq) pts.push([L * f, sg * hh * y * (0.85 + 0.3 * r()), zz * (0.5 + y), hh, 1]);
    } else if (kind === 6) { // uneven meander
      let s = sg;
      for (let j = 0; j < 3; j++) { pts.push([L * ((j + 0.7 + 0.6 * r()) / 4), s * L * (0.05 + 0.11 * r()) * sc, zj(0.3), L * 0.1, 0]); s = r() < 0.7 ? -s : s; }
    }
    if (kind === 2 || kind === 3) { // overall bow of the span under the loops
      const hb = L * 0.08 * r() * sc * sg, wb = (r() - 0.5) * 0.3 * L * sc;
      for (const q of pts) { const s = Math.sin((Math.PI * q[0]) / L); q[1] += hb * s; q[2] += wb * s; }
    }
    const a = route[i], b = route[i + 1];
    for (const q of pts) {
      const f = q[0] / L, dx = X0[b] - X0[a], dy = Y0[b] - Y0[a], dxy = Math.hypot(dx, dy) || 1;
      const m = 6 + q[3] * 0.25;
      for (const sx of [-1, 1]) for (const sy of [-1, 1]) {
        if (!inside(X0[a] + dx * f - (dy / dxy) * q[1] + sx * m, Y0[a] + dy * f + (dx / dxy) * q[1] + sy * m, Z0[a] + (Z0[b] - Z0[a]) * f + q[2])) return null;
      }
    }
    return pts;
  };

  const SP = new Array(NSp).fill(null), SU = new Int8Array(NSp), SG0 = new Float64Array(NSp);
  let prevCurly = false, curly = 0;
  const maxCurly = Math.max(1, Math.round(NS * 0.16));
  for (let i = 0; i < NS; i++) {
    const a = route[i], b = route[i + 1], L = Math.hypot(X0[b] - X0[a], Y0[b] - Y0[a]) || 1;
    SLr[i] = L; SL3[i] = Math.max(1, d3(a, b)); Srx[i] = (X0[b] - X0[a]) / L; Sry[i] = (Y0[b] - Y0[a]) / L;
    const mx = (X0[a] + X0[b]) / 2, my = (Y0[a] + Y0[b]) / 2, nx = -Sry[i], ny = Srx[i];
    const sIn = mx * nx + my * ny > 0 ? -1 : 1, rm = Math.hypot(mx, my);
    const sg = rm > 240 && rnd() < 0.65 ? sIn : rnd() < 0.5 ? 1 : -1, pk = rnd(), canCurl = !prevCurly && curly < maxCurly;
    let kind;
    if (L < 26) kind = -1;
    else if (L < 45) kind = pk < 0.55 ? 0 : 1;
    else if (L < 110) kind = pk < 0.3 ? 0 : pk < 0.52 ? 1 : pk < 0.72 ? 4 : pk < 0.82 ? 6 : pk < 0.91 ? (canCurl ? 5 : 4) : canCurl ? 2 : 1;
    else kind = pk < 0.42 ? 4 : pk < 0.6 ? 6 : pk < 0.74 ? (canCurl ? 5 : 4) : pk < 0.9 ? (canCurl ? 2 : 4) : canCurl && L > 140 ? 3 : 4;
    let pts = null, used = kind;
    for (const sc of [1, 0.75, 0.55]) {
      for (const s of [sg, -sg]) { pts = kind < 0 ? [] : genSpan(i, kind, s, sc); if (pts) { Ssg[i] = s; break; } }
      if (pts) break;
    }
    if (!pts) { pts = genSpan(i, 0, sIn, 0.5) || []; used = 0; Ssg[i] = sIn; }
    if (!Ssg[i]) Ssg[i] = sg;
    Szs[i] = rnd() < 0.5 ? 1 : -1;
    prevCurly = used === 2 || used === 3 || used === 5;
    if (prevCurly) curly++;
    SP[i] = pts; SU[i] = used; SG0[i] = sg;
  }
  // loopy pass: upgrade many eligible spans (rest length >= 38) to real calligraphic loops (kind 2 / 3), seeded per span.
  // Hooks become loops first; a loop may sit next to another only sometimes, and never three in a row (clear gaps).
  const isL = new Uint8Array(NSp + 2), bad = new Uint8Array(NSp), cand = [];
  const target = Math.round(NS * 0.28);
  let loops = 0;
  for (let i = 0; i < NS; i++) {
    if (SU[i] === 2 || SU[i] === 3) { isL[i] = 1; loops++; continue; }
    if (SLr[i] < 38) continue;
    const r = rngOf(0x100b5 + i * 7907);
    cand.push([i, r() + (SU[i] === 5 ? 2 : 0), r(), r()]);
  }
  cand.sort((p, q) => q[1] - p[1]);
  for (let pass = 0; pass < 2; pass++) {
    for (const c of cand) {
      if (loops >= target) break;
      const i = c[0];
      if (isL[i] || bad[i]) continue;
      const nl = i > 0 && isL[i - 1] ? (i > 1 && isL[i - 2] ? 2 : 1) : 0, nr = isL[i + 1] ? (isL[i + 2] ? 2 : 1) : 0;
      if (nl + nr > 1) continue; // at most two loopy spans in a row
      if (pass === 0 && nl + nr > 0 && c[2] > 0.4) continue; // beside another loop only sometimes
      const kind = SLr[i] >= 105 && c[3] < 0.4 ? 3 : 2, s0 = SG0[i] || 1;
      let pts = null;
      for (const sc of [1, 0.75, 0.55]) {
        for (const s of [s0, -s0]) { pts = genSpan(i, kind, s, sc); if (pts) { Ssg[i] = s; break; } }
        if (pts) break;
      }
      if (!pts) { bad[i] = 1; continue; } // would leave the frame: keep its original shape
      SP[i] = pts; SU[i] = kind; isL[i] = 1; loops++;
    }
  }
  pushOrb(route[0]);
  for (let i = 0; i < NS; i++) {
    const L = SLr[i];
    for (const q of SP[i]) { KSp.push(i); KOr.push(-1); Kf.push(q[0] / L); Kv.push(q[1]); Kw.push(q[2]); Ksz.push(q[3]); Klp.push(q[4]); }
    pushOrb(route[i + 1]);
  }
  const NK = KSp.length;
  const kS = Int32Array.from(KSp), kO = Int32Array.from(KOr), kF = Float64Array.from(Kf), kV = Float64Array.from(Kv), kW = Float64Array.from(Kw);
  const kL = Uint8Array.from(Klp);
  const kx = new Float64Array(NK), ky = new Float64Array(NK), kz = new Float64Array(NK);

  // per-span slow shape dynamics: [size, tilt into depth, lean]; integer harmonics 3..8 (18-48 s), seeded phases
  const gN = new Float64Array(NSp * 3), gP = new Float64Array(NSp * 3), gA = new Float64Array(NSp * 3);
  for (let i = 0; i < NS; i++) {
    const r = rngOf(0x51ce5 + i * 4483), j = i * 3, big = Math.min(1, Math.max(0, (SLr[i] - 26) / 50));
    gN[j] = 3 + ((r() * 5) | 0); gN[j + 1] = 3 + ((r() * 5) | 0); gN[j + 2] = 4 + ((r() * 5) | 0);
    if (gN[j + 1] === gN[j]) gN[j + 1]++;
    for (let c = 0; c < 3; c++) gP[j + c] = r() * TAU;
    gA[j] = (0.1 + 0.08 * r()) * big; gA[j + 1] = (0.3 + 0.3 * r()) * big; gA[j + 2] = (0.1 + 0.12 * r()) * big;
  }

  const knots = (th, ox, oy, oz, live) => {
    for (let k = 0; k < NK; k++) {
      const i = kS[k];
      if (i < 0) { const o = kO[k]; kx[k] = ox[o]; ky[k] = oy[o]; kz[k] = oz[o]; continue; }
      const a = route[i], b = route[i + 1], ax = ox[a], ay = oy[a], az = oz[a], dx = ox[b] - ax, dy = oy[b] - ay, dz = oz[b] - az;
      // normal from the current span biased toward its rest direction: no flips when the orbs pass close
      const bx = dx + Srx[i] * SLr[i] * 0.3, by = dy + Sry[i] * SLr[i] * 0.3, bl = Math.hypot(bx, by) || 1, nx = -by / bl, ny = bx / bl;
      let f = kF[k], v = kV[k], w = kW[k];
      if (live) {
        // real slack: knots open as the orbs drift closer, draw taut (flatter loops) as they pull apart
        const lc = Math.hypot(dx, dy, dz), L3 = SL3[i], g = 1 + 0.85 * Math.tanh(2.6 * (1 - lc / L3));
        const sl = Math.max(0, L3 * L3 - lc * lc), ex = 0.42 * (Math.sqrt(sl + 16) - 4) * Math.sin(Math.PI * f);
        v = v * g + Ssg[i] * ex; w = w * g + Szs[i] * 0.35 * ex;
        // loops and bows keep changing size, tilt into depth and lean: one coherent slow gesture per span (all of a
        // span's knots share it, so the shape stays calligraphic; the travelling waves are added on the sampled curve)
        const j = i * 3, sz = 0.97 + gA[j] * Math.sin(gN[j] * th + gP[j]), tl = gA[j + 1] * Math.sin(gN[j + 1] * th + gP[j + 1]);
        const ct = Math.cos(tl), st = Math.sin(tl), v1 = v * sz, w1 = w * sz;
        v = v1 * ct - w1 * st; w = v1 * st + w1 * ct;
        f += (gA[j + 2] * Math.sin(gN[j + 2] * th + gP[j + 2]) * Math.abs(kV[k])) / SLr[i];
      }
      kx[k] = ax + dx * f + nx * v; ky[k] = ay + dy * f + ny * v; kz[k] = az + dz * f + w;
    }
  };

  // rest layout: sample counts (denser through loops / hooks)
  knots(0, X0, Y0, Z0, false);
  const seg = new Float64Array(Math.max(NK - 1, 1));
  let tot = 0;
  for (let k = 0; k + 1 < NK; k++) {
    const l = Math.hypot(kx[k + 1] - kx[k], ky[k + 1] - ky[k], kz[k + 1] - kz[k]);
    seg[k] = l * (kL[k] || kL[k + 1] ? 1.35 : 1);
    tot += seg[k];
  }
  const CNT = new Int32Array(Math.max(NK - 1, 1));
  let S = 1;
  for (let k = 0; k + 1 < NK; k++) { CNT[k] = Math.max(2, Math.round((6600 * seg[k]) / (tot || 1))); S += CNT[k]; }

  // centripetal Catmull-Rom through the current knots (kx, ky, kz) -> S samples
  const curve = (tx, ty, tz) => {
    let s = 0;
    for (let k = 0; k + 1 < NK; k++) {
      const i1 = k, i2 = k + 1;
      const x1 = kx[i1], y1 = ky[i1], z1 = kz[i1], x2 = kx[i2], y2 = ky[i2], z2 = kz[i2];
      const x0 = k > 0 ? kx[k - 1] : 2 * x1 - x2, y0 = k > 0 ? ky[k - 1] : 2 * y1 - y2, z0 = k > 0 ? kz[k - 1] : 2 * z1 - z2;
      const x3 = k + 2 < NK ? kx[k + 2] : 2 * x2 - x1, y3 = k + 2 < NK ? ky[k + 2] : 2 * y2 - y1, z3 = k + 2 < NK ? kz[k + 2] : 2 * z2 - z1;
      const t1 = Math.max(1e-3, Math.sqrt(Math.hypot(x1 - x0, y1 - y0, z1 - z0)));
      const t2 = t1 + Math.max(1e-3, Math.sqrt(Math.hypot(x2 - x1, y2 - y1, z2 - z1)));
      const t3 = t2 + Math.max(1e-3, Math.sqrt(Math.hypot(x3 - x2, y3 - y2, z3 - z2)));
      const n = CNT[k];
      for (let q = 0; q < n; q++, s++) {
        const t = t1 + ((t2 - t1) * q) / n;
        const p = (A, B, C, D) => { // centripetal Catmull-Rom (Barry-Goldman)
          const a1 = ((t1 - t) * A + t * B) / t1, a2 = ((t2 - t) * B + (t - t1) * C) / (t2 - t1), a3 = ((t3 - t) * C + (t - t2) * D) / (t3 - t2);
          const b1 = ((t2 - t) * a1 + t * a2) / t2, b2 = ((t3 - t) * a2 + (t - t1) * a3) / (t3 - t1);
          return ((t2 - t) * b1 + (t - t1) * b2) / (t2 - t1);
        };
        tx[s] = p(x0, x1, x2, x3); ty[s] = p(y0, y1, y2, y3); tz[s] = p(z0, z1, z2, z3);
      }
    }
    tx[s] = kx[NK - 1]; ty[s] = ky[NK - 1]; tz[s] = kz[NK - 1];
  };

  // sample index of every threaded orb centre, in route order (anchorSamples[j] <-> route[j])
  const anchorSamples = new Int32Array(NS + 1);
  for (let k = 0, s = 0, j = 0; k < NK; k++) { if (kS[k] < 0) anchorSamples[j++] = s; if (k + 1 < NK) s += CNT[k]; }

  // ---- the dance: per-span travelling waves on the sampled curve, phased by rest arc position so they run along the
  // thread. Per sample: envelope (0 with zero slope at both centres: contacts stay exact and smooth) and the cos / sin
  // of three spatial phases; per span: amplitude (roomy spans 8-15 px, short ones tight), handedness, and six integer
  // harmonics + phases: [in-plane wave, in-plane second wave, in-plane drift, depth wave, depth second wave, depth
  // drift]. Waves use harmonics 10..18 (8-14.4 s per cycle of the 144 s loop), drifts 3..7 (20-48 s). Displacement
  // axes are the span's fixed REST frame, so nothing can flip or jump when two orbs pass close.
  const wE = new Float32Array(S), wC1 = new Float32Array(S), wS1 = new Float32Array(S), wC2 = new Float32Array(S), wS2 = new Float32Array(S);
  const wC3 = new Float32Array(S), wS3 = new Float32Array(S);
  const wA = new Float64Array(NSp), wH = new Float64Array(NSp), wN = new Float64Array(NSp * 6), wP = new Float64Array(NSp * 6);
  {
    const rx = new Float64Array(S), ry = new Float64Array(S), rz = new Float64Array(S), cum = new Float64Array(S);
    curve(rx, ry, rz); // rest curve (the knots still hold the rest layout)
    const FAST = [10, 11, 12, 13, 14, 15, 16, 17, 18], SLOW = [3, 4, 5, 6, 7];
    for (let i = 0; i < NS; i++) {
      const sb = anchorSamples[i], se = anchorSamples[i + 1], r = rngOf(0x90fd17 + i * 6151), j = i * 6;
      const pk = (arr, ...not) => { const a = arr.filter((n) => !not.includes(n)); return a[(r() * a.length) | 0]; };
      let arc = 0;
      for (let s = sb + 1; s <= se; s++) { arc += Math.hypot(rx[s] - rx[s - 1], ry[s] - ry[s - 1], rz[s] - rz[s - 1]); cum[s] = arc; }
      arc = Math.max(arc, 1e-3);
      const lam1 = Math.max(105 + 60 * r(), 0.45 * arc), lam2 = lam1 * (1.45 + 0.5 * r());
      const k1 = ((r() < 0.5 ? -1 : 1) * TAU) / lam1, k2 = ((r() < 0.5 ? -1 : 1) * TAU) / lam2, k3 = (Math.PI * (0.5 + 0.6 * r())) / arc;
      for (let s = sb + 1; s < se; s++) {
        const c = Math.cos((Math.PI * cum[s]) / arc), c2 = c * c;
        wE[s] = 1 - c2 * c2;
        wC1[s] = Math.cos(k1 * cum[s]); wS1[s] = Math.sin(k1 * cum[s]);
        wC2[s] = Math.cos(k2 * cum[s]); wS2[s] = Math.sin(k2 * cum[s]);
        wC3[s] = Math.cos(k3 * cum[s]); wS3[s] = Math.sin(k3 * cum[s]);
      }
      let A = Math.min(12.5, 0.11 * Math.max(0, SL3[i] - 14)) * (0.82 + 0.22 * r());
      for (let tries = 0; tries < 6 && A > 0.4; tries++) { // stay inside the frame (same rule as the span shapes)
        let ok = true;
        for (let s = sb + 1; s < se && ok; s += 3) {
          if (!inside(rx[s], ry[s], rz[s])) continue;
          const m = 1.5 * A * wE[s] + 2;
          ok = inside(rx[s] - m, ry[s] - m, rz[s]) && inside(rx[s] + m, ry[s] - m, rz[s]) && inside(rx[s] - m, ry[s] + m, rz[s]) && inside(rx[s] + m, ry[s] + m, rz[s]);
        }
        if (ok) break;
        A *= 0.65;
      }
      wA[i] = A; wH[i] = r() < 0.5 ? -1 : 1;
      const f1 = pk(FAST), f2 = pk(FAST, f1), f4 = pk(FAST, f1, f2), f5 = pk(FAST, f1, f2, f4), sl1 = pk(SLOW), sl2 = pk(SLOW, sl1);
      wN[j] = f1; wN[j + 1] = f2; wN[j + 2] = sl1; wN[j + 3] = f4; wN[j + 4] = f5; wN[j + 5] = sl2;
      for (let c = 0; c < 6; c++) wP[j + c] = r() * TAU;
    }
  }

  const sample = (th, ox, oy, oz, tx, ty, tz) => {
    th = +th || 0;
    knots(th, ox, oy, oz, true);
    curve(tx, ty, tz);
    for (let i = 0; i < NS; i++) {
      const sb = anchorSamples[i], se = anchorSamples[i + 1], a = route[i], b = route[i + 1], A0 = wA[i];
      if (A0 > 0.05) {
        // supple while slack, tighter as the span is drawn taut (smooth in the live length, also through zero)
        const lc = Math.hypot(ox[b] - ox[a], oy[b] - oy[a], oz[b] - oz[a]);
        const A = A0 * (0.62 + 0.38 * Math.tanh(4 * (1.2 - lc / SL3[i])));
        const j = i * 6;
        const q1 = wN[j] * th + wP[j], q2 = wN[j + 1] * th + wP[j + 1], q3 = wN[j + 2] * th + wP[j + 2];
        const q4 = wN[j + 3] * th + wP[j + 3], q5 = wN[j + 4] * th + wP[j + 4], q6 = wN[j + 5] * th + wP[j + 5];
        const c1 = Math.cos(q1), s1 = Math.sin(q1), c2 = Math.cos(q2), s2 = Math.sin(q2), c3 = Math.cos(q3), s3 = Math.sin(q3);
        const c4 = Math.cos(q4), s4 = Math.sin(q4), c5 = Math.cos(q5), s5 = Math.sin(q5), c6 = Math.cos(q6), s6 = Math.sin(q6);
        const ux = Srx[i], uy = Sry[i], nx = -uy, ny = ux, hd = 0.42 * wH[i];
        for (let s = sb + 1; s < se; s++) {
          const e = A * wE[s], C1 = wC1[s], S1 = wS1[s], C2 = wC2[s], S2 = wS2[s], C3 = wC3[s], S3 = wS3[s];
          // sin(phase(s) - n th - p): travelling; the along-thread term is the main wave's quadrature (rolling curl)
          const dn = e * (0.62 * (S1 * c1 - C1 * s1) + 0.34 * (S2 * c2 - C2 * s2) + 0.5 * (S3 * c3 - C3 * s3));
          const dt = e * hd * (C1 * c1 + S1 * s1);
          tx[s] += nx * dn + ux * dt; ty[s] += ny * dn + uy * dt;
          tz[s] += e * (0.7 * (S2 * c4 - C2 * s4) + 0.4 * (S1 * c5 - C1 * s5) + 0.55 * (S3 * c6 - C3 * s6));
        }
      }
      tx[sb] = ox[a]; ty[sb] = oy[a]; tz[sb] = oz[a]; // centre contact: exactly the live orb centre
    }
    const o = route[NS];
    tx[S - 1] = ox[o]; ty[S - 1] = oy[o]; tz[S - 1] = oz[o];
  };

  return { S, sample, anchorSamples };
}
