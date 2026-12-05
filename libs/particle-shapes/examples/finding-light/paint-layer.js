/* ============================================================
   FINDING LIGHT — THE PAINT LAYER
   Sits cleanly underneath Entities. Knows HOW to paint any pure shape
   (cube, sphere, circleDot, thread, ripple, overlapGlow, starrySky)
   into standard @dotwork/particle-shapes painting records using
   consistent style knobs (dabScale, opacity, lightDir, shimmer, palette).

   Entities own geometry, anchors, snapping, and motion;
   this layer owns brushwork, texture, lighting, and pigment.
   ============================================================ */

export const W = 1280;
export const H = 960;
export const TAU = Math.PI * 2;

export function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
export const lerp = (a, b, t) => a + (b - a) * t;
export const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};

export function hash2(x, y) {
  const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
  return n - Math.floor(n);
}

export function noise2(x, y) {
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
  const a = hash2(ix, iy), b = hash2(ix + 1, iy);
  const c = hash2(ix, iy + 1), d = hash2(ix + 1, iy + 1);
  return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
}

export function makePainting(name, palette, painted = 0.24, width = W, height = H) {
  return { name, width, height, painted, palette, x: [], y: [], z: [], a: [], c: [], s: [], o: [] };
}

export function addDot(p, x, y, z, ci, angRad, sizeScale = 1.0, opacity = 1.0) {
  p.x.push(x);
  p.y.push(y);
  p.z.push(z);
  const deg = (((angRad * 180) / Math.PI) % 180 + 180) % 180;
  p.a.push(Math.round(deg));
  p.c.push(clamp(ci, 0, p.palette.length - 1));
  p.s.push(sizeScale);
  p.o.push(opacity);
}

// Default Paint Layer knobs ("smaller and many" Starry Night / Ghibli oil-and-silk aesthetic)
export const PAINT_PRESETS = {
  oil: {
    dabScale: 1.0,
    opacity: 0.96,
    shimmer: 0.35,
    edgeWeight: 1.0,
    centerDotAlpha: 0.0, // single-particle center dot: 0 = completely transparent/hidden by default!
    lightDir: [-0.52, -0.58, 0.63]
  },
  silk: {
    dabScale: 0.72,
    opacity: 0.68,
    shimmer: 0.65,
    edgeWeight: 0.85,
    centerDotAlpha: 0.0,
    lightDir: [-0.45, -0.62, 0.64]
  },
  bold: {
    dabScale: 1.38,
    opacity: 1.0,
    shimmer: 0.22,
    edgeWeight: 1.2,
    centerDotAlpha: 0.0,
    lightDir: [-0.58, -0.50, 0.64]
  }
};

function mergeKnobs(knobs = {}) {
  const base = PAINT_PRESETS[knobs.preset || 'oil'] || PAINT_PRESETS.oil;
  const ld = knobs.lightDir || base.lightDir;
  const lm = Math.hypot(ld[0], ld[1], ld[2]) || 1;
  return {
    ...base,
    ...knobs,
    lightDir: [ld[0] / lm, ld[1] / lm, ld[2] / lm]
  };
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 1: STARRY SKY BACKDROP
// ----------------------------------------------------------------------------
export function paintSky(name, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { seed = 101, count = 9800, swirlCenters = [[W * 0.20, H * 0.24], [W * 0.80, H * 0.22]] } = opts;
  const pal = knobs.palette || ['#0a1628', '#122b4a', '#1d4a70', '#32728e', '#c8a632', '#f2cf4e', '#fae89c'];
  const p = makePainting(name, pal, 0.40);
  const rand = makeRng(seed);

  for (let i = 0; i < count; i++) {
    const x = rand() * W;
    const y = rand() * H;
    let bestD = Infinity, ang = -0.22 + 0.32 * Math.sin(x * 0.005 + y * 0.006);
    for (const [cx, cy] of swirlCenters) {
      const d = Math.hypot(x - cx, y - cy);
      if (d < bestD) {
        bestD = d;
        if (d < 250) ang = Math.atan2(y - cy, x - cx) + Math.PI * 0.5;
      }
    }
    const band = Math.sin(y * 0.032 + x * 0.012 + Math.sin(x * 0.006) * 2.0);
    if (bestD > 190 && band < -0.25 && rand() < 0.62) continue;

    let ci, dotS;
    if (rand() < 0.072) {
      ci = rand() < 0.45 ? 6 : rand() < 0.78 ? 5 : 4;
      dotS = lerp(0.30, 0.60, rand()) * k.dabScale;
    } else {
      const n = noise2(x * 0.0065, y * 0.0075);
      ci = n < 0.36 ? 0 : n < 0.66 ? 1 : n < 0.88 ? 2 : 3;
      dotS = lerp(0.40, 0.72, n) * k.dabScale;
    }
    addDot(p, x, y, 220, ci, ang, dotS, 1.0);
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 2: CIRCLE-WITH-DOT ENTITIES (☉)
// Single luminous circle + translucent pastel interior wash + crisp bright center dot
// ----------------------------------------------------------------------------
export function paintCircleDots(name, circles, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const {
    seed = 301,
    z = -18,
    washDots = 92,
    rimDots = 96,
    coreDots = 28,
    showSharedDots = [] // optional array of { x, y, r } pairwise shared center points!
  } = opts;
  const pal = knobs.palette || [
    '#e86c7c', '#f29e62', '#ecd058', '#5ec68c', '#62acee', '#a884f0', // 0-5: soft pastel wash
    '#ffb8c2', '#ffd2a6', '#fff0a8', '#aef0c8', '#b4dcff', '#dac4ff', // 6-11: crisp luminous rims
    '#f8d868', '#ffffff'                                              // 12-13: center dots & shared hearts
  ];
  const p = makePainting(name, pal, 0.24);
  const rand = makeRng(seed);

  for (const c of circles) {
    const washCi = ((c.ci ?? 0) % 6 + 6) % 6;
    const rimCi = 6 + washCi;
    const isLarge = c.r > 55;
    const wCount = Math.round(washDots * (isLarge ? 2.4 : 1.0));
    const rCount = Math.round(rimDots * (isLarge ? 2.2 : 1.0));

    // 1. Soft translucent interior wash (fills evenly so it never reads as a hollow donut)
    for (let i = 0; i < wCount; i++) {
      const a = rand() * TAU;
      const rf = Math.sqrt(rand()) * 0.96;
      const dotS = lerp(0.28, 0.18, rf) * k.dabScale * lerp(0.85, 1.15, rand());
      const dotO = lerp(0.14, 0.28, rf) * k.opacity * (isLarge ? 0.65 : 1.0);
      addDot(p, c.x + Math.cos(a) * c.r * rf, c.y + Math.sin(a) * c.r * rf, z, washCi, a + Math.PI * 0.5, dotS, dotO);
    }

    // 2. ONE single crisp luminous circle rim at exact radius c.r
    for (let i = 0; i < rCount; i++) {
      const a = (i / rCount) * TAU + (rand() - 0.5) * 0.025;
      const rf = lerp(0.98, 1.02, rand());
      const ci = rand() < 0.80 ? rimCi : washCi;
      const dotS = lerp(0.16, 0.25, rand()) * k.dabScale * k.edgeWeight;
      addDot(p, c.x + Math.cos(a) * c.r * rf, c.y + Math.sin(a) * c.r * rf, z, ci, a + Math.PI * 0.5, dotS, lerp(0.76, 0.98, rand()) * k.opacity);
    }

    // 3. OPTIONAL SINGLE-PARTICLE CENTER DOT (1 larger crisp particle, transparency controlled by knob!)
    const dotAlpha = opts.centerDotAlpha ?? k.centerDotAlpha ?? 0;
    if (dotAlpha > 0.001) {
      addDot(p, c.x, c.y, z - 2, 13, 0, clamp(c.r * 0.055, 0.95, 1.85) * k.dabScale, dotAlpha);
    }
  }

  // Optional glowing shared center dots birthed where pairs of circles meet!
  const sharedAlpha = opts.sharedDotAlpha ?? k.centerDotAlpha ?? 0;
  if (sharedAlpha > 0.001) {
    for (const sc of showSharedDots) {
      addDot(p, sc.x, sc.y, z - 2, 12, 0, 1.45 * k.dabScale, sharedAlpha);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 2B: STACKED 3D LUMINOUS SPHERES (e.g., 3D Flower of Life / Metatron's Cube!)
// Each sphere is a true 3D point-cloud sphere centered at (c.x, c.y, c.z) with
// 3D spherical lighting, swirling painterly currents, translucent glass/oil rim glow,
// and optional single-particle center dot (centerDotAlpha knob: 0 = hidden!).
// Because every sphere has true XYZ coordinates, the whole constellation rotates &
// stacks in 3D space!
// ----------------------------------------------------------------------------
export function paintSphereCluster3D(name, spheres, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const {
    seed = 251,
    dotsPerSphere = 680,
    translucency = 0.62,
    frontShaded = false,
    glow = 0,
    sizePx = null,
    centerDotAlpha
  } = opts;
  const pal = opts.palette || knobs.palette || [
    '#241430', '#18345a', '#1e5c78', // 0-2: velvet shadow & indigo depth
    '#f27084', '#f8a656', '#fce05c', '#58d494', '#5cb4f8', '#b084f8', // 3-8: luminous jewel tints
    '#fff2d4', '#ffffff'             // 9-10: warm rim glow & radiant white-gold specular
  ];
  const p = sizePx
    ? makePainting(name, pal, 0.28, sizePx, sizePx)
    : makePainting(name, pal, 0.28);
  const rand = makeRng(seed);
  const [lx, ly, lz] = k.lightDir;
  const dotAlpha = centerDotAlpha ?? k.centerDotAlpha ?? 0;

  for (let sIdx = 0; sIdx < spheres.length; sIdx++) {
    const sp = spheres[sIdx];
    const cz = sp.z || 0;
    const tintCi = 3 + (((sp.ci ?? sIdx) % 6 + 6) % 6);
    const count = sp.dots || dotsPerSphere;
    const haloCount = glow > 0 ? Math.round(count * 0.20 * glow) : 0;
    const coreCount = glow > 0 ? Math.round(count * 0.14 * glow) : 0;
    const shellCount = Math.max(36, count - haloCount - coreCount);

    // 1. 3D luminous spherical shell (crisp 3D volume + glowing Fresnel rim)
    for (let i = 0; i < shellCount; i++) {
      let nx, ny, nz, lon;
      if (frontShaded) {
        const a = rand() * TAU;
        const onRim = rand() < 0.28;
        const rf = onRim ? lerp(0.84, 1.0, rand()) : Math.sqrt(rand()) * 0.96;
        nx = Math.cos(a) * rf;
        ny = Math.sin(a) * rf;
        nz = Math.sqrt(Math.max(0, 1 - rf * rf));
        lon = a;
      } else {
        const u = rand();
        const sinLat = rand() * 2 - 1;
        const lat = Math.asin(sinLat);
        lon = u * TAU;
        nx = Math.cos(lat) * Math.cos(lon);
        ny = Math.sin(lat);
        nz = Math.cos(lat) * Math.sin(lon);
      }

      const swirl = Math.sin(ny * 4.5 + lon * 1.5 + sIdx * 1.3 + noise2(nx * 2.2 + sIdx, ny * 2.2) * 3.0);
      const rawDot = nx * lx + ny * ly + nz * lz;
      const ndotl = clamp((frontShaded ? 0.42 : 0.45) + 0.58 * rawDot + glow * 0.20, 0, 1);
      const fresnel = Math.pow(1 - Math.abs(nz), 1.45);

      let ci;
      if (frontShaded) {
        if (rawDot > 0.68 - glow * 0.10) ci = 10;
        else if (rawDot > 0.42 - glow * 0.10) ci = rand() < 0.65 ? 9 : tintCi;
        else if (fresnel > 0.50) ci = rand() < (0.50 + glow * 0.25) ? 9 : tintCi;
        else if (rawDot < -0.26 && glow < 0.5) ci = rand() < 0.45 ? 1 : 2;
        else if (rawDot < -0.05) ci = rand() < (0.35 - glow * 0.18) ? 2 : tintCi;
        else ci = tintCi;
      } else {
        if (ndotl > 0.78 - glow * 0.10 && fresnel < 0.58) ci = 10;
        else if (fresnel > 0.58 || ndotl > 0.62) ci = rand() < (0.52 + glow * 0.24) ? 9 : tintCi;
        else if (ndotl < 0.24 && glow < 0.5) ci = rand() < 0.5 ? 0 : 1;
        else ci = swirl > 0.12 || glow > 0.4 ? tintCi : (rand() < 0.35 ? 2 : tintCi);
      }

      const dotS = lerp(0.24, 0.56, clamp(ndotl * 0.6 + fresnel * 0.5, 0, 1)) * k.dabScale * lerp(0.85, 1.15, rand());
      const dotO = frontShaded
        ? clamp(lerp(0.78, 1.0, ndotl * 0.45 + fresnel * 0.55) * translucency * k.opacity, 0.58, 1.0)
        : clamp(lerp(0.36 + glow * 0.30, 0.98, fresnel * 0.72 + ndotl * 0.42) * translucency * k.opacity, 0.26, 1.0);
      const ang = Math.atan2(ny, nx) + Math.PI * 0.5 + swirl * 0.25;

      addDot(p, sp.x + nx * sp.r, sp.y + ny * sp.r, cz + nz * sp.r, ci, ang, dotS, dotO);
    }

    // 2. Radiant self-lit inner core (warm luminous light glowing from inside the 3D sphere!)
    for (let i = 0; i < coreCount; i++) {
      const u = rand();
      const sinLat = rand() * 2 - 1;
      const lat = Math.asin(sinLat);
      const lon = u * TAU;
      const rf = Math.pow(rand(), 0.75) * 0.56;
      const nx = Math.cos(lat) * Math.cos(lon);
      const ny = Math.sin(lat);
      const nz = Math.cos(lat) * Math.sin(lon);
      const ci = rf < 0.26 ? 10 : (rf < 0.46 ? 9 : tintCi);
      const dotS = lerp(1.15, 0.55, rf / 0.56) * k.dabScale;
      const dotO = lerp(0.88, 0.34, rf / 0.56) * glow * k.opacity;
      addDot(p, sp.x + nx * sp.r * rf, sp.y + ny * sp.r * rf, cz + nz * sp.r * rf, ci, lon, dotS, dotO);
    }

    // 3. Soft luminous 3D bloom halo (wide, low-opacity overlapping light dabs — real glow, not speckle!)
    for (let i = 0; i < haloCount; i++) {
      const u = rand();
      const sinLat = rand() * 2 - 1;
      const lat = Math.asin(sinLat);
      const lon = u * TAU;
      const f = Math.pow(rand(), 0.72);
      const rHalo = sp.r * (0.85 + f * 0.72 * glow);
      const nx = Math.cos(lat) * Math.cos(lon);
      const ny = Math.sin(lat);
      const nz = Math.cos(lat) * Math.sin(lon);
      const ci = f < 0.32 ? (rand() < 0.55 ? 9 : tintCi) : tintCi;
      const dotS = lerp(1.05, 1.62, f) * k.dabScale * lerp(0.88, 1.14, rand());
      const dotO = lerp(0.28, 0.06, Math.pow(f, 1.15)) * glow * k.opacity;
      addDot(p, sp.x + nx * rHalo, sp.y + ny * rHalo, cz + nz * rHalo, ci, Math.atan2(ny, nx) + Math.PI * 0.5, dotS, dotO);
    }

    // Optional single larger particle right at the exact 3D center (0 = completely transparent!)
    if (dotAlpha > 0.001) {
      addDot(p, sp.x, sp.y, cz, 10, 0, clamp(sp.r * 0.04, 1.0, 1.8) * k.dabScale, dotAlpha);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 3: OVERLAP LENS / SHARED CENTER LUMINOUS CORE
// Soft volumetric light birthed wherever two spheres/circles meet (Vesica Piscis!)
// ----------------------------------------------------------------------------
export function paintOverlapGlows(name, overlaps, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { seed = 341, z = -18, dotsPerOverlap = 320, swell = false, dabMax = 0.46, dabMin = 0.14 } = opts;
  const pal = opts.palette || knobs.palette || ['#b84276', '#e4749c', '#f8b2be', '#fee6c6', '#fffdf2'];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);

  for (const ov of overlaps) {
    const ang = ov.angle || 0;
    const ca = Math.cos(ang), sa = Math.sin(ang);
    const rx = ov.rx || 26, ry = ov.ry || 48;
    for (let i = 0; i < dotsPerOverlap; i++) {
      const a = rand() * TAU;
      const rf = Math.pow(rand(), 0.80);
      const swellF = swell ? (1.0 + 0.12 * Math.sin(a * 3 + seed) + 0.08 * Math.cos(a * 5)) : 1.0;
      const lx = Math.cos(a) * rx * rf * swellF;
      const ly = Math.sin(a) * ry * rf * swellF;
      const x = ov.x + lx * ca - ly * sa;
      const y = ov.y + lx * sa + ly * ca;
      const core = 1 - rf;
      const ci = Math.floor(clamp(core * 0.94 + (rand() - 0.5) * 0.18, 0, 0.999) * pal.length);
      const dotS = lerp(dabMax, dabMin, Math.pow(rf, 0.85)) * k.dabScale * lerp(0.84, 1.16, rand());
      const dotO = (rf < 0.38 ? 0.92 : lerp(0.68, 0.09, (rf - 0.38) / 0.62)) * k.opacity;
      addDot(p, x, y, z - (swell ? core * 16 : 0), ci, ang + a + Math.PI * 0.5, dotS, dotO);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 4: SHIMMERING SILK THREADS & MULTI-STRAND CURRENTS (stratified zero-gap silk!)
// Accepts a single polyCurve OR an array of polyCurves.
// ----------------------------------------------------------------------------
export function paintThread(name, polyCurveOrList, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const curves = Array.isArray(polyCurveOrList) ? polyCurveOrList : [polyCurveOrList];
  const {
    seed = 421,
    z = -18,
    dots = 5600,
    dotsPerStrand = null,
    jitter = 0.45,
    subStrands = 1,
    strandSpread = 0,
    dotScaleMin = 0.07,
    dotScaleMax = 0.13,
    alphaMin = 0.46,
    alphaMax = 0.88,
    endTaper = false
  } = opts;
  const pal = opts.palette || knobs.palette || ['#c47e16', '#e8ad28', '#f9d656', '#fff1a8', '#ffffff'];
  const p = makePainting(name, pal, 0.12);
  const rand = makeRng(seed);
  const perStrand = dotsPerStrand ?? Math.round(dots / (subStrands * curves.length));

  for (let c = 0; c < curves.length; c++) {
    const curve = curves[c];
    for (let sIdx = 0; sIdx < subStrands; sIdx++) {
      const sFrac = subStrands > 1 ? (sIdx / (subStrands - 1)) * 2 - 1 : 0;
      const baseOff = sFrac * strandSpread;
      const strandW = lerp(dotScaleMin, dotScaleMax, 1.0 - 0.50 * Math.abs(sFrac));
      const strandA = lerp(alphaMin, alphaMax, 1.0 - 0.36 * Math.abs(sFrac));

      for (let i = 0; i < perStrand; i++) {
        const u = (i + rand()) / perStrand; // stratified -> zero gaps or clumps!
        const pt = curve.evalAt(u);
        const len = Math.hypot(pt.dx, pt.dy) || 1;
        const nx = -pt.dy / len, ny = pt.dx / len;
        const env = endTaper ? (0.32 + 0.72 * Math.sin(u * Math.PI)) : 1.0;
        const lat = baseOff * env + (rand() - 0.5) * jitter;
        const shimmer = 0.5 + 0.5 * Math.sin(u * TAU * (endTaper ? 2.5 : 9) + c * 1.9 + sIdx * 1.4);
        const endFade = endTaper ? smoothstep(0.0, 0.08, u) * smoothstep(1.0, 0.86, u) : 1.0;
        const isGlint = !endTaper && subStrands === 1 && rand() < 0.18 * (0.6 + k.shimmer);
        const core = 1.0 - Math.min(1, Math.abs(sFrac));
        const ci = isGlint
          ? pal.length - 1
          : Math.floor(clamp((subStrands > 1 ? core * 0.58 : 0.28) + shimmer * (subStrands > 1 ? 0.28 : 0.56) + (rand() - 0.5) * 0.24, 0, 0.999) * pal.length);
        const dotS = (isGlint ? lerp(dotScaleMin * 1.1, dotScaleMax * 1.15, rand()) : lerp(dotScaleMin, strandW, shimmer)) * (0.72 + 0.34 * endFade) * k.dabScale;
        const dotO = (isGlint ? 0.98 : lerp(alphaMin, strandA, shimmer)) * (0.42 + 0.58 * endFade) * k.opacity;
        const pz = opts.useCurveZ ? (pt.z || 0) + (rand() - 0.5) * jitter : z + c;
        addDot(p, pt.x + nx * lat, pt.y + ny * lat, pz, ci, pt.ang, dotS, dotO);
      }
    }
  }
  return p;
}

// Luminous starlight awareness sparks riding along one or more silk threads
export function paintTravelerDots(name, polyCurveOrList, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const curves = Array.isArray(polyCurveOrList) ? polyCurveOrList : [polyCurveOrList];
  const {
    count = 16,
    radiusPx = 7.5,
    dotsPerSpark = 30,
    seed = 505,
    z = -30
  } = opts;
  const pal = opts.palette || knobs.palette || ['#d88c1c', '#f6c844', '#fce992', '#fffdf0'];
  const p = makePainting(name, pal, 0.04);
  const rand = makeRng(seed);

  for (let i = 0; i < count; i++) {
    const curve = curves[i % curves.length];
    const u = (i + 0.5) / count;
    const pt = curve.evalAt(u);
    for (let d = 0; d < dotsPerSpark; d++) {
      const a = rand() * TAU;
      const rf = Math.pow(rand(), 0.72);
      const r = rf * radiusPx;
      const ci = rf < 0.35 ? 3 : rf < 0.65 ? 2 : rf < 0.85 ? 1 : 0;
      const dotS = lerp(0.46, 0.18, rf) * k.dabScale;
      const dotO = (rf < 0.55 ? 1.0 : lerp(0.85, 0.28, (rf - 0.55) / 0.45)) * k.opacity;
      addDot(p, pt.x + Math.cos(a) * r, pt.y + Math.sin(a) * r, z - (1 - rf) * 4, ci, pt.ang, dotS, dotO);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 5: RADIAL EXPANDING RIPPLE RINGS
// ----------------------------------------------------------------------------
export function paintRipples(name, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const {
    rings = 4,
    innerFrac = 0.16,
    travelFrac = 0.30,
    dotsPerRing = 84,
    seed = 405,
    sizePx = 512,
    dotScaleMin = 0.11,
    dotScaleMax = 0.20,
    alphaMin = 0.26,
    alphaMax = 0.60,
    wobblePx = 2.0
  } = opts;
  const pal = opts.palette || knobs.palette || ['#1c7292', '#3eb6d4', '#7ce6f2', '#e0fbfa'];
  const p = makePainting(name, pal, 0.22, sizePx, sizePx);
  const rand = makeRng(seed);
  const mid = sizePx * 0.5;

  for (let rk = 0; rk < rings; rk++) {
    const frac = (rk + 0.35) / rings;
    const rBase = (innerFrac + frac * travelFrac) * sizePx;
    const phase = rk * 1.9 + seed * 0.1;
    for (let i = 0; i < dotsPerRing; i++) {
      const a = (i / dotsPerRing) * TAU + (rand() - 0.5) * (TAU / dotsPerRing) * 0.5;
      const r = rBase + Math.sin(a * 3 + phase) * wobblePx + (rand() - 0.5) * 1.1;
      const shimmer = 0.5 + 0.5 * Math.sin(a * 4 + phase);
      const ci = Math.min(pal.length - 1, Math.floor(clamp(0.28 + shimmer * 0.55 + rand() * 0.20, 0, 0.999) * pal.length));
      addDot(p, mid + Math.cos(a) * r, mid + Math.sin(a) * r, 4 + rk, ci, a + Math.PI * 0.5, lerp(dotScaleMin, dotScaleMax, shimmer) * k.dabScale, lerp(alphaMin, alphaMax, shimmer) * k.opacity);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 6: TRUE 3D PAINTED SPHERE (equirectangular map for body: 'ball')
// ----------------------------------------------------------------------------
export function paintSphere(name, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const {
    dots = 9200,
    seed = 201,
    swirlBands = 5.0,
    vortexCount = 3,
    dabMin = 0.44,
    dabMax = 0.88,
    zJitter = 8,
    opacity = k.opacity
  } = opts;
  const pal = opts.palette || knobs.palette || ['#38160c', '#823414', '#c6641c', '#ea9c2c', '#f8ce54', '#fce89c', '#fff9de'];
  const SW = 1024, SH = 512;
  const p = makePainting(name, pal, 0.58, SW, SH);
  const rand = makeRng(seed);

  const vortices = Array.from({ length: vortexCount }, () => ({
    lon: (rand() - 0.5) * TAU,
    lat: (rand() - 0.5) * Math.PI * 0.62,
    r: lerp(0.32, 0.56, rand()),
    dir: rand() < 0.5 ? 1 : -1
  }));

  for (let i = 0; i < dots; i++) {
    const u = rand();
    const sinLat = rand() * 2 - 1;
    const lat = Math.asin(sinLat);
    const lon = (u - 0.5) * TAU;
    const v = lat / Math.PI + 0.5;
    const sx = Math.cos(lat) * Math.cos(lon), sy = Math.sin(lat), sz = Math.cos(lat) * Math.sin(lon);
    const n1 = noise2(sx * 2.4 + sz * 1.8 + seed * 0.13, sy * 3.1 - sx * 1.4 + seed * 0.27);
    const n2 = noise2(sz * 4.8 - sy * 2.5 + seed * 0.41, sx * 4.2 + sy * 3.6);
    const bandWave = Math.sin(sy * swirlBands * Math.PI + (n1 - 0.5) * 4.2 + Math.cos(lon * 2) * 0.7);
    let vortGlow = 0, vortAng = 0;
    for (const vt of vortices) {
      let dLon = lon - vt.lon;
      if (dLon > Math.PI) dLon -= TAU;
      if (dLon < -Math.PI) dLon += TAU;
      const dLat = lat - vt.lat;
      const d = Math.hypot(dLon * Math.cos(lat), dLat);
      if (d < vt.r) {
        const f = 1 - d / vt.r;
        vortGlow = Math.max(vortGlow, f * (0.5 + 0.5 * Math.sin(d * 18 + Math.atan2(dLat, dLon) * 2)));
        vortAng = Math.atan2(dLat, dLon) + vt.dir * Math.PI * 0.45;
      }
    }
    const shade = clamp(0.34 + 0.26 * bandWave + 0.28 * (n1 * 0.65 + n2 * 0.35 - 0.35) + 0.20 * (1 - Math.abs(sy)) + vortGlow * 0.42 + (rand() - 0.5) * 0.12, 0, 0.999);
    const ci = Math.floor(shade * pal.length);
    const dotS = lerp(dabMin, dabMax, clamp(shade * 0.8 + vortGlow * 0.4, 0, 1)) * k.dabScale * lerp(0.84, 1.18, rand());
    addDot(p, u * SW, v * SH, (rand() - 0.5) * zJitter, ci, vortGlow > 0.15 ? vortAng : (n1 - 0.5) * 0.75, dotS, opacity);
  }
  return p;
}

// Translucent 3D atmospheric phasing halo wrapping around a 3D sphere (body: 'ball')
export function paintSphereHalo3D(name, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const {
    dots = 5200,
    seed = 211,
    ribbonCount = 9,
    dotScaleMin = 0.12,
    dotScaleMax = 0.24,
    alphaMin = 0.14,
    alphaMax = 0.38
  } = opts;
  const pal = opts.palette || knobs.palette || ['#d49422', '#f4c842', '#fce888', '#fff8de', '#8ee6ee'];
  const SW = 1024, SH = 512;
  const p = makePainting(name, pal, 0.28, SW, SH);
  const rand = makeRng(seed);

  for (let rIdx = 0; rIdx < ribbonCount; rIdx++) {
    const latBase = lerp(-Math.PI * 0.42, Math.PI * 0.42, (rIdx + 0.5) / ribbonCount);
    const tilt = lerp(-0.35, 0.35, rand());
    const phase = rand() * TAU;
    const countHere = Math.round(dots / ribbonCount);
    for (let i = 0; i < countHere; i++) {
      const u = rand();
      const lon = u * TAU;
      const lat = clamp(latBase + tilt * Math.sin(lon + phase) + (rand() - 0.5) * 0.14, -Math.PI * 0.48, Math.PI * 0.48);
      const v = lat / Math.PI + 0.5;
      const shimmer = 0.5 + 0.5 * Math.sin(lon * 3 + rIdx * 1.4);
      const dotS = lerp(dotScaleMin, dotScaleMax, shimmer) * k.dabScale * lerp(0.82, 1.18, rand());
      const dotO = lerp(alphaMin, alphaMax, shimmer) * k.opacity * lerp(0.70, 1.05, rand());
      const ci = Math.floor(clamp(shimmer * 0.72 + rand() * 0.32, 0, 0.999) * pal.length);
      addDot(p, u * SW, v * SH, (rand() - 0.5) * 14, ci, tilt * Math.cos(lon + phase), dotS, dotO);
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 7: TRUE 3D PAINTED CUBE (all 6 faces in XYZ with 3D directional lighting!)
// Turns freely in 3D via spin / turn while retaining crisp painterly bevel edges & face brushwork!
// ----------------------------------------------------------------------------
export function paintCube3D(name, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { dots = 9000, seed = 701, halfPx = 280 } = opts;
  const pal = knobs.palette || ['#0f1c2e', '#1a3856', '#2b5f7e', '#4c94a6', '#88cbd2', '#d8f4f4', '#fce89c'];
  const SIZE = 1024;
  const mid = SIZE * 0.5;
  const p = makePainting(name, pal, 0.46, SIZE, SIZE);
  const rand = makeRng(seed);
  const [lx, ly, lz] = k.lightDir;

  // 6 cube faces: normal n, tangent uAxis, bitangent vAxis
  const faces = [
    { n: [ 0,  0,  1], u: [ 1,  0,  0], v: [ 0,  1,  0] }, // front
    { n: [ 0,  0, -1], u: [-1,  0,  0], v: [ 0,  1,  0] }, // back
    { n: [ 1,  0,  0], u: [ 0,  0, -1], v: [ 0,  1,  0] }, // right
    { n: [-1,  0,  0], u: [ 0,  0,  1], v: [ 0,  1,  0] }, // left
    { n: [ 0, -1,  0], u: [ 1,  0,  0], v: [ 0,  0,  1] }, // top
    { n: [ 0,  1,  0], u: [ 1,  0,  0], v: [ 0,  0, -1] }  // bottom
  ];

  const faceDots = Math.round((dots * 0.82) / 6);
  for (let fIdx = 0; fIdx < 6; fIdx++) {
    const f = faces[fIdx];
    const ndotl = clamp(0.48 + 0.52 * (f.n[0] * lx + f.n[1] * ly + f.n[2] * lz), 0.08, 0.96);
    for (let i = 0; i < faceDots; i++) {
      const su = rand() * 2 - 1;
      const sv = rand() * 2 - 1;
      const px = (f.n[0] + f.u[0] * su + f.v[0] * sv) * halfPx;
      const py = (f.n[1] + f.u[1] * su + f.v[1] * sv) * halfPx;
      const pz = (f.n[2] + f.u[2] * su + f.v[2] * sv) * halfPx;

      // Painterly oil brushwork swirl across each face
      const n = noise2(su * 2.6 + fIdx * 3.1, sv * 2.6 - fIdx * 1.7);
      const edgeRim = Math.max(Math.abs(su), Math.abs(sv));
      const rimBoost = smoothstep(0.82, 1.0, edgeRim) * 0.24;
      const shade = clamp(ndotl * 0.82 + (n - 0.5) * 0.28 + rimBoost + (rand() - 0.5) * 0.10, 0, 0.999);
      const ci = Math.min(pal.length - 2, Math.floor(shade * (pal.length - 1)));
      const dotS = lerp(0.42, 0.82, shade) * k.dabScale * lerp(0.85, 1.15, rand());
      const ang = (n - 0.5) * 1.2 + (fIdx % 2) * 0.5;
      addDot(p, mid + px, mid + py, pz, ci, ang, dotS, k.opacity);
    }
  }

  // Crisp luminous golden-ivory painterly strokes tracing all 12 edges of the 3D cube!
  const edges = [
    [[-1,-1,-1],[ 1,-1,-1]], [[-1, 1,-1],[ 1, 1,-1]], [[-1,-1, 1],[ 1,-1, 1]], [[-1, 1, 1],[ 1, 1, 1]],
    [[-1,-1,-1],[-1, 1,-1]], [[ 1,-1,-1],[ 1, 1,-1]], [[-1,-1, 1],[-1, 1, 1]], [[ 1,-1, 1],[ 1, 1, 1]],
    [[-1,-1,-1],[-1,-1, 1]], [[ 1,-1,-1],[ 1,-1, 1]], [[-1, 1,-1],[-1, 1, 1]], [[ 1, 1,-1],[ 1, 1, 1]]
  ];
  const edgeDots = Math.round((dots * 0.18) / 12);
  for (const [a, b] of edges) {
    for (let i = 0; i < edgeDots; i++) {
      const t = (i + rand()) / edgeDots;
      const px = lerp(a[0], b[0], t) * halfPx;
      const py = lerp(a[1], b[1], t) * halfPx;
      const pz = lerp(a[2], b[2], t) * halfPx;
      const ci = rand() < 0.55 ? pal.length - 1 : pal.length - 2;
      addDot(p, mid + px, mid + py, pz, ci, Math.atan2(b[1] - a[1], b[0] - a[0]), lerp(0.24, 0.38, rand()) * k.dabScale * k.edgeWeight, Math.min(1, k.opacity + 0.1));
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT SHAPE 8: FLOATING WORLD COIN & PAINTERLY PINE FOREST
// ----------------------------------------------------------------------------
export function paintWorldCoin(name, coin, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { cx, cy, rx, ry, thick } = coin;
  const { seed = 601 } = opts;
  const pal = opts.palette || knobs.palette || [
    '#0c1620', '#1d2b3a', '#344858', '#5c707a', '#8ea0a4',             // chiseled cliff stone
    '#0a1f20', '#153d34', '#276246', '#4a8a52', '#84aa4a', '#e4c852',  // lush meadow glades
    '#f4ca44', '#fff4b8'                                               // glowing golden source roots
  ];
  const p = makePainting(name, pal, 0.34);
  const rand = makeRng(seed);

  for (let i = 0; i < 4600; i++) {
    const a = lerp(0.02, Math.PI - 0.02, rand());
    const depth = rand();
    const x = cx + Math.cos(a) * rx * lerp(0.96, 1.02, rand());
    const topY = cy + Math.sin(a) * ry;
    const y = topY + depth * thick;
    const facet = noise2(x * 0.015, y * 0.02);
    const sideLight = 0.52 - 0.36 * Math.cos(a) - depth * 0.40 + (facet - 0.5) * 0.26;
    const ci = Math.min(4, Math.max(0, Math.floor(clamp(sideLight, 0, 0.999) * 5)));
    const dotS = lerp(0.84, 0.54, depth * 0.5) * k.dabScale * lerp(0.84, 1.16, rand());
    addDot(p, x, y, -6 + depth * 6, ci, Math.PI * 0.5 + (facet - 0.5) * 0.35, dotS, k.opacity);
  }

  for (let tIdx = 0; tIdx < 7; tIdx++) {
    const a = lerp(0.22, Math.PI - 0.22, (tIdx + 0.5) / 7);
    const bx = cx + Math.cos(a) * rx * 0.88;
    const by = cy + Math.sin(a) * ry;
    for (let kIdx = 0; kIdx < 36; kIdx++) {
      const f = kIdx / 35;
      const sx = bx + Math.sin(f * Math.PI * 1.5 + tIdx) * 14;
      const sy = by + f * thick * 0.94;
      addDot(p, sx, sy, -10, f > 0.55 ? 12 : 11, Math.PI * 0.5, lerp(0.18, 0.30, f) * k.dabScale, lerp(0.45, 0.84, f) * k.opacity);
    }
  }

  for (let i = 0; i < 7400; i++) {
    const a = rand() * TAU;
    const r = Math.sqrt(rand());
    const x = cx + Math.cos(a) * rx * r;
    const y = cy + Math.sin(a) * ry * r;
    const patch = noise2(x * 0.005 + seed, y * 0.008 - seed);
    const rimSun = smoothstep(0.55, 1.0, r) * (Math.sin(a) < 0 ? 0.30 : 0.08);
    const shade = clamp(0.18 + patch * 0.68 + rimSun + (rand() - 0.5) * 0.16, 0, 0.999);
    const ci = 5 + Math.min(5, Math.floor(shade * 6));
    const dotS = lerp(0.56, 0.92, 0.4 + 0.6 * (y - (cy - ry)) / (2 * ry)) * k.dabScale * lerp(0.86, 1.14, rand());
    addDot(p, x, y, -14 + (y - cy) * 0.05, ci, (patch - 0.5) * 0.5, dotS, k.opacity);
  }
  return p;
}

export function paintPineForest(name, coin, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { cx, cy, rx, ry } = coin;
  const { count = 27, riverXAtY = null, seed = 620 } = opts;
  const pal = opts.palette || knobs.palette || ['#12100e', '#30241a', '#051716', '#0e362b', '#22603e', '#629044', '#e8cc54'];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);

  let built = 0, guard = 0;
  while (built < count && guard < 450) {
    guard++;
    const a = rand() * TAU;
    const r = Math.sqrt(rand()) * 0.86;
    const tx = cx + Math.cos(a) * rx * r;
    const ty = cy + Math.sin(a) * ry * r - 6;
    if (riverXAtY && Math.abs(tx - riverXAtY(ty)) < 72) continue;
    built++;

    const depthScale = lerp(0.70, 1.22, (ty - (cy - ry)) / (2 * ry));
    const h = lerp(70, 134, rand()) * depthScale;
    const baseW = h * lerp(0.32, 0.42, rand());

    for (let kIdx = 0; kIdx < 34; kIdx++) {
      const f = kIdx / 33;
      addDot(p, tx + (rand() - 0.5) * 5 * depthScale, ty - f * h * 0.72, -24 - (ty - cy) * 0.1, rand() < 0.6 ? 0 : 1, -Math.PI * 0.5, lerp(0.50, 0.30, f) * depthScale * k.dabScale, k.opacity);
    }
    const tiers = 6;
    for (let ti = 0; ti < tiers; ti++) {
      const tf = ti / tiers;
      const tierY = ty - h * (0.18 + tf * 0.78);
      const tierW = baseW * (1.0 - tf * 0.78);
      const dotsInTier = Math.round(lerp(56, 24, tf));
      for (let d = 0; d < dotsInTier; d++) {
        const lx = rand() * 2 - 1;
        const ly = rand();
        const px = tx + lx * tierW * (0.25 + 0.75 * ly);
        const py = tierY + ly * (h * 0.21);
        const lit = clamp(0.35 + lx * 0.42 + tf * 0.28 + (rand() - 0.5) * 0.22, 0, 0.999);
        const ci = 2 + Math.min(4, Math.floor(lit * 5));
        const dotS = lerp(0.56, 0.28, tf * 0.6 + Math.abs(lx) * 0.4) * depthScale * k.dabScale;
        addDot(p, px, py, -28 - (ty - cy) * 0.1, ci, -0.3 + lx * 0.45, dotS, k.opacity);
      }
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// PAINT 9: Golden Tree of Light — Tapered Klimt-style golden boughs & spiral tendrils
// ----------------------------------------------------------------------------
export function paintGoldenTree(name, branches, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { seed = 911, dots = 11500 } = opts;
  const pal = opts.palette || knobs.palette || [
    '#8c4b06', '#c97e10', '#ebb222', '#ffd84d', '#fff0a6', '#ffffff'
  ];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);

  // Compute arc-length tables so every branch gets smooth uniform dot density weighted by width
  const built = branches.map(b => {
    const cum = [0];
    for (let i = 1; i < b.pts.length; i++) {
      cum.push(cum[i - 1] + Math.hypot(b.pts[i][0] - b.pts[i - 1][0], b.pts[i][1] - b.pts[i - 1][1]));
    }
    const total = cum[cum.length - 1] || 1;
    const avgW = (b.w0 + b.w1) * 0.5;
    return { ...b, cum, total, weight: total * Math.pow(avgW, 0.42) };
  });
  const totalWeight = built.reduce((s, b) => s + b.weight, 0) || 1;

  for (const b of built) {
    const count = Math.max(24, Math.round((b.weight / totalWeight) * dots));
    const { pts, cum, total, w0, w1, z = 0 } = b;
    for (let i = 0; i < count; i++) {
      const u = (i + rand()) / count;
      const target = u * total;
      let lo = 0, hi = cum.length - 1;
      while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (cum[mid] <= target) lo = mid; else hi = mid;
      }
      const span = (cum[lo + 1] - cum[lo]) || 1;
      const f = (target - cum[lo]) / span;
      const aPt = pts[lo], bPt = pts[lo + 1];
      const dx = bPt[0] - aPt[0], dy = bPt[1] - aPt[1];
      const len = Math.hypot(dx, dy) || 1;
      const ang = Math.atan2(dy, dx);
      const nx = -dy / len, ny = dx / len;

      const halfW = lerp(w0, w1, Math.pow(u, 0.85)) * 0.5;
      // Concentrate gold warmly toward the core with soft glowing golden edge filaments
      const lat = (rand() + rand() - 1) * halfW;
      const px = aPt[0] + dx * f + nx * lat;
      const py = aPt[1] + dy * f + ny * lat;
      const coreFrac = 1 - Math.min(1, Math.abs(lat) / (halfW + 0.5));
      const tipGlow = smoothstep(0.68, 1.0, u) * 0.22;
      const isGlint = rand() < 0.14;
      const ci = isGlint
        ? pal.length - 1
        : clamp(Math.floor((0.18 + coreFrac * 0.56 + tipGlow + rand() * 0.26) * (pal.length - 1)), 0, pal.length - 2);
      const dotS = lerp(0.32, 0.68, clamp(halfW / 7, 0, 1)) * lerp(0.75, 1.25, rand()) * k.dabScale;
      const dotO = (isGlint ? 1.0 : lerp(0.55, 0.98, coreFrac)) * k.opacity;
      addDot(p, px, py, z + (rand() - 0.5) * 6, ci, ang + (rand() - 0.5) * 0.16, dotS, dotO);
    }
  }
  return p;
}

// Soft warm-peach and cool silver-pearl backlit halos nestled behind each Tree of Light orb
export function paintTreeOrbHalos(name, orbs, opts = {}, knobs = {}) {
  const k = mergeKnobs(knobs);
  const { seed = 919, dotsPerOrb = 128 } = opts;
  // 0..2: warm apricot-peach glow; 3..5: cool silver-pearl mist glow
  const pal = opts.palette || knobs.palette || [
    '#e48448', '#ffba84', '#ffe8cc',
    '#889ab6', '#c2d0e4', '#ecf3fc'
  ];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);

  for (const orb of orbs) {
    const baseCi = orb.haloKind === 'peach' ? 0 : 3;
    const rHalo = orb.r * 1.68;
    for (let d = 0; d < dotsPerOrb; d++) {
      const rf = Math.pow(rand(), 0.72);
      const ang = rand() * TAU;
      const px = orb.x + Math.cos(ang) * rHalo * rf;
      const py = orb.y + Math.sin(ang) * rHalo * rf;
      const ci = baseCi + (rf < 0.45 ? 2 : rf < 0.78 ? 1 : 0);
      const dotS = lerp(0.88, 0.42, rf) * k.dabScale * lerp(0.85, 1.15, rand());
      const dotO = lerp(0.82, 0.24, rf) * k.opacity;
      addDot(p, px, py, (orb.depthPx || 0) + 14, ci, ang + Math.PI * 0.5, dotS, dotO);
    }
  }
  return p;
}
