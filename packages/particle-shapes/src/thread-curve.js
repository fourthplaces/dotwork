/* ============================================================
   A LIVE THREAD'S CURVE: exact 3D C2 spline through moving anchors

   A thread is its own entity, and this is its curve logic — shared verbatim by the processor
   (held-at.js) and the graphics card (card-scene.js): one description, two workers-out.

   Given the live 3D centres of the actors it follows at a moment, it:
     1. Optionally inserts chord-relative airy loops on spans wider than "loopGap", so loops
        sway and breathe naturally as the anchored orbs drift.
     2. Solves an exact centripetal C2 cubic spline (periodic when looped, natural when open)
        passing mathematically through EVERY live anchor point with zero sharp edges.
     3. Resamples uniformly by 3D arc length into THREAD_SAMPLES entries of (x, y, z, tangAng),
        ready for CPU evaluation and a single 8 KB GPU texture upload.
   ============================================================ */
import { TAU } from './page.js';
import { chanceOf, sourceOf } from './chance.js';

const THREAD_SAMPLES = 1024;

// Deterministic hash in [0, 1) for stable per-span loop decisions across every frame.
const spanHash = (seed, idx) => chanceOf(seed >>> 0, idx + 1);

function solveTridiagonal(a, b, c, d) {
  const n = d.length;
  const cp = new Float64Array(n);
  const dp = new Float64Array(n);
  const x = new Float64Array(n);
  cp[0] = c[0] / b[0];
  dp[0] = d[0] / b[0];
  for (let i = 1; i < n; i++) {
    const denom = b[i] - a[i] * cp[i - 1];
    cp[i] = c[i] / denom;
    dp[i] = (d[i] - a[i] * dp[i - 1]) / denom;
  }
  x[n - 1] = dp[n - 1];
  for (let i = n - 2; i >= 0; i--) x[i] = dp[i] - cp[i] * x[i + 1];
  return x;
}

function solveCyclicTridiagonal(a, b, c, d) {
  const n = d.length;
  if (n <= 2) return solveTridiagonal(a, b, c, d);
  const gamma = -b[0];
  const bb = Float64Array.from(b);
  bb[0] -= gamma;
  bb[n - 1] -= (c[n - 1] * a[0]) / gamma;
  const z = solveTridiagonal(a, bb, c, d);
  const u = new Float64Array(n);
  u[0] = gamma;
  u[n - 1] = c[n - 1];
  const q = solveTridiagonal(a, bb, c, u);
  const vDotZ = z[0] + (a[0] / gamma) * z[n - 1];
  const vDotQ = q[0] + (a[0] / gamma) * q[n - 1];
  const factor = vDotZ / (1 + vDotQ);
  const x = new Float64Array(n);
  for (let i = 0; i < n; i++) x[i] = z[i] - factor * q[i];
  return x;
}

function solvePeriodicSpline1D(vals, h) {
  const n = vals.length;
  const a = new Float64Array(n);
  const b = new Float64Array(n);
  const c = new Float64Array(n);
  const rhs = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const im = (i - 1 + n) % n;
    const ip = (i + 1) % n;
    const hm = h[im], hi = h[i];
    a[i] = hm;
    b[i] = 2 * (hm + hi);
    c[i] = hi;
    rhs[i] = 6 * ((vals[ip] - vals[i]) / hi - (vals[i] - vals[im]) / hm);
  }
  return solveCyclicTridiagonal(a, b, c, rhs);
}

function solveNaturalSpline1D(vals, h) {
  const n = vals.length;
  const M = new Float64Array(n);
  if (n <= 2) return M;
  const m = n - 2;
  const a = new Float64Array(m);
  const b = new Float64Array(m);
  const c = new Float64Array(m);
  const rhs = new Float64Array(m);
  for (let j = 0; j < m; j++) {
    const i = j + 1;
    const hm = h[i - 1], hi = h[i];
    a[j] = hm;
    b[j] = 2 * (hm + hi);
    c[j] = hi;
    rhs[j] = 6 * ((vals[i + 1] - vals[i]) / hi - (vals[i] - vals[i - 1]) / hm);
  }
  const inner = solveTridiagonal(a, b, c, rhs);
  for (let j = 0; j < m; j++) M[j + 1] = inner[j];
  return M;
}

// Compute a time-invariant loop plan ONCE from rest anchors so loop topology (which spans have
// loops, and which side each loop bows toward) NEVER pops or flips as orbs drift freely in 3D!
function planThreadLoops(restAnchors, curve = {}) {
  const n = restAnchors.length;
  const loops = curve.loops || 0;
  const loopSize = curve.loopSize || 0.04;
  const loopGap = curve.loopGap || 0.10;
  const seed = curve.seed || 1;
  const closed = curve.loop !== false;
  if (!(loops > 0) || n < 2) return null;

  let cx = 0, cy = 0;
  for (let i = 0; i < n; i++) {
    cx += restAnchors[i][0];
    cy += restAnchors[i][1];
  }
  cx /= n;
  cy /= n;

  const spans = closed ? n : n - 1;
  const plan = new Array(spans);
  for (let i = 0; i < spans; i++) {
    const a = restAnchors[i];
    const b = restAnchors[(i + 1) % n];
    const dx = b[0] - a[0], dy = b[1] - a[1];
    const len2 = Math.hypot(dx, dy);
    if (len2 <= loopGap) {
      plan[i] = { kind: 0, side: 1, radius: 0, zTilt: 0 };
      continue;
    }
    const tx = dx / len2, ty = dy / len2;
    const mx = (a[0] + b[0]) * 0.5, my = (a[1] + b[1]) * 0.5;
    const rx = mx - cx, ry = my - cy;
    const rm = Math.hypot(rx, ry) || 1;
    const nx = -ty, ny = tx;
    const outSign = (nx * (rx / rm) + ny * (ry / rm)) >= 0 ? 1 : -1;
    const rHash = spanHash(seed, i);
    if (rHash < loops) {
      const dir = spanHash(seed + 31, i) < 0.68 ? 1 : -1;
      const radius = loopSize * (0.78 + 0.40 * spanHash(seed + 79, i));
      const zTilt = (spanHash(seed + 53, i) - 0.5) * radius * 0.45;
      plan[i] = { kind: 1, side: outSign * dir, radius, zTilt };
    } else {
      plan[i] = { kind: 2, side: outSign, radius: loopSize * 0.42, zTilt: 0 };
    }
  }
  return plan;
}

// Expand raw live anchors using the invariant loop plan.
// Every original anchor remains an exact knot of the spline, and loop topology never pops or flips.
function buildControlPoints(anchors, curve) {
  const n = anchors.length;
  const closed = curve.loop !== false;
  const plan = curve.plan !== undefined ? curve.plan : planThreadLoops(anchors, curve);
  if (!plan || n < 2) return anchors;

  const out = [];
  const spans = closed ? n : n - 1;
  const quad = [
    [ 0.56, -0.34, -0.35],
    [ 0.54,  0.70,  0.45],
    [-0.54,  0.70,  0.45],
    [-0.56, -0.34, -0.35]
  ];
  for (let i = 0; i < spans; i++) {
    const a = anchors[i];
    const b = anchors[(i + 1) % n];
    out.push(a);

    const spec = plan[i];
    if (!spec || spec.kind === 0) continue;

    const dx = b[0] - a[0], dy = b[1] - a[1], dz = b[2] - a[2];
    const len2 = Math.hypot(dx, dy);
    if (len2 < 1e-4) continue;
    const tx = dx / len2, ty = dy / len2;
    const mx = (a[0] + b[0]) * 0.5, my = (a[1] + b[1]) * 0.5, mz = (a[2] + b[2]) * 0.5;
    const onx = -ty * spec.side, ony = tx * spec.side;

    if (spec.kind === 1) {
      // Smooth continuous radius clamping as A & B float — zero popping, zero sign flips!
      const R = Math.min(spec.radius, len2 * 0.36);
      const lcx = mx + onx * R * 0.82;
      const lcy = my + ony * R * 0.82;
      for (let q = 0; q < 4; q++) {
        const [ft, fn, fz] = quad[q];
        out.push([
          lcx + tx * (ft * R) + onx * (fn * R),
          lcy + ty * (ft * R) + ony * (fn * R),
          mz + spec.zTilt * fz
        ]);
      }
    } else {
      const billow = Math.min(spec.radius, len2 * 0.16);
      out.push([mx + onx * billow, my + ony * billow, mz]);
    }
  }
  if (!closed) out.push(anchors[n - 1]);
  return out;
}

// Deterministic PRNG in [0, 1) for momentum-steered ribbons (shared with chance.js).
const makeRng = seed => sourceOf((seed || 1) >>> 0);

function wrapAngle(a) {
  while (a > Math.PI) a -= TAU;
  while (a < -Math.PI) a += TAU;
  return a;
}

// Resample a dense 3D polyline (rx, ry, rz, cum, count) uniformly into THREAD_SAMPLES [x,y,z,ang].
function resamplePolyline(rx, ry, rz, cum, count, closed, outSamples) {
  const totalLength = cum[count - 1] || 1e-6;
  const denom = closed ? THREAD_SAMPLES : THREAD_SAMPLES - 1;
  let cursor = 0;
  for (let k = 0; k < THREAD_SAMPLES; k++) {
    const target = (k / denom) * totalLength;
    while (cursor < count - 2 && cum[cursor + 1] < target) cursor++;
    const span = cum[cursor + 1] - cum[cursor];
    const f = span > 1e-9 ? (target - cum[cursor]) / span : 0;
    outSamples[k * 4] = rx[cursor] + (rx[cursor + 1] - rx[cursor]) * f;
    outSamples[k * 4 + 1] = ry[cursor] + (ry[cursor + 1] - ry[cursor]) * f;
    outSamples[k * 4 + 2] = rz[cursor] + (rz[cursor + 1] - rz[cursor]) * f;
  }
  for (let k = 0; k < THREAD_SAMPLES; k++) {
    const km = closed ? (k - 1 + THREAD_SAMPLES) % THREAD_SAMPLES : Math.max(0, k - 1);
    const kp = closed ? (k + 1) % THREAD_SAMPLES : Math.min(THREAD_SAMPLES - 1, k + 1);
    const tx = outSamples[kp * 4] - outSamples[km * 4];
    const ty = outSamples[kp * 4 + 1] - outSamples[km * 4 + 1];
    outSamples[k * 4 + 3] = Math.atan2(ty, tx);
  }
  return { samples: outSamples, totalLength };
}

// Momentum-driven steering ribbon (bounded curvature |dθ/ds| <= 1/R_min & smooth angular inertia).
// Big, airy, non-repetitive loops emerge organically from turning momentum around the anchors!
function solveSteerRibbon(anchors, curve, outSamples) {
  const n = anchors.length;
  const closed = curve.loop !== false;
  const loopStrength = curve.loops ?? 0.85;
  const minR = Math.max(0.02, (curve.minRadius || 0.048) * (0.65 + 0.55 * Math.max(0.2, Math.min(1.6, loopStrength))));
  const step = minR * 0.085;
  const maxTurn = step / minR;
  const maxTurnAccel = maxTurn * 0.22;
  const seed = curve.seed || 777;
  const rand = makeRng(seed);

  let cx = 0, cy = 0, cz = 0;
  for (let i = 0; i < n; i++) { cx += anchors[i][0]; cy += anchors[i][1]; cz += anchors[i][2]; }
  cx /= n; cy /= n; cz /= n;

  const startIdx = Math.floor(rand() * n);
  const visited = new Set([startIdx]);
  const startPt = anchors[startIdx];
  let x = startPt[0], y = startPt[1], z = startPt[2];
  let theta = rand() * TAU;
  let omega = 0;

  const pickNext = (curX, curY, curTh) => {
    let bestIdx = -1, bestScore = -Infinity;
    for (let i = 0; i < n; i++) {
      if (visited.has(i)) continue;
      const dx = anchors[i][0] - curX, dy = anchors[i][1] - curY;
      const dist = Math.hypot(dx, dy);
      const angDiff = Math.abs(wrapAngle(Math.atan2(dy, dx) - curTh));
      const score = Math.cos(angDiff) * 1.1 - Math.abs(dist - minR * 3.0) / (minR * 2.8) + (rand() - 0.5) * 0.85;
      if (score > bestScore) { bestScore = score; bestIdx = i; }
    }
    return bestIdx;
  };

  let targetIdx = pickNext(x, y, theta);
  let targetPt = targetIdx >= 0 ? anchors[targetIdx] : startPt;
  let returningHome = false;
  let stepsOnTarget = 0, detourSteps = 0, detourDir = 1;
  const maxSteps = Math.min(1400, n * 105 + 240);
  const rx = [x], ry = [y], rz = [z];

  for (let s = 0; s < maxSteps; s++) {
    stepsOnTarget++;
    const dx = targetPt[0] - x, dy = targetPt[1] - y;
    const dist = Math.hypot(dx, dy);
    const hitR = returningHome ? minR * 0.42 : minR * 0.32;
    if (dist < hitR || stepsOnTarget > 125) {
      if (returningHome) break;
      if (targetIdx >= 0) visited.add(targetIdx);
      stepsOnTarget = 0;
      if (loopStrength > 0.35 && rand() < 0.36 * Math.min(1.2, loopStrength)) {
        detourSteps = Math.round((16 + rand() * 16) * Math.max(0.5, Math.min(1.3, loopStrength)));
        detourDir = rand() < 0.5 ? 1 : -1;
      }
      targetIdx = pickNext(x, y, theta);
      if (targetIdx < 0) {
        if (!closed) break;
        returningHome = true;
        targetPt = startPt;
      } else {
        targetPt = anchors[targetIdx];
      }
    }

    let desiredOmega;
    if (detourSteps > 0) {
      detourSteps--;
      desiredOmega = detourDir * maxTurn * 0.72;
    } else {
      const err = wrapAngle(Math.atan2(targetPt[1] - y, targetPt[0] - x) - theta);
      const breeze = Math.sin(s * 0.045 + seed) * maxTurn * 0.24 * (dist > minR ? 1 : 0.15);
      desiredOmega = Math.max(-maxTurn, Math.min(maxTurn, err * 0.24 + breeze));
    }

    // Soft cushion around the constellation envelope so loops stay framed nicely
    if (Math.abs(x - cx) > 0.42 || Math.abs(y - cy) > 0.32) {
      const toMid = Math.atan2(cy - y, cx - x);
      desiredOmega = Math.max(-maxTurn, Math.min(maxTurn, wrapAngle(toMid - theta) * 0.35));
      detourSteps = 0;
    }

    const dOmega = Math.max(-maxTurnAccel, Math.min(maxTurnAccel, desiredOmega - omega));
    omega = Math.max(-maxTurn, Math.min(maxTurn, omega + dOmega));
    theta += omega;
    x += Math.cos(theta) * step;
    y += Math.sin(theta) * step;
    z += (targetPt[2] - z) * 0.06;
    rx.push(x); ry.push(y); rz.push(z);
  }

  // Smoothly blend the closing seam when looped
  const m = rx.length;
  if (closed && m > 24) {
    const gapX = startPt[0] - rx[m - 1], gapY = startPt[1] - ry[m - 1], gapZ = startPt[2] - rz[m - 1];
    const blend = Math.min(28, Math.floor(m * 0.12));
    for (let i = 0; i < blend; i++) {
      const f = (i + 1) / blend;
      const w = f * f * (3 - 2 * f);
      rx[m - blend + i] += gapX * w;
      ry[m - blend + i] += gapY * w;
      rz[m - blend + i] += gapZ * w;
    }
    rx.push(rx[0]); ry.push(ry[0]); rz.push(rz[0]);
  }

  // Light silk smoothing pass (3 iterations) + arc-length resampling
  const count = rx.length;
  const px = Float64Array.from(rx), py = Float64Array.from(ry), pz = Float64Array.from(rz);
  for (let pass = 0; pass < 3; pass++) {
    const nx = Float64Array.from(px), ny = Float64Array.from(py), nz = Float64Array.from(pz);
    const lo = closed ? 0 : 1, hi = closed ? count - 1 : count - 1;
    for (let i = lo; i < hi; i++) {
      const im = i === 0 ? count - 2 : i - 1;
      const ip = i === count - 1 ? 1 : i + 1;
      nx[i] = px[i] * 0.5 + 0.25 * (px[im] + px[ip]);
      ny[i] = py[i] * 0.5 + 0.25 * (py[im] + py[ip]);
      nz[i] = pz[i] * 0.5 + 0.25 * (pz[im] + pz[ip]);
    }
    if (closed) { nx[count - 1] = nx[0]; ny[count - 1] = ny[0]; nz[count - 1] = nz[0]; }
    px.set(nx); py.set(ny); pz.set(nz);
  }
  const cum = new Float64Array(count);
  for (let i = 1; i < count; i++) {
    cum[i] = cum[i - 1] + Math.hypot(px[i] - px[i - 1], py[i] - py[i - 1], pz[i] - pz[i - 1]);
  }
  return resamplePolyline(px, py, pz, cum, count, closed, outSamples);
}

// Solve a live 3D C2 cubic spline (or momentum-steered ribbon) through `anchors` and write
// THREAD_SAMPLES uniform arc-length entries [x, y, z, tangAng] into `outSamples`.
function solveThreadCurve(anchors, curve = {}, outSamples = new Float32Array(THREAD_SAMPLES * 4)) {
  if (curve.kind === 'steer' && anchors.length >= 2) {
    return solveSteerRibbon(anchors, curve, outSamples);
  }
  const closed = curve.loop !== false;
  const ctrl = buildControlPoints(anchors, curve);

  // Deduplicate near-coincident consecutive knots so centripetal intervals h_i > 0
  const pts = [];
  for (let i = 0; i < ctrl.length; i++) {
    const p = ctrl[i];
    const prev = pts[pts.length - 1];
    if (!prev || Math.hypot(p[0] - prev[0], p[1] - prev[1], p[2] - prev[2]) > 1e-5) pts.push(p);
  }
  if (closed && pts.length > 1) {
    const first = pts[0], last = pts[pts.length - 1];
    if (Math.hypot(first[0] - last[0], first[1] - last[1], first[2] - last[2]) < 1e-5) pts.pop();
  }

  const n = pts.length;
  if (n === 0) return { samples: outSamples, totalLength: 0 };
  if (n === 1) {
    const [x, y, z] = pts[0];
    for (let k = 0; k < THREAD_SAMPLES; k++) {
      outSamples[k * 4] = x;
      outSamples[k * 4 + 1] = y;
      outSamples[k * 4 + 2] = z;
      outSamples[k * 4 + 3] = 0;
    }
    return { samples: outSamples, totalLength: 0 };
  }

  const segs = closed ? n : n - 1;
  const h = new Float64Array(segs);
  for (let i = 0; i < segs; i++) {
    const a = pts[i], b = pts[(i + 1) % n];
    const dist = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    h[i] = Math.max(1e-4, Math.pow(dist, 0.65));
  }

  const xs = new Float64Array(n);
  const ys = new Float64Array(n);
  const zs = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    xs[i] = pts[i][0];
    ys[i] = pts[i][1];
    zs[i] = pts[i][2];
  }

  const Mx = closed && n >= 3 ? solvePeriodicSpline1D(xs, h) : solveNaturalSpline1D(xs, h);
  const My = closed && n >= 3 ? solvePeriodicSpline1D(ys, h) : solveNaturalSpline1D(ys, h);
  const Mz = closed && n >= 3 ? solvePeriodicSpline1D(zs, h) : solveNaturalSpline1D(zs, h);

  // Sample dense polyline along the C2 spline
  const perSeg = Math.max(6, Math.min(18, Math.ceil((THREAD_SAMPLES * 2) / segs)));
  const rawCount = segs * perSeg + 1;
  const rx = new Float64Array(rawCount);
  const ry = new Float64Array(rawCount);
  const rz = new Float64Array(rawCount);
  const cum = new Float64Array(rawCount);

  let idx = 0;
  for (let i = 0; i < segs; i++) {
    const ip = (i + 1) % n;
    const hi = h[i];
    const x0 = xs[i], x1 = xs[ip], mx0 = Mx[i], mx1 = Mx[ip];
    const y0 = ys[i], y1 = ys[ip], my0 = My[i], my1 = My[ip];
    const z0 = zs[i], z1 = zs[ip], mz0 = Mz[i], mz1 = Mz[ip];
    const ax = x0 / hi - (mx0 * hi) / 6, bx = x1 / hi - (mx1 * hi) / 6;
    const ay = y0 / hi - (my0 * hi) / 6, by = y1 / hi - (my1 * hi) / 6;
    const az = z0 / hi - (mz0 * hi) / 6, bz = z1 / hi - (mz1 * hi) / 6;
    const inv6h = 1 / (6 * hi);

    const start = i === 0 ? 0 : 1;
    for (let s = start; s <= perSeg; s++) {
      const t = (s / perSeg) * hi;
      const dt = hi - t;
      const t3 = t * t * t, dt3 = dt * dt * dt;
      const x = (mx0 * dt3 + mx1 * t3) * inv6h + ax * dt + bx * t;
      const y = (my0 * dt3 + my1 * t3) * inv6h + ay * dt + by * t;
      const z = (mz0 * dt3 + mz1 * t3) * inv6h + az * dt + bz * t;
      rx[idx] = x;
      ry[idx] = y;
      rz[idx] = z;
      if (idx > 0) {
        cum[idx] = cum[idx - 1] + Math.hypot(x - rx[idx - 1], y - ry[idx - 1], z - rz[idx - 1]);
      }
      idx++;
    }
  }

  const totalLength = cum[idx - 1] || 1e-6;
  const denom = closed ? THREAD_SAMPLES : THREAD_SAMPLES - 1;
  let cursor = 0;
  for (let k = 0; k < THREAD_SAMPLES; k++) {
    const target = (k / denom) * totalLength;
    while (cursor < idx - 2 && cum[cursor + 1] < target) cursor++;
    const span = cum[cursor + 1] - cum[cursor];
    const f = span > 1e-9 ? (target - cum[cursor]) / span : 0;
    const x = rx[cursor] + (rx[cursor + 1] - rx[cursor]) * f;
    const y = ry[cursor] + (ry[cursor + 1] - ry[cursor]) * f;
    const z = rz[cursor] + (rz[cursor + 1] - rz[cursor]) * f;
    outSamples[k * 4] = x;
    outSamples[k * 4 + 1] = y;
    outSamples[k * 4 + 2] = z;
  }

  // Smooth screen-plane tangent angle at every uniform sample (wrapping seamlessly on closed loops)
  for (let k = 0; k < THREAD_SAMPLES; k++) {
    const km = closed ? (k - 1 + THREAD_SAMPLES) % THREAD_SAMPLES : Math.max(0, k - 1);
    const kp = closed ? (k + 1) % THREAD_SAMPLES : Math.min(THREAD_SAMPLES - 1, k + 1);
    const tx = outSamples[kp * 4] - outSamples[km * 4];
    const ty = outSamples[kp * 4 + 1] - outSamples[km * 4 + 1];
    outSamples[k * 4 + 3] = Math.atan2(ty, tx);
  }

  return { samples: outSamples, totalLength };
}

// Linearly sample the uniform curve table at normalized u in [0, 1] (wrapping when looped).
function sampleThreadAt(samples, u, looped, into) {
  const uu = looped ? ((u % 1) + 1) % 1 : Math.max(0, Math.min(1, u));
  const f = looped ? uu * THREAD_SAMPLES : uu * (THREAD_SAMPLES - 1);
  const k0 = Math.floor(f);
  const frac = f - k0;
  const i0 = (looped ? k0 % THREAD_SAMPLES : Math.min(THREAD_SAMPLES - 1, k0)) * 4;
  const i1 = (looped ? (k0 + 1) % THREAD_SAMPLES : Math.min(THREAD_SAMPLES - 1, k0 + 1)) * 4;
  into[0] = samples[i0] + (samples[i1] - samples[i0]) * frac;
  into[1] = samples[i0 + 1] + (samples[i1 + 1] - samples[i0 + 1]) * frac;
  into[2] = samples[i0 + 2] + (samples[i1 + 2] - samples[i0 + 2]) * frac;
  // Shortest-arc angle blend
  let da = samples[i1 + 3] - samples[i0 + 3];
  if (da > Math.PI) da -= TAU;
  if (da < -Math.PI) da += TAU;
  into[3] = samples[i0 + 3] + da * frac;
  return into;
}

export { THREAD_SAMPLES, planThreadLoops, solveThreadCurve, sampleThreadAt };
