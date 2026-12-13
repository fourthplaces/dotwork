// Five tides: one painting and one recording, performed by five particle choreographies.
// studies(art, profile) takes the reference's raw 960x720 RGBA and extractTide's profile; its
// draw(t, controls, put) calls tide.js's put. Nothing of the picture is ever laid underneath:
// every mark is a seeded stroke with its own travel, and a frame depends only on t and controls.
import { tideField } from './field.js';

const W = 960, H = 720, TAU = Math.PI * 2, LIMIT = 109000;
const EDITIONS = ['Swell', 'Salt', 'Ribbons', 'Still', 'Constellation'];
const SKY = 0, SPLASH = 1, WAVE = 2, FORE = 3, SAND = 4, ROCK = 5;
const IVORY = [247, 234, 204];

const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (v) => {
  const k = clamp(v);
  return k * k * (3 - 2 * k);
};
const mix3 = (a, b, k) => [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
const frac = (v) => v - Math.floor(v);
const luma = (c) => c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
const foamy = (c) => luma(c) > 172 && c[0] - c[2] < 82;
// Fade in and out over one passage of a track.
const passage = (s, edge = 0.17) => smooth(Math.min(s, 1 - s) / edge);

const hash = (n, salt = 0) => {
  let h = Math.imul((n | 0) ^ 0x5bd1e995, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

// Piecewise-linear height of a contour at x.
const contour = (points) => (x) => {
  let i = 1;
  while (i < points.length - 1 && x > points[i][0]) i++;
  const [x0, y0] = points[i - 1], [x1, y1] = points[i];
  return mix(y0, y1, clamp((x - x0) / (x1 - x0)));
};
const crestY = contour([[0, 248], [100, 228], [200, 191], [300, 158], [430, 138], [540, 148], [620, 170], [685, 200], [730, 232], [820, 240], [880, 262], [960, 248]]);
const troughY = contour([[0, 385], [200, 366], [435, 337], [700, 326], [960, 318]]);
const beachY = (x) => 690 - x * 0.09;

const ROCKS = [
  [[0, 554], [27, 508], [79, 502], [105, 478], [162, 493], [192, 471], [228, 462], [278, 485], [296, 542], [351, 521], [391, 551], [385, 575], [214, 591], [75, 604], [0, 590]],
  [[610, 560], [649, 525], [684, 479], [755, 463], [789, 418], [862, 399], [920, 411], [960, 444], [960, 562], [776, 556], [651, 560]],
];

function inside(poly, x, y) {
  let hit = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

// Hand-drawn lines of travel, one set a region, in the direction the paint should move.
const GUIDES = [
  [ // sky: long rising diagonals
    [[0, 175], [150, 140], [290, 96]], [[40, 70], [190, 40], [330, 14]], [[300, 100], [470, 70], [640, 40]],
    [[640, 150], [790, 118], [960, 104]], [[610, 70], [760, 46], [960, 20]], [[680, 200], [820, 186], [960, 160]],
  ],
  [ // the thrown crest: up, over and down
    [[420, 165], [405, 112], [440, 62], [505, 45], [568, 66], [606, 112], [628, 165]],
    [[470, 165], [462, 118], [500, 88], [545, 98], [578, 135], [590, 180]],
  ],
  [ // the great wave: up the face, under the lip, round the curl
    [[0, 258], [110, 237], [220, 193], [330, 156], [430, 143], [540, 153], [630, 176], [685, 208], [692, 250], [655, 285]],
    [[0, 300], [130, 288], [250, 232], [360, 190], [470, 182], [560, 208], [612, 258], [590, 305], [535, 310]],
    [[0, 350], [140, 342], [270, 298], [380, 248], [465, 240], [520, 272], [505, 322]],
    [[180, 366], [330, 352], [435, 338], [560, 328], [720, 290], [850, 298], [960, 282]],
    [[700, 232], [780, 258], [870, 292], [960, 278]],
  ],
  [ // the smaller breaker and its run-out
    [[60, 446], [190, 425], [300, 386], [387, 368], [462, 386], [505, 424], [478, 448]],
    [[220, 436], [380, 420], [520, 446], [650, 468], [760, 455]],
    [[0, 420], [150, 445], [300, 466], [450, 490], [620, 525], [800, 540], [960, 535]],
    [[560, 370], [720, 385], [850, 360], [960, 345]],
  ],
  [[[0, 700], [320, 671], [640, 642], [960, 614]]],
];
// [travel in pixels, pixels a second] of one passage in each region.
const TRAVEL = [[56, 13], [64, 30], [96, 36], [78, 31], [22, 5], [0, 0]];

function analyse(art) {
  const pixel = (x, y) => {
    const i = (Math.round(clamp(y, 0, H - 1)) * W + Math.round(clamp(x, 0, W - 1))) * 4;
    return [art[i], art[i + 1], art[i + 2]];
  };
  const region = (x, y, c = pixel(x, y)) => {
    if (y > beachY(x)) return SAND;
    if (luma(c) < 172 && !(c[1] > c[0] + 6) && ROCKS.some((poly) => inside(poly, x, y))) return ROCK;
    if (y < crestY(x) - 5) return x > 310 && x < 660 && y > 28 && foamy(c) ? SPLASH : SKY;
    return y > troughY(x) ? FORE : WAVE;
  };

  // Direction grids: the hand guides, leaned toward the painting's own grain (structure tensor).
  const CELL = 8, NX = W / CELL + 1, NY = H / CELL + 1, SIZE = NX * NY;
  const xx = new Float32Array(SIZE), yy = new Float32Array(SIZE), xy = new Float32Array(SIZE);
  const grey = new Float32Array(W * H);
  for (let p = 0; p < W * H; p++) grey[p] = art[p * 4] * 0.3 + art[p * 4 + 1] * 0.59 + art[p * 4 + 2] * 0.11;
  for (let y = 2; y < H - 2; y += 2) {
    for (let x = 2; x < W - 2; x += 2) {
      const p = y * W + x;
      const gx = grey[p + 2] - grey[p - 2], gy = grey[p + 2 * W] - grey[p - 2 * W];
      const q = Math.round(y / CELL) * NX + Math.round(x / CELL);
      xx[q] += gx * gx; yy[q] += gy * gy; xy[q] += gx * gy;
    }
  }
  const soften = (grid) => {
    const from = grid.slice();
    for (let y = 0; y < NY; y++) {
      for (let x = 0; x < NX; x++) {
        let sum = 0, count = 0;
        for (let j = Math.max(0, y - 2); j <= Math.min(NY - 1, y + 2); j++) {
          for (let i = Math.max(0, x - 2); i <= Math.min(NX - 1, x + 2); i++, count++) sum += from[j * NX + i];
        }
        grid[y * NX + x] = sum / count;
      }
    }
  };
  [xx, yy, xy].forEach(soften);

  const fields = GUIDES.map((lines, group) => {
    const u = new Float32Array(SIZE), v = new Float32Array(SIZE);
    for (let q = 0; q < SIZE; q++) {
      const x = (q % NX) * CELL, y = Math.floor(q / NX) * CELL;
      let gx = 0, gy = 0;
      for (const line of lines) {
        for (let i = 1; i < line.length; i++) {
          const [ax, ay] = line[i - 1], ex = line[i][0] - ax, ey = line[i][1] - ay;
          const span = Math.hypot(ex, ey);
          const k = clamp(((x - ax) * ex + (y - ay) * ey) / (span * span));
          const d = (x - ax - ex * k) ** 2 + (y - ay - ey * k) ** 2 + 260;
          const weight = 1 / (d * d);
          gx += (ex / span) * weight; gy += (ey / span) * weight;
        }
      }
      let length = Math.hypot(gx, gy) || 1;
      gx /= length; gy /= length;
      const angle = 0.5 * Math.atan2(2 * xy[q], xx[q] - yy[q]) + Math.PI / 2;
      const coherence = Math.hypot(xx[q] - yy[q], 2 * xy[q]) / (xx[q] + yy[q] + 400);
      let tx = Math.cos(angle), ty = Math.sin(angle);
      if (tx * gx + ty * gy < 0) { tx = -tx; ty = -ty; }
      const lean = coherence * (group === SKY ? 0.55 : group === SAND ? 0.15 : 0.7);
      gx += tx * lean; gy += ty * lean;
      length = Math.hypot(gx, gy) || 1;
      u[q] = gx / length; v[q] = gy / length;
    }
    return { u, v };
  });

  const heading = (group, x, y) => {
    const { u, v } = fields[Math.min(group, SAND)];
    const fx = clamp(x / CELL, 0, NX - 1.001), fy = clamp(y / CELL, 0, NY - 1.001);
    const i = Math.floor(fx), j = Math.floor(fy), a = fx - i, b = fy - j, q = j * NX + i;
    const at = (g) => mix(mix(g[q], g[q + 1], a), mix(g[q + NX], g[q + NX + 1], a), b);
    const hx = at(u), hy = at(v), length = Math.hypot(hx, hy) || 1;
    return [hx / length, hy / length];
  };

  // A passage through (x, y) as a quadratic curve: [start, control, end].
  const track = (group, x, y, length) => {
    const walk = (sign) => {
      let px = x, py = y;
      for (let i = 0; i < 3; i++) {
        const [hx, hy] = heading(group, px, py);
        px += (hx * sign * length) / 6; py += (hy * sign * length) / 6;
      }
      return [px, py];
    };
    const a = walk(-1), b = walk(1);
    return [a[0], a[1], 2 * x - (a[0] + b[0]) / 2, 2 * y - (a[1] + b[1]) / 2, b[0], b[1]];
  };

  return { pixel, region, heading, track };
}

// A jittered grid over the whole picture: visit(x, y, rand) where rand(salt) is the seed's own.
function scatter(stepX, stepY, salt, visit) {
  for (let row = 0, y0 = -3; y0 < H + 4; y0 += stepY, row++) {
    for (let col = 0, x0 = -5 + (row % 2) * stepX * 0.5; x0 < W + 6; x0 += stepX, col++) {
      const n = salt + row * 1009 + col;
      const rand = (k) => hash(n, k);
      visit(clamp(x0 + (rand(1) - 0.5) * stepX * 0.95, 0, W - 1), clamp(y0 + (rand(2) - 0.5) * stepY * 0.95, 0, H - 1), rand);
    }
  }
}

// Paint order: sky to shore, rocks last, mixed within each so rows never shingle.
const order = (list) => list.sort((a, b) => a.group - b.group || a.key - b.key);

function seed(scene, x, y, rand, extra) {
  const c = scene.pixel(x, y), group = scene.region(x, y, c);
  const [travel, speed] = TRAVEL[group];
  const reach = travel * (0.65 + rand(3) * 0.7);
  // rocks stay grounded: a fixed, slanted facet with no travel
  const slant = -0.45 + (rand(15) - 0.5) * 0.9, ux = Math.cos(slant), uy = Math.sin(slant);
  return {
    x, y, c, group,
    foam: foamy(c),
    path: reach ? scene.track(group, x, y, reach) : [x - ux, y - uy, x, y, x + ux, y + uy],
    rate: reach ? (speed * (0.7 + rand(4) * 0.6)) / reach : 0,
    phase: reach ? rand(5) : 0.5,
    key: rand(6),
    ...extra,
  };
}

const tint = (c, rand, amount = 20) => {
  const v = (rand(7) - 0.5) * amount, warm = (rand(8) - 0.5) * amount * 0.6;
  return [c[0] + v + warm, c[1] + v, c[2] + v - warm].map((k) => clamp(k, 0, 255));
};

// Where a seed is now: along its passage, lifted and pushed by the recorded water.
const here = { x: 0, y: 0, tx: 1, ty: 0, s: 0, foam: 0, energy: 0 };
function ride(p, now, gain = 1) {
  const s = frac(p.phase + now.t * p.rate * now.motion), m = 1 - s;
  const q = p.path;
  let x = m * m * q[0] + 2 * m * s * q[2] + s * s * q[4];
  let y = m * m * q[1] + 2 * m * s * q[3] + s * s * q[5];
  here.tx = m * (q[2] - q[0]) + s * (q[4] - q[2]);
  here.ty = m * (q[3] - q[1]) + s * (q[5] - q[3]);
  const length = Math.hypot(here.tx, here.ty);
  if (length > 0.001) { here.tx /= length; here.ty /= length; } else { here.tx = 1; here.ty = -0.09; }
  now.water(p.x, p.y);
  // the sky and the rocks do not ride the swell
  const hold = p.group === ROCK ? 0 : p.group === SKY ? 0.08 : p.group === SAND ? 0.2 : 1;
  const push = hold * gain * now.motion;
  x += clamp(now.u * 0.11, -13, 13) * push;
  y += (clamp(now.v * 0.07, -8, 8) - now.lift * 7) * push;
  here.x = x; here.y = y; here.s = s;
  here.foam = now.foam * hold; here.energy = now.energy * hold;
  return here;
}

// ---- 0 Swell: long loaded brushstrokes sweeping the crests --------------------------------
function swell(scene) {
  const list = [];
  const lay = (stepX, stepY, salt, layer) => scatter(stepX, stepY, salt, (x, y, rand) => {
    const p = seed(scene, x, y, rand);
    const rock = p.group === ROCK, sky = p.group === SKY;
    let c = p.c;
    if (!p.foam && (p.group === WAVE || p.group === FORE)) {
      const pick = rand(9);
      c = pick < 0.14 ? mix3(c, [22, 66, 78], 0.55) : pick < 0.27 ? mix3(c, [82, 164, 138], 0.55) : c;
    }
    if (sky && rand(9) < 0.18) c = mix3(c, [255, 190, 118], 0.6);
    p.c = tint(c, rand, sky ? 18 : 24);
    p.size = rock ? 2.4 - layer * 0.8 : p.group === SAND ? 2.5 - layer * 0.8 : (layer ? 1.7 : 3) * (0.8 + rand(10) * 0.45);
    p.long = (rock ? 8 : p.group === SAND ? 12 : layer ? 24 : 20) * (0.65 + rand(11) * 0.7);
    p.opacity = layer ? 0.82 : 0.96;
    p.layer = layer;
    list.push(p);
  });
  lay(9.5, 5.8, 1000, 0);
  lay(13, 8.5, 300000, 1);
  list.sort((a, b) => a.layer - b.layer || a.group - b.group || a.key - b.key);
  return (now, put) => {
    for (const p of list) {
      const at = ride(p, now);
      const crest = p.foam ? at.energy * 0.45 : at.foam * 0.3 * (p.key < 0.4 ? 1 : 0);
      const k = clamp(crest * now.foamAmount);
      const curl = Math.sin(p.x * 0.021 + p.y * 0.017 - now.t * 1.3 * now.motion) * (p.group === SKY ? 1.2 : 2.4);
      // the underlayer never quite leaves, so the body of the water stays whole
      const fade = p.group === ROCK ? 1 : p.layer ? passage(at.s) : 0.35 + 0.65 * passage(at.s, 0.22);
      put(at.x, at.y + curl * (p.group === ROCK ? 0 : 1), at.tx * p.long, at.ty * p.long, p.size,
        mix(p.c[0], IVORY[0], k), mix(p.c[1], IVORY[1], k), mix(p.c[2], IVORY[2], k), p.opacity * fade, p.key);
    }
    spray(now, put, 1.8, 9, IVORY);
  };
}

// ---- 1 Salt: chalk clumps that crack, scatter and dissolve where the water breaks ---------
function salt(scene) {
  // A warm broken underpaint of broad travelling dabs holds the picture together.
  const under = [];
  scatter(10, 6.8, 450000, (x, y, rand) => {
    const p = seed(scene, x, y, rand);
    const warm = p.group === SKY ? [184, 128, 104] : p.group === ROCK || p.group === SAND ? [142, 92, 68] : [72, 112, 108];
    p.c = tint(mix3(p.c, warm, p.foam ? 0.08 : 0.18).map((v) => v * 0.93), rand, 14);
    p.long = (p.group === ROCK ? 10 : 17) * (0.75 + rand(11) * 0.5);
    p.size = (p.group === ROCK ? 3.6 : 4.3) * (0.85 + rand(10) * 0.3);
    under.push(p);
  });
  order(under);
  // Chalk: small grains gathered into clumps drawn out along the flow.
  const list = [];
  scatter(8.4, 7, 500000, (x, y, rand) => {
    const p = seed(scene, x, y, rand);
    const chalk = p.group === ROCK ? 0.03 : p.foam ? 0.35 : 0.07;
    p.c = tint(mix3(p.c.map((v) => clamp(v * 1.07, 0, 255)), IVORY, chalk), rand, 16);
    const count = p.foam ? 7 : p.group === SKY ? 3 : 5;
    p.breaking = p.foam && p.group !== SKY ? 1 : p.group === WAVE && y < crestY(x) + 45 ? 0.6 : 0;
    p.dabs = Array.from({ length: count }, (_, i) => {
      const r = (k) => hash(i, rand(k) * 1e9);
      return {
        along: (r(12) - 0.5) * 12,
        across: (r(13) - 0.5) * (r(17) + 0.2) * 6,
        size: (i ? 0.8 : 1.45) * (0.75 + r(14) * 0.6),
        angle: r(15) * TAU,
        lift: r(16),
        tone: 0.92 + r(18) * 0.16,
      };
    });
    list.push(p);
  });
  order(list);
  return (now, put) => {
    for (const p of under) {
      const at = ride(p, now, 0.85);
      const fade = p.group === ROCK ? 1 : 0.45 + 0.55 * passage(at.s, 0.22);
      put(at.x, at.y, at.tx * p.long, at.ty * p.long, p.size, p.c[0], p.c[1], p.c[2], 0.86 * fade, p.key);
    }
    for (const p of list) {
      const at = ride(p, now, 0.85);
      const fade = p.group === ROCK ? 1 : passage(at.s);
      const burst = clamp((p.breaking + at.foam * 0.8) * now.foamAmount * now.motion, 0, 1.3);
      const apart = burst * smooth((at.s - 0.25) / 0.75);
      const tx = p.group === ROCK ? 0.9 : at.tx, ty = p.group === ROCK ? -0.43 : at.ty;
      for (let i = 0; i < p.dabs.length; i++) {
        const d = p.dabs[i];
        const fling = apart * (4 + 13 * d.lift);
        const long = p.group === SAND ? 5 : i ? 2.8 : 4.6;
        put(at.x + tx * d.along - ty * d.across + Math.cos(d.angle) * fling,
          at.y + ty * d.along + tx * d.across + Math.sin(d.angle) * fling * 0.6 - apart * d.lift * 9 + apart * apart * 9,
          (tx + Math.cos(d.angle) * 0.18) * long, (ty + Math.sin(d.angle) * 0.18) * long,
          d.size * (1 - 0.35 * apart), p.c[0] * d.tone, p.c[1] * d.tone, p.c[2] * d.tone,
          fade * (i ? 0.8 : 0.9) * (1 - 0.5 * apart * d.lift), frac(p.key + i * 0.213));
      }
    }
    spray(now, put, 1.15, 4, IVORY, 0.8);
  };
}

// ---- 2 Ribbons: evenly spaced streams of gold, turquoise and ivory over Prussian blue -----
function ribbons(scene) {
  const STEP = 5, BIN = 4.5, DRAW = 6, ROOM = 82000, NX = Math.ceil(W / BIN) + 1;
  const taken = new Int32Array(NX * (Math.ceil(H / BIN) + 1));
  const bin = (x, y) => Math.floor(y / BIN) * NX + Math.floor(x / BIN);
  const family = (g) => (g === SKY || g === SPLASH ? 0 : g === SAND ? 2 : 1);
  const free = (x, y, id) => {
    for (let j = -1; j <= 1; j++) {
      for (let i = -1; i <= 1; i++) {
        const owner = taken[bin(clamp(x + i * BIN, 0, W), clamp(y + j * BIN, 0, H))];
        if (owner && owner !== id) return false;
      }
    }
    return true;
  };
  const starts = [];
  scatter(22, 13, 700000, (x, y, rand) => starts.push({ x, y, key: rand(6), phase: rand(5) }));
  starts.sort((a, b) => a.key - b.key);
  const list = [];
  for (const start of starts) {
    const group = scene.region(start.x, start.y);
    if (group === ROCK || !free(start.x, start.y, 0)) continue;
    const id = list.length + 1;
    const walk = (sign) => {
      const points = [];
      let { x, y } = start;
      let g = group;
      for (let i = 0; i < 24 + start.phase * 22; i++) {
        const [hx, hy] = scene.heading(g, x, y);
        x += hx * STEP * sign; y += hy * STEP * sign;
        if (x < -4 || x > W + 4 || y < 0 || y > H) break;
        const next = scene.region(x, y);
        if (next === ROCK || family(next) !== family(group) || !free(x, y, id)) break;
        g = next;
        points.push([x, y]);
      }
      return points;
    };
    const points = [...walk(-1).reverse(), [start.x, start.y], ...walk(1)];
    if (points.length < 9) continue;
    for (const [x, y] of points) taken[bin(clamp(x, 0, W), clamp(y, 0, H))] = id;
    const pick = hash(id, 41);
    const base = group === SAND ? (pick < 0.7 ? [226, 155, 62] : [244, 196, 104])
      : family(group) === 0 ? (pick < 0.55 ? [236, 150, 52] : pick < 0.85 ? [250, 196, 88] : [214, 94, 58])
        : pick < 0.42 ? [32, 166, 164] : pick < 0.68 ? [78, 204, 188] : pick < 0.86 ? [22, 112, 138] : [236, 178, 74];
    const raw = points.map(([x, y]) => ((foamy(scene.pixel(x, y)) && family(group) !== 0) || group === SPLASH ? IVORY : base));
    // blurred along the path, so a colour turns into the next and never switches
    const colors = raw.map((_, i) => {
      const near = raw.slice(Math.max(0, i - 3), i + 4);
      return [0, 1, 2].map((k) => near.reduce((sum, c) => sum + c[k], 0) / near.length);
    });
    list.push({
      group, points, colors, key: start.key, phase: start.phase,
      x: start.x, y: start.y,
      speed: (group === SAND ? 5 : family(group) ? 30 : 15) * (0.8 + pick * 0.45),
      weight: 0.75 + hash(id, 43) * 0.55,
      // the water carries the most strands; the sky stays quiet
      strands: family(group) === 0 ? 2 : hash(id, 42) < 0.3 ? 7 : 5,
    });
  }
  order(list);
  // Thin evenly until the streams leave room for the stones and spray.
  const cost = (p) => Math.round(((p.points.length - 1) * STEP) / DRAW) * p.strands;
  let total = list.reduce((sum, p) => sum + cost(p), 0);
  for (let pass = 0; total > ROOM && pass < 12; pass++) {
    for (let i = pass % 3; i < list.length && total > ROOM; i += 3) {
      const p = list[i];
      if (p.strands <= 2) continue;
      total -= cost(p);
      p.strands--;
      total += cost(p);
    }
  }

  // Rocks are not streams: a few grounded ochre flakes hold their place.
  const stones = [];
  scatter(8, 7, 800000, (x, y, rand) => {
    const c = scene.pixel(x, y);
    if (scene.region(x, y, c) !== ROCK) return;
    stones.push({ x, y, c: tint(mix3(c, [190, 112, 46], 0.3), rand), key: rand(6), angle: -0.5 + rand(9) * 0.4 });
  });
  const ground = [];
  scatter(27, 14, 850000, (x, y, rand) => ground.push({ x, y, key: rand(6), c: tint([13, 36, 72], rand, 8) }));

  return (now, put) => {
    for (const p of ground) {
      const drift = Math.sin(now.t * 0.32 * now.motion + p.key * TAU) * 7;
      put(p.x + drift, p.y, 34, -5, 4.6, p.c[0], p.c[1], p.c[2], 0.5, p.key);
    }
    for (const p of list) {
      const n = p.points.length, span = (n - 1) * STEP;
      const moved = now.t * p.speed * now.motion;
      now.water(p.x, p.y);
      const lift = p.group === WAVE || p.group === FORE ? now.lift * 6 : 0;
      const half = (p.strands - 1) / 2;
      const marks = Math.round(span / DRAW), gap = span / marks;
      const air = family(p.group) === 0;
      for (let k = 0; k < marks; k++) {
        const arc = (k * gap + moved) % span;
        const i = Math.min(n - 2, Math.floor(arc / STEP)), f = arc / STEP - i;
        const [ax, ay] = p.points[i], [bx, by] = p.points[i + 1];
        const tx = (bx - ax) / STEP, ty = (by - ay) / STEP;
        const ends = smooth(Math.min(arc, span - arc) / 34);
        // gaps travel with the paint
        const dash = smooth(1 + 1.4 * Math.sin((k * gap * TAU) / 138 + p.phase * TAU));
        const alpha = ends * dash;
        if (alpha < 0.02) continue;
        const wave = Math.sin(arc * 0.034 - now.t * 1.5 * now.motion + p.phase * TAU) * 3.2 * now.motion;
        const c = p.colors[i], d = p.colors[i + 1];
        const r = mix(c[0], d[0], f), g = mix(c[1], d[1], f), b = mix(c[2], d[2], f);
        const swelling = p.weight * (0.8 + 0.35 * Math.sin(arc * 0.052 + p.key * TAU));
        for (let s = 0; s < p.strands; s++) {
          const braid = Math.sin(arc * 0.06 - now.t * 1.1 * now.motion + s * 1.7 + p.phase * TAU) * 0.9;
          const off = (s - half) * 2 * (0.3 + 0.7 * ends * dash) + braid + wave;
          const main = s === Math.floor(half);
          const glint = main ? 1.16 : 0.96 - 0.06 * Math.abs(s - half);
          put(mix(ax, bx, f) - ty * off, mix(ay, by, f) + tx * off - lift, tx * 10.5, ty * 10.5,
            (main ? 1 : 0.65) * swelling * (air ? 0.8 : 1), r * glint, g * glint, b * glint,
            alpha * (air ? 0.5 : 0.94), frac(p.key + s * 0.31));
        }
      }
    }
    for (const p of stones) put(p.x, p.y, Math.cos(p.angle) * 7, Math.sin(p.angle) * 7, 1.7, p.c[0], p.c[1], p.c[2], 0.92, p.key);
    spray(now, put, 1.7, 7, IVORY);
  };
}

// ---- 3 Still: a misted dusk of sage and dusty rose, long level reflections ----------------
function still(scene) {
  const list = [];
  const muted = (p, rand) => {
    const l = clamp((luma(p.c) - 40) / 200);
    let c;
    if (p.foam && p.group !== SKY) c = [196, 185, 177];
    else if (p.group === SKY) c = mix3([137, 117, 140], [193, 146, 143], smooth(p.y / 210));
    else if (p.group === SAND) c = mix3([140, 111, 116], [171, 137, 126], l);
    else if (p.group === ROCK) c = mix3([72, 68, 80], [132, 102, 100], l);
    else c = mix3([75, 98, 101], [146, 163, 147], l);
    // a soft column of rose light lying on the water
    if (p.group !== SKY && p.group !== ROCK) c = mix3(c, [190, 144, 143], 0.3 * smooth(1 - Math.abs(p.x - 520) / 250) * smooth(Math.sin(p.y * 0.12 + p.x * 0.006)));
    return tint(c, rand, 9);
  };
  const lay = (stepX, stepY, salt, layer) => scatter(stepX, stepY, salt, (x, y, rand) => {
    const p = seed(scene, x, y, rand);
    p.c = muted(p, rand);
    p.layer = layer;
    p.size = (layer ? 1.5 : 4.3) * (0.85 + rand(10) * 0.3);
    p.long = p.group === ROCK ? 9 : (layer ? 26 : 34) * (0.7 + rand(11) * 0.6);
    list.push(p);
  });
  lay(17, 7.2, 900000, 0);
  lay(25, 12, 960000, 1);
  list.sort((a, b) => a.layer - b.layer || a.group - b.group || a.key - b.key);
  const motes = Array.from({ length: 260 }, (_, i) => ({
    x: hash(i, 51) * W, y: 20 + hash(i, 52) * 300, phase: hash(i, 53), size: 0.6 + hash(i, 54) * 1.1,
  }));
  return (now, put) => {
    for (const p of list) {
      const a = TAU * p.phase + now.t * 0.42 * now.motion;
      now.water(p.x, p.y);
      const water = p.group === WAVE || p.group === FORE || p.group === SPLASH ? 1 : 0;
      const slope = p.group === ROCK ? -0.25 : p.group === SKY ? -0.025 : 0;
      put(p.x + Math.sin(a) * (p.group === ROCK ? 0 : 9) * now.motion, p.y - now.lift * 2 * water * now.motion + Math.cos(a + p.x * 0.01) * 1.3 * water,
        p.long, p.long * slope, p.size, p.c[0], p.c[1], p.c[2],
        (p.layer ? 0.45 + 0.3 * Math.sin(a * 0.7 + p.y * 0.08) : 0.93), p.key);
    }
    for (const m of motes) {
      const s = frac(m.phase + now.t * 0.055 * now.motion);
      put(m.x + s * 46, m.y - s * 12, 3, -0.6, m.size, 214, 190, 184, 0.5 * passage(s), m.phase);
    }
    spray(now, put, 0.9, 3, [202, 192, 188], 0.45);
  };
}

// ---- 4 Constellation: separate points of light, travelling in little flocks ---------------
function constellation(scene) {
  const flocks = new Map();
  const flock = (x, y, group) => {
    const i = Math.floor(x / 38), j = Math.floor((y + (i % 2) * 17) / 34);
    const id = (j * 64 + i) * 8 + group;
    if (!flocks.has(id)) {
      const rand = (k) => hash(id, k + 60);
      const cx = i * 38 + 19, cy = j * 34 + 17 - (i % 2) * 17;
      const [travel, speed] = TRAVEL[group];
      flocks.set(id, {
        x: cx, y: cy,
        rate:travel ? (speed * (0.55 + rand(4) * 0.4)) / (travel * 0.8) : 0, phase: rand(5),
      });
    }
    return flocks.get(id);
  };
  const list = [];
  scatter(3.8, 3.8, 1100000, (x, y, rand) => {
    const art = scene.pixel(x, y), group = scene.region(x, y, art), foam = foamy(art) && group !== SKY;
    const rim = group !== SKY && Math.abs(y - crestY(x)) < 13;
    const density = rim || foam ? 0.9 : [0.2, 0.9, 0.58, 0.46, 0.27, 0.55][group];
    if (rand(9) > density) return;
    const pick = rand(10);
    let c;
    if (foam || group === SPLASH || (rim && pick < 0.6)) c = pick < 0.82 ? [255, 241, 210] : [150, 232, 232];
    else if (group === SKY) c = pick < 0.5 ? [222, 142, 62] : pick < 0.85 ? [240, 184, 82] : [206, 92, 70];
    else if (group === SAND) c = pick < 0.6 ? [196, 140, 66] : [233, 183, 102];
    else if (group === ROCK) c = pick < 0.6 ? [156, 92, 48] : [112, 70, 72];
    else c = luma(art) > 110 || pick < 0.18 ? [118, 226, 218] : pick < 0.6 ? [38, 172, 182] : [46, 112, 160];
    // water keeps some of the painting's light and shade, so the wave's form reads
    if (!foam && (group === WAVE || group === FORE)) c = mix3(c, art.map((v) => Math.min(255, v * 1.15)), 0.35);
    const big = rand(11), home = flock(x, y, group);
    const [travel] = TRAVEL[group];
    list.push({
      x, y, group, home, c: tint(c, rand, 18), key: rand(6),
      size: big > 0.96 ? 1.65 : 0.52 + big * (foam ? 0.82 : 0.58),
      // each point flows on its own line; neighbours stay nearly in step
      path: travel ? scene.track(group, x, y, travel * 0.8) : [x, y, x, y, x, y],
      rate: home.rate,
      phase: travel ? frac(home.phase * 0.35 + x * 0.004 + y * 0.009 + rand(12) * 0.35) : 0.5,
    });
  });
  order(list);
  return (now, put) => {
    for (const p of list) {
      const at = ride(p, now, 0.8);
      const fade = p.group === ROCK ? 1 : passage(at.s, 0.14);
      // a breaking flock opens out from its centre
      const open = p.group === SKY || p.group === ROCK ? 0 : at.energy * smooth(at.s) * 0.3 * now.foamAmount * now.motion;
      put(at.x + (p.x - p.home.x) * open, at.y + (p.y - p.home.y) * open, 0.5, 0, p.size, p.c[0], p.c[1], p.c[2], fade, p.key);
    }
    spray(now, put, 0.85, 0.5, IVORY);
  };
}

// The recording's airborne water, as strokes of the edition's own length and colour.
function spray(now, put, size, long, c, strength = 1) {
  let count = 0;
  now.field.spray(now.t, (x, y, vx, vy, alpha, key) => {
    if (count++ >= 9000) return;
    const speed = Math.hypot(vx, vy) || 1, length = long * clamp(speed / 60, 0.4, 1.5);
    put(x, y, (vx / speed) * length, (vy / speed) * length, size * (0.6 + key * 0.8), c[0], c[1], c[2], clamp(alpha * strength * now.foamAmount), key);
  });
}

// Crest paint that comes loose, tumbles and falls, then forms again above.
function tumblers(scene) {
  const list = [];
  scatter(7, 6, 1300000, (x, y, rand) => {
    const c = scene.pixel(x, y);
    const group = scene.region(x, y, c);
    if (group !== SPLASH && !(group === WAVE && foamy(c) && y < crestY(x) + 26 && rand(9) < 0.3)) return;
    list.push({
      x, y, c: tint(mix3(c, IVORY, 0.3), rand), phase: rand(5), key: rand(6),
      period: 2.1 + rand(4) * 1.7, vx: -8 + rand(10) * 44, vy: -34 + rand(11) * 28, spin: (rand(12) - 0.5) * 7,
    });
  });
  // [stroke length, size, opacity] in each edition
  const DRESS = [[10, 1.9, 0.95], [4, 1.1, 0.82], [8, 0.8, 0.95], [12, 1.2, 0.35], [0.5, 0.95, 0.95]];
  return (now, put, edition) => {
    const [long, size, opacity] = DRESS[edition];
    const calm = edition === 3 ? 0.25 : 1;
    for (let i = 0; i < list.length; i += edition === 4 || edition === 3 ? 3 : 1) {
      const p = list[i];
      const s = frac(p.phase + (now.t * now.motion) / p.period), age = s * p.period;
      const angle = p.key * TAU + p.spin * age * calm;
      put(p.x + p.vx * age * calm, p.y + (p.vy * age + 23 * age * age) * calm, Math.cos(angle) * long, Math.sin(angle) * long,
        size * (0.65 + p.key * 0.7), p.c[0], p.c[1], p.c[2], clamp(opacity * passage(s, 0.2) * now.foamAmount), p.key);
    }
  };
}

// The recorded water read on a coarse grid once a frame, then blended: smooth and cheap.
function water(field) {
  const CELL = 24, NX = W / CELL + 1, NY = H / CELL + 1;
  const names = ['u', 'v', 'lift', 'foam', 'energy'];
  const grids = names.map(() => new Float32Array(NX * NY));
  const out = { u: 0, v: 0, lift: 0, foam: 0, energy: 0 };
  const now = { field, t: -1, motion: 1, foamAmount: 1 };
  let filled = null;
  now.at = (t) => {
    now.t = t;
    if (filled === t) return;
    filled = t;
    for (let j = 0, q = 0; j < NY; j++) {
      for (let i = 0; i < NX; i++, q++) {
        field.sample(i * CELL, j * CELL, t, out);
        for (let k = 0; k < names.length; k++) grids[k][q] = Number.isFinite(out[names[k]]) ? out[names[k]] : 0;
      }
    }
  };
  // sets now.u, v, lift, foam, energy for a place
  now.water = (x, y) => {
    const fx = clamp(x / CELL, 0, NX - 1.001), fy = clamp(y / CELL, 0, NY - 1.001);
    const i = Math.floor(fx), j = Math.floor(fy), a = fx - i, b = fy - j, q = j * NX + i;
    for (let k = 0; k < names.length; k++) {
      const g = grids[k];
      now[names[k]] = mix(mix(g[q], g[q + 1], a), mix(g[q + NX], g[q + NX + 1], a), b);
    }
  };
  return now;
}

export function studies(art, profile) {
  const scene = analyse(art);
  const now = water(tideField(profile));
  const builders = [swell, salt, ribbons, still, constellation];
  const built = [];
  let falling = null;

  const read = (value, fallback, lo, hi) => {
    const v = Number(value ?? fallback);
    return clamp(Number.isFinite(v) ? v : fallback, lo, hi);
  };

  function draw(t, controls = {}, put) {
    const edition = Math.round(read(controls.edition, 0, 0, 4));
    now.foamAmount = read(controls.foam, 1, 0.3, 1.4);
    now.motion = read(controls.motion, 1, 0, 1.6);
    now.at(read(t, 0, 0, 12));
    built[edition] ||= builders[edition](scene);
    falling ||= tumblers(scene);
    let marks = 0;
    // every mark, grounded ones too, breathes by less than a pixel
    const breath = now.t * now.motion;
    const counted = (x, y, dx, dy, size, r, g, b, opacity, key) => {
      if (marks++ >= LIMIT) return;
      put(x + Math.sin(breath * 2.1 + key * 97) * 0.35, y + Math.cos(breath * 1.7 + key * 61) * 0.35,
        dx, dy, size, r, g, b, opacity, key);
    };
    built[edition](now, counted);
    falling(now, counted, edition);
  }

  return { ocean: true, full: true, editions: EDITIONS.slice(), draw };
}
