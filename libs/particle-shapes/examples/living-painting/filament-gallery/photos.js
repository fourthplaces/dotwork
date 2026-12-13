// Four photographs repainted entirely in particles: Maple, Merced, Green (Bridal Veil) and Prairie.
//   makePhoto(art, id) -> { ground, dotsGround, frame(seconds, look, { clouds, hidden }) }
// art is raw 960x720 RGBA. Each guide is read off its own photograph's crop. Every pose is a pure
// function of seconds, so time never ends and any moment can be sought. clouds ('air', 'drift' or
// 'off') moves only the Prairie cloud bank. hidden lists layers not to paint, by their names in
// photo-list.js's PHOTO_LAYERS; every mark belongs to exactly one.
import { tide } from '../tide/tide.js';
import { sow, sample } from '../tide/surf.js';
import { billows } from '../bend/weather.js';

const WIDE = 960, HIGH = 720, TAU = Math.PI * 2;
const CLOUD_DRIFT = 5; // px/s
const PERIOD = 1040; // the cloud bank's, as billows wraps it

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const hash = (i, salt = 0) => {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};
const lumOf = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;
// a mark is never wholly gone, so a mark keeps its place in the frame from one time to the next
const faint = (v) => clamp(v, 0.006, 1);

// Rich pigment, as an old plein-air study: fuller colour, warm lights, cool shadows.
function pigment(r, g, b, key) {
  const lum = lumOf(r, g, b);
  const warm = smooth(110, 220, lum), cool = 1 - smooth(25, 110, lum);
  const tone = 0.95 + 0.1 * key;
  return [
    clamp((lum + (r - lum) * 1.16 + 6 * warm - 2 * cool) * tone, 0, 255),
    clamp((lum + (g - lum) * 1.14 + 2 * warm + 1 * cool) * tone, 0, 255),
    clamp((lum + (b - lum) * 1.14 - 5 * warm + 5 * cool) * tone, 0, 255),
  ];
}

// The way the picture's own edges run, from a smoothed structure tensor on a 4 px grid.
function contours(art) {
  const STEP = 4, W = WIDE / STEP, H = HIGH / STEP;
  const lum = new Float32Array(W * H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const p = ((y * STEP + 2) * WIDE + x * STEP + 2) * 4;
      lum[y * W + x] = lumOf(art[p], art[p + 1], art[p + 2]);
    }
  }
  const at = (x, y) => lum[clamp(y, 0, H - 1) * W + clamp(x, 0, W - 1)];
  const xx = new Float32Array(W * H), yy = new Float32Array(W * H), xy = new Float32Array(W * H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const gx = at(x + 1, y) - at(x - 1, y), gy = at(x, y + 1) - at(x, y - 1), i = y * W + x;
      xx[i] = gx * gx;
      yy[i] = gy * gy;
      xy[i] = gx * gy;
    }
  }
  return (px, py) => {
    const x = clamp(Math.floor(px / STEP), 0, W - 1), y = clamp(Math.floor(py / STEP), 0, H - 1);
    let a = 0, b = 0, c = 0;
    for (let j = Math.max(0, y - 2); j <= Math.min(H - 1, y + 2); j++) {
      for (let i = Math.max(0, x - 2); i <= Math.min(W - 1, x + 2); i++) {
        a += xx[j * W + i];
        b += yy[j * W + i];
        c += xy[j * W + i];
      }
    }
    // flat paint has no edge to follow: a slow wandering hand instead
    if (Math.hypot(a - b, 2 * c) < 900) return -0.5 + 0.7 * Math.sin(px * 0.017 + py * 0.011);
    return 0.5 * Math.atan2(2 * c, a - b) + Math.PI / 2;
  };
}

// Neighbours in a ragged patch share a beat.
function patch(x, y, size) {
  const gx = Math.floor((x + size * 0.4 * Math.sin(y * 0.093)) / size);
  const gy = Math.floor((y + size * 0.35 * Math.sin(x * 0.071)) / size);
  return (gy + 64) * 257 + gx + 64;
}

// The sown marks, each given its region, pigment and patch once.
function dabs(art, name, regionOf, keep = () => true) {
  const way = contours(art);
  const at = (x, y, r, g, b) => {
    const region = regionOf(x, y, r, g, b);
    const level = region === 'water';
    return {
      kind: level ? 'sea' : 'land',
      angle: level ? 0.05 * Math.sin(x * 0.031 + y * 0.047) : way(x, y),
      span: 0, lift: 0,
      z: region === 'leaf' || region === 'grass' ? 0.25 : 0,
    };
  };
  const marks = sow(art, at, null, name);
  const out = [];
  for (let i = 0; i < marks.length; i++) {
    const m = marks[i];
    if (!keep(m.x, m.y)) continue;
    const [r, g, b] = m.own;
    const region = regionOf(m.x, m.y, r, g, b);
    const [pr, pg, pb] = pigment(r, g, b, hash(i, 2));
    out.push({
      x: m.x, y: m.y, z: m.z, region, key: m.key,
      r: pr, g: pg, b: pb, lum: lumOf(r, g, b),
      dx: m.ux * m.length * (m.backing ? 0.7 : 1),
      dy: m.uy * m.length * (m.backing ? 0.7 : 1),
      size: m.backing ? 4.2 : m.size,
      opacity: m.opacity,
      broad: m.layer === 0, // the underpaint, backing included
      group: patch(m.x, m.y, region === 'leaf' ? 24 : 32),
      own: hash(i, 3),
    });
  }
  return out;
}

const still = (m, put) => put(m.x, m.y, m.dx, m.dy, m.size, m.r, m.g, m.b, m.opacity, m.key, m.z);

// Air in the open sky: small turning eddies, never a sheet.
function eddy(m, t, reach, put) {
  const a = m.x * 0.028 + m.y * 0.017 - t * 0.55, b = m.y * 0.033 - m.x * 0.012 + t * 0.41;
  const turn = 0.12 * Math.sin(a + b);
  const cos = Math.cos(turn), sin = Math.sin(turn);
  put(
    m.x + reach * Math.sin(a) * Math.cos(b), m.y + reach * 0.7 * Math.cos(a) * Math.sin(b),
    m.dx * cos - m.dy * sin, m.dx * sin + m.dy * cos,
    m.size, m.r, m.g, m.b, m.opacity, m.key, m.z,
  );
}

// A cluster of leaves stirred by its own gusts; each mark in it rocks a little differently.
function rustle(m, t, reach, rock, put) {
  const phase = TAU * hash(m.group, 11), rate = 1.7 + 1.8 * hash(m.group, 12);
  const gust = 0.68 + 0.32 * Math.sin(t * 0.73 - m.x * 0.009 + phase * 0.37);
  const beat = t * rate + phase + m.own * 0.9;
  const amp = reach * (0.65 + 0.55 * hash(m.group, 13)) * gust;
  const turn = rock * gust * Math.sin(beat * 1.31 + m.own * 2);
  const cos = Math.cos(turn), sin = Math.sin(turn);
  put(
    m.x + amp * Math.sin(beat), m.y + amp * 0.65 * Math.sin(beat * 0.83 + phase),
    m.dx * cos - m.dy * sin, m.dx * sin + m.dy * cos,
    m.size, m.r, m.g, m.b, m.opacity, m.key, m.z,
  );
}

// ---- Maple: close autumn leaves, dark branches, blue openings ----
function maple(art) {
  const region = (x, y, r, g, b) => {
    if (lumOf(r, g, b) < 58) return 'branch';
    if (r > 90 && r > b * 1.45 && r > g * 1.04) return 'leaf';
    if (b > 95 && b > r * 1.08) return 'sky';
    return 'soft';
  };
  const marks = dabs(art, 'Maple', region);
  const layer = { sky: 'sky', branch: 'branches', soft: 'branches', leaf: 'leaves' };
  return (t, mode, put, hidden) => {
    for (const m of marks) {
      if (hidden.has(layer[m.region])) continue;
      if (m.region === 'leaf') rustle(m, t, 3.2, 0.42, put);
      else if (m.region === 'sky') eddy(m, t, 1.3, put);
      else if (m.region === 'soft') rustle(m, t, 0.8, 0.08, put);
      else still(m, put);
    }
  };
}

// ---- Merced: granite, pines, sky, and the river below y 575 ----
const RIVER = 575;
const rock = (x, y, lum) => (x > 335 && x < 465 && y < 604 && lum < 82) || (y > 680 && lum < 46);

function merced(art) {
  const region = (x, y, r, g, b) => {
    const lum = lumOf(r, g, b);
    if (y > RIVER) return rock(x, y, lum) ? 'rock' : 'water';
    if (b > 100 && b > r * 1.1 && b >= g) return 'sky';
    if (g > r * 1.02 && g > b * 1.04 && lum < 160) return 'leaf';
    return 'granite';
  };
  const marks = dabs(art, 'Merced', region);
  const here = [0, 0, 0];
  const wet = (x, y) => {
    sample(art, x, y, here);
    return y > RIVER && !rock(x, y, lumOf(here[0], here[1], here[2]));
  };

  // broken reflected light, lying flat on the river
  const lights = [];
  for (let i = 0; i < 9000 && lights.length < 2200; i++) {
    const x = WIDE * hash(i, 61), y = RIVER + 3 + (HIGH - RIVER - 5) * hash(i, 62);
    if (!wet(x, y)) continue;
    const c = sample(art, x, y, [0, 0, 0]);
    const lift = 1.14 + 0.2 * hash(i, 63);
    const [r, g, b] = pigment(c[0] * lift + 8, c[1] * lift + 10, c[2] * lift + 12, hash(i, 64));
    lights.push({ x, y, r, g, b, long: 3 + 6 * hash(i, 65), size: 0.7 + 0.8 * hash(i, 66), key: hash(i, 67) });
  }

  const wave = (x, y, t) => t * 2.5 - y * 0.12 + 1.4 * Math.sin(x * 0.019 + y * 0.008);
  const ripple = (x, y, t, key) => {
    const w = wave(x, y, t);
    let px = x + 1.6 * Math.sin(w * 0.7 + key * 1.5), py = y + 2.1 * Math.sin(w);
    if (!wet(px, py)) [px, py] = [x, y];
    return [px, py, w];
  };

  const layer = { sky: 'sky', granite: 'granite', rock: 'granite', leaf: 'trees', water: 'river' };

  return (t, mode, put, hidden) => {
    for (const m of marks) {
      if (hidden.has(layer[m.region])) continue;
      if (m.region === 'water') {
        const [x, y, w] = ripple(m.x, m.y, t, m.key);
        const lit = 1 + 0.07 * Math.sin(w + 0.8) * smooth(40, 150, m.lum);
        put(x, y, m.dx, m.dy, m.size, m.r * lit, m.g * lit, m.b * lit, m.opacity, m.key, m.z);
      } else if (m.region === 'leaf') rustle(m, t * 0.7, 1.7, 0.14, put);
      else if (m.region === 'sky') eddy(m, t, 1.2, put);
      else still(m, put);
    }
    if (hidden.has('reflections')) return;
    for (const s of lights) {
      const [x, y, w] = ripple(s.x, s.y, t, s.key);
      const glint = 0.5 + 0.5 * Math.sin(w * 1.13 + s.key * TAU);
      put(x, y, s.long * (0.65 + 0.35 * glint), 0, s.size, s.r, s.g, s.b, faint(0.25 + 0.65 * glint), s.key, 0.1);
    }
  };
}

// ---- Green: Bridal Veil, long exposure ----
const LIP = 380;
const fallLeft = (y) => mix(450, 395, clamp(y / LIP));
const fallRight = (y) => mix(720, 750, clamp(y / LIP));
const OUTFLOW = [[340, 430], [395, 392], [750, 392], [780, 490], [620, 640], [140, 650], [60, 600]];

function inside(shape, x, y) {
  let odd = false;
  for (let i = 0, j = shape.length - 1; i < shape.length; j = i++) {
    const [ax, ay] = shape[i], [bx, by] = shape[j];
    if ((ay > y) !== (by > y) && x < ax + ((bx - ax) * (y - ay)) / (by - ay)) odd = !odd;
  }
  return odd;
}

// The way the pool runs: a fan from the foot of the fall toward the lower left, steep by the right
// rock, ever shallower to the left and lower down.
function poolWay(x, y) {
  const slope = mix(0.2, 1.1, smooth(220, 720, x)) * mix(1, 0.78, smooth(430, 640, y));
  return [-Math.cos(slope), Math.sin(slope)];
}

// How open the water is about a point, 0..1, softened so no mark blinks at its edge.
function openness(wet) {
  const STEP = 4, W = WIDE / STEP + 1, H = HIGH / STEP + 1;
  const raw = new Uint8Array(W * H);
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) raw[j * W + i] = wet(i * STEP, j * STEP) ? 1 : 0;
  }
  const soft = new Float32Array(W * H);
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) {
      let sum = 0;
      for (let v = -2; v <= 2; v++) {
        for (let u = -2; u <= 2; u++) sum += raw[clamp(j + v, 0, H - 1) * W + clamp(i + u, 0, W - 1)];
      }
      soft[j * W + i] = sum / 25;
    }
  }
  return (x, y) => {
    const gx = clamp(x / STEP, 0, W - 1.001), gy = clamp(y / STEP, 0, H - 1.001);
    const i = gx | 0, j = gy | 0, p = j * W + i;
    const top = mix(soft[p], soft[p + 1], gx - i), low = mix(soft[p + W], soft[p + W + 1], gx - i);
    return smooth(0.15, 0.75, mix(top, low, gy - j));
  };
}

function green(art) {
  const silver = (r, g, b) => lumOf(r, g, b) > 108 && Math.max(r, g, b) - Math.min(r, g, b) < 92
    && !(g > b * 1.1 && g > r * 1.04);
  const cool = (r, g, b) => silver(r, g, b)
    || (lumOf(r, g, b) > 28 && b >= r * 0.98 && !(g > b * 1.08 && g > r));
  const region = (x, y, r, g, b) => {
    if (y <= LIP + 12 && x >= fallLeft(y) && x <= fallRight(y) && silver(r, g, b)) return 'fall';
    if (y > LIP && inside(OUTFLOW, x, y) && cool(r, g, b)) return y < 466 && x > 395 ? 'spray' : 'out';
    if (g > r * 1.03 && g > b * 1.02) return 'leaf';
    return 'wall';
  };
  const marks = dabs(art, 'Green', region);
  const here = [0, 0, 0];
  const waterAt = (x, y) => {
    sample(art, x, y, here);
    const what = region(x, y, here[0], here[1], here[2]);
    return what === 'fall' || what === 'spray' || what === 'out';
  };

  const seeds = (count, salt, place, wanted) => {
    const out = [];
    for (let i = 0; i < count * 8 && out.length < count; i++) {
      const [x, y] = place(hash(i, salt), hash(i, salt + 1));
      const c = sample(art, x, y, [0, 0, 0]);
      if (!wanted.includes(region(x, y, c[0], c[1], c[2]))) continue;
      out.push({ x, y, c, key: hash(i, salt + 2), own: hash(i, salt + 3), id: i });
    }
    return out;
  };
  const threads = seeds(2800, 71, (u, v) => {
    const y = LIP * v;
    return [mix(fallLeft(y), fallRight(y), u), y];
  }, ['fall']);
  const splashes = seeds(1300, 81, (u, v) => [400 + 345 * u, 390 + 76 * v], ['spray']);
  const runs = seeds(2200, 91, (u, v) => [60 + 720 * u, 430 + 220 * v], ['out', 'spray']);

  const openAt = openness(waterAt);

  // each body mark's own way, and how much of its travel stays on the water, settled once
  for (const m of marks) {
    if (m.region !== 'fall' && m.region !== 'out' && m.region !== 'spray') continue;
    const down = m.region === 'fall';
    const [wx, wy] = down ? [0, 1] : poolWay(m.x, m.y);
    const span = down ? 26 : m.region === 'out' ? 18 : 8;
    const fits = (k) => [-0.5, 0.5].every((end) => waterAt(m.x + wx * span * k * end, m.y + wy * span * k * end));
    const long = Math.hypot(m.dx, m.dy);
    m.flow = {
      wx, wy, span: span * ([1, 0.6, 0.3].find(fits) ?? 0),
      dx: down ? m.dx * 0.25 : wx * long, dy: down ? Math.abs(m.dy) + 4 : wy * long,
    };
  }

  const layer = { wall: 'rocks', leaf: 'foliage', fall: 'fall', spray: 'spray', out: 'outflow' };

  return (t, mode, put, hidden) => {
    for (const m of marks) {
      if (hidden.has(layer[m.region])) continue;
      if (m.flow) {
        const { wx, wy, span, dx, dy } = m.flow;
        const rate = (m.region === 'fall' ? 1.5 : 0.9) * (0.75 + 0.5 * hash(m.group, 21));
        let go, opacity = m.opacity;
        if (m.broad) {
          // the body of the water only heaves a little, so it never opens and never jumps
          go = Math.min(2, span * 0.1) * Math.sin(TAU * (t * rate * 0.4 + m.own));
        } else {
          // the fresh paint travels, and is all but gone when it starts over
          const q = fract(t * rate + m.own);
          go = (q - 0.5) * span;
          opacity = faint(m.opacity * Math.sin(Math.PI * q));
        }
        put(m.x + wx * go, m.y + wy * go, dx, dy, m.size, m.r, m.g, m.b, opacity, m.key, m.z);
      } else if (m.region === 'leaf') rustle(m, t * 0.65, 1.3, 0.12, put);
      else still(m, put);
    }
    for (const s of hidden.has('fall') ? [] : threads) {
      const speed = 70 + 85 * s.own;
      const y = ((s.y + speed * t) % LIP + LIP) % LIP;
      const u = (s.x - fallLeft(s.y)) / (fallRight(s.y) - fallLeft(s.y));
      const across = (h) => mix(fallLeft(h), fallRight(h), u) + 2.2 * Math.sin(h * 0.027 + s.key * TAU) * (h / LIP);
      const x = across(y), long = 13 + 20 * s.own;
      const ends = smooth(0, 34, y) * (1 - smooth(LIP - 46, LIP, y));
      const [r, g, b] = pigment(s.c[0] * 1.07 + 7, s.c[1] * 1.07 + 9, s.c[2] * 1.07 + 12, s.key);
      put(x, y, ((across(y + 4) - across(y - 4)) / 8) * long, long, 0.7 + 0.9 * s.key,
        r, g, b, faint(0.72 * ends * openAt(x, y)), s.key, 0.15);
    }
    for (const s of hidden.has('spray') ? [] : splashes) {
      const q = fract(t / (0.7 + 0.8 * s.own) + s.key);
      const side = (s.own - 0.62) * 34;
      const x = s.x + side * q, y = s.y - (8 + 16 * s.key) * 4 * q * (1 - q) + 9 * q * q;
      const open = mix(0.15, 1, openAt(x, clamp(y, LIP + 1, HIGH)));
      const [r, g, b] = pigment(s.c[0] + 16, s.c[1] + 19, s.c[2] + 22, s.key);
      put(x, y, side * 0.1, 2 + 3 * q, 0.6 + 1.1 * s.own, r, g, b,
        faint(0.68 * Math.sin(Math.PI * q) * open), s.key, 0.3);
    }
    for (const s of hidden.has('outflow') ? [] : runs) {
      const q = fract((t * (30 + 36 * s.own)) / 70 + s.key);
      const go = (q - 0.5) * 70;
      const [wx, wy] = poolWay(s.x, s.y);
      // a slight weave across the run; the stroke follows the path it takes
      const weave = 1.2 * Math.sin(go * 0.11 + s.own * TAU), turn = 0.132 * Math.cos(go * 0.11 + s.own * TAU);
      const x = s.x + wx * go - wy * weave, y = s.y + wy * go + wx * weave;
      const [r, g, b] = pigment(s.c[0] * 1.14 + 10, s.c[1] * 1.15 + 13, s.c[2] * 1.17 + 17, s.own);
      const long = 5 + 8 * s.own;
      put(x, y, (wx - wy * turn) * long, (wy + wx * turn) * long, 0.7 + 0.8 * s.own,
        r, g, b, faint(0.7 * Math.sin(Math.PI * q) * openAt(x, y)), s.key, 0.2);
    }
  };
}

// ---- Prairie: a stormfront over a field ----
const horizon = (x) => mix(364, 341, clamp(x / WIDE));
const bank = (x) => mix(330, 267, clamp(x / WIDE));
// the foot of the moving cloud: the rain on the left hangs almost to the ground
const foot = (x) => mix(350, bank(x), smooth(230, 430, x));

function prairie(art) {
  const ground = dabs(art, 'Prairie', () => 'grass', (x, y) => y >= horizon(x));

  // the colours of the clear sky, taken as averages so that no cloud shape stays behind
  const mean = (yOf, from = 0) => {
    const sum = [0, 0, 0], c = [0, 0, 0];
    const count = Math.ceil((WIDE - from - 4) / 8);
    for (let x = from + 4; x < WIDE; x += 8) {
      sample(art, x, yOf(x), c);
      for (let j = 0; j < 3; j++) sum[j] += c[j] / count;
    }
    return sum;
  };
  const top = mean(() => 14);
  // the gold is read on the right only, clear of the rain
  const sunset = mean((x) => mix(bank(x), horizon(x), 0.6), 640);
  const low = mean((x) => horizon(x) - 7, 640);
  const stops = [
    [0, [mix(top[0], 158, 0.45), mix(top[1], 184, 0.45), mix(top[2], 214, 0.45)]],
    [190, [mix(top[0], sunset[0], 0.45) + 14, mix(top[1], sunset[1], 0.45) + 14, mix(top[2], sunset[2], 0.45) + 14]],
    [292, sunset],
    [364, low],
  ];
  const skyAt = (y, c) => {
    let i = 0;
    while (i < stops.length - 2 && y > stops[i + 1][0]) i++;
    const [a, from] = stops[i], [b, to] = stops[i + 1];
    return mix(from[c], to[c], smooth(a, b, y));
  };

  const under = [];
  const STEP = 5.6;
  for (let row = 0; row * STEP < 374; row++) {
    for (let col = 0; col * STEP < WIDE + 6; col++) {
      const id = row * 512 + col;
      const x = (col + (row % 2) * 0.5 + (hash(id, 31) - 0.5) * 0.6) * STEP;
      const y = (row + (hash(id, 32) - 0.5) * 0.6) * STEP;
      if (y > horizon(x) + 8) continue;
      const soft = 6 * Math.sin(x * 0.012 + y * 0.031) + 8 * (hash(id, 33) - 0.5)
        + 9 * (clamp(x / WIDE) - 0.5) * smooth(190, 320, y);
      under.push({
        x, y, z: -0.3, key: hash(id, 34),
        r: clamp(skyAt(y, 0) + soft, 0, 255), g: clamp(skyAt(y, 1) + soft, 0, 255),
        b: clamp(skyAt(y, 2) + soft * 0.6, 0, 255),
        dx: 9 + 5 * hash(id, 35), dy: -1.5 + 3 * hash(id, 36), size: 4.3, opacity: 0.98,
      });
    }
  }

  // the cloud bank, made periodic: past the page's right edge it eases back into its left
  const way = contours(art);
  const clouds = [];
  const lay = (step, size, salt) => {
    const columns = Math.round(PERIOD / step), wide = PERIOD / columns;
    for (let row = 0; row * step < 356; row++) {
      for (let col = 0; col < columns; col++) {
        const id = salt + row * 512 + col;
        const u = ((col + 0.5 + (hash(id, 41) - 0.5) * 0.85) * wide + PERIOD) % PERIOD;
        const y = (row + 0.5 + (hash(id, 42) - 0.5) * 0.85) * step;
        const over = u > WIDE ? smooth(WIDE, PERIOD, u) : 0;
        const edge = u > WIDE ? mix(foot(WIDE), foot(0), over) : foot(u);
        if (y > edge + 6) continue;
        const a = sample(art, u > WIDE ? 2 * WIDE - u : u, y, [0, 0, 0]);
        if (over > 0) {
          const b = sample(art, PERIOD - u, y, [0, 0, 0]);
          for (let c = 0; c < 3; c++) a[c] = mix(a[c], b[c], over);
        }
        const [r, g, b] = pigment(a[0], a[1], a[2], hash(id, 43));
        const angle = u > WIDE ? -0.1 : way(u, y);
        const long = 5 + 6 * hash(id, 44);
        clouds.push({
          x: u, y, z: 0, r, g, b, key: hash(id, 45),
          dx: Math.cos(angle) * long, dy: Math.sin(angle) * long,
          size: size * (0.82 + 0.36 * hash(id, 46)),
          // a soft, ragged underside; the floor keeps a thinned dab from dropping out of the frame
          opacity: 0.95 * (1 - smooth(-20, 6, y - edge + 7 * Math.sin(u * TAU * 7 / PERIOD))) + 0.03,
        });
      }
    }
  };
  lay(6.6, 3.9, 100000);
  lay(5.2, 2.1, 300000);
  const sail = billows(clouds, CLOUD_DRIFT);

  // blades, rooted in patches, longer and freer toward the foot
  const blades = [];
  for (let n = 0; n < 270; n++) {
    const px = WIDE * hash(n, 51);
    const py = mix(horizon(px) + 16, HIGH + 12, Math.pow(hash(n, 52), 0.7));
    const near = smooth(360, HIGH, py);
    for (let k = 0; k < 10; k++) {
      const id = n * 16 + k;
      const x = px + (hash(id, 53) - 0.5) * (18 + 30 * near), y = py + (hash(id, 54) - 0.5) * (6 + 14 * near);
      const length = (8 + 44 * near) * (0.65 + 0.7 * hash(id, 55));
      const c = sample(art, x, y - length * 0.4, [0, 0, 0]);
      const tone = 0.82 + 0.4 * hash(id, 56);
      const [r, g, b] = pigment(c[0] * tone, c[1] * tone + 9, c[2] * tone * 0.9, hash(id, 57));
      blades.push({
        x, y, length, near, r, g, b, patch: n, key: hash(id, 58),
        lean: (hash(id, 59) - 0.4) * 0.55, size: 0.65 + 1.15 * near,
      });
    }
  }
  blades.sort((a, b) => a.y - b.y);

  const gust = (x, t, seed) => {
    const phase = TAU * hash(seed, 24);
    return (0.62 * Math.sin(t * 1.8 - x * 0.019 + phase * 0.45) + 0.38 * Math.sin(t * 3.1 - x * 0.043 + phase))
      * (0.68 + 0.32 * Math.sin(t * 0.61 - x * 0.007 + phase * 0.2));
  };

  return (t, mode, put, hidden) => {
    for (const m of hidden.has('sky') ? [] : under) eddy(m, t, 0.6, put);
    if (!hidden.has('clouds')) sail(Math.max(0, t), 1, 1, 0, put, 1, mode);
    for (const m of hidden.has('field') ? [] : ground) {
      const near = smooth(horizon(m.x), HIGH, m.y);
      const push = (0.35 + 3.8 * near) * gust(m.x, t, m.group) * (0.55 + 0.45 * m.own);
      put(m.x + push, m.y + Math.abs(push) * 0.12, m.dx + push * 0.35, m.dy, m.size,
        m.r, m.g, m.b, m.opacity, m.key, m.z);
    }
    for (const s of hidden.has('blades') ? [] : blades) {
      const tip = (1.2 + 9 * s.near) * gust(s.x, t, s.patch) * (0.7 + 0.6 * s.key);
      let ax = s.x, ay = s.y;
      for (let k = 1; k <= 3; k++) {
        const q = k / 3;
        const bx = s.x + s.lean * s.length * q * q + tip * q * q;
        const by = s.y - s.length * q * (1 - 0.12 * q * Math.abs(s.lean));
        put((ax + bx) / 2, (ay + by) / 2, (bx - ax) * 1.12, (by - ay) * 1.12, s.size * (1.15 - 0.22 * k),
          s.r * (0.86 + 0.09 * k), s.g * (0.86 + 0.09 * k), s.b * (0.9 + 0.04 * k), 0.88, s.key, 0.2 + 0.5 * s.near);
        ax = bx;
        ay = by;
      }
    }
  };
}

const PHOTOS = { maple, merced, green, prairie };

export function makePhoto(art, id) {
  const name = String(id).toLowerCase();
  if (!Object.hasOwn(PHOTOS, name)) throw new Error('unknown photograph: ' + id);
  const scene = PHOTOS[name](art);
  // tide holds a full painting's time to one loop, so the unbounded clock is kept here instead
  let clock = 0, mode = 'air', off = new Set();
  const painting = tide(art, () => ({
    full: true,
    relief: true,
    stableRows: true, // a faded mark keeps its row; only a hidden layer leaves the frame
    editions: [name],
    draw(_, controls, put) {
      scene(clock, mode, put, off);
    },
  }));
  const paint = pictureMean(art);
  return {
    ground: paint,
    dotsGround: painting.dotsGround,
    frame(seconds, look = 'Oil', { clouds = 'air', hidden = [] } = {}) {
      clock = Number.isFinite(seconds) ? seconds : 0;
      mode = clouds === 'off' || clouds === 'drift' ? clouds : 'air';
      off = new Set(hidden);
      return painting.frame(0, look);
    },
  };
}

// The picture's mean colour, a little darkened, for what shows between strokes.
function pictureMean(art) {
  const sum = [0, 0, 0];
  let count = 0;
  for (let p = 0; p + 3 < art.length; p += 4 * 37, count++) {
    for (let j = 0; j < 3; j++) sum[j] += art[p + j];
  }
  return sum.map((v) => Math.round((v / Math.max(1, count)) * 0.72));
}
