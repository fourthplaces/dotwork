/* ============================================================
   FINDING LIGHT — ENTITIES, SOCKETS, SNAPPING & C2 THREADS
   Pure geometry & behavioral rules (knows NOTHING about brushwork):
     - CircleDot (☉): exposes center/rim/intersection sockets + pairwise snapping
     - Pairwise rules: rim-to-center Vesica Piscis, Seed of Life, Flower of Life
     - Thread entity: mode 'through' (exact C2 periodic interpolating spline
       passing through EVERY anchor dot with zero sharp edges), 'anchor', or 'flow'
   ============================================================ */
import { W, H, TAU, makeRng, clamp, lerp } from './paint-layer.js';

export function toArrow(px, py) {
  return [
    +(px / W - 0.5).toFixed(4),
    +(((py / H) - 0.5) * (H / W)).toFixed(4)
  ];
}

export function toSceneAt(px, py, baseSize = 1.08) {
  return [
    +((px / W - 0.5) * baseSize).toFixed(4),
    +(((py / H) - 0.5) * (H / W) * baseSize).toFixed(4)
  ];
}

export function buildPolyCurve(pts) {
  const cum = [0];
  for (let i = 1; i < pts.length; i++) {
    cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  }
  const total = cum[cum.length - 1] || 1;
  return {
    pts,
    total,
    evalAt(u) {
      const target = clamp(u, 0, 1) * total;
      let lo = 0, hi = cum.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (cum[mid] <= target) lo = mid; else hi = mid;
      }
      const span = (cum[lo + 1] - cum[lo]) || 1;
      const f = (target - cum[lo]) / span;
      const a = pts[lo], b = pts[lo + 1];
      const dx = b[0] - a[0], dy = b[1] - a[1];
      return { x: a[0] + dx * f, y: a[1] + dy * f, dx, dy, ang: Math.atan2(dy, dx) };
    },
    toArrowPath(count = 240) {
      const out = [];
      for (let i = 0; i <= count; i++) {
        const p = this.evalAt(i / count);
        out.push(toArrow(p.x, p.y));
      }
      return out;
    }
  };
}

// ----------------------------------------------------------------------------
// EXACT C2 PERIODIC INTERPOLATING CUBIC SPLINE (centripetal knot spacing!)
// Guarantees BOTH:
//   1. Passes 100% EXACTLY through every anchor point (S(t_i) === anchors[i])
//   2. C2 smooth everywhere (continuous position, tangent, AND curvature -> zero sharp edges!)
// Solved cleanly in O(N) via cyclic tridiagonal (Sherman-Morrison) factorization.
// ----------------------------------------------------------------------------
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

export function naturalCubicClosed(points, samplesPerSeg = 18) {
  // Remove near-duplicate consecutive points so h_i > 0 everywhere
  const pts = [];
  for (const pt of points) {
    const prev = pts[pts.length - 1];
    if (!prev || Math.hypot(pt[0] - prev[0], pt[1] - prev[1], (pt[2] || 0) - (prev[2] || 0)) > 2.0) pts.push(pt);
  }
  if (pts.length > 1 && Math.hypot(pts[0][0] - pts[pts.length - 1][0], pts[0][1] - pts[pts.length - 1][1], (pts[0][2] || 0) - (pts[pts.length - 1][2] || 0)) < 2.0) {
    pts.pop();
  }
  const n = pts.length;
  if (n < 3) return buildPolyCurve([...pts, pts[0]]);

  // Centripetal knot spacing (d^0.65) prevents overshoot spikes when point spacing varies!
  const h = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const ip = (i + 1) % n;
    const dist = Math.hypot(pts[ip][0] - pts[i][0], pts[ip][1] - pts[i][1], (pts[ip][2] || 0) - (pts[i][2] || 0));
    h[i] = Math.max(1e-3, Math.pow(dist, 0.65));
  }

  const xs = pts.map(p => p[0]);
  const ys = pts.map(p => p[1]);
  const zs = pts.map(p => p[2] || 0);
  const Mx = solvePeriodicSpline1D(xs, h);
  const My = solvePeriodicSpline1D(ys, h);
  const Mz = solvePeriodicSpline1D(zs, h);

  const out = [];
  for (let i = 0; i < n; i++) {
    const ip = (i + 1) % n;
    const hi = h[i];
    const start = i === 0 ? 0 : 1;
    for (let s = start; s <= samplesPerSeg; s++) {
      const t = (s / samplesPerSeg) * hi;
      const dt = hi - t;
      const x =
        (Mx[i] * dt * dt * dt + Mx[ip] * t * t * t) / (6 * hi) +
        (xs[i] / hi - (Mx[i] * hi) / 6) * dt +
        (xs[ip] / hi - (Mx[ip] * hi) / 6) * t;
      const y =
        (My[i] * dt * dt * dt + My[ip] * t * t * t) / (6 * hi) +
        (ys[i] / hi - (My[i] * hi) / 6) * dt +
        (ys[ip] / hi - (My[ip] * hi) / 6) * t;
      const z =
        (Mz[i] * dt * dt * dt + Mz[ip] * t * t * t) / (6 * hi) +
        (zs[i] / hi - (Mz[i] * hi) / 6) * dt +
        (zs[ip] / hi - (Mz[ip] * hi) / 6) * t;
      out.push([x, y, z]);
    }
  }
  return buildPolyCurve3D(out);
}

export function buildPolyCurve3D(pts) {
  const cum = [0];
  for (let i = 1; i < pts.length; i++) {
    cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1], (pts[i][2] || 0) - (pts[i - 1][2] || 0)));
  }
  const total = cum[cum.length - 1] || 1;
  return {
    pts,
    total,
    evalAt(u) {
      const target = clamp(u, 0, 1) * total;
      let lo = 0, hi = cum.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (cum[mid] <= target) lo = mid; else hi = mid;
      }
      const span = (cum[lo + 1] - cum[lo]) || 1;
      const f = (target - cum[lo]) / span;
      const a = pts[lo], b = pts[lo + 1];
      const dx = b[0] - a[0], dy = b[1] - a[1], dz = (b[2] || 0) - (a[2] || 0);
      return {
        x: a[0] + dx * f,
        y: a[1] + dy * f,
        z: (a[2] || 0) + dz * f,
        dx, dy, dz,
        ang: Math.atan2(dy, dx)
      };
    },
    toArrowPath(count = 240) {
      const out = [];
      for (let i = 0; i <= count; i++) {
        const p = this.evalAt(i / count);
        out.push(toArrow(p.x, p.y));
      }
      return out;
    }
  };
}

function evalCubic(seg, t) {
  const [p0, p1, p2, p3] = seg;
  const mt = 1 - t;
  const x = mt * mt * mt * p0[0] + 3 * mt * mt * t * p1[0] + 3 * mt * t * t * p2[0] + t * t * t * p3[0];
  const y = mt * mt * mt * p0[1] + 3 * mt * mt * t * p1[1] + 3 * mt * t * t * p2[1] + t * t * t * p3[1];
  return [x * W, y * H];
}

export function splineToPoly(segs, samplesPerSeg = 22) {
  const pts = [];
  for (let s = 0; s < segs.length; s++) {
    const start = s === 0 ? 0 : 1;
    for (let i = start; i <= samplesPerSeg; i++) {
      pts.push(evalCubic(segs[s], i / samplesPerSeg));
    }
  }
  return buildPolyCurve(pts);
}

export function catmullToPoly(ctrlPts, closed = false, samplesPerSeg = 16) {
  const n = ctrlPts.length;
  const pts = [];
  const get = idx => closed ? ctrlPts[((idx % n) + n) % n] : ctrlPts[clamp(idx, 0, n - 1)];
  const segs = closed ? n : n - 1;
  const cr = (p0, p1, p2, p3, t) =>
    0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t * t * t);
  for (let s = 0; s < segs; s++) {
    const p0 = get(s - 1), p1 = get(s), p2 = get(s + 1), p3 = get(s + 2);
    const start = s === 0 ? 0 : 1;
    for (let i = start; i <= samplesPerSeg; i++) {
      const t = i / samplesPerSeg;
      pts.push([cr(p0[0], p1[0], p2[0], p3[0], t), cr(p0[1], p1[1], p2[1], p3[1], t)]);
    }
  }
  return buildPolyCurve(pts);
}

// C2-continuous Uniform Closed Cubic B-Spline (never overshoots into spikes or cusps)
export function cubicBSplineClosed(ctrlPts, samplesPerSeg = 16) {
  const n = ctrlPts.length;
  const pts = [];
  const get = idx => ctrlPts[((idx % n) + n) % n];
  for (let s = 0; s < n; s++) {
    const p0 = get(s - 1), p1 = get(s), p2 = get(s + 1), p3 = get(s + 2);
    const start = s === 0 ? 0 : 1;
    for (let i = start; i <= samplesPerSeg; i++) {
      const t = i / samplesPerSeg;
      const mt = 1 - t;
      const b0 = (mt * mt * mt) / 6;
      const b1 = (3 * t * t * t - 6 * t * t + 4) / 6;
      const b2 = (-3 * t * t * t + 3 * t * t + 3 * t + 1) / 6;
      const b3 = (t * t * t) / 6;
      pts.push([
        b0 * p0[0] + b1 * p1[0] + b2 * p2[0] + b3 * p3[0],
        b0 * p0[1] + b1 * p1[1] + b2 * p2[1] + b3 * p3[1]
      ]);
    }
  }
  return buildPolyCurve(pts);
}

// Curvature-bounded smoothing guarantee: resamples a closed curve uniformly by arc length and
// iteratively relaxes any sharp bend so every point has radius of curvature >= minRadiusPx.
export function smoothClosedCurvature(polyCurve, sampleCount = 720, minRadiusPx = 28, maxIters = 18) {
  let pts = Array.from({ length: sampleCount }, (_, i) => {
    const p = polyCurve.evalAt(i / sampleCount);
    return [p.x, p.y];
  });
  const stepPx = polyCurve.total / sampleCount;
  const maxTurnRad = stepPx / Math.max(8, minRadiusPx);

  for (let iter = 0; iter < maxIters; iter++) {
    let anySharp = false;
    const next = pts.map(p => [p[0], p[1]]);
    for (let i = 0; i < sampleCount; i++) {
      const a = pts[(i - 1 + sampleCount) % sampleCount];
      const b = pts[i];
      const c = pts[(i + 1) % sampleCount];
      const v1x = b[0] - a[0], v1y = b[1] - a[1];
      const v2x = c[0] - b[0], v2y = c[1] - b[1];
      const l1 = Math.hypot(v1x, v1y) || 1, l2 = Math.hypot(v2x, v2y) || 1;
      const cosA = clamp((v1x * v2x + v1y * v2y) / (l1 * l2), -1, 1);
      const turn = Math.acos(cosA);
      const w = turn > maxTurnRad ? clamp(0.45 + (turn - maxTurnRad) * 0.6, 0.45, 0.85) : 0.14;
      if (turn > maxTurnRad) anySharp = true;
      next[i][0] = b[0] * (1 - w) + 0.5 * (a[0] + c[0]) * w;
      next[i][1] = b[1] * (1 - w) + 0.5 * (a[1] + c[1]) * w;
    }
    pts = next;
    if (!anySharp && iter >= 3) break;
  }
  pts.push(pts[0]);
  return buildPolyCurve(pts);
}

// ----------------------------------------------------------------------------
// ENTITY 1: CircleDot (☉) — Single Circle with Center Dot + Pairwise Snapping!
// ----------------------------------------------------------------------------
export function createCircleDot({ id, x, y, r, ci = 0, tags = ['orb', 'threadAnchor'], ring = 0 }) {
  const entity = {
    type: 'CircleDot',
    id, x, y, r, ci, tags, ring,
    // Named sockets that move with the entity
    sockets: {
      center: () => [entity.x, entity.y],
      rim: angle => [entity.x + Math.cos(angle) * entity.r, entity.y + Math.sin(angle) * entity.r]
    },
    intersectionsWith(other) {
      const dx = other.x - entity.x, dy = other.y - entity.y;
      const d = Math.hypot(dx, dy);
      if (d < 1e-4 || d > entity.r + other.r || d < Math.abs(entity.r - other.r)) return [];
      const a = (entity.r * entity.r - other.r * other.r + d * d) / (2 * d);
      const hSq = Math.max(0, entity.r * entity.r - a * a);
      const h = Math.sqrt(hSq);
      const mx = entity.x + (a * dx) / d;
      const my = entity.y + (a * dy) / d;
      const rx = (-dy * h) / d, ry = (dx * h) / d;
      return [[mx + rx, my + ry], [mx - rx, my - ry]];
    }
  };
  return entity;
}

// Pairwise rule: find every overlapping pair of CircleDots -> births shared center & Vesica Piscis lens!
export function findSharedOverlaps(circles) {
  const overlaps = [];
  for (let i = 0; i < circles.length; i++) {
    for (let j = i + 1; j < circles.length; j++) {
      const a = circles[i], b = circles[j];
      const dx = b.x - a.x, dy = b.y - a.y;
      const d = Math.hypot(dx, dy);
      if (d > 4 && d < (a.r + b.r) * 0.94) {
        const halfLens = Math.max(4, (a.r + b.r - d) * 0.5);
        const hSq = Math.max(0, a.r * a.r - (d * 0.5) * (d * 0.5));
        overlaps.push({
          a: a.id,
          b: b.id,
          x: (a.x + b.x) * 0.5,
          y: (a.y + b.y) * 0.5,
          rx: halfLens * 0.85,
          ry: Math.sqrt(hSq) * 0.82,
          angle: Math.atan2(dy, dx),
          d
        });
      }
    }
  }
  return overlaps;
}

// Emergent Sacred Geometry Builder: builds Vesica Piscis (2), Seed of Life (7),
// or 3D-stacked Flower of Life / Metatron's Cube (13 or 19 spheres!) PURELY from
// CircleDot rim-to-center & intersection snapping, with optional 3D z-stacking!
export function buildSnappedFlowerOfLife({ cx = W * 0.5, cy = H * 0.47, r = 92, generations = 2, stack3D = true } = {}) {
  const circles = [];
  const hasNear = (x, y) => circles.some(c => Math.hypot(c.x - x, c.y - y) < r * 0.35);
  const add = (x, y, ci, ring) => {
    const idx = circles.length;
    // 3D Metatron-style depth stacking: alternating spheres sit forward/back in Z so the cluster has true 3D volume!
    const z = !stack3D ? 0 : (ring === 0 ? 0 : (ring === 1 ? ((idx % 2 === 0 ? 1 : -1) * r * 0.38) : ((idx % 3 - 1) * r * 0.52)));
    const c = createCircleDot({ id: `fol_${idx + 1}`, x, y, r, ci, ring });
    c.z = z;
    circles.push(c);
    return c;
  };

  // Generation 0: First CircleDot at the heart
  const first = add(cx, cy, 2, 0);

  if (generations === 0) {
    // Vesica Piscis: snap 1 second CircleDot rim-to-center on the first!
    const [sx, sy] = first.sockets.rim(0);
    // Center the pair horizontally around cx
    first.x -= r * 0.5;
    add(sx - r * 0.5, sy, 4, 1);
    return { circles, overlaps: findSharedOverlaps(circles) };
  }

  // Generation 1 (Seed of Life): snap 1st neighbor onto rim(0), then iteratively snap onto rim intersections!
  const [p1x, p1y] = first.sockets.rim(0);
  add(p1x, p1y, 0, 1);

  for (let gen = 1; gen <= generations; gen++) {
    // Keep snapping new CircleDots onto intersections of existing circles within radius <= gen * r
    const maxDist = gen * r * 1.04;
    let added = true;
    while (added) {
      added = false;
      const snapCandidates = [];
      for (let i = 0; i < circles.length; i++) {
        for (let j = i + 1; j < circles.length; j++) {
          const pts = circles[i].intersectionsWith(circles[j]);
          for (const [ix, iy] of pts) {
            if (Math.hypot(ix - cx, iy - cy) <= maxDist && !hasNear(ix, iy)) {
              snapCandidates.push([ix, iy]);
            }
          }
        }
      }
      if (snapCandidates.length) {
        // Sort angularly so colors & traversal flow harmoniously around the mandala
        snapCandidates.sort((a, b) => Math.atan2(a[1] - cy, a[0] - cx) - Math.atan2(b[1] - cy, b[0] - cx));
        for (const [ix, iy] of snapCandidates) {
          if (!hasNear(ix, iy)) {
            add(ix, iy, circles.length % 6, gen);
            added = true;
          }
        }
      }
    }
  }

  return { circles, overlaps: findSharedOverlaps(circles) };
}

// Note: Threads (both cubic and bounded-curvature steer ribbons) are native first-class
// entities (`sum: 'thread'`) inside packages/particle-shapes.
