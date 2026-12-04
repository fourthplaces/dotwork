/* ============================================================
   A DRAWN LINE, smoothed and measured

   An arrow on a painting is drawn as a few points. This makes of them one smooth line through every point, and
   measures it: so that it can be asked where it is at any share of its LENGTH (not of its points), which way is to
   one side there, and which place on it is nearest a point.

   It is measured once, when it is made. Asking where it is makes nothing: the answer is written into what the asker
   gives. (Asking which place is nearest a point is done only while a scene is made, and gives a thing of its own.)
   ============================================================ */

// Into how many short straight pieces a line is kept.
const STEPS = 720;
import { TAU } from './page.js';

// A curve through every point (Catmull-Rom): where it is, a share "u" of the way from p1 to p2.
const curve = (p0, p1, p2, p3, u) =>
  0.5 *
  (2 * p1 +
    (p2 - p0) * u +
    (2 * p0 - 5 * p1 + 4 * p2 - p3) * u * u +
    (3 * p1 - p0 - 3 * p2 + p3) * u * u * u);

// THE LINE THROUGH SOME POINTS, each [across, down]. It gives:
//   length             how long it is
//   where(u, into)     where it is at a share of its length, from 0 to 1, and which way is to one
//                      side there: written into "into" as across, down, side across, side down
//   nearest(x, y)      the place on it nearest a point: how far along ("u", 0 to 1), how far to
//                      one side ("beside"), how far away ("away"), and whether the point lies past
//                      one end of the line and not beside it ("beyond")
function drawnLine(points) {
  if (!(points.length > 1)) throw new Error('A line is drawn through two points or more');
  const xs = new Float64Array(STEPS + 1),
    ys = new Float64Array(STEPS + 1),
    far = new Float64Array(STEPS + 1),
    sideX = new Float64Array(STEPS + 1),
    sideY = new Float64Array(STEPS + 1),
    last = points.length - 1;
  for (let k = 0; k <= STEPS; k++) {
    const f = Math.max(0, Math.min(last - 1e-9, (k / STEPS) * last)),
      i = Math.floor(f),
      p0 = points[Math.max(0, i - 1)],
      p1 = points[i],
      p2 = points[i + 1],
      p3 = points[Math.min(last, i + 2)];
    xs[k] = curve(p0[0], p1[0], p2[0], p3[0], f - i);
    ys[k] = curve(p0[1], p1[1], p2[1], p3[1], f - i);
    if (k) far[k] = far[k - 1] + Math.hypot(xs[k] - xs[k - 1], ys[k] - ys[k - 1]);
  }
  const length = far[STEPS] || 1;
  // WHICH WAY IS "TO ONE SIDE" TURNS SMOOTHLY ALONG THE LINE. It is worked out at each joint, from
  // the pieces either side of it, and turns evenly between one joint and the next. (Were it each
  // piece's own, a dot riding beside the line would be swung round every joint in one step.)
  for (let k = 0; k <= STEPS; k++) {
    const a = Math.max(0, k - 1),
      b = Math.min(STEPS, k + 1),
      dx = xs[b] - xs[a],
      dy = ys[b] - ys[a],
      d = Math.hypot(dx, dy) || 1;
    sideX[k] = -dy / d;
    sideY[k] = dx / d;
  }
  const made = { length, xs, ys, sideX, sideY, far },
    where = (u, into) => whereOn(made, u, into);
  const there = [0, 0, 0, 0];
  function nearest(x, y) {
    let best = 0,
      least = Infinity;
    for (let k = 0; k <= STEPS; k++) {
      const d = (xs[k] - x) ** 2 + (ys[k] - y) ** 2;
      if (d < least) {
        least = d;
        best = k;
      }
    }
    const u = far[best] / length;
    where(u, there);
    // ("beyond": the point is nearest the line's last place only because the line stops there)
    let beyond = false;
    if (best === 0 || best === STEPS) {
      const a = best === 0 ? 0 : STEPS - 1,
        along = (x - xs[best]) * (xs[a + 1] - xs[a]) + (y - ys[best]) * (ys[a + 1] - ys[a]);
      beyond = best === 0 ? along < 0 : along > 0;
    }
    return {
      u,
      beside: (x - there[0]) * there[2] + (y - there[1]) * there[3],
      away: Math.sqrt(least),
      beyond
    };
  }
  // ("made": what it is made of, for whoever asks where it is elsewhere: how long it is, its
  // short pieces' ends,
  // which way is to one side at each, and how far along each is)
  return { length, where, nearest, made };
}

// A SPIRAL, as points to draw a line through: about a place ("at"), so big ("size"), going round so
// many times ("turns"), in toward the middle or out from it ("inward"). Across and down are in
// one measure (a share of the painting's width), so it is round.
function spiral({ at, size, turns, inward }) {
  const points = [],
    n = 40;
  for (let i = 0; i <= n; i++) {
    const f = i / n,
      r = size * (inward ? 1 - 0.85 * f : 0.15 + 0.85 * f),
      a = TAU * turns * f;
    points.push([at[0] + r * Math.cos(a), at[1] - r * Math.sin(a)]);
  }
  return points;
}

// WHERE A DRAWN LINE IS, so far along it ("u", from 0 to 1), from what the line is made of
// ("line": its length, its short pieces' ends, which way is to one side at each, and how far
// along each is). Into "into": across, down, and the way to one side, across and down.
// (Which piece a length falls on is found by halving: the pieces' ends are in order.)
function whereOn(line, u, into) {
  const { length, xs, ys, sideX, sideY, far } = line;
  const want = Math.max(0, Math.min(1, u)) * length;
  let i = 1,
    top = STEPS;
  while (i < top) {
    const mid = (i + top) >> 1;
    if (far[mid] < want) i = mid + 1;
    else top = mid;
  }
  const f = (want - far[i - 1]) / (far[i] - far[i - 1] || 1),
    sx = sideX[i - 1] + (sideX[i] - sideX[i - 1]) * f,
    sy = sideY[i - 1] + (sideY[i] - sideY[i - 1]) * f,
    d = Math.hypot(sx, sy) || 1;
  into[0] = xs[i - 1] + (xs[i] - xs[i - 1]) * f;
  into[1] = ys[i - 1] + (ys[i] - ys[i - 1]) * f;
  into[2] = sx / d;
  into[3] = sy / d;
  return into;
}

// SAMPLE A 1D PROFILE CURVE (array of numbers) over u in [0, 1]; returns 1 when unsaid.
function sampleCurve(curve, u) {
  if (!curve || !curve.length) return 1;
  if (curve.length === 1) return curve[0];
  const f = Math.max(0, Math.min(1, u)) * (curve.length - 1),
    i = Math.min(curve.length - 2, Math.floor(f));
  return curve[i] + (curve[i + 1] - curve[i]) * (f - i);
}

// SAMPLE A 1D PROFILE INTO "count" EVEN STRETCHES (matching widths along a stream).
function profileOf(curve, count) {
  if (!curve || !curve.length) return null;
  const out = new Float32Array(count);
  for (let i = 0; i < count; i++) out[i] = sampleCurve(curve, (i + 0.5) / count);
  return out;
}

export { drawnLine, whereOn, spiral, sampleCurve, profileOf, STEPS };
