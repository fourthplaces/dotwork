/* ============================================================
   SHOAL: a breaking wave seen from the side, cut through.

   section(buffer, { cx = 13, cy = 0.4, width = 15, spacing = 0.045 }) ->
     { duration, fps, ground, wear, frame(seconds, dots = false) }
   frame() answers what PS.strokePainter paints: { n, now: { x, y, z, r, g, b, size, seen, here },
   places, path, long, keys }, on a 16:9 canvas (the painter fits 2.4 x 1.8, so 3.2 x 1.8 page units
   are seen: "width" metres across). The arrays are reused from one call to the next.

   REFERENCE WEAR (the painter takes its ground and mark from its style, not from here):
     painter.wear(wave.wear)                               the painting
     painter.wear({ mark: 'stroke', ground: wave.ground }) the dots

   THE FILE, little-endian: uint32 magic 12345, particles, frames, fps; 261 float32 of the sea bed
   (x = 0..26 m, every 0.1 m); then frame by frame (the first is t = 0), for each particle in the
   same order, float32 x, y, vx, vy. Metres, y up, still water at y = 0.

   What the paint shows is worked out once, for every frame, so any moment can be asked for in any
   order: how far each particle is under the surface above it (the lip of a curl has a surface of
   its own, and so has the water under its air), and how much foam it carries. Foam is born where
   water is thrown thin, scattered, churned or struck, and fades over about a second.
   ============================================================ */

const BED = 261, HEAD = 16, FROM = HEAD + BED * 4;
const PAGE_W = 3.2, PLACES = 3, DEEPEST = 4;
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const chance = (i, s = 0) => { const v = Math.sin(i * 12.9898 + s * 78.233 + 4.1414) * 43758.5453; return v - Math.floor(v); };
const blend = (c, to, k) => { for (let j = 0; j < 3; j++) c[j] += (to[j] - c[j]) * k; };
const ramp = (c, stops, v) => {
  let k = 1;
  while (k < stops.length - 1 && v > stops[k][0]) k++;
  const [a, from] = stops[k - 1], [b, to] = stops[k], w = clamp((v - a) / (b - a), 0, 1);
  for (let j = 0; j < 3; j++) c[j] = from[j] + (to[j] - from[j]) * w;
};

const GROUND = [8, 17, 38];
const SEA = [
  [0, [92, 196, 178]], [0.22, [36, 158, 156]], [0.6, [18, 112, 134]],
  [1.2, [15, 74, 112]], [2.1, [11, 43, 86]], [3.4, [8, 24, 58]],
];
// by height above the still water
const SKY = [
  [-0.6, [214, 150, 118]], [0.35, [239, 178, 122]], [1.25, [241, 204, 160]],
  [2.3, [234, 216, 199]], [3.4, [188, 196, 199]], [4.8, [142, 166, 184]],
];

export function section(buffer, options = {}) {
  const { cx = 13, cy = 0.4, width = 15, spacing = 0.045 } = options;
  const head = new DataView(buffer);
  if (head.getUint32(0, true) !== 12345) throw new Error('section: not a wave simulation file');
  const N = head.getUint32(4, true), said = head.getUint32(8, true), fps = head.getUint32(12, true);
  const F = Math.min(Math.floor((buffer.byteLength - FROM) / (N * 16)), said + 1);
  if (!N || !fps || F < 1) throw new Error('section: the file holds no frames');
  const bed = new Float32Array(buffer, HEAD, BED), data = new Float32Array(buffer, FROM, F * N * 4);
  const duration = (F - 1) / fps;

  /* ---- what each particle is, in each frame ---- */
  const cell = spacing * 2, X0 = -0.5, Y0 = -3.6;
  const nx = Math.ceil(27 / cell), ny = Math.ceil(10 / cell), cells = nx * ny;
  const count = new Uint16Array(cells), su = new Float32Array(cells), sv = new Float32Array(cells), sq = new Float32Array(cells);
  const top = new Float32Array(cells), thick = new Float32Array(cells), at = new Int32Array(N);
  const depth = new Uint8Array(F * N), foam = new Uint8Array(F * N);
  const BIN = 0.2, BINS = Math.ceil(27 / BIN), sea = new Float32Array(F * BINS);
  const held = new Float32Array(N), fade = Math.exp(-1 / (fps * 0.85));

  for (let f = 0; f < F; f++) {
    const o = f * N * 4;
    count.fill(0); su.fill(0); sv.fill(0); sq.fill(0);
    for (let i = 0; i < N; i++) {
      const p = o + i * 4, u = data[p + 2], v = data[p + 3];
      const a = clamp(Math.floor((data[p] - X0) / cell), 1, nx - 2), b = clamp(Math.floor((data[p + 1] - Y0) / cell), 1, ny - 2);
      const c = (at[i] = b * nx + a);
      count[c]++; su[c] += u; sv[c] += v; sq[c] += u * u + v * v;
    }
    // runs of water up each column; two empty cells are air
    for (let a = 0; a < nx; a++) {
      let hi = -1, lo = -1, lowest = -1;
      for (let b = ny - 1; b >= -2; b--) {
        if (b >= 0 && count[b * nx + a]) { if (hi < 0) hi = b; lo = b; continue; }
        if (hi < 0 || (lo - b < 2 && b >= 0)) continue;
        for (let j = lo; j <= hi; j++) { top[j * nx + a] = Y0 + (hi + 1) * cell; thick[j * nx + a] = (hi - lo + 1) * cell; }
        lowest = hi; hi = -1;
      }
      const bin = clamp(Math.floor((X0 + (a + 0.5) * cell) / BIN), 0, BINS - 1), s = f * BINS + bin;
      const y = lowest < 0 ? -9 : Y0 + (lowest + 1) * cell;
      sea[s] = a === 0 || Math.floor((X0 + (a - 0.5) * cell) / BIN) !== bin ? y : Math.max(sea[s], y);
    }
    for (let i = 0; i < N; i++) {
      const p = o + i * 4, x = data[p], y = data[p + 1], c = at[i];
      let near = 0, U = 0, V = 0, Q = 0, over = top[c] * 2, parts = 2;
      for (let db = -1; db <= 1; db++) for (let da = -1; da <= 1; da++) {
        const k = c + db * nx + da;
        if (!count[k]) continue;
        near += count[k]; U += su[k]; V += sv[k]; Q += sq[k];
        if (db === 0 && da !== 0) { over += top[k]; parts++; }
      }
      const d = clamp(over / parts - y, 0, DEEPEST);
      const prior = f ? (depth[(f - 1) * N + i] / 255) * DEEPEST : d;
      depth[f * N + i] = Math.round((prior * 0.35 + d * 0.65) / DEEPEST * 255);

      const open = x > 0.3 && x < 25.7 ? 1 : 0, shallow = 1 - smooth(0.15, 0.5, d);
      const churn = Math.sqrt(Math.max(0, Q / near - (U * U + V * V) / (near * near)));
      let hit = 0;
      if (f) {
        const q = p - N * 4;
        hit = smooth(28, 75, Math.hypot((data[p + 2] - data[q + 2]) * fps, (data[p + 3] - data[q + 3]) * fps + 9.8));
      }
      const scattered = 1 - smooth(6, 17, near);
      const thin = (1 - smooth(0.12, 0.3, thick[c])) * smooth(0.25, 0.8, y);
      // the front of the lip coming down hard on the water; it then fades with the rest of the foam
      const exposed = Math.max(shallow, 1 - smooth(18, 30, near));
      const impact = smooth(1.6, 3.8, -data[p + 3]) * smooth(0.5, 2.5, data[p + 2]) * (1 - smooth(0.15, 0.45, Math.abs(y))) * exposed;
      const born = f ? open * Math.max(scattered * smooth(-0.3, 0.2, y), thin * 0.85,
        smooth(0.3, 0.95, churn) * shallow, hit * shallow, impact) : 0;
      held[i] = Math.max(born, held[i] * fade);
      foam[f * N + i] = Math.round(held[i] * 255);
    }
  }

  /* ---- the page ---- */
  const scale = PAGE_W / width, halfW = width / 2, halfH = (width * 9) / 32;
  const size = (spacing * scale) / (0.045 * (PAGE_W / 15)), wide = 15 / width;
  const px = (x) => (x - cx) * scale, py = (y) => (cy - y) * scale;
  const bedAt = (x) => { const u = clamp(x * 10, 0, BED - 1.001), a = Math.floor(u); return bed[a] + (bed[a + 1] - bed[a]) * (u - a); };

  const marks = (stepX, stepY, lowY, highY, seed) => {
    const out = [];
    for (let y = lowY, row = 0; y < highY; y += stepY, row++) {
      for (let x = cx - halfW - 0.3; x < cx + halfW + 0.3; x += stepX) {
        const i = out.length;
        out.push({ x: x + (chance(i, seed) - 0.5) * stepX + (row % 2) * stepX * 0.5, y: y + (chance(i, seed + 1) - 0.5) * stepY * 0.8, a: chance(i, seed + 2), b: chance(i, seed + 3) });
      }
    }
    return out;
  };
  const sky = marks(0.17, 0.115, -0.7, cy + halfH + 0.2, 1);
  const floor = marks(0.15, 0.085, cy - halfH - 0.1, 0, 11).filter((m) => m.y < bedAt(m.x) - 0.02);
  const order = Int32Array.from({ length: N }, (_, i) => i);
  for (let i = N - 1; i > 0; i--) { const j = Math.floor(chance(i, 7) * (i + 1)), v = order[i]; order[i] = order[j]; order[j] = v; }

  const max = sky.length + floor.length + N;
  const now = {};
  for (const k of ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here']) now[k] = new Float32Array(max);
  now.here.fill(1);
  const path = new Float32Array(max * PLACES * 2), long = new Float32Array(max), keys = new Float32Array(max);
  const out = { n: 0, now, places: PLACES, path, long, keys };
  const colour = [0, 0, 0];
  let n = 0;

  // one dab: head (x, y), its tail and middle, all in page units
  const lay = (x, y, tx, ty, mx, my, s, seen, key) => {
    const p = n * PLACES * 2;
    path[p] = tx; path[p + 1] = ty; path[p + 2] = mx; path[p + 3] = my; path[p + 4] = x; path[p + 5] = y;
    long[n] = Math.hypot(mx - tx, my - ty) + Math.hypot(x - mx, y - my);
    now.x[n] = x; now.y[n] = y; now.r[n] = colour[0]; now.g[n] = colour[1]; now.b[n] = colour[2];
    now.size[n] = s; now.seen[n] = seen; keys[n] = key;
    n++;
  };
  const stroke = (x, y, dx, dy, bow, s, seen, key) => {
    const X = px(x), Y = py(y), TX = px(x - dx), TY = py(y - dy);
    lay(X, Y, TX, TY, (X + TX) / 2, (Y + TY) / 2 + bow * scale, s, seen, key);
  };

  function paintSky(t, f) {
    const sunX = cx + width * 0.27, sunY = 1.55;
    for (let i = 0; i < sky.length; i++) {
      const m = sky[i];
      if (m.y < sea[f * BINS + clamp(Math.floor(m.x / BIN), 0, BINS - 1)] - 0.3) continue;
      const u = m.x - t * 0.09;
      const bands = Math.sin(u * 0.72 + m.y * 1.9 + 1.7 * Math.sin(u * 0.31 - m.y * 0.8))
        + 0.6 * Math.sin(u * 1.83 - m.y * 4.6 + Math.sin(u * 0.9 + t * 0.05));
      const cloud = smooth(0.35, 1.25, bands) * smooth(0.7, 1.8, m.y);
      ramp(colour, SKY, m.y + (m.a - 0.5) * 0.45);
      blend(colour, m.y > 2.9 ? [218, 214, 208] : [248, 222, 196], cloud * 0.7);
      blend(colour, [165, 170, 190], smooth(0.5, 1.4, -bands) * smooth(1.6, 3, m.y) * 0.3);
      const far = Math.hypot(m.x - sunX, m.y - sunY);
      blend(colour, [250, 190, 112], (1 - smooth(0.7, 3.3, far)) * 0.7);
      blend(colour, [255, 224, 156], (1 - smooth(0.6, 0.75, far + (m.b - 0.5) * 0.14)) * (1 - cloud * 0.5));
      const broken = m.b > 0.9 ? 13 : (m.b - 0.45) * 10;
      colour[0] += broken; colour[1] += broken * 0.6; colour[2] -= broken * 0.25;
      const turn = 0.1 * Math.sin(m.x * 0.6 + m.y * 1.4 + t * 0.12) + (m.a - 0.5) * 0.16;
      const len = 0.2 + 0.2 * m.b;
      stroke(m.x + len / 2 + 0.035 * Math.sin(t * 0.35 + m.a * 6.28), m.y, len, len * turn, (m.a - 0.5) * 0.05, 7 * wide * (0.85 + 0.35 * m.a), 1, m.a);
    }
  }

  function paintBed() {
    for (const m of floor) {
      const under = bedAt(m.x) - m.y, slope = bedAt(m.x + 0.2) - bedAt(m.x - 0.2);
      ramp(colour, [[0, [76, 76, 76]], [0.14, [42, 49, 65]], [0.8, [17, 29, 52]], [2.5, [9, 19, 41]]], under);
      const grain = (m.a - 0.5) * 13 * (1 - smooth(0, 1.6, under));
      colour[0] += grain; colour[1] += grain * 0.7;
      const len = 0.17 + 0.14 * m.b;
      stroke(m.x + len / 2, m.y, len, (len * slope) / 0.4, 0, 6 * wide, 1, m.b);
    }
  }

  function paintWater(t, a, b, w) {
    const f = w < 0.5 ? a : b;
    for (let pass = 0; pass < 2; pass++) {
      for (let k = 0; k < N; k++) {
        const i = order[k], broken = foam[f * N + i] / 255;
        const p = a * N * 4 + i * 4, q = b * N * 4 + i * 4;
        const x = data[p] + (data[q] - data[p]) * w, y = data[p + 1] + (data[q + 1] - data[p + 1]) * w;
        if (Math.abs(x - cx) > halfW + 0.3) continue;
        const u = data[p + 2] + (data[q + 2] - data[p + 2]) * w, v = data[p + 3] + (data[q + 3] - data[p + 3]) * w;
        const d = ((depth[a * N + i] + (depth[b * N + i] - depth[a * N + i]) * w) / 255) * DEEPEST;
        // the fast top of the crest, and the few particles on it that catch the sun
        const crest = smooth(4, 5.2, u) * smooth(1.05, 1.3, y) * Math.exp(-d / 0.28);
        const fleck = crest > 0.2 && chance(i, 5) > 0.82;
        if ((broken > 0.45 || fleck ? 1 : 0) !== pass) continue;
        const lit = (foam[a * N + i] + (foam[b * N + i] - foam[a * N + i]) * w) / 255;
        const key = chance(i), other = chance(i, 3), x0 = data[i * 4], y0 = data[i * 4 + 1], under = Math.exp(-d / 0.9);

        ramp(colour, SEA, d + 0.08 * Math.sin(x * 1.7 - t * 0.8 + y * 2.3));
        // the crest with the low sun through it
        blend(colour, [122, 214, 154], smooth(0.35, 1.9, y) * Math.exp(-d / 0.42) * 0.85);
        // currents: pigment that stays with its particle, so it is drawn out as the water is
        const vein = Math.sin(y0 * 8.5 + 1.8 * Math.sin(x0 * 1.35) + Math.sin(x0 * 3.4 + y0 * 2));
        blend(colour, [58, 176, 166], smooth(0.55, 1, vein) * 0.34 * (0.25 + under));
        blend(colour, [9, 28, 72], smooth(0.5, 1, -vein) * 0.38);
        if (other > 0.965) blend(colour, [66, 78, 142], 0.45);
        // shimmering bands of light
        const wave = Math.sin(x * 3.6 + y * 2.1 - t * 1.9 + 1.6 * Math.sin(x * 1.25 - y * 3.1 + t * 0.9));
        blend(colour, [138, 222, 190], Math.pow(Math.max(0, wave), 5) * under * 0.5);
        const tone = 0.91 + 0.18 * key;
        for (let j = 0; j < 3; j++) colour[j] *= tone;
        const white = smooth(0.12 + 0.55 * other, 0.42 + 0.55 * other, lit);
        blend(colour, other > 0.72 ? [255, 246, 222] : other < 0.2 ? [184, 224, 208] : [234, 235, 216], white * 0.96);
        blend(colour, [132, 204, 184], smooth(0.08, 0.5, lit) * (1 - white) * 0.35);

        const speed = Math.hypot(u, v);
        // spindrift: ivory lace that travels with its particles, torn by two crossing families
        const lace = Math.sin(x0 * 11 + 2.2 * Math.sin(y0 * 5.3)) + Math.sin(y0 * 17 - x0 * 4.7 + 1.5 * Math.sin(x0 * 2.9));
        const drift = crest * smooth(-0.1, 0.9, lace) * (other > 0.3 ? 1 : 0.35) * (0.7 + 0.3 * smooth(4, 6.5, speed));
        blend(colour, [246, 238, 214], drift * 0.9);
        if (fleck) blend(colour, [255, 248, 226], smooth(0.2, 0.5, crest));
        let dx = u, dy = v;
        if (speed < 0.25) { dx = 1; dy = 0.3 * Math.sin(x0 * 2.1 + y0 * 3.7 + t * 0.6); }
        const unit = Math.hypot(dx, dy), len = clamp(speed * 0.041, 0.049, 0.143) * (0.65 + 0.7 * key) * (1 - 0.3 * white) * (fleck ? 0.35 : 1);
        dx *= len / unit; dy *= len / unit;
        const spray = y > 0 ? smooth(0.7, 1, lit) * (other < 0.3 ? 1 : 0) : 0;
        // gravity bends what is flung through the air
        stroke(x, y, dx, dy, white * len * 0.12 + (other - 0.5) * 0.02, size * (1.29 + 0.48 * other) * (1 - 0.45 * spray), fleck ? 1 : 0.97 - 0.2 * spray, key);
      }
    }
  }

  function paintDots(a, b, w) {
    for (let i = 0; i < N; i++) {
      const p = a * N * 4 + i * 4, q = b * N * 4 + i * 4;
      const x = data[p] + (data[q] - data[p]) * w, y = data[p + 1] + (data[q + 1] - data[p + 1]) * w;
      const speed = Math.hypot(data[p + 2] + (data[q + 2] - data[p + 2]) * w, data[p + 3] + (data[q + 3] - data[p + 3]) * w);
      colour[0] = 122; colour[1] = 212; colour[2] = 204;
      blend(colour, [248, 232, 204], smooth(1.1, 3.8, speed));
      const X = px(x), Y = py(y);
      lay(X, Y, X, Y, X, Y, 0.84 * size, 0.94, chance(i));
    }
  }

  function frame(seconds, dots = false) {
    const t = Number.isFinite(seconds) ? seconds : 0;
    const u = clamp(t, 0, duration) * fps, a = Math.min(F - 1, Math.floor(u)), b = Math.min(F - 1, a + 1), w = u - a;
    n = 0;
    if (dots) paintDots(a, b, w);
    else {
      paintSky(t, w < 0.5 ? a : b);
      paintBed();
      paintWater(t, a, b, w);
    }
    out.n = n;
    return out;
  }

  const wear = { mark: 'brush', ground: GROUND, fat: 1.12, bristles: 5, dry: 0.3, grain: 0.42, trail: 0 };
  return { duration, fps, frame, ground: GROUND, wear };
}
