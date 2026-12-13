/* ============================================================
   LIVING LANTERNS: the glade's golden insects take wing, among layers of painted grass.

   lanterns(scene, config, depths) -> { frame(base, t, still), flight(j, t), ids, grass, replaced }
   config = { lights: [[x, y, r, z], ...], ground: 405, bands: 7 }, in 960 x 720; z .45 far, 0 near.

   frame() takes the scene's stroke frame and returns a reused one with grass and lanterns added,
   already far to near (`sorted: true`). `ids[row]` is the row's stable source mark: the scene's
   marks first, then grass, then each lantern's dabs. Where a light was painted, neighbouring dark
   forest paint is borrowed, so nothing glows behind once it has flown. Pure; dabs only.
   ============================================================ */

const TAU = Math.PI * 2, ZONE = 2.3, CELL = 24, HALO = 36, CORE = 14, DABS = HALO + CORE, SEGMENTS = 4;
const Z_NEAR = 0.012, Z_FAR = 0.36, Z_BACK = 0.31, Z_FRONT = 0.028;
const BLADES = [[16, 43, 53], [24, 55, 56], [42, 76, 62], [88, 86, 42]];
// (the added rows' own stretch of the sequence, far past any scene mark's)
const KEYS = 0x800000;
// (odd multiplier permutes 24-bit integers exactly in Float32, as in picture-field)
const markKey = i => ((Math.imul(i, 0x9e3779b1) + 17357) & 0xffffff) / 0x1000000;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const hash = (i, s) => {
  const v = Math.sin(i * 12.9898 + s * 78.233) * 43758.5453;
  return v - Math.floor(v);
};
const luma = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;
// (how large a thing looks at a depth)
const scaleAt = z => 1.35 - 2 * z;

// (grass: tuft spacing, height against the old tall blades, and each fleck's weight, root to fine tip)
const TUFT = 38, SHORT = 0.52, TAPER = [1.08, 0.82, 0.52, 0.24];

/** every blade's flecks, settled once: [root x, root y, height, lean, phase, u, end, shift, z, size, r, g, b] */
function sow(ground, bands) {
  const out = [];
  for (let band = 0, id = 0; band < bands; band++) {
    const q = bands > 1 ? band / (bands - 1) : 1, count = Math.round(244 - 163 * q);
    const rootY = ground + 12 + (723 - ground) * q ** 1.25;
    for (let j = 0; j < count; j++, id++) {
      // (stratified across the page, each band offset from the last)
      const spread = ((j + hash(id, 1)) / count) * 1000 - 20;
      // (gathered into small uneven tufts: each has its own heart, off centre, and its own tilt)
      const tuft = Math.floor((spread + band * 17) / TUFT);
      const heart = (tuft + 0.2 + 0.6 * hash(tuft, band + 40)) * TUFT - band * 17;
      const x = spread + (heart - spread) * (0.25 + 0.3 * hash(tuft, band + 41));
      const side = Math.min(1, Math.abs(x - 480) / 480);
      // (pockets between clusters of uneven width, and an open middle to the glade)
      const clump = Math.floor((x + 19 * Math.sin(x * 0.029 + band * 3.1) + band * 23) / 55);
      if (hash(clump, band + 20) < 0.16 && hash(id, 11) < 0.85) continue;
      if (hash(id, 10) < 0.45 * clamp(1 - Math.abs(x - 480) / 300, 0, 1)) continue;
      const height = SHORT * (11 + 92 * q ** 1.6) * (0.65 + 0.7 * hash(id, 2)) * (1 - q * 0.45 * (1 - side));
      const pigment = BLADES[(hash((x / 70) | 0, band + 3) * 2 + hash(id, 4) * 2.4) | 0] ?? BLADES[3];
      const swell = 25 * (0.7 * Math.sin(x * 0.013 + band * 2.4) + 0.3 * Math.sin(x * 0.037 + band * 5.3));
      const scatter = (hash(id, 5) - 0.5) * 2 * (25 + 13 * hash(clump, band + 30));
      const root = Math.max(ground - 22, rootY + swell + scatter);
      // (a loose fan: blades open away from the tuft's heart, the whole tuft tipped one way)
      const fan = clamp((spread - heart) / TUFT, -0.7, 0.7) * 0.55 + (hash(tuft, band + 42) - 0.4) * 0.45;
      const lean = (fan + (hash(id, 6) - 0.5) * 0.2) * height;
      const z = Z_BACK + (Z_FRONT - Z_BACK) * q + (hash(id, 7) - 0.5) * 0.022;
      const tone = 0.85 + 0.3 * hash(id, 8);
      for (let k = 0; k < SEGMENTS; k++) {
        // (broken dashes of unlike length, each a little off the line; the lowest stays on its root)
        const u = k ? (k + 0.3 * hash(id * SEGMENTS + k, 12)) / SEGMENTS : 0;
        const end = u + (0.4 + 0.4 * hash(id * SEGMENTS + k, 13)) / SEGMENTS;
        const shift = k ? (hash(id * SEGMENTS + k, 15) - 0.5) * height * 0.07 : 0;
        const dabTone = tone * (0.92 + 0.16 * hash(id * SEGMENTS + k, 16));
        out.push([x, root, height, lean, x * 0.006 + band * 0.9, u, end, shift, z,
          0.76 * (0.85 + 1.35 * q) * TAPER[k],
          pigment[0] * dabTone, pigment[1] * dabTone, pigment[2] * dabTone]);
      }
    }
  }
  return out;
}

export function lanterns(scene, config, depths) {
  const lights = config.lights, ground = config.ground ?? 405, bands = config.bands ?? 7;
  const blades = sow(ground, bands), G = blades.length, L = lights.length;
  // (where each lantern is just now)
  const at = lights.map(() => ({ x: 0, y: 0, z: 0, s: 1, pulse: 1 }));
  const order = lights.map((_, j) => j);
  let n = -1, donor, paint, still, core, out, ids, replaced = [];

  function flight(j, t, into = { x: 0, y: 0, z: 0, s: 1, pulse: 1 }) {
    const [x, y, , z] = lights[j];
    const wave = (k, period) => Math.sin((TAU * t) / (period * (0.85 + 0.3 * hash(j, k))) + hash(j, k + 20) * TAU);
    into.x = x + 34 * wave(1, 9) + 12 * wave(2, 4.3);
    into.y = y + 22 * wave(3, 7.6) + 9 * wave(4, 3.7);
    into.z = clamp(z + 0.085 * wave(5, 12) + 0.025 * wave(6, 5.1), Z_NEAR, Z_FAR);
    into.s = scaleAt(into.z);
    into.pulse = 0.84 + 0.16 * wave(7, 2.9);
    return into;
  }

  // (first frame: borrow forest paint for each painted light, keep its gold, order what never moves)
  function learn(base) {
    n = base.n;
    const { x: HX, y: HY } = scene.homes, from = base.now;
    const near = (x, y) => lights.some(([lx, ly, r]) => (x - lx) ** 2 + (y - ly) ** 2 < (ZONE * r) ** 2);
    const grid = new Map(), inside = [];
    for (let i = 0; i < n; i++) {
      if (near(HX[i], HY[i])) inside.push(i);
      else if (from.seen[i] > 0.3 && luma(from.r[i], from.g[i], from.b[i]) < 135) {
        const key = Math.floor(HX[i] / CELL) + 100 * Math.floor(HY[i] / CELL);
        if (!grid.has(key)) grid.set(key, []);
        grid.get(key).push(i);
      }
    }
    const nearest = (x, y) => {
      const cx = Math.floor(x / CELL), cy = Math.floor(y / CELL);
      let best = -1, far = Infinity;
      for (let ring = 0, last = 40; ring <= last; ring++)
        for (let dy = -ring; dy <= ring; dy++)
          for (let dx = -ring; dx <= ring; dx += Math.abs(dy) === ring ? 1 : 2 * ring || 1) {
            for (const i of grid.get(cx + dx + 100 * (cy + dy)) ?? []) {
              const d = (HX[i] - x) ** 2 + (HY[i] - y) ** 2;
              if (d < far) {
                far = d;
                best = i;
                last = Math.min(last, ring + 1);
              }
            }
          }
      return best;
    };
    donor = new Int32Array(n).fill(-1);
    paint = new Float32Array(n * 3);
    for (const i of inside) {
      // (from just outside the nearest light, on this mark's own side of it)
      let light = lights[0], closest = Infinity;
      for (const l of lights) {
        const d = Math.hypot(HX[i] - l[0], HY[i] - l[1]) / l[2];
        if (d < closest) {
          closest = d;
          light = l;
        }
      }
      const [lx, ly, r] = light, angle = Math.atan2(HY[i] - ly, HX[i] - lx) + (hash(i, 11) - 0.5);
      const reach = r * (ZONE + 0.3 + 1.2 * hash(i, 12));
      const d = nearest(lx + reach * Math.cos(angle), ly + reach * Math.sin(angle));
      if (d < 0) continue;
      donor[i] = d;
      paint[i * 3] = from.r[d];
      paint[i * 3 + 1] = from.g[d];
      paint[i * 3 + 2] = from.b[d];
    }
    replaced = inside.filter(i => donor[i] >= 0);

    // (each lantern's heart takes the brightest gold the painter gave it)
    core = lights.map(([lx, ly, r]) => {
      const gold = inside
        .filter(i => (HX[i] - lx) ** 2 + (HY[i] - ly) ** 2 < r * r && from.r[i] > from.b[i] + 20)
        .sort((a, b) => luma(from.r[b], from.g[b], from.b[b]) - luma(from.r[a], from.g[a], from.b[a]))
        .slice(0, CORE)
        .map(i => [from.r[i], from.g[i], from.b[i]]);
      return Array.from({ length: CORE }, (_, k) => {
        const own = gold.length ? gold[k % gold.length] : [255, 214, 108];
        return [(own[0] + 255) / 2, (own[1] + 232) / 2, (own[2] + 150) / 2];
      });
    });

    const z = new Float32Array(n + G);
    z.set(depths.subarray(0, n));
    for (let i = 0; i < G; i++) z[n + i] = blades[i][8];
    still = new Uint32Array(n + G);
    for (let i = 0; i < n + G; i++) still[i] = i;
    still.sort((a, b) => z[b] - z[a] || a - b);

    const total = n + G + L * DABS, f32 = () => new Float32Array(total);
    ids = new Uint32Array(total);
    out = {
      n: total, places: 3, sorted: true, path: new Float32Array(total * 6), long: f32(), keys: f32(),
      now: { r: f32(), g: f32(), b: f32(), size: f32(), seen: f32(), here: f32(), z: f32() },
    };
  }

  // one new dab: tail, middle and head in page px
  function dab(row, x0, y0, x1, y1, x2, y2, r, g, b, size, seen, z, key, dots) {
    const p = out.path, o = row * 6, now = out.now;
    if (dots) {
      x0 = x2 = x1;
      y0 = y2 = y1;
    }
    p[o] = (x0 - 480) / 400; p[o + 1] = (y0 - 360) / 400;
    p[o + 2] = (x1 - 480) / 400; p[o + 3] = (y1 - 360) / 400;
    p[o + 4] = (x2 - 480) / 400; p[o + 5] = (y2 - 360) / 400;
    out.long[row] = Math.hypot(x2 - x0, y2 - y0) / 400;
    out.keys[row] = key;
    now.r[row] = r; now.g[row] = g; now.b[row] = b;
    now.size[row] = size; now.seen[row] = seen; now.here[row] = 1; now.z[row] = z;
  }

  function scenery(row, i, base) {
    const from = base.now, to = out.now, d = donor[i], s = d < 0 ? i : d;
    const a = s * 6, b = row * 6, p = base.path;
    // (a borrowed mark takes its donor's whole stroke, set down at its own place)
    const dx = p[i * 6 + 4] - p[a + 4], dy = p[i * 6 + 5] - p[a + 5];
    for (let q = 0; q < 6; q += 2) {
      out.path[b + q] = p[a + q] + dx;
      out.path[b + q + 1] = p[a + q + 1] + dy;
    }
    to.r[row] = d < 0 ? from.r[i] : paint[i * 3];
    to.g[row] = d < 0 ? from.g[i] : paint[i * 3 + 1];
    to.b[row] = d < 0 ? from.b[i] : paint[i * 3 + 2];
    to.size[row] = from.size[s];
    to.seen[row] = from.seen[s];
    to.here[row] = from.here[i];
    to.z[row] = depths[i];
    out.long[row] = base.long[s];
    out.keys[row] = base.keys[i];
  }

  function grass(row, i, t, dots) {
    const [x, y, h, lean, phase, u, end, shift, z, size, r, g, b] = blades[i];
    // (one slow wind, nearly in step across neighbours)
    const sway = h * 0.075 * (Math.sin(t * 0.95 - phase) + 0.25 * Math.sin(t * 1.6 - phase * 1.4));
    // (nearly straight, rooted where it stands: the wind only bows it a little toward the tip)
    const bx = v => x + shift + lean * v + sway * v * v, by = v => y - h * v;
    const mid = (u + end) / 2, mx = bx(mid), my = by(mid);
    let glow = 0;
    for (let j = 0; j < L; j++) {
      const l = at[j], reach = 75 * l.s;
      const dx = mx - l.x, dy = my - l.y, dz = (z - l.z) * 500;
      const d2 = dx * dx + dy * dy + dz * dz;
      if (d2 < reach * reach) glow += (1 - Math.sqrt(d2) / reach) ** 2 * l.pulse;
    }
    const w = Math.min(0.65, glow);
    dab(row, bx(u), by(u), mx, my, bx(end), by(end),
      r + (232 - r) * w, g + (196 - g) * w, b + (88 - b) * w, size, 0.78, z, markKey(KEYS + n + i), dots);
  }

  function lantern(row, j, dots) {
    const l = at[j], radius = lights[j][2];
    for (let k = 0; k < DABS; k++) {
      // (halo first, then the bright heart over it)
      const heart = k >= HALO, m = heart ? k - HALO : k, count = heart ? CORE : HALO;
      const f = Math.sqrt((m + 0.5) / count), a = m * 2.399963 + j;
      const d = radius * l.s * f * (heart ? 0.65 : ZONE);
      const x = l.x + d * Math.cos(a), y = l.y + d * Math.sin(a);
      const half = radius * l.s * (heart ? 0.16 : 0.24);
      const tx = -Math.sin(a) * half, ty = Math.cos(a) * half;
      const c = heart ? core[j][m] : [250, 190 - 40 * f, 72];
      const seen = heart ? 0.97 * (0.9 + 0.1 * l.pulse) : 0.34 * (1 - f) ** 0.8 * l.pulse + 0.02;
      // (hearts are finer the smaller the light, and no two quite alike)
      const fine = Math.min(1.55, 0.6 + 0.08 * radius) * (0.75 + 0.45 * hash(j * DABS + k, 14));
      dab(row + k, x - tx, y - ty, x, y, x + tx, y + ty, c[0], c[1], c[2],
        (heart ? fine : 2.6) * l.s, seen, l.z, markKey(KEYS + n + G + j * DABS + k), dots);
    }
  }

  function frame(base, t, dots = false) {
    if (base.n !== n) learn(base);
    for (let j = 0; j < L; j++) flight(j, t, at[j]);
    order.sort((a, b) => at[b].z - at[a].z || a - b);
    const fixed = n + G;
    // (only the few lanterns are sorted each frame, then threaded into the cached order)
    for (let i = 0, next = 0, row = 0; i < fixed || next < L;) {
      const s = i < fixed ? still[i] : -1;
      const z = s < 0 ? -Infinity : s < n ? depths[s] : blades[s - n][8];
      if (next < L && at[order[next]].z >= z) {
        const j = order[next++];
        lantern(row, j, dots);
        for (let k = 0; k < DABS; k++) ids[row++] = fixed + j * DABS + k;
      } else {
        if (s < n) scenery(row, s, base);
        else grass(row, s - n, t, dots);
        ids[row++] = s;
        i++;
      }
    }
    return out;
  }

  return {
    frame,
    flight,
    grass: G,
    get ids() { return ids; },
    get replaced() { return replaced; },
  };
}
