// Rooted wheat for Gust. Every blade is a damped two-joint oscillator of its own stiffness, damping
// and lag, driven by short local gusts that cross the field left to right. The response is solved
// per harmonic of the loop, so any time is seekable, the loop has no seam and nothing is stepped.
//   wheatWind() -> { blade(id, x, y), pose(blade, u) }
//   straws(art, wind, clear) -> extra(u, motion, relief, stroke, put)
//     clear(x, y): false where no straw may cross (the poppies)
import { sample } from './surf.js';

const WIDE = 960, HIGH = 720, TAU = Math.PI * 2;
const HARMONICS = 14, GUSTS = 11;

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
export const hash = (i, salt = 0) => {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

// How far up a stem a point stands: 0 at the foot, 1 at the tip.
export const profile = (h) => ({
  low: Math.pow(h, 1.6),
  high: Math.pow(clamp((h - 0.45) / 0.55), 1.5),
});

export function wheatWind() {
  const gusts = Array.from({ length: GUSTS }, (_, j) => ({
    start: (j + 0.7 * hash(j, 1)) / GUSTS, // when it enters at the left
    cross: 0.2 + 0.14 * hash(j, 2), // share of the loop it takes to cross
    x: WIDE * hash(j, 3),
    wide: 220 + 260 * hash(j, 4),
    y: 320 + 400 * hash(j, 5),
    deep: 80 + 130 * hash(j, 6),
    force: 0.7 + 0.6 * hash(j, 7),
    long: 0.018 + 0.02 * hash(j, 8), // its duration, as a share of the loop
  }));

  // A blade's whole loop, fixed once: Fourier terms of its lower and upper joints.
  function blade(id, x, y) {
    const stiff = 9 + 9 * hash(id, 21), upper = stiff * (1.5 + 0.5 * hash(id, 22));
    const damp = 0.16 + 0.18 * hash(id, 23), loose = 0.11 + 0.12 * hash(id, 24);
    const lag = (hash(id, 25) - 0.5) * 0.035, answer = 0.75 + 0.5 * hash(id, 26);
    const terms = new Float32Array(HARMONICS * 4);
    for (const g of gusts) {
      const near = Math.exp(-(((x - g.x) / g.wide) ** 2) - ((y - g.y) / g.deep) ** 2);
      const force = answer * g.force * (0.12 + 0.88 * near) * g.long * Math.sqrt(TAU) * 1.3;
      const arrives = g.start + (g.cross * x) / WIDE + 0.012 * Math.sin(y * 0.023 + g.x) + lag;
      for (let k = 1; k <= HARMONICS; k++) {
        const size = force * Math.exp(-0.5 * (TAU * k * g.long) ** 2);
        const cr = size * Math.cos(TAU * k * arrives), ci = -size * Math.sin(TAU * k * arrives);
        const r = k / stiff, a = 1 - r * r, b = 2 * damp * r, m = a * a + b * b;
        const lr = (cr * a + ci * b) / m, li = (ci * a - cr * b) / m;
        // the upper joint is quicker, and is thrown about by the lower one
        const s = k / upper, c = 1 - s * s, d = 2 * loose * s, n = c * c + d * d;
        const fr = cr + 0.4 * s * s * lr, fi = ci + 0.4 * s * s * li;
        const at = (k - 1) * 4;
        terms[at] += lr;
        terms[at + 1] += li;
        terms[at + 2] += (fr * c + fi * d) / n;
        terms[at + 3] += (fi * c - fr * d) / n;
      }
    }
    return {
      terms, low: 0, high: 0, seen: -1,
      beat: 3 + Math.floor(4 * hash(id, 27)), // a small breeze of its own, whole cycles a loop
      phase: hash(id, 28),
    };
  }

  const cos = new Float64Array(HARMONICS), sin = new Float64Array(HARMONICS);
  let clock = -1, tick = 0;
  // The blade's bend at u, rightward positive, about -1..1.6.
  function pose(b, u) {
    if (u !== clock) {
      clock = u;
      tick++;
      for (let k = 0; k < HARMONICS; k++) {
        cos[k] = Math.cos(TAU * (k + 1) * u);
        sin[k] = Math.sin(TAU * (k + 1) * u);
      }
    }
    if (b.seen !== tick) {
      let low = 0, high = 0;
      for (let k = 0; k < HARMONICS; k++) {
        const at = k * 4;
        low += b.terms[at] * cos[k] - b.terms[at + 1] * sin[k];
        high += b.terms[at + 2] * cos[k] - b.terms[at + 3] * sin[k];
      }
      low = 2 * low + 0.14 * Math.sin(TAU * (b.beat * u + b.phase));
      high = 2 * high + 0.2 * Math.sin(TAU * (b.beat * u + b.phase - 0.14));
      // soft limit: a hard gust never folds a stem over
      b.low = (1.3 * low) / Math.sqrt(1 + 0.6 * low * low);
      b.high = (1.3 * high) / Math.sqrt(1 + 0.6 * high * high);
      b.seen = tick;
    }
    return b;
  }

  return { blade, pose };
}

// Separate tapered straws through the field, mostly in front, leaning up and right as the paint does.
export function straws(art, wind, clear) {
  const PARTS = 5, list = [], here = [0, 0, 0];

  const paint = (x, y, warm, tone) => {
    sample(art, x, y, here);
    return [
      clamp(mix(here[0], 236, warm) * tone, 0, 255),
      clamp(mix(here[1], 194, warm) * tone, 0, 255),
      clamp(mix(here[2], 102, warm) * tone, 0, 255),
    ];
  };

  for (let i = 0; i < 720; i++) {
    const id = 700000 + i;
    const x = -30 + 990 * hash(id, 1), y = 748 - 340 * Math.pow(hash(id, 2), 1.7);
    const near = smooth(390, HIGH, y);
    const length = (30 + 85 * near) * (0.65 + 0.7 * hash(id, 3));
    const angle = -Math.PI / 2 + 0.42 + 0.17 * Math.sin(x * 0.019 + y * 0.011) + 0.4 * (hash(id, 4) - 0.5);
    const arch = 0.15 + 0.4 * hash(id, 5);
    // the rest stance: a few straight runs, each bowing a little further over
    const points = [[x, y]];
    for (let k = 0; k < PARTS; k++) {
      const a = angle + arch * ((k + 0.5) / PARTS) ** 2;
      const [px, py] = points[k];
      points.push([px + (Math.cos(a) * length) / PARTS, py + (Math.sin(a) * length) / PARTS]);
    }
    if (!points.every(([px, py]) => clear(px, py))) continue;

    const warm = 0.18 + 0.3 * hash(id, 6), tone = hash(id, 7) < 0.3 ? 0.78 : 0.96 + 0.14 * hash(id, 8);
    list.push({
      id, x, y, near, length, points,
      size: (0.8 + 0.9 * near) * (0.8 + 0.4 * hash(id, 9)),
      colours: Array.from({ length: PARTS }, (_, k) =>
        paint((points[k][0] + points[k + 1][0]) / 2, (points[k][1] + points[k + 1][1]) / 2, warm, tone)),
      ear: hash(id, 10) < 0.45,
      blade: wind.blade(id, x, y),
    });
  }
  list.sort((a, b) => a.y - b.y);

  const bent = Array.from({ length: PARTS + 1 }, () => [0, 0]);

  return (u, motion, relief, stroke, put) => {
    const force = motion > 0 ? Math.min(1.6, motion) : 0;
    for (const s of list) {
      const { low, high } = force ? wind.pose(s.blade, u) : { low: 0, high: 0 };
      const reach = (3.5 + 7.5 * s.near) * force;
      for (let k = 0; k <= PARTS; k++) {
        const q = profile(k / PARTS);
        const push = reach * (0.55 * low * q.low + 0.45 * high * q.high);
        bent[k][0] = s.points[k][0] + push;
        bent[k][1] = s.points[k][1] + 0.3 * push * (k / PARTS) + (push * push * 0.6) / s.length;
      }
      const z = 0.15 + 0.55 * s.near;
      for (let k = 0; k < PARTS; k++) {
        const [ax, ay] = bent[k], [bx, by] = bent[k + 1];
        const [r, g, b] = s.colours[k];
        put((ax + bx) / 2, (ay + by) / 2, (bx - ax) * 1.2 * stroke, (by - ay) * 1.2 * stroke,
          s.size * (1 - 0.13 * k), r, g, b, 0.86, hash(s.id, 40 + k), z);
      }
      if (!s.ear) continue;
      // grains along the last run, carried by the same tip
      const [ax, ay] = bent[PARTS - 1], [bx, by] = bent[PARTS];
      const way = Math.atan2(by - ay, bx - ax), [r, g, b] = s.colours[PARTS - 1];
      const grain = (3 + 4 * s.near) * stroke;
      for (let k = 0; k < 5; k++) {
        const side = k === 4 ? 0 : k % 2 ? 1 : -1, along = k * (1.6 + 1.6 * s.near);
        const a = way + side * 0.42;
        put(bx + Math.cos(way) * along - Math.sin(way) * side * s.size,
          by + Math.sin(way) * along + Math.cos(way) * side * s.size,
          Math.cos(a) * grain, Math.sin(a) * grain, s.size * (1.15 - 0.1 * k),
          Math.min(255, r * 1.08), Math.min(255, g * 1.06), b, 0.9, hash(s.id, 50 + k), z);
      }
    }
  };
}
