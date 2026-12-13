// Breaker profile from a Shoal 2D FLIP/PIC run: real Lagrangian paths, followed
// by particle ID, projected into the painting's (x across, z shorewards, h up).
// Pure and deterministic. flume x (m) is the direction of wave travel, y is up.

const MAGIC = 12345;
const HEADER = 16 + 261 * 4; // magic, N, F, FPS, then 261 floats
const SPAN = 1.4; // s of flume time kept
const BANDS = 96;
const Y_LO = 0.09;
const Y_HI = 2.77;
const X_LO = 12;
const X_HI = 16.25;

const STEP = 0.055; // age either side, for velocities
const RATE = 0.294; // flume seconds per second of age
const T0 = 0.82; // flume time at age 0
const EASE_AGE = -2.5;
const EASE_T = T0 + EASE_AGE * RATE;
const Z_SOFT = 420;
const Z_ROOM = 12; // cap at 432

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};

export function extract(buffer) {
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength < HEADER) {
    throw new Error('flume: expected the ArrayBuffer of flume.bin');
  }
  const view = new DataView(buffer);
  if (view.getUint32(0, true) !== MAGIC) throw new Error('flume: bad magic');
  const count = view.getUint32(4, true);
  const total = view.getUint32(8, true);
  const fps = view.getUint32(12, true);
  if (!count || !total || !fps) throw new Error('flume: empty header');
  if (buffer.byteLength !== HEADER + total * count * 16) throw new Error('flume: size does not match header');
  const frames = Math.ceil(SPAN * fps - 1e-9) + 1;
  if (total < frames) throw new Error(`flume: needs ${SPAN} s of frames`);

  const read = (f, n, axis) => view.getFloat32(HEADER + (f * count + n) * 16 + axis * 4, true);

  // Candidates at t = 1 s.
  const still = Math.round(fps);
  const ids = [];
  const xs = [];
  const ys = [];
  for (let n = 0; n < count; n++) {
    const x = read(still, n, 0);
    const y = read(still, n, 1);
    if (x > X_LO && x < X_HI && Number.isFinite(y)) {
      ids.push(n);
      xs.push(x);
      ys.push(y);
    }
  }
  if (!ids.length) throw new Error('flume: no water in the breaker window');

  const tracks = [];
  const band = (Y_HI - Y_LO) / (BANDS - 1);
  for (let k = 0; k < BANDS; k++) {
    const level = Y_LO + band * k;
    let front = -1;
    let near = 0;
    for (let j = 0; j < ids.length; j++) {
      const off = Math.abs(ys[j] - level);
      if (off <= band / 2 && (front < 0 || xs[j] > xs[front])) front = j;
      if (off < Math.abs(ys[near] - level)) near = j;
    }
    const id = ids[front < 0 ? near : front];
    const track = new Array(frames * 2);
    for (let f = 0; f < frames; f++) {
      for (let axis = 0; axis < 2; axis++) {
        const value = read(f, id, axis);
        if (!Number.isFinite(value)) throw new Error('flume: non-finite path');
        track[f * 2 + axis] = Math.round(value * 1e4) / 1e4;
      }
    }
    tracks.push(track);
  }
  return { fps, frames, tracks };
}

// Scratch for place(): no allocation per call.
let px = 0;
let pz = 0;
let ph = 0;

// Flume time for an age: linear near the throw, easing back to 0 far out.
const clock = (age) => (age < EASE_AGE
  ? EASE_T * Math.exp(((age - EASE_AGE) * RATE) / EASE_T)
  : T0 + age * RATE);

// Catmull-Rom between stored frames, so velocity has no steps.
const spline = (a, b, c, d, q) => b + 0.5 * q * (c - a
  + q * (2 * a - 5 * b + 4 * c - d + q * (3 * (b - c) + d - a)));

function place(profile, u, v, age, full, peel, key) {
  const { fps, frames, tracks } = profile;
  const rank = clamp(v + (key - 0.5) * 0.02) * (tracks.length - 1);
  const lo = Math.floor(rank);
  const low = tracks[lo];
  const high = tracks[Math.min(tracks.length - 1, lo + 1)];
  const w = rank - lo;

  const at = clamp(clock(age) * fps, 0, frames - 1);
  const f = Math.floor(at);
  const q = at - f;
  const i0 = Math.max(0, f - 1) * 2;
  const i1 = f * 2;
  const i2 = Math.min(frames - 1, f + 1) * 2;
  const i3 = Math.min(frames - 1, f + 2) * 2;

  const ax = spline(low[i0], low[i1], low[i2], low[i3], q);
  const ay = spline(low[i0 + 1], low[i1 + 1], low[i2 + 1], low[i3 + 1], q);
  const bx = spline(high[i0], high[i1], high[i2], high[i3], q);
  const by = spline(high[i0 + 1], high[i1 + 1], high[i2 + 1], high[i3 + 1], q);
  const xs = ax + (bx - ax) * w;
  const ys = Math.max(0, ay + (by - ay) * w);

  // The entrance is drawn in (less far left); full reach again by age -0.4.
  const reach = 0.6 + 0.4 * smooth(-2.3, -0.4, age);
  // Concave face: the mid-face hangs back under the lip, then catches up.
  const scoop = 34 * Math.exp(-(((v - 0.46) / 0.2) ** 2))
    * smooth(-1.1, 0.35, age) * (1 - smooth(0.35, 1.35, age));

  px = u - 28 + reach * (xs - 14) * (34 + 26 * peel) - scoop;

  const ripple = 8 * Math.sin(u * 0.021 + v * 2) + (key - 0.5) * 11;
  const near = 356 + 18 * (xs - 14) + 30 * (1 - v) ** 3 + ripple;
  const far = 215 + ripple;
  const z = far + (near - far) * smooth(-3.8, -0.75, age);
  pz = z > Z_SOFT ? Z_SOFT + Z_ROOM * (1 - Math.exp(-(z - Z_SOFT) / Z_ROOM)) : z;

  const rough = 1
    + 0.035 * Math.sin(u * 0.047 + v * 7)
    + 0.022 * Math.sin(u * 0.113 - v * 13)
    + 0.04 * (key - 0.5);
  ph = 4 + ((ys * full) / 2.82) * rough * smooth(-3.45, -0.18, age);
}

export function roll(profile, u, v, age, full, peel, key, out) {
  place(profile, u, v, age - STEP, full, peel, key);
  const x0 = px;
  const z0 = pz;
  const h0 = ph;
  place(profile, u, v, age + STEP, full, peel, key);
  const x1 = px;
  const z1 = pz;
  const h1 = ph;
  place(profile, u, v, age, full, peel, key);
  out.x = px;
  out.z = pz;
  out.h = ph;
  out.vx = (x1 - x0) / (2 * STEP);
  out.vz = (z1 - z0) / (2 * STEP);
  out.vh = (h1 - h0) / (2 * STEP);
  return out;
}
