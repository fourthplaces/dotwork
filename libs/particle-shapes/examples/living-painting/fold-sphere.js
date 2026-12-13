/* ============================================================
   INVOLUTION: a lapis and turquoise globe whose paint folds through its own centre.

   foldSphere({ seed = 71, count = 27000, response }) -> { n, frame, point, push, clearPushes }
   push(seconds, x, y, { tilt = 28, yaw = 0, chaos = 1 }) -> number of particles hit (0 off the sphere).
     x, y as in frame().now. The paint near the frontmost head there, by 3D distance, is knocked
     outward and springs back to its moving path (particle-response.js). response = { mass = 1,
     stiffness = 32, damping = 6, reach = 0.27, strength = 1.05 } tunes it.
   frame(seconds, { tilt = 28, yaw = 0, chaos = 1, trail = 1, dots = false }) (angles in degrees) ->
     { n, now: { x, y, here, seen, size, z, r, g, b }, places: 5, path, long, keys, ids, gestureAnchor: 4 }
     the flat frame strokePainter reads: path rows run tail -> head, page 2.4 x 1.8 centred, y down.
     Rows are painted far first (now.z positive is farther), so a row is not an identity: ids[row] is,
     and keys[row] stays with it. Arrays are made once and reused.
   point(id, seconds, chaos = 1) -> [x, y, z] unprojected, unrotated (+z is the near side).

   The fold: a phase q runs once round every ~21-29 s. rho = (1 + cos q) / 2 is the distance from the
   axis and z = .75 sin q: from the rim (q = 0), up the near side, down the vortex through the true
   centre (q = pi), out of the back and round again. Azimuth winds as 2q - .85 sin q.

   Chaos: the Lorenz attractor (sigma 10, rho 28, beta 8/3; RK4, burnt in), its end cross-faded into
   its start so it plays forever without a hitch. Each filament reads the one shared trajectory at its
   own reference time, shifted along q, so eddies in azimuth, radius and depth are coherent.
   chaos (0..2) scales them; all of them vanish on the axis, so the centre stays the centre.
   ============================================================ */

import { createParticleResponse } from './particle-response.js';

const PICK = 0.04; // how near the page point a head must be to be touched
const TAU = Math.PI * 2, DEG = Math.PI / 180, DIAM = 3.08, PLACES = 5;
const R = 0.69; // globe radius on the page
const TABLE = 8192, FADE = 1024, DT = 0.005, EVERY = 3, SPACING = DT * EVERY;
const RATE = 0.09; // Lorenz time units per second
const ARMS = 5, FILAMENTS = 6, BUCKETS = 512;
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const k = clamp((x - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const number = (v, d, a, b) => (typeof v === 'number' && Number.isFinite(v) ? clamp(v, a, b) : d);
const rng = (seed) => { let s = seed >>> 0 || 1; return () => { s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; };
const hex = (s) => { const n = parseInt(s.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };

// one palette per spiral group: most often the first colours, the last is the rare bright flake
const PALETTES = [
  ['#d9a441', '#c98a34', '#e8bd62', '#b77c33', '#fbe6b4'],
  ['#2bb3a8', '#178a8c', '#63d0b4', '#0f6672', '#c4f0d6'],
  ['#2857c4', '#3f74dc', '#1b3f9a', '#6b95e8', '#bcd0ff'],
  ['#f0dcae', '#dcb566', '#35a9a6', '#c99440', '#fff1cf'],
  ['#14707c', '#1d4ca8', '#0d5668', '#2f8f9a', '#8ee0c4'],
].map((p) => p.map(hex));
const GROUND = ['#16306e', '#1f3f86', '#12315c', '#2a4f9c', '#4a72bc'].map(hex);

function lorenz() {
  let x = 1, y = 1, z = 1;
  const k = new Float64Array(12);
  const slope = (o, a, b, c) => { k[o] = 10 * (b - a); k[o + 1] = a * (28 - c) - b; k[o + 2] = a * b - (8 / 3) * c; };
  const step = () => {
    slope(0, x, y, z);
    slope(3, x + (DT / 2) * k[0], y + (DT / 2) * k[1], z + (DT / 2) * k[2]);
    slope(6, x + (DT / 2) * k[3], y + (DT / 2) * k[4], z + (DT / 2) * k[5]);
    slope(9, x + DT * k[6], y + DT * k[7], z + DT * k[8]);
    x += (DT / 6) * (k[0] + 2 * k[3] + 2 * k[6] + k[9]);
    y += (DT / 6) * (k[1] + 2 * k[4] + 2 * k[7] + k[10]);
    z += (DT / 6) * (k[2] + 2 * k[5] + 2 * k[8] + k[11]);
  };
  for (let i = 0; i < 4000; i++) step();
  const raw = new Float32Array((TABLE + FADE) * 3);
  for (let i = 0; i < TABLE + FADE; i++) {
    raw[i * 3] = x / 19; raw[i * 3 + 1] = y / 26; raw[i * 3 + 2] = (z - 24) / 24;
    for (let j = 0; j < EVERY; j++) step();
  }
  const table = raw.slice(0, TABLE * 3);
  for (let i = 0; i < FADE; i++) {
    const w = smooth(0, FADE, i);
    for (let c = 0; c < 3; c++) table[i * 3 + c] = raw[(TABLE + i) * 3 + c] * (1 - w) + raw[i * 3 + c] * w;
  }
  return table;
}

export function foldSphere({ seed = 71, count = 27000, response: tuning = {} } = {}) {
  const spring = createParticleResponse(tuning);
  const reach = number(tuning.reach, 0.27, 0.01, 2), strength = number(tuning.strength, 1.05, 0, 4);
  const n = Math.max(1, Math.floor(number(count, 27000, 1, 200000)));
  const rand = rng(seed), gauss = () => (rand() + rand() + rand() + rand() - 2) * 1.22;
  const table = lorenz();

  const arms = Array.from({ length: ARMS }, (_, a) => ({
    az: (a / ARMS) * TAU + (rand() - 0.5) * 0.55, pitch: (rand() - 0.5) * 0.75, turn: rand() * TAU, spread: 0.13 + 0.13 * rand(),
  }));
  const filaments = Array.from({ length: ARMS * FILAMENTS }, () => ({
    az: gauss(), u: rand() * TABLE * SPACING, radius: 1 + gauss() * 0.035, depth: gauss() * 0.04,
  }));

  const column = () => new Float64Array(n);
  const s0 = column(), speed = column(), az0 = column(), pitch = column(), turn = column(), radius = column(),
    deep = column(), lift = column(), ref = column(), tail = column(), px = column(), alpha = column();
  const rgb = new Float32Array(n * 3), key = new Float32Array(n), kind = new Uint8Array(n);

  for (let i = 0; i < n; i++) {
    const ground = rand() < 0.17, a = Math.floor(rand() * ARMS), f = Math.floor(rand() * FILAMENTS);
    const arm = arms[a], fil = filaments[a * FILAMENTS + f], diffuse = rand() < 0.16;
    s0[i] = rand() * TAU;
    speed[i] = TAU / (21 + 8 * rand());
    az0[i] = ground ? rand() * TAU : arm.az + fil.az * arm.spread + gauss() * (diffuse ? 0.2 : 0.035);
    pitch[i] = arm.pitch; turn[i] = arm.turn;
    radius[i] = ground ? 0.72 + 0.32 * rand() : fil.radius + gauss() * (diffuse ? 0.08 : 0.018);
    deep[i] = 1 + gauss() * (diffuse ? 0.16 : 0.05);
    lift[i] = (ground ? 0 : fil.depth) + gauss() * (diffuse ? 0.09 : 0.025);
    ref[i] = fil.u + gauss() * (diffuse ? 0.3 : 0.05);
    const c = rand(), k = c < 0.5 ? 0 : c < 0.85 ? 1 : 2; // dot, dab, stroke
    kind[i] = k;
    tail[i] = k === 0 ? 0.03 + 0.05 * rand() : k === 1 ? 0.14 + 0.2 * rand() : 0.55 + 0.6 * rand();
    px[i] = k === 0 ? 1.1 + 1.3 * rand() : k === 1 ? 2.6 + 2.8 * rand() : 1.8 + 2 * rand();
    alpha[i] = (ground ? 0.2 + 0.22 * rand() : 0.5 + 0.42 * rand()) * (k === 2 ? 0.82 : 1);
    const pal = ground ? GROUND : PALETTES[a], p = rand();
    const col = pal[p < 0.04 ? 4 : (f + (p < 0.72 ? 0 : 1 + Math.floor(rand() * 3))) % 4], tone = 0.86 + 0.28 * rand();
    for (let j = 0; j < 3; j++) rgb[i * 3 + j] = Math.min(255, col[j] * tone);
    key[i] = i;
  }
  // each identity's own chance: a shuffle, so it is unique and unrelated to its other numbers
  for (let i = n - 1; i > 0; i--) { const j = Math.floor(rand() * (i + 1)), v = key[i]; key[i] = key[j]; key[j] = v; }
  for (let i = 0; i < n; i++) key[i] = (key[i] + 0.5) / n;

  const P = new Float64Array(3);
  function place(i, t, chaos) {
    const s = s0[i] + speed[i] * t, q = s - 0.24 * Math.sin(s); // quicker through the centre
    const sq = Math.sin(q), cq = Math.cos(q), rho = (1 + cq) / 2;
    let X = 0, Y = 0, Z = 0;
    if (chaos > 0) {
      let u = ((ref[i] + RATE * t + 0.55 * sq + 0.35 * cq) / SPACING) % TABLE;
      if (u < 0) u += TABLE;
      const a = Math.floor(u) % TABLE, b = (a + 1) % TABLE, w = u - Math.floor(u), o = a * 3, p = b * 3;
      X = (table[o] + (table[p] - table[o]) * w) * chaos;
      Y = (table[o + 1] + (table[p + 1] - table[o + 1]) * w) * chaos;
      Z = (table[o + 2] + (table[p + 2] - table[o + 2]) * w) * chaos;
    }
    const az = az0[i] + 2 * q - 0.85 * sq + pitch[i] * Math.sin(q + turn[i]) + 0.24 * X;
    const r = R * rho * (radius[i] + 0.085 * Y);
    P[0] = r * Math.cos(az); P[1] = r * Math.sin(az);
    P[2] = R * (0.75 * sq * deep[i] + rho * (lift[i] + 0.11 * Z));
    if (spring.size !== 0) spring.displace(i, t, P);
    return rho;
  }

  // the camera: yaw about the upright, then tilt, then a slight roll, with mild perspective
  let cy = 1, sy = 0, ct = 1, st = 0;
  const cr = Math.cos(-0.38), sr = Math.sin(-0.38), V = new Float64Array(4);
  function view() {
    const x = P[0] * cy + P[2] * sy, z1 = P[2] * cy - P[0] * sy;
    const y = P[1] * ct - z1 * st, z = P[1] * st + z1 * ct;
    const X = x * cr - y * sr, Y = x * sr + y * cr, k = 1 / (1 - (0.12 * z) / R);
    V[0] = X; V[1] = Y; V[2] = z; V[3] = k;
  }
  function aim(tilt, yaw) {
    const ay = (number(yaw, 0, -1e6, 1e6) + 24) * DEG, at = number(tilt, 28, -1e6, 1e6) * DEG;
    cy = Math.cos(ay); sy = Math.sin(ay); ct = Math.cos(at); st = Math.sin(at);
  }

  const way = new Float32Array(n * PLACES * 2), length = new Float32Array(n), seenBy = new Float32Array(n),
    sizeBy = new Float32Array(n), farBy = new Float32Array(n), colourBy = new Float32Array(n * 3);
  const bucketOf = new Uint16Array(n), tally = new Int32Array(BUCKETS);

  const now = {};
  for (const k of ['x', 'y', 'here', 'seen', 'size', 'z', 'r', 'g', 'b']) now[k] = new Float32Array(n);
  now.here.fill(1);
  const path = new Float32Array(n * PLACES * 2), long = new Float32Array(n), keys = new Float32Array(n), ids = new Int32Array(n);
  const out = { n, now, places: PLACES, path, long, keys, ids, gestureAnchor: PLACES - 1 };

  function frame(seconds, { tilt = 28, yaw = 0, chaos = 1, trail = 1, dots = false } = {}) {
    const t = Number.isFinite(Number(seconds)) ? Number(seconds) : 0;
    const c = number(chaos, 1, 0, 2), len = dots ? 0 : number(trail, 1, 0, 6);
    aim(tilt, yaw);
    tally.fill(0);
    for (let i = 0; i < n; i++) {
      const rho = place(i, t, c);
      view();
      const vx = V[0], vy = V[1], vz = V[2], k = V[3], base = i * PLACES * 2, head = base + 8;
      way[head] = vx * k; way[head + 1] = vy * k;
      const span = tail[i] * len;
      if (span === 0) {
        for (let j = 0; j < 8; j += 2) { way[base + j] = way[head]; way[base + j + 1] = way[head + 1]; }
      } else if (kind[i] === 0) { // a dot's trail is too short to bend: one look back is enough
        place(i, t - span, c); view();
        const x = V[0] * V[3], y = V[1] * V[3];
        for (let j = 0; j < 4; j++) { way[base + j * 2] = x + ((way[head] - x) * j) / 4; way[base + j * 2 + 1] = y + ((way[head + 1] - y) * j) / 4; }
      } else {
        for (let j = 0; j < 4; j++) {
          place(i, t - span * (1 - j / 4), c); view();
          way[base + j * 2] = V[0] * V[3]; way[base + j * 2 + 1] = V[1] * V[3];
        }
      }
      let total = 0;
      for (let j = base + 2; j <= head; j += 2) total += Math.hypot(way[j] - way[j - 2], way[j + 1] - way[j - 1]);
      length[i] = total;

      // light from the upper left, the globe's own normal; far paint sinks toward midnight
      const norm = 1 / Math.sqrt(vx * vx + vy * vy + vz * vz + 0.012);
      const lit = clamp(0.5 + 0.5 * (-0.54 * vx - 0.66 * vy + 0.52 * vz) * norm, 0, 1);
      const shade = 0.4 + 0.82 * lit * Math.sqrt(lit), sunk = smooth(-0.15, 1, -vz / R);
      const o = i * 3, gain = shade * (1 - 0.42 * sunk);
      colourBy[o] = Math.min(255, rgb[o] * gain + 8 * sunk);
      colourBy[o + 1] = Math.min(255, rgb[o + 1] * gain + 17 * sunk);
      colourBy[o + 2] = Math.min(255, rgb[o + 2] * gain + 44 * sunk);
      const open = smooth(0, 0.42, rho); // thin and faint at the axis, where everything meets
      seenBy[i] = alpha[i] * (0.14 + 0.86 * open) * (1 - 0.34 * sunk);
      sizeBy[i] = (px[i] / DIAM) * k * (0.34 + 0.66 * open);
      farBy[i] = -vz;
      const b = clamp(Math.floor(((R * 1.3 + vz) / (R * 2.6)) * BUCKETS), 0, BUCKETS - 1); // 0 is farthest
      bucketOf[i] = b; tally[b]++;
    }
    for (let b = 0, at0 = 0; b < BUCKETS; b++) { const m = tally[b]; tally[b] = at0; at0 += m; }
    for (let i = 0; i < n; i++) {
      const row = tally[bucketOf[i]]++, from = i * PLACES * 2, to = row * PLACES * 2;
      for (let j = 0; j < PLACES * 2; j++) path[to + j] = way[from + j];
      ids[row] = i; keys[row] = key[i]; long[row] = length[i];
      now.x[row] = way[from + 8]; now.y[row] = way[from + 9]; now.z[row] = farBy[i];
      now.seen[row] = seenBy[i]; now.size[row] = sizeBy[i];
      now.r[row] = colourBy[i * 3]; now.g[row] = colourBy[i * 3 + 1]; now.b[row] = colourBy[i * 3 + 2];
    }
    return out;
  }

  function point(i, t, chaos = 1) {
    if (!Number.isInteger(i) || i < 0 || i >= n) throw new RangeError('foldSphere: no such particle');
    place(i, Number(t) || 0, number(chaos, 1, 0, 2));
    return [P[0], P[1], P[2]];
  }

  function push(time, x, y, { tilt = 28, yaw = 0, chaos = 1 } = {}) {
    const t = Number.isFinite(Number(time)) ? Number(time) : 0, c = number(chaos, 1, 0, 2);
    if (!Number.isFinite(x) || !Number.isFinite(y)) return 0;
    aim(tilt, yaw);
    let depth = -Infinity; // of the frontmost head under the touch
    for (let i = 0; i < n; i++) {
      place(i, t, c); view();
      if (V[2] > depth && Math.hypot(V[0] * V[3] - x, V[1] * V[3] - y) <= PICK) depth = V[2];
    }
    if (depth === -Infinity) return 0;

    // the touched point: the page point carried back through the camera, at that depth
    const k = 1 / (1 - (0.12 * depth) / R);
    const vx = (x * cr + y * sr) / k, vy = (y * cr - x * sr) / k;
    const up = vy * ct + depth * st, z1 = depth * ct - vy * st;
    const tx = vx * cy - z1 * sy, tz = vx * sy + z1 * cy;

    return spring.push(t, (add) => {
      for (let i = 0; i < n; i++) {
        place(i, t, c);
        const dx = P[0] - tx, dy = P[1] - up, dz = P[2] - tz, d = Math.hypot(dx, dy, dz);
        if (d >= reach) continue;
        const soft = 1 - (d / reach) ** 2, j = strength * soft * soft;
        if (d > 1e-9) add(i, (dx / d) * j, (dy / d) * j, (dz / d) * j);
        else add(i, -ct * sy * j, st * j, ct * cy * j); // dead centre: toward the viewer
      }
    });
  }

  return { n, frame, point, push, clearPushes: () => spring.clear() };
}
