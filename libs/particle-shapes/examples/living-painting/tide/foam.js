// Undercurrent's loose water: the spray and whitewater that go with the moving body of the wave.
//   foam(art, profile) -> (t, controls, put) => void
// art is the reference's raw 960x720 RGBA. Seconds t = 0..12, the painting's own pose at 4, so
// nothing is drawn up to then. controls: motion (0 draws nothing), foam 0.3..1.4, break 0..1.3.
// Every mark is a function of t, so any time scrubs to the same frame. At most CAP marks.
import { tideField } from './field.js';

const WIDE = 960, HIGH = 720, CAP = 9000, TAU = Math.PI * 2;
const LIP = 1500, BURST = 2700, CLUSTERS = 96, PER_CLUSTER = 42;
const TROUGH = 312;
// cream, ivory, muted teal, steel blue
const PAINT = [[247, 231, 206], [236, 224, 204], [160, 188, 172], [128, 150, 170]];

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const hash = (i, salt = 0) => {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

// The top of the central wave, [x, y].
const CREST = [[240, 188], [300, 150], [360, 108], [420, 74], [480, 58], [540, 68], [600, 96], [660, 138], [720, 182]];
function crestAt(x) {
  let k = 0;
  while (k < CREST.length - 2 && x > CREST[k + 1][0]) k++;
  const a = CREST[k], b = CREST[k + 1];
  return mix(a[1], b[1], clamp((x - a[0]) / (b[0] - a[0])));
}

// When the lip over x lands: the middle first, the sides up to 0.8 s later.
const landing = (x) => 6.6 + 0.8 * smooth(20, 230, Math.abs(x - 450));

// Ways down from the trough: [start, bend, end, leaves, seconds, share]. Gaps between the rocks,
// the faces of the rocks, and on into the second wave.
const LANES = [
  [370, 318, 440, 430, 418, 630, 7.2, 2.4, 0.2],
  [460, 320, 410, 440, 445, 640, 7.0, 2.6, 0.18],
  [500, 322, 530, 410, 512, 494, 6.9, 1.9, 0.12],
  [560, 320, 635, 440, 622, 614, 7.1, 2.5, 0.19],
  [330, 322, 270, 400, 232, 466, 7.6, 1.9, 0.1],
  [610, 316, 690, 350, 736, 398, 7.3, 1.7, 0.09],
  [640, 302, 715, 272, 812, 338, 6.9, 1.8, 0.12],
];

export function foam(art, profile) {
  const field = tideField(profile);
  const water = {};

  // Lip and trough spray: [x0, born, vx, vy, life, key, size, jitter], fixed once.
  const seeds = (count, salt, make) => {
    const a = new Float32Array(count * 8);
    for (let i = 0; i < count; i++) make(a, i * 8, (j) => hash(salt + i, j));
    return a;
  };
  const lip = seeds(LIP, 1000, (a, p, r) => {
    // gathered in uneven clumps along the lip, never an outline
    const clump = Math.floor(r(1) * 37);
    const x0 = clamp(260 + 430 * hash(clump, 71) + (r(2) - 0.5) * 46, 260, 690);
    const born = mix(4.3, landing(x0) - 0.12, Math.sqrt(r(3)) * 0.82 + 0.18 * hash(clump, 72));
    a.set([x0, born, 10 + 75 * r(4), -85 + 105 * r(5), 0.3 + 0.48 * r(6), r(7), 0.55 + 1.35 * r(8) ** 2, r(9) - 0.5], p);
  });
  const burst = seeds(BURST, 5000, (a, p, r) => {
    const clump = Math.floor(r(1) * 53);
    const x0 = 270 + 420 * hash(clump, 73) + (r(2) - 0.5) * 58;
    const born = landing(x0) - 0.06 + 0.5 * r(3) * r(3) + 0.1 * hash(clump, 74);
    const up = 45 + 190 * r(4) * (0.45 + 0.55 * hash(clump, 75));
    a.set([x0 + 80, born, (r(5) - 0.4) * 190, -up, 0.32 + 0.55 * r(6), r(7), 0.55 + 1.6 * r(8) ** 2, r(9) - 0.5], p);
  });

  // Whitewater: clusters that each take one lane, with their own delay and place across it.
  const clusters = [];
  for (let c = 0; c < CLUSTERS; c++) {
    let pick = (c + 0.5) / CLUSTERS, lane = 0;
    while (lane < LANES.length - 1 && pick > LANES[lane][8]) pick -= LANES[lane++][8];
    clusters.push({
      lane: LANES[lane],
      delay: 1.05 * hash(c, 81) ** 1.4,
      across: hash(c, 82) - 0.5,
      reach: 0.72 + 0.28 * hash(c, 83),
      phase: hash(c, 84) * TAU,
    });
  }
  const wash = seeds(CLUSTERS * PER_CLUSTER, 20000, (a, p, r) => {
    const angle = r(1) * TAU, radius = r(2) ** 0.7;
    a.set([Math.cos(angle) * radius, Math.sin(angle) * radius, r(3), r(4), r(5), r(6), 0.65 + 1.5 * r(7) ** 2, r(8)], p);
  });

  // True where the painting shows dark rock: foam stays off it.
  const onRock = (x, y) => {
    if (!((x < 395 && y > 462 && y < 602) || (x > 605 && y > 392 && y < 568) || (x > 462 && x < 618 && y > 502 && y < 630))) return false;
    const p = ((clamp(y, 0, HIGH - 1) | 0) * WIDE + (clamp(x, 0, WIDE - 1) | 0)) * 4;
    return art[p] > art[p + 2] + 6 && art[p] + art[p + 1] + art[p + 2] < 500;
  };

  // State of the frame being drawn, so that drawing allocates nothing.
  let out = null, marks = 0, strength = 0, body = 1, late = 0;
  const dab = (x, y, dx, dy, size, key, alpha, shadow = 0) => {
    let opacity = alpha * strength;
    if (marks >= CAP || opacity < 0.012) return;
    // only a few small true splashes cross a rock
    if (onRock(x, y)) {
      if (key > 0.05) return;
      size *= 0.6;
      opacity *= 0.6;
    }
    const tone = shadow + ((key * 13.7) % 1);
    const c = PAINT[tone < 0.6 ? 0 : tone < 0.8 ? 1 : key < 0.5 ? 2 : 3];
    const lift = 0.95 + 0.08 * ((key * 7.3) % 1);
    out(x, y, dx, dy, size * body, c[0] * lift, c[1] * lift, c[2] * lift, Math.min(1, opacity), key);
    marks++;
  };

  // A short tumble under gravity, the stroke as long as the way it has just come.
  const fly = (x, y, vx, vy, g, age, life, key, size, alpha) => {
    const q = age / life;
    const px = x + vx * age, py = y + vy * age + 0.5 * g * age * age;
    const sy = vy + g * age;
    const speed = Math.hypot(vx, sy) || 1;
    const long = clamp(speed * 0.028, 1.4, 11) * (0.55 + key) / speed;
    dab(px, py, vx * long, sy * long, size * (1 - 0.3 * q), key,
      alpha * smooth(0, 0.14, q) * (1 - smooth(0.5, 1, q)));
  };

  const thrown = (t) => {
    if (t < 6.7 + 1.5) {
      for (let p = 0; p < lip.length; p += 8) {
        const born = lip[p + 1], life = lip[p + 4], age = t - born;
        if (!(age > 0 && age < life)) continue;
        // where the lip was as this drop left it: forward, and faster and faster down
        const x0 = lip[p], span = landing(x0) - 4.2, u = clamp((born - 4.2) / span);
        const top = crestAt(x0), fall = TROUGH - top;
        const x = x0 + 80 * u ** 1.6 + lip[p + 7] * 16;
        const y = top + fall * u ** 2.6 + lip[p + 7] * 11 + 8;
        const vx = (128 * u ** 0.6) / span + lip[p + 2];
        const vy = (2.6 * fall * u ** 1.6) / span * 0.6 + lip[p + 3];
        fly(x, y, vx, vy, 430, age, life, lip[p + 5], lip[p + 6], 0.72);
      }
    }
    if (t > 6.4 && t < 9) {
      for (let p = 0; p < burst.length; p += 8) {
        const age = t - burst[p + 1], life = burst[p + 4];
        if (!(age > 0 && age < life)) continue;
        fly(burst[p], TROUGH + burst[p + 7] * 24, burst[p + 2], burst[p + 3], 520, age, life,
          burst[p + 5], burst[p + 6], 0.8);
      }
    }
  };

  const rush = (t) => {
    if (t <= 6.7) return;
    for (let c = 0; c < CLUSTERS; c++) {
      const k = clusters[c], [x0, y0, x1, y1, x2, y2, leaves, seconds] = k.lane;
      const age = t - leaves - k.delay;
      if (age <= 0) continue;
      const q = clamp(age / seconds);
      // it runs hard, slows, then draws back a little
      const s = k.reach * (1 - (1 - q) ** 1.7) - 0.13 * smooth(seconds * 0.9, seconds + 1.6, age);
      const r = 1 - s;
      const tx = 2 * (r * (x1 - x0) + s * (x2 - x1)), ty = 2 * (r * (y1 - y0) + s * (y2 - y1));
      const length = Math.hypot(tx, ty) || 1, ux = tx / length, uy = ty / length;
      const wide = k.across * (26 + 58 * s);
      const cx = r * r * x0 + 2 * r * s * x1 + s * s * x2 - uy * wide;
      // near things pass lower and larger; a roll lifts each clump as it tumbles forward
      const roll = Math.abs(Math.sin(k.phase + age * 5.2)) * (1 - q) * 13;
      const cy = r * r * y0 + 2 * r * s * y1 + s * s * y2 + ux * wide - roll;
      const near = 0.78 + 0.5 * smooth(320, 620, cy);
      field.sample(cx, cy, clamp(t - 5, 0, 12), water);
      const surge = 0.85 + 0.3 * water.energy;
      const back = age > seconds ? -1 : 1;
      const spin = k.phase + age * (2.2 + 2 * k.across);
      const cos = Math.cos(spin), sin = Math.sin(spin);
      const spread = (13 + 17 * s) * near;
      const stroke = (2.2 + 9 * (1 - q)) * near;
      for (let i = 0; i < PER_CLUSTER; i++) {
        const p = (c * PER_CLUSTER + i) * 8;
        const born = wash[p + 2] * 0.32;
        if (age <= born) continue;
        const ox = wash[p], oy = wash[p + 1], key = wash[p + 5];
        const turn = (ox * cos - oy * sin) * 0.28, rise = (ox * sin + oy * cos) * 0.22;
        const along = ((ox + turn) * spread * 1.5);
        const side = (oy + rise) * spread * 0.82;
        const x = cx + ux * along - uy * side;
        const y = cy + uy * along + ux * side;
        // each grain gives out in its own time, so the water thins to lace
        const gone = seconds * (0.62 + 0.75 * wash[p + 3]) + 0.35;
        const alpha = smooth(born, born + 0.22, age) * (1 - smooth(gone - 0.75, gone + 0.35, age))
          * (0.34 + 0.46 * wash[p + 4]) * surge * (1 - 0.3 * late);
        const long = stroke * (0.45 + wash[p + 7]) * back;
        dab(x, y, (ux - uy * turn) * long, (uy + ux * turn) * long, wash[p + 6] * near, key, alpha, oy > 0.35 ? 0.3 : 0);
      }
    }
  };

  // Recorded splashes at the rocks, seconds 2..6 of the recording played at 7.5..11.5.
  let splash = 0;
  const fleck = (x, y, vx, vy, alpha, key) => {
    if (y < 370) return;
    const speed = Math.hypot(vx, vy) || 1, long = clamp(speed * 0.035, 1.5, 9) / speed;
    for (let j = 0; j < 3; j++) {
      const own = (key * (17 + j * 12) + j * 0.31) % 1;
      const behind = j * 0.028;
      dab(x - vx * behind + (own - 0.5) * 9, y - vy * behind + (((own * 5.1) % 1) - 0.5) * 7,
        vx * long, vy * long, 0.7 + 1.1 * own, own, alpha * splash * (0.85 - 0.18 * j));
    }
  };

  return (t, controls = {}, put) => {
    const time = clamp(Number.isFinite(t) ? t : 0, 0, 12);
    const motion = Number.isFinite(controls.motion) ? clamp(controls.motion, 0, 1.6) : 1;
    const broken = Number.isFinite(controls.break) ? clamp(controls.break, 0, 1.3) : 1;
    const amount = Number.isFinite(controls.foam) ? clamp(controls.foam, 0.3, 1.4) : 1;
    if (time <= 4 || motion <= 0 || broken <= 0) return;
    out = put;
    marks = 0;
    late = smooth(9, 11.2, time);
    body = 0.86 + 0.14 * amount;
    strength = smooth(0, 0.8, broken) * (0.9 + 0.1 * broken) * smooth(0, 0.15, motion)
      * clamp(0.62 + 0.38 * amount, 0, 1.15) * (1 - 0.9 * smooth(10.8, 12, time));
    thrown(time);
    rush(time);
    splash = smooth(7.5, 8, time) * (1 - smooth(10.9, 11.5, time));
    if (splash > 0) field.spray(time - 5.5, fleck);
    out = null;
  };
}
