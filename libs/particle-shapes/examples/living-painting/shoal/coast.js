/* COAST: an oblique painterly view down the tube of a simulated plunging breaker.

   section(buffer, options) -> { duration, fps, ground, frame(seconds, dots = false) }
   frame() is what strokePainter reads (page 3.2 x 1.8 at 1280x720, y down); its arrays are reused.

   The simulation is a 2D slice (x, y). Here it is laid out along z (the length of the crest) as many
   slices, each a little earlier or later than its neighbour, so the wave peels. Only particles near
   the free surface are painted; each dab is a real particle, drawn along where it has just been.

   File: uint32 [12345, particles, frames, fps]; float32 bottom[261] (x = 0..26 every .1 m); then per
   frame, per particle, float32 x, y, vx, vy. */

const CELL = 0.09, X0 = -0.5, Y0 = -3.4, GW = 320, GH = 100, NODES = GW * GH; // x to 28.3, y to 5.5
const PLACES = 3, MAX = 190000, BUCKETS = 4096;
const ZFAR = -11, ZNEAR = 16.5, DZ = 0.1;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const hash = (a, b = 0) => {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul((b | 0) + 0x165667b1, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
};
const blend = (o, c, k) => { o[0] += (c[0] - o[0]) * k; o[1] += (c[1] - o[1]) * k; o[2] += (c[2] - o[2]) * k; };
const set = (o, c) => { o[0] = c[0]; o[1] = c[1]; o[2] = c[2]; };
const unit = (x, y, z) => { const l = Math.hypot(x, y, z) || 1; return [x / l, y / l, z / l]; };

const DEEP = [5, 54, 70], TEAL = [13, 104, 112], ULTRA = [18, 32, 88], INK = [6, 22, 50], GLOW = [88, 216, 184],
  LIME = [172, 236, 190], MILK = [244, 238, 224], LACE = [142, 172, 200], PEARL = [244, 216, 184],
  ZENITH = [126, 153, 188], ROSE = [232, 186, 172], GOLD = [255, 214, 140], HAZE = [176, 184, 190],
  TURQUOISE = [46, 184, 180], SEAFAR = [88, 130, 150],CALM = [42, 104, 112], SAND =[142, 106, 88], SANDLIT = [204, 160, 120], SANDWET = [96, 88, 104];

export function section(buffer, options = {}) {
  const { cx = 13, cy = 0.35, width = 12, spacing = 0.045, angle = 0.7, elevation = 0.21 } = options;
  const head = new Uint32Array(buffer, 0, 4);
  if (head[0] !== 12345) throw new Error('coast: not a simulation file');
  const [, N, F, fps] = head;
  const bed = new Float32Array(buffer, 16, 261);
  const data = new Float32Array(buffer, 16 + 261 * 4, F * N * 4);
  const slope = (bed[260] - bed[250]);
  const bottom = (x) => {
    if (x >= 26) return bed[260] + Math.min(x - 26, 6) * slope;
    const u = Math.max(0, x) * 10, i = Math.floor(u);
    return bed[i] + (bed[Math.min(260, i + 1)] - bed[i]) * (u - i);
  };

  /* ---- what each particle is, at each frame: normal, how exposed, how foamy, how thin ---- */
  const normals = new Int8Array(F * N * 2), surf = new Uint8Array(F * N), foamBy = new Uint8Array(F * N),
    thinBy = new Uint8Array(F * N);
  const lists = new Array(F), tops = new Array(F);
  const den = new Float32Array(NODES), soft = new Float32Array(NODES), mu = new Float32Array(NODES),
    mv = new Float32Array(NODES);
  const sample = (g, x, y) => {
    const u = clamp((x - X0) / CELL, 0, GW - 1.001), v = clamp((y - Y0) / CELL, 0, GH - 1.001);
    const i = u | 0, j = v | 0, a = u - i, b = v - j, k = j * GW + i;
    return (g[k] * (1 - a) + g[k + 1] * a) * (1 - b) + (g[k + GW] * (1 - a) + g[k + GW + 1] * a) * b;
  };
  const memory = new Float32Array(N), scratch = new Uint32Array(N), fade = Math.exp(-1 / (fps * 2.4));
  let rest = (CELL / spacing) ** 2;

  for (let f = 0; f < F; f++) {
    den.fill(0); mu.fill(0); mv.fill(0);
    const base = f * N * 4;
    for (let i = 0; i < N; i++) {
      const o = base + i * 4;
      const u = clamp((data[o] - X0) / CELL, 0, GW - 1.001), v = clamp((data[o + 1] - Y0) / CELL, 0, GH - 1.001);
      const gx = u | 0, gy = v | 0, a = u - gx, b = v - gy, k = gy * GW + gx;
      const w0 = (1 - a) * (1 - b), w1 = a * (1 - b), w2 = (1 - a) * b, w3 = a * b;
      const vx = data[o + 2], vy = data[o + 3];
      den[k] += w0; den[k + 1] += w1; den[k + GW] += w2; den[k + GW + 1] += w3;
      mu[k] += w0 * vx; mu[k + 1] += w1 * vx; mu[k + GW] += w2 * vx; mu[k + GW + 1] += w3 * vx;
      mv[k] += w0 * vy; mv[k + 1] += w1 * vy; mv[k + GW] += w2 * vy; mv[k + GW + 1] += w3 * vy;
    }
    soft.set(den);
    for (let j = 1; j < GH - 1; j++) for (let i = 1; i < GW - 1; i++) {
      const k = j * GW + i;
      soft[k] = (4 * den[k] + 2 * (den[k - 1] + den[k + 1] + den[k - GW] + den[k + GW]) +
        den[k - GW - 1] + den[k - GW + 1] + den[k + GW - 1] + den[k + GW + 1]) / 16;
    }
    if (f === 0) { // the density of quiet water, as this file has it
      let sum = 0, count = 0;
      for (let x = 2; x < 9; x += CELL) for (let y = -2; y < -0.5; y += CELL) { sum += sample(soft, x, y); count++; }
      if (sum / count > 0.5) rest = sum / count;
    }
    const top = new Float32Array(GW).fill(-99);
    let listed = 0;
    for (let i = 0; i < N; i++) {
      const o = base + i * 4, x = data[o], y = data[o + 1], at = f * N + i;
      let nx = sample(soft, x - CELL, y) - sample(soft, x + CELL, y);
      let ny = sample(soft, x, y - CELL) - sample(soft, x, y + CELL);
      const len = Math.hypot(nx, ny);
      if (len > rest * 0.04) { nx /= len; ny /= len; } else { nx = 0; ny = 1; }
      const here = sample(soft, x, y), spray = 1 - smooth(rest * 0.14, rest * 0.42, here);
      const ax = x + nx * 0.11, ay = y + ny * 0.11;
      let exposed = 0;
      if (ay > bottom(ax) + 0.02) {
        exposed = 1 - smooth(rest * 0.3, rest * 0.62, sample(soft, ax, ay));
        if (exposed < 0.6) exposed = Math.max(exposed,
          0.55 * (1 - smooth(rest * 0.25, rest * 0.6, sample(soft, x + nx * 0.2, y + ny * 0.2))));
      }
      const d = sample(den, x, y) || 1;
      const churn = Math.hypot(data[o + 2] - sample(mu, x, y) / d, data[o + 3] - sample(mv, x, y) / d);
      let fresh = Math.max(smooth(0.12, 0.75, churn), spray * 0.9) * smooth(-1.1, -0.2, y);
      // fast high water caps the crest; falling exposed water carries that white down into the foam wall
      fresh = Math.max(fresh,
        0.85 * smooth(0.25, 0.85, exposed) * smooth(1.1, 2.45, y) * smooth(3.4, 6, data[o + 2]),
        0.85 * smooth(0.1, 0.55, exposed) * smooth(1.2, 3.4, -data[o + 3]) * smooth(2.8, 0.4, y));
      memory[i] = Math.max(memory[i] * fade, fresh);
      normals[at * 2] = Math.round(nx * 127); normals[at * 2 + 1] = Math.round(ny * 127);
      surf[at] = Math.round(Math.max(exposed, spray) * 255);
      foamBy[at] = Math.round(memory[i] * 255);
      thinBy[at] = Math.round((1 - smooth(rest * 0.2, rest * 0.85, sample(soft, x - nx * 0.3, y - ny * 0.3))) *
        smooth(0.15, 0.9, y) * 255);
      if (surf[at] > 40) scratch[listed++] = i;
      if (spray < 0.5) {
        const c = clamp(Math.floor((x - X0) / CELL), 0, GW - 1);
        if (y > top[c]) top[c] = y;
      }
    }
    lists[f] = scratch.slice(0, listed);
    tops[f] = top;
  }

  /* ---- the camera: oblique, orthographic, fixed ---- */
  const ca = Math.cos(angle), sa = Math.sin(angle), ce = Math.cos(elevation), se = Math.sin(elevation);
  const S = 3.2 / width, HORIZON = -0.4; // page y of the far edge of the sea
  const V = [sa * ce, se, ca * ce];
  const L = unit(-0.55, 0.62, -0.42), SUN = unit(-0.5, 0.2, -0.84);

  /* ---- the dabs, gathered and then painted far first ---- */
  const raw = new Float32Array(MAX * PLACES * 2), rgbs = new Float32Array(MAX * 3), sizes = new Float32Array(MAX),
    seens = new Float32Array(MAX), longs = new Float32Array(MAX), chance = new Float32Array(MAX),
    bucket = new Uint16Array(MAX), tally = new Int32Array(BUCKETS);
  const now = {};
  for (const k of ['x', 'y', 'here', 'seen', 'size', 'z', 'r', 'g', 'b']) now[k] = new Float32Array(MAX);
  now.here.fill(1);
  const path = new Float32Array(MAX * PLACES * 2), long = new Float32Array(MAX), keys = new Float32Array(MAX);
  const out = { n: 0, now, places: PLACES, path, long, keys };
  let n = 0;

  /* a dab with its head at (X, Y) on the page, come from (dx, dy) back; "near" orders it */
  function dab(X, Y, dx, dy, bend, near, colour, size, seen, key) {
    if (n >= MAX || X < -1.66 || X > 1.66 || Y < -0.96 || Y > 0.96) return;
    const p = n * 6;
    raw[p] = X - dx; raw[p + 1] = Y - dy;
    raw[p + 2] = X - dx * 0.5 - dy * bend; raw[p + 3] = Y - dy * 0.5 + dx * bend;
    raw[p + 4] = X; raw[p + 5] = Y;
    longs[n] = Math.hypot(dx, dy);
    const tone = 0.93 + 0.14 * key, warm = (((key * 17.31) % 1) - 0.5) * 9;
    rgbs[n * 3] = clamp(colour[0] * tone + warm, 0, 255);
    rgbs[n * 3 + 1] = clamp(colour[1] * tone, 0, 255);
    rgbs[n * 3 + 2] = clamp(colour[2] * tone - warm, 0, 255);
    sizes[n] = size; seens[n] = seen; chance[n] = key;
    bucket[n] = clamp(Math.floor(near * 100) + 1500, 0, BUCKETS - 1);
    n++;
  }

  const col = [0, 0, 0], refl = [0, 0, 0];

  function skyColour(o, X, Y, t) {
    const h = clamp((HORIZON - Y) / 0.55, 0, 1);
    set(o, PEARL); blend(o, ROSE, smooth(0.08, 0.45, h) * 0.55); blend(o, ZENITH, smooth(0.3, 1, h));
    const cloud = Math.sin(X * 3.1 + Math.sin(Y * 11 + X * 2) * 1.6 + t * 0.03) * Math.sin(Y * 17 - X * 2.3 + 1.7);
    blend(o, MILK, smooth(0.15, 0.85, cloud) * 0.65);
    blend(o, GOLD, Math.exp(-(((X + 0.8) / 0.55) ** 2) - (((Y - HORIZON + 0.12) / 0.2) ** 2)) * 0.8);
  }

  /* everything behind: sky, then a whole underpainting of sea (and sand) to the bottom edge */
  function behind(t, dots) {
    for (let j = 0, Y = -0.93; Y < HORIZON + 0.02; j++, Y += 0.02) {
      for (let i = 0, X = -1.66; X < 1.66; i++, X += 0.036) {
        const k = hash(i, j), x = X + (hash(i, j + 500) - 0.5) * 0.035, y = Y + (hash(i + 900, j) - 0.5) * 0.018;
        skyColour(col, x, y, t);
        const lean = Math.sin(x * 2.3 + y * 6) * 0.28;
        dab(x, y, dots ? 0 : 0.05, dots ? 0 : 0.05 * lean * 0.5, 0.1, -40 + j * 0.001, col, dots ? 0.8 : 5.2, 1, k);
      }
    }
    let j = 0;
    for (let Y = HORIZON; Y < 0.95; j++, Y += 0.007 + (Y - HORIZON) * 0.01) {
      const depth = smooth(HORIZON, 0.55, Y), step = 0.022 + depth * 0.022;
      for (let i = 0, X = -1.66; X < 1.66; i++, X += step) {
        const k = hash(i + 77, j), x = X + (hash(i, j + 71) - 0.5) * step,
          y = Math.max(HORIZON, Y + (hash(i + 31, j) - 0.5) * 0.012);
        const u = x / S, v = -y / S, d = ((-cy) * ce - v) / se, wx = cx + u * ca + d * sa, wz = d * ca - u * sa;
        const wave = Math.sin(wx * 2.1 + wz * 0.35 - t * 2.2 + Math.sin(wz * 0.8) * 1.5) * 0.6 +
          Math.sin(wx * 4.7 - wz * 1.9 - t * 3.1) * 0.4;
        set(col, SEAFAR); blend(col, TEAL, smooth(0, 0.35, depth)); blend(col, DEEP, smooth(0.3, 0.9, depth));
        blend(col, ULTRA, smooth(0.1, -0.8, wave) * 0.65);
        blend(col, PEARL, smooth(0.45, 0.95, wave) * (0.6 - depth * 0.42));
        // calm the flat sea: muted teal with gentle bands, warmth only in a few long streaks
        set(refl, CALM); blend(refl, SEAFAR, 0.2 + 0.2 * Math.sin(wz * 0.55 + wx * 0.2 - t * 0.5));
        blend(col, refl, 0.65);
        blend(col, GOLD, smooth(0.86, 1, Math.sin(wz * 2.4 + Math.sin(wx * 0.5) * 1.5 - t * 0.8)) *
          Math.exp(-(((x + 0.8) / 0.5) ** 2)) * 0.45);
        blend(col, HAZE, (1 - smooth(HORIZON, HORIZON + 0.14, y)) * 0.6);
        const shore = smooth(-0.3, 0.02, bottom(wx));
        if (shore > 0) {
          refl[0] = SAND[0]; refl[1] = SAND[1]; refl[2] = SAND[2];
          blend(refl, SANDWET, smooth(-0.4, 0.8, wave)); blend(col, refl, shore);
        }
        const len = dots ? 0 : 0.022 + depth * 0.03;
        dab(x, y, len, len * 0.22 + (dots ? 0 : wave * 0.004), 0.08, -30 + j * 0.01, col,
          dots ? 0.7 : 2 + depth * 1.6, 1, k);
      }
    }
  }

  function sand(t, dots) {
    let j = 0;
    for (let z = -8; z < ZNEAR; j++, z += 0.12) {
      const at = clamp(Math.round(timeAt(t, z) * fps), 0, F - 1), top = tops[at];
      for (let i = 0, x0 = 12; x0 < 30; i++, x0 += 0.11) {
        const k = hash(i, j + 3000), x = x0 + (hash(i + 5, j) - 0.5) * 0.14, zz = z + (hash(i, j + 9) - 0.5) * 0.16;
        const y = bottom(x);
        if (y < -0.3) continue;
        const xr = x - cx, d = xr * sa + zz * ca, u = xr * ca - zz * sa;
        const X = u * S, Y = -((y - cy) * ce - d * se) * S;
        if (Y < HORIZON || X < -1.66 || X > 1.66 || Y > 0.96) continue;
        const c = clamp(Math.floor((x - X0) / CELL), 0, GW - 1), depth = top[c] - y;
        if (depth > 0.09) continue;
        const ripple = Math.sin(x * 6.5 + Math.sin(zz * 1.4) * 2.4 + Math.sin(zz * 3.7 + x) * 0.6);
        const patch = Math.sin(x * 1.3 - zz * 0.7) + Math.sin(zz * 1.9 + x * 0.8);
        set(col, SAND);
        blend(col, SANDLIT, smooth(0.2, 1, ripple) * 0.7);
        blend(col, ULTRA, smooth(-0.1, -1, ripple) * 0.28);
        blend(col, SANDWET, smooth(-0.4, 1.2, patch) * 0.65);
        blend(col, ROSE, smooth(0.6, 1.8, patch) * smooth(0, 0.8, ripple) * 0.7);
        if (k > 0.985) blend(col, GOLD, 0.8);
        const edge = smooth(-0.01, 0.035, depth) * (1 - smooth(0.05, 0.09, depth));
        blend(col, MILK, edge * (0.45 + 0.5 * hash(i, j)));
        const len = dots ? 0 : 0.03 + 0.03 * k;
        dab(X, Y, len, len * 0.2 + (dots ? 0 : ripple * 0.004), 0.1, d * ce + (y - cy) * se - 0.06, col,
          dots ? 0.65 : 1.8 + 1.2 * k, 0.96, k);
      }
    }
  }

  let duration = (F - 1) / fps;
  /* the peel: far slices are later in the break than near ones, unevenly */
  function timeAt(t, z) {
    return clamp(t + (options.peel ?? 0.022) * z + 0.009 * Math.sin(z * 0.47 + 0.6) +
      0.002 * Math.sin(z * 2.13 + 2), 0, duration);
  }

  function water(t, dots) {
    const slices = Math.ceil((ZNEAR - ZFAR) / DZ);
    const mid = lists[clamp(Math.round(t * fps), 0, F - 1)].length;
    const keep = clamp(125000 /(slices * Math.max(1, mid) * 0.6), 0.08, 1);
    const grow = clamp(Math.sqrt(0.7 / keep), 0.9, 1.35);
    for (let s = 0; s < slices; s++) {
      const z = ZFAR + s * DZ, ts = timeAt(t, z), ff = ts * fps, f0 = Math.min(F - 1, Math.floor(ff)),
        f1 = Math.min(F - 1, f0 + 1), w = ff - f0;
      const list = lists[f0];
      // one broad crescent: the middle of the crest leads and stands tallest, the tails trail and settle
      const tail = smooth(0, 1, (z / 7) ** 2), curve = 0.7 - 0.9 * tail;
      const shift = 0.035 * Math.sin(z * 0.91) + 0.012 * Math.sin(z * 2.7 + 1.3);
      const rise = (1 + 0.016 * Math.sin(z * 0.63 + 0.4) + 0.006 * Math.sin(z * 3.3)) * smooth(ZFAR, -5.5, z);
      const height = 1 - 0.36 * smooth(1, 7, Math.abs(z));
      for (let m = 0; m < list.length; m++) {
        const i = list[m];
        if (hash(i, s) > keep) continue;
        const a = (f0 * N + i) * 4, b = (f1 * N + i) * 4;
        const px = data[a] + (data[b] - data[a]) * w, py = data[a + 1] + (data[b + 1] - data[a + 1]) * w;
        const h1 = hash(i, s + 1000), h2 = hash(i, s + 2000), key = hash(i, 4000 + s);
        const z3 = z + (h2 - 0.5) * DZ * 2.6,
          x = px + shift + curve * smooth(0, 1.5, py) + (h1 - 0.5) * 0.075;
        const xr = x - cx, d = xr * sa + z3 * ca, u = xr * ca - z3 * sa;
        if (u * S < -1.66 || u * S > 1.66) continue;

        // chop and tiny ripples, coherent over (x, z, t)
        const p1 = x * 3.3 + z3 * 1.7 - t * 3.6 + Math.sin(z3 * 0.9 + x) * 1.3,
          p2 = x * 1.6 - z3 * 4.4 - t * 2.9, p3 = x * 9.7 + z3 * 7.1 - t * 6 + Math.sin(z3 * 3 - x * 2);
        const lift = 0.01 * Math.sin(p1) + 0.007 * Math.sin(p2) + 0.0035 * Math.sin(p3);
        const raised = (py + lift) * rise;
        const y = (raised > 0 ? raised * height : raised) + (h1 - 0.5) * 0.02;
        const Y = -((y - cy) * ce - d * se) * S;
        if (Y > 0.96 || Y < -0.96 || (Y < HORIZON && y < 0.4)) continue;

        const at0 = f0 * N + i, at1 = f1 * N + i;
        const exposed = (surf[at0] + (surf[at1] - surf[at0]) * w) / 255;
        if (exposed < 0.12) continue;
        const foam = (foamBy[at0] + (foamBy[at1] - foamBy[at0]) * w) / 255;
        const thin = (thinBy[at0] + (thinBy[at1] - thinBy[at0]) * w) / 255;
        let nx = (normals[at0 * 2] + (normals[at1 * 2] - normals[at0 * 2]) * w) / 127,
          ny = (normals[at0 * 2 + 1] + (normals[at1 * 2 + 1] - normals[at0 * 2 + 1]) * w) / 127, nz = 0;
        const level = ny; // before the ripples, for the flat sea
        nx -= 0.08 * Math.cos(p1) + 0.05 * Math.cos(p2) + 0.11 * Math.cos(p3);
        nz = -0.055 * Math.cos(p1) + 0.11 * Math.cos(p2) - 0.09 * Math.cos(p3) +
          0.04 * Math.cos(z * 0.63 + 0.4) * smooth(0.2, 1.5, py);
        const nl = Math.hypot(nx, ny, nz) || 1;
        nx /= nl; ny /= nl; nz /= nl;
        const facing = nx * V[0] + ny * V[1] + nz * V[2];
        if (facing < -0.5 && thin < 0.3) continue;

        // body colour, shadow, translucence, reflected sky, sun
        const sun = Math.max(0, nx * L[0] + ny * L[1] + nz * L[2]);
        set(col, DEEP);
        blend(col, TEAL, smooth(0.15, 0.95, sun));
        blend(col, ULTRA, smooth(0.45, 0, sun) * 0.8);
        blend(col, INK, smooth(0.2, -0.7, ny) * 0.7 + smooth(-0.3, -2, py) * 0.4);
        const flow = Math.sin(x * 7 - y * 11 + Math.sin(z3 * 2.2 + x * 1.5) * 2 - t * 2.4);
        blend(col, ULTRA, smooth(0.35, 1, flow) * 0.42);
        blend(col, TEAL, smooth(-0.45, -1, flow) * 0.6);
        const green = smooth(0.35, 2.1, py) * (0.45 + 0.55 * smooth(0.7, -0.5, ny));
        blend(col, GLOW, clamp(green * 0.5 + thin * 0.85, 0, 0.92) * (0.82 + 0.18 * flow));
        blend(col, LIME, thin * smooth(0.9, 2.2, py) * 0.55);
        // the wave face: light through the upper wall, deep blue shadow at its foot
        const wall = Math.max(smooth(0.15, 0.75, nx), smooth(0.4, -0.5, ny)) * smooth(-0.2, 0.35, py);
        blend(col, TURQUOISE, wall * smooth(0.7, 2, py) * (0.62 + 0.1 * flow));
        blend(col, ULTRA, wall * smooth(1.3, 0.2, py) * 0.7);
        blend(col, INK, wall * smooth(0.8, 0, py) * 0.35);

        const face = Math.max(0, facing), fresnel = 0.04 + 0.82 * (1 - face) ** 3.2;
        const rx = 2 * facing * nx - V[0], ry = 2 * facing * ny - V[1], rz = 2 * facing * nz - V[2];
        set(refl, PEARL); blend(refl, ZENITH, smooth(0.08, 0.7, ry)); blend(refl, ULTRA, smooth(0.05, -0.35, ry));
        blend(col, refl, fresnel * (1 - thin * 0.55));
        const glint = Math.max(0, rx * SUN[0] + ry * SUN[1] + rz * SUN[2]) ** 22;
        const flat = smooth(0.7, 0.95, level) * (1 - smooth(0.25, 0.9, py));
        const streak = smooth(0.82, 0.99, Math.sin(z3 * 2.3 + Math.sin(x * 0.7) * 1.6 - t * 0.9)) *
          Math.exp(-(((u * S + 0.8) / 0.55) ** 2));
        blend(col, GOLD, clamp(glint * 0.35 * smooth(0.6, 0.95, h1), 0, 0.3) * (1 - flat));
        set(refl, CALM); blend(refl, SEAFAR, 0.2 + 0.2 * Math.sin(z3 * 0.55 + x * 0.2 - t * 0.5));
        blend(col, refl, flat * 0.65);
        blend(col, GOLD, flat * streak * 0.45);

        // aerated water: milky where churned, torn into lace as it ages
        const lace = Math.sin(x * 8.3 + Math.sin(z3 * 3.1 + y * 4) * 2.1 - t * 1.7) *
          Math.sin(z3 * 6.7 + y * 7.9 + Math.sin(x * 2.9) * 1.8);
        const vx = data[a + 2] + (data[b + 2] - data[a + 2]) * w, vy = data[a + 3] + (data[b + 3] - data[a + 3]) * w;
        // the lip: thin, high, fast water thrown shoreward or rolling down; then where it lands
        const crest = smooth(0.25, 0.75, thin) * smooth(0.6, 1.5, py) * smooth(1.2, 3, Math.hypot(vx, vy)) *
          (0.55 + 0.45 * Math.max(smooth(0.5, 2.5, vx), smooth(0.2, 1.8, -vy)));
        const splash = smooth(0.2, 0.7, foam) * smooth(0.5, 2.2, -vy) * (1 - smooth(0.5, 1.4, py));
        const spread = smooth(0.1, 0.65, foam) * (1 - 0.6 * flat * (1 - smooth(0.4, 0.8, foam)));
        // uneven patches along the high crest, so the cap breaks instead of running as one stripe
        const patch = smooth(-0.65, 0.25, Math.sin(z3 * 2.2 + Math.sin(z3 * 0.83) * 2.3 + x * 1.4) +
          0.5 * Math.sin(z3 * 5.3 - x * 2.7 + 1.1));
        const high = smooth(1.1, 2.1, py);
        const cap = high * smooth(3.4, 6, vx) * smooth(0.25, 0.85, exposed) * patch;
        const white = clamp((spread * (0.65 + 0.35 * smooth(-0.35, 0.35, lace)) + smooth(0.5, 0.95, foam) * 0.3 +
          crest * 0.95 + splash * 0.7 + smooth(0.6, 1, thin) * smooth(1.4, 2.5, py) * smooth(0.2, 0.8, lace)) *
          (1 - 0.7 * high * (1 - patch)) + cap * 0.9, 0, 1);
        if (white > 0.02) {
          refl[0] = LACE[0]; refl[1] = LACE[1]; refl[2] = LACE[2];
          blend(refl, MILK, Math.max(crest, smooth(0.1, 0.85, sun * 0.75 + h1 * 0.4)));
          blend(refl, GOLD, glint * 0.12 + smooth(0.75, 1, sun) * 0.08);
          blend(col, refl, white);
        }
        const far = smooth(-4, -9, d);
        blend(col, SEAFAR, far * 0.75);

        // the dab follows where this particle has just been, and lies along the water
        const steep = smooth(0.15, 0.85, Math.abs(nx));
        let tx = ny * steep, ty = -nx * steep, tz = -(1 - steep);
        if (vx * tx + vy * ty < 0 && steep > 0.5) { tx = -tx; ty = -ty; }
        const L3 = (0.085 + 0.07 * h2) * (1 - white * 0.45) * (1 - far * 0.4);
        const bx = tx * L3 + vx * 0.022 * steep, by = ty * L3 + vy * 0.022 * steep, bz = tz * L3;
        let dx = (bx * ca - bz * sa) * S, dy = -(by * ce - (bx * sa + bz * ca) * se) * S;
        const reach = Math.hypot(dx, dy);
        if (reach > 0.075) { dx *= 0.075 / reach; dy *= 0.075 / reach; }
        const near = d * ce + (y - cy) * se;
        const size = (1.15 + 0.7 * h1 + white * 0.3) * grow * (1 - far * 0.3) * (1 - steep * 0.18 * (1 - white));
        const seen = smooth(0.12, 0.6, exposed);
        if (dots) dab(u * S, Y, 0, 0, 0, near, col, 0.7, seen, key);
        else dab(u * S, Y, dx, dy, (h1 - 0.5) * 0.28, near, col, size, seen, key);

        // spray torn off the crest and the splash
        // only off the low splash: nothing floats above the crest
        if (!dots && foam > 0.55 && py > 0.35 && py < 1.2 && hash(i, s + 5000) > 0.84) {
          const age = (t * (0.7 + h1) + h2) % 1;
          const sx = u * S - (0.04 + 0.16 * h1) * age + (h2 - 0.5) * 0.04,
            sy = Y - (0.02 + 0.13 * h2) * Math.sin(age * Math.PI * 0.85) - 0.008;
          set(col, MILK); blend(col, GOLD, h1 * h1 * 0.45); blend(col, LACE, age * 0.45);
          dab(sx, sy, -0.008 * h2, 0.003, 0, near + 0.12, col, 0.28 + 0.65 * h1 * h1,
            (1 - age) * smooth(0.55, 0.85, foam) * 0.9, key);
        }
      }
    }
  }

  function frame(seconds, dots = false) {
    const t = clamp(Number.isFinite(seconds) ? seconds : 0, 0, duration);
    n = 0;
    behind(t, dots);
    sand(t, dots);
    water(t, dots);
    tally.fill(0);
    for (let i = 0; i < n; i++) tally[bucket[i]]++;
    for (let b = 0, at = 0; b < BUCKETS; b++) { const m = tally[b]; tally[b] = at; at += m; }
    for (let i = 0; i < n; i++) {
      const row = tally[bucket[i]]++, from = i * 6, to = row * 6;
      for (let j = 0; j < 6; j++) path[to + j] = raw[from + j];
      long[row] = longs[i]; keys[row] = chance[i];
      now.x[row] = raw[from + 4]; now.y[row] = raw[from + 5];
      now.r[row] = rgbs[i * 3]; now.g[row] = rgbs[i * 3 + 1]; now.b[row] = rgbs[i * 3 + 2];
      now.size[row] = sizes[i]; now.seen[row] = seens[i];
    }
    out.n = n;
    return out;
  }

  return { duration, fps, ground: [13, 66, 82], frame };
}
