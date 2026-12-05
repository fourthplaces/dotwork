/* ============================================================
   FINDING LIGHT — 4 GALLERY-GRADE LIVING ART PIECES
   Built on the unified 3-layer stack (entities.js -> paint-layer.js -> particle-shapes):
     1. phasing orb      — true rotating 3D golden solar sphere + 3D phasing halo + cosmic prism aurora
     2. overlap & thread — two counter-rotating 3D celestial spheres + volumetric core + calligraphic golden thread
     3. rippling mandala — 3D luminous mandala spheres that ripple outward + ONE single loopy golden thread
     4. water coin       — floating forested island coin + braided weaving river/waterfall fading off cliff (no splash)
   ============================================================ */
import {
  W, H, TAU, makeRng, clamp, lerp, smoothstep,
  makePainting, addDot,
  paintSky, paintSphere, paintSphereHalo3D,
  paintOverlapGlows, paintRipples, paintThread, paintTravelerDots,
  paintWorldCoin, paintPineForest, paintGoldenTree, paintTreeOrbHalos
} from './paint-layer.js';
import {
  toArrow, toSceneAt, splineToPoly, catmullToPoly
} from './entities.js';

const BASE_SIZE = 1.08;

// ----------------------------------------------------------------------------
// SCENE 1 ARTWORK: COSMIC PRISM AURORA VEIL BELOW THE 3D PHASING SPHERE
// ----------------------------------------------------------------------------
const AURORA_CURVES = [
  splineToPoly([
    [[0.08, 0.83], [0.26, 0.75], [0.44, 0.86], [0.64, 0.78]],
    [[0.64, 0.78], [0.76, 0.73], [0.85, 0.80], [0.94, 0.74]]
  ]),
  splineToPoly([
    [[0.12, 0.87], [0.30, 0.81], [0.50, 0.90], [0.70, 0.82]],
    [[0.70, 0.82], [0.80, 0.78], [0.88, 0.83], [0.95, 0.79]]
  ])
];

function paintPrismAurora() {
  const pal = ['#c84248', '#b462b8', '#4aa86c', '#4cc4da', '#f6d872'];
  const p = makePainting('ref.prism_aurora', pal, 0.10);
  const rand = makeRng(151);

  for (let c = 0; c < AURORA_CURVES.length; c++) {
    const curve = AURORA_CURVES[c];
    for (let s = 0; s < 8; s++) {
      const sFrac = (s / 7) * 2 - 1;
      for (let i = 0; i < 230; i++) {
        const u = rand();
        const pt = curve.evalAt(u);
        const len = Math.hypot(pt.dx, pt.dy) || 1;
        const nx = -pt.dy / len, ny = pt.dx / len;
        const env = 0.35 + 0.75 * Math.sin(u * Math.PI);
        const lat = sFrac * 30 * env + (rand() - 0.5) * 7;
        const fade = smoothstep(0.0, 0.16, u) * smoothstep(1.0, 0.84, u);
        const ci = Math.min(3, Math.floor(clamp(u * 3.95 + (rand() - 0.5) * 0.45, 0, 3.99)));
        addDot(
          p,
          pt.x + nx * lat,
          pt.y + ny * lat,
          12 + c * 4,
          ci,
          pt.ang,
          lerp(0.11, 0.22, fade * (1 - 0.4 * Math.abs(sFrac))),
          lerp(0.14, 0.36, fade * (1 - 0.35 * Math.abs(sFrac)))
        );
      }
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// SCENE 2: OVERLAP & THREAD — live 3D golden calligraphic infinity (∞) Thread flowing
// smoothly through the glowing shared heart (`overlap_core`) and sweeping in zero-hairpin
// 3D arcs & airy loops around both counter-rotating 3D spheres!
// ----------------------------------------------------------------------------
const OVERLAP_GUIDES = [
  {
    id: 'ov_guide_bl', at: [-0.20, 0.16], depth: -0.09,
    effects: [
      { move: [0.024, -0.018, 0.06], duration: 6.4, returns: true },
      { move: [0.014, 0.022, -0.05], duration: 8.8, returns: true }
    ]
  },
  {
    id: 'ov_guide_l', at: [-0.36, -0.05], depth: 0.02,
    effects: [
      { move: [-0.022, 0.024, -0.07], duration: 7.0, returns: true },
      { move: [0.018, 0.016, 0.06], duration: 9.4, returns: true }
    ]
  },
  {
    id: 'ov_guide_tl', at: [-0.20, -0.25], depth: 0.10,
    effects: [
      { move: [-0.022, 0.020, -0.06], duration: 7.4, returns: true },
      { move: [0.020, 0.014, 0.05], duration: 9.8, returns: true }
    ]
  },
  {
    id: 'ov_guide_br', at: [0.20, 0.16], depth: -0.09,
    effects: [
      { move: [-0.024, -0.018, 0.06], duration: 6.8, returns: true },
      { move: [0.016, -0.020, -0.05], duration: 9.2, returns: true }
    ]
  },
  {
    id: 'ov_guide_r', at: [0.36, -0.05], depth: 0.02,
    effects: [
      { move: [0.022, -0.024, 0.07], duration: 7.2, returns: true },
      { move: [-0.016, 0.018, -0.06], duration: 9.6, returns: true }
    ]
  },
  {
    id: 'ov_guide_tr', at: [0.20, -0.25], depth: 0.10,
    effects: [
      { move: [0.022, 0.020, -0.06], duration: 7.6, returns: true },
      { move: [-0.018, 0.016, 0.05], duration: 10.0, returns: true }
    ]
  }
];
// Zero-hairpin flowing infinity (∞): glides straight through the shared heart twice!
const OVERLAP_THREAD_ORDER = [
  'overlap_core', 'ov_guide_bl', 'ov_guide_l', 'ov_guide_tl',
  'overlap_core', 'ov_guide_br', 'ov_guide_r', 'ov_guide_tr'
];

// ----------------------------------------------------------------------------
// SCENE 3 ARTWORK: RIPPLING MANDALA (faithful artistic rendition of Craig's sketch!)
//   - Lush 360° circular mandala of ~74 pastel single circles with crisp center dots (☉):
//       Ring 0: 4-orb heart cluster at center
//       Ring 1: 5 organic inner sanctuary clusters (r ~ 86..108)
//       Ring 2: 7 organic mid-ring clusters (r ~ 162..192) inside the aqua pond band
//       Pond Band: clear glowing band of 6 concentric expanding aqua ripples (r ~ 222..276)
//       Ring 3: 11 blooming scalloped outer crown clusters wrapping ALL 360° (r ~ 314..364)
//   - ONE SINGLE-STRAND, shimmering, 100% fluid scalloped & loopy golden thread that
//     arches over clusters, dips to the pond ring with dainty curlicues, and weaves
//     continuously through ALL rings & clusters (ZERO straight lines, ZERO giant ovals!)
// ----------------------------------------------------------------------------
function buildRipplingMandala() {
  const cx = W * 0.50, cy = H * 0.48;
  const aspectY = 0.90;
  const rand = makeRng(613);

  const orbs = [];
  const clusters = [];

  const fitsOrb = (x, y, r) => {
    if (x < 68 || x > W - 68 || y < 62 || y > H - 76) return false;
    for (const o of orbs) {
      if (Math.hypot(x - o.x, y - o.y) < (r + o.r) * 0.94) return false;
    }
    return true;
  };
  const pushOrb = (x, y, r, ci, ring) => {
    const idx = orbs.length + 1;
    // Distributed across true 3D Z depth (foreground to deep starry background)
    const baseDepth =
      ring === 'center' ? lerp(-0.14, 0.10, rand()) :
      ring === 'inner1' ? lerp(-0.20, 0.24, rand()) :
      ring === 'inner2' ? lerp(-0.22, 0.34, rand()) :
                          lerp(-0.24, 0.42, rand());

    // Free, independent 3D XYZ floating motion per orb (two orthogonal incommensurate Lissajous
    // drifts in X, Y, and Z — zero rigid wheel, zero waving; every sphere wanders freely in 3D!)
    const a1 = rand() * TAU;
    const amp1 = lerp(0.030, 0.062, rand());
    const dz1 = lerp(-0.34, 0.34, rand());
    const d1 = +(lerp(4.6, 8.8, rand())).toFixed(2);
    const a2 = a1 + Math.PI * 0.5 + (rand() - 0.5) * 0.65;
    const amp2 = lerp(0.022, 0.048, rand());
    const dz2 = lerp(-0.26, 0.26, rand());
    const d2 = +(lerp(6.4, 12.2, rand())).toFixed(2);

    const orb = {
      id: `orb_rip_${idx}`,
      sphereId: `orb_sph_${idx}`,
      x, y, r, ci: ci % 6,
      depth: +baseDepth.toFixed(4),
      effects: [
        { move: [+(Math.cos(a1) * amp1).toFixed(4), +(Math.sin(a1) * amp1).toFixed(4), +dz1.toFixed(4)], duration: d1, returns: true },
        { move: [+(Math.cos(a2) * amp2).toFixed(4), +(Math.sin(a2) * amp2).toFixed(4), +dz2.toFixed(4)], duration: d2, returns: true }
      ],
      rippleEffects: [
        { move: [+(Math.cos(a1) * amp1).toFixed(4), +(Math.sin(a1) * amp1).toFixed(4)], duration: d1, returns: true },
        { move: [+(Math.cos(a2) * amp2).toFixed(4), +(Math.sin(a2) * amp2).toFixed(4)], duration: d2, returns: true }
      ],
      phase: +((orbs.length * 0.381966) % 1).toFixed(4),
      speed: +(lerp(0.030, 0.044, rand())).toFixed(4)
    };
    orbs.push(orb);
    return orb;
  };

  const growCluster = (ax, ay, targetCount, ring, angHint, baseCi) => {
    const members = [];
    const r0 = lerp(16.0, 19.6, rand());
    if (!fitsOrb(ax, ay, r0)) return null;
    members.push(pushOrb(ax, ay, r0, baseCi, ring));

    let guard = 0;
    while (members.length < targetCount && guard < 55) {
      guard++;
      const parent = members[Math.floor(rand() * members.length)];
      const ang = rand() * TAU;
      const rNew = lerp(15.0, 18.8, rand());
      const dist = (parent.r + rNew) * lerp(1.04, 1.16, rand());
      const nx = parent.x + Math.cos(ang) * dist;
      const ny = parent.y + Math.sin(ang) * dist;
      const rr = Math.hypot(nx - cx, (ny - cy) / aspectY);
      if (ring === 'inner1' && (rr < 56 || rr > 138)) continue;
      if (ring === 'inner2' && (rr < 142 || rr > 218)) continue;
      if (ring === 'outer' && (rr < 284 || rr > 398)) continue;
      if (!fitsOrb(nx, ny, rNew)) continue;
      members.push(pushOrb(nx, ny, rNew, baseCi + members.length + Math.floor(rand() * 2), ring));
    }

    let sumX = 0, sumY = 0, maxD = 0;
    for (const m of members) { sumX += m.x; sumY += m.y; }
    const mcx = sumX / members.length, mcy = sumY / members.length;
    for (const m of members) maxD = Math.max(maxD, Math.hypot(m.x - mcx, m.y - mcy) + m.r);

    const cl = {
      id: `clus_rip_${clusters.length + 1}`,
      cx: mcx, cy: mcy,
      radius: maxD + 4,
      ring,
      angle: angHint,
      members,
      phase: +((clusters.length * 0.618034) % 1).toFixed(4),
      speed: +(lerp(0.022, 0.032, rand())).toFixed(4)
    };
    clusters.push(cl);
    return cl;
  };

  // Ring 0: Cozy 3-orb heart cluster right at the center
  const ring0 = [growCluster(cx, cy, 3, 'center', 0, 0)].filter(Boolean);

  // Ring 1: 5 organic clusters circling the heart (r ~ 86..108)
  const ring1 = [];
  const r1Counts = [2, 2, 2, 2, 2];
  for (let i = 0; i < r1Counts.length; i++) {
    const a = (i / r1Counts.length) * TAU + 0.35 + (rand() - 0.5) * 0.24;
    const rr = lerp(86, 108, rand());
    const cl = growCluster(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr * aspectY, r1Counts[i], 'inner1', a, i + 1);
    if (cl) ring1.push(cl);
  }

  // Ring 2: 6 organic clusters forming the lush middle sanctuary INSIDE the glowing aqua pond ring (r ~ 166..194)
  const ring2 = [];
  const r2Counts = [2, 3, 2, 2, 3, 2];
  for (let i = 0; i < r2Counts.length; i++) {
    const a = (i / r2Counts.length) * TAU - 0.20 + (rand() - 0.5) * 0.18;
    const rr = lerp(166, 194, rand());
    const cl = growCluster(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr * aspectY, r2Counts[i], 'inner2', a, i + 2);
    if (cl) ring2.push(cl);
  }

  // Ring 3: 8 blooming outer crown clusters wrapping ALL 360° OUTSIDE the glowing aqua pond band (r ~ 314..352)
  const ring3 = [];
  const r3Counts = [2, 2, 2, 2, 2, 2, 2, 2];
  for (let i = 0; i < r3Counts.length; i++) {
    const a = (i / r3Counts.length) * TAU - Math.PI * 0.5 + (rand() - 0.5) * 0.15;
    const rr = lerp(314, 352, rand());
    const cl = growCluster(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr * aspectY, r3Counts[i], 'outer', a, i + 3);
    if (cl) ring3.push(cl);
  }

  // Order ALL ~74 floating orbs into ONE continuous flowing spiral-bouquet tour:
  // Heart -> Ring 1 -> Ring 2 -> Ring 3 (outer blooming crown) -> smooth return to Heart.
  // Inside each cluster, orbs are ordered circularly around the cluster centre starting from the
  // orb nearest the previous stop, so the live Thread glides gracefully through EVERY orb without
  // jagged reversals, and blooms into airy chord-relative golden loops across cluster bridges!
  const allClusters = [...ring0, ...ring1, ...ring2, ...ring3];
  const threadOrder = [];
  let prevPt = [cx, cy];
  for (const cl of allClusters) {
    const members = [...cl.members];
    if (!members.length) continue;
    // Sort members circularly around the cluster centre
    members.sort((a, b) => Math.atan2(a.y - cl.cy, a.x - cl.cx) - Math.atan2(b.y - cl.cy, b.x - cl.cx));
    // Rotate starting orb to whichever member enters most smoothly from prevPt
    let bestIdx = 0, bestD = Infinity;
    for (let i = 0; i < members.length; i++) {
      const d = Math.hypot(members[i].x - prevPt[0], members[i].y - prevPt[1]);
      if (d < bestD) { bestD = d; bestIdx = i; }
    }
    const ordered = [...members.slice(bestIdx), ...members.slice(0, bestIdx)];
    for (const m of ordered) threadOrder.push(m.sphereId);
    const last = ordered[ordered.length - 1];
    prevPt = [last.x, last.y];
  }

  // Pick 12 evenly distributed orb ripple sources + 12 cluster ripple sources (clean & fast!)
  const rippleOrbs = [];
  const rippleClusters = [];
  for (let i = 0; i < clusters.length; i++) {
    const cl = clusters[i];
    if (rippleOrbs.length < 12 && cl.members.length > 0 && (i % 2 === 0 || i < 4)) {
      rippleOrbs.push(cl.members[0]);
    }
    if (rippleClusters.length < 12 && (i % 2 === 1 || i < 3)) {
      rippleClusters.push(cl);
    }
  }

  return { cx, cy, orbs, clusters: rippleClusters, rippleOrbs, threadOrder };
}

const MANDALA = buildRipplingMandala();

// ----------------------------------------------------------------------------
// SCENE 4 ARTWORK: WATER COIN + RANDOMLY WEAVING BRAIDED WATERFALL (NO SPLASH!)
// ----------------------------------------------------------------------------
const WATER_COIN = { cx: W * 0.49, cy: H * 0.38, rx: 430, ry: 122, thick: 76 };

function buildBraidedWaterfallCurves() {
  const rand = makeRng(777);
  const curves = [];
  for (let k = 0; k < 9; k++) {
    const f0 = (k / 8) * 2 - 1;
    const f1 = Math.sin(k * 2.1 + 0.4) * 0.85;
    const f2 = Math.cos(k * 1.7 - 0.5) * 0.90;
    const f3 = Math.sin(k * 2.5 + 1.1) * 0.95;
    const f4 = Math.cos(k * 2.3 + 0.2) * 1.15;

    const pts = [
      [W * (0.505 + f0 * 0.030), H * lerp(0.255, 0.275, rand())],
      [W * (0.545 + f1 * 0.036), H * lerp(0.325, 0.345, rand())],
      [W * (0.605 + f2 * 0.044), H * lerp(0.405, 0.435, rand())],
      [W * (0.645 + f3 * 0.048), H * lerp(0.505, 0.545, rand())],
      [W * (0.648 + f1 * 0.052), H * lerp(0.640, 0.680, rand())],
      [W * (0.642 + f4 * 0.056), H * lerp(0.790, 0.830, rand())],
      [W * (0.640 + f2 * 0.068), H * lerp(0.930, 0.985, rand())]
    ];
    curves.push(catmullToPoly(pts, false, 16));
  }
  return curves;
}

const BRAIDED_WATERFALL_CURVES = buildBraidedWaterfallCurves();

function riverXAtY(y) {
  const f = clamp((y - H * 0.25) / (H * 0.22), 0, 1);
  return lerp(W * 0.51, W * 0.63, f);
}

// ----------------------------------------------------------------------------
// BUILD THE COMPLETE 4-SCENE LIVING GALLERY BOOK ({ book, captions, paintingNamed })
// ----------------------------------------------------------------------------
export function createReflectionsBook() {
  const paintings = {
    'ref.sky': paintSky('ref.sky', {
      seed: 101, count: 11500,
      swirlCenters: [[W * 0.22, H * 0.24], [W * 0.80, H * 0.22]]
    }),

    // Scene 1: True Rotating 3D Golden Solar Sphere + Translucent 3D Phasing Halo + Prism Aurora
    'ref.phasing_sphere': paintSphere('ref.phasing_sphere', {
      palette: ['#38160c', '#823414', '#c6641c', '#ea9c2c', '#f8ce54', '#fce89c', '#fff9de'],
      dots: 11500, seed: 201, swirlBands: 5.5, vortexCount: 4,
      opacity: 1.0, dabMin: 0.46, dabMax: 0.90
    }),
    'ref.phasing_halo': paintSphereHalo3D('ref.phasing_halo', {
      palette: ['#d49222', '#f4c642', '#fce88c', '#fff8dc', '#94e6ee'],
      dots: 5200, seed: 211, ribbonCount: 9,
      dotScaleMin: 0.12, dotScaleMax: 0.24, alphaMin: 0.14, alphaMax: 0.36
    }),
    'ref.prism_aurora': paintPrismAurora(),

    // Scene 2: Two Counter-Rotating 3D Celestial Spheres + Volumetric Overlap Core + Calligraphic Golden Thread
    'ref.sphere_left': paintSphere('ref.sphere_left', {
      palette: ['#3a160e', '#863616', '#ca6822', '#ec9a34', '#f8ca62', '#fde69a'],
      dots: 9000, seed: 301, swirlBands: 4.8, vortexCount: 3,
      opacity: 1.0, dabMin: 0.44, dabMax: 0.86
    }),
    'ref.sphere_right': paintSphere('ref.sphere_right', {
      palette: ['#081f22', '#10443c', '#1e725c', '#3ea674', '#7ed484', '#c6f0a2'],
      dots: 9000, seed: 302, swirlBands: 5.2, vortexCount: 3,
      opacity: 1.0, dabMin: 0.44, dabMax: 0.86
    }),
    'ref.overlap_core': paintOverlapGlows('ref.overlap_core', [{ x: W * 0.50, y: H * 0.50, rx: 92, ry: 158 }], {
      palette: ['#9e346a', '#dc6494', '#f6a2b8', '#fde0c4', '#fff9ec'],
      dotsPerOverlap: 4800, seed: 311, z: -20, swell: true, dabMax: 0.62, dabMin: 0.18
    }),

    // Scene 3: Rippling Mandala (clusters of 3D luminous spheres + orb & cluster ripples + ONE all-visiting thread!)
    'ref.orb_ripple': paintRipples('ref.orb_ripple', {
      palette: ['#1e7a9a', '#44bedc', '#82eaf6', '#e2fcfb'],
      rings: 3, innerFrac: 0.16, travelFrac: 0.30, dotsPerRing: 72,
      seed: 405, sizePx: 512, dotScaleMin: 0.11, dotScaleMax: 0.20, alphaMin: 0.28, alphaMax: 0.62, wobblePx: 2.0
    }),
    'ref.cluster_ripple': paintRipples('ref.cluster_ripple', {
      palette: ['#1a6c8c', '#38acc8', '#74e0ee', '#d6f8fa'],
      rings: 4, innerFrac: 0.19, travelFrac: 0.29, dotsPerRing: 120,
      seed: 408, sizePx: 512, dotScaleMin: 0.11, dotScaleMax: 0.21, alphaMin: 0.24, alphaMax: 0.54, wobblePx: 3.2
    }),
    'ref.mandala_pond_ripples': paintRipples('ref.mandala_pond_ripples', {
      palette: ['#186484', '#38b0ce', '#7ce6f4', '#dcfbfa'],
      rings: 6, innerFrac: 0.29, travelFrac: 0.17, dotsPerRing: 780,
      seed: 411, sizePx: 1024, dotScaleMin: 0.10, dotScaleMax: 0.19, alphaMin: 0.24, alphaMax: 0.56, wobblePx: 3.5
    }),
    // 6 reusable sculpted 3D jewel sphere prototypes (rose, amber, gold, emerald, sapphire, violet)
    // Tight cohesive spherical shells (`body: 'ball'`, `solid: true`) with ZERO center glow blob and
    // ZERO loose outer scatter — particles flow smoothly around every sphere's surface via `orbit` + `twist`!
    ...[
      ['#4a1424', '#9a2a48', '#d64c6c', '#f27c92', '#ffb4be', '#fff0e6'], // 0: rose ruby
      ['#481c0c', '#984014', '#da7222', '#f6a43c', '#fdd47a', '#fff6d4'], // 1: solar amber
      ['#4a3008', '#986610', '#d89c1e', '#f6cc44', '#fce688', '#fffbe0'], // 2: sunlit gold
      ['#0a2c24', '#16604c', '#2c9a72', '#52cc92', '#94ecb8', '#e2fff0'], // 3: lush emerald
      ['#0c2246', '#1a4c8a', '#3282cc', '#5cb4f2', '#a4dcff', '#ebf8ff'], // 4: sapphire sky
      ['#26144a', '#542c96', '#8652d4', '#b084f4', '#d6baff', '#f6ecff']  // 5: royal violet
    ].reduce((acc, palette, ci) => {
      acc[`ref.mandala_sphere_${ci}`] = paintSphere(`ref.mandala_sphere_${ci}`, {
        palette,
        dots: 640,
        seed: 353 + ci * 17,
        swirlBands: 4.6,
        vortexCount: 2,
        opacity: 1.0,
        dabMin: 0.56,
        dabMax: 1.04,
        zJitter: 0
      });
      return acc;
    }, {}),

    // Scene 4: Floating Water Coin + Braided Weaving Waterfall Fading Off Cliff (ZERO splash!)
    'ref.world_coin': paintWorldCoin('ref.world_coin', WATER_COIN, { seed: 601 }),
    'ref.coin_forest': paintPineForest('ref.coin_forest', WATER_COIN, { count: 27, riverXAtY, seed: 620 }),
    'ref.coin_river_body': paintThread('ref.coin_river_body', BRAIDED_WATERFALL_CURVES, {
      palette: ['#0c3a54', '#18627e', '#2c8ea8', '#56bcd2'],
      seed: 641, z: -22, subStrands: 4, strandSpread: 18, dotsPerStrand: 125,
      dotScaleMin: 0.22, dotScaleMax: 0.44, alphaMin: 0.34, alphaMax: 0.68, jitter: 3.0, endTaper: false
    }),
    'ref.coin_river_silk': paintThread('ref.coin_river_silk', BRAIDED_WATERFALL_CURVES, {
      palette: ['#4cbcd8', '#98e8f0', '#dffaf8', '#ffffff'],
      seed: 651, z: -28, subStrands: 5, strandSpread: 15, dotsPerStrand: 115,
      dotScaleMin: 0.09, dotScaleMax: 0.18, alphaMin: 0.22, alphaMax: 0.52, jitter: 2.0, endTaper: false
    })
  };

  // --------------------------------------------------------------------------
  // SCENE 5: TREE OF LIGHT (Craig's golden curling Klimt-style tree of glowing worlds)
  //   Single golden stem -> sweeping boughs -> spiral curls cradling sculpted 3D jewel orbs
  //   (ONE shared orb painting + declarative palette overrides!) backed by soft peach & pearl halos.
  // --------------------------------------------------------------------------
  const TREE_JEWEL_PALETTES = [
    ['#420810', '#8c1424', '#cc263a', '#f25466', '#ff98a4', '#ffe0e4'], // crimson ruby
    ['#081438', '#122c72', '#1e54b8', '#3e84e6', '#7cb8ff', '#d4ecff'], // cobalt sapphire
    ['#062c1c', '#0e5c3a', '#1c965c', '#3ec880', '#86ecae', '#dcffe8'], // emerald jade
    ['#220a3c', '#4a187a', '#7c32b8', '#ad62e4', '#d4a0ff', '#f2e0ff'], // amethyst violet
    ['#062a34', '#0e5c70', '#1896b0', '#44cce0', '#96eef8', '#e2fcff'], // turquoise aqua
    ['#461e04', '#8e440c', '#cf7816', '#f2ad2e', '#ffd86c', '#fff4c8']  // sunlit amber
  ];

  function buildTreeOfLight() {
    const rand = makeRng(7177);
    const branches = [];
    const orbs = [];
    const mainPaths = [];

    const toPx = ([nx, ny]) => [nx * W, (0.08 + ny * 0.80) * H];
    const sampleCatmull = (ctrl, perSeg = 14) => catmullToPoly(ctrl.map(toPx), false, perSeg).pts;
    const appendSpiralCurl = (pts, curlR, dir = 1, turns = 0.78, steps = 22) => {
      const n = pts.length;
      const tip = pts[n - 1], prev = pts[n - 2];
      const baseAng = Math.atan2(tip[1] - prev[1], tip[0] - prev[0]);
      const normAng = baseAng + dir * Math.PI * 0.5;
      const cx = tip[0] + Math.cos(normAng) * curlR;
      const cy = tip[1] + Math.sin(normAng) * curlR;
      const startAng = Math.atan2(tip[1] - cy, tip[0] - cx);
      const out = [...pts];
      for (let i = 1; i <= steps; i++) {
        const f = i / steps;
        const r = lerp(curlR, curlR * 0.44, f);
        const a = startAng + dir * f * TAU * turns;
        out.push([cx + Math.cos(a) * r, cy + Math.sin(a) * r]);
      }
      return { pts: out, eye: [cx, cy] };
    };
    const tryAddOrb = (x, y, r, z) => {
      if (x < 92 || x > W - 92 || y < 62 || y > H - 140) return false;
      for (const o of orbs) {
        if (Math.hypot(o.x - x, o.y - y) < (o.r + r) * 2.1) return false;
      }
      const idx = orbs.length;
      const a1 = rand() * TAU;
      const amp = lerp(0.004, 0.009, rand());
      orbs.push({
        id: `t_orb_${idx + 1}`,
        x, y, r,
        depth: +((z / 120)).toFixed(4),
        depthPx: z,
        haloKind: idx % 2 === 0 ? 'peach' : 'pearl',
        jewelIdx: idx % TREE_JEWEL_PALETTES.length,
        effects: [
          {
            move: [+(Math.cos(a1) * amp).toFixed(4), +(Math.sin(a1) * amp * 0.8).toFixed(4), +((rand() - 0.5) * 0.014).toFixed(4)],
            duration: +(lerp(5.2, 8.8, rand())).toFixed(2),
            returns: true
          }
        ]
      });
      return true;
    };

    const rootStem = sampleCatmull([[0.50, 0.90], [0.502, 0.83], [0.50, 0.74]], 12);
    branches.push({ pts: rootStem, w0: 12.0, w1: 9.8, z: -2 });

    const boughSpecs = [
      // Low-left curling root bud
      { ctrl: [[0.50, 0.79], [0.45, 0.72], [0.40, 0.73]], w0: 6.4, w1: 3.4, curlR: 16, dir: -1, z: -6, twigs: [] },
      // Far-left wide sweeping bough rising along the left crown
      {
        ctrl: [[0.50, 0.79], [0.44, 0.70], [0.24, 0.65], [0.16, 0.48], [0.18, 0.30], [0.16, 0.15]],
        w0: 9.5, w1: 3.4, curlR: 18, dir: 1, z: -4,
        twigs: [
          { u: 0.32, ang: 2.55, len: 74, curve: -0.55, curlR: 16, dir: -1 },
          { u: 0.45, ang: -2.05, len: 98, curve: 0.48, curlR: 17, dir: 1 },
          { u: 0.55, ang: 2.75, len: 86, curve: -0.62, curlR: 16, dir: -1 },
          { u: 0.68, ang: -2.65, len: 84, curve: 0.55, curlR: 16, dir: 1 },
          { u: 0.77, ang: -1.10, len: 102, curve: 0.50, curlR: 17, dir: -1 },
          { u: 0.88, ang: -2.55, len: 66, curve: -0.45, curlR: 15, dir: -1 }
        ]
      },
      // Upper-left-center sweeping Klimt curl bough
      {
        ctrl: [[0.50, 0.77], [0.44, 0.68], [0.36, 0.52], [0.31, 0.36], [0.33, 0.21], [0.27, 0.15]],
        w0: 8.2, w1: 3.4, curlR: 22, dir: -1, z: 4,
        twigs: [
          { u: 0.32, ang: -2.45, len: 84, curve: -0.50, curlR: 16, dir: 1 },
          { u: 0.48, ang: -0.85, len: 84, curve: 0.55, curlR: 16, dir: -1 },
          { u: 0.60, ang: -2.30, len: 78, curve: 0.52, curlR: 16, dir: 1 },
          { u: 0.74, ang: -0.65, len: 82, curve: -0.50, curlR: 16, dir: 1 },
          { u: 0.86, ang: -1.55, len: 72, curve: 0.45, curlR: 15, dir: -1 }
        ]
      },
      // Tall central crown arch soaring highest at top-center
      {
        ctrl: [[0.50, 0.78], [0.47, 0.60], [0.50, 0.38], [0.42, 0.21], [0.40, 0.11], [0.44, 0.08]],
        w0: 9.0, w1: 3.4, curlR: 19, dir: 1, z: -8,
        twigs: [
          { u: 0.26, ang: -2.20, len: 82, curve: -0.45, curlR: 16, dir: -1 },
          { u: 0.40, ang: -0.65, len: 88, curve: 0.55, curlR: 16, dir: 1 },
          { u: 0.54, ang: -2.35, len: 92, curve: 0.60, curlR: 17, dir: -1 },
          { u: 0.66, ang: -0.80, len: 96, curve: -0.55, curlR: 17, dir: 1 },
          { u: 0.80, ang: -1.15, len: 78, curve: 0.52, curlR: 16, dir: 1 }
        ]
      },
      // Center-right graceful S-bough
      {
        ctrl: [[0.50, 0.78], [0.57, 0.60], [0.59, 0.40], [0.54, 0.24], [0.58, 0.18]],
        w0: 8.2, w1: 3.4, curlR: 20, dir: 1, z: 6,
        twigs: [
          { u: 0.28, ang: -0.65, len: 84, curve: 0.50, curlR: 16, dir: -1 },
          { u: 0.42, ang: -2.25, len: 80, curve: -0.48, curlR: 16, dir: 1 },
          { u: 0.56, ang: -0.45, len: 90, curve: -0.55, curlR: 17, dir: 1 },
          { u: 0.70, ang: -2.15, len: 76, curve: 0.52, curlR: 16, dir: -1 },
          { u: 0.84, ang: -0.75, len: 78, curve: 0.48, curlR: 16, dir: -1 }
        ]
      },
      // Far-right wide sweeping bough arching low then soaring up-right
      {
        ctrl: [[0.50, 0.79], [0.59, 0.70], [0.73, 0.70], [0.78, 0.54], [0.81, 0.34], [0.75, 0.17], [0.71, 0.19]],
        w0: 9.5, w1: 3.4, curlR: 19, dir: -1, z: -2,
        twigs: [
          { u: 0.24, ang: 0.85, len: 74, curve: 0.48, curlR: 15, dir: 1 },
          { u: 0.36, ang: 0.55, len: 86, curve: -0.55, curlR: 16, dir: -1 },
          { u: 0.48, ang: 0.25, len: 98, curve: -0.58, curlR: 17, dir: -1 },
          { u: 0.58, ang: -1.95, len: 90, curve: 0.52, curlR: 17, dir: 1 },
          { u: 0.66, ang: -0.15, len: 92, curve: -0.52, curlR: 16, dir: 1 },
          { u: 0.76, ang: -0.55, len: 86, curve: 0.48, curlR: 16, dir: -1 },
          { u: 0.84, ang: -1.95, len: 78, curve: -0.50, curlR: 16, dir: 1 },
          { u: 0.90, ang: -0.95, len: 70, curve: 0.42, curlR: 15, dir: -1 }
        ]
      },
      // Low right hanging garland loop
      {
        ctrl: [[0.64, 0.70], [0.73, 0.77], [0.80, 0.74], [0.80, 0.67]],
        w0: 5.8, w1: 3.0, curlR: 16, dir: -1, z: 8,
        twigs: [{ u: 0.45, ang: 0.95, len: 62, curve: -0.55, curlR: 15, dir: 1 }]
      }
    ];

    for (const spec of boughSpecs) {
      const basePts = sampleCatmull(spec.ctrl, 14);
      const curled = appendSpiralCurl(basePts, spec.curlR, spec.dir, 0.82);
      branches.push({ pts: curled.pts, w0: spec.w0, w1: spec.w1, z: spec.z });
      tryAddOrb(curled.eye[0], curled.eye[1], lerp(13.5, 16.5, rand()), spec.z);

      if (spec.w0 >= 7.5) {
        const step = Math.max(1, Math.floor(basePts.length / 26));
        const arrowPts = [];
        for (let k = 0; k < basePts.length; k += step) arrowPts.push(toArrow(basePts[k][0], basePts[k][1]));
        mainPaths.push(arrowPts);
      }

      for (const tw of spec.twigs) {
        const idx = clamp(Math.floor(tw.u * (basePts.length - 1)), 1, basePts.length - 2);
        const ox = basePts[idx][0], oy = basePts[idx][1];
        const segs = 12;
        const twPts = [[ox, oy]];
        let px = ox, py = oy, ang = tw.ang;
        const stepLen = tw.len / segs;
        for (let s = 1; s <= segs; s++) {
          ang += tw.curve / segs;
          px += Math.cos(ang) * stepLen;
          py += Math.sin(ang) * stepLen;
          twPts.push([px, py]);
        }
        const twCurled = appendSpiralCurl(twPts, tw.curlR, tw.dir, 0.78);
        const twZ = spec.z + (rand() - 0.5) * 14;
        branches.push({ pts: twCurled.pts, w0: lerp(spec.w0, spec.w1, tw.u) * 0.76, w1: 2.8, z: twZ });
        tryAddOrb(twCurled.eye[0], twCurled.eye[1], lerp(11.5, 14.5, rand()), twZ);

        if (tw.len >= 84) {
          const mid = twPts[Math.floor(twPts.length * 0.52)];
          const bPts = [[mid[0], mid[1]]];
          let bx = mid[0], by = mid[1], bang = tw.ang - tw.dir * 0.95;
          const bLen = tw.len * 0.52;
          for (let s = 1; s <= 8; s++) {
            bang -= tw.dir * 0.08;
            bx += Math.cos(bang) * (bLen / 8);
            by += Math.sin(bang) * (bLen / 8);
            bPts.push([bx, by]);
          }
          const bCurled = appendSpiralCurl(bPts, tw.curlR * 0.84, -tw.dir, 0.76);
          const bZ = twZ + (rand() - 0.5) * 10;
          branches.push({ pts: bCurled.pts, w0: 3.8, w1: 2.4, z: bZ });
          tryAddOrb(bCurled.eye[0], bCurled.eye[1], lerp(10.5, 13.5, rand()), bZ);
        }
      }
    }

    return { branches, orbs, mainPaths };
  }
  const TREE = buildTreeOfLight();

  paintings['ref.tree_branches'] = paintGoldenTree('ref.tree_branches', TREE.branches, {
    seed: 911, dots: 12400
  });
  paintings['ref.tree_halos'] = paintTreeOrbHalos('ref.tree_halos', TREE.orbs, {
    seed: 919, dotsPerOrb: 128
  });
  paintings['ref.tree_orb'] = paintSphere('ref.tree_orb', {
    palette: TREE_JEWEL_PALETTES[0],
    dots: 720,
    seed: 929,
    swirlBands: 4.6,
    vortexCount: 2,
    opacity: 1.0,
    dabMin: 0.54,
    dabMax: 1.02,
    zJitter: 0
  });

  const treeSapArrows = TREE.mainPaths.map((path, idx) => ({
    path,
    speed: 0.014 + (idx % 3) * 0.003,
    reach: 0.011,
    vary: 0.025,
    run: 0.96,
    brush: 0.16,
    opacity: [0.85, 1.0, 0.98, 0.88]
  }));

  const treeOrbHolds = Object.fromEntries(TREE.orbs.map(orb => [
    orb.id,
    {
      of: 'tree_orb',
      as: 'blooming',
      at: toSceneAt(orb.x, orb.y, BASE_SIZE),
      size: +(((2 * orb.r) / W) * BASE_SIZE).toFixed(4),
      depth: orb.depth,
      palette: TREE_JEWEL_PALETTES[orb.jewelIdx],
      effects: orb.effects
    }
  ]));

  // Directed path arrows using Phase 1 engine profiles!
  const auroraArrows = AURORA_CURVES.map(c => ({
    path: c.toArrowPath(36), speed: 0.020, reach: 0.06, vary: 0.02, run: 0.86, brush: 0.52,
    opacity: [0.25, 0.95, 1.0, 0.85, 0.20]
  }));

  // Braided weaving waterfall curves accelerating over the cliff & fading cleanly into open space (NO splash!)
  const waterfallBodyArrows = BRAIDED_WATERFALL_CURVES.map((c, idx) => ({
    path: c.toArrowPath(36),
    speed: 0.038 + (idx % 3) * 0.006,
    reach: 0.048, vary: 0.035, run: 0.86, brush: 0.52,
    pace: [0.55, 0.85, 1.55, 2.05],
    size: [0.92, 1.05, 0.86, 0.55],
    opacity: [0.82, 1.0, 0.78, 0.28, 0.0]
  }));
  const waterfallSilkArrows = BRAIDED_WATERFALL_CURVES.map((c, idx) => ({
    path: c.toArrowPath(36),
    speed: 0.046 + ((idx + 1) % 3) * 0.007,
    reach: 0.045, vary: 0.030, run: 0.88, brush: 0.56,
    pace: [0.58, 0.90, 1.75, 2.25],
    size: [0.90, 1.05, 0.90, 0.58],
    opacity: [0.78, 1.0, 0.88, 0.34, 0.0]
  }));

  // Build cast actors & Scene 3 holds: every orb floats freely & independently in 3D XYZ space
  // (NO spinning parent wheel!) while its own ripple glides underneath and the live 3D golden
  // Thread weaves continuously through every single freely-moving 3D orb!
  const orbRippleCast = {};
  const orbRippleHolds = {};
  const orbSphereHolds = {};
  for (const cl of MANDALA.clusters) {
    orbRippleCast[cl.id] = {
      of: 'cluster_ripple',
      runs: { radial: true, by: [0.29, 0.19], speed: cl.speed, phase: cl.phase }
    };
    orbRippleHolds[cl.id] = {
      as: 'rippling',
      at: toSceneAt(cl.cx, cl.cy, BASE_SIZE),
      size: +((cl.radius / 0.19 / W) * BASE_SIZE).toFixed(4),
      depth: 0.14
    };
  }
  for (const nd of MANDALA.rippleOrbs) {
    orbRippleCast[nd.id] = {
      of: 'orb_ripple',
      runs: { radial: true, by: [0.30, 0.16], speed: nd.speed, phase: nd.phase }
    };
    orbRippleHolds[nd.id] = {
      as: 'rippling',
      at: toSceneAt(nd.x, nd.y, BASE_SIZE),
      size: +((nd.r / 0.16 / W) * BASE_SIZE).toFixed(4),
      depth: 0.10,
      effects: nd.rippleEffects
    };
  }
  for (const nd of MANDALA.orbs) {
    orbSphereHolds[nd.sphereId] = {
      of: `mandala_sphere_${nd.ci}`,
      as: 'floating',
      at: toSceneAt(nd.x, nd.y, BASE_SIZE),
      size: +(((2 * nd.r) / W) * BASE_SIZE).toFixed(4),
      depth: nd.depth,
      effects: nd.effects
    };
  }

  const mandalaSphereEntities = Object.fromEntries(Array.from({ length: 6 }, (_, ci) => [
    `mandala_sphere_${ci}`,
    {
      label: `flowing 3D mandala sphere ${ci + 1}`,
      dots: 380,
      brush: 0.30,
      varies: 0.72,
      forms: {
        floating: {
          painting: `ref.mandala_sphere_${ci}`,
          body: { shape: 'ball' },
          solid: true,
          flows: [
            { kind: 'orbit', duration: 6.2 + ci * 0.85, inner: 1.35, foot: 1.25, axis: [0.24, 1, 0.16], reverse: ci % 2 === 1 },
            { kind: 'twist', angle: 0.42, duration: 7.4 + ci * 0.7, waves: 1.4, axis: [0.16, 0.96, 0.22] }
          ]
        }
      }
    }
  ]));

  const base = { at: [0, 0], size: BASE_SIZE };

  const book = {
    title: 'Finding Light — Living Art Pieces',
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
      morph: {
        duration: 2.4, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
        paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 }
      }
    },
    change: 'winding',
    cast: orbRippleCast,
    entities: {
      sky: {
        label: 'the starry sky',
        dots: 8400,
        brush: 0.72,
        forms: {
          night: {
            painting: 'ref.sky',
            arrows: [
              { swirl: { at: toArrow(W * 0.22, H * 0.24), size: 0.18, turns: 1.5 }, speed: 0.0065, reach: 0.08 },
              { swirl: { at: toArrow(W * 0.80, H * 0.22), size: 0.18, turns: 1.5 }, speed: 0.0065, reach: 0.08 }
            ]
          }
        }
      },

      // Scene 1: True 3D Rotating Golden Sphere + 3D Phasing Halo + Prism Aurora
      phasing_sphere: {
        label: 'the 3D phasing sphere',
        dots: 11200,
        brush: 0.18,
        forms: {
          turning: {
            painting: 'ref.phasing_sphere',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 28, axis: [0.14, 1, 0.06] },
            flows: [
              { kind: 'pulse', far: 0.028, duration: 8.0, waves: 2.8 },
              { kind: 'curl', far: 0.004, duration: 14.0, grain: 1.4, gust: 0.08 }
            ]
          }
        }
      },
      phasing_halo: {
        label: 'the 3D phasing halo',
        dots: 5000,
        brush: 0.28,
        forms: {
          orbiting: {
            painting: 'ref.phasing_halo',
            body: { shape: 'ball' },
            spin: { duration: 42, reverse: true, axis: [-0.10, 1, 0.08] },
            flows: [
              { kind: 'pulse', far: 0.052, duration: 8.0, waves: 2.4 },
              { kind: 'curl', far: 0.007, duration: 12.0, grain: 1.5, gust: 0.14 }
            ]
          }
        }
      },
      prism_aurora: {
        label: 'the cosmic prism aurora',
        dots: 3200,
        brush: 0.50,
        forms: {
          drifting: {
            painting: 'ref.prism_aurora',
            arrows: auroraArrows,
            flows: [{ kind: 'curl', far: 0.007, duration: 11.5, grain: 1.5, gust: 0.16 }]
          }
        }
      },

      // Scene 2: Two Counter-Rotating 3D Spheres + Volumetric Core + Calligraphic Golden Thread
      sphere_left: {
        label: 'the solar self sphere',
        dots: 8800,
        brush: 0.16,
        forms: {
          turning: {
            painting: 'ref.sphere_left',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 28, axis: [0.12, 1, 0.08] },
            flows: [{ kind: 'pulse', far: 0.022, duration: 8.8, waves: 2.2 }]
          }
        }
      },
      sphere_right: {
        label: 'the emerald creative sphere',
        dots: 8800,
        brush: 0.16,
        forms: {
          turning: {
            painting: 'ref.sphere_right',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 34, reverse: true, axis: [-0.14, 1, 0.06] },
            flows: [
              { kind: 'pulse', far: 0.024, duration: 9.4, waves: 2.4 },
              { kind: 'curl', far: 0.004, duration: 12.0, grain: 1.6, gust: 0.12 }
            ]
          }
        }
      },
      overlap_core: {
        label: 'the luminous shared core',
        dots: 4600,
        brush: 0.24,
        forms: {
          glowing: {
            painting: 'ref.overlap_core',
            flows: [
              { kind: 'pulse', far: 0.044, duration: 6.8, waves: 2.4 },
              { kind: 'curl', far: 0.005, duration: 10.0, grain: 1.8, gust: 0.14 }
            ]
          }
        }
      },
      golden_thread: {
        label: 'the live calligraphic golden thread',
        dots: 5200,
        brush: 0.30,
        forms: {
          weaving: {
            thread: {
              palette: ['#d28a1a', '#f2be36', '#fde068', '#fff4b8', '#ffffff'],
              width: 0.0022,
              speed: 0.024,
              shimmer: 0.72,
              loop: true,
              dotMin: 0.11,
              dotMax: 0.18,
              alphaMin: 0.60,
              alphaMax: 1.0
            }
          }
        }
      },
      thread_dots: {
        label: 'the starlight sparks riding the live golden thread',
        dots: 560,
        brush: 0.06,
        forms: {
          riding: {
            thread: {
              palette: ['#f4be36', '#fce484', '#fff9d6', '#ffffff'],
              width: 0.0030,
              speed: 0.030,
              shimmer: 0.80,
              loop: true,
              sparks: true,
              sparkCount: 24,
              dotMin: 0.16,
              dotMax: 0.34,
              alphaMin: 0.40,
              alphaMax: 1.0
            }
          }
        }
      },

      // Scene 3: Rippling Mandala (orb & cluster ripples + pond ripples + floating glowing 3D spheres + shimmering thread!)
      orb_ripple: {
        label: 'expanding circle ripples',
        dots: 110,
        brush: 0.05,
        forms: {
          rippling: {
            painting: 'ref.orb_ripple',
            runs: { radial: true, by: [0.30, 0.16], speed: 0.036 }
          }
        }
      },
      cluster_ripple: {
        label: 'expanding cluster ripples',
        dots: 180,
        brush: 0.06,
        forms: {
          rippling: {
            painting: 'ref.cluster_ripple',
            runs: { radial: true, by: [0.29, 0.19], speed: 0.028 }
          }
        }
      },
      mandala_pond_ripples: {
        label: 'the concentric pond ripple band',
        dots: 3600,
        brush: 0.07,
        forms: {
          rippling: {
            painting: 'ref.mandala_pond_ripples',
            runs: { radial: true, by: [0.17, 0.29], speed: 0.014 }
          }
        }
      },
      ...mandalaSphereEntities,
      mandala_thread: {
        label: 'the live golden thread weaving through every floating sphere',
        dots: 6800,
        brush: 0.22,
        forms: {
          weaving: {
            thread: {
              palette: ['#d28a1a', '#f2be36', '#fde068', '#fff4b8', '#ffffff'],
              width: 0.0015,
              speed: 0.010,
              shimmer: 0.72,
              loop: true,
              dotMin: 0.11,
              dotMax: 0.18,
              alphaMin: 0.66,
              alphaMax: 1.0
            }
          }
        }
      },
      mandala_travelers: {
        label: 'the shimmering starlight glints riding the live thread',
        dots: 540,
        brush: 0.05,
        forms: {
          riding: {
            thread: {
              palette: ['#f4be36', '#fce484', '#fff9d6', '#ffffff'],
              width: 0.0022,
              speed: 0.014,
              shimmer: 0.78,
              loop: true,
              sparks: true,
              sparkCount: 34,
              dotMin: 0.14,
              dotMax: 0.30,
              alphaMin: 0.36,
              alphaMax: 1.0
            }
          }
        }
      },

      // Scene 4: Floating Water Coin + Braided Weaving Waterfall Fading Off Cliff (ZERO splash!)
      world_coin: {
        label: 'the floating water coin',
        dots: 11200,
        brush: 0.22,
        forms: {
          floating: {
            painting: 'ref.world_coin',
            stroke: 0.14,
            flows: [{ kind: 'wave', far: 0.0055, duration: 14.0, waves: 0.35, moves: 'upright', along: 'across' }]
          }
        }
      },
      coin_forest: {
        label: 'the coin pine forest',
        dots: 7200,
        brush: 0.22,
        forms: {
          swaying: {
            painting: 'ref.coin_forest',
            stroke: 0.26,
            flows: [
              { kind: 'wave', far: 0.0055, duration: 14.0, waves: 0.35, moves: 'upright', along: 'across' },
              { kind: 'wave', far: 0.0038, duration: 11.0, waves: 1.6, moves: 'across', along: 'across' }
            ]
          }
        }
      },
      coin_river_body: {
        label: 'the braided river current',
        dots: 4200,
        brush: 0.50,
        forms: {
          pouring: {
            painting: 'ref.coin_river_body',
            arrows: waterfallBodyArrows,
            flows: [{ kind: 'curl', far: 0.008, duration: 8.8, grain: 1.9, gust: 0.22 }]
          }
        }
      },
      coin_river_silk: {
        label: 'the weaving waterfall silk',
        dots: 4800,
        brush: 0.54,
        forms: {
          pouring: {
            painting: 'ref.coin_river_silk',
            arrows: waterfallSilkArrows,
            flows: [{ kind: 'curl', far: 0.009, duration: 8.2, grain: 2.1, gust: 0.24 }]
          }
        }
      },

      // Scene 5: Tree of Light
      tree_branches: {
        label: 'the golden branching tree of light',
        dots: 12400,
        brush: 0.16,
        forms: {
          growing: {
            painting: 'ref.tree_branches',
            arrows: treeSapArrows,
            flows: [{ kind: 'curl', far: 0.0035, duration: 10.5, grain: 1.4, gust: 0.08 }]
          }
        }
      },
      tree_halos: {
        label: 'the peach and silver-pearl orb halos',
        dots: 5600,
        brush: 0.12,
        forms: {
          glowing: {
            painting: 'ref.tree_halos',
            flows: [{ kind: 'pulse', far: 0.022, duration: 6.4, waves: 1.8 }]
          }
        }
      },
      tree_orb: {
        label: 'a glowing world nestled in a golden curl',
        dots: 240,
        brush: 0.26,
        varies: 0.72,
        forms: {
          blooming: {
            painting: 'ref.tree_orb',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 15, axis: [0.22, 1.0, 0.12] },
            flows: [
              { kind: 'orbit', duration: 7.2, inner: 1.35, foot: 1.25, axis: [0.22, 1.0, 0.14] },
              { kind: 'twist', angle: 0.40, duration: 8.6, waves: 1.4, axis: [0.16, 0.96, 0.22] }
            ]
          }
        }
      }
    },
    scenes: [
      {
        name: 'phasing orb',
        holds: {
          sky:            { as: 'night',    ...base, depth: 1.35 },
          prism_aurora:   { as: 'drifting', ...base, depth: 0.32 },
          phasing_halo:   { as: 'orbiting', at: [0, 0.06], size: 0.48, depth: 0.10 },
          phasing_sphere: { as: 'turning',  at: [0, 0.06], size: 0.36, depth: -0.06 }
        }
      },
      {
        name: 'overlap & thread',
        holds: {
          sky: { as: 'night', ...base, depth: 1.35 },
          sphere_left: {
            as: 'turning', at: [-0.115, -0.05], size: 0.31, depth: 0.04,
            effects: [{ move: [-0.016, 0.012, -0.05], duration: 7.4, returns: true }]
          },
          sphere_right: {
            as: 'turning', at: [0.115, -0.05], size: 0.31, depth: 0.04,
            effects: [{ move: [0.016, -0.012, 0.05], duration: 7.4, returns: true }]
          },
          overlap_core: {
            as: 'glowing', at: [0, -0.05], size: BASE_SIZE, depth: -0.06,
            effects: [{ move: [0, 0.008, -0.02], duration: 6.2, returns: true }]
          },
          ...Object.fromEntries(OVERLAP_GUIDES.map((g, i) => [
            g.id,
            {
              of: `mandala_sphere_${(i + 2) % 6}`,
              as: 'floating',
              dots: 140,
              at: g.at,
              size: 0.016,
              depth: g.depth,
              effects: g.effects
            }
          ])),
          golden_thread: {
            as: 'weaving',
            follows: OVERLAP_THREAD_ORDER,
            curve: { kind: 'cubic', loops: 0.36, loopSize: 0.050, loopGap: 0.21, seed: 329 },
            depth: -0.03
          },
          thread_dots: {
            as: 'riding',
            follows: OVERLAP_THREAD_ORDER,
            curve: { kind: 'cubic', loops: 0.36, loopSize: 0.050, loopGap: 0.21, seed: 329 },
            depth: -0.04
          }
        }
      },
      {
        name: 'rippling mandala',
        holds: {
          sky:                  { as: 'night',    ...base, depth: 1.35 },
          mandala_pond_ripples: { as: 'rippling', at: toSceneAt(MANDALA.cx, MANDALA.cy, BASE_SIZE), size: 0.61, stretch: [1, 0.89, 1], depth: 0.18 },
          ...orbRippleHolds,
          ...orbSphereHolds,
          mandala_thread: {
            as: 'weaving',
            follows: MANDALA.threadOrder,
            curve: { kind: 'cubic', loops: 0.42, loopSize: 0.042, loopGap: 0.085, seed: 613 },
            depth: -0.02
          },
          mandala_travelers: {
            as: 'riding',
            follows: MANDALA.threadOrder,
            curve: { kind: 'cubic', loops: 0.42, loopSize: 0.042, loopGap: 0.085, seed: 613 },
            depth: -0.03
          }
        }
      },
      {
        name: 'water coin',
        holds: {
          sky:             { as: 'night',    ...base, depth: 1.35 },
          world_coin:      { as: 'floating', ...base, depth: 0.04 },
          coin_forest:     { as: 'swaying',  ...base, depth: -0.06 },
          coin_river_body: { as: 'pouring',  ...base, depth: -0.12 },
          coin_river_silk: { as: 'pouring',  ...base, depth: -0.18 }
        }
      },
      {
        name: 'tree of light',
        holds: {
          sky:           { as: 'night',   ...base, depth: 1.35 },
          tree_halos:    { as: 'glowing', ...base, depth: 0.08 },
          tree_branches: { as: 'growing', ...base, depth: 0.00 },
          ...treeOrbHolds
        }
      }
    ]
  };

  const captions = [
    'A living golden sphere turning and phasing in deep space — luminous currents breathing outward across the spectrum.',
    'Two turning worlds meet without forcing — opening a warm luminous heart from which calligraphic golden threads unwind.',
    'Every sphere ripples gently outward into the night pond as a single loopy golden thread dances through them.',
    'A forested island resting on one side of a floating coin — braided currents weaving over the cliff and fading into night.',
    'One golden stem branching into curls of light — every tendril cradling its own living world in peach and pearl glow.'
  ];

  return {
    book,
    captions,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown reflection painting: ' + name);
      return paintings[name];
    }
  };
}
