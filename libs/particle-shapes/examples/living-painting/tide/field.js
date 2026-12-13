// Five tides' shared recording, reduced to what a choreography needs: a smooth field of the moving
// surface on the picture's ground plane, and a few hundred recorded spray flights at the rocks.
//   extractTide(buffer)  WAVE3 recording (see ocean.js) -> JSON-serializable profile
//   tideField(profile)   -> { sample(x, y, t, out), spray(t, emit) }
// Picture (960x720): X = 480 + 64 x, Y = 180 + z * 410 / 19, for z = 0..19 m. Playback is t = 0..12 s.
// sample() answers out.u, out.v   screen px per playback second (+v shorewards), within ±508
//                  out.lift       surface above the node's resting level, metres 0..3
//                  out.foam, out.energy   0..1
// Limits: a top-down field (overturning water is averaged into one value a node), about 20 px by
// 11 px by 0.25 s. Points outside the grid take its edge, so the curl above Y = 180 reads z = 0.
// spray() covers only selected particles thrown up beside the rocks, not all airborne water.
// No IO; runs in the browser and in Node.

const MAGIC = 0x33415657, HEADER = 16, RECORD = 8, LOOP = 12;
const ZMAX = 19, XMAX = 7.5, PX = 64, PZ = 410 / ZMAX, PH = 59, TOP = 180;
const NX = 49, NZ = 39, NT = 49, CHANNELS = 5;
const VSTEP = 4, LIFT_MAX = 3;
const ARCS = 420, PER_BIN = 5, LONGEST = 1.6; // flights kept, per 0.5 s x 0.8 m bin, seconds each
// [x, z, radiusX, radiusZ], as in ocean.js
const ROCKS = [[-4.76, 14.62, 2.65, 2.05], [5.0, 13.08, 2.68, 2.16], [1.3, 16.77, 0.88, 0.8], [0.27, 14.08, 0.76, 0.69]];
// The coarse per-frame water level under the spray.
const LCELL = 0.5, LX = 36, LZ = 20, LX0 = -9, LZ0 = 9;

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo); // NaN -> lo
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};

function read(buffer) {
  if (!(buffer instanceof ArrayBuffer)) throw new TypeError('tide: the recording must be an ArrayBuffer');
  if (buffer.byteLength < HEADER) throw new RangeError('tide: the recording is shorter than its header');
  const view = new DataView(buffer);
  if (view.getUint32(0, true) !== MAGIC) throw new Error('tide: not a WAVE3 recording');
  const count = view.getUint32(4, true), frames = view.getUint32(8, true), fps = view.getUint32(12, true);
  if (!count || frames < 3 || !fps) throw new RangeError('tide: needs particles, at least 3 frames and an FPS');
  const expected = HEADER + count * frames * RECORD;
  if (buffer.byteLength !== expected) {
    throw new RangeError(`tide: ${count} particles x ${frames} frames needs ${expected} bytes, got ${buffer.byteLength}`);
  }
  return { count, frames, short: new Int16Array(buffer, HEADER), byte: new Uint8Array(buffer, HEADER) };
}

// One 3x3 [1 2 1] pass over each time slice.
function blur(a) {
  const out = new Float32Array(a.length);
  for (let k = 0; k < NT; k++) {
    for (let j = 0; j < NZ; j++) {
      for (let i = 0; i < NX; i++) {
        let s = 0;
        for (let dj = -1; dj <= 1; dj++) {
          const row = (k * NZ + clamp(j + dj, 0, NZ - 1)) * NX;
          for (let di = -1; di <= 1; di++) s += a[row + clamp(i + di, 0, NX - 1)] * (2 - Math.abs(di)) * (2 - Math.abs(dj));
        }
        out[(k * NZ + j) * NX + i] = s / 16;
      }
    }
  }
  return out;
}

const meanPositive = (a) => {
  let s = 0, n = 0;
  for (const v of a) if (v > 0) { s += v; n++; }
  return n ? s / n : 1;
};

function encode(bytes) {
  let text = '';
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
}

export function extractTide(buffer) {
  const { count, frames, short, byte } = read(buffer);
  const step = LOOP / (frames - 1); // playback seconds a frame
  const nodes = NX * NZ * NT;
  let [W, U, V, F, E, HW, H] = Array.from({ length: 7 }, () => new Float32Array(nodes));
  const level = new Float32Array(LX * LZ), levelWeight = new Float32Array(LX * LZ);
  const start = new Int32Array(count).fill(-1), apex = new Int32Array(count), peak = new Float32Array(count);
  const flights = [];

  const levelCell = (x, z) => {
    const i = Math.floor((x - LX0) / LCELL), j = Math.floor((z - LZ0) / LCELL);
    return i >= 0 && i < LX && j >= 0 && j < LZ ? j * LX + i : -1;
  };

  function finish(i, end) {
    const from = start[i], top = apex[i];
    start[i] = -1;
    const h0 = short[(from * count + i) * 4 + 2] / 1000, h1 = short[(top * count + i) * 4 + 2] / 1000;
    const rise = h1 - h0;
    // A whole arc only: up, over and down, so nothing pops in a straight line.
    if (rise < 0.3 || peak[i] < 0.4 || top - from < 2 || end - top < 2 || (end - from) * step < 0.25) return;
    flights.push({ i, from, end, score: rise * (0.5 + peak[i]) });
  }

  for (let f = 0; f < frames; f++) {
    const before = Math.max(0, f - 1), after = Math.min(frames - 1, f + 1);
    const per = 1 / ((after - before) * step * 1000); // millimetres between them -> m/s
    const tk = (f * step / LOOP) * (NT - 1);
    const k0 = Math.min(NT - 2, Math.floor(tk)), kf = tk - k0;
    level.fill(0); levelWeight.fill(0);

    for (let i = 0; i < count; i++) {
      const p = (f * count + i) * 4;
      const x = short[p] / 1000, z = short[p + 1] / 1000, h = short[p + 2] / 1000;
      const surface = byte[p * 2 + 6] / 255;
      const skin = 0.02 + surface * surface;
      const cell = levelCell(x, z);
      if (cell >= 0) { level[cell] += h * skin; levelWeight[cell] += skin; }

      const gx = ((x + XMAX) / (2 * XMAX)) * (NX - 1), gz = (z / ZMAX) * (NZ - 1);
      if (gx <= -1 || gx >= NX || gz <= -1 || gz >= NZ) continue;
      const a = (after * count + i) * 4, b = (before * count + i) * 4;
      const vx = (short[a] - short[b]) * per, vz = (short[a + 1] - short[b + 1]) * per;
      const speed = Math.hypot(vx, vz, (short[a + 2] - short[b + 2]) * per);
      const moving = skin * (0.3 + Math.min(1, speed / 2));
      const foam = byte[p * 2 + 7] / 255, energy = smooth(0.4, 4.5, speed);
      const ix = Math.floor(gx), iz = Math.floor(gz), fx = gx - ix, fz = gz - iz;
      for (let dk = 0; dk < 2; dk++) {
        for (let dj = 0; dj < 2; dj++) {
          if (iz + dj < 0 || iz + dj >= NZ) continue;
          for (let di = 0; di < 2; di++) {
            if (ix + di < 0 || ix + di >= NX) continue;
            const q = (dk ? kf : 1 - kf) * (dj ? fz : 1 - fz) * (di ? fx : 1 - fx);
            const at = ((k0 + dk) * NZ + iz + dj) * NX + ix + di;
            const w = q * moving;
            W[at] += w; U[at] += vx * w; V[at] += vz * w; F[at] += foam * w; E[at] += energy * w;
            HW[at] += q * skin; H[at] += h * q * skin;
          }
        }
      }
    }

    for (let i = 0; i < count; i++) {
      const p = (f * count + i) * 4;
      const x = short[p] / 1000, z = short[p + 1] / 1000, h = short[p + 2] / 1000;
      const flying = start[i] >= 0;
      if (!flying && (z < 10.5 || z > 18 || f === frames - 1)) continue;
      const cell = levelCell(x, z);
      const air = cell >= 0 ? h - level[cell] / levelWeight[cell] : 0;
      const a = (after * count + i) * 4, b = (before * count + i) * 4;
      const vh = (short[a + 2] - short[b + 2]) * per;
      if (!flying) {
        if (vh > 1.1 && air > 0.05 && air < 0.65
          && ROCKS.some(([cx, cz, rx, rz]) => Math.hypot((x - cx) / (rx + 1), (z - cz) / (rz + 1.2)) < 1)) {
          start[i] = apex[i] = f;
          peak[i] = air;
        }
        continue;
      }
      // A particle that leaps between frames is a reset or a collision pop, not a flight.
      const q = ((f - 1) * count + i) * 4;
      if (Math.hypot(short[p] - short[q], short[p + 1] - short[q + 1], short[p + 2] - short[q + 2]) / 1000 > 15 * step) {
        start[i] = -1;
        continue;
      }
      if (h > short[(apex[i] * count + i) * 4 + 2] / 1000) apex[i] = f;
      peak[i] = Math.max(peak[i], air);
      const fallen = f > apex[i] && (air < 0.1 || vh > 0.6);
      if (fallen || f === frames - 1 || (f - start[i]) * step >= LONGEST) finish(i, f);
    }
  }

  W = blur(W); U = blur(U); V = blur(V); F = blur(F); E = blur(E); HW = blur(HW); H = blur(H);
  const faint = 0.04 * meanPositive(W), dry = 0.08 * meanPositive(HW);

  // A node's resting level: the low 15th percentile of the heights it held while wet.
  const base = new Float32Array(NX * NZ);
  for (let n = 0; n < NX * NZ; n++) {
    const held = [];
    for (let k = 0; k < NT; k++) {
      const at = k * NX * NZ + n;
      if (HW[at] > dry) held.push(H[at] / HW[at]);
    }
    held.sort((a, b) => a - b);
    base[n] = held.length ? held[Math.floor(held.length * 0.15)] : 0;
  }

  const packed = new Uint8Array(nodes * CHANNELS);
  const signed = (v) => Math.round(clamp(v / VSTEP, -127, 127)) & 255;
  for (let at = 0; at < nodes; at++) {
    const inv = 1 / (W[at] + faint), o = at * CHANNELS;
    packed[o] = signed(U[at] * inv * PX);
    packed[o + 1] = signed(V[at] * inv * PZ);
    const lift = HW[at] > 0 ? (H[at] / HW[at] - base[at % (NX * NZ)]) * clamp(HW[at] / dry) : 0;
    packed[o + 2] = Math.round(clamp(lift / LIFT_MAX) * 255);
    packed[o + 3] = Math.round(clamp(F[at] * inv) * 255);
    packed[o + 4] = Math.round(clamp(E[at] * inv) * 255);
  }

  flights.sort((a, b) => b.score - a.score);
  const bins = new Map(), spray = [];
  const strongest = flights[0]?.score || 1;
  for (const { i, from, end, score } of flights) {
    if (spray.length >= ARCS) break;
    const bin = `${Math.floor(from * step * 2)}:${Math.floor((short[(from * count + i) * 4] / 1000 + 10) / 0.8)}`;
    const used = bins.get(bin) || 0;
    if (used >= PER_BIN) continue;
    bins.set(bin, used + 1);
    const p = [];
    for (let f = from; f <= end; f++) {
      const at = (f * count + i) * 4;
      p.push(Math.round(480 + PX * (short[at] / 1000)),
        Math.round(TOP + PZ * (short[at + 1] / 1000) - PH * Math.max(0, short[at + 2] / 1000)));
    }
    spray.push({
      t0: +(from * step).toFixed(4),
      key: (Math.imul(i + 1, 0x9e3779b1) >>> 0) / 4294967296,
      a: +(0.45 + 0.55 * Math.sqrt(score / strongest)).toFixed(3),
      p,
    });
  }

  return { version: 1, nx: NX, nz: NZ, nt: NT, step, field: encode(packed), spray };
}

export function tideField(profile) {
  const { version, nx, nz, nt, step } = profile ?? {};
  if (version !== 1 || !(step > 0) || !Array.isArray(profile.spray)) throw new TypeError('tide: not a tide profile');
  const text = atob(profile.field);
  if (text.length !== nx * nz * nt * CHANNELS) throw new RangeError('tide: the profile field has the wrong size');
  const data = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) data[i] = text.charCodeAt(i);
  const signed = new Int8Array(data.buffer);
  const row = nx * CHANNELS, slice = nz * row;

  function sample(x, y, t, out) {
    const gx = clamp(((x - 480) / PX + XMAX) / (2 * XMAX) * (nx - 1), 0, nx - 1);
    const gz = clamp((y - TOP) / PZ / ZMAX * (nz - 1), 0, nz - 1);
    const gt = clamp((t / LOOP) * (nt - 1), 0, nt - 1);
    const i = Math.min(nx - 2, Math.floor(gx)), j = Math.min(nz - 2, Math.floor(gz)), k = Math.min(nt - 2, Math.floor(gt));
    const fx = gx - i, fz = gz - j, ft = gt - k;
    let u = 0, v = 0, lift = 0, foam = 0, energy = 0;
    for (let c = 0; c < 8; c++) {
      const di = c & 1, dj = (c >> 1) & 1, dk = c >> 2;
      const q = (di ? fx : 1 - fx) * (dj ? fz : 1 - fz) * (dk ? ft : 1 - ft);
      const at = (k + dk) * slice + (j + dj) * row + (i + di) * CHANNELS;
      u += signed[at] * q; v += signed[at + 1] * q;
      lift += data[at + 2] * q; foam += data[at + 3] * q; energy += data[at + 4] * q;
    }
    out.u = u * VSTEP; out.v = v * VSTEP;
    out.lift = (lift / 255) * LIFT_MAX; out.foam = foam / 255; out.energy = energy / 255;
    return out;
  }

  // Catmull-Rom along each recorded flight, fading in off the water and out as it falls.
  function spray(t, emit) {
    for (const { t0, key, a, p } of profile.spray) {
      const last = p.length / 2 - 1;
      const at = (t - t0) / step;
      if (!(at >= 0 && at <= last)) continue;
      const i = Math.min(last - 1, Math.floor(at)), f = at - i;
      const i0 = Math.max(0, i - 1), i3 = Math.min(last, i + 2);
      let x = 0, y = 0, vx = 0, vy = 0;
      for (let c = 0; c < 2; c++) {
        const p0 = p[i0 * 2 + c], p1 = p[i * 2 + c], p2 = p[i * 2 + 2 + c], p3 = p[i3 * 2 + c];
        const m1 = (p2 - p0) / 2, m2 = (p3 - p1) / 2;
        const A = 2 * (p1 - p2) + m1 + m2, B = 3 * (p2 - p1) - 2 * m1 - m2;
        const value = ((A * f + B) * f + m1) * f + p1, rate = ((3 * A * f + 2 * B) * f + m1) / step;
        if (c) { y = value; vy = rate; } else { x = value; vx = rate; }
      }
      const q = at / last;
      const alpha = a * smooth(0, 0.18, q) * (1 - smooth(0.65, 1, q));
      if (alpha > 0.01) emit(x, y, vx, vy, alpha, key);
    }
  }

  return { sample, spray };
}
