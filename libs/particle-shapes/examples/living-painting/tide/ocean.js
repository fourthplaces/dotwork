// Riptide's water: a recorded 3D particle sea painted as gouache dabs. Every mark belongs to one
// simulated particle; nothing here adds motion of its own. World is metres (x lateral, z toward
// the shore, h up), shown as X = 480 + 64x, D = 165 + 26z, Y = D - 59h on the 960x720 picture.
// ocean(buffer, art, rocks = true, camera = null) returns
// { depth, ocean, prepare(t, controls), back(put), front(put) }.
// With rocks false, no water perches or sorts around them: it all paints in one pass.
// With a camera (see headland.js) the same particles are seen through camera.project, sorted by its
// depth together with camera.terrain's dabs, all in back(); front paints nothing.

const MAGIC = 0x33415657; // recording header, little endian
const HEADER = 16, RECORD = 8, LOOP = 12;
// DEEP_BUDGET thins only the water below the skin; every surface particle keeps its mark.
const CAP = 115000, COMFORT = 70000, DEEP_BUDGET = 52000;
const CAMERA_CAP = 150000; // the camera's marks, its terrain included
const SLOTS = 640, Z_LOW = -2, Z_HIGH = 26;

// [x, z, radiusX, radiusZ, topH]
const ROCKS = [
  [-4.76, 14.62, 2.65, 2.05, 1.48],
  [5.0, 13.08, 2.68, 2.16, 1.78],
  [1.3, 16.77, 0.88, 0.8, 0.5],
  [0.27, 14.08, 0.76, 0.69, 0.5],
];
const NEAREST_ROCK = Math.min(...ROCKS.map((r) => r[1]));

// Height field used only for lighting: where a particle sits on the wave it belongs to.
const CELL = 0.36, GX = 58, GZ = 80, GX0 = -10.4, GZ0 = -3;

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);

function lattice(x, y) {
  let h = Math.imul(x | 0, 0x27d4eb2d) ^ Math.imul((y | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = smooth(0, 1, x - i), fy = smooth(0, 1, y - j);
  return mix(
    mix(lattice(i, j), lattice(i + 1, j), fx),
    mix(lattice(i, j + 1), lattice(i + 1, j + 1), fx),
    fy,
  );
}

function read(buffer) {
  if (!(buffer instanceof ArrayBuffer)) throw new TypeError('ocean: the recording must be an ArrayBuffer');
  if (buffer.byteLength < HEADER) throw new RangeError('ocean: the recording is shorter than its header');
  const view = new DataView(buffer);
  const magic = view.getUint32(0, true);
  if (magic !== MAGIC) throw new Error(`ocean: not a wave recording (magic 0x${magic.toString(16)})`);
  const count = view.getUint32(4, true), frames = view.getUint32(8, true), fps = view.getUint32(12, true);
  if (!count || !frames || !fps) throw new RangeError('ocean: particle count, frames and FPS must be positive');
  const expected = HEADER + count * frames * RECORD;
  if (buffer.byteLength !== expected) {
    throw new RangeError(`ocean: ${count} particles x ${frames} frames needs ${expected} bytes, got ${buffer.byteLength}`);
  }
  // Int16Array reads in the platform's order; the file is little endian, as every target is.
  return { count, frames, fps, short: new Int16Array(buffer, HEADER), byte: new Uint8Array(buffer, HEADER) };
}

// The water colours of the reference painting, steadied by fixed anchors.
function palette(art) {
  const teal = [], cream = [0, 0, 0], sky = [0, 0, 0];
  let creams = 0, skies = 0;
  for (let y = 0; y < 560; y += 3) {
    for (let x = 0; x < 960; x += 3) {
      const at = (y * 960 + x) * 4;
      const r = art[at], g = art[at + 1], b = art[at + 2];
      if (y > 220 && g > r + 18 && b > r + 8 && g < 205) teal.push([r, g, b, r * 0.3 + g * 0.59 + b * 0.11]);
      else if (y > 130 && r > 212 && g > 200 && b > 175) {
        cream[0] += r; cream[1] += g; cream[2] += b; creams++;
      } else if (y < 200 && r > g + 30 && r > b + 45) {
        sky[0] += r; sky[1] += g; sky[2] += b; skies++;
      }
    }
  }
  teal.sort((a, b) => a[3] - b[3]);
  const tone = (from, to, anchor) => {
    const lo = Math.floor(teal.length * from), hi = Math.floor(teal.length * to);
    if (hi - lo < 8) return anchor;
    const sum = [0, 0, 0];
    for (let i = lo; i < hi; i++) for (let c = 0; c < 3; c++) sum[c] += teal[i][c];
    return anchor.map((v, c) => mix(v, sum[c] / (hi - lo), 0.6));
  };
  const average = (sum, n, anchor) => (n > 8 ? anchor.map((v, c) => mix(v, sum[c] / n, 0.45)) : anchor);
  return {
    abyss: tone(0.0, 0.12, [13, 53, 71]),
    deep: tone(0.1, 0.35, [22, 80, 92]),
    mid: tone(0.4, 0.65, [42, 118, 118]),
    jade: tone(0.72, 0.9, [92, 148, 110]),
    glass: tone(0.9, 1.0, [142, 178, 132]),
    cream: average(cream, creams, [255, 241, 213]),
    amber: average(sky, skies, [246, 166, 106]),
    shade: [128, 164, 178],
    white: [255, 251, 234],
    sand: [184, 145, 132],
  };
}

// A stroke has no head or tail: turn `from` toward `to` by under a quarter circle.
function lean(from, to, q) {
  let turn = to - from;
  turn -= Math.PI * Math.round(turn / Math.PI);
  return from + turn * q;
}

export function ocean(buffer, art, rocks = true, camera = null) {
  const { count, frames, fps, short, byte } = read(buffer);
  if (!art || art.length !== 960 * 720 * 4) throw new RangeError('ocean: the reference must be 960x720 RGBA');
  const P = palette(art);

  // What a particle is, fixed for the whole recording: its pigment, and the clumps it belongs to,
  // read where it started so that light and shadow travel with the water.
  const K = new Float32Array(count), CLUMP = new Float32Array(count), RELIEF = new Float32Array(count);
  const TWIST = new Float32Array(count), WIDE = new Float32Array(count);
  const MASS = new Float32Array(count), LACE = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    const x = short[i * 4] / 1000, z = short[i * 4 + 1] / 1000;
    // Broad bands of tone, and the fine open weave of foam.
    MASS[i] = noise(x * 0.3 + 0.5 * noise(x * 0.7, z * 0.4) + 23, z * 0.75 + 5);
    LACE[i] = noise(x * 3.1 + 1.6 * noise(x * 1.1, z * 1.3), z * 3.7 + 41);
    const u = x * 1.7 + 1.4 * noise(x * 0.6, z * 0.7), v = z * 2.1 + 1.1 * noise(x * 0.9 + 7, z * 0.5);
    K[i] = lattice(i, 9173);
    CLUMP[i] = noise(u, v);
    RELIEF[i] = CLUMP[i] - noise(u + 0.45, v + 0.6);
    TWIST[i] = noise(x * 1.3 + 3, z * 1.6 + 11) - 0.5;
    WIDE[i] = noise(x * 0.42 + 19, z * 0.55);
  }
  // A shuffled visiting order, so equal depths do not paint in the recording's rows.
  const order = Int32Array.from({ length: count }, (_, i) => i);
  for (let i = count - 1; i > 0; i--) {
    const j = Math.floor(lattice(i, 4421) * (i + 1));
    const held = order[i]; order[i] = order[j]; order[j] = held;
  }

  const PX = new Float32Array(count), PZ = new Float32Array(count), PH = new Float32Array(count);
  const VX = new Float32Array(count), VZ = new Float32Array(count), VH = new Float32Array(count);
  const SURF = new Float32Array(count), FOAM = new Float32Array(count);

  const sum = new Float32Array(GX * GZ), weight = new Float32Array(GX * GZ);
  const field = new Float32Array(GX * GZ);

  const cap = camera ? CAMERA_CAP : CAP;
  const X = new Float32Array(cap), Y = new Float32Array(cap), DX = new Float32Array(cap), DY = new Float32Array(cap);
  const SIZE = new Float32Array(cap), R = new Float32Array(cap), G = new Float32Array(cap), B = new Float32Array(cap);
  const ALPHA = new Float32Array(cap), KEY = new Float32Array(cap), D = new Float32Array(cap);
  const next = new Int32Array(cap), head = new Int32Array(2 * SLOTS), tail = new Int32Array(2 * SLOTS);
  const tone = [0, 0, 0], froth = [0, 0, 0];
  let n = 0;
  // Camera only: the current particle's projection, how its marks fade into the distant sea, and
  // how they take the open sea's colour (rim) toward the tank's edges. veil is its thinning.
  const seen = { x: 0, y: 0, vx: 0, vy: 0, scale: 1, order: 0 };
  const axis = { x: 0, y: 0, vx: 0, vy: 0, scale: 1, order: 0 };
  const distant = [0, 1, 2].map((c) => mix(mix(P.mid[c], P.shade[c], 0.6), P.amber[c], 0.18));
  const shadow = [46, 66, 108];
  const misted = [0, 0, 0];
  const openSea = [32, 83, 98];
  const rimmed = [0, 0, 0];
  let veil = 1, haze = 0, rim = 0;
  // The screen angle of a world direction at a point.
  const along = (x, z, h, ux, uz, uh) => {
    camera.project(x, z, h, ux, uz, uh, axis);
    return Math.atan2(axis.vy, axis.vx);
  };
  // Terrain's depth is its own; 385 is the depth the old view shift leaves where it is.
  const stamp = (sort, x, y, angle, length, size, rgb, alpha, key) =>
    add(false, sort, x, y, angle, length, size, rgb, alpha, key, 385);

  const toward = (out, color, q) => {
    if (q <= 0) return;
    for (let c = 0; c < 3; c++) out[c] = mix(out[c], color[c], q);
  };

  function add(front, sort, x, y, angle, length, size, rgb, alpha, key, depth) {
    if (camera) {
      alpha *= veil;
      if (haze > 0) {
        for (let c = 0; c < 3; c++) misted[c] = mix(rgb[c], distant[c], haze);
        rgb = misted;
      }
      if (rim > 0) {
        for (let c = 0; c < 3; c++) rimmed[c] = mix(rgb[c], openSea[c], rim);
        rgb = rimmed;
      }
    }
    if (n >= cap || !(alpha > 0.02)) return;
    X[n] = x; Y[n] = y;
    DX[n] = Math.cos(angle) * length; DY[n] = Math.sin(angle) * length;
    SIZE[n] = size; ALPHA[n] = Math.min(1, alpha); KEY[n] = key; D[n] = depth;
    R[n] = clamp(rgb[0], 0, 255); G[n] = clamp(rgb[1], 0, 255); B[n] = clamp(rgb[2], 0, 255);
    next[n] = -1;
    const slot = (front ? SLOTS : 0)
      + Math.floor(clamp((sort - Z_LOW) / (Z_HIGH - Z_LOW), 0, 0.9999) * SLOTS);
    if (head[slot] < 0) head[slot] = n;
    else next[tail[slot]] = n;
    tail[slot] = n++;
  }

  // Catmull-Rom between recorded frames; its slope is the centred neighbouring-frame tangent.
  function sample(t) {
    const at = clamp((Number.isFinite(t) ? t : 0) / LOOP) * (frames - 1);
    const f1 = Math.min(Math.floor(at), Math.max(0, frames - 2));
    const f = at - f1;
    const f0 = Math.max(0, f1 - 1), f2 = Math.min(frames - 1, f1 + 1), f3 = Math.min(frames - 1, f1 + 2);
    const f2f = f * f, f3f = f2f * f;
    const a = -0.5 * f3f + f2f - 0.5 * f, b = 1.5 * f3f - 2.5 * f2f + 1;
    const c = -1.5 * f3f + 2 * f2f + 0.5 * f, d = 0.5 * f3f - 0.5 * f2f;
    // Tangents at the two neighbouring frames, per recorded frame.
    const s1 = 1 / Math.max(1, f2 - f0), s2 = 1 / Math.max(1, f3 - f1);
    // Recorded units per frame to metres per second.
    const metres = fps / 1000;
    for (let i = 0; i < count; i++) {
      const p0 = (f0 * count + i) * 4, p1 = (f1 * count + i) * 4;
      const p2 = (f2 * count + i) * 4, p3 = (f3 * count + i) * 4;
      PX[i] = (a * short[p0] + b * short[p1] + c * short[p2] + d * short[p3]) / 1000;
      PZ[i] = (a * short[p0 + 1] + b * short[p1 + 1] + c * short[p2 + 1] + d * short[p3 + 1]) / 1000;
      PH[i] = (a * short[p0 + 2] + b * short[p1 + 2] + c * short[p2 + 2] + d * short[p3 + 2]) / 1000;
      VX[i] = mix((short[p2] - short[p0]) * s1, (short[p3] - short[p1]) * s2, f) * metres;
      VZ[i] = mix((short[p2 + 1] - short[p0 + 1]) * s1, (short[p3 + 1] - short[p1 + 1]) * s2, f) * metres;
      VH[i] = mix((short[p2 + 2] - short[p0 + 2]) * s1, (short[p3 + 2] - short[p1 + 2]) * s2, f) * metres;
      SURF[i] = mix(byte[p1 * 2 + 6], byte[p2 * 2 + 6], f) / 255;
      FOAM[i] = mix(byte[p1 * 2 + 7], byte[p2 * 2 + 7], f) / 255;
    }
  }

  function survey() {
    sum.fill(0); weight.fill(0);
    for (let i = 0; i < count; i++) {
      const gx = Math.floor((PX[i] - GX0) / CELL), gz = Math.floor((PZ[i] - GZ0) / CELL);
      if (gx < 0 || gx >= GX || gz < 0 || gz >= GZ) continue;
      const w = 0.04 + SURF[i] * SURF[i];
      sum[gz * GX + gx] += PH[i] * w;
      weight[gz * GX + gx] += w;
    }
    for (let z = 0; z < GZ; z++) {
      for (let x = 0; x < GX; x++) {
        let s = 0, w = 0;
        for (let j = Math.max(0, z - 1); j <= Math.min(GZ - 1, z + 1); j++) {
          for (let i = Math.max(0, x - 1); i <= Math.min(GX - 1, x + 1); i++) {
            s += sum[j * GX + i];
            w += weight[j * GX + i];
          }
        }
        field[z * GX + x] = w > 0 ? s / w : 0;
      }
    }
  }

  function level(x, z) {
    const u = clamp((x - GX0) / CELL - 0.5, 0, GX - 1.001), v = clamp((z - GZ0) / CELL - 0.5, 0, GZ - 1.001);
    const i = Math.floor(u), j = Math.floor(v), at = j * GX + i;
    return mix(mix(field[at], field[at + 1], u - i), mix(field[at + GX], field[at + GX + 1], u - i), v - j);
  }

  // How far a particle rests on a rounded rock: well inside its footprint and barely above its top.
  function perched(x, z, h) {
    let on = 0;
    for (const [cx, cz, rx, rz, top] of ROCKS) {
      const r = Math.hypot((x - cx) / rx, (z - cz) / rz);
      if (r >= 1.2) continue;
      on = Math.max(on, (1 - smooth(0.85, 1.2, r)) * (1 - smooth(top + 0.22, top + 0.42, h)));
    }
    return on;
  }

  // Offshore of a rock's middle is hidden by it, unless the water is high enough to pour over.
  function inFront(x, z, h, key) {
    let zone = false;
    for (const [cx, cz, rx, rz, top] of ROCKS) {
      const q = (x - cx) / (rx * 1.04);
      if (q <= -1 || q >= 1) continue;
      const round = Math.sqrt(1 - q * q);
      // Only water near enough to the rock to be covered by it on screen.
      if (z < cz - rz - 2.5 || z > cz + rz + 1) continue;
      zone = true;
      if (z < cz + (key - 0.5) * 0.16 && h < top * (0.55 + 0.45 * round) + (key - 0.5) * 0.24) return false;
    }
    return zone || z >= NEAREST_ROCK;
  }

  function prepare(t, controls) {
    n = 0;
    head.fill(-1);
    const control = Number(controls?.foam ?? 1);
    const amount = clamp(Number.isFinite(control) ? control : 1, 0.3, 1.4);
    sample(t);
    survey();
    const extra = Math.min(1, COMFORT / count);
    const deepShare = Math.min(0.4, DEEP_BUDGET / count);
    if (camera) {
      camera.update(controls);
      veil = 1; haze = 0; rim = 0;
      camera.terrain(stamp);
    }

    for (let o = 0; o < count; o++) {
      const i = order[o];
      const key = K[i];
      const k1 = fract(key * 7.31 + 0.13), k2 = fract(key * 19.77 + 0.41);
      const k3 = fract(key * 43.13 + 0.77), k4 = fract(key * 71.9 + 0.29);
      const x = PX[i], z = PZ[i], h = PH[i], surface = SURF[i];
      const foam = clamp(FOAM[i] * (0.45 + 0.55 * amount));
      const depth = 165 + 26 * z;
      let sx = 480 + 64 * x, sy = depth - 59 * h;
      let taper = 1, sc = 1, kept = 1;
      if (camera) {
        // The tank ends in a wide ragged margin fixed in the world. There the sea thins particle by
        // particle, each leaving at its own place, so no translucent sheet or common edge forms.
        const ragged = 1.8 * (noise(x * 0.55 + 61, z * 0.55) - 0.5);
        // Water thrown up against the walls gives way sooner than water lying flat.
        const thrown = Math.max(0, h - 0.6);
        const side = 9 - Math.abs(x) + ragged - 0.6 * thrown;
        const sea = z + ragged - 1.1 * thrown * (1 - smooth(1.5, 5, z));
        taper = smooth(0, 3.8, side) * smooth(-0.8, 5.5, sea) * smooth(0, 1.2, 25 - z + ragged);
        const leaves = 0.12 + 0.76 * fract(key * 213.7 + 0.53);
        kept = smooth(leaves - 0.12, leaves + 0.12, taper);
        if (kept <= 0 || !camera.project(x, z, h, VX[i], VZ[i], VH[i], seen)) continue;
        sx = seen.x; sy = seen.y;
        sc = clamp(seen.scale, 0.2, 2.4);
      } else if (sx < -30 || sx > 990 || sy < -60 || sy > 750) continue;

      const here = level(x, z);
      const air = smooth(0.3, 0.85, h - here);
      const under = (1 - smooth(0.12, 0.42, surface)) * (1 - air);
      // Only some of the water below shows, as depth under the skin. Marks fade in and out at the
      // edge of their share, so nothing blinks where water surfaces or sinks.
      const chance = mix(1, Math.max(deepShare, smooth(0.15, 0.4, foam)), under);
      const presence = clamp((chance * 1.12 - fract(key * 131.7)) / 0.12);
      if (presence <= 0) continue;

      const ahead = level(x, z + 0.55), behindIt = level(x, z - 0.55);
      // Positive where the surface falls toward the shore: the face that looks at us.
      const face = smooth(0.05, 0.85, behindIt - ahead);
      const lee = smooth(0.05, 0.7, ahead - behindIt);
      const lift = smooth(0.05, 2.1, h);
      const crest = smooth(0.35, 1.3, h) * smooth(-0.12, 0.16, h - Math.max(ahead, behindIt));
      // Depth of water above the sloping beach.
      const shore = z - (18.6 - 0.38 * x);
      const over = h - 0.3 * Math.max(0, shore);
      const wash = smooth(-2.1, -0.1, shore) * (1 - smooth(0.25, 0.85, over));
      const sand = smooth(-0.3, 0.6, shore);

      const vx = camera ? seen.vx : 64 * VX[i], vy = camera ? seen.vy : 26 * VZ[i] - 59 * VH[i];
      const speed = Math.hypot(VX[i], VZ[i], VH[i]);
      // Under a camera, judged at the old picture's scale so distance does not still the water.
      const screen = Math.hypot(vx, vy) / sc;
      const energy = smooth(1.4, 5.5, speed);
      // Water left lying on a rock is only wetness: it drains from sight as it comes to rest.
      const wet = rocks ? perched(x, z, h) * (1 - smooth(0.6, 2.2, speed)) : 0;
      if (wet > 0.5 && k2 < 0.8 * wet) continue;

      const clump = CLUMP[i], relief = RELIEF[i], wide = WIDE[i], mass = MASS[i], lace = LACE[i];
      // Long fibres running up the face, fixed in the water.
      const fibre = noise(x * 4.3 + 2.4 * noise(x * 0.8, z * 0.6), h * 1.3 + z * 0.35) - 0.5;

      // Deep teal in the hollows, warming to green jade and glassy light near the top.
      const rise = clamp(0.14 + 0.82 * lift + 0.28 * (wide - 0.5) + 0.42 * fibre * (0.35 + face)
        + 0.14 * (k1 - 0.5) + 0.18 * relief + 0.42 * (mass - 0.5));
      for (let c = 0; c < 3; c++) tone[c] = mix(P.deep[c], P.mid[c], smooth(0.05, 0.48, rise));
      toward(tone, P.jade, smooth(0.45, 0.8, rise));
      toward(tone, P.glass, smooth(0.78, 1, rise) * (0.35 + 0.65 * face));
      const hollow = face * (1 - smooth(0.25, 0.68, lift + 0.2 * fibre));
      toward(tone, P.abyss, clamp(0.8 * hollow + 0.62 * under + 0.3 * smooth(0.12, 0.4, -fibre) * face));
      if (camera) {
        // Seen from the side the wave needs its weight: darker hollows, blue-violet flanks.
        toward(tone, P.abyss, 0.45 * hollow);
        const flank = smooth(0.04, 0.6, level(x + 0.55, z) - level(x - 0.55, z));
        toward(tone, shadow, 0.42 * flank * (1 - 0.5 * lift));
      }
      // Sky caught on flat water and on the backs of swells, in broken amber and rose.
      const sheen = smooth(0.56, 0.76, noise(x * 1.1 + 31, z * 2.4)) * (1 - face) * (1 - under);
      toward(tone, P.amber, sheen * (0.1 + 0.26 * lee + 0.1 * smooth(9, 17, z)) * (k2 > 0.45 ? 1 : 0.25));
      toward(tone, P.shade, smooth(0.73, 0.92, k3) * (1 - face) * (1 - under) * 0.35);

      // Air is beaten into exposed water that moves fast: most where it climbs, and where
      // whitewater runs on into the shallows.
      const exposed = smooth(0.5, 0.85, surface) * (1 - wet);
      const foaming = smooth(0.03, 0.3, foam);
      const upward = smooth(0.25, 2.2, VH[i]);
      const runIn = smooth(0.6, 2.8, VZ[i]) * smooth(-3.8, -1.2, shore);
      const aerate = exposed * foaming * amount * Math.min(1, 0.45 * energy + 0.7 * upward + 0.65 * runIn);

      // Cream gathers in clumps: by the particle's own foam, more readily along a crest.
      let gather = foam + 0.55 * (clump - 0.5) + 0.34 * relief + 0.2 * crest * amount
        - 0.14 * face * (1 - smooth(0.4, 0.8, lift)) + 0.1 * (k2 - 0.5) + 0.17 * aerate;
      // Under a camera, white stays where the water breaks and churns, in broken patches.
      let churn = 1;
      if (camera) {
        churn = Math.max(smooth(1.1, 3.4, speed), crest, upward);
        gather += 0.42 * (noise(x * 0.85 + 3, z * 0.75 + 17) - 0.55) - 0.2 * (1 - churn);
      }
      // Foam is lace: holes of blue water travel inside it, closing only where it is thickest.
      const open = smooth(0.3, 0.64, lace + 0.45 * (foam - 0.65) + 0.14 * (k4 - 0.5) + 0.08 * aerate);
      let cream = smooth(0.26, 0.66, gather) * smooth(0.02, 0.18, foam + 0.1 * crest) * (1 - 0.65 * under)
        * (0.1 + 0.9 * open) * (1 - 0.8 * wet);
      // Under a camera the lip's foam breaks into patches with green water showing between them.
      let lip = 0;
      if (camera) {
        lip = crest * (1 - air) * smooth(0.36, 0.62, noise(x * 2.3 + 47, z * 2.7 + h));
        cream *= (1 - 0.7 * lip) * (0.35 + 0.65 * taper);
      }

      // Ivory belongs to water truly in the air, and to a scattering of the fastest foaming skin.
      const flying = exposed * Math.max(air, smooth(0.9, 1.9, h) * energy);
      const racing = exposed * foaming * smooth(1.8, 4.2, speed) * smooth(0.45, 0.8, k2)
        * (1 - face * (1 - smooth(0.3, 0.65, lift)));
      let glint = Math.min(1, Math.max(flying * (0.75 + 0.25 * energy), 0.8 * racing) * (0.7 + 0.3 * amount));
      if (camera) glint *= 0.45 + 0.35 * churn;

      const sunlit = smooth(-0.14, 0.12, relief + 0.14 * crest + 0.08 * (h - here));
      for (let c = 0; c < 3; c++) froth[c] = mix(P.shade[c], P.cream[c], 0.18 + 0.82 * sunlit);
      toward(froth, P.white, smooth(0.6, 0.95, gather) * sunlit * 0.75);
      toward(froth, P.amber, smooth(0.54, 0.8, noise(x * 1.9 + 5, z * 1.7)) * sunlit * 0.3 + (k4 > 0.94 ? 0.3 : 0));
      toward(tone, froth, cream * (0.8 + 0.2 * k1));
      if (camera) toward(tone, P.jade, 0.6 * lip);
      toward(tone, P.sand, wash * (1 - cream) * 0.45);
      // The thin runout mirrors the evening sky in broken warm streaks.
      const mirror = wash * (1 - cream) * smooth(0.4, 0.66, noise(x * 0.9 + 13, z * 4.2));
      toward(tone, k1 > 0.35 || camera ? P.amber : P.cream, mirror * (camera ? 0.5 : 0.7));

      const grain = (k3 - 0.5) * 15 + (fibre + wide - 0.5) * 7;
      for (let c = 0; c < 3; c++) tone[c] += grain * (1 - 0.55 * cream) + (c === 0 ? 1 : c === 2 ? -1 : 0) * (k2 - 0.5) * 7;
      toward(tone, P.white, glint * (0.72 + 0.23 * k1));

      // Dabs lie flat where the water rests and follow its path where it moves.
      let settled = TWIST[i] * 0.7 + (k1 - 0.5) * 0.22 - 0.06;
      // Under a camera resting strokes lie across the sea, along its own lateral axis.
      if (camera) settled = lean(0, along(x, z, h, 1, 0, 0), 1) + TWIST[i] * 0.85 + (k1 - 0.5) * 0.3;
      let angle = settled;
      const moving = smooth(14, 110, screen);
      if (moving > 0) angle = lean(settled, Math.atan2(vy, vx), moving);
      // On the standing face the strokes climb and roll over with its form.
      const climb = face * (1 - moving * 0.65) * (1 - cream);
      // A camera sees that form for itself; a fixed screen angle would comb it upright.
      if (!camera) angle = mix(angle, -1.02 + 0.65 * smooth(0.55, 1, lift) + TWIST[i] * 0.7, climb * 0.8);
      else if (climb > 0.05) {
        const down = along(x, z, h, 0, 1, (ahead - behindIt) / 1.1) + TWIST[i] * 0.9;
        angle = lean(angle, down, climb * 0.35);
      }

      const offshore = camera ? 1 : smooth(-0.5, 3.5, z);
      const front = !camera && rocks && inFront(x, z, h, k1);
      // Spray is painted after the water just shoreward of it, so dark skin does not bury it.
      let sort = z + 0.32 * Math.max(0, h) + (k2 - 0.5) * 0.24 - 0.3 * under + 0.75 * glint;
      if (camera) {
        // The camera's depth, a little ahead of the sand it lies on.
        sort = seen.order + 0.12 + (k2 - 0.5) * 0.14 - 0.18 * under + 0.35 * glint;
        veil = kept;
        // Distance softens flat water only, and not at the rim, where it would band grey.
        haze = 0.36 * (1 - smooth(-2, 15, seen.order)) * taper * taper
          * (1 - 0.8 * Math.max(crest, smooth(0.3, 1.1, h)));
        rim = (1 - taper) * (1 - glint);
      }
      const loose = air * smooth(0.04, 0.3, foam);

      // Fine tapered strokes, mostly short with a few long ones.
      let length = 8 + 13 * k3 * k3 + 8 * energy + 5 * climb;
      let size = 1.6 + 1.5 * k4 * k4 + 0.5 * wide + 0.7 * under;
      // Foam: small airy touches, a few of them loaded.
      length = mix(length, 3.5 + 8 * k2 * k2 + 6 * energy, cream);
      size = mix(size, 0.9 + 2.3 * k4 * k4 * k4 + 0.6 * clump, cream);
      // Water leaving the surface breaks into small energetic flecks.
      length = mix(length, 2 + 3 * k3 + 6 * energy, loose);
      size = mix(size, 0.55 + 1.5 * k4 * k4 * k4, loose);
      // On the beach, long slender streaks lie along the shoreline.
      length = mix(length, 8 + 17 * k3 * k3, wash * (1 - loose));
      size = mix(size, 0.7 + 1.1 * k4 * k4, wash * (1 - loose));
      if (!camera) angle = mix(angle, -0.153 + TWIST[i] * 0.18, sand * wash);
      else if (sand * wash > 0) angle = lean(angle, along(x, z, h, 1, -0.38, 0) + TWIST[i] * 0.3, sand * wash);
      size *= 1 - 0.55 * wet;
      // Nearness: offsets and strokes grow with it, stretched strokes a little less than their width.
      const spread = camera ? sc : 1;
      if (camera) {
        length *= 0.88 * sc;
        size *= Math.pow(sc, 0.9);
        // Water in flight close to the lens stays a fleck, not a great white slab.
        const flight = clamp(Math.max(loose, glint, air));
        length = mix(length, Math.min(length, 9 + 3 * k3), flight);
        size = mix(size, Math.min(size, 2.1 + 0.8 * k4), flight);
      }
      const depthArg = camera ? 385 : depth;
      const alpha = (0.95 - 0.22 * under - 0.12 * loose) * (1 - wash * (0.55 - 0.25 * cream))
        * (1 - 0.45 * sand * (1 - 0.4 * cream)) * (1 - cream * (0.1 + 0.3 * k1))
        * (1 - 0.88 * wet) * (0.3 + 0.7 * offshore);

      add(front, sort, sx + (k2 - 0.5) * 4.6 * spread, sy + (k3 - 0.5) * 3.8 * spread, angle, length, size, tone,
        mix(alpha, 0.97, glint) * presence, key, depthArg);

      // A broad soft bed of water beneath some of the skin closes the gaps where it stretches.
      // None at a camera's rim: its broad translucent marks would pile into fog there.
      if (k3 < 0.36 * extra && under < 0.7 && loose < 0.3 && wet < 0.2 && cream < 0.6 && taper > 0.8) {
        for (let c = 0; c < 3; c++) froth[c] = mix(tone[c], P.deep[c], 0.25 * cream) * (0.9 + 0.12 * mass);
        add(front, sort - (camera ? 0.08 : 0.45), sx + (k1 - 0.5) * 9 * spread, camera ? sy + (2.5 + (k4 - 0.5) * 6) * sc : sy + 2.5 + (k4 - 0.5) * 6,
          camera ? lean(settled, angle, 0.7) : mix(settled, angle, 0.7),
          (18 + 16 * k2 * k2) * (camera ? 0.8 * sc : 1), (3.2 + 2 * k4) * spread, froth,
          0.56 * (1 - wash) * (1 - sand) * (1 - loose) * (1 - glint) * (0.25 + 0.75 * offshore) * presence,
          k4, depthArg);
      }

      // Loaded highlights on the sunward side of the clumps, warm along the breaking crest.
      if (cream > 0.45 && k1 > 1 - 0.3 * extra * clamp(amount) && loose < 0.6) {
        for (let c = 0; c < 3; c++) froth[c] = mix(P.cream[c], P.white[c], k2);
        toward(froth, P.amber, k4 > 0.66 ? 0.24 : 0);
        add(front, sort + (camera ? 0.08 : 0.3),
          camera ? sx + (-2.2 + (k3 - 0.5) * 6) * sc : sx - 2.2 + (k3 - 0.5) * 6,
          camera ? sy - (2.8 + 2 * k2 * crest) * sc : sy - 2.8 - 2 * k2 * crest, angle + (k4 - 0.5) * 0.7,
          (3 + 7 * k3) * spread, (0.65 + 1.3 * k4 * k4) * spread, froth,
          cream * sunlit * (0.55 + 0.4 * k2) * (1 - 0.6 * wash) * (camera ? 0.3 + 0.5 * churn : 1), k2, depthArg);
      }

      // Light along the carried crest before it breaks: fast skin water standing above its neighbours.
      const carried = crest * smooth(2, 4.2, speed) * smooth(0.5, 0.85, surface) * (1 - wet);
      if (carried > 0.1 && k2 < 0.5 * extra) {
        for (let c = 0; c < 3; c++) froth[c] = mix(P.glass[c], P.cream[c], 0.45 + 0.55 * k4);
        add(front, sort + (camera ? 0.06 : 0.2), sx + (k4 - 0.5) * 3 * spread, camera ? sy - (1.5 + 2 * k3) * sc : sy - 1.5 - 2 * k3, angle,
          (5 + 9 * k3) * spread, (0.55 + 0.8 * k1 * k1) * spread, froth,
          carried * (0.55 + 0.45 * k1), k1, depthArg);
      }

      // Spindrift: fast, exposed, foaming water high above the sea throws a fine ivory fleck.
      const lifted = Math.max(air, smooth(0.65, 1.6, h));
      const drift = lifted * smooth(1.5, 3.9, speed) * smooth(0.02, 0.3, foam) * exposed;
      if (drift > 0.08 && k4 < 0.95 * extra * amount) {
        for (let c = 0; c < 3; c++) froth[c] = mix(P.white[c], k1 > 0.86 ? P.amber[c] : P.cream[c], 0.08 + 0.26 * k2);
        const back = 0.012 + 0.045 * k2;
        // Under a camera the fleck points down its projected flight, whatever the view.
        add(front, sort + (camera ? 0.12 : 0.5), sx - vx * back + (k1 - 0.5) * 5 * spread,
          camera ? sy - vy * back + ((k3 - 0.5) * 5 - 2 * k1) * sc : sy - vy * back + (k3 - 0.5) * 5 - 2 * k1,
          camera ? Math.atan2(vy, vx) : angle,
          camera ? Math.min((1 + 6 * energy * k3 * k3) * sc, 9) : 1 + 6 * energy * k3 * k3,
          camera ? Math.min((0.55 + 1.35 * k2 * k2 * k2) * 0.85 * sc, 2.4) : 0.55 + 1.35 * k2 * k2 * k2, froth,
          Math.min(1, 1.6 * drift) * (0.6 + 0.4 * k3), k3, depthArg);
      }
    }
  }

  function paint(side, put) {
    for (let slot = side * SLOTS; slot < (side + 1) * SLOTS; slot++) {
      for (let p = head[slot]; p >= 0; p = next[p]) {
        put(X[p], Y[p], DX[p], DY[p], SIZE[p], R[p], G[p], B[p], ALPHA[p], KEY[p], D[p]);
      }
    }
  }

  const api = {
    depth: true,
    ocean: true,
    prepare,
    back: (put) => paint(0, put),
    front: (put) => paint(1, put),
  };
  // Nothing sorts to the front under a camera, and its terrain stands in for the rock cards.
  if (camera) Object.assign(api, { camera, hideRocks: true });
  return api;
}
