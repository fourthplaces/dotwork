// Composition guides for the directed paintings: what moves in each, and which way.
//   field(name, art) -> { at(x, y, r, g, b), breathe(s, u, motion), extra?(u, motion, relief, stroke, put) }
// Coordinates are the 960x720 painting, y down; u is the fraction 0..1 of the loop.
import { falls, veil } from './direction-cool.js';
import { profile, straws, wheatWind } from './wheat.js';

const WIDE = 960, HIGH = 720, TAU = Math.PI * 2;
const UNDER = 0; // sow's underpaint layer
const CELL = 8, COLS = WIDE / CELL + 1, ROWS = HIGH / CELL + 1;

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const noise = (i, salt) => fract(Math.sin(i * 127.1 + salt * 311.7) * 43758.5453);
const lumAt = (art, x, y) => {
  const p = (Math.round(clamp(y, 0, HIGH - 1)) * WIDE + Math.round(clamp(x, 0, WIDE - 1))) * 4;
  return art[p] * 0.3 + art[p + 1] * 0.59 + art[p + 2] * 0.11;
};
const cellOf = (x, y) => Math.round(clamp(y, 0, HIGH) / CELL) * COLS + Math.round(clamp(x, 0, WIDE) / CELL);

// ---- Ember: a tall fire against a blue twilight forest ------------------------------------------

// The tongues of the fire, from foot to tip, with each one's reach and strength.
const TONGUES = [
  { reach: 125, force: 1, path: [[374, 550], [420, 406], [500, 332], [538, 248], [567, 172], [671, 145], [745, 110], [765, 45]] },
  { reach: 85, force: 0.7, path: [[370, 540], [318, 450], [322, 372], [368, 300], [382, 232]] },
  { reach: 80, force: 0.7, path: [[430, 545], [545, 478], [592, 402], [650, 342], [668, 272]] },
];

function ember(art) {
  // per cell: the way the fire runs there, and how strongly it stirs
  const flowX = new Float32Array(COLS * ROWS), flowY = new Float32Array(COLS * ROWS);
  const stirAt = new Float32Array(COLS * ROWS), glowAt = new Float32Array(COLS * ROWS);
  for (let row = 0; row < ROWS; row++) {
    for (let col = 0; col < COLS; col++) {
      const x = col * CELL, y = row * CELL, i = row * COLS + col;
      let sx = 0, sy = 0, total = 0, near = 0;
      for (const { reach, force, path } of TONGUES) {
        for (let k = 1; k < path.length; k++) {
          const [ax, ay] = path[k - 1], [bx, by] = path[k];
          const vx = bx - ax, vy = by - ay, len = Math.hypot(vx, vy);
          const q = clamp(((x - ax) * vx + (y - ay) * vy) / (len * len));
          const d = Math.hypot(x - ax - vx * q, y - ay - vy * q);
          const w = force / (d * d * d * d + 6000);
          sx += (vx / len) * w;
          sy += (vy / len) * w;
          total += w;
          near = Math.max(near, force * (1 - smooth(reach * 0.3, reach, d)));
        }
      }
      const len = Math.hypot(sx, sy) || total;
      flowX[i] = sx / len;
      flowY[i] = sy / len;
      // still at the trunks, the logs and the floor
      stirAt[i] = near * smooth(140, 205, x) * (1 - smooth(790, 850, x)) * (1 - smooth(470, 548, y));
      glowAt[i] = 1 - smooth(90, 420, Math.hypot((x - 450) * 0.85, y - 420));
    }
  }

  const at = (x, y, r, g, b) => {
    const i = cellOf(x, y);
    const lum = r * 0.3 + g * 0.59 + b * 0.11;
    const trunk = x < 140 || x > 850;
    const warm = r - b > 45 && r > 120 && lum > 75;
    // below the log line only the bright flame itself may move
    const flame = warm && !trunk && y <= 550 && (y <= 520 || (r > 200 && g > 130));

    if (flame && x > 595 && x < 840 && y < 230 && stirAt[i] < 0.2) {
      // painted sparks, lifted away from the fire
      return { kind: 'glow', angle: -0.9 + 0.25 * Math.sin(y * 0.05), span: 16, lift: 0.1, z: 0.3, cycles: 2, curve: 0.3 };
    }
    if (flame) {
      let tx = flowX[i], ty = flowY[i];
      // follow the painted contour where it runs roughly the same way
      const gx = lumAt(art, x + 5, y) - lumAt(art, x - 5, y);
      const gy = lumAt(art, x, y + 5) - lumAt(art, x, y - 5);
      const edge = Math.hypot(gx, gy);
      if (edge > 10) {
        let cx = -gy / edge, cy = gx / edge;
        let dot = cx * tx + cy * ty;
        if (dot < 0) {
          cx = -cx;
          cy = -cy;
          dot = -dot;
        }
        const q = 0.75 * smooth(10, 60, edge) * smooth(0.4, 0.75, dot);
        tx = mix(tx, cx, q);
        ty = mix(ty, cy, q);
      }
      const core = g > 165 && r > 215;
      const body = stirAt[i];
      return {
        kind: core ? 'glow' : 'flow',
        angle: Math.atan2(ty, tx),
        span: (core ? 40 : 25) * (0.55 + 0.45 * body),
        lift: core ? 0.16 : 0.1,
        z: core ? 0.45 : 0.15 + 0.2 * body,
        long: 1.55,
        cycles: core ? 4 : 3,
        curve: 0.24 * Math.sin(y * 0.031 + x * 0.017),
      };
    }
    if (x > 640 && x < 840 && y > 375 && y < 454 && b >= r - 5 && lum > 45) {
      return { kind: 'flow', angle: 0.03 * Math.sin(x * 0.04), span: 7, lift: 0.03, z: -0.35, long: 1.1, cycles: 1 };
    }
    if (!trunk && y < 420 && b > r + 8 && lum > 40) {
      return { kind: 'sky', angle: -0.12, span: 6, lift: 0, z: -0.6, cycles: 1 };
    }
    const angle = y > 520 ? (x < 480 ? 0.4 : -0.4) : -Math.PI / 2;
    return { kind: 'land', angle, span: 0, lift: 0, z: y > 520 || trunk ? 0.35 : -0.2 };
  };

  const breathe = (s, u, motion) => {
    if (!(motion > 0)) return null;
    const i = cellOf(s.x, s.y);
    const fiery = s.kind === 'flow' || s.kind === 'glow';
    const flicker = 0.65 * Math.sin(TAU * (u * 5 + s.y / 260)) + 0.35 * Math.sin(TAU * (u * 8 + s.x / 310));
    const reach = Math.min(1.6, motion);
    if (s.kind === 'land') {
      // firelight falls on wood and needles, which stay where they are
      const lit = glowAt[i] * clamp((s.own[0] - s.own[2]) / 60 + 0.25);
      return lit > 0.01 ? [0, 0, 0, 1 + 0.09 * lit * flicker * reach, 0] : null;
    }
    const share = fiery ? 1 : s.kind === 'sky' ? 0.35 : 0;
    const w = stirAt[i] * share;
    if (!(w > 0.01)) return null;
    // surges climb the fire: the phase runs up and to the right
    const lag = s.y / 190 - s.x / 620;
    const surge = Math.sin(TAU * (u * 4 + lag)) + 0.3 * Math.sin(TAU * (u * 7 + lag * 1.8));
    const sway = Math.sin(TAU * (u * 3 + s.y / 125));
    // fast travelling accents take only part of the surge, so it never drags them backwards
    const along = fiery && s.layer !== UNDER ? 0.35 : 1;
    const push = surge * 4.6 * along * w * reach, side = sway * 2.8 * w * reach;
    const tx = flowX[i], ty = flowY[i];
    return [
      tx * push - ty * side,
      ty * push + tx * side,
      0.07 * surge * w * reach,
      1 + 0.05 * flicker * w * reach,
      0.05 * sway * w * reach,
    ];
  };

  // a few bright embers rising from the core on curls, cooling as they go
  const embers = Array.from({ length: 44 }, (_, i) => ({
    x: 420 + 150 * noise(i, 1),
    y: 250 + 170 * noise(i, 2),
    dx: 90 + 210 * noise(i, 3),
    dy: -(150 + 150 * noise(i, 4)),
    curl: 6 + 17 * noise(i, 5),
    turns: 1 + noise(i, 6),
    cycles: noise(i, 7) < 0.6 ? 2 : 3,
    phase: noise(i, 8),
    size: 0.8 + 0.9 * noise(i, 9),
    key: noise(i, 10),
  }));

  const extra = (u, motion, relief, stroke, put) => {
    if (!(motion > 0)) return;
    const reach = 0.5 + 0.5 * Math.min(1.6, motion), shown = smooth(0, 0.12, motion);
    for (const e of embers) {
      const q = fract(u * e.cycles + e.phase);
      const a = TAU * (q * e.turns + e.key), curl = e.curl * q;
      const x = e.x + (e.dx * q + curl * Math.sin(a)) * reach;
      const y = e.y + (e.dy * q + curl * 0.6 * Math.cos(a)) * reach;
      const vx = e.dx + e.curl * (Math.sin(a) + TAU * e.turns * q * Math.cos(a));
      const vy = e.dy + e.curl * 0.6 * (Math.cos(a) - TAU * e.turns * q * Math.sin(a));
      const long = ((3 + 5 * e.key) * (1 - 0.4 * q) * stroke) / (Math.hypot(vx, vy) || 1);
      const cool = smooth(0.15, 0.9, q);
      put(x, y, vx * long, vy * long, e.size * (1 - 0.35 * q),
        mix(255, 164, cool), mix(211, 92, cool), mix(112, 102, cool),
        clamp(shown * smooth(0, 0.1, q) * (1 - smooth(0.55, 1, q)) * 0.95),
        e.key, clamp(0.3 + 0.3 * q * relief, -1, 1));
    }
  };

  return { at, breathe, extra };
}

// ---- Gust: wind crossing a wheat field -----------------------------------------------------------

const POPPIES = [[111, 509], [225, 607], [569, 620], [844, 445], [878, 650]];

// Painted stems stand in soft columns this wide, in ragged ranks that are taller toward us.
const STEM = 18;
const wobble = (x) => 0.22 * Math.sin(x * 0.047) + 0.17 * Math.sin(x * 0.019 + 2);

function gust(art) {
  const wind = wheatWind();
  const stems = new Map();
  const stem = (col, rank) => {
    const id = (rank + 64) * 128 + col + 2;
    let found = stems.get(id);
    if (!found) {
      const x = col * STEM;
      const foot = 300 + (Math.exp(Math.max(0, wobble(x) - rank) * 0.14) - 1) / 0.0045;
      found = wind.blade(id, x, foot);
      stems.set(id, found);
    }
    return found;
  };
  // one stem to a poppy, so that head and stalk never come apart
  const poppies = POPPIES.map(([px, py], i) => wind.blade(600000 + i, px, py + 60));

  // Which stems hold the paint at (x, y), and how high up them it is.
  const tie = (x, y) => {
    const up = Math.log(1 + Math.max(0, y - 300) * 0.0045) / 0.14;
    const level = wobble(x) - up, rank = Math.floor(level), p = level - rank;
    // held at the foot, free at the tip
    const h = p < 0.78 ? smooth(0, 0.78, p) : 1 - smooth(0.78, 1, p);
    const col = Math.floor(x / STEM);
    let held = 0, poppy = null, lift = 0;
    for (let i = 0; i < POPPIES.length; i++) {
      const [px, py] = POPPIES[i];
      const down = y - py;
      const w = (1 - smooth(24, 52, Math.abs(x - px))) * smooth(-58, -34, down) * (1 - smooth(70, 92, down));
      if (w > held) {
        held = w;
        poppy = poppies[i];
        lift = 1 - smooth(8, 76, down);
      }
    }
    return {
      left: stem(col, rank),
      right: stem(col + 1, rank),
      across: smooth(0.2, 0.8, x / STEM - col),
      ...profile(h),
      h,
      held,
      poppy,
      lift: profile(lift),
      free: smooth(300, 330, y),
      reach: 3 + 7 * smooth(300, HIGH, y),
    };
  };
  const bind = (s) => {
    if (s.kind === 'root') s.tie = tie(s.x, s.y);
  };

  const at = (x, y, r, g, b) => {
    const lum = r * 0.3 + g * 0.59 + b * 0.11;
    if (y > 300) {
      const near = smooth(300, HIGH, y);
      let angle = -Math.PI / 2 + 0.4 + 0.2 * Math.sin(x * 0.061 + y * 0.013) + 0.13 * Math.sin(x * 0.163 - y * 0.047);
      let z = -0.15 + 0.7 * near;
      if (r > 140 && g < r * 0.6) {
        for (const [px, py] of POPPIES) {
          if (Math.hypot(x - px, y - py) < 48) {
            angle = -Math.PI / 2 + clamp((x - px) / 34, -1, 1) * 0.95 + 0.15;
            z = Math.min(0.75, z + 0.18);
          }
        }
      }
      return { kind: 'root', angle, span: 6, lift: 0, z, long: 1.15 };
    }
    // the farmhouse and its trees are anchored whatever their paint; only the open blue sky is not
    const house = x >= 178 && x <= 260 && y >= 181 && y <= 224 && !(b > r + 8 && lum > 110);
    const cypress = x >= 260 && x <= 292 && y >= 140 && y <= 224 && lum < 120;
    if (house || cypress) {
      return { kind: 'land', angle: cypress ? -Math.PI / 2 : 0, span: 0, lift: 0, z: -0.2 };
    }
    const upper = x >= 110 && x <= 665 && y >= 35 && y <= 119;
    const lower = x >= 475 && x <= 921 && y >= 99 && y <= 175;
    if ((upper || lower) && lum > 150 && r > b - 45) {
      return {
        kind: 'mist', angle: 0.05 * Math.sin(x * 0.023 + y * 0.06), span: 34, lift: 0.04, z: -0.45,
        long: 1.5, cycles: 1, curve: 0.12 * Math.sin(x * 0.017),
      };
    }
    if (y < 235 && (b > r + 8 || (y < 175 && lum > 150))) {
      return { kind: 'sky', angle: 0, span: 9, lift: 0, z: -0.75, cycles: 1 };
    }
    return { kind: 'land', angle: 0.06 * Math.sin(x * 0.012), span: 0, lift: 0, z: -0.4 + 0.3 * smooth(235, 300, y) };
  };

  const breathe = (s, u, motion) => {
    if (!(motion > 0)) return null;
    if (s.kind === 'mist') {
      // puffs carried rightward through the cloud: every layer shares the wave, so neighbors stay together
      const wave = TAU * (u * 2 - s.x / 210 + s.y / 340);
      const reach = Math.min(1.6, motion);
      return [3 * Math.sin(wave) * reach, 1.1 * Math.cos(wave) * reach, 0, 1, 0];
    }
    if (s.kind !== 'root') return null;
    const t = s.tie || tie(s.x, s.y);
    // the underpaint all but holds still: it is the ground the stems move over
    const share = t.free * (s.layer === UNDER ? 0.1 : 1) * t.reach * Math.min(1.6, motion);
    if (!(share > 0.01)) return null;
    const a = wind.pose(t.left, u), b = wind.pose(t.right, u);
    let push = 0.55 * mix(a.low, b.low, t.across) * t.low + 0.45 * mix(a.high, b.high, t.across) * t.high;
    let droop = 0.3 * push * t.h;
    let turn = 0.014 * push;
    if (t.held > 0) {
      const p = wind.pose(t.poppy, u);
      const nod = 0.55 * p.low * t.lift.low + 0.45 * p.high * t.lift.high;
      push = mix(push, nod, t.held);
      droop = mix(droop, 0.2 * nod, t.held);
      turn *= 1 - t.held;
    }
    return [push * share, droop * share, 0.004 * push * share, 1, turn * share];
  };

  // no straw crosses a poppy's head or stalk
  const clear = (x, y) => POPPIES.every(([px, py]) => Math.abs(x - px) > 34 || y - py < -34 || y - py > 80);

  return { at, bind, breathe, extra: straws(art, wind, clear) };
}

const FIELDS = { Ember: ember, Gust: gust, Falls: falls, Veil: veil };

export function field(name, art) {
  if (!Object.hasOwn(FIELDS, name)) throw new Error(`Unknown directed painting: ${name}`);
  return FIELDS[name](art);
}
