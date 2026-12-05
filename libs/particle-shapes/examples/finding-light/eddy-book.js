/* ============================================================
   RIVER & TWO-BOULDER EDDIES — NATIVE packages/particle-shapes BOOK
   Artistic rendition following the 8-line formula:
     - Grounded opaque mossy riverbanks & sculpted wet river boulders
       with variable per-dot dab sizes (painting.s)
     - Slow flowing deep mountain river current splitting around both boulders
     - Many hair-thin, deliberately transparent surface silk strands &
       counter-rotating paired lee eddies tucked directly behind each boulder
       (painting.o + painting.s)
     - Opaque autumn leaves gliding down the channel & lazily orbiting in the eddies
   ============================================================ */

const W = 1280;
const H = 960;
const TAU = Math.PI * 2;

function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const lerp = (a, b, t) => a + (b - a) * t;
const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};

function hash2(x, y) {
  const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
  return n - Math.floor(n);
}

function noise2(x, y) {
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
  const a = hash2(ix, iy), b = hash2(ix + 1, iy);
  const c = hash2(ix, iy + 1), d = hash2(ix + 1, iy + 1);
  return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
}

function toArrow(px, py) {
  return [
    +(px / W - 0.5).toFixed(4),
    +(((py / H) - 0.5) * (H / W)).toFixed(4)
  ];
}

// ----------------------------------------------------------------------------
// CUBIC BÉZIER & C1-CONTINUOUS CURLING EDDY HOOK BUILDERS
// ----------------------------------------------------------------------------
function evalCubic(seg, t) {
  const [p0, p1, p2, p3] = seg;
  const mt = 1 - t;
  const x = mt * mt * mt * p0[0] + 3 * mt * mt * t * p1[0] + 3 * mt * t * t * p2[0] + t * t * t * p3[0];
  const y = mt * mt * mt * p0[1] + 3 * mt * mt * t * p1[1] + 3 * mt * t * t * p2[1] + t * t * t * p3[1];
  const dx = 3 * mt * mt * (p1[0] - p0[0]) + 6 * mt * t * (p2[0] - p1[0]) + 3 * t * t * (p3[0] - p2[0]);
  const dy = 3 * mt * mt * (p1[1] - p0[1]) + 6 * mt * t * (p2[1] - p1[1]) + 3 * t * t * (p3[1] - p2[1]);
  return { x: x * W, y: y * H, dx: dx * W, dy: dy * H, ang: Math.atan2(dy * H, dx * W) };
}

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
      let lo = 0, hi = cum.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (cum[mid] <= target) lo = mid; else hi = mid;
      }
      const span = (cum[lo + 1] - cum[lo]) || 1;
      const f = (target - cum[lo]) / span;
      const a = pts[lo], b = pts[lo + 1];
      const dx = b[0] - a[0], dy = b[1] - a[1];
      return {
        x: a[0] + dx * f,
        y: a[1] + dy * f,
        dx,
        dy,
        ang: Math.atan2(dy, dx)
      };
    },
    toArrowPath(count = 34) {
      const out = [];
      for (let i = 0; i <= count; i++) {
        const p = this.evalAt(i / count);
        out.push(toArrow(p.x, p.y));
      }
      return out;
    }
  };
}

function splineToPoly(segs, samplesPerSeg = 22) {
  const pts = [];
  for (let s = 0; s < segs.length; s++) {
    const start = s === 0 ? 0 : 1;
    for (let i = start; i <= samplesPerSeg; i++) {
      const p = evalCubic(segs[s], i / samplesPerSeg);
      pts.push([p.x, p.y]);
    }
  }
  return buildPolyCurve(pts);
}

// Smooth Bézier river stem seamlessly entering a logarithmic eddy spiral
// dir = -1 for CCW on screen, +1 for CW on screen (exact C1 tangent continuity!)
function buildEddyHook(stemSegs, spiralOpts) {
  const { radiusPx, turns, dir = -1, decay = 0.22, stemSamples = 18, spiralSamples = 42 } = spiralOpts;
  const pts = [];
  for (let s = 0; s < stemSegs.length; s++) {
    const start = s === 0 ? 0 : 1;
    for (let i = start; i <= stemSamples; i++) {
      const p = evalCubic(stemSegs[s], i / stemSamples);
      pts.push([p.x, p.y]);
    }
  }
  const end = evalCubic(stemSegs[stemSegs.length - 1], 1);
  const mag = Math.hypot(end.dx, end.dy) || 1;
  const tx = end.dx / mag, ty = end.dy / mag;
  // Unit normal pointing toward spiral center
  const nx = -dir * ty, ny = dir * tx;
  const cx = end.x + nx * radiusPx;
  const cy = end.y + ny * radiusPx;
  const startTheta = Math.atan2(-ny, -nx);
  for (let i = 1; i <= spiralSamples; i++) {
    const f = i / spiralSamples;
    const r = radiusPx * Math.pow(decay, f);
    const th = startTheta + dir * turns * TAU * f;
    pts.push([cx + Math.cos(th) * r, cy + Math.sin(th) * r]);
  }
  return buildPolyCurve(pts);
}

// Closed-loop gently swirling eddy pocket curve
function buildEddyLoop(cxN, cyN, rxPx, ryPx, dir = -1, tilt = 0, turns = 1.85, samples = 56) {
  const cx = cxN * W, cy = cyN * H;
  const ct = Math.cos(tilt), st = Math.sin(tilt);
  const pts = [];
  for (let i = 0; i <= samples; i++) {
    const f = i / samples;
    const th = dir * turns * TAU * f;
    const radScale = lerp(1.0, 0.34, f);
    const lx = Math.cos(th) * rxPx * radScale;
    const ly = Math.sin(th) * ryPx * radScale;
    pts.push([cx + lx * ct - ly * st, cy + lx * st + ly * ct]);
  }
  return buildPolyCurve(pts);
}

function makePainting(name, palette, painted = 0.25) {
  return { name, width: W, height: H, painted, palette, x: [], y: [], z: [], a: [], c: [], s: [], o: [] };
}

function addDot(p, x, y, z, ci, angRad, sizeScale = 1.0, opacity = 1.0) {
  p.x.push(x);
  p.y.push(y);
  p.z.push(z);
  const deg = (((angRad * 180) / Math.PI) % 180 + 180) % 180;
  p.a.push(Math.round(deg));
  p.c.push(clamp(ci, 0, p.palette.length - 1));
  p.s.push(sizeScale);
  p.o.push(opacity);
}

// ----------------------------------------------------------------------------
// RIVER GEOMETRY MATCHING THE TWO-BOULDER EDDY SKETCH
// ----------------------------------------------------------------------------
// Two sculpted boulders matching exact layout & shapes in the sketch:
const BOULDER_UPPER = {
  cx: W * 0.335,
  cy: H * 0.335,
  rx: 122,
  ry: 92,
  flatBottom: 0.78, // slightly flattened downstream face (like the sketch)
  tilt: -0.05
};

const BOULDER_LOWER = {
  cx: W * 0.655,
  cy: H * 0.555,
  rx: 108,
  ry: 86,
  flatBottom: 0.80,
  tilt: 0.14
};

// Signed normalized radius (<= 1 inside boulder) for organic boulder silhouette
function boulderField(b, x, y) {
  const dx = x - b.cx, dy = y - b.cy;
  const ct = Math.cos(-b.tilt), st = Math.sin(-b.tilt);
  const lx = (dx * ct - dy * st) / b.rx;
  const ly = (dx * st + dy * ct) / b.ry;
  const ang = Math.atan2(ly, lx);
  // Subtle natural river-stone lobing + gentle dome bump on top + flat lee underside
  const domeBump = Math.exp(-Math.pow((lx + 0.05) * 2.4, 2)) * (ly < 0 ? 0.14 : 0);
  const lobe = 1.0 + 0.07 * Math.cos(3 * ang + 0.4) + 0.05 * Math.sin(2 * ang - 0.6) + domeBump;
  const rEll = Math.hypot(lx, ly) / lobe;
  const rBot = ly > 0 ? ly / b.flatBottom : 0;
  return Math.max(rEll, rBot);
}

// Left & right shoreline X functions framing the meandering top-to-bottom river
function leftBankEdge(y) {
  const yn = y / H;
  return W * (0.095 - 0.032 * Math.sin(yn * Math.PI * 1.15) + 0.135 * smoothstep(0.50, 0.96, yn));
}

function rightBankEdge(y) {
  const yn = y / H;
  return W * (0.58 + 0.255 * smoothstep(0.02, 0.52, yn) - 0.045 * smoothstep(0.74, 1.0, yn));
}

// ----------------------------------------------------------------------------
// A. MAIN CURRENT STREAMLINES — Flowing smoothly around both boulders
// ----------------------------------------------------------------------------
const STREAM_PATHS = [
  // Outer left sweeping arc curving around upper-left boulder -> bottom-left
  splineToPoly([
    [[0.26, 0.02], [0.15, 0.11], [0.10, 0.24], [0.11, 0.37]],
    [[0.11, 0.37], [0.12, 0.48], [0.21, 0.55], [0.27, 0.68]],
    [[0.27, 0.68], [0.30, 0.78], [0.29, 0.88], [0.27, 0.99]]
  ]),
  // Upper-left approach lane filling the pocket above-left of upper boulder (28%, 25%) -> sweeping left flank
  splineToPoly([
    [[0.30, 0.02], [0.25, 0.12], [0.20, 0.21], [0.17, 0.32]],
    [[0.17, 0.32], [0.17, 0.44], [0.24, 0.54], [0.32, 0.65]],
    [[0.32, 0.65], [0.36, 0.75], [0.37, 0.87], [0.36, 0.99]]
  ]),
  // Upper approach crest parting gently just north of upper boulder -> right-shoulder chute
  splineToPoly([
    [[0.33, 0.02], [0.31, 0.12], [0.30, 0.20], [0.40, 0.24]],
    [[0.40, 0.24], [0.46, 0.31], [0.47, 0.44], [0.44, 0.57]],
    [[0.44, 0.57], [0.42, 0.70], [0.45, 0.84], [0.47, 0.99]]
  ]),
  // Central S-chute (left lane): splits right of upper boulder, fills lower-middle channel cleanly (52%, 79%)
  splineToPoly([
    [[0.37, 0.02], [0.43, 0.15], [0.48, 0.28], [0.48, 0.41]],
    [[0.48, 0.41], [0.48, 0.54], [0.47, 0.67], [0.51, 0.79]],
    [[0.51, 0.79], [0.53, 0.88], [0.54, 0.94], [0.55, 0.99]]
  ]),
  // Central S-chute (right lane): sweeps between boulders -> fills pocket right below lower boulder (56%, 80%)
  splineToPoly([
    [[0.41, 0.03], [0.48, 0.16], [0.52, 0.30], [0.52, 0.45]],
    [[0.52, 0.45], [0.52, 0.58], [0.52, 0.70], [0.58, 0.81]],
    [[0.58, 0.81], [0.62, 0.89], [0.64, 0.94], [0.65, 0.99]]
  ]),
  // Lower-channel fill lane sweeping smoothly across the broad lower basin
  splineToPoly([
    [[0.44, 0.04], [0.54, 0.17], [0.66, 0.31], [0.73, 0.45]],
    [[0.73, 0.45], [0.76, 0.59], [0.73, 0.72], [0.68, 0.83]],
    [[0.68, 0.83], [0.67, 0.90], [0.68, 0.95], [0.69, 0.99]]
  ]),
  // Outer right sweeping current arcing gracefully around lower-right boulder -> bottom-right
  splineToPoly([
    [[0.47, 0.04], [0.58, 0.18], [0.72, 0.30], [0.79, 0.45]],
    [[0.79, 0.45], [0.82, 0.58], [0.80, 0.72], [0.77, 0.84]],
    [[0.77, 0.84], [0.76, 0.91], [0.76, 0.95], [0.76, 0.99]]
  ])
];

// ----------------------------------------------------------------------------
// B. ORGANIC ASYMMETRICAL BOULDER LEE EDDIES (matching the sketch's loose curls!)
// ----------------------------------------------------------------------------
const EDDY_UPPER_PATHS = [
  // Primary left-flank sweep -> generous CCW curling wake eddy tucked into upper boulder's lee
  buildEddyHook(
    [
      [[0.29, 0.06], [0.19, 0.17], [0.16, 0.31], [0.19, 0.42]],
      [[0.19, 0.42], [0.22, 0.49], [0.28, 0.52], [0.34, 0.50]]
    ],
    { radiusPx: 42, turns: 1.38, dir: -1, decay: 0.28 }
  ),
  // Inner gentler left-lee curl slightly offset so the wake feels layered and fluid
  buildEddyHook(
    [
      [[0.22, 0.35], [0.21, 0.44], [0.25, 0.49], [0.31, 0.49]]
    ],
    { radiusPx: 27, turns: 1.25, dir: -1, decay: 0.32 }
  ),
  // Smaller, offset right-shoulder peel -> delicate CW counter-curl tucked higher on the right
  buildEddyHook(
    [
      [[0.37, 0.07], [0.44, 0.19], [0.47, 0.32], [0.46, 0.42]],
      [[0.46, 0.42], [0.45, 0.47], [0.43, 0.49], [0.40, 0.48]]
    ],
    { radiusPx: 22, turns: 1.20, dir: 1, decay: 0.30 }
  ),
  // Gentle wake drift peeling softly downward out of the eddy back into the stream
  splineToPoly([
    [[0.31, 0.46], [0.35, 0.52], [0.37, 0.62], [0.39, 0.78]]
  ])
];

const EDDY_LOWER_PATHS = [
  // Primary S-chute peel -> sweeping CCW curling eddy tucked under lower-left of lower boulder
  buildEddyHook(
    [
      [[0.43, 0.15], [0.49, 0.31], [0.51, 0.48], [0.50, 0.63]],
      [[0.50, 0.63], [0.50, 0.72], [0.55, 0.76], [0.61, 0.74]]
    ],
    { radiusPx: 44, turns: 1.42, dir: -1, decay: 0.27 }
  ),
  // Tighter nested CCW curl inside the lower boulder's sheltered pocket
  buildEddyHook(
    [
      [[0.52, 0.56], [0.52, 0.66], [0.55, 0.71], [0.59, 0.71]]
    ],
    { radiusPx: 26, turns: 1.30, dir: -1, decay: 0.32 }
  ),
  // Delicate smaller CW wisp peeling off the lower-right shoulder into the lee tail
  buildEddyHook(
    [
      [[0.54, 0.18], [0.69, 0.33], [0.76, 0.48], [0.75, 0.63]],
      [[0.75, 0.63], [0.74, 0.70], [0.71, 0.74], [0.67, 0.73]]
    ],
    { radiusPx: 22, turns: 1.15, dir: 1, decay: 0.30 }
  ),
  // Wake tail drifting smoothly down-right out of the lower eddy pocket
  splineToPoly([
    [[0.59, 0.72], [0.63, 0.78], [0.65, 0.87], [0.66, 0.97]]
  ])
];

// Soft translucent water-sheen wisps parting closely around each boulder's upstream nose
const FOAM_COLLAR_PATHS = [
  splineToPoly([[[0.33, 0.235], [0.27, 0.245], [0.225, 0.29], [0.215, 0.36]]]),
  splineToPoly([[[0.33, 0.235], [0.39, 0.245], [0.435, 0.295], [0.445, 0.37]]]),
  splineToPoly([[[0.63, 0.455], [0.58, 0.48], [0.545, 0.535], [0.545, 0.60]]]),
  splineToPoly([[[0.63, 0.455], [0.69, 0.465], [0.735, 0.51], [0.745, 0.58]]])
];

// ----------------------------------------------------------------------------
// 1. DEEP MOUNTAIN RIVERBED & WATER BODY (continuous lush teal/indigo riverbed)
// ----------------------------------------------------------------------------
function paintRiverDeep() {
  const pal = ['#05121d', '#092030', '#0f3447', '#194d61', '#266c7e', '#3e8c98'];
  const p = makePainting('eddy.river_deep', pal, 0.58);
  const rand = makeRng(101);

  // Fill the entire river channel densely bank-to-bank so no empty dark voids open up
  let placed = 0;
  let guard = 0;
  while (placed < 9200 && guard < 36000) {
    guard++;
    const y = rand() * H;
    const xL = leftBankEdge(y) - 28;
    const xR = rightBankEdge(y) + 28;
    const x = lerp(xL, xR, rand());
    if (boulderField(BOULDER_UPPER, x, y) < 0.88 || boulderField(BOULDER_LOWER, x, y) < 0.88) continue;
    placed++;

    const d1 = boulderField(BOULDER_UPPER, x, y);
    const d2 = boulderField(BOULDER_LOWER, x, y);
    const nearRock = Math.max(smoothstep(1.52, 0.90, d1), smoothstep(1.52, 0.90, d2));
    const poolNoise = noise2(x * 0.0052, y * 0.0062);
    const channelCenter = 1.0 - Math.abs(((x - xL) / Math.max(1, xR - xL)) * 2 - 1);
    const shade = clamp(0.18 + poolNoise * 0.46 + channelCenter * 0.18 + nearRock * 0.20 + (rand() - 0.5) * 0.14, 0, 0.999);
    const dotS = lerp(1.48, 0.84, nearRock) * lerp(0.88, 1.22, rand());
    addDot(p, x, y, 80 + (rand() - 0.5) * 16, Math.floor(shade * pal.length), Math.PI * 0.48, dotS, 0.96);
  }
  return p;
}

// ----------------------------------------------------------------------------
// 2. PAINTERLY MOSSY RIVERBANKS — Rich directional brushstrokes & layered ferns!
// ----------------------------------------------------------------------------
function paintBank(name, side, seed) {
  const pal = ['#081915', '#113026', '#1e4d37', '#356d45', '#648a44', '#b7a94e', '#26343c'];
  const p = makePainting(name, pal, 0.34);
  const rand = makeRng(seed);
  const dirX = side === 'left' ? 1 : -1;

  // A. Continuous lush underpainting bands hugging the embankment contour (zero black polka-dot gaps)
  for (let i = 0; i < 2400; i++) {
    const y = rand() * H;
    const edge = side === 'left' ? leftBankEdge(y) : rightBankEdge(y);
    const depth = Math.pow(rand(), 0.72);
    const x = side === 'left'
      ? lerp(edge + 10, -28, depth)
      : lerp(edge - 10, W + 28, depth);
    const patch = noise2(x * 0.0042 + seed, y * 0.0052 - seed);
    const shoreWet = smoothstep(0.24, 0.0, depth);
    const ci = shoreWet > 0.55 && rand() < 0.28
      ? 6
      : Math.min(3, Math.floor(clamp(0.10 + patch * 0.58 - shoreWet * 0.22, 0, 0.999) * 3.8));
    const dotS = lerp(1.35, 2.25, depth) * lerp(0.88, 1.18, rand());
    const ang = (side === 'left' ? 0.35 : -0.35) + (patch - 0.5) * 0.4;
    addDot(p, x, y, -12 + depth * 10, ci, ang, dotS, 0.94);
  }

  // B. Sweeping painterly foliage & moss brushstrokes (tightly packed overlapping curved strokes)
  const strokes = 175;
  for (let sIdx = 0; sIdx < strokes; sIdx++) {
    const y0 = rand() * H;
    const edge = side === 'left' ? leftBankEdge(y0) : rightBankEdge(y0);
    const depth = Math.pow(rand(), 0.68);
    const x0 = side === 'left'
      ? lerp(edge - 4, -10, depth)
      : lerp(edge + 4, W + 10, depth);
    const patch = noise2(x0 * 0.0055 + seed, y0 * 0.006 - seed);
    const strokeLen = lerp(34, 86, rand()) * lerp(0.75, 1.25, depth);
    const bend = (rand() - 0.45) * 0.85;
    const baseAng = (side === 'left' ? 0.42 : Math.PI - 0.42) + (patch - 0.5) * 0.9 + (rand() - 0.5) * 0.55;
    const baseCi = clamp(Math.floor((0.20 + patch * 0.62 + depth * 0.16) * 5.2), 1, 4);
    const tipCi = Math.min(5, baseCi + (rand() < 0.55 ? 1 : 0));
    const steps = 16;
    const widthScale = lerp(0.62, 1.18, rand());

    for (let k = 0; k < steps; k++) {
      const f = k / (steps - 1);
      const a = baseAng + bend * f;
      const dist = f * strokeLen;
      const bx = x0 + Math.cos(baseAng + bend * f * 0.5) * dist;
      const by = y0 + Math.sin(baseAng + bend * f * 0.5) * dist;
      // Keep bank brushstrokes nicely on the bank side of the shoreline
      const curEdge = side === 'left' ? leftBankEdge(by) + 18 : rightBankEdge(by) - 18;
      if ((side === 'left' && bx > curEdge) || (side === 'right' && bx < curEdge)) break;
      const env = Math.sin(f * Math.PI);
      const dotS = widthScale * (0.48 + 0.62 * env);
      const ci = f > 0.62 ? tipCi : baseCi;
      addDot(p, bx, by, -20 - f * 4, ci, a, dotS, lerp(0.78, 1.0, env));
    }
  }

  // C. Graceful overhanging shoreline fern & reed brushstrokes leaning over the water
  const tufts = 44;
  for (let tIdx = 0; tIdx < tufts; tIdx++) {
    const y = (tIdx + 0.2 + rand() * 0.6) / tufts * H;
    const edge = side === 'left' ? leftBankEdge(y) : rightBankEdge(y);
    const rxBase = side === 'left' ? edge - 14 - rand() * 44 : edge + 14 + rand() * 44;
    const blades = 3 + Math.floor(rand() * 2);
    for (let b = 0; b < blades; b++) {
      const rx = rxBase + (rand() - 0.5) * 16;
      const ry = y + (rand() - 0.5) * 14;
      const h = lerp(28, 52, rand());
      const steps = 10;
      for (let k = 0; k < steps; k++) {
        const f = k / (steps - 1);
        const bx = rx + dirX * (f * h * 0.36 + f * f * h * 0.56);
        const by = ry - f * h * (0.72 - 0.28 * f) + f * f * 12;
        const tang = Math.atan2(-(0.72 - 0.56 * f) + 2 * f * (12 / h), dirX * (0.36 + 1.12 * f));
        const dotS = lerp(0.68, 0.26, f);
        const ci = f > 0.74 ? 5 : f > 0.38 ? 4 : 3;
        addDot(p, bx, by, -28 - f * 4, ci, tang, dotS, 0.96);
      }
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// 3. SCULPTED WET RIVER BOULDERS — Chunky stone dabs, moss caps, fine wet rims!
// 100% opaque (`o = 1.0`) with deliberate variable dab sizes (`s = 0.42–1.65`)
// ----------------------------------------------------------------------------
function paintBoulder(name, b, seed) {
  const pal = ['#141b24', '#24313d', '#3a4b56', '#5c6f78', '#899ca0', '#c8c9b4', '#214d38', '#4d7c46', '#9ab04c'];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);

  let placed = 0;
  let guard = 0;
  while (placed < 2750 && guard < 18000) {
    guard++;
    const x = b.cx + (rand() * 2 - 1) * (b.rx * 1.18);
    const y = b.cy + (rand() * 2 - 1) * (b.ry * 1.18);
    const r = boulderField(b, x, y);
    if (r > 1.0) continue;
    placed++;

    const lx = (x - b.cx) / b.rx;
    const ly = (y - b.cy) / b.ry;
    const facet = noise2(x * 0.016 + seed, y * 0.018 - seed);
    const mossNoise = noise2(x * 0.014 - seed * 0.5, y * 0.015 + seed * 0.3);

    // Lush emerald/olive moss patch nestled on the upper dry dome of the boulder
    const onMossCap = r < 0.74 && ly < 0.06 && mossNoise > 0.50;
    // Subtle cool wet-stone sheen along the upstream shoulder (smooth, never bead-like!)
    const onWetRim = r > 0.84 && ly < 0.08 && facet > 0.42;

    let ci, dotS, ang;
    if (onMossCap) {
      const mLit = clamp(0.45 - ly * 0.45 - lx * 0.20 + (rand() - 0.5) * 0.22, 0, 0.999);
      ci = 6 + Math.floor(mLit * 3);
      dotS = lerp(0.68, 1.08, rand());
      ang = -0.35 + (mossNoise - 0.5) * 0.8;
    } else if (onWetRim) {
      ci = rand() < 0.35 ? 5 : 4;
      dotS = lerp(0.54, 0.82, rand());
      ang = Math.atan2(ly, lx) + Math.PI * 0.5;
    } else {
      // Sculpted wet stone shading: bright upper-left dome, cool deep shadow on downstream lee face!
      const lit = clamp(0.56 - ly * 0.42 - lx * 0.24 + (facet - 0.5) * 0.28 - smoothstep(0.68, 1.0, r) * 0.24, 0, 0.999);
      ci = Math.min(4, Math.floor(lit * 5.0));
      // Broad chunky impasto rock facets in the core, finer chiseled dabs near edges!
      dotS = lerp(1.52, 0.72, r * r) * lerp(0.86, 1.14, rand());
      ang = Math.atan2(ly, lx) + Math.PI * 0.5 + (facet - 0.5) * 0.35;
    }
    addDot(p, x, y, -32 + r * 14, ci, ang, dotS, 1.0);
  }
  return p;
}

// ----------------------------------------------------------------------------
// 4. MANY THIN, DELIBERATELY TRANSPARENT WATER STRANDS & CURLING EDDIES!
// ----------------------------------------------------------------------------
function paintWaterStrands(name, polyCurves, opts) {
  const {
    palette, seed, z,
    subStrands = 6,
    strandSpread = 28,
    dotsPerStrand = 115,
    dotScaleMin = 0.14,
    dotScaleMax = 0.28,
    alphaMin = 0.22,
    alphaMax = 0.48,
    isEddy = false
  } = opts;
  const p = makePainting(name, palette, 0.10);
  const rand = makeRng(seed);

  for (let c = 0; c < polyCurves.length; c++) {
    const curve = polyCurves[c];
    for (let sIdx = 0; sIdx < subStrands; sIdx++) {
      const sFrac = subStrands > 1 ? (sIdx / (subStrands - 1)) * 2 - 1 : 0;
      const baseOff = sFrac * strandSpread;
      const strandW = lerp(dotScaleMin, dotScaleMax, 1.0 - 0.52 * Math.abs(sFrac)) * lerp(0.86, 1.14, rand());
      const strandA = lerp(alphaMin, alphaMax, 1.0 - 0.45 * Math.abs(sFrac));

      for (let i = 0; i < dotsPerStrand; i++) {
        const u = rand();
        const rippleWave = 0.5 + 0.5 * Math.sin(u * Math.PI * 6.0 + c * 2.1 + sIdx * 1.4);
        if (rippleWave < 0.14 && rand() < 0.72) continue;

        const pt = curve.evalAt(u);
        const len = Math.hypot(pt.dx, pt.dy) || 1;
        const nx = -pt.dy / len, ny = pt.dx / len;

        // Taper bundle tighter as strands spiral into the heart of an eddy curl!
        const bundleEnv = isEddy
          ? lerp(0.85, 0.14, Math.pow(u, 0.85))
          : 0.42 + 0.65 * Math.sin(u * Math.PI);
        const lateral = baseOff * bundleEnv + (rand() - 0.5) * 0.65;
        const x = pt.x + nx * lateral;
        const y = pt.y + ny * lateral;

        const endFade = smoothstep(0.0, 0.10, u) * smoothstep(1.0, 0.82, u);
        const dotS = strandW * (isEddy ? lerp(1.0, 0.52, u) : (0.72 + 0.34 * endFade));
        const dotO = strandA * (0.36 + 0.64 * endFade) * (0.64 + 0.38 * rippleWave);

        const core = 1.0 - Math.min(1, Math.abs(sFrac));
        const curlGlow = isEddy ? smoothstep(0.35, 0.90, u) * 0.36 : 0.18;
        const shade = clamp(core * 0.46 + curlGlow + (rand() - 0.5) * 0.26, 0, 0.999);
        addDot(p, x, y, z + c * 2, Math.floor(shade * palette.length), pt.ang, dotS, dotO);
      }
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// 5. SUBTLE FLOATING AUTUMN LEAVES — Quiet earthy accents drifting in the current
// ----------------------------------------------------------------------------
function paintFloatingLeaves() {
  const pal = ['#5e3420', '#874e28', '#ae7a3e', '#c9ac6c'];
  const p = makePainting('eddy.leaves', pal, 0.03);
  const rand = makeRng(909);

  const paths = [
    STREAM_PATHS[1], STREAM_PATHS[3], STREAM_PATHS[5],
    EDDY_UPPER_PATHS[0], EDDY_LOWER_PATHS[0]
  ];
  for (let i = 0; i < 6; i++) {
    const curve = paths[i % paths.length];
    const u = (0.22 + (i * 0.33) % 0.62);
    const pt = curve.evalAt(u);
    const cx = pt.x + (rand() - 0.5) * 28;
    const cy = pt.y + (rand() - 0.5) * 28;
    const len = lerp(11, 15, rand());
    const wid = len * 0.46;
    const tilt = pt.ang + (rand() - 0.5) * 0.8;
    const ct = Math.cos(tilt), st = Math.sin(tilt);
    const baseCi = Math.floor(rand() * 3);
    const tipCi = Math.min(3, baseCi + 1);
    const leafS = lerp(0.36, 0.48, rand());
    for (let d = 0; d < 14; d++) {
      const lx = rand() * 2 - 1;
      const ly = (rand() * 2 - 1) * (1 - lx * lx) * 0.85;
      const px = lx * len * 0.5, py = ly * wid * 0.5;
      addDot(p, cx + px * ct - py * st, cy + px * st + py * ct, -40, lx > 0.15 ? tipCi : baseCi, tilt, leafS * (1.0 - 0.25 * Math.abs(lx)), lerp(0.56, 0.74, rand()));
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// BUILD THE COMPLETE packages/particle-shapes BOOK ({ book, captions, paintingNamed })
// ----------------------------------------------------------------------------
export function createEddyBook() {
  const paintings = {
    'eddy.river_deep': paintRiverDeep(),
    'eddy.bank_left': paintBank('eddy.bank_left', 'left', 201),
    'eddy.bank_right': paintBank('eddy.bank_right', 'right', 202),
    'eddy.boulder_upper': paintBoulder('eddy.boulder_upper', BOULDER_UPPER, 301),
    'eddy.boulder_lower': paintBoulder('eddy.boulder_lower', BOULDER_LOWER, 302),
    'eddy.stream_strands': paintWaterStrands('eddy.stream_strands', STREAM_PATHS, {
      palette: ['#5cb8ce', '#98e0e6', '#d8f4f2', '#faf5d8'],
      seed: 401, z: -6, subStrands: 6, strandSpread: 34, dotsPerStrand: 115,
      dotScaleMin: 0.14, dotScaleMax: 0.28, alphaMin: 0.22, alphaMax: 0.44, isEddy: false
    }),
    'eddy.eddy_upper': paintWaterStrands('eddy.eddy_upper', EDDY_UPPER_PATHS, {
      palette: ['#6cc6dc', '#aee8ec', '#e2f8f5', '#fdf6dc'],
      seed: 402, z: -14, subStrands: 6, strandSpread: 28, dotsPerStrand: 115,
      dotScaleMin: 0.13, dotScaleMax: 0.26, alphaMin: 0.20, alphaMax: 0.42, isEddy: true
    }),
    'eddy.eddy_lower': paintWaterStrands('eddy.eddy_lower', EDDY_LOWER_PATHS, {
      palette: ['#6cc6dc', '#aee8ec', '#e2f8f5', '#fdf6dc'],
      seed: 403, z: -14, subStrands: 6, strandSpread: 28, dotsPerStrand: 115,
      dotScaleMin: 0.13, dotScaleMax: 0.26, alphaMin: 0.20, alphaMax: 0.42, isEddy: true
    }),
    'eddy.foam_collars': paintWaterStrands('eddy.foam_collars', FOAM_COLLAR_PATHS, {
      palette: ['#86d4de', '#c8eef0', '#eefaf8'],
      seed: 404, z: -20, subStrands: 5, strandSpread: 18, dotsPerStrand: 72,
      dotScaleMin: 0.13, dotScaleMax: 0.24, alphaMin: 0.14, alphaMax: 0.30, isEddy: false
    }),
    'eddy.leaves': paintFloatingLeaves()
  };

  const makeArrows = (curves, speeds, reach, vary, run, brush, extra = {}) =>
    curves.map((curve, idx) => ({
      path: curve.toArrowPath(34),
      speed: speeds[idx % speeds.length],
      reach,
      vary,
      run,
      brush,
      ...extra
    }));

  const deepArrows = makeArrows(STREAM_PATHS, [0.030, 0.036, 0.042, 0.040, 0.032], 0.16, 0.07, 0.80, 0.56);
  const strandArrows = makeArrows(STREAM_PATHS, [0.040, 0.046, 0.052, 0.050, 0.042], 0.056, 0.018, 0.82, 0.62, {
    pace: [0.85, 1.25, 1.30, 0.90]
  });
  const eddyUpperArrows = makeArrows(EDDY_UPPER_PATHS, [0.044, 0.038, 0.042, 0.036], 0.046, 0.018, 0.86, 0.58, {
    pace: [1.35, 1.05, 0.52, 0.36],
    size: [1.05, 0.95, 0.72, 0.48],
    opacity: [0.85, 1.0, 0.78, 0.38]
  });
  const eddyLowerArrows = makeArrows(EDDY_LOWER_PATHS, [0.044, 0.038, 0.042, 0.036], 0.046, 0.018, 0.86, 0.58, {
    pace: [1.35, 1.05, 0.52, 0.36],
    size: [1.05, 0.95, 0.72, 0.48],
    opacity: [0.85, 1.0, 0.78, 0.38]
  });
  const foamArrows = makeArrows(FOAM_COLLAR_PATHS, [0.028, 0.028, 0.026, 0.026], 0.034, 0.05, 0.72, 0.42);

  const leafArrows = [
    { path: STREAM_PATHS[1].toArrowPath(30), speed: 0.040, reach: 0.06, vary: 0.0, run: 0.90, brush: 0.08 },
    { path: STREAM_PATHS[2].toArrowPath(30), speed: 0.046, reach: 0.06, vary: 0.0, run: 0.90, brush: 0.08 },
    { path: STREAM_PATHS[4].toArrowPath(30), speed: 0.042, reach: 0.06, vary: 0.0, run: 0.90, brush: 0.08 },
    { path: EDDY_UPPER_PATHS[0].toArrowPath(30), speed: 0.036, reach: 0.055, vary: 0.0, run: 0.92, brush: 0.08 },
    { path: EDDY_LOWER_PATHS[0].toArrowPath(30), speed: 0.036, reach: 0.055, vary: 0.0, run: 0.92, brush: 0.08 }
  ];

  const base = { at: [0, 0], size: 1.08 };

  const book = {
    title: 'River & Boulder Eddies (Core Particle Engine)',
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
      river_deep: {
        label: 'the deep river current',
        dots: 8200,
        brush: 0.56,
        forms: {
          flowing: {
            painting: 'eddy.river_deep',
            arrows: deepArrows,
            flows: [{ kind: 'curl', far: 0.005, duration: 14.0, grain: 1.3, gust: 0.16 }]
          }
        }
      },
      stream_strands: {
        label: 'the surface silk currents',
        dots: 2500,
        brush: 0.60,
        forms: {
          gliding: {
            painting: 'eddy.stream_strands',
            arrows: strandArrows,
            flows: [{ kind: 'curl', far: 0.005, duration: 11.5, grain: 1.5, gust: 0.18 }]
          }
        }
      },
      eddy_upper: {
        label: 'the upper boulder eddies',
        dots: 1550,
        brush: 0.52,
        forms: {
          curling: {
            painting: 'eddy.eddy_upper',
            arrows: eddyUpperArrows,
            flows: [{ kind: 'curl', far: 0.0035, duration: 11.5, grain: 1.8, gust: 0.12 }]
          }
        }
      },
      eddy_lower: {
        label: 'the lower boulder eddies',
        dots: 1750,
        brush: 0.56,
        forms: {
          curling: {
            painting: 'eddy.eddy_lower',
            arrows: eddyLowerArrows,
            flows: [{ kind: 'curl', far: 0.004, duration: 10.5, grain: 1.8, gust: 0.14 }]
          }
        }
      },
      foam_collars: {
        label: 'the boulder bow foam',
        dots: 700,
        brush: 0.40,
        forms: {
          parting: {
            painting: 'eddy.foam_collars',
            arrows: foamArrows,
            flows: [{ kind: 'curl', far: 0.003, duration: 8.0, grain: 2.2, gust: 0.18 }]
          }
        }
      },
      bank_left: {
        label: 'the left mossy bank',
        dots: 5000,
        brush: 0.42,
        forms: {
          shore: {
            painting: 'eddy.bank_left',
            stroke: 0.34,
            flows: [{ kind: 'wave', far: 0.0022, duration: 18.0, waves: 1.3, moves: [0.3, 0.95, 0], along: 'upright' }]
          }
        }
      },
      bank_right: {
        label: 'the right mossy bank',
        dots: 5000,
        brush: 0.42,
        forms: {
          shore: {
            painting: 'eddy.bank_right',
            stroke: 0.34,
            flows: [{ kind: 'wave', far: 0.0022, duration: 18.0, waves: 1.3, moves: [-0.3, 0.95, 0], along: 'upright' }]
          }
        }
      },
      boulder_upper: {
        label: 'the upper river boulder',
        dots: 2400,
        brush: 0.14,
        forms: {
          stone: {
            painting: 'eddy.boulder_upper',
            stroke: 0.04
          }
        }
      },
      boulder_lower: {
        label: 'the lower river boulder',
        dots: 2200,
        brush: 0.14,
        forms: {
          stone: {
            painting: 'eddy.boulder_lower',
            stroke: 0.04
          }
        }
      },
      leaves: {
        label: 'the subtle floating leaves',
        dots: 170,
        brush: 0.05,
        forms: {
          drifting: {
            painting: 'eddy.leaves',
            arrows: leafArrows,
            flows: [{ kind: 'curl', far: 0.006, duration: 12.0, grain: 1.8, gust: 0.12 }]
          }
        }
      }
    },
    scenes: [
      {
        name: 'river & eddies',
        holds: {
          river_deep:    { as: 'flowing',  ...base, depth: 0.40 },
          stream_strands:{ as: 'gliding',  ...base, depth: 0.12 },
          eddy_upper:    { as: 'curling',  ...base, depth: 0.02 },
          eddy_lower:    { as: 'curling',  ...base, depth: 0.02 },
          foam_collars:  { as: 'parting',  ...base, depth: -0.04 },
          bank_left:     { as: 'shore',    ...base, depth: -0.10 },
          bank_right:    { as: 'shore',    ...base, depth: -0.10 },
          boulder_upper: { as: 'stone',    ...base, depth: -0.16 },
          boulder_lower: { as: 'stone',    ...base, depth: -0.16 },
          leaves:        { as: 'drifting', ...base, depth: -0.22 }
        }
      },
      {
        name: 'upper eddy, near',
        holds: {
          river_deep:    { as: 'flowing',  at: [0.16, 0.10],  size: 1.46, depth: 0.40 },
          stream_strands:{ as: 'gliding',  at: [0.16, 0.10],  size: 1.46, depth: 0.12 },
          eddy_upper:    { as: 'curling',  at: [0.16, 0.10],  size: 1.46, depth: 0.00 },
          eddy_lower:    { as: 'curling',  at: [0.16, 0.10],  size: 1.46, depth: 0.04 },
          foam_collars:  { as: 'parting',  at: [0.16, 0.10],  size: 1.46, depth: -0.04 },
          bank_left:     { as: 'shore',    at: [0.16, 0.10],  size: 1.46, depth: -0.10 },
          boulder_upper: { as: 'stone',    at: [0.16, 0.10],  size: 1.46, depth: -0.16 },
          boulder_lower: { as: 'stone',    at: [0.16, 0.10],  size: 1.46, depth: -0.16 },
          leaves:        { as: 'drifting', at: [0.16, 0.10],  size: 1.46, depth: -0.22 }
        }
      },
      {
        name: 'lower eddy, near',
        holds: {
          river_deep:    { as: 'flowing',  at: [-0.14, -0.10], size: 1.48, depth: 0.40 },
          stream_strands:{ as: 'gliding',  at: [-0.14, -0.10], size: 1.48, depth: 0.12 },
          eddy_upper:    { as: 'curling',  at: [-0.14, -0.10], size: 1.48, depth: 0.04 },
          eddy_lower:    { as: 'curling',  at: [-0.14, -0.10], size: 1.48, depth: 0.00 },
          foam_collars:  { as: 'parting',  at: [-0.14, -0.10], size: 1.48, depth: -0.04 },
          bank_right:    { as: 'shore',    at: [-0.14, -0.10], size: 1.48, depth: -0.10 },
          boulder_upper: { as: 'stone',    at: [-0.14, -0.10], size: 1.48, depth: -0.16 },
          boulder_lower: { as: 'stone',    at: [-0.14, -0.10], size: 1.48, depth: -0.16 },
          leaves:        { as: 'drifting', at: [-0.14, -0.10], size: 1.48, depth: -0.22 }
        }
      }
    ]
  };

  const captions = [
    'A calm mountain river parts around two mossy boulders, curling back into paired counter-rotating eddies.',
    'Closer on the upper stone: water parts at the mossy nose and loops lazily back into its sheltered lee.',
    'Down the S-bend chute: current bends past the lower boulder while autumn leaves turn slowly in the wake.'
  ];

  return {
    book,
    captions,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown eddy painting: ' + name);
      return paintings[name];
    }
  };
}
