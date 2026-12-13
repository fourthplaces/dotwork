// Headland: a perspective camera on Riptide's own water, with the basin's real ground under it.
// headland(art) => { update(controls), project(x, z, h, vx, vz, vh, out), terrain(stamp), horizon }.
// World metres: x lateral, z toward the shore, h up. Screen is the 960x720 picture. `order` is depth
// toward the camera (higher is nearer), shared by water and ground so both sort together.

const RADIUS = 21.65, FOCAL = 1190, PIVOT_Z = 11, CX = 480, CY = 455, MARGIN = 36;
const RAD = Math.PI / 180;
const ROCK_DABS = 15000, SAND_UNDER = 5000, SAND_FINE = 10000;

// basin.cpp's boulders, run with LEDGE=1.
const ROCKS = [
  { x: -4.76, z: 14.62, rx: 2.65, rz: 2.05, top: 1.48, phase: 0.7 },
  { x: 5.0, z: 13.08, rx: 2.68, rz: 2.16, top: 1.78, phase: 2.9 },
  { x: 1.3, z: 16.77, rx: 0.88, rz: 0.8, top: 0.5, phase: 4.4 },
  { x: 0.27, z: 14.08, rx: 0.76, rz: 0.69, top: 0.5, phase: 1.9 },
];

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};

function hash(a, b = 0, c = 0) {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul((b | 0) + 0x165667b1, 0x85ebca6b)
    ^ Math.imul((c | 0) + 0x2545f491, 0xc2b2ae35);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = smooth(0, 1, x - i), fy = smooth(0, 1, y - j);
  return mix(mix(hash(i, j), hash(i + 1, j), fx), mix(hash(i, j + 1), hash(i + 1, j + 1), fx), fy);
}

const shoreline = (x) => 18.6 - 0.38 * x;

function bed(x, z) {
  const shore = shoreline(x);
  if (z <= 7) return -1.8;
  if (z <= 13) return mix(-1.8, -0.55, smooth(7, 13, z));
  if (z <= shore) return mix(-0.55, 0, (z - 13) / (shore - 13));
  return 0.3 * (z - shore);
}

function exactGround(x, z) {
  const base = bed(x, z);
  let g = base;
  for (const r of ROCKS) {
    const a = (x - r.x) / r.rx, b = (z - r.z) / r.rz;
    let rho = Math.hypot(a, b);
    if (rho > 1.35) continue;
    const th = Math.atan2(b, a);
    rho /= 1 + 0.08 * Math.sin(3 * th + r.phase) + 0.05 * Math.sin(5 * th + 2.3 * r.phase);
    if (rho >= 1) continue;
    let s = (1 - rho * rho) ** 0.6;
    const w = r.rx > 2 ? smooth(0, -0.25, b) : 0;
    if (w > 0) s = mix(s, (1 - rho ** 5) ** 0.35, w);
    const lump = (0.06 * Math.sin(3.7 * x + r.phase) * Math.sin(4.3 * z)
      + 0.025 * Math.sin(8.1 * x - 5.3 * z + r.phase)) * s * (1 + 0.6 * w);
    const tilt = (0.13 * a + 0.07 * b) * s;
    let top = base + (r.top - base) * s + lump - tilt;
    if (w > 0) top = Math.min(top, r.top + 0.12);
    g = Math.max(g, top);
  }
  return g;
}

// Colours of a region of the painting, dark to light: each tone is a slice of its warm pixels,
// steadied by an anchor.
function ramp(art, boxes, warm, anchors) {
  const found = [];
  for (const [x0, y0, x1, y1] of boxes) {
    for (let y = y0; y < y1; y += 3) {
      for (let x = x0; x < x1; x += 3) {
        const at = (y * 960 + x) * 4;
        const r = art[at], g = art[at + 1], b = art[at + 2];
        if (r > b + warm) found.push([r, g, b, r * 0.3 + g * 0.59 + b * 0.11]);
      }
    }
  }
  found.sort((a, b) => a[3] - b[3]);
  return anchors.map(([quantile, anchor]) => {
    const lo = Math.floor(found.length * Math.max(0, quantile - 0.08));
    const hi = Math.floor(found.length * Math.min(1, quantile + 0.08));
    if (hi - lo < 8) return anchor;
    const sum = [0, 0, 0];
    for (let i = lo; i < hi; i++) for (let c = 0; c < 3; c++) sum[c] += found[i][c];
    return anchor.map((v, c) => mix(v, sum[c] / (hi - lo), 0.6));
  });
}

function toward(out, color, q) {
  if (q > 0) for (let c = 0; c < 3; c++) out[c] = mix(out[c], color[c], q);
}

// A dab is a fixed world segment with its paint. Surface normals are kept for rocks only.
function dabs(capacity) {
  const list = {
    n: 0,
    ends: new Float32Array(capacity * 6), // x, z, h of each end
    normal: new Float32Array(capacity * 3), // x, z, h
    width: new Float32Array(capacity), alpha: new Float32Array(capacity), key: new Float32Array(capacity),
    bias: new Float32Array(capacity),
    rgb: new Uint8ClampedArray(capacity * 3),
  };
  list.add = (x, z, h, tx, tz, th, width, rgb, alpha, key, bias, nx = 0, nz = 0, nh = 0) => {
    const i = list.n++;
    list.ends.set([x - tx, z - tz, h - th, x + tx, z + tz, h + th], i * 6);
    list.normal.set([nx, nz, nh], i * 3);
    list.rgb.set(rgb, i * 3);
    list.width[i] = width; list.alpha[i] = alpha; list.key[i] = key; list.bias[i] = bias;
  };
  return list;
}

// The painted stone: broad tilted plates laid over the solver's boulders, chipped along their seams and
// flattened a little on top. It never leaves the simulated surface by more than RELIEF metres, so the
// water still meets and hides the rock where it should.
const RELIEF = 0.12, PLATE = 0.85;

function chipper() {
  const planes = new Map();
  function planeAt(a, b) {
    const seed = (Math.imul(a, 73856093) ^ Math.imul(b, 19349663)) | 0;
    let p = planes.get(seed);
    if (!p) {
      const x = (a + 0.15 + 0.7 * hash(seed, 41)) * PLATE, z = (b + 0.15 + 0.7 * hash(seed, 42)) * PLATE;
      const e = 0.12;
      let gx = (exactGround(x + e, z) - exactGround(x - e, z)) / (2 * e);
      let gz = (exactGround(x, z + e) - exactGround(x, z - e)) / (2 * e);
      const steep = Math.min(1, 1.5 / (Math.hypot(gx, gz) || 1));
      gx *= 0.7 * steep; gz *= 0.7 * steep;
      p = { x, z, gx, gz, h: exactGround(x, z) - 0.04 + 0.1 * (hash(seed, 43) - 0.5) };
      planes.set(seed, p);
    }
    return p;
  }
  // The painted height at (x, z), and the slope of the plate it lies on.
  return (x, z) => {
    const i = Math.floor(x / PLATE), j = Math.floor(z / PLATE);
    let first = 9, second = 9, plate;
    for (let b = j - 1; b <= j + 1; b++) {
      for (let a = i - 1; a <= i + 1; a++) {
        const p = planeAt(a, b);
        const d = Math.hypot(p.x - x, p.z - z);
        if (d < first) { second = first; first = d; plate = p; } else if (d < second) second = d;
      }
    }
    const g = exactGround(x, z);
    const flat = plate.h + plate.gx * (x - plate.x) + plate.gz * (z - plate.z);
    const chip = 0.06 * (1 - smooth(0, 0.16, second - first));
    const offset = clamp(flat - g - chip, -RELIEF, RELIEF) * smooth(0.02, 0.3, g - bed(x, z));
    return { h: g + offset, gx: plate.gx, gz: plate.gz };
  };
}

// Broad stone planes: the nearest of scattered points, and how close the seam to the next one is.
function facet(x, z, h) {
  const u = x / 0.82, v = z / 0.82, w = h / 0.66;
  const i = Math.floor(u), j = Math.floor(v), k = Math.floor(w);
  let first = 9, second = 9, id = 0;
  for (let c = k - 1; c <= k + 1; c++) {
    for (let b = j - 1; b <= j + 1; b++) {
      for (let a = i - 1; a <= i + 1; a++) {
        const seed = (Math.imul(a, 73856093) ^ Math.imul(b, 19349663) ^ Math.imul(c, 83492791)) | 0;
        const d = Math.hypot(a + hash(seed, 1) - u, b + hash(seed, 2) - v, c + hash(seed, 3) - w);
        if (d < first) { second = first; first = d; id = seed; } else if (d < second) second = d;
      }
    }
  }
  return { id, seam: second - first };
}

function rocksDabs(art) {
  // Low slices of the painting's stones: burnt umber, not the bright flecks of foam and sky around them.
  const [crevice, shade, mid, sun, glow] = ramp(art, [[660, 400, 955, 560], [0, 470, 300, 585]], 8, [
    [0.06, [40, 25, 34]], [0.16, [62, 40, 42]], [0.34, [88, 55, 43]], [0.54, [118, 73, 49]], [0.74, [172, 108, 62]],
  ]);
  const plum = [55, 34, 54];
  const painted = chipper();
  const list = dabs(ROCK_DABS);
  // Cells of each footprint that are bare stone, weighted by the surface they carry.
  const STEP = 0.06, cells = [];
  let total = 0;
  for (const r of ROCKS) {
    for (let z = r.z - 1.3 * r.rz; z < r.z + 1.3 * r.rz; z += STEP) {
      for (let x = r.x - 1.3 * r.rx; x < r.x + 1.3 * r.rx; x += STEP) {
        const g = exactGround(x, z);
        if (g < bed(x, z) + 0.015 || g < -0.3) continue;
        const gx = (exactGround(x + STEP / 2, z) - exactGround(x - STEP / 2, z)) / STEP;
        const gz = (exactGround(x, z + STEP / 2) - exactGround(x, z - STEP / 2)) / STEP;
        total += Math.min(8, Math.hypot(1, gx, gz));
        cells.push([x, z, total]);
      }
    }
  }
  const light = [-0.62, 0.38, 0.68]; // x, z, h
  const tone = [0, 0, 0];
  for (let k = 0, at = 0; k < ROCK_DABS; k++) {
    const target = ((k + hash(k, 11)) / ROCK_DABS) * total;
    while (at < cells.length - 1 && cells[at][2] < target) at++;
    const x = cells[at][0] + (hash(k, 12) - 0.5) * STEP * 1.4;
    const z = cells[at][1] + (hash(k, 13) - 0.5) * STEP * 1.4;
    const stone = painted(x, z);
    const h = stone.h;
    const e = 0.035;
    const gx = (exactGround(x + e, z) - exactGround(x - e, z)) / (2 * e);
    const gz = (exactGround(x, z + e) - exactGround(x, z - e)) / (2 * e);
    const len = Math.hypot(1, gx, gz);
    const nx = -gx / len, nz = -gz / len, nh = 1 / len;

    // The bed layer: a fifth of the marks, broad and darker, closes the gaps.
    const under = k % 5 === 0;
    const f = facet(x, z, h);
    // Light falls on the plate, not on every round turn of the boulder under it.
    const plateLen = Math.hypot(1, stone.gx, stone.gz);
    const fx = mix(nx, -stone.gx / plateLen, 0.7) + (hash(f.id, 4) - 0.5) * 0.7;
    const fz = mix(nz, -stone.gz / plateLen, 0.7) + (hash(f.id, 5) - 0.5) * 0.7;
    const fh = mix(nh, 1 / plateLen, 0.7) + (hash(f.id, 6) - 0.5) * 0.35;
    const lit = clamp((fx * light[0] + fz * light[1] + fh * light[2]) / (Math.hypot(fx, fz, fh) || 1));
    const value = clamp(0.06 + 0.94 * lit + 0.16 * (hash(f.id, 7) - 0.5) + 0.08 * (noise(x * 4.1, z * 4.1 + h * 5) - 0.5));
    const upper = smooth(0.45, 0.85, nh);
    for (let c = 0; c < 3; c++) tone[c] = mix(shade[c], mid[c], smooth(0.22, 0.66, value));
    toward(tone, sun, smooth(0.66, 0.92, value) * (0.35 + 0.65 * upper));
    // Copper only where a lit top breaks over an edge.
    const edge = 1 - smooth(0.08, 0.3, f.seam);
    toward(tone, glow, smooth(0.62, 0.9, value) * upper * edge * (hash(k, 14) > 0.4 ? 0.95 : 0.3));
    toward(tone, plum, 0.75 * (1 - smooth(0.15, 1.05, h)) * (1 - 0.5 * smooth(0.6, 0.9, value)));
    toward(tone, crevice, (1 - smooth(0.04, 0.13, f.seam)) * (1 - upper * value) * (0.5 + 0.35 * hash(k, 15)));
    // Wet feet.
    toward(tone, crevice, 0.82 * (1 - smooth(0.04, 0.42, h)) + (under ? 0.2 : 0));
    const grain = (hash(k, 16) - 0.5) * 9;
    for (let c = 0; c < 3; c++) tone[c] += grain;

    // Strokes run across each plane, lying in the surface.
    const turn = hash(f.id, 8) * Math.PI + (hash(k, 17) - 0.5) * 0.3;
    let tx = Math.cos(turn), tz = Math.sin(turn);
    let th = gx * tx + gz * tz;
    const half = (under ? 0.13 : 0.055 + 0.065 * hash(k, 18) ** 2) / Math.hypot(tx, tz, th);
    tx *= half; tz *= half; th *= half;
    list.add(x, z, h, tx, tz, th, under ? 0.066 : 0.024 + 0.022 * hash(k, 19), tone,
      0.97, hash(k, 20), under ? -0.12 : 0.04, nx, nz, nh);
  }
  return list;
}

function sandDabs(art) {
  const [dark, damp, gold, peach, light] = ramp(art, [[480, 650, 950, 718]], 20, [
    [0.08, [132, 88, 70]], [0.28, [184, 122, 86]], [0.52, [216, 146, 90]], [0.75, [236, 168, 104]], [0.93, [250, 200, 142]],
  ]);
  const sheen = [184, 142, 140]; // the mauve sky lying on wet sand
  const count = SAND_UNDER + SAND_FINE;
  const list = dabs(count);
  const tone = [0, 0, 0];
  for (let k = 0; k < count; k++) {
    const under = k < SAND_UNDER;
    // A low-discrepancy scatter, roughened: even cover with no rows.
    const n = under ? k + 1 : k - SAND_UNDER + 1;
    const a = (n * 0.7548776662 + hash(k, 31) * 0.012) % 1;
    const b = (n * 0.5698402909 + hash(k, 32) * 0.012) % 1;
    const x = -15.5 + 31 * a;
    const far = Math.max(2.5, 30 - shoreline(x));
    const off = -0.55 + (far + 0.55) * b ** 1.3;
    const z = shoreline(x) + off;
    // The beach as simulated, levelling into a low berm up where the camera stands.
    const h = (off < 0 ? bed(x, z) : off < 3 ? 0.3 * off : 0.9 + 0.06 * (off - 3)) + 0.012;

    const broad = noise(x * 0.55 + 4, z * 0.8), drift = noise(x * 0.9 - z * 0.5, off * 3.2 + 17);
    const value = clamp(0.5 + 0.75 * (broad - 0.5) + 0.6 * (drift - 0.5) + 0.3 * (hash(k, 33) - 0.5));
    for (let c = 0; c < 3; c++) tone[c] = mix(damp[c], gold[c], smooth(0.15, 0.48, value));
    toward(tone, peach, smooth(0.48, 0.7, value));
    toward(tone, light, smooth(0.72, 0.92, value));
    // Wet sand by the water, with broken gleams of the sky.
    const wet = 1 - smooth(0.15, 0.95, off + 0.5 * (broad - 0.5));
    toward(tone, damp, wet * 0.65);
    toward(tone, sheen, wet * smooth(0.55, 0.78, noise(x * 1.3, off * 7)) * 0.6);
    // Pebbles and shell grit.
    const speck = !under && hash(k, 34);
    if (speck > 0.955) toward(tone, dark, 0.65);
    else if (speck > 0.93) toward(tone, light, 0.5);
    // Quieter than the sky: a little of the orange drawn out.
    const luma = tone[0] * 0.3 + tone[1] * 0.59 + tone[2] * 0.11;
    const grain = (hash(k, 35) - 0.5) * 9;
    for (let c = 0; c < 3; c++) tone[c] = mix(tone[c], luma, 0.16) * 0.95 + grain;

    const pebble = speck > 0.955;
    const turn = -0.36 + (noise(x * 0.7, z * 0.7) - 0.5) * 0.7 + (hash(k, 36) - 0.5) * 0.45;
    const half = pebble ? 0.035 : under ? 0.34 : 0.08 + 0.13 * hash(k, 37) ** 2;
    const tx = Math.cos(turn) * half, tz = Math.sin(turn) * half;
    const th = z > shoreline(x) && off < 3 ? 0.3 * (tz + 0.38 * tx) : 0;
    const alpha = smooth(-0.55, 0.05, off) * (under ? 0.98 : 0.9);
    list.add(x, z, h, tx, tz, th, under ? 0.085 : pebble ? 0.035 : 0.022 + 0.025 * hash(k, 38), tone,
      alpha, hash(k, 39), under ? -0.2 : -0.06);
  }
  return list;
}

export function headland(art) {
  if (!art || art.length !== 960 * 720 * 4) throw new RangeError('headland: the reference must be 960x720 RGBA');
  const ground = [sandDabs(art), rocksDabs(art)];
  let cos = 1, sin = 0, ce = 1, se = 0;

  function update(controls) {
    const angle = (value, fallback, lo, hi) => {
      const v = Number(value ?? fallback);
      return clamp(Number.isFinite(v) ? v : fallback, lo, hi) * RAD;
    };
    const a = angle(controls?.yaw, -29, -42, 42), e = angle(controls?.elevation, 15, 10, 24);
    cos = Math.cos(a); sin = Math.sin(a); ce = Math.cos(e); se = Math.sin(e);
  }

  function project(x, z, h, vx, vz, vh, out) {
    const across = cos * x - sin * (z - PIVOT_Z);
    const near = sin * x + cos * (z - PIVOT_Z);
    const rise = ce * near + se * h;
    const away = RADIUS - rise;
    const behind = !(away > 1.5);
    const m = FOCAL / Math.max(1.5, away);
    const down = se * near - ce * h;
    const vAcross = cos * vx - sin * vz;
    const vNear = sin * vx + cos * vz;
    const vm = behind ? 0 : (m * (ce * vNear + se * vh)) / away;
    out.x = CX + across * m;
    out.y = CY + down * m;
    out.vx = vAcross * m + across * vm;
    out.vy = (se * vNear - ce * vh) * m + down * vm;
    out.scale = m / 64;
    out.order = PIVOT_Z + rise;
    return !behind && out.x >= -MARGIN && out.x <= 960 + MARGIN && out.y >= -MARGIN && out.y <= 720 + MARGIN;
  }

  const a = {}, b = {}, rgb = [0, 0, 0];

  function terrain(stamp) {
    // Where the camera stands, to drop the stone faces turned away from it.
    const eyeX = sin * RADIUS * ce, eyeZ = PIVOT_Z + cos * RADIUS * ce, eyeH = RADIUS * se;
    for (const list of ground) {
      const { ends, normal, width, alpha, key, bias } = list;
      for (let i = 0; i < list.n; i++) {
        const p = i * 6, q = i * 3;
        const nx = normal[q], nz = normal[q + 1], nh = normal[q + 2];
        if (nh) {
          const dx = eyeX - ends[p], dz = eyeZ - ends[p + 1], dh = eyeH - ends[p + 2];
          if (nx * dx + nz * dz + nh * dh < -0.12 * Math.hypot(dx, dz, dh)) continue;
        }
        const seenA = project(ends[p], ends[p + 1], ends[p + 2], 0, 0, 0, a);
        const seenB = project(ends[p + 3], ends[p + 4], ends[p + 5], 0, 0, 0, b);
        if (!seenA && !seenB) continue;
        const sx = b.x - a.x, sy = b.y - a.y;
        const m = (a.scale + b.scale) * 32;
        rgb[0] = list.rgb[q]; rgb[1] = list.rgb[q + 1]; rgb[2] = list.rgb[q + 2];
        stamp((a.order + b.order) / 2 + bias[i], (a.x + b.x) / 2, (a.y + b.y) / 2, Math.atan2(sy, sx),
          clamp(Math.hypot(sx, sy), 2.5, 48), clamp(width[i] * m, 0.7, 8), rgb, alpha[i], key[i]);
      }
    }
  }

  return {
    update,
    project,
    terrain,
    get horizon() { return CY - (FOCAL * se) / ce; },
  };
}
