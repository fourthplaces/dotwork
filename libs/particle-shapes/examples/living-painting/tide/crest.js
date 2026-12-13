// Crest: many parallel J-hook flows, one rising wave, painted as travelling strokes.
//   crest(art, profile) -> the `full` impact tide.js takes, { full, ocean, orbit, editions, draw }
// controls: edition 0 Paths, 1 Sunset, 2 Crest; motion 0..1.6; foam 0.3..1.4; angle -38..38 degrees.
// Every mark is a pure function of t and the controls, so any time can be sought.
import { cove } from './cove.js';
import { crestPath, projectCrest } from './crest-path.js';
import { tideField } from './field.js';

const WIDE = 960, HIGH = 720, LOOP = 12, TAU = Math.PI * 2;
const TAIL = 0.3; // how far before q = 0 a flow starts, down in the dark water
const STEPS = 96; // sea samples over the loop
const CAPACITY = 48000, STRIDE = 10, BUCKETS = 80, NEAR = 850, DEEP = 14;

// [x, z, height, roll, density, hook]
const WAVE = [
  // the main ridge and its shoulders
  [150, 58, 368, 46, 1, 1], [105, 128, 355, 50, 0.75, 1], [188, 24, 332, 43, 0.9, 0], [232, 100, 302, 41, 0.7, 1],
  [62, 36, 304, 40, 0.8, 0], [290, 12, 242, 35, 0.65, 1], [350, 84, 186, 28, 0.5, 0], [12, 112, 262, 37, 0.6, 1],
  [-58, 56, 202, 31, 0.55, 0],
  // distant banks
  [-125, 300, 196, 29, 0.35, 1], [-5, 372, 166, 24, 0.28, 0], [292, 284, 180, 27, 0.35, 0], [405, 340, 122, 20, 0.25, 1],
  [-270, 345, 132, 21, 0.25, 0],
  // near banks
  [-172, -72, 172, 28, 0.55, 1], [-278, -24, 128, 23, 0.45, 0], [-355, -112, 98, 18, 0.4, 1], [-58, -135, 112, 20, 0.4, 0],
  [125, -125, 82, 16, 0.3, 0], [382, -62, 108, 19, 0.4, 0],
];
// The bare gestures, kept well apart: [x, z, height, roll].
const PATHS = [
  [-345, -70, 135, 23], [-290, 270, 145, 22], [-232, 85, 202, 30], [-150, -120, 100, 18], [-88, 25, 272, 37],
  [-12, 250, 190, 28], [42, -55, 318, 42], [145, 105, 365, 46], [180, -135, 112, 20], [272, 20, 285, 39],
  [318, 225, 192, 28], [388, -55, 140, 24],
];
// Colour along a flow: [s, r, g, b].
const RAMP = [
  [-TAIL, 14, 40, 96], [0, 20, 62, 142], [0.2, 18, 94, 164], [0.38, 14, 146, 166], [0.52, 66, 188, 180],
  [0.63, 154, 222, 202], [0.72, 255, 255, 255], [1, 255, 255, 255],
];
const OCHRE = [226, 174, 96];

const clamp = (v, a = 0, b = 1) => (v > a ? (v < b ? v : b) : a);
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (a, b, v) => {
  const k = clamp((v - a) / (b - a));
  return k * k * (3 - 2 * k);
};
const frac = (v) => v - Math.floor(v);
const hash = (n, salt = 0) => {
  let h = Math.imul((n | 0) ^ 0x5bd1e995, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

export function crest(art, profile) {
  const { behind, near } = cove(art);
  const field = tideField(profile);

  // ---- what the sea does under each flow ----------------------------------
  // lift: a smoothed rise against the average; run: seconds travelled, faster where the sea is busy.
  const gestures = (list) => list.map(([x, z, height, roll, density = 1, hook = 0], i) => {
    const raw = new Float32Array(STEPS + 1);
    const at = 480 + x - 0.22 * z, out = {};
    for (let k = 0; k <= STEPS; k++) {
      for (const y of [290, 360, 435]) {
        field.sample(at, y, (k / STEPS) * LOOP, out);
        raw[k] += (out.energy + out.lift / 3 + Math.abs(out.v) / 700) / 3;
      }
    }
    return { x, z, height, roll, density, hook, id: i, raw, lift: new Float32Array(STEPS + 1), run: new Float32Array(STEPS + 1) };
  });
  const wave = gestures(WAVE), bare = gestures(PATHS);
  const all = [...wave, ...bare];
  const mean = all.reduce((s, g) => s + g.raw.reduce((a, b) => a + b, 0), 0) / (all.length * (STEPS + 1));
  for (const g of all) {
    for (let k = 0; k <= STEPS; k++) {
      let sum = 0;
      for (let d = -7; d <= 7; d++) sum += g.raw[clamp(k + d, 0, STEPS)] * (8 - Math.abs(d));
      g.lift[k] = clamp((sum / 64 - mean) * 1.6, -0.5, 0.7);
      if (k) g.run[k] = g.run[k - 1] + (LOOP / STEPS) * clamp(1 + 0.6 * (g.lift[k] + g.lift[k - 1]), 0.7, 1.6);
    }
  }
  const at = (a, t) => {
    const u = (clamp(t, 0, LOOP) / LOOP) * STEPS, i = Math.min(STEPS - 1, Math.floor(u));
    return mix(a[i], a[i + 1], u - i);
  };

  // ---- particles ----------------------------------------------------------
  // A lane is one thread of a flow: its own offset and pace, shared by the strokes on it.
  function lanes(list, sparse) {
    const made = [];
    let id = sparse ? 9000 : 0;
    const add = (g, kind, count, spread) => {
      const n = id++;
      const lane = {
        g, kind,
        x: (hash(n, 1) - 0.5) * 34 * spread,
        y: 0,
        z: (hash(n, 2) - 0.5) * 48 * spread,
        height: 1 + (hash(n, 3) - 0.62) * 0.17 * spread,
        roll: 1 + (hash(n, 4) - 0.5) * 0.62 * spread,
        period: 4 + hash(n, 5) * 3,
        ochre: hash(n, 6) < 0.11,
        shade: 0.8 + hash(n, 7) * 0.34,
        parts: [],
      };
      const phase = hash(n, 8);
      for (let i = 0; i < count; i++) {
        const p = n * 64 + i;
        const long = hash(p, 11);
        const hooked = kind === 'hook';
        const dot = kind === 'spray';
        lane.parts.push({
          phase: frac(phase + (i + (hash(p, 12) - 0.5) * 0.8) / count),
          segments: dot ? 1 : sparse ? 3 : hooked ? 5 : long < 0.22 ? 6 : long < 0.66 ? 3 : 1,
          size: dot ? 0.8 + hash(p, 13) * 1.1 : sparse ? 1.7 + hash(p, 13) * 0.9 : hooked ? 2 + hash(p, 13) : 1.25 + Math.pow(hash(p, 13), 2) * 2.1,
          // most body strokes die before the lip closes, leaving air inside the hooks
          end: sparse || hooked || dot ? 1 : 0.76 + Math.pow(hash(p, 14), 2.2) * 0.24,
          jx: hash(p, 15) - 0.5, jy: hash(p, 16) - 0.5, jz: hash(p, 17) - 0.5,
          tint: (hash(p, 18) - 0.5) * 24,
          key: hash(p, 19),
        });
      }
      made.push(lane);
    };
    for (const g of list) {
      if (sparse) {
        add(g, 'hook', 5, 0.05);
        add(g, 'body', 3, 0.5);
        continue;
      }
      const count = Math.round(5 + g.density * 17);
      for (let i = 0; i < count; i++) add(g, 'body', Math.round(9 + g.density * 13), 1);
      if (g.hook) {
        add(g, 'hook', 19, 0.08);
        add(g, 'hook', 11, 0.25);
      }
      add(g, 'spray', Math.round(18 + g.density * (g.hook ? 80 : 34)), 0.75);
    }
    return made;
  }
  const full = lanes(wave, false), sparse = lanes(bare, true);

  // ---- the frame's marks, sorted far to near ------------------------------
  const marks = new Float32Array(CAPACITY * STRIDE), next = new Int32Array(CAPACITY);
  const head = new Int32Array(BUCKETS), tail = new Int32Array(BUCKETS);
  let count = 0, angle = 0;
  const path = {}, screen = {};
  const a = { x: 0, y: 0, depth: 0, scale: 1 }, b = { x: 0, y: 0, depth: 0, scale: 1 };

  function project(x, y, z, out) {
    projectCrest(x, y, z, angle, screen);
    out.x = screen.x; out.y = screen.y; out.depth = screen.depth; out.scale = screen.scale;
  }

  function mark(x, y, dx, dy, depth, size, r, g, bl, alpha, key) {
    if (count >= CAPACITY || !(alpha > 0.012)) return;
    const o = count * STRIDE;
    marks[o] = x; marks[o + 1] = y; marks[o + 2] = dx; marks[o + 3] = dy; marks[o + 4] = size;
    marks[o + 5] = r; marks[o + 6] = g; marks[o + 7] = bl; marks[o + 8] = alpha; marks[o + 9] = key;
    const k = Math.floor(clamp((depth - NEAR) / DEEP, 0, BUCKETS - 1));
    next[count] = -1;
    if (head[k] < 0) head[k] = count;
    else next[tail[k]] = count;
    tail[k] = count++;
  }

  function flush(put) {
    for (let k = BUCKETS - 1; k >= 0; k--) {
      for (let i = head[k]; i >= 0; i = next[i]) {
        const o = i * STRIDE;
        put(marks[o], marks[o + 1], marks[o + 2], marks[o + 3], marks[o + 4], marks[o + 5], marks[o + 6], marks[o + 7], marks[o + 8], marks[o + 9]);
      }
    }
  }

  // A particle's place at s along its lane; answers the path's own alpha there.
  function place(lane, p, s, height, roll, out) {
    let x, y, z, alpha = 1;
    const g = lane.g;
    if (s < 0) {
      // the run-in: it sweeps from the right through a shallow trough into the rise
      const u = -s / TAIL;
      x = g.x + lane.x + u * (120 + g.height * 0.45);
      y = -u * (2 - u) * (20 + g.height * 0.13);
      z = g.z + lane.z + Math.sin(u * 2.4 + g.id) * u * 34;
    } else {
      crestPath(g.x + lane.x, g.z + lane.z, height, roll, Math.min(1, s), path);
      x = path.x; y = path.y; z = path.z;
      if (s > 0.5) alpha = mix(1, clamp(path.alpha), smooth(0.5, 0.7, s));
    }
    // threads part toward the lip, and the finest fall away from it
    const apart = smooth(0.55, 1, s), drop = smooth(0.8, 1, s);
    const wide = lane.kind === 'spray' ? 66 : lane.kind === 'hook' ? 5 : 20;
    x += p.jx * (5 + apart * wide);
    y += p.jy * (4 + apart * wide * 0.8) - drop * (p.jz + 0.5) * wide * 0.45;
    z += p.jz * (8 + apart * wide);
    project(x, y, z, out);
    return alpha;
  }

  function flows(list, t, motion, foam, paths) {
    for (const lane of list) {
      const g = lane.g;
      const lift = at(g.lift, t) * Math.min(1, motion);
      const height = g.height * lane.height * (1 + 0.075 * lift);
      const roll = g.roll * lane.roll * (1 + 0.22 * lift);
      const travel = (at(g.run, t) * motion) / lane.period;
      const spray = lane.kind === 'spray', hook = lane.kind === 'hook';
      for (const p of lane.parts) {
        const phase = frac(p.phase + travel);
        // spray lives only about the lip
        const s = spray ? 0.64 + phase * 0.36 : -TAIL + phase * (p.end + TAIL);
        const from = spray ? 0.64 : -TAIL;
        let alpha = smooth(from, from + 0.13, s) * (1 - smooth(p.end - (spray ? 0.2 : 0.13), p.end, s));
        if (spray) alpha *= clamp(foam * 0.82);
        if (alpha <= 0.012) continue;
        // colour at the stroke's head
        let i = 1;
        while (i < RAMP.length - 1 && s > RAMP[i][0]) i++;
        const lo = RAMP[i - 1], hi = RAMP[i];
        const k = clamp((s - lo[0]) / (hi[0] - lo[0]));
        const white = spray ? 1 : smooth(0.6, 0.72, s);
        const shade = mix(lane.shade, 1, white);
        const warm = lane.ochre ? smooth(0.04, 0.24, s) * (1 - smooth(0.46, 0.64, s)) * 0.85 : 0;
        const tint = p.tint * (1 - white);
        const colour = (c) => clamp(mix(mix(mix(lo[c], hi[c], k) * shade, OCHRE[c - 1], warm), 255, white) + tint, 0, 255);
        const r = colour(1), green = colour(2), blue = colour(3);
        // quiet in the water, bright up the face; the lip is held back but for the hooks
        let strength = mix(0.42, 0.95, smooth(-0.12, 0.3, s));
        if (lane.kind === 'body') strength *= 1 - 0.3 * smooth(0.74, 0.9, s);
        if (white > 0.5 && !spray) strength *= clamp(0.55 + foam * 0.5, 0, 1.15);
        alpha *= strength * (1 + 0.2 * lift);
        const step = spray ? 0.008 : hook || paths ? 0.024 : 0.029;
        let path1 = place(lane, p, s, height, roll, a);
        for (let n = 0; n < p.segments; n++) {
          const back = s - (n + 1) * step;
          if (back < -TAIL) break;
          const path0 = place(lane, p, back, height, roll, b);
          const taper = 1 - (0.62 * n) / p.segments;
          let dx = (a.x - b.x) * 1.12, dy = (a.y - b.y) * 1.12;
          if (spray) {
            // a dab, or a short fleck along the way it flies
            const long = p.key < 0.55 ? 0.3 : 1.2;
            dx *= long; dy *= long;
          }
          mark((a.x + b.x) / 2, (a.y + b.y) / 2, dx, dy, a.depth, p.size * a.scale * taper, r, green, blue,
            alpha * path1 * taper, p.key);
          a.x = b.x; a.y = b.y; a.depth = b.depth; a.scale = b.scale;
          path1 = path0;
        }
      }
    }
  }

  // ---- the water the flows come out of ------------------------------------
  const streams = [];
  for (let i = 0; i < 2600; i++) {
    const lane = i % 26;
    streams.push({
      z: -175 + lane * 22 + (hash(lane, 61) - 0.5) * 18 + (hash(i, 62) - 0.5) * 16,
      phase: hash(i, 63),
      period: 8 + hash(lane, 64) * 5,
      y: -12 - hash(lane, 65) * 42 + (hash(i, 66) - 0.5) * 8,
      bend: hash(lane, 67) * TAU,
      size: 1 + Math.pow(hash(i, 68), 2) * 2,
      c: hash(i, 69) < 0.09 ? [36, 140, 156] : hash(i, 69) < 0.55 ? [20, 64, 132] : [14, 42, 98],
      key: hash(i, 70),
    });
  }

  const swell = (x, p, t) => p.y + 17 * Math.sin(x * 0.011 + p.bend) + 6 * Math.sin(x * 0.027 - p.bend + (TAU * t) / LOOP);

  function water(t, motion, soft) {
    for (const p of streams) {
      const q = frac(p.phase + (t * motion) / p.period);
      const alpha = smooth(0, 0.14, q) * (1 - smooth(0.84, 1, q)) * soft;
      if (alpha <= 0.012) continue;
      const x = 590 - q * 1120;
      project(x + 13, swell(x + 13, p, t), p.z, b);
      project(x - 13, swell(x - 13, p, t), p.z, a);
      mark((a.x + b.x) / 2, (a.y + b.y) / 2, a.x - b.x, a.y - b.y, a.depth, p.size * a.scale, p.c[0], p.c[1], p.c[2], alpha * 0.72, p.key);
    }
  }

  // Level strokes low in the night picture, so the wave has water under it.
  function wash(t, put) {
    for (let i = 0; i < 2400; i++) {
      const v = hash(i, 81);
      const y = 462 + v * 262;
      const x = hash(i, 82) * (WIDE + 40) - 20 + Math.sin((TAU * t) / LOOP + y * 0.04) * 5;
      const alpha = 0.34 * smooth(462, 505, y) * (1 - 0.6 * v);
      const lit = hash(i, 83);
      put(x, y, 10 + hash(i, 84) * 24, Math.sin(x * 0.014 + y * 0.05) * 3, 1.3 + v * 2,
        lit < 0.1 ? 28 : 13, lit < 0.1 ? 104 : 38 + lit * 18, lit < 0.1 ? 138 : 82 + lit * 30, alpha, hash(i, 85));
    }
  }

  // A still bed under the cove's strokes, so the night ground never shows through them.
  function bed(put) {
    for (let row = 0, y = -2; y < HIGH + 6; y += 6.5, row++) {
      for (let x = -4 + (row % 2) * 6; x < WIDE + 10; x += 12) {
        const n = row * 100 + Math.round(x);
        const sand = smooth(-12, 12, y - (720 - 0.16 * x));
        const sea = smooth(196, 208, y);
        const high = smooth(0, 190, y);
        const v = (hash(n, 91) - 0.5) * 11;
        const colour = (sky0, sky1, deep, shore) => clamp(mix(mix(mix(sky0, sky1, high), deep, sea), shore, sand) + v, 0, 255);
        put(x + (hash(n, 92) - 0.5) * 6, y + (hash(n, 93) - 0.5) * 3, 17, (hash(n, 94) - 0.5) * 3, 6.4,
          colour(218, 250, 42, 214), colour(112, 184, 100, 142), colour(70, 104, 110, 96), 1, hash(n, 95));
      }
    }
  }

  function draw(t, controls, put) {
    const edition = Math.round(clamp(Number(controls?.edition ?? 2), 0, 2));
    const motion = clamp(Number(controls?.motion ?? 1), 0, 1.6);
    const foam = clamp(Number(controls?.foam ?? 1), 0.3, 1.4);
    const turn = Number(controls?.angle ?? 0);
    angle = Number.isFinite(turn) ? clamp(turn, -38, 38) : 0;
    const time = clamp(Number(t) || 0, 0, LOOP);
    const cover = { height: 1, peel: 1, foam };

    count = 0;
    head.fill(-1);
    if (edition === 1) {
      bed(put);
      behind(time, cover, put);
    } else if (edition === 2) wash(time, put);

    if (edition === 0) flows(sparse, time, motion, foam, true);
    else {
      water(time, motion, edition === 1 ? 0.55 : 1);
      flows(full, time, motion, foam, false);
    }
    flush(put);
    if (edition === 1) near(time, cover, put, true);
  }

  return { full: true, ocean: true, orbit: true, editions: ['Paths', 'Sunset', 'Crest'], draw };
}
