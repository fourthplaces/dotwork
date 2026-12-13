// Checks a pair of offline basin.cpp runs.
//   node verify-basin.mjs rocks.bin water-only.bin
// Prints a JSON report. Exit 0 passes, 1 fails or rejects the input, 2 is a usage error.
import { readFileSync } from 'node:fs';
import { endianness } from 'node:os';

const MAGIC = 0x33415657;
// Recording units are millimetres; records are x, z, h, (surface | foam): four int16 slots.
const BOUNDS = [[-9, 9], [-1, 25], [-2.6, 6]]; // x, z, h: the solver's domain
const BOUNDS_SLACK = 0.2; // the ground push can leave the clamp slightly
const BROKEN_SPEED = 30; // m/s, far above the solver's 12 m/s cap: corrupt data
const SHALLOW_Z = 13; // bed is within 0.55 m of still water from here to shore
const VZ_DEADBAND = 0.1; // m/s, ignores millimetre quantisation jitter
const ZONES = [
  { name: 'left', x: -4.76, z: 14.62, rx: 2.65, rz: 2.05 },
  { name: 'right', x: 5.0, z: 13.08, rx: 2.68, rz: 2.16 },
];

function load(path) {
  let bytes = readFileSync(path);
  if (bytes.length < 16) throw new Error(`${path}: shorter than the 16 byte header`);
  if (bytes.byteOffset % 2) bytes = new Uint8Array(bytes);
  const head = new DataView(bytes.buffer, bytes.byteOffset, 16);
  if (head.getUint32(0, true) !== MAGIC) throw new Error(`${path}: bad magic`);
  const count = head.getUint32(4, true);
  const frames = head.getUint32(8, true);
  const fps = head.getUint32(12, true);
  if (!count || frames < 2 || !fps) throw new Error(`${path}: needs particles, at least 2 frames and a frame rate`);
  const expected = 16 + count * frames * 8;
  if (bytes.length !== expected) {
    throw new Error(`${path}: ${bytes.length} bytes, header implies ${expected} (${count} particles x ${frames} frames)`);
  }
  const data = new Int16Array(bytes.buffer, bytes.byteOffset + 16, count * frames * 4);
  return { path, count, frames, fps, data };
}

function analyse({ path, count, frames, fps, data }) {
  const [xr, zr, hr] = BOUNDS.map(([a, b]) => [(a - BOUNDS_SLACK) * 1000, (b + BOUNDS_SLACK) * 1000]);
  const incoming = new Uint8Array(count);
  const reached = new Uint8Array(count);
  const advanced = new Uint8Array(count); // has moved shoreward
  const reversed = new Uint8Array(count);
  const zones = ZONES.map((zone) => ({
    ...zone,
    halfX: (zone.rx + 0.7) * 1000,
    halfZ: (zone.rz + 1.5) * 1000,
    peak: -Infinity,
    upward: new Uint8Array(count),
  }));
  const toSpeed = fps / 1000;
  let maxStep2 = 0;
  let peakZ = -Infinity;

  for (let f = 0; f < frames; f++) {
    for (let i = 0, o = f * count * 4; i < count; i++, o += 4) {
      const x = data[o];
      const z = data[o + 1];
      const h = data[o + 2];
      if (x < xr[0] || x > xr[1] || z < zr[0] || z > zr[1] || h < hr[0] || h > hr[1]) {
        throw new Error(`${path}: particle ${i} leaves the basin at frame ${f}`);
      }
      let vz = 0;
      let vh = 0;
      if (f === 0) {
        incoming[i] = z >= 1000 && z <= 8000 && h > 400 && Math.abs(x) < 7000 ? 1 : 0;
      } else {
        const p = o - count * 4;
        const dx = x - data[p];
        const dz = z - data[p + 1];
        const dh = h - data[p + 2];
        const step2 = dx * dx + dz * dz + dh * dh;
        if (step2 > maxStep2) {
          maxStep2 = step2;
          if (Math.sqrt(step2) * toSpeed > BROKEN_SPEED) {
            throw new Error(`${path}: particle ${i} jumps faster than ${BROKEN_SPEED} m/s at frame ${f}`);
          }
        }
        vz = dz * toSpeed;
        vh = dh * toSpeed;
      }
      if (incoming[i]) {
        if (z > 11000) reached[i] = 1;
        if (z > peakZ) peakZ = z;
      }
      if (vz > VZ_DEADBAND) advanced[i] = 1;
      else if (vz < -VZ_DEADBAND && advanced[i] && z > SHALLOW_Z * 1000) reversed[i] = 1;
      for (const zone of zones) {
        if (Math.abs(x - zone.x * 1000) >= zone.halfX || Math.abs(z - zone.z * 1000) >= zone.halfZ) continue;
        if (h > zone.peak) zone.peak = h;
        if (h > 1500 && vh > 2) zone.upward[i] = 1;
      }
    }
  }

  const total = (flags) => flags.reduce((sum, v) => sum + v, 0);
  // A particle that visits both zones counts once in the combined figure.
  let combined = 0;
  for (let i = 0; i < count; i++) combined += zones[0].upward[i] | zones[1].upward[i];

  return {
    particles: count,
    incomingIds: total(incoming),
    incomingReachedZ11: total(reached),
    incomingPeakZ: Number.isFinite(peakZ) ? peakZ / 1000 : null,
    shallowReversals: total(reversed),
    maxImpliedSpeed: +(Math.sqrt(maxStep2) * toSpeed).toFixed(3),
    zones: Object.fromEntries(
      zones.map((zone) => [
        zone.name,
        { peakH: Number.isFinite(zone.peak) ? zone.peak / 1000 : null, upwardIds: total(zone.upward) },
      ]),
    ),
    combinedUpwardIds: combined,
  };
}

// Rocks cannot change seeding upstream of z = 8, and seeding runs in z order.
function checkPairing(a, b) {
  const n = Math.max(a.count, b.count);
  let matched = 0;
  for (let i = 0, o = 0; i < n; i++, o += 4) {
    const inA = i < a.count && a.data[o + 1] < 8000;
    const inB = i < b.count && b.data[o + 1] < 8000;
    if (!inA && !inB) continue;
    if (!inA || !inB || a.data[o] !== b.data[o] || a.data[o + 1] !== b.data[o + 1] || a.data[o + 2] !== b.data[o + 2]) {
      throw new Error(`runs are not paired: upstream particle ${i} differs at frame 0`);
    }
    matched++;
  }
  if (!matched) throw new Error('no upstream particles at frame 0');
  return matched;
}

function main(args) {
  if (args.length !== 2) {
    console.error('usage: node verify-basin.mjs rocks.bin water-only.bin');
    return 2;
  }
  if (endianness() !== 'LE') throw new Error('a little-endian host is required');
  const rocks = load(args[0]);
  const water = load(args[1]);
  if (rocks.frames !== water.frames || rocks.fps !== water.fps) {
    throw new Error(
      `runs differ in timing: ${rocks.frames} frames at ${rocks.fps} fps vs ${water.frames} at ${water.fps}`,
    );
  }
  const upstreamMatched = checkPairing(rocks, water);
  const on = analyse(rocks);
  const off = analyse(water);

  const failures = [];
  if (!on.incomingIds) failures.push('no incoming swell particles at t0');
  if (!on.incomingReachedZ11) failures.push('no incoming swell particle reaches z > 11 with rocks');
  if (on.combinedUpwardIds <= off.combinedUpwardIds) {
    failures.push('rocks do not add upward splash across the two rock zones');
  }

  console.log(
    JSON.stringify(
      {
        ok: !failures.length,
        failures,
        frames: rocks.frames,
        fps: rocks.fps,
        duration: (rocks.frames - 1) / rocks.fps,
        upstreamMatched,
        rocks: on,
        waterOnly: off,
      },
      null,
      2,
    ),
  );
  return failures.length ? 1 : 0;
}

try {
  process.exitCode = main(process.argv.slice(2));
} catch (error) {
  console.log(JSON.stringify({ ok: false, error: error.message }, null, 2));
  process.exitCode = 1;
}
