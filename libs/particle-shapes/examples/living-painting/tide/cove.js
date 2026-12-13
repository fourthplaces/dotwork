// Cove layers for the tide study: sky, sea and sand behind the wave; surf and rocks before it.
// World is 960x720, y down. Everything is a pure function of t on a 12 s loop.

const W = 960;
const H = 720;
const LOOP = 12;
const TAU = Math.PI * 2;

const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (v) => {
  const k = clamp(v);
  return k * k * (3 - 2 * k);
};
const mix3 = (a, b, k) => [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
const hash = (n, salt = 0) => {
  let h = Math.imul((n | 0) ^ 0x5bd1e995, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

const CREST = [[0, 256], [54, 263], [113, 233], [190, 206], [242, 169], [277, 156], [323, 113], [378, 99], [418, 75], [445, 78], [487, 57], [555, 54], [583, 82], [621, 77], [657, 59], [662, 142], [691, 203], [725, 231], [793, 233], [842, 256], [919, 268], [960, 250]];

const ROCKS = [
  [[0, 554], [27, 508], [79, 502], [105, 478], [162, 493], [192, 471], [228, 462], [278, 485], [296, 542], [321, 522], [351, 521], [391, 551], [408, 572], [304, 570], [311, 583], [214, 591], [140, 584], [75, 604], [0, 590]],
  [[556, 550], [589, 515], [632, 508], [649, 530], [684, 479], [755, 463], [789, 418], [862, 399], [920, 411], [960, 444], [960, 567], [853, 575], [862, 553], [776, 554], [733, 537], [651, 553], [599, 538]],
  [[504, 619], [524, 591], [559, 582], [608, 596], [622, 613]],
  [[448, 536], [466, 517], [496, 515], [547, 534], [525, 544], [468, 541]],
];

// Soft obstacles the surf bends around: [cx, cy, rx, ry].
const OBSTACLES = [[175, 545, 165, 52], [800, 505, 160, 55], [563, 601, 56, 20], [497, 531, 48, 16]];

const FEET = [[32, 596], [96, 599], [168, 588], [250, 589], [318, 582], [392, 572], [578, 540], [652, 553], [735, 540], [805, 555], [878, 569], [944, 569], [515, 618], [594, 612], [470, 542], [530, 542]];

const beachY = (x) => 720 - 0.16 * x;

function crestY(x) {
  for (let i = 1; i < CREST.length; i++) {
    const [x1, y1] = CREST[i];
    if (x <= x1) {
      const [x0, y0] = CREST[i - 1];
      return mix(y0, y1, clamp((x - x0) / (x1 - x0)));
    }
  }
  return CREST[CREST.length - 1][1];
}

function inside(poly, x, y) {
  let hit = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

// 0..1 swash: rises fast after the impact at t=4, drains slowly; later further from the impact.
function surge(t, x) {
  let s = (t - 4) / LOOP - (Math.abs(x - 480) / W) * 0.13;
  s -= Math.floor(s);
  return s < 0.25 ? 0.5 - 0.5 * Math.cos((Math.PI * s) / 0.25) : 0.5 + 0.5 * Math.cos((Math.PI * (s - 0.25)) / 0.75);
}

export function cove(art) {
  const sample = (x, y) => {
    const i = (Math.round(clamp(y, 0, H - 1)) * W + Math.round(clamp(x, 0, W - 1))) * 4;
    return [art[i], art[i + 1], art[i + 2]];
  };
  const luma = (x, y) => {
    const c = sample(x, y);
    return c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
  };
  const tint = (c, n, amount = 16) => {
    const v = (hash(n, 31) - 0.5) * amount;
    const warm = (hash(n, 32) - 0.5) * amount * 0.6;
    return [clamp(c[0] + v + warm, 0, 255), clamp(c[1] + v, 0, 255), clamp(c[2] + v - warm, 0, 255)];
  };

  // ---- sky ----------------------------------------------------------------
  const skyFallback = (y) => mix3([222, 112, 66], [252, 188, 104], smooth(y / 190));
  // Only warm sky passes: pale foam and spray from the source fail all three tests.
  const warmSample = (x, y, other = skyFallback(y)) => {
    const c = sample(x, y);
    return c[0] > c[1] + 30 && c[0] > c[2] + 49 && c[1] >= c[2] + 9 ? c : other;
  };
  const skyColor = (x, y, n) => {
    const sy = clamp(y + (hash(n, 4) - 0.5) * 5, 1, 193);
    const left = warmSample(8 + hash(n, 5) * 165, sy);
    const right = warmSample(792 + hash(n, 6) * 160, sy);
    const hidden = mix3(left, right, smooth((x - 180 + (hash(n, 7) - 0.5) * 260) / 600));
    const clear = smooth((crestY(x) - y - 14) / 26);
    // Below y=30 the source between x=205 and 748 is never sampled (crest spray), feathered outside.
    const open = y > 30 ? smooth(Math.max(205 - x, x - 748) / 24) : 1;
    const k = clear * open;
    return k > 0 ? mix3(hidden, warmSample(x, Math.min(y, 195), hidden), k) : hidden;
  };
  const sky = [];
  const laySky = (stepX, stepY, size, opacity, salt, len) => {
    for (let row = 0, y0 = -2; y0 < 207; y0 += stepY, row++) {
      for (let x0 = -5 + (row % 2) * stepX * 0.5; x0 < W + 6; x0 += stepX) {
        const n = salt + sky.length;
        const x = x0 + (hash(n, 1) - 0.5) * stepX * 0.9;
        const y = y0 + (hash(n, 2) - 0.5) * stepY * 0.9;
        const a = -0.13 + 0.25 * Math.sin(x * 0.006 + y * 0.025) + 0.14 * Math.sin(x * 0.015 - y * 0.041) + (hash(n, 3) - 0.5) * 0.24;
        const l = len * (0.65 + hash(n, 8) * 0.7);
        sky.push({
          x, y, ux: Math.cos(a), uy: Math.sin(a), l, size, opacity,
          phase: x * 0.011 + y * 0.028,
          c: tint(skyColor(clamp(x, 0, W - 1), clamp(y, 0, 200), n), n, size > 2 ? 11 : 24),
          key: hash(n, 9),
        });
      }
    }
  };
  laySky(8.4, 5.3, 2.5, 0.96, 1000, 13);
  laySky(14, 9, 1.65, 0.7, 20000, 12);

  // ---- ocean --------------------------------------------------------------
  const sea = [];
  // Open water between the waves (1 above y=460, 0 in the foreground below y=520).
  const openWater = (y) => smooth((520 - y) / 60);
  // Gently curving current lines shared by neighbouring strokes: offset and slope.
  const flow = (x, y) => 7 * Math.sin(x * 0.013 + y * 0.04) + 3 * Math.sin(x * 0.031 - y * 0.023);
  const flowSlope = (x, y) => 0.091 * Math.cos(x * 0.013 + y * 0.04) + 0.093 * Math.cos(x * 0.031 - y * 0.023);
  const seaColor = (x, y, n) => {
    const u = clamp((y - 202) / 420);
    let c = u < 0.45 ? mix3([51, 105, 116], [36, 102, 107], u / 0.45) : mix3([36, 102, 107], [47, 112, 114], (u - 0.45) / 0.55);
    const shallow = smooth(1 - (beachY(x) - y) / 130);
    c = mix3(c, [90, 149, 144], shallow);
    const w = openWater(y);
    const soften = 1 - 0.5 * w;
    const pick = hash(n, 14);
    if (pick < 0.12) c = mix3(c, [29, 64, 86], 0.62 * soften);
    else if (pick < 0.19) c = mix3(c, [112, 170, 158], 0.5 * soften);
    else if (pick < 0.215) c = mix3(c, [118, 92, 116], 0.45 * soften);
    // Broad sunlit strands lying along the current, broken along their length.
    const strand = smooth(Math.sin((y - flow(x, y)) * 0.19 + 2 * Math.sin(x * 0.007)) * 1.4 - 0.3);
    const gap = smooth(0.7 + Math.sin(x * 0.024 + y * 0.075));
    c = mix3(c, [82, 143, 139], 0.42 * w * strand * gap);
    return tint(c, n, mix(14, 9, w));
  };
  for (let row = 0, y0 = 202; y0 < H + 4; row++) {
    const u = clamp((y0 - 202) / 400);
    const stepY = mix(3.5, 6.4, u);
    const stepX = mix(7.4, 10.6, u);
    for (let x0 = -6 + (row % 2) * stepX * 0.5; x0 < W + 8; x0 += stepX) {
      const n = 40000 + sea.length;
      const x = x0 + (hash(n, 11) - 0.5) * stepX;
      const y = y0 + (hash(n, 12) - 0.5) * stepY * (y0 < 208 ? 0.3 : 0.9);
      if (y > beachY(x) + 6) continue;
      sea.push({
        x, y, u,
        size: mix(1.65, 2.75, u) * (0.9 + hash(n, 13) * 0.2),
        l: mix(8, 15, u) * (0.7 + hash(n, 15) * 0.6) * (1 + 0.55 * openWater(y)),
        w: openWater(y),
        flow: flowSlope(x, y),
        opacity: 0.97,
        glint: false,
        c: seaColor(x, y, n),
        key: hash(n, 16),
      });
    }
    y0 += stepY;
  }
  for (let i = 0; i < 1500; i++) {
    const n = 60000 + i;
    // Ten dashes share a streak in open water; foreground glints stay scattered.
    const streak = 60000 + Math.floor(i / 10);
    let x = hash(n, 1) * W;
    let u = Math.pow(hash(n, 2), 1.25);
    let y = 205 + u * (beachY(x) - 222);
    const su = Math.pow(hash(streak, 42), 1.25);
    const sx = hash(streak, 41) * W;
    const sy = 205 + su * (beachY(sx) - 222);
    const grouped = sy < 500;
    if (grouped) {
      u = su;
      const along = ((i % 10) - 4.5 + (hash(n, 1) - 0.5) * 0.6) * mix(11, 17, u);
      x = (((sx + along) % W) + W) % W;
      y = Math.max(204, sy + flow(x, sy) + (hash(n, 2) - 0.5) * 2.4);
    }
    const w = openWater(y);
    const id = grouped ? streak : n;
    const warm = y < 300 && Math.abs(x - 520) < 330 && hash(id, 3) < 0.55;
    const bright = hash(id, 4) < 0.6;
    let c = warm ? [209, 148, 112] : bright ? [126, 177, 169] : [23, 60, 78];
    c = mix3(c, [46, 107, 114], 0.5 * w);
    sea.push({
      x, y, u: clamp((y - 202) / 400),
      size: mix(0.85, 1.6, u),
      l: mix(5, 15, u) * (1 + 0.9 * w),
      w,
      flow: flowSlope(x, sy),
      opacity: (warm ? 0.68 : 0.78) * (grouped ? 0.6 + 0.4 * hash(n, 6) : 1),
      glint: true,
      c: tint(c, n, mix(18, 8, w)),
      key: hash(n, 5),
    });
  }

  // ---- distant sea --------------------------------------------------------
  // The backdrop under a moving camera: a level sea receding to the horizon. d is the drop below
  // the horizon on a span of SPAN pixels, stretched to reach the bottom of the picture. Built on
  // first use, so the fixed views never pay for it.
  const SPAN = 540;
  // Eye height in metres: a wave of a metres at drop d covers a * d / EYE pixels, so motion
  // narrows and flattens with distance.
  const EYE = 5.3;
  const AIR = [238, 164, 122];
  const RAMP = [
    [0, [197, 143, 128]], [7, [164, 130, 132]], [22, [116, 114, 129]], [52, [70, 101, 121]],
    [105, [45, 93, 111]], [215, [32, 83, 98]], [330, [32, 83, 98]], [SPAN + 20, [28, 73, 90]],
  ];
  const rampAt = (d) => {
    let i = 1;
    while (i < RAMP.length - 1 && d > RAMP[i][0]) i++;
    const [d0, c0] = RAMP[i - 1];
    const [d1, c1] = RAMP[i];
    return mix3(c0, c1, clamp((d - d0) / (d1 - d0)));
  };
  let farSea = null;

  // Broad level bands, narrowing toward the horizon and fading out before the near water.
  function bandColor(x, d) {
    const s = Math.log(d + 7);
    const wave = Math.sin(s * 8.2 + 1.3 * Math.sin(x * 0.0047 + s * 2.1)) * 0.65
      + Math.sin(s * 15.7 - x * 0.0029 + 2) * 0.35;
    const k = (1 - smooth((d - 90) / 140)) * smooth(d / 5);
    const c = rampAt(d);
    return wave > 0 ? mix3(c, [137, 137, 146], wave * 0.27 * k) : mix3(c, [35, 70, 98], -wave * 0.34 * k);
  }

  function farParticle(x, d, size, l, c, n) {
    // Its own small gravity wave orbit: whole cycles per loop, phase from its place on the sea.
    const z = (1290 * EYE) / Math.max(d, 4);
    const across = ((x - W / 2) * EYE) / Math.max(d, 4);
    const cycles = hash(n, 21) < 0.6 ? 2 : 3;
    return {
      x, d, size, l, c,
      cycles,
      phase: (cycles === 2 ? 0.42 * z + 0.17 * across : 0.93 * z - 0.31 * across) + (hash(n, 22) - 0.5) * 0.7,
      // orbit radius in pixels on the unstretched span
      orbit: ((cycles === 2 ? 0.085 : 0.045) * d) / EYE,
      key: hash(n, 16),
    };
  }

  function buildFarSea() {
    const under = [];
    const over = [];
    // Two offset layers: a solid bed in the band colour, then finer broken paint on it.
    for (const [list, salt, dense] of [[under, 200000, true], [over, 230000, false]]) {
      for (let d0 = dense ? 0.5 : 2.2; d0 < SPAN + 4;) {
        const u = clamp(d0 / SPAN);
        const q = Math.pow(u, 0.8);
        const stepY = mix(1.45, 8.4, q) * (dense ? 1 : 1.7);
        const stepX = mix(7, 17, q) * (dense ? 1 : 1.35);
        for (let x0 = -10 - hash(Math.round(d0 * 16), salt) * stepX; x0 < W + 12; x0 += stepX) {
          const n = salt + list.length;
          const x = x0 + (hash(n, 11) - 0.5) * stepX * 0.8;
          const d = dense && d0 < 1 ? d0 : Math.max(0.5, d0 + (hash(n, 12) - 0.5) * stepY * 1.2);
          const size = mix(0.8, 4.4, q) * (0.8 + hash(n, 13) * 0.4) * (dense ? 1 : 0.72);
          const l = mix(13, 29, q) * (0.6 + hash(n, 15) * 0.85);
          let c = bandColor(x, d);
          if (!dense) c = hash(n, 14) < 0.5 ? mix3(c, [27, 62, 84], 0.17) : mix3(c, [104, 143, 150], 0.13);
          list.push(farParticle(x, d, size, l, tint(c, n, dense ? mix(4, 9, u) : mix(6, 11, u)), n));
        }
        d0 += stepY;
      }
      // mixed paint order, so rows never overlap like shingles
      list.sort((a, b) => a.key - b.key);
    }
    // A few broken runs of warm light lying level on the cool distance.
    const catches = [];
    for (let run = 0; run < 34; run++) {
      const id = 260000 + run * 40;
      const d = 4 + Math.pow(hash(id, 1), 1.7) * 112;
      const centre = run % 3 ? 500 + (hash(id, 2) - 0.5) * 520 : hash(id, 2) * W;
      const count = 4 + Math.floor(hash(id, 3) * 8);
      const step = mix(6, 10, d / 116);
      for (let i = 0; i < count; i++) {
        const n = id + 1 + i;
        const x = centre + (i - count / 2 + (hash(n, 1) - 0.5) * 0.7) * step;
        const y = d + (hash(n, 2) - 0.5) * mix(0.5, 2.6, d / 116);
        const ends = Math.sin((Math.PI * (i + 0.5)) / count);
        const c = mix3(bandColor(x, y), [232, 166, 108], (0.3 + 0.42 * ends) * (1 - 0.3 * d / 116));
        catches.push(farParticle(x, y, mix(0.65, 1.5, d / 116), step * (0.8 + ends * 0.7), tint(c, n, 8), n));
      }
    }
    // Level strokes of peach air resting on the horizon.
    const air = [];
    for (let row = 0; row < 8; row++) {
      const rise = 0.6 + row * 1.5 + row * row * 0.22;
      const k = row / 7;
      for (let x0 = -10 + hash(row, 280000) * 9; x0 < W + 12; x0 += 9) {
        const n = 280000 + air.length;
        const c = mix3(mix3([224, 154, 124], AIR, smooth(k * 3)), [247, 150, 104], smooth(k * 1.4 - 0.4));
        air.push({
          x: x0 + (hash(n, 1) - 0.5) * 6,
          rise: rise + (row ? (hash(n, 2) - 0.5) * 1.4 : 0),
          size: mix(0.65, 1.5, k),
          l: 12 + hash(n, 3) * 10,
          c: tint(c, n, mix(5, 12, k)),
          opacity: 0.97 - 0.4 * k * k,
          key: hash(n, 4),
        });
      }
    }
    return { sea: under.concat(over, catches), air };
  }

  // ---- sand ---------------------------------------------------------------
  const sand = [];
  for (let row = 0, y0 = 558; y0 < H + 5; y0 += 4.3, row++) {
    for (let x0 = (row % 2) * 3; x0 < W + 6; x0 += 6.4) {
      const n = 70000 + row * 200 + Math.round(x0);
      const x = x0 + (hash(n, 1) - 0.5) * 5;
      const y = y0 + (hash(n, 2) - 0.5) * 4;
      const depth = y - beachY(x);
      if (depth < -2 + (hash(n, 3) - 0.5) * 8) continue;
      const s = sample(x, y);
      const amber = mix3([224, 151, 88], [238, 176, 105], hash(n, 4));
      let c = s[0] > s[2] + 30 ? mix3(amber, s, 0.68) : amber;
      const shade = Math.sin(x * 0.027 + y * 0.085) + Math.sin(x * 0.011 - y * 0.047);
      if (shade > 0.95 && hash(n, 5) < 0.7) c = mix3(c, [151, 105, 132], 0.52);
      sand.push({
        x, y, depth,
        size: hash(n, 6) < 0.72 ? 2.3 : 1.6,
        l: 7 + hash(n, 7) * 9,
        c: tint(c, n, 18),
        key: hash(n, 8),
      });
    }
  }

  // ---- surf ---------------------------------------------------------------
  // Bands run from offshore to the swash edge; f is the share of the way to the sand.
  const BANDS = [
    { f: 0.07, count: 1150, thick: 10, reach: 10, wave: 9 },
    { f: 0.4, count: 1300, thick: 13, reach: 15, wave: 12 },
    { f: 0.7, count: 1500, thick: 15, reach: 20, wave: 11 },
    { f: 1.0, count: 2700, thick: 19, reach: 34, wave: 8 },
  ];
  const surf = [];
  BANDS.forEach((band, b) => {
    for (let i = 0; i < band.count; i++) {
      const n = 80000 + b * 5000 + i;
      const d = Math.pow(hash(n, 2), 1.7); // 0 = leading lip
      const under = d > 0.48;
      surf.push({
        band, b,
        x: ((i + hash(n, 1)) / band.count) * (W + 20) - 10,
        d,
        under,
        size: under ? 2.2 : d < 0.12 ? 1.55 : 1.85,
        l: 6 + hash(n, 3) * 10,
        c: tint(under ? (hash(n, 4) < 0.6 ? [132, 166, 174] : [176, 186, 188]) : hash(n, 4) < 0.14 ? [255, 214, 184] : [255, 233, 205], n, 12),
        key: hash(n, 5),
      });
    }
  });

  const lace = [];
  for (let i = 0; i < 3000; i++) {
    const n = 100000 + i;
    const x = hash(n, 1) * W;
    const v = hash(n, 2);
    const y = 452 + v * Math.max(30, beachY(x) - 455);
    lace.push({
      x, y, v,
      size: 1.05 + hash(n, 3) * 0.8,
      l: 5 + hash(n, 4) * 9,
      c: tint(hash(n, 5) < 0.34 ? [151, 190, 188] : [247, 231, 210], n, 16),
      key: hash(n, 6),
    });
  }

  // ---- rocks --------------------------------------------------------------
  const rocks = [];
  const STEP = 4.05;
  ROCKS.forEach((poly, p) => {
    const xs = poly.map((q) => q[0]);
    const ys = poly.map((q) => q[1]);
    for (let row = 0, y0 = Math.min(...ys); y0 <= Math.max(...ys); y0 += STEP, row++) {
      for (let x0 = Math.min(...xs) + (row % 2) * STEP * 0.5; x0 <= Math.max(...xs); x0 += STEP) {
        const n = 120000 + p * 9000 + row * 300 + Math.round(x0);
        const x = x0 + (hash(n, 1) - 0.5) * 3;
        const y = y0 + (hash(n, 2) - 0.5) * 3;
        if (!inside(poly, x, y)) continue;
        const c = sample(x, y);
        const l = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
        const umber = l < 122 && c[0] >= c[2] - 8;
        const lit = l < 168 && c[0] > c[2] * 1.3 && c[1] < c[0] * 0.79;
        if (!umber && !lit) continue;
        const gx = luma(x + 4, y) - luma(x - 4, y);
        const gy = luma(x, y + 4) - luma(x, y - 4);
        const a = (Math.hypot(gx, gy) > 14 ? Math.atan2(gy, gx) + Math.PI / 2 : -0.45) + (hash(n, 3) - 0.5) * 0.35;
        const len = 4 + hash(n, 4) * 5;
        rocks.push({
          x, y,
          z: OBSTACLES[p][1], // each rock stands at one depth, so a moving camera does not skew it
          dx: Math.cos(a) * len,
          dy: Math.sin(a) * len,
          size: hash(n, 5) < 0.6 ? 1.6 : 2.0,
          c,
          key: hash(n, 6),
        });
      }
    }
  });

  const froth = [];
  FEET.forEach(([fx, fy], f) => {
    for (let i = 0; i < 62; i++) {
      const n = 160000 + f * 100 + i;
      const spray = i >= 30;
      froth.push({
        fx, fy, spray,
        ox: (hash(n, 1) - 0.5) * (spray ? 24 : 62),
        oy: (hash(n, 2) - 0.5) * (spray ? 5 : 11),
        vx: (hash(n, 3) - 0.5) * 34,
        rise: 12 + Math.pow(hash(n, 4), 1.6) * 40,
        phase: hash(n, 5),
        rate: hash(n, 6) < 0.5 ? 6 : 8, // whole cycles per loop
        size: spray ? 0.7 : 1.6,
        c: tint([255, 233, 205], n, 14),
        key: hash(n, 7),
      });
    }
  });

  const settings = (controls) => ({
    height: controls?.height ?? 1,
    foam: controls?.foam ?? 1,
  });
  const loopTime = (t) => ((t % LOOP) + LOOP) % LOOP;

  // With still, a recording owns all the moving water: the sea holds one pose and the sand stays
  // dry. The sky drifts as ever.
  // With a horizon (the y of a camera's level sea), the sky is fitted above it, a still distant
  // sea fills everything below, and the camera's own terrain replaces the sand.
  function behind(time, controls, put, still = false, horizon = null) {
    const t = loopTime(time);
    const theta = (TAU * t) / LOOP;
    const swim = still ? 0 : theta;

    if (Number.isFinite(horizon)) {
      distant(theta, horizon, put);
      return;
    }

    for (const p of sky) {
      const drift = Math.sin(theta + p.phase) * 3.2;
      const curl = Math.sin(theta + p.phase * 1.7) * 0.9;
      put(p.x + p.ux * drift, p.y + p.uy * drift + curl * 0.5, p.ux * p.l, p.uy * p.l + curl * 0.6, p.size, p.c[0], p.c[1], p.c[2], p.opacity, p.key);
    }

    for (const p of sea) {
      const k = mix(0.115, 0.06, p.u);
      const roll = p.y * k + 2.1 * Math.sin(p.x * 0.0085 + p.y * 0.006) - swim * 2;
      const current = Math.sin(p.x * 0.018 - p.y * 0.031 + swim);
      const swell = Math.sin(roll);
      const slope = Math.cos(roll) * mix(0.05, 0.2, p.u) + current * 0.12;
      const lift = swell * mix(0.5, 3.6, p.u);
      const light = p.glint ? 0 : swell * 10 + current * 5;
      // Open-water glints shimmer less and by streak, not speckle by speckle.
      const floor = mix(0.35, 0.65, p.w);
      const alpha = p.glint ? p.opacity * (floor + (1 - floor) * smooth(0.5 + 0.7 * Math.sin(roll + p.key * mix(2.4, 0.5, p.w)))) : p.opacity;
      put(
        p.x + current * mix(1.5, 7, p.u),
        p.y + lift,
        p.l,
        p.l * mix(slope, p.flow + slope * 0.3, p.w),
        p.size,
        clamp(p.c[0] + light * 0.55, 0, 255),
        clamp(p.c[1] + light, 0, 255),
        clamp(p.c[2] + light * 0.85, 0, 255),
        alpha,
        p.key,
      );
    }

    const { height } = settings(controls);
    for (const p of sand) {
      // Sand just above the waterline turns into a cool mirror as the sheet drains.
      const tide = surge(t, p.x);
      const wet = still ? 0 : smooth(1 - (p.depth - 34 * tide * height) / 48);
      const mirror = wet * (0.32 + 0.3 * smooth(0.5 + Math.sin(p.y * 0.23 + Math.sin(p.x * 0.017) * 2 + theta)));
      const ripple = Math.sin(p.x * 0.031 + theta * 2 + p.y * 0.07) * wet * 2.4;
      put(
        p.x + ripple,
        p.y,
        p.l,
        -p.l * mix(0.16, 0.025, wet),
        p.size,
        mix(p.c[0], 137, mirror),
        mix(p.c[1], 128, mirror),
        mix(p.c[2], 146, mirror),
        0.97,
        p.key,
      );
    }
  }

  function distant(theta, horizon, put) {
    farSea ||= buildFarSea();
    if (horizon > 0) {
      // the reference's sky ends at y=202
      const k = (horizon + 4) / 204;
      const grow = clamp(k, 1, 2);
      for (const p of sky) {
        const drift = Math.sin(theta + p.phase) * 3.2;
        const curl = Math.sin(theta + p.phase * 1.7) * 0.9;
        const y = horizon - (202 - (p.y + p.uy * drift + curl * 0.5)) * k;
        // strokes level out as they near the horizon, so none dips through it
        const lean = smooth((horizon - y) / 16);
        // and thin out, taking on the colour of the warm air
        const air = smooth(1 - (horizon - y) / 34);
        const h = 0.85 * air;
        put(p.x + p.ux * drift, Math.min(y, horizon), p.ux * p.l, (p.uy * p.l + curl * 0.6) * k * lean, p.size * grow * (1 - 0.4 * air), mix(p.c[0], AIR[0], h), mix(p.c[1], AIR[1], h), mix(p.c[2], AIR[2], h), p.opacity, p.key);
      }
      for (const p of farSea.air) {
        const y = horizon - p.rise;
        if (y < -8) continue;
        put(p.x + Math.sin(theta + p.key * TAU) * 0.6, y, p.l, 0, p.size, p.c[0], p.c[1], p.c[2], p.opacity, p.key);
      }
    }
    const stretch = Math.max(0, H + 6 - horizon) / SPAN;
    const grow = clamp(stretch, 1, 1.8);
    for (const p of farSea.sea) {
      const a = theta * p.cycles - p.phase;
      const r = p.orbit * stretch;
      const y = horizon + p.d * stretch - Math.sin(a) * r * 0.8;
      if (y < -8 || y > H + 8) continue;
      // the stroke tips a little with the wave under it, never near the horizon
      put(p.x + Math.cos(a) * r, y, p.l, Math.cos(a) * r * 0.45, p.size * grow, p.c[0], p.c[1], p.c[2], 0.98, p.key);
    }
  }

  // Lip height of a surf band at x.
  function front(band, b, x, t, theta, height) {
    const top = 466 + Math.sin(x * 0.012 + 1.3) * 9;
    const base = mix(top, beachY(x) - 12, band.f);
    const wind = Math.sin(x * 0.021 + b * 2.1 + theta) * band.wave + Math.sin(x * 0.057 - b * 1.4 - theta * 2) * band.wave * 0.42;
    return base + wind + (surge(t - (3 - b) * 0.55, x) - 0.38) * band.reach * height;
  }

  // Smoothly eases surf out of the rock footprints.
  function around(x, y) {
    for (const [cx, cy, rx, ry] of OBSTACLES) {
      const ex = (x - cx) / rx;
      const ey = (y - cy) / ry;
      const q = Math.hypot(ex, ey);
      if (q < 2 && q > 0.001) {
        const k = (1 + (q * q) / 4) / q;
        x = cx + ex * k * rx;
        y = cy + ey * k * ry;
      }
    }
    return [x, y];
  }

  // With impact, a simulation owns the water thrown off the rocks: the periodic fountain is left
  // out and the foreground foam is softened so the simulated water reads over it.
  function stones(put) {
    for (const r of rocks) {
      put(r.x, r.y, r.dx, r.dy, r.size, r.c[0], r.c[1], r.c[2], 1, r.key, r.z);
    }
  }

  function near(time, controls, put, impact = false) {
    const t = loopTime(time);
    const theta = (TAU * t) / LOOP;
    const { height, foam } = settings(controls);
    const body = clamp(0.55 + foam * 0.45, 0, 1.12);
    const spread = 0.65 + foam * 0.35;
    const soft = impact ? 0.6 : 1;

    for (const p of lace) {
      const x = p.x + Math.sin(theta + p.y * 0.035) * 7;
      const y = p.y + (surge(t, p.x) - 0.38) * mix(7, 24, p.v) * height;
      const a = x * 0.043 + 1.8 * Math.sin(y * 0.038 + theta);
      const b = y * 0.102 + 2.2 * Math.sin(x * 0.019 - theta);
      // Bright only along the walls of a slowly shearing cell net.
      const net = smooth(1 - Math.abs(Math.sin(a) + Math.sin(b)) * 1.7);
      const alpha = clamp(net * (0.45 + 0.4 * p.v) * foam);
      if (alpha < 0.025) continue;
      const slope = clamp(-Math.cos(a) / (Math.abs(Math.cos(b)) + 0.55), -0.75, 0.75) * 0.6;
      const [px, py] = around(x, y);
      put(px, Math.min(py, beachY(px) + 8), p.l, p.l * slope, p.size, p.c[0], p.c[1], p.c[2], alpha * soft, p.key);
    }

    for (const p of surf) {
      const { band, b } = p;
      const x = p.x + Math.sin(theta + p.key * 2 + b) * 5;
      const tide = surge(t - (3 - b) * 0.55, x);
      const y = front(band, b, x, t, theta, height) - p.d * band.thick * spread * (0.75 + 0.45 * tide) + (p.key - 0.5) * 3.5;
      const [ax, ay] = around(x, y);
      const [bx, by] = around(x + p.l, y + front(band, b, x + p.l, t, theta, height) - front(band, b, x, t, theta, height));
      let dx = bx - ax;
      let dy = by - ay;
      const stretch = Math.min(1, 17 / (Math.hypot(dx, dy) || 1));
      dx *= stretch;
      dy *= stretch;
      // Broken streaks: gaps travel along each band.
      const broken = smooth(0.8 + Math.sin(x * 0.036 + b * 1.9 - theta) + 0.6 * Math.sin(x * 0.093 + p.d * 7 + theta * 2));
      const alpha = clamp((p.under ? 0.55 : 0.93) * mix(0.16, 1, broken) * (0.72 + 0.28 * tide) * body);
      put(ax, ay, dx, dy, p.size, p.c[0], p.c[1], p.c[2], alpha * soft, p.key);
    }

    stones(put);

    for (const p of froth) {
      const tide = surge(t - 0.2, p.fx);
      if (!p.spray) {
        const wob = Math.sin(theta * 2 + p.phase * TAU);
        const x = p.fx + p.ox * spread + wob * 2.5;
        const y = p.fy + p.oy - tide * 5 * height + Math.sin(p.ox * 0.14 + theta) * 2.5;
        put(x, y, 7 + p.phase * 6, Math.sin(p.ox * 0.11 + theta) * 2.6, p.size, p.c[0], p.c[1], p.c[2], clamp((0.34 + 0.55 * tide) * body), p.key);
        continue;
      }
      if (impact) continue;
      let life = (t / LOOP) * p.rate + p.phase;
      life -= Math.floor(life);
      const alpha = clamp(Math.sin(Math.PI * life) * tide * foam * 0.9);
      if (alpha < 0.02) continue;
      const rise = p.rise * height * (0.35 + 0.65 * tide);
      const x = p.fx + p.ox + p.vx * life;
      const y = p.fy + p.oy - 4 * life * (1 - life) * rise;
      put(x, y, p.vx * 0.11, -(1 - 2 * life) * rise * 0.17, p.size, p.c[0], p.c[1], p.c[2], alpha, p.key);
    }
  }

  return { behind, near, stones };
}
