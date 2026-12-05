// ============================================================================
// docs/demos/natural-motion/hill-book.js
// "Hill & Uphill Wind" authored natively for the core packages/particle-shapes
// engine in the exact bold painterly oil-dab style of the Boat & Waves scene.
//
// - Full-bleed 4:3 (1280x960) composition filling the viewport edge to edge.
// - 3 depth-separated sculptural rolling hills defined by explicit cubic Bézier
//   curves with contour-aligned oil strokes and uphill grass swells.
// - A graceful, airy series of 6 cubic Bézier wind curves sweeping UP the hill
//   from the lower-left valley, arcing cleanly over the hilltop tree, and
//   curling into a starry night sky with a glowing golden moon.
// ============================================================================

const W = 1280;
const H = 960;
const TAU = Math.PI * 2;

function makeRng(seed = 42) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const lerp = (a, b, t) => a + (b - a) * t;
const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};

function hash2(ix, iy) {
  let n = Math.imul(ix, 374761393) + Math.imul(iy, 668265263);
  n = (n ^ (n >>> 13)) | 0;
  n = Math.imul(n, 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
}
function noise2(x, y) {
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
  return lerp(
    lerp(hash2(ix, iy), hash2(ix + 1, iy), ux),
    lerp(hash2(ix, iy + 1), hash2(ix + 1, iy + 1), ux),
    uy
  );
}

const angleByte = rad => (rad === undefined ? 255 : Math.round((((rad * 180) / Math.PI) % 180 + 180) % 180) % 180);

function makePainting(picture, palette, painted = 0.35, width = W, height = H) {
  return { picture, width, height, painted, palette, x: [], y: [], z: [], c: [], a: [], s: [], o: [] };
}

function addDot(p, x, y, z, c, angRad, sizeScale = 1.0, opacity = 1.0) {
  if (x < -40 || x > p.width + 40 || y < -40 || y > p.height + 40) return;
  p.x.push(Math.round(clamp(x, 0, p.width)));
  p.y.push(Math.round(clamp(y, 0, p.height)));
  p.z.push(Math.round(z));
  p.c.push(clamp(c | 0, 0, p.palette.length - 1));
  p.a.push(angleByte(angRad));
  p.s.push(+clamp(sizeScale, 0.08, 2.5).toFixed(3));
  p.o.push(+clamp(opacity, 0.03, 1.0).toFixed(3));
}

const toArrow = (x, y) => [+(x / W - 0.5).toFixed(4), +((y - H * 0.5) / W).toFixed(4)];

// ----------------------------------------------------------------------------
// CUBIC BÉZIER CURVE PRIMITIVES (single segments & C1-chained piecewise splines)
// Control points in normalized [u, v] where u: 0..1 left->right, v: 0..1 top->bottom
// ----------------------------------------------------------------------------
function evalCubic(seg, t) {
  const [p0, p1, p2, p3] = seg;
  const mt = 1 - t;
  const x = (mt * mt * mt * p0[0] + 3 * mt * mt * t * p1[0] + 3 * mt * t * t * p2[0] + t * t * t * p3[0]) * W;
  const y = (mt * mt * mt * p0[1] + 3 * mt * mt * t * p1[1] + 3 * mt * t * t * p2[1] + t * t * t * p3[1]) * H;
  return [x, y];
}

function evalCubicTan(seg, t) {
  const [p0, p1, p2, p3] = seg;
  const mt = 1 - t;
  const dx = (3 * mt * mt * (p1[0] - p0[0]) + 6 * mt * t * (p2[0] - p1[0]) + 3 * t * t * (p3[0] - p2[0])) * W;
  const dy = (3 * mt * mt * (p1[1] - p0[1]) + 6 * mt * t * (p2[1] - p1[1]) + 3 * t * t * (p3[1] - p2[1])) * H;
  return [dx, dy];
}

function evalSpline(segs, u) {
  const n = segs.length;
  const scaled = clamp(u, 0, 0.999999) * n;
  const idx = Math.min(n - 1, Math.floor(scaled));
  const t = scaled - idx;
  const [x, y] = evalCubic(segs[idx], t);
  const [dx, dy] = evalCubicTan(segs[idx], t);
  return { x, y, dx, dy, ang: Math.atan2(dy, dx) };
}

function sampleSplineArrow(segs, count = 24) {
  const pts = [];
  for (let i = 0; i < count; i++) {
    const { x, y } = evalSpline(segs, i / (count - 1));
    pts.push(toArrow(x, y));
  }
  return pts;
}

// ----------------------------------------------------------------------------
// THREE SCULPTURAL ROLLING HILLS — EACH DEFINED BY EXPLICIT CUBIC BÉZIER CURVES!
// ----------------------------------------------------------------------------
// Distant misty mountain ridge on the left/center horizon
const HILL_FAR_SPLINE = [
  [[-0.04, 0.63], [0.16, 0.56], [0.34, 0.60], [0.54, 0.55]],
  [[0.54, 0.55],  [0.72, 0.50], [0.88, 0.54], [1.04, 0.49]]
];

// Hero middle rolling hill rising boldly from lower-left valley up to a proud right-center crest!
const HILL_MID_SPLINE = [
  [[-0.04, 0.80], [0.18, 0.78], [0.36, 0.59], [0.58, 0.56]],
  [[0.58, 0.56],  [0.76, 0.54], [0.90, 0.64], [1.04, 0.60]]
];

// Foreground sweeping meadow hill curving across the bottom edge
const HILL_NEAR_SPLINE = [
  [[-0.04, 0.93], [0.20, 0.88], [0.42, 0.74], [0.68, 0.72]],
  [[0.68, 0.72],  [0.84, 0.71], [0.94, 0.78], [1.04, 0.75]]
];

function hillYAtX(segs, targetX) {
  let lo = 0, hi = 1;
  for (let k = 0; k < 14; k++) {
    const mid = 0.5 * (lo + hi);
    if (evalSpline(segs, mid).x < targetX) lo = mid;
    else hi = mid;
  }
  return evalSpline(segs, 0.5 * (lo + hi));
}

// ----------------------------------------------------------------------------
// BRANCHING CALLIGRAPHIC WIND PATHS MATCHING THE USER'S SKETCH:
// Horizontal bundle entering from the left -> 4 continuous upward-peeling CCW
// spiral hooks + dipping valley belly sweeping steeply up into 4 undulating
// upper-right fan-out tendrils + subtle lower wisps!
// ----------------------------------------------------------------------------

// Sample a polyline of pixel points [x, y] uniformly by arc length at u in [0..1]
function buildPolyCurve(pts) {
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
      let lo = 0, hi = pts.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (cum[mid] <= target) lo = mid; else hi = mid;
      }
      const span = cum[hi] - cum[lo] || 1;
      const f = (target - cum[lo]) / span;
      const x = lerp(pts[lo][0], pts[hi][0], f);
      const y = lerp(pts[lo][1], pts[hi][1], f);
      const dx = pts[hi][0] - pts[lo][0];
      const dy = pts[hi][1] - pts[lo][1];
      return { x, y, dx, dy, ang: Math.atan2(dy, dx) };
    },
    toArrowPath(count = 28) {
      const out = [];
      for (let i = 0; i < count; i++) {
        const { x, y } = this.evalAt(i / (count - 1));
        out.push(toArrow(x, y));
      }
      return out;
    }
  };
}

// Build a smooth polyline from cubic Bézier segments
function splineToPoly(segs, stepsPerSeg = 14) {
  const pts = [];
  for (let s = 0; s < segs.length; s++) {
    for (let k = s === 0 ? 0 : 1; k <= stepsPerSeg; k++) {
      pts.push(evalCubic(segs[s], k / stepsPerSeg));
    }
  }
  return buildPolyCurve(pts);
}

// Build a SINGLE CONTINUOUS calligraphic path: Bézier rising stem -> C1-tangent CCW spiral hook!
function buildCurlingHook(stemSegs, spiralR, turns = 1.35) {
  const pts = [];
  for (let s = 0; s < stemSegs.length; s++) {
    for (let k = s === 0 ? 0 : 1; k <= 14; k++) {
      pts.push(evalCubic(stemSegs[s], k / 14));
    }
  }
  // Compute tangent at the end of the rising stem & place the CCW spiral center to its left!
  const endPt = evalSpline(stemSegs, 0.9999);
  const len = Math.hypot(endPt.dx, endPt.dy) || 1;
  const tx = endPt.dx / len, ty = endPt.dy / len;
  // In screen coords (+y down), CCW rotation turns (tx, ty) -> (ty, -tx) (inward left normal!)
  const nx = ty, ny = -tx;
  const cx = endPt.x + nx * spiralR;
  const cy = endPt.y + ny * spiralR;
  const startAng = Math.atan2(endPt.y - cy, endPt.x - cx);
  const spiralSteps = 26;
  for (let i = 1; i <= spiralSteps; i++) {
    const f = i / spiralSteps;
    // Counter-clockwise in screen (+y down) is DECREASING angle!
    const ang = startAng - f * TAU * turns;
    const rad = spiralR * Math.pow(1 - 0.84 * f, 1.05);
    pts.push([cx + Math.cos(ang) * rad, cy + Math.sin(ang) * rad]);
  }
  return buildPolyCurve(pts);
}

// A. FOUR UPWARD-PEELING CCW SPIRAL HOOKS (matching the 4 curls in the user's sketch!)
const WIND_CURL_PATHS = [
  // Curl 1: Small early hook peeling up on the left
  buildCurlingHook([
    [[0.02, 0.67], [0.12, 0.67], [0.22, 0.65], [0.26, 0.59]]
  ], 26, 1.05),
  // Curl 2: Medium graceful curl climbing above the left-center slope
  buildCurlingHook([
    [[0.02, 0.68], [0.18, 0.67], [0.34, 0.61], [0.40, 0.44]]
  ], 48, 1.30),
  // Curl 3: Tall hero center curl soaring high above the ridge!
  buildCurlingHook([
    [[0.02, 0.69], [0.22, 0.68], [0.42, 0.62], [0.57, 0.42]],
    [[0.57, 0.42], [0.60, 0.36], [0.60, 0.31], [0.57, 0.27]]
  ], 58, 1.40),
  // Curl 4: Lofty upper-crest curl peeling off the top of the rising wind trunk!
  buildCurlingHook([
    [[0.22, 0.69], [0.42, 0.67], [0.58, 0.58], [0.66, 0.38]],
    [[0.66, 0.38], [0.70, 0.28], [0.71, 0.21], [0.69, 0.16]]
  ], 42, 1.25)
];

// B. MAIN SWEEPING VALLEY BELLY + RISING TRUNK + TWO SUBTLE LOWER WISPS
const WIND_TRUNK_PATHS = [
  // Upper-trunk core gliding from left -> sweeping steeply up -> arching out to the upper right
  splineToPoly([
    [[0.02, 0.68], [0.22, 0.67], [0.44, 0.65], [0.58, 0.56]],
    [[0.58, 0.56], [0.66, 0.48], [0.69, 0.30], [0.78, 0.21]],
    [[0.78, 0.21], [0.85, 0.17], [0.91, 0.22], [0.97, 0.19]]
  ]),
  // Lower belly dip into the hollow -> dramatic upward sweep joining the right fan-out!
  splineToPoly([
    [[0.04, 0.70], [0.20, 0.70], [0.32, 0.72], [0.44, 0.79]],
    [[0.44, 0.79], [0.54, 0.83], [0.62, 0.76], [0.68, 0.56]],
    [[0.68, 0.56], [0.72, 0.44], [0.77, 0.38], [0.84, 0.35]]
  ]),
  // Subtle lower-left drifting wisp & lower-valley wisp (matching the 2 small lower lines in sketch)
  splineToPoly([[[0.14, 0.71], [0.19, 0.74], [0.23, 0.77], [0.28, 0.81]]]),
  splineToPoly([[[0.45, 0.80], [0.53, 0.81], [0.60, 0.86], [0.68, 0.87]]])
];

// C. FOUR UNDULATING UPPER-RIGHT FAN-OUT TENDRILS WITH UPWARD-FLICKED TIPS!
const WIND_FAN_PATHS = [
  // Tendril 1: Upper sweeping ribbon arching toward the upper-right sky
  splineToPoly([
    [[0.54, 0.62], [0.64, 0.54], [0.69, 0.34], [0.77, 0.23]],
    [[0.77, 0.23], [0.84, 0.18], [0.90, 0.23], [0.96, 0.20]]
  ]),
  // Tendril 2: Upper-mid wave with crisp upward flick at x~0.84
  splineToPoly([
    [[0.58, 0.66], [0.66, 0.56], [0.70, 0.42], [0.75, 0.38]],
    [[0.75, 0.38], [0.80, 0.36], [0.83, 0.37], [0.85, 0.28]]
  ]),
  // Tendril 3: Mid undulating wave curling gracefully UP at x~0.90
  splineToPoly([
    [[0.60, 0.68], [0.67, 0.58], [0.73, 0.49], [0.80, 0.49]],
    [[0.80, 0.49], [0.85, 0.49], [0.88, 0.46], [0.90, 0.35]]
  ]),
  // Tendril 4: Lower-right undulating wave flicking up at x~0.88
  splineToPoly([
    [[0.61, 0.71], [0.68, 0.64], [0.75, 0.63], [0.81, 0.66]],
    [[0.81, 0.66], [0.85, 0.68], [0.87, 0.65], [0.89, 0.60]]
  ])
];

const MOON = { cx: W * 0.87, cy: H * 0.16, r: 96 };
const TREE_ANCHOR = hillYAtX(HILL_MID_SPLINE, W * 0.55);

// ----------------------------------------------------------------------------
// 1. STARRY NIGHT SKY — Bold Van Gogh curved oil strokes filling top-to-horizon!
// ----------------------------------------------------------------------------
function paintSky() {
  const pal = ['#0f2240', '#18426c', '#266a8e', '#4694a8', '#c8a632', '#f2cf4e', '#fae89c'];
  const p = makePainting('hill.sky', pal, 0.44);
  const rand = makeRng(101);

  for (let i = 0; i < 6600; i++) {
    const x = rand() * W;
    const y = rand() * (H * 0.72);
    const farH = hillYAtX(HILL_FAR_SPLINE, x).y;
    if (y > farH + 35) continue;

    const dxM = x - MOON.cx, dyM = y - MOON.cy;
    const dM = Math.hypot(dxM, dyM);

    // Swirling flow direction curving upward across the sky and orbiting the moon
    const angSwirl = dM < 230
      ? Math.atan2(dyM, dxM) + Math.PI * 0.5
      : -0.26 + 0.34 * Math.sin(x * 0.0055 + y * 0.0065);

    const band = Math.sin(y * 0.034 + x * 0.011 + Math.sin(x * 0.006) * 2.1);
    if (dM > 170 && band < -0.20 && rand() < 0.70) continue;

    let ci, dotS;
    if (dM < 130) {
      const ring = Math.sin(dM * 0.16);
      ci = ring > -0.15 ? (dM < 58 ? 6 : 5) : (dM < 92 ? 4 : 3);
      dotS = lerp(1.48, 0.92, dM / 130);
    } else if (dM < 215 && rand() < 0.38) {
      ci = rand() < 0.55 ? 4 : 3;
      dotS = lerp(1.05, 0.72, (dM - 130) / 85);
    } else if (rand() < 0.09) {
      ci = rand() < 0.5 ? 5 : 4;
      dotS = lerp(0.55, 0.95, rand());
    } else {
      const n = noise2(x * 0.007, y * 0.009);
      ci = n < 0.35 ? 0 : n < 0.65 ? 1 : n < 0.87 ? 2 : 3;
      dotS = lerp(0.62, 1.08, n);
    }
    addDot(p, x, y, 220, ci, angSwirl, dotS);
  }

  // Glowing concentric Van Gogh moon swirl in the upper right (bold chunky golden dabs!)
  for (let i = 0; i < 1650; i++) {
    const a = rand() * TAU;
    const r = Math.pow(rand(), 0.58) * MOON.r * 1.12;
    const ringWave = Math.sin(r * 0.20 + a * 0.5);
    if (r > 34 && ringWave < -0.35 && rand() < 0.65) continue;
    const x = MOON.cx + Math.cos(a) * r;
    const y = MOON.cy + Math.sin(a) * r;
    const ci = r < 40 ? 6 : r < 72 ? 5 : r < 100 ? 4 : 2;
    const dotS = r < 45 ? lerp(1.35, 1.65, rand()) : lerp(1.25, 0.80, r / (MOON.r * 1.12));
    addDot(p, x, y, 210, ci, a + Math.PI * 0.5, dotS);
  }
  return p;
}

// ----------------------------------------------------------------------------
// 2. LUMINOUS DRIFTING NIGHT CLOUDS — Fuller hearts, delicate wispy rims!
// ----------------------------------------------------------------------------
function paintClouds() {
  const pal = ['#2b5474', '#4e84a0', '#84b8c2', '#c8dede', '#ebe3c6'];
  const p = makePainting('hill.clouds', pal, 0.20);
  const rand = makeRng(202);
  const puffs = [
    { cx: W * 0.15, cy: H * 0.14, rx: 108, ry: 60, n: 850 },
    { cx: W * 0.33, cy: H * 0.12, rx: 102, ry: 58, n: 820 },
    { cx: W * 0.24, cy: H * 0.20, rx: 118, ry: 48, n: 700 },
    { cx: W * 0.58, cy: H * 0.20, rx: 94,  ry: 46, n: 640 }
  ];
  for (const pf of puffs) {
    for (let i = 0; i < pf.n; i++) {
      const a = rand() * TAU;
      const r = Math.pow(rand(), 0.62);
      const lx = Math.cos(a) * r;
      const ly = Math.sin(a) * r;
      const x = pf.cx + lx * pf.rx;
      const y = pf.cy + ly * pf.ry;
      const lit = clamp(0.45 + lx * 0.28 - ly * 0.36 + (rand() - 0.5) * 0.24, 0, 0.999);
      // Broader soft oil puffs inside cloud core, finer feathery dabs on outer cloud silhouette!
      const dotS = lerp(1.32, 0.62, r) * lerp(0.88, 1.14, rand());
      addDot(p, x, y, 165, Math.floor(lit * pal.length), a + Math.PI * 0.5, dotS);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// 3. SCULPTURAL BÉZIER ROLLING GRASSY HILLS — Organic meadow patches & blades!
// Solid, grounded rolling slopes painted with dappled sun/shadow meadow patches
// and wind-bent tufts & blades of grass (no horizontal wave stripes!).
// ----------------------------------------------------------------------------
function paintBezierHill(name, segs, opts) {
  const {
    palette, seed, z, dots, depthPx,
    hasGrass = true,
    tuftCount = 0,
    crestBlades = 0,
    dabMin = 0.85, dabMax = 1.40,
    bladeHeight = 22
  } = opts;
  const p = makePainting(name, palette, 0.36);
  const rand = makeRng(seed);
  const maxIdx = palette.length - 1;

  // A. Organic rolling meadow patches (sunlit glades & deep shaded hollows, zero wave bands!)
  const patchDots = Math.max(1400, dots - tuftCount * 22 - crestBlades * 6);
  for (let i = 0; i < patchDots; i++) {
    const u = rand();
    const pt = evalSpline(segs, u);
    const frac = Math.pow(rand(), 1.02);
    const dDown = frac * depthPx;
    const x = pt.x + (rand() - 0.5) * 18;
    const y = pt.y + dDown + (rand() - 0.5) * 14;
    if (y > H + 14) continue;

    // Broad rolling light/shadow patches + medium meadow-clover mottling
    const broadPatch = noise2(x * 0.0034 + y * 0.0012 + seed * 0.31, y * 0.0046 - x * 0.0009 + seed * 0.17);
    const midPatch = noise2(x * 0.0115 + seed * 0.13, y * 0.0145 - seed * 0.21);
    const patchLight = broadPatch * 0.68 + midPatch * 0.32;

    // Gentle slope lighting: sunlit near upper rolling shoulder, richer shadow deeper in valley
    const ridgeGlow = Math.exp(-dDown / (depthPx * 0.28)) * (0.28 + 0.32 * smoothstep(0.18, 0.78, u));
    const shade = clamp(0.18 + patchLight * 0.72 + ridgeGlow - frac * 0.42 + (rand() - 0.5) * 0.14, 0, 0.999);

    // Reserve brightest golden tip color mainly for sunlit patches & grass blades
    const patchCap = hasGrass ? maxIdx - 0.35 : maxIdx + 0.95;
    const ci = Math.min(maxIdx, Math.floor(shade * patchCap));

    // Lush, overlapping broad impasto patch dabs for rich grounded earth
    const dotS = lerp(dabMin, dabMax, 0.25 + 0.75 * Math.pow(frac, 0.65)) * lerp(0.90, 1.24, patchLight);
    // Gentle organic patch stroke angle following rolling contour + subtle upward grass tilt
    const patchAng = pt.ang + (broadPatch - 0.5) * 0.48 - 0.12 * rand();
    addDot(p, x, y, z + (rand() - 0.5) * 10, ci, patchAng, dotS, 1.0);
  }

  // Helper to paint one continuous, wind-curved blade of grass (5-7 closely stacked tapered dots!)
  const addGrassBlade = (rx, ry, h, lean, baseS, brightBias) => {
    const steps = h > 26 ? 7 : h > 16 ? 6 : 4;
    const baseTilt = -Math.PI * 0.5 + lean * 0.45;
    for (let k = 0; k < steps; k++) {
      const t = k / (steps - 1);
      // Graceful arched grass blade: upright at root, sweeping smoothly rightward in the uphill breeze
      const bend = t * t * h * (0.65 + 0.38 * lean);
      const bx = rx + Math.cos(baseTilt) * (t * h * 0.35) + bend;
      const by = ry - t * h * (0.96 - 0.28 * t);
      if (by > H + 10) continue;
      // Tangent angle along the curved blade so `stroke` gently sways along the blade curve!
      const tang = Math.atan2(-(0.96 - 0.56 * t), Math.cos(baseTilt) * 0.35 + 2 * t * (0.65 + 0.38 * lean));
      // Taper cleanly from grounded stem to razor-fine sunlit blade tip
      const dotS = baseS * lerp(0.76, 0.26, t);
      const shade = clamp(0.28 + t * 0.56 + brightBias * 0.26 + (rand() - 0.5) * 0.08, 0, 0.999);
      const ci = Math.min(maxIdx, Math.floor(shade * (maxIdx + 0.99)));
      addDot(p, bx, by, z - 5 - t * 4, ci, tang, dotS, 1.0);
    }
  };

  // B. Backlit silhouette blades of grass along the rolling Bézier ridge crest!
  for (let b = 0; b < crestBlades; b++) {
    const u = clamp((b + (rand() - 0.5) * 0.85) / Math.max(1, crestBlades), 0.005, 0.995);
    const pt = evalSpline(segs, u);
    const clusterOff = (rand() - 0.5) * 8;
    const sunPatch = noise2(pt.x * 0.004 + seed, pt.y * 0.005);
    const h = bladeHeight * lerp(0.55, 1.15, rand()) * (0.75 + 0.45 * sunPatch);
    const lean = lerp(0.22, 0.72, rand()) + pt.ang * 0.35;
    const baseS = lerp(dabMin * 0.52, dabMin * 0.82, rand());
    addGrassBlade(pt.x + clusterOff, pt.y + rand() * 8, h, lean, baseS, 0.38 + 0.42 * sunPatch);
  }

  // C. Clustered organic grass tufts scattered in patches across the rolling slope!
  for (let tIdx = 0; tIdx < tuftCount; tIdx++) {
    const u = rand();
    const pt = evalSpline(segs, u);
    const frac = Math.pow(rand(), 1.08);
    const tx = pt.x + (rand() - 0.5) * 16;
    const ty = pt.y + 12 + frac * (depthPx - 18);
    if (ty > H + 6) continue;

    const sunPatch = noise2(tx * 0.0038 + seed * 0.31, ty * 0.0048 + seed * 0.17);
    const bladesInTuft = 3 + Math.floor(rand() * 3); // 3-5 blades per organic tuft
    const tuftScale = lerp(0.72, 1.25, frac); // Taller, bolder foreground grass tufts!
    for (let j = 0; j < bladesInTuft; j++) {
      const fan = (j / Math.max(1, bladesInTuft - 1) - 0.5) * 0.42;
      const rx = tx + (rand() - 0.5) * 14 * tuftScale;
      const ry = ty + (rand() - 0.5) * 7 * tuftScale;
      const h = bladeHeight * tuftScale * lerp(0.60, 1.18, rand());
      const lean = lerp(0.28, 0.68, rand()) + fan + pt.ang * 0.25;
      const baseS = lerp(dabMin * 0.48, dabMin * 0.78, frac) * lerp(0.88, 1.12, rand());
      addGrassBlade(rx, ry, h, lean, baseS, (sunPatch - 0.25) * 0.95);
    }
  }

  return p;
}

// ----------------------------------------------------------------------------
// 4. MANY THIN, TRANSPARENT MULTI-STRAND WIND FILAMENTS (deliberately translucent!)
// Each branch from the sketch is painted as a delicate bundle of 3-4 parallel
// whisper-thin strands with tapered dot thickness & silky transparency so the
// opaque oil hills, hilltop tree, clouds & starry sky glow right through!
// ----------------------------------------------------------------------------
function paintWindStrands(name, polyCurves, opts) {
  const {
    palette, seed, z,
    subStrands = 3,
    strandSpread = 14,
    dotsPerStrand = 260,
    dotScaleMin = 0.20,
    dotScaleMax = 0.40,
    alphaMin = 0.16,
    alphaMax = 0.42
  } = opts;
  const p = makePainting(name, palette, 0.09);
  const rand = makeRng(seed);

  for (let c = 0; c < polyCurves.length; c++) {
    const curve = polyCurves[c];
    for (let sIdx = 0; sIdx < subStrands; sIdx++) {
      // Spread thin parallel strands gracefully across the bundle width
      const sFrac = subStrands > 1 ? (sIdx / (subStrands - 1)) * 2 - 1 : 0; // -1..1
      const baseOff = sFrac * strandSpread;
      // Each individual thin strand has its own slightly different weight & translucency!
      const strandW = lerp(dotScaleMin, dotScaleMax, 1.0 - 0.55 * Math.abs(sFrac)) * lerp(0.85, 1.15, rand());
      const strandA = lerp(alphaMin, alphaMax, 1.0 - 0.50 * Math.abs(sFrac));

      for (let i = 0; i < dotsPerStrand; i++) {
        const u = rand();
        // Gentle breathing gust breaks along each thin strand
        const gustWave = 0.5 + 0.5 * Math.sin(u * Math.PI * 5.0 + c * 1.9 + sIdx * 1.3);
        if (gustWave < 0.16 && rand() < 0.78) continue;

        const pt = curve.evalAt(u);
        const len = Math.hypot(pt.dx, pt.dy) || 1;
        const nx = -pt.dy / len;
        const ny = pt.dx / len;

        // Bundle stays tight at left entry, fans into cleanly separated gossamer threads mid-climb, and converges at spiral tips!
        const bundleEnv = 0.28 + 0.88 * Math.sin(u * Math.PI);
        const lateral = baseOff * bundleEnv + (rand() - 0.5) * 0.55;
        const x = pt.x + nx * lateral;
        const y = pt.y + ny * lateral;

        // Taper both thickness & transparency gracefully at entry, shared trunk convergence, and curling tips!
        const endFade = smoothstep(0.0, 0.12, u) * smoothstep(1.0, 0.80, u);
        // Dampen opacity where multiple branches converge on the left trunk so overdraw stays truly transparent!
        const trunkDamp = lerp(0.50, 1.0, smoothstep(0.0, 0.36, u));
        const dotS = strandW * (0.64 + 0.42 * endFade) * (0.78 + 0.26 * gustWave);
        const dotO = strandA * trunkDamp * (0.35 + 0.65 * endFade) * (0.62 + 0.40 * gustWave);

        const core = 1.0 - Math.min(1, Math.abs(sFrac));
        const liftGlow = smoothstep(0.25, 0.82, u);
        const shade = clamp(core * 0.48 + liftGlow * 0.34 + (rand() - 0.5) * 0.28, 0, 0.999);
        addDot(p, x, y, z + c * 2, Math.floor(shade * palette.length), pt.ang, dotS, dotO);
      }
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// 5. SCULPTED HILLTOP TREE — Solid trunk dabs & finer sunlit outer foliage dabs!
// ----------------------------------------------------------------------------
function paintTree() {
  const pal = ['#1a1714', '#3d2e22', '#0d2926', '#1c4d3b', '#3b7c4e', '#88a648', '#e5c648'];
  const p = makePainting('hill.tree', pal, 0.14);
  const rand = makeRng(505);
  const rootX = TREE_ANCHOR.x;
  const rootY = TREE_ANCHOR.y + 12;

  for (let i = 0; i < 480; i++) {
    const k = rand();
    const tx = rootX + 20 * k * k + (rand() - 0.5) * lerp(24, 10, k);
    const ty = rootY - k * 148;
    addDot(p, tx, ty, -8, rand() < 0.55 ? 0 : 1, -Math.PI * 0.46 + 0.18 * k, lerp(1.05, 0.65, k));
  }
  const boughs = [
    { ex: rootX + 82, ey: rootY - 156 },
    { ex: rootX - 58, ey: rootY - 148 },
    { ex: rootX + 28, ey: rootY - 198 }
  ];
  for (const b of boughs) {
    for (let i = 0; i < 120; i++) {
      const k = rand();
      const bx = lerp(rootX + 12, b.ex, k) + (rand() - 0.5) * lerp(11, 4, k);
      const by = lerp(rootY - 98, b.ey, k) + (rand() - 0.5) * lerp(11, 4, k);
      addDot(p, bx, by, -6, rand() < 0.6 ? 0 : 1, Math.atan2(b.ey - (rootY - 98), b.ex - (rootX + 12)), lerp(0.75, 0.42, k));
    }
  }

  const crownCx = rootX + 24;
  const crownCy = rootY - 168;
  for (let i = 0; i < 2900; i++) {
    const a = rand() * TAU;
    const r = Math.pow(rand(), 0.55);
    const lob = 1.0 + 0.14 * Math.cos(3 * a - 0.3) + 0.10 * Math.sin(5 * a + 0.7) + 0.12 * Math.cos(2 * a - 0.2);
    const lx = Math.cos(a) * r * lob;
    const ly = Math.sin(a) * r * lob;
    const x = crownCx + lx * 116 + Math.max(0, -ly) * 26;
    const y = crownCy + ly * 84;
    const lit = clamp(0.42 + lx * 0.38 - ly * 0.42 + (rand() - 0.5) * 0.20, 0, 0.999);
    // Fuller dark-mass dabs inside the crown, crisp smaller sunlit foliage dabs along outer leaves!
    const dotS = lerp(1.08, 0.58, r) * lerp(0.85, 1.15, rand());
    addDot(p, x, y, -16 + (rand() - 0.5) * 18, 2 + Math.floor(lit * 5), -0.35 + a * 0.22, dotS);
  }
  return p;
}

// ----------------------------------------------------------------------------
// 6. AIRY SCATTERED GOLDEN LEAVES — Opaque crisp leaves lifting along the wind!
// ----------------------------------------------------------------------------
function paintLeaves() {
  const pal = ['#d64c24', '#ee8828', '#f6c234', '#fae47c'];
  const p = makePainting('hill.leaves', pal, 0.04);
  const rand = makeRng(707);

  const leafCurves = [WIND_CURL_PATHS[2], WIND_TRUNK_PATHS[0], WIND_FAN_PATHS[1]];
  for (let i = 0; i < 18; i++) {
    const curve = leafCurves[i % leafCurves.length];
    const u = (i + 0.35 + rand() * 0.4) / 18;
    const pt = curve.evalAt(u);
    const cx = pt.x + (rand() - 0.5) * 85;
    const cy = pt.y + (rand() - 0.5) * 68;
    const len = lerp(16, 24, rand());
    const wid = len * 0.44;
    const tilt = pt.ang + (rand() - 0.5) * 1.2;
    const ct = Math.cos(tilt), st = Math.sin(tilt);
    const baseCi = Math.floor(rand() * 3);
    const tipCi = Math.min(3, baseCi + 1);
    const leafS = lerp(0.54, 0.78, rand());
    for (let d = 0; d < 20; d++) {
      const lx = rand() * 2 - 1;
      const maxW = (1 - lx * lx) * 0.85;
      const ly = (rand() * 2 - 1) * maxW;
      const px = lx * len * 0.5, py = ly * wid * 0.5;
      addDot(p, cx + px * ct - py * st, cy + px * st + py * ct, -34, lx > 0.15 ? tipCi : baseCi, tilt, leafS * (1.0 - 0.28 * Math.abs(lx)), 1.0);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// BUILD THE COMPLETE packages/particle-shapes BOOK ({ book, captions, paintingNamed })
// ----------------------------------------------------------------------------
export function createHillBook() {
  const paintings = {
    'hill.sky': paintSky(),
    'hill.clouds': paintClouds(),
    'hill.hill_far': paintBezierHill('hill.hill_far', HILL_FAR_SPLINE, {
      palette: ['#0c1c2e', '#142f44', '#1f495c', '#356a78', '#5c9194'],
      seed: 301, z: 90, dots: 5800, depthPx: 260, hasGrass: false,
      crestBlades: 65, tuftCount: 24, bladeHeight: 13,
      dabMin: 0.78, dabMax: 1.12
    }),
    'hill.hill_mid': paintBezierHill('hill.hill_mid', HILL_MID_SPLINE, {
      palette: ['#0b1f22', '#143a36', '#215d49', '#3b8256', '#7fa24a', '#e4c44e'],
      seed: 302, z: 24, dots: 7400, depthPx: 330, hasGrass: true,
      crestBlades: 165, tuftCount: 95, bladeHeight: 26,
      dabMin: 1.02, dabMax: 1.52
    }),
    'hill.hill_near': paintBezierHill('hill.hill_near', HILL_NEAR_SPLINE, {
      palette: ['#08171a', '#11302a', '#1d4f3c', '#35734b', '#6d9444', '#d8b84a'],
      seed: 303, z: -26, dots: 7800, depthPx: 320, hasGrass: true,
      crestBlades: 175, tuftCount: 110, bladeHeight: 34,
      dabMin: 1.18, dabMax: 1.78
    }),
    // ~84 cleanly separated, hair-thin, gossamer-transparent wind strands tracing the exact branching sketch!
    'hill.wind_low': paintWindStrands('hill.wind_low', WIND_TRUNK_PATHS, {
      palette: ['#72c4d6', '#b0e6e8', '#e6f8f4', '#fdf5d4'],
      seed: 601, z: -28, subStrands: 7, strandSpread: 44, dotsPerStrand: 125,
      dotScaleMin: 0.16, dotScaleMax: 0.30, alphaMin: 0.24, alphaMax: 0.46
    }),
    'hill.wind_mid': paintWindStrands('hill.wind_mid', WIND_CURL_PATHS, {
      palette: ['#7ccbe0', '#b8ecee', '#ecfaf6', '#fef7da'],
      seed: 602, z: -16, subStrands: 7, strandSpread: 40, dotsPerStrand: 135,
      dotScaleMin: 0.17, dotScaleMax: 0.32, alphaMin: 0.26, alphaMax: 0.50
    }),
    'hill.wind_high': paintWindStrands('hill.wind_high', WIND_FAN_PATHS, {
      palette: ['#6cbcd2', '#a8e2e6', '#e0f6f2', '#fbf2ce'],
      seed: 603, z: -12, subStrands: 7, strandSpread: 42, dotsPerStrand: 120,
      dotScaleMin: 0.16, dotScaleMax: 0.30, alphaMin: 0.24, alphaMax: 0.46
    }),
    'hill.tree': paintTree(),
    'hill.leaves': paintLeaves()
  };

  const makePolyArrows = (curves, speeds, reach, vary, run, brush) =>
    curves.map((curve, idx) => ({
      path: curve.toArrowPath(32),
      speed: speeds[idx % speeds.length],
      reach,
      vary,
      run,
      brush
    }));

  const windLowArrows = makePolyArrows(WIND_TRUNK_PATHS, [0.048, 0.044, 0.036, 0.036], 0.056, 0.016, 0.78, 0.58);
  const windMidArrows = makePolyArrows(WIND_CURL_PATHS, [0.040, 0.048, 0.052, 0.049], 0.052, 0.016, 0.80, 0.62);
  const windHighArrows = makePolyArrows(WIND_FAN_PATHS, [0.050, 0.046, 0.044, 0.040], 0.054, 0.016, 0.78, 0.58);

  const leafArrows = [
    { path: WIND_CURL_PATHS[2].toArrowPath(30), speed: 0.049, reach: 0.070, vary: 0.0, run: 0.92, brush: 0.09 },
    { path: WIND_TRUNK_PATHS[0].toArrowPath(30), speed: 0.046, reach: 0.070, vary: 0.0, run: 0.92, brush: 0.09 },
    { path: WIND_FAN_PATHS[1].toArrowPath(30), speed: 0.044, reach: 0.070, vary: 0.0, run: 0.92, brush: 0.09 }
  ];

  // Grounded rolling hills: NO flowing water arrows or ocean swell — instead slow
  // brush-aligned grass sway (`stroke`) + a slow broad uphill breeze ripple (`wave`)!
  // Full-bleed 4:3 framing (zero letterbox bars!)
  const base = { at: [0, 0], size: 1.08 };

  const book = {
    title: 'Hill & Uphill Wind (Bézier Curves)',
    evenDots: true,
    changes: {
      winding: {
        duration: 4.2, river: 'wind', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      swirl: {
        duration: 4.2, river: 'swirl', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      whirl: {
        duration: 4.6, river: 'whirl', whirl: { turns: 1 }, shows: 1, drift: 0.3,
        paces: { least: 0.6, most: 0.9, far: 3, uneven: 0.25, gusts: 0.15 }
      },
      morph: {
        duration: 2.4, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
        paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 }
      }
    },
    change: 'winding',
    entities: {
      sky: {
        label: 'the starry sky',
        dots: 7400,
        brush: 0.92,
        forms: {
          night: {
            painting: 'hill.sky',
            arrows: [
              { swirl: { at: toArrow(MOON.cx, MOON.cy), size: 0.16, turns: 1.6 }, speed: 0.0075, reach: 0.08 },
              { swirl: { at: toArrow(W * 0.34, H * 0.24), size: 0.18, turns: 1.5 }, speed: 0.0060, reach: 0.06 },
              { path: WIND_FAN_PATHS[0].toArrowPath(18), speed: 0.0085, reach: 0.06 }
            ]
          }
        }
      },
      clouds: {
        label: 'the clouds',
        dots: 2800,
        brush: 0.34,
        forms: {
          drifting: {
            painting: 'hill.clouds',
            runs: { by: [0.9, -0.18], speed: 0.0035, round: true },
            flows: [{ kind: 'curl', far: 0.008, duration: 18.0, grain: 1.2, gust: 0.20 }]
          }
        }
      },
      hill_far: {
        label: 'the far hill',
        dots: 4600,
        brush: 0.34,
        forms: {
          ridge: {
            painting: 'hill.hill_far',
            stroke: 0.22,
            flows: [{ kind: 'wave', far: 0.0028, duration: 24.0, waves: 1.2, moves: [0.96, -0.26, 0], along: 'across' }]
          }
        }
      },
      hill_mid: {
        label: 'the middle hill',
        dots: 6200,
        brush: 0.42,
        forms: {
          ridge: {
            painting: 'hill.hill_mid',
            stroke: 0.36,
            flows: [{ kind: 'wave', far: 0.0048, duration: 19.5, waves: 1.4, moves: [0.95, -0.30, 0], along: 'across' }]
          }
        }
      },
      hill_near: {
        label: 'the near hill',
        dots: 6400,
        brush: 0.48,
        forms: {
          ridge: {
            painting: 'hill.hill_near',
            stroke: 0.44,
            flows: [{ kind: 'wave', far: 0.0068, duration: 16.0, waves: 1.6, moves: [0.94, -0.32, 0], along: 'across' }]
          }
        }
      },
      tree: {
        label: 'the hilltop tree',
        dots: 3400,
        brush: 0.28,
        forms: {
          swaying: {
            painting: 'hill.tree',
            swing: { about: toArrow(TREE_ANCHOR.x, TREE_ANCHOR.y), angle: 0.042, duration: 6.8 }
          }
        }
      },
      wind_high: {
        label: 'the outflow wind tendrils',
        dots: 1550,
        brush: 0.58,
        forms: {
          rising: {
            painting: 'hill.wind_high',
            arrows: windHighArrows,
            flows: [{ kind: 'curl', far: 0.007, duration: 12.0, grain: 1.4, gust: 0.20 }]
          }
        }
      },
      wind_mid: {
        label: 'the curling wind hooks',
        dots: 1950,
        brush: 0.62,
        forms: {
          rising: {
            painting: 'hill.wind_mid',
            arrows: windMidArrows,
            flows: [{ kind: 'curl', far: 0.008, duration: 10.5, grain: 1.6, gust: 0.22 }]
          }
        }
      },
      wind_low: {
        label: 'the valley wind bundle',
        dots: 1600,
        brush: 0.58,
        forms: {
          rising: {
            painting: 'hill.wind_low',
            arrows: windLowArrows,
            flows: [{ kind: 'curl', far: 0.007, duration: 11.0, grain: 1.5, gust: 0.18 }]
          }
        }
      },
      leaves: {
        label: 'the rising leaves',
        dots: 300,
        brush: 0.09,
        forms: {
          lifting: {
            painting: 'hill.leaves',
            arrows: leafArrows,
            flows: [{ kind: 'curl', far: 0.014, duration: 8.5, grain: 2.0, gust: 0.20 }]
          }
        }
      }
    },
    scenes: [
      {
        name: 'hill & wind',
        holds: {
          sky:       { as: 'night',    ...base, depth: 1.35 },
          clouds:    { as: 'drifting', ...base, depth: 0.95 },
          wind_high: { as: 'rising',   ...base, depth: 0.16 },
          hill_far:  { as: 'ridge',    ...base, depth: 0.42 },
          hill_mid:  { as: 'ridge',    ...base, depth: 0.14 },
          wind_mid:  { as: 'rising',   ...base, depth: 0.04 },
          tree:      { as: 'swaying',  ...base, depth: -0.04 },
          hill_near: { as: 'ridge',    ...base, depth: -0.10 },
          wind_low:  { as: 'rising',   ...base, depth: -0.18 },
          leaves:    { as: 'lifting',  ...base, depth: -0.24 }
        }
      },
      {
        name: 'ridge, near',
        holds: {
          sky:       { as: 'night',    at: [-0.04, 0.04],  size: 1.22, depth: 1.30 },
          clouds:    { as: 'drifting', at: [-0.05, 0.05],  size: 1.24, depth: 0.90 },
          wind_high: { as: 'rising',   at: [-0.06, 0.03],  size: 1.32, depth: 0.50 },
          hill_far:  { as: 'ridge',    at: [-0.07, 0.02],  size: 1.30, depth: 0.38 },
          hill_mid:  { as: 'ridge',    at: [-0.10, -0.01], size: 1.42, depth: 0.10 },
          wind_mid:  { as: 'rising',   at: [-0.10, -0.01], size: 1.42, depth: 0.02 },
          tree:      { as: 'swaying',  at: [-0.10, -0.01], size: 1.42, depth: -0.04 },
          hill_near: { as: 'ridge',    at: [-0.12, -0.06], size: 1.48, depth: -0.14 },
          wind_low:  { as: 'rising',   at: [-0.12, -0.04], size: 1.44, depth: -0.20 },
          leaves:    { as: 'lifting',  at: [-0.10, -0.01], size: 1.42, depth: -0.26 }
        }
      },
      {
        name: 'rising gusts',
        holds: {
          sky:       { as: 'night',    at: [0.02, 0.05],  size: 1.14, depth: 1.32 },
          clouds:    { as: 'drifting', at: [0.04, 0.06],  size: 1.16, depth: 0.92 },
          wind_high: { as: 'rising',   at: [0.0, 0.02],   size: 1.20, depth: 0.45 },
          hill_far:  { as: 'ridge',    at: [0.0, 0.04],   size: 1.10, depth: 0.40 },
          hill_mid:  { as: 'ridge',    at: [0.0, 0.05],   size: 1.12, depth: 0.14 },
          wind_mid:  { as: 'rising',   at: [0.02, -0.04], size: 1.24, depth: 0.04 },
          tree:      { as: 'swaying',  at: [0.0, 0.05],   size: 1.12, depth: -0.04 },
          hill_near: { as: 'ridge',    at: [0.0, 0.07],   size: 1.14, depth: -0.10 },
          wind_low:  { as: 'rising',   at: [0.02, -0.03], size: 1.22, depth: -0.18 },
          leaves:    { as: 'lifting',  at: [0.02, -0.04], size: 1.24, depth: -0.24 }
        }
      },
      {
        name: 'starry ascent',
        holds: {
          sky:       { as: 'night',    at: [-0.05, 0.09], size: 1.28, depth: 1.20 },
          clouds:    { as: 'drifting', at: [-0.04, 0.11], size: 1.24, depth: 0.85 },
          wind_high: { as: 'rising',   at: [-0.05, 0.09], size: 1.32, depth: 0.35 },
          hill_far:  { as: 'ridge',    at: [-0.04, 0.15], size: 1.16, depth: 0.44 },
          hill_mid:  { as: 'ridge',    at: [-0.05, 0.19], size: 1.18, depth: 0.18 },
          wind_mid:  { as: 'rising',   at: [-0.05, 0.07], size: 1.30, depth: 0.04 },
          tree:      { as: 'swaying',  at: [-0.05, 0.19], size: 1.18, depth: -0.04 },
          leaves:    { as: 'lifting',  at: [-0.05, 0.07], size: 1.30, depth: -0.20 }
        }
      }
    ]
  };

  const captions = [
    'Three rolling Bézier hills beneath a starry sky, with curved oil-paint winds climbing up the slopes.',
    'Closer on the hilltop ridge: Bézier wind currents lift over the leaning tree and curl upward.',
    'A stronger thermal pulls the wind ribbons higher off the crest into bright curling eddies.',
    'Looking upward as the Bézier winds climb clear of the ridge and merge into the moon’s spiral.'
  ];

  return {
    book,
    captions,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown hill painting: ' + name);
      return paintings[name];
    }
  };
}
