// The cool paintings of the directed studies: Falls (a brook that bends, spills and pools in a rock
// canyon) here, and Veil (northern lights over a snowy night) in aurora.js.
//   falls(art) -> { at(x, y, r, g, b), bind(s), breathe(s, u, motion), extra(u, motion, relief, stroke, put) }
// Coordinates are the 960x720 art; u is the share of the 12 s loop, so every beat here is a whole number.
export { veil } from './aurora.js';

const TAU = Math.PI * 2, DOWN = Math.PI / 2;
const UNDER = 0, ACCENT = 2; // sow's layers

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const hash = (i, salt = 0) => fract(Math.sin(i * 127.1 + salt * 311.7 + 0.5) * 43758.5453);
const lumOf = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;
const swell = (q) => smooth(0, 0.18, q) * (1 - smooth(0.72, 1, q));
// how far water at height y has broken into froth: silk above, beads at the foot
const froth = (y) => smooth(442, 494, y);

const still = (angle = 0, z = -0.2) => ({ kind: 'land', angle, span: 0, lift: 0, z });

// ---------------------------------------------------------------------------------------------- Falls

// The brook's way from its head to the ledge: x, y, half width.
const BROOK = [
  [90, 42, 17], [174, 55, 19], [132, 72, 20], [65, 90, 23], [140, 109, 26], [230, 118, 30],
  [322, 144, 36], [405, 170, 46], [452, 214, 70],
];

// The nearest reach of the brook, with a tangent blended across its bends.
function brook(x, y) {
  let near = Infinity, sx = 0, sy = 0, along = 0, total = 0;
  for (let i = 1; i < BROOK.length; i++) {
    const [ax, ay, aw] = BROOK[i - 1], [bx, by, bw] = BROOK[i];
    const vx = bx - ax, vy = by - ay, len = Math.hypot(vx, vy);
    const q = clamp(((x - ax) * vx + (y - ay) * vy) / (len * len));
    const d = Math.hypot(x - ax - vx * q, y - ay - vy * q) / mix(aw, bw, q);
    const pull = 1 / (0.02 + d ** 4);
    sx += (vx / len) * pull;
    sy += (vy / len) * pull;
    total += pull;
    if (d < near) {
      near = d;
      along = (i - 1 + q) / (BROOK.length - 1);
    }
  }
  return { near, angle: Math.atan2(sy / total, sx / total), along };
}

// Ivory, mint and blue read as water; olive moss and violet rock do not.
const watery = (r, g, b) => {
  const lum = lumOf(r, g, b);
  return (lum > 150 && b > r * 0.72) || (lum > 75 && g > r + 18 && b > g * 0.68 && b > r + 10);
};
const leafy = (r, g, b) => g > r * 0.96 && g > b * 1.18 && g > 48;

export function falls() {
  // one curve for lip and curtain: over the ledge, then near vertical and fanned by y 250
  const pour = (x, y) => mix(0.33, DOWN - 0.22 * clamp((x - 462) / 155, -1, 1), smooth(145, 250, y));
  const hook = (y) => 0.55 * (1 - smooth(170, 250, y));

  function at(x, y, r, g, b) {
    if (watery(r, g, b)) {
      // the pool, widening away from the foot of the fall
      if (y >= 590 && x > 285) {
        const dx = x - 475, dy = y - 525;
        return { kind: 'flow', angle: Math.atan2(dy * 1.7, dx), span: 24, lift: 0.08, z: clamp(0.3 + (y - 590) / 260),
          long: 0.7, cycles: 3 };
      }
      // spray fanning from where the curtain lands, some of it thrown up
      if (y >= 475 && y < 590 && x >= 225 && x <= 780) {
        const out = (x - 470) / 210;
        const up = hash(Math.floor(x / 23) * 57 + Math.floor(y / 19), 3) < 0.38;
        return { kind: 'mist', angle: Math.atan2(up ? -0.75 : 0.35 + (y - 475) / 300, out),
          span: up ? 34 : 28, lift: 0.3, z: 0.45, long: 0.85, cycles: 4, curve: (out < 0 ? -1 : 1) * 0.55 };
      }
      // the steep curtain
      if (y >= 185 && y < 510 && x >= 305 && x <= 640) {
        const drop = smooth(185, 500, y);
        return { kind: 'flow', angle: pour(x, y), span: 48 + 54 * drop, lift: 0.22, z: 0.05 + 0.3 * drop,
          long: 1.45 + 0.45 * drop, cycles: drop < 0.45 ? 4 : 5, curve: hook(y) };
      }
      // the lip, turning over the ledge
      if (y >= 138 && y < 185 && x > 290 && x <= 590) {
        const turn = smooth(145, 185, y);
        return { kind: 'flow', angle: pour(x, y), span: 34 + 6 * turn, lift: 0.14 + 0.08 * turn, z: 0.02 + 0.03 * turn,
          long: 1.3 + 0.15 * turn, cycles: 4, curve: hook(y) };
      }
      const way = brook(x, y);
      if (way.near <= 1.15) {
        return { kind: 'flow', angle: way.angle, span: 19 + 24 * way.along * way.along, lift: 0.06,
          z: -0.35 + 0.35 * way.along, long: 1.1, cycles: way.along < 0.6 ? 3 : 4 };
      }
    }
    if (leafy(r, g, b) && ((x < 260 && y > 190) || (x > 700 && y > 120))) {
      const lean = (x < 480 ? 0.55 : -0.55) + (hash(Math.floor(x / 31) * 41 + Math.floor(y / 29), 5) - 0.5) * 0.7;
      return { kind: 'root', angle: -DOWN + lean, span: 0, lift: 0, z: y > 420 ? 0.4 : 0.05 };
    }
    return still(lumOf(r, g, b) > 70 ? 0.35 : 1.1, y > 520 ? 0.05 : -0.25);
  }

  // Two materials in the falling water: each mark there carries its silk shape and its froth shape.
  // Rock, moss and the pool's rings are left as sown.
  function bind(s) {
    if (s.kind !== 'flow' && s.kind !== 'mist') return;
    if (s.y < 185 || s.y >= 590 || s.x < 225 || s.x > 780) return;
    const a = hash(s.key * 977, 51), b = hash(s.key * 977, 52);
    const accent = s.layer === ACCENT, under = s.layer === UNDER;
    let silk, bead;
    if (s.backing) {
      // short but broad at the foot, so the ground stays covered
      silk = [s.length, s.size, s.opacity];
      bead = [4.5, 5.6, 1];
    } else if (under) {
      silk = [14 + 8 * a, s.size * 0.95, s.opacity];
      bead = [2 + 2 * a, 3.3, s.opacity];
    } else if (accent) {
      silk = [24 + 15 * a, 0.9 + 0.8 * b, 0.34 + 0.2 * b];
      bead = [0.4 + 0.6 * a, 0.8 + 0.9 * b, 0.4 + 0.25 * b];
    } else {
      silk = [13 + 17 * a, 1.2 + 0.9 * b, 0.82 + 0.12 * b];
      bead = [0.4 + 1.2 * a, 1.2 + 1.7 * b * b, 0.72 + 0.23 * a];
    }
    s.pour = { silk, bead };
    shape(s, froth(s.y));
  }

  function shape(s, q) {
    const { silk, bead } = s.pour;
    s.length = mix(silk[0], bead[0], q);
    s.size = mix(silk[1], bead[1], q);
    s.opacity = mix(silk[2], bead[2], q);
  }

  // y, q and travel are where the caller has carried the mark, its lifetime and its stride
  function breathe(s, u, motion, y = s.y, q = 0, travel = 0) {
    const reach = Math.min(1, motion);
    // how much further gravity has yet to take it: slow at the top, fast at the bottom, same start and end
    let fall = 0;
    if (s.pour && s.layer !== UNDER) {
      if (reach && s.kind === 'flow') fall = -0.5 * travel * q * (1 - q);
      shape(s, froth(reach ? y + s.uy * fall : s.y));
    }
    if (!reach) return null;
    if (s.kind === 'root') {
      // one slow breath for each frond, neighbours together
      const beat = Math.sin(TAU * (u * 2 + s.x / 610 + s.y / 830));
      return [0.5 * beat * reach, 0, 0, 1, 0.045 * beat * reach];
    }
    if (s.kind !== 'flow' && s.kind !== 'mist') return null;
    if (s.y >= 590 && s.x > 285) {
      // rings leaving the foot of the fall
      const dx = s.x - 475, dy = (s.y - 525) * 2.1, d = Math.hypot(dx, dy) || 1;
      const ring = Math.sin(TAU * (d / 74 - u * 5));
      return [(dx / d) * ring * 2.6 * reach, (dy / d) * ring * 1.3 * reach, 0.04 * ring * reach, 1 + 0.11 * ring * reach, 0];
    }
    // bright clots riding down, each strand of water on its own beat
    const strand = hash(Math.floor((s.x + 7 * Math.sin(s.y * 0.04)) / 26), 9);
    const clot = Math.sin(TAU * ((s.y + s.x * 0.25) / 104 - u * 7 + strand));
    const side = clot * mix(0.5, 1.4, froth(s.y)) * reach;
    return [s.ux * fall - s.uy * side, s.uy * fall + s.ux * side, 0.045 * clot * reach, 1 + 0.09 * clot * reach, 0];
  }

  // long silky strides down the curtain, then plumes of mist and a few thrown drops at its foot
  const strides = [], mist = [], drops = [];
  for (let i = 0; i < 168; i++) {
    const group = Math.floor(i / 6);
    strides.push({
      x: 334 + 256 * hash(group, 11) + (hash(i, 12) - 0.5) * 22,
      phase: hash(group, 13) + (hash(i, 14) - 0.5) * 0.16,
      cycles: 3 + (group % 2),
      length: 18 + 20 * hash(i, 15),
      size: 0.8 + 0.8 * hash(i, 17),
      key: hash(i, 16),
    });
  }
  for (let plume = 0; plume < 11; plume++) {
    const x = 340 + 29 * plume + 18 * (hash(plume, 61) - 0.5);
    const y = 494 + 34 * hash(plume, 62);
    for (let i = 0; i < 46; i++) {
      const id = plume * 46 + i;
      mist.push({
        x: x + 16 * (hash(id, 63) - 0.5),
        y: y + 10 * (hash(id, 64) - 0.5),
        // the plume leans away from the middle of the fall
        out: (x - 475) * 0.22 + 70 * (hash(id, 65) - 0.5),
        rise: 14 + 62 * hash(id, 66) * (0.5 + 0.5 * hash(plume, 67)),
        phase: hash(plume, 68) + 0.3 * hash(id, 69),
        cycles: 3 + (plume % 3),
        size: 0.6 + 1.1 * hash(id, 70) * hash(id, 71),
        key: hash(id, 72),
      });
    }
  }
  for (let i = 0; i < 90; i++) {
    drops.push({
      out: (hash(i, 21) - 0.5) * 2,
      rise: 18 + 48 * hash(i, 22) * hash(i, 23),
      phase: hash(i, 24),
      cycles: 5 + (i % 3),
      size: 0.7 + 0.9 * hash(i, 25),
      key: hash(i, 26),
    });
  }

  function extra(u, motion, relief, stroke, put) {
    const reach = Math.min(1, motion), seen = smooth(0, 0.12, motion);
    if (!seen) return;
    for (const p of strides) {
      const q = fract(u * p.cycles + p.phase);
      // gathering speed; less motion draws each stride in about its own place on the curtain
      const fall = mix(p.key, q * (0.4 + 0.6 * q), reach);
      const fan = (p.x - 462) / 155;
      const x = p.x + fan * 30 * fall, y = 200 + 286 * fall;
      const vx = fan * 30, vy = 286, n = Math.hypot(vx, vy);
      const broken = froth(y);
      const long = p.length * (0.65 + 0.55 * q) * (1 - 0.94 * broken) * stroke;
      const z = 0.2 + 0.25 * fall;
      put(x, y + 3 * relief * fall, (vx / n) * long, (vy / n) * long, p.size * (1 + 0.5 * broken),
        206, 244, 231, 0.55 * swell(q) * seen, p.key, z);
    }
    for (const p of mist) {
      const q = fract(u * p.cycles + p.phase);
      const way = mix(p.key, q, reach);
      // bursts from the impact, then slows, lofts and spreads as it thins
      const burst = 1 - (1 - way) * (1 - way);
      const x = p.x + p.out * burst + 3 * Math.sin(TAU * (way + p.key)) * way;
      const y = p.y - p.rise * burst + 12 * way * way;
      const vx = p.out * (1 - way), vy = -p.rise * (1 - way) + 12 * way, n = Math.hypot(vx, vy) || 1;
      const long = 0.7 * stroke;
      const z = 0.4 + 0.3 * way;
      put(x, y + 6 * relief * (z - 0.55), (vx / n) * long, (vy / n) * long, p.size * (1 - 0.4 * way),
        232, 244, 236, 0.66 * smooth(0, 0.12, q) * (1 - smooth(0.35, 1, q)) * seen, p.key, z);
    }
    for (const p of drops) {
      const q = fract(u * p.cycles + p.phase);
      const way = mix(p.key, q, reach);
      const x = 478 + p.out * (40 + 225 * way);
      const y = 512 + 34 * way - p.rise * 4 * q * (1 - q) * reach;
      const vx = p.out * 225, vy = 34 - p.rise * 4 * (1 - 2 * q), n = Math.hypot(vx, vy) || 1;
      const long = 1.4 * stroke;
      const z = 0.45 + 0.3 * q;
      put(x, y + 8 * relief * (z - 0.6), (vx / n) * long, (vy / n) * long, p.size,
        244, 241, 219, 0.72 * swell(q) * seen, p.key, z);
    }
  }

  return { at, bind, breathe, extra };
}
