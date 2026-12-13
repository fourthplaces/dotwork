// Curls: the sixth edition, the hero study. A hand-composed sea of curling streams, each a file of
// separate brush marks sliding along its own path, turning from ultramarine through peacock and
// malachite to butter cream where it crests, then breaking into turquoise flecks. Small families of
// lighter and darker dabs and broken gold ride with their strokes, so the currents read as travelling.
// curls(art, profile) => draw(t, controls, put). art is the reference's raw 960x720 RGBA; the
// recording (field.js) sets each stream's pace, lift and highlights, and throws the impact spray.
// Paths, field readings and travel are all worked out once, so any t scrubs to the same frame.
import { tideField } from './field.js';

const WIDE = 960, HIGH = 720, LOOP = 12, BUDGET = 108500;
// Room held back for the airborne water drawn last, and for the optional accents to stop short of.
const SPRAY_ROOM = 8500, ACCENT_ROOM = 14000;
const BEAT = 17; // dabs from one travelling family to the next
const KNOT = 0.25, KNOTS = LOOP / KNOT + 1, STEP = 4; // seconds between readings; px between path points
const TAU = Math.PI * 2;

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const finite = (v, rest = 0) => (Number.isFinite(v) ? v : rest);

function hash(i, j = 0) {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((j | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = smooth(0, 1, x - i), fy = smooth(0, 1, y - j);
  return mix(mix(hash(i, j), hash(i + 1, j), fx), mix(hash(i, j + 1), hash(i + 1, j + 1), fx), fy);
}

// Colour ramps: [position, r, g, b]. 0.62 is the crest.
function ramp(stops) {
  const lut = new Uint8ClampedArray(128 * 3);
  for (let i = 0; i < 128; i++) {
    const q = i / 127;
    let k = 0;
    while (k < stops.length - 2 && q > stops[k + 1][0]) k++;
    const a = stops[k], b = stops[k + 1], f = clamp((q - a[0]) / (b[0] - a[0]));
    for (let c = 0; c < 3; c++) lut[i * 3 + c] = mix(a[c + 1], b[c + 1], f);
  }
  return lut;
}

const SURF = ramp([
  [0, 24, 46, 122], [0.14, 14, 50, 82], [0.3, 8, 102, 134], [0.45, 26, 148, 128], [0.55, 128, 204, 166],
  [0.62, 252, 234, 178], [0.71, 245, 207, 126], [0.79, 150, 208, 180], [0.89, 40, 158, 170], [1, 24, 62, 128],
]);
const BANK = ramp([
  [0, 20, 34, 98], [0.2, 11, 48, 76], [0.38, 12, 88, 108], [0.52, 30, 128, 112], [0.62, 118, 188, 150],
  [0.68, 204, 214, 162], [0.78, 58, 154, 142], [0.9, 16, 92, 128], [1, 18, 38, 96],
]);
const WASH = ramp([
  [0, 16, 58, 104], [0.3, 24, 124, 144], [0.5, 80, 176, 168], [0.62, 232, 232, 204], [0.72, 150, 206, 190],
  [0.86, 40, 146, 164], [1, 16, 56, 100],
]);
const DUSK = ramp([
  [0, 214, 118, 82], [0.3, 236, 148, 78], [0.5, 248, 184, 98], [0.62, 255, 224, 156], [0.75, 244, 168, 108],
  [1, 198, 110, 92],
]);

// The composition. p: the path's points; w: half width of the ribbon; n: streams; v: px/s;
// crest: where along the path it turns to cream.
const SKY_FLOWS = [
  { p: [[-30, 120], [70, 82], [165, 76], [228, 100], [222, 133], [188, 140], [174, 120], [192, 108]], w: 20, n: 11, v: 18, crest: 0.45 },
  { p: [[990, 62], [880, 92], [790, 82], [745, 52], [765, 28], [802, 32], [806, 54], [788, 58]], w: 17, n: 9, v: 15, crest: 0.45 },
  { p: [[610, 176], [700, 140], [805, 145], [880, 122], [905, 96], [886, 80], [866, 92], [874, 106]], w: 14, n: 8, v: 14, crest: 0.5 },
  { p: [[190, 52], [300, 36], [420, 46], [520, 24], [640, 38], [720, 92], [800, 112]], w: 16, n: 7, v: 20, crest: 0.6 },
];

const FAR_FLOWS = [
  { p: [[980, 236], [880, 214], [790, 222], [726, 244], [698, 232], [712, 218]], w: 13, n: 9, v: 24, crest: 0.62, ramp: BANK },
  { p: [[-30, 224], [60, 212], [130, 228], [190, 222], [214, 203], [196, 194]], w: 12, n: 8, v: 22, crest: 0.64, ramp: BANK },
  { p: [[700, 262], [790, 240], [870, 246], [990, 226]], w: 18, n: 10, v: 26, crest: 0.55, ramp: BANK },
];

// Rolling jade banks, flowing into one another beneath the waves.
const BANK_FLOWS = [
  { p: [[-40, 448], [80, 408], [205, 418], [305, 366], [388, 306], [470, 345], [570, 372], [640, 340], [650, 310], [626, 304]], w: 34, n: 20, v: 42, crest: 0.66 },
  { p: [[990, 500], [885, 436], [770, 432], [672, 396], [604, 358], [520, 388], [500, 430], [528, 450], [552, 432]], w: 34, n: 20, v: 40, crest: 0.62 },
  { p: [[-40, 512], [90, 462], [230, 486], [350, 470], [470, 506], [585, 482], [690, 420], [830, 394], [990, 420]], w: 30, n: 17, v: 34, crest: 0.6 },
  { p: [[990, 372], [900, 392], [810, 382], [705, 402], [642, 442], [590, 500], [500, 534], [410, 520], [396, 492], [418, 480]], w: 30, n: 17, v: 46, crest: 0.55 },
  { p: [[300, 640], [420, 576], [520, 590], [610, 560], [642, 512], [612, 488], [584, 504], [594, 524]], w: 30, n: 17, v: 38, crest: 0.58 },
  { p: [[-40, 350], [50, 372], [150, 416], [260, 402], [322, 352], [362, 316]], w: 28, n: 15, v: 36, crest: 0.72 },
];

// The waves, back to front.
const WAVE_FLOWS = [
  // the great wave's back and body, nested sweeps into one scroll
  { p: [[-50, 452], [90, 398], [205, 350], [296, 268], [382, 214], [470, 202], [528, 224], [538, 254], [516, 266], [500, 250]], w: 34, n: 27, v: 52, crest: 0.68 },
  { p: [[-50, 370], [80, 345], [190, 290], [288, 208], [390, 164], [492, 156], [572, 188], [606, 236], [592, 274], [557, 280], [540, 255], [556, 239]], w: 30, n: 29, v: 58, crest: 0.64 },
  // wind running up the face, over the top
  { p: [[610, 400], [512, 376], [430, 344], [382, 288], [383, 232], [424, 186], [492, 164], [552, 178], [578, 208], [566, 230]], w: 27, n: 23, v: 64, crest: 0.66 },
  // right-hand curl, turning against the great one
  { p: [[1000, 330], [925, 282], [834, 255], [762, 272], [726, 318], [740, 360], [782, 373], [814, 350], [810, 322], [786, 314], [774, 330]], w: 27, n: 25, v: 48, crest: 0.56 },
  // the little curl at the left
  { p: [[-40, 432], [16, 358], [82, 312], [148, 306], [190, 334], [192, 372], [166, 388], [140, 374], [139, 352], [156, 344]], w: 21, n: 19, v: 40, crest: 0.55 },
  // the great lip: rises from the left, pitches over and rolls back into itself
  { p: [[-50, 300], [70, 268], [178, 236], [276, 172], [368, 131], [462, 116], [556, 130], [630, 170], [668, 224], [660, 278], [620, 310], [570, 310], [537, 280], [540, 244], [568, 226], [598, 236], [600, 258], [582, 264]], w: 31, n: 36, v: 68, crest: 0.56, size: 1.08 },
  // the smaller breaker below
  { p: [[88, 535], [176, 494], [266, 448], [318, 392], [382, 365], [448, 376], [486, 414], [478, 450], [446, 463], [420, 444], [423, 418], [444, 410]], w: 27, n: 28, v: 54, crest: 0.54 },
  // and its under-sweep
  { p: [[120, 470], [230, 460], [312, 428], [366, 396], [416, 400], [436, 420], [424, 432]], w: 19, n: 15, v: 44, crest: 0.6 },
  // fingers of foam hanging from the lips
  { p: [[548, 126], [618, 134], [668, 163], [684, 196], [672, 214], [656, 204], [662, 191]], w: 9, n: 9, v: 44, crest: 0.34, size: 0.85 },
  { p: [[612, 160], [674, 196], [711, 244], [714, 284], [694, 297], [680, 283], [690, 270]], w: 10, n: 9, v: 40, crest: 0.36, size: 0.85 },
  { p: [[402, 124], [456, 92], [510, 89], [541, 108], [534, 126], [517, 122], [520, 110]], w: 9, n: 8, v: 34, crest: 0.45, size: 0.8 },
  { p: [[392, 368], [462, 355], [512, 381], [524, 414], [507, 428], [493, 415], [501, 404]], w: 9, n: 8, v: 38, crest: 0.4, size: 0.85 },
];

// Backwash around the rocks and up the sand.
const WASH_FLOWS = [
  { p: [[470, 560], [430, 500], [356, 476], [262, 462], [172, 482], [96, 474], [-30, 492]], w: 13, n: 10, v: 30, crest: 0.4 },
  { p: [[-30, 640], [82, 600], [202, 598], [318, 588], [396, 548], [432, 512], [418, 486], [393, 490]], w: 22, n: 15, v: 36, crest: 0.66, loose: true },
  { p: [[990, 588], [870, 566], [752, 582], [648, 560], [586, 514], [591, 468], [620, 444], [654, 452]], w: 23, n: 16, v: 40, crest: 0.62, loose: true },
  { p: [[140, 672], [280, 642], [398, 622], [492, 632], [580, 604], [690, 605], [800, 586], [880, 588], [990, 556]], w: 19, n: 12, v: 28, crest: 0.55 },
  { p: [[668, 420], [744, 392], [826, 403], [892, 391], [990, 402]], w: 11, n: 8, v: 30, crest: 0.5 },
];

// Dark air held inside the scrolls: [x, y, radius].
const HOLLOWS = [[566, 262, 42], [508, 300, 48], [782, 334, 25], [163, 360, 18], [445, 428, 20], [600, 508, 18]];
const hollow = (x, y) => {
  let h = 0;
  for (const [cx, cy, r] of HOLLOWS) h = Math.max(h, 1 - smooth(0.45, 1.15, Math.hypot(x - cx, y - cy) / r));
  return h;
};

// Where sea meets sky: the great wave stands above the horizon.
const SKYLINE = [[0, 250], [110, 228], [200, 205], [280, 162], [370, 126], [460, 108], [550, 122], [630, 160], [675, 205], [715, 222], [760, 208], [960, 206]];
function skyline(x) {
  let k = 0;
  while (k < SKYLINE.length - 2 && x > SKYLINE[k + 1][0]) k++;
  const a = SKYLINE[k], b = SKYLINE[k + 1];
  return mix(a[1], b[1], clamp((x - a[0]) / (b[0] - a[0])));
}

// A Catmull-Rom path through the points, resampled every STEP px: x, y, unit tangent.
function spine(points) {
  const dense = [];
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[Math.max(0, i - 1)], b = points[i], c = points[i + 1], d = points[Math.min(points.length - 1, i + 2)];
    for (let j = i ? 1 : 0; j <= 24; j++) {
      const q = j / 24;
      dense.push([0, 1].map((k) => 0.5 * (2 * b[k] + (c[k] - a[k]) * q
        + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * q * q + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * q * q * q)));
    }
  }
  const run = [0];
  for (let i = 1; i < dense.length; i++) run.push(run[i - 1] + Math.hypot(dense[i][0] - dense[i - 1][0], dense[i][1] - dense[i - 1][1]));
  const length = run[run.length - 1], count = Math.max(2, Math.ceil(length / STEP) + 1);
  const at = [];
  for (let i = 0, k = 0; i < count; i++) {
    const s = (i / (count - 1)) * length;
    while (k < run.length - 2 && run[k + 1] < s) k++;
    const f = clamp((s - run[k]) / Math.max(1e-6, run[k + 1] - run[k]));
    at.push([mix(dense[k][0], dense[k + 1][0], f), mix(dense[k][1], dense[k + 1][1], f)]);
  }
  return { at, length };
}

// One group of flows as separate streams, each with its path, readings and travel.
function build(flows, palette, seed, field, spacing) {
  const out = { u: 0, v: 0, lift: 0, foam: 0, energy: 0 };
  const streams = [];
  const sky = palette === DUSK;
  flows.forEach((flow, f) => {
    const { at, length } = spine(flow.p);
    const count = at.length, crest = flow.crest;
    for (let j = 0; j < flow.n; j++) {
      const id = seed + f * 97 + j;
      const lane = clamp(((j + 0.5) / flow.n) * 2 - 1 + (hash(id, 1) - 0.5) * 1.4 / flow.n, -1, 1);
      const path = new Float32Array(count * 4);
      for (let i = 0; i < count; i++) {
        const s = i / (count - 1);
        const a = at[Math.max(0, i - 1)], b = at[Math.min(count - 1, i + 1)];
        const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
        // full through the sweep, drawn to a tight tail in the scroll
        const wide = flow.w * (0.3 + 0.7 * Math.sin(Math.PI * clamp(s * 0.9 + 0.05))) * (1 - (flow.loose ? 0.55 : 0.78) * smooth(0.58, 1, s));
        // a loose tail frays unevenly instead of closing to a neat hook
        const fray = flow.loose ? (noise(s * length * 0.045, id * 0.91) - 0.5) * 17 * smooth(0.45, 0.92, s) : 0;
        const off = lane * wide + fray + (noise(s * length * 0.022, id * 0.37) - 0.5) * 6 * (1 - smooth(0.6, 1, s));
        path[i * 4] = at[i][0] - ((b[1] - a[1]) / len) * off;
        path[i * 4 + 1] = at[i][1] + ((b[0] - a[0]) / len) * off;
      }
      for (let i = 0; i < count; i++) {
        const a = Math.max(0, i - 1) * 4, b = Math.min(count - 1, i + 1) * 4;
        const x = path[b] - path[a], y = path[b + 1] - path[a + 1], len = Math.hypot(x, y) || 1;
        path[i * 4 + 2] = x / len;
        path[i * 4 + 3] = y / len;
      }
      // Read the recording at the crest; integrate its energy into distance travelled.
      const c = Math.round(crest * (count - 1)) * 4;
      const read = new Float32Array(KNOTS * 3), travel = new Float32Array(KNOTS);
      const pace = flow.v * (0.86 + 0.28 * hash(id, 2));
      let last = 0;
      for (let k = 0; k < KNOTS; k++) {
        out.u = out.v = out.lift = out.foam = out.energy = 0;
        // High crests project onto the recording's quiet far edge, so they listen lower, in the
        // body of the surf. The air takes nothing from the water.
        const py = path[c + 1];
        if (!sky) field.sample(path[c], py < 290 ? 290 + 45 * clamp(py / 290) : py, k * KNOT, out);
        read[k * 3] = clamp(finite(out.lift), 0, 3);
        read[k * 3 + 1] = clamp(finite(out.foam));
        read[k * 3 + 2] = clamp(finite(out.energy));
        const speed = pace * (0.75 + 0.55 * read[k * 3 + 2] + 0.2 * clamp(Math.hypot(finite(out.u), finite(out.v)) / 90));
        if (k) travel[k] = travel[k - 1] + ((speed + last) / 2) * KNOT;
        last = speed;
      }
      // outer lanes catch the light; every few lanes runs dark, so the streams read one by one
      const dark = !sky && hash(id, 3) < 0.2 && Math.abs(lane) < 0.8;
      const kind = j % 7 === 3 ? 2 : j % 5 === 1 ? 1 : 0; // 0 brush, 1 long dry streak, 2 pointillist
      const gap = spacing * (kind === 1 ? 1.8 : kind === 2 ? 0.95 : 1);
      streams.push({
        id, path, count, length, read, travel, crest, lane, kind,
        lut: flow.ramp ?? palette,
        dabs: Math.max(4, Math.round(length / gap)),
        size: (flow.size ?? 1) * (0.82 + 0.45 * hash(id, 4)),
        shade: sky ? 0.98 + 0.06 * hash(id, 5) : dark ? 0.56 : 0.86 + 0.26 * hash(id, 5) + (lane < -0.55 ? 0.1 : 0),
        shift: (hash(id, 6) - 0.5) * (sky ? 0.05 : 0.11) - (dark ? 0.16 : 0),
        phase: hash(id, 7),
        sky, loose: !!flow.loose,
        gilt: !sky && hash(id, 8) < 0.42,
        beat: Math.floor(hash(id, 9) * BEAT),
      });
    }
  });
  return streams;
}

// Still marks under and around the water: flat arrays of x, y, dx, dy, size, r, g, b, opacity, key.
function underpaint(art) {
  const sky = [], sea = [], land = [];
  const pixel = (x, y) => (clamp(Math.round(y), 0, HIGH - 1) * WIDE + clamp(Math.round(x), 0, WIDE - 1)) * 4;

  for (let row = 0; row < 46; row++) {
    for (let col = 0; col < 137; col++) {
      const x = col * 7 + (hash(col, row) - 0.5) * 7, y = row * 6 + (hash(row, col) - 0.5) * 6;
      if (y > skyline(x) + 7) continue;
      const h = clamp(y / 206);
      let r = mix(206, 250, h), g = mix(112, 196, h), b = mix(78, 112, h);
      const p = pixel(x, y);
      if (art[p] > art[p + 2] + 28) {
        r = mix(r, art[p], 0.65); g = mix(g, art[p + 1], 0.65); b = mix(b, art[p + 2], 0.65);
      }
      const tone = 0.9 + 0.2 * noise(x * 0.021, y * 0.07);
      const angle = Math.sin(x * 0.011 + y * 0.031) * 0.42 + Math.sin(x * 0.027 - y * 0.014) * 0.2;
      const len = 10 + 11 * hash(col, row + 91);
      sky.push(x, y, Math.cos(angle) * len, Math.sin(angle) * len, 3.6, r * tone, g * tone, b * tone, 0.88, hash(col + 7, row));
    }
  }

  for (let row = 0; row < 76; row++) {
    for (let col = 0; col < 121; col++) {
      const x = col * 8 + (hash(col, row + 200) - 0.5) * 8, y = 108 + row * 8.1 + (hash(row + 200, col) - 0.5) * 8;
      if (y < skyline(x) + 3) continue;
      const roll = noise(x * 0.012, y * 0.021), deep = hollow(x, y);
      const angle = Math.sin(x * 0.014 + y * 0.009) * 0.75 + (noise(x * 0.008, y * 0.011) - 0.5) * 1.5;
      const tone = (0.72 + 0.5 * noise(x * 0.05, y * 0.05)) * (1 - 0.55 * deep);
      const len = 11 + 10 * hash(col, row + 33);
      sea.push(x, y, Math.cos(angle) * len, Math.sin(angle) * len, 4,
        mix(17, 8, roll) * tone, mix(34, 68, roll) * tone, mix(88, 92, roll) * tone, 0.82, hash(col + 3, row + 9));
    }
  }

  // Rocks and sand keep the painting's own colours.
  for (let row = 0, y = 402; y < HIGH + 3; row++, y += 4.3) {
    for (let col = 0; col < 214; col++) {
      const x = col * 4.5 + (hash(col, row + 500) - 0.5) * 4.5, yy = y + (hash(row + 500, col) - 0.5) * 4;
      const p = pixel(x, yy);
      const r = art[p], g = art[p + 1], b = art[p + 2];
      const sand = yy > 690 - x * 0.09;
      const rock = ((x < 388 && yy > 470 && yy < 588) || (x > 608 && yy > 400 && yy < 562)) && r > b + 6 && r + g + b < 520;
      if (!rock && !sand) continue;
      const lum = r * 0.3 + g * 0.59 + b * 0.11;
      const angle = (noise(x * 0.03, yy * 0.03) - 0.5) * 2.2 + (sand ? -0.09 : 0.25);
      const len = sand ? 9 : 4 + 5 * hash(col, row);
      const tone = 0.9 + 0.24 * hash(col + 11, row);
      land.push(x, yy, Math.cos(angle) * len, Math.sin(angle) * len, sand ? 2.7 : 2.6,
        mix(lum, r, 1.12) * tone, mix(lum, g, 1.12) * tone, mix(lum, b, 1.12) * tone, sand ? 0.9 : 0.96, hash(col, row + 77));
    }
  }
  return { sky: new Float32Array(sky), sea: new Float32Array(sea), land: new Float32Array(land) };
}

// Where the water worries the rocks and spills past the hooks: [x, y, reach x, reach y, count].
const SURGES = [
  [62, 497, 32, 9, 42], [150, 484, 38, 11, 55], [236, 464, 36, 9, 55], [296, 525, 22, 24, 55], [362, 545, 34, 14, 60],
  [300, 590, 52, 9, 55], [130, 601, 62, 8, 55], [618, 543, 20, 24, 60], [668, 490, 26, 20, 55], [756, 456, 30, 12, 50],
  [852, 404, 40, 10, 50], [690, 562, 52, 9, 55], [860, 562, 60, 8, 50], [410, 486, 30, 16, 45], [612, 456, 30, 18, 45],
];

// Where drops leave the lips: [x, y, vx, vy, count].
const LIPS = [
  [480, 119, 44, -30, 210], [560, 134, 56, -22, 260], [628, 172, 52, -6, 260], [668, 228, 26, 14, 190],
  [382, 367, 36, -30, 150], [454, 383, 38, -8, 170], [752, 270, -30, -26, 130], [140, 307, 28, -22, 70],
  [610, 478, -24, -30, 90], [398, 505, 20, -34, 90],
];

export function curls(art, profile) {
  const field = tideField(profile);
  const still = underpaint(art);
  const groups = {
    sky: build(SKY_FLOWS, DUSK, 1000, field, 9),
    far: build(FAR_FLOWS, BANK, 2000, field, 6),
    bank: build(BANK_FLOWS, BANK, 3000, field, 5.8),
    wave: build(WAVE_FLOWS, SURF, 5000, field, 4.7),
    wash: build(WASH_FLOWS, WASH, 8000, field, 5.8),
  };

  return function draw(t, controls = {}, put) {
    const time = clamp(finite(t), 0, LOOP);
    const foam = clamp(finite(Number(controls.foam ?? 1), 1), 0.3, 1.4);
    const motion = clamp(finite(Number(controls.motion ?? 1), 1), 0, 1.6);
    const knot = Math.min(KNOTS - 2, Math.floor(time / KNOT)), part = time / KNOT - knot;
    const clock = time * motion;
    let marks = 0, limit = BUDGET - SPRAY_ROOM;
    const mark = (x, y, dx, dy, size, r, g, b, opacity, key) => {
      if (marks >= limit || opacity <= 0.01) return;
      marks++;
      put(x, y, dx, dy, size, r, g, b, opacity, key);
    };
    const spare = () => marks < BUDGET - ACCENT_ROOM;
    // The underpaint never rests: air eddies, sea dabs swing along their arcs, stone only breathes.
    const lay = (a, kind) => {
      for (let i = 0; i < a.length; i += 10) {
        let x = a[i], y = a[i + 1], dx = a[i + 2], dy = a[i + 3];
        const key = a[i + 9], len = Math.hypot(dx, dy) || 1, ux = dx / len, uy = dy / len;
        if (kind === 'land') {
          const p = clock * (0.9 + key) + key * TAU * 7, r = 0.2 + 0.25 * key;
          x += Math.cos(p) * r;
          y += Math.sin(p) * r;
        } else {
          const air = kind === 'sky';
          const p = air
            ? clock * (0.5 + 0.3 * key) + x * 0.011 + y * 0.023 + key * 1.7
            : clock * (0.75 + 0.5 * key) + x * 0.017 - y * 0.011 + key * 2.4;
          const swing = Math.sin(p);
          const along = swing * (air ? 6 : 8);
          const across = air ? Math.sin(p * 1.6 + x * 0.02) * 2.2 : (swing * swing - 0.5) * 3.2;
          x += ux * along - uy * across;
          y += uy * along + ux * across;
          const turn = Math.cos(p) * (air ? 0.09 : 0.15);
          dx -= a[i + 3] * turn;
          dy += a[i + 2] * turn;
        }
        mark(x, y, dx, dy, a[i + 4], a[i + 5], a[i + 6], a[i + 7], a[i + 8], key);
      }
    };

    const flow = (streams, alpha, airy) => {
      for (const s of streams) {
        const { path, count, read, travel, crest, lut, kind, id } = s;
        const moved = (travel[knot] + (travel[knot + 1] - travel[knot]) * part) * motion;
        const lift = mix(read[knot * 3], read[knot * 3 + 3], part);
        const froth = mix(read[knot * 3 + 1], read[knot * 3 + 4], part);
        const energy = mix(read[knot * 3 + 2], read[knot * 3 + 5], part);
        const run = s.phase + moved / s.length;
        for (let d = 0; d < s.dabs; d++) {
          // the file of marks, and which lap this one is on
          const lap = run + (d + (hash(id, d + 10) - 0.5) * 0.7) / s.dabs;
          const q = fract(lap);
          // broken lines: clusters with air between, riding along with the marks
          const cluster = noise(d * 0.23, id * 1.71);
          if (cluster < 0.27) continue;
          // gathering speed up the face, easing into the scroll
          const u = q + (0.34 * Math.sin(TAU * q)) / TAU - (0.12 * Math.sin(2 * TAU * q)) / TAU;
          const at = clamp(u) * (count - 1), i = Math.min(count - 2, at | 0), f = at - i, a = i * 4, b = a + 4;
          let x = path[a] + (path[b] - path[a]) * f;
          let y = path[a + 1] + (path[b + 1] - path[a + 1]) * f;
          const tx = path[a + 2] + (path[b + 2] - path[a + 2]) * f;
          const ty = path[a + 3] + (path[b + 3] - path[a + 3]) * f;
          const grain = hash(id + 41, d);
          y -= lift * 4.5 * Math.sin(Math.PI * u);
          // past the crest the file comes apart into flecks
          const past = smooth(crest + 0.14, 1, u);
          x += (hash(d, id) - 0.5) * 9 * past;
          y += (hash(id, d + 500) - 0.5) * 9 * past + 3 * past * past;

          let shade = u < crest ? (0.62 * u) / crest : 0.62 + (0.38 * (u - crest)) / (1 - crest);
          shade = clamp(shade + s.shift + (grain - 0.5) * 0.09);
          const c = Math.round(shade * 127) * 3;
          const light = Math.max(0, 1 - Math.abs(shade - 0.66) / 0.11);
          let gain = s.shade * (1 + light * (foam - 1) * 0.3 + light * froth * 0.14);
          // a family of dabs, a few pale and then a few deep, carried along with its stroke
          const beat = (d + s.beat) % BEAT;
          const pale = beat < 3 ? (beat === 1 ? 1 : 0.6) : 0;
          if (!s.sky && beat >= 8 && beat < 11) gain *= beat === 9 ? 0.64 : 0.78;
          let opacity = alpha * smooth(0, 0.07, u) * (1 - smooth(0.9, 1, u)) * (0.72 + 0.36 * cluster);
          if (airy) opacity *= 1 - 0.8 * hollow(x, y);

          let len = (7 + 8 * grain) * (0.85 + 0.4 * energy), size = s.size * (1.25 + 1.05 * cluster);
          if (kind === 1) {
            len *= 2.1; size *= 0.52; opacity *= 0.82;
          } else if (kind === 2) {
            len = 1.2; size *= 0.82 + 0.3 * light * foam;
          }
          len *= 1 - 0.68 * past;
          size *= (1 - 0.45 * past) * (0.55 + 0.45 * smooth(0, 0.18, u));
          let red = lut[c] * gain, green = lut[c + 1] * gain, blue = lut[c + 2] * gain;
          if (s.sky) {
            // air stays close to the peach behind it: no dark lanes
            const h = clamp(y / 206), near = 0.64;
            red = mix(red, mix(214, 250, h), near);
            green = mix(green, mix(128, 196, h), near);
            blue = mix(blue, mix(84, 114, h), near);
          }
          if (pale) {
            const q2 = pale * (s.sky ? 0.22 : 0.46), warm = s.sky || shade > 0.5;
            red = mix(red, warm ? 255 : 144, q2);
            green = mix(green, warm ? 232 : 222, q2);
            blue = mix(blue, warm ? 180 : 204, q2);
            size *= 1 + 0.2 * pale;
          }
          mark(x, y, tx * len, ty * len, size, red, green, blue, opacity, grain);
          // a thread of cream along the ridge of the brighter marks
          if (!s.sky && light > 0.45 && kind === 0 && grain < 0.25 + 0.3 * foam) {
            mark(x + ty * 2, y - tx * 2, tx * len * 0.62, ty * len * 0.62, size * 0.42,
              255, 241, 200, opacity * light * clamp(0.35 + 0.45 * foam + 0.25 * froth), fract(grain * 7.3));
          }
          if (s.gilt && spare()) {
            if (beat === 1) {
              // broken gold and ivory, two short touches locked to this dab
              mark(x + ty * 3, y - tx * 3, tx * 8, ty * 8, 0.72, 244, 196, 98, opacity * 0.95, grain);
              mark(x - tx * 12 + ty * 2, y - ty * 12 - tx * 2, tx * 4.5, ty * 4.5, 0.62, 255, 236, 190, opacity * 0.85, fract(grain * 3.7));
            } else if (beat === 0) {
              // two accents that draw in to their dab as it climbs to the crest
              const spread = 2.5 + 9 * (1 - smooth(0.12, crest, u));
              for (let side = -1; side <= 1; side += 2) {
                mark(x - ty * spread * side, y + tx * spread * side, tx * 2.4, ty * 2.4, 0.85,
                  side < 0 ? 250 : 150, side < 0 ? 212 : 226, side < 0 ? 132 : 200, opacity * 0.82, fract(grain * 5.1 + side * 0.2));
              }
            }
          }
          if (s.loose && u > 0.45 && grain < 0.16 && spare()) {
            // foam thrown a little past the hook's edge
            const out = (hash(id, d + 700) < 0.5 ? -1 : 1) * (9 + 17 * hash(id, d + 800));
            mark(x - ty * out, y + tx * out, tx * 2.6, ty * 2.6, 0.7 + 3 * grain,
              150, 216, 196, opacity * clamp(0.5 + 0.3 * foam), fract(grain * 9.1));
          }
        }
      }
    };

    lay(still.sky, 'sky');
    flow(groups.sky, 0.5, false);
    lay(still.sea, 'sea');
    flow(groups.far, 0.85, false);
    flow(groups.bank, 0.88, true);
    flow(groups.wave, 0.96, false);
    lay(still.land, 'land');
    flow(groups.wash, 0.8, true);
    limit = BUDGET;

    // Blue-green flecks that surge up against the rocks and slip back.
    const sea = { u: 0, v: 0, lift: 0, foam: 0, energy: 0 };
    SURGES.forEach(([px, py, rx, ry, n], l) => {
      field.sample(px, py, time, sea);
      const stir = clamp(0.5 * finite(sea.foam) + 0.5 * finite(sea.energy));
      for (let k = 0; k < n; k++) {
        const key = hash(l + 1300, k), life = 1.5 + 1.6 * hash(k, l + 1301);
        const age = fract(hash(k + 7, l + 1302) + clock / life);
        const rise = Math.sin(Math.PI * age);
        const ox = (hash(k, l + 1303) - 0.5) * 2 * rx, oy = (hash(k, l + 1304) - 0.5) * 2 * ry;
        const x = px + ox * (0.75 + 0.45 * age);
        const y = py + oy - rise * (4 + 9 * hash(k, l + 1305) + 8 * stir) + 3 * age;
        const pale = hash(k, l + 1306);
        mark(x, y, 1.5 + 2.5 * key, (age - 0.5) * 3, 0.65 + 1.5 * key * key,
          mix(58, 214, pale * pale), mix(158, 238, pale), mix(156, 214, pale),
          smooth(0, 0.22, age) * (1 - smooth(0.6, 1, age)) * clamp(0.45 + 0.3 * foam + 0.25 * stir), key);
      }
    });

    // Drops carried over the lips: bright as they leave, turquoise as they fall apart.
    LIPS.forEach(([px, py, vx, vy, n], l) => {
      const many = Math.round(n * (0.45 + 0.55 * foam));
      for (let k = 0; k < many; k++) {
        const key = hash(l + 900, k), life = 1.3 + 1.5 * hash(k, l + 901);
        const age = fract(hash(k + 13, l) + (time * motion) / life), age_s = age * life;
        const wx = vx * (0.5 + hash(k, l + 902)), wy = vy * (0.35 + 1.2 * hash(k, l + 903));
        const x = px + (hash(k, l + 904) - 0.5) * 46 + wx * age_s;
        const y = py + (hash(k, l + 905) - 0.5) * 16 + wy * age_s + 21 * age_s * age_s;
        const cool = smooth(0.3, 0.85, age);
        const sx = wx, sy = wy + 42 * age_s, speed = Math.hypot(sx, sy) || 1;
        const len = (2 + 5 * hash(k, l + 906)) * (1 - 0.7 * age);
        mark(x, y, (sx / speed) * len, (sy / speed) * len, (0.7 + 1.5 * key * key) * (1 - 0.45 * age),
          mix(255, 70, cool), mix(236, 174, cool), mix(188, 182, cool),
          smooth(0, 0.08, age) * (1 - smooth(0.65, 1, age)) * 0.92, key);
      }
    });

    // Where the recording says water hits rock.
    let thrown = 0;
    field.spray(time, (x, y, vx, vy, alpha, key) => {
      if (thrown >= 5000) return;
      thrown++;
      const k = clamp(finite(key, 0.5));
      mark(x, y, clamp(finite(vx) * 0.07, -11, 11), clamp(finite(vy) * 0.07, -11, 11), 0.75 + 1.5 * k * k * foam,
        mix(178, 255, k), mix(222, 238, k), mix(206, 204, k), clamp(finite(alpha) * (0.55 + 0.4 * foam)), k);
    });
  };
}
