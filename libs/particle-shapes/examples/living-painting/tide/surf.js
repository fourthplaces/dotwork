// Surf: the illustration repainted in dabs, with real movement inside a held wave. The shape and the
// rocks stay put; dabs climb in ragged groups, the crest froths and sheds flecks, and aerated paint
// comes forward, warms and disperses. No camera, no picture underneath, no post effects.
//   surf(art, name) -> { full, ocean, suspended, relief, editions, draw(t, controls, put) }
// art is raw 960x720 RGBA; name is 'Glass', 'Sound', 'Lace' or 'Breakers'; guides.js charts what moves
// and how.
// t 0..12 loops seamlessly. controls: motion 0..1.6 (0 freezes), foam 0.3..1.4, relief 0..1.6.
// put(x, y, dx, dy, size, r, g, b, opacity, key, z): z is the mark's own depth, positive toward us.
import { chart, stir } from './guides.js';

const WIDE = 960, HIGH = 720, LOOP = 12, TAU = Math.PI * 2;
const UNDER = 0, FINE = 1, ACCENT = 2, FLECK = 3;
const WARM_WHITE = [252, 241, 214];

// How each study leans a mark that changes depth (pixels per unit of z), and about which point.
const VIEWS = {
  Glass: { ox: -3.5, oy: 7, cx: 480, cy: 330 },
  Sound: { ox: 5, oy: 6, cx: 430, cy: 350 },
  Lace: { ox: 1.5, oy: 9, cx: 500, cy: 310 },
  Breakers: { ox: 3, oy: 7, cx: 470, cy: 300 },
};

// Whole lifetimes per loop for the travelling dabs: [fewest, how many choices].
const PACE = {
  sky: [1, 1], land: [1, 1], sea: [2, 2], face: [2, 2], lip: [3, 2], foam: [2, 2], jet: [4, 2],
  root: [1, 1], flow: [2, 2], glow: [2, 2], mist: [1, 1],
};
// The moving paint of the directed studies, the only kinds there that take long accents.
const STREAMS = new Set(['flow', 'glow', 'mist']);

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
const control = (v, lo, hi) => clamp(Number.isFinite(v) ? v : 1, lo, hi);

// Bilinear colour of the art at (x, y), written into out.
export function sample(art, x, y, out) {
  const gx = clamp(x, 0, WIDE - 1.001), gy = clamp(y, 0, HIGH - 1.001);
  const i = gx | 0, j = gy | 0, fx = gx - i, fy = gy - j;
  const p = (j * WIDE + i) * 4, s = p + WIDE * 4;
  for (let c = 0; c < 3; c++) {
    const top = art[p + c] + (art[p + 4 + c] - art[p + c]) * fx;
    const low = art[s + c] + (art[s + 4 + c] - art[s + c]) * fx;
    out[c] = top + (low - top) * fy;
  }
  return out;
}

const aerated = (kind) => kind === 'lip' || kind === 'foam' || kind === 'jet';

// The share of a secondary swell reached at u in its loop: a quicker run up, a long settle.
const surge = (u) => (u < 0.34 ? smooth(0, 0.34, u) : 1 - smooth(0.34, 1, u));

// Every mark of the painting, each with its own fixed way, ordered far to near once.
// With no swell the painting is a directed study: travel keeps near the guide's full span, and only
// moving paint takes long accents. A guide may add long, cycles (per loop) and curve (radians).
export function sow(art, at, swell, name) {
  const marks = [], c = [0, 0, 0], near = [0, 0, 0];
  const directed = !swell;

  const read = (x, y) => {
    sample(art, x, y, c);
    return at(x, y, c[0], c[1], c[2]);
  };

  const make = (layer, id, x, y, guide) => {
    const { kind, angle } = guide;
    const span = Math.abs(guide.span), lift = clamp(guide.lift, -0.6, 0.6);
    const own = sample(art, x, y, [0, 0, 0]);
    const lum = lumOf(own[0], own[1], own[2]);
    let contrast = 0;
    for (const [ox, oy] of [[4, 0], [-4, 0], [0, 4], [0, -4]]) {
      sample(art, x + ox, y + oy, near);
      contrast = Math.max(contrast, Math.abs(lumOf(near[0], near[1], near[2]) - lum));
    }
    const edge = smooth(16, 70, contrast);
    const land = kind === 'land';
    const ux = Math.cos(angle), uy = Math.sin(angle);
    let travel = span * (1 - (directed ? 0.3 : 0.6) * edge);
    // water that would run onto rock or into open sky keeps closer to home
    if (!directed && !land && kind !== 'sky' && kind !== 'jet' && layer !== UNDER) {
      for (const side of [-0.5, 0.5]) {
        const there = read(x + ux * travel * side, y + uy * travel * side).kind;
        if (there === 'land' || there === 'sky') travel *= 0.55;
      }
    }

    // neighbours in a ragged patch share a beat, which runs along the way of the water
    const gx = Math.floor((x + 11 * Math.sin(y * 0.093) + 5 * Math.sin(y * 0.031)) / 27);
    const gy = Math.floor((y + 9 * Math.sin(x * 0.071)) / 19);
    const group = (gy + 10) * 131 + gx + 10;
    const [fewest, choices] = PACE[kind] || PACE.sea;
    const cycles = guide.cycles > 0
      ? Math.max(1, Math.round(guide.cycles))
      : fewest + Math.floor(hash(group, 41) * choices);
    const phase = fract(hash(group, 42) * 0.55 - (x * ux + y * uy) / 190 + (hash(id, 8) - 0.5) * 0.2);

    let size, length, opacity;
    if (layer === UNDER) {
      size = 2.9;
      length = 5 + 4 * hash(id, 6);
      opacity = 0.98;
    } else if (layer === FINE) {
      size = 1.7;
      length = 4 + 5 * hash(id, 6);
      opacity = 0.9;
    } else if (layer === ACCENT) {
      size = 1.15 + 1.1 * hash(id, 10);
      length = 13 + 14 * hash(id, 6);
      opacity = 0.42 + 0.22 * hash(id, 11);
    } else {
      size = 0.6 + 1.5 * hash(id, 10) * hash(id, 11);
      length = 1.2 + 3.5 * hash(id, 6);
      opacity = 0.7 + 0.25 * hash(id, 12);
    }
    if (land) length = 2.5 + 4 * hash(id, 6);
    else if (layer !== FLECK) length *= guide.long || 1;

    const swayed = swell ? swell(x, y) : { sx: 0, sy: 0, rest: 0, parts: [] };

    const z = clamp(guide.z + (hash(id, 13) - 0.5) * 0.1, -1, 1);
    // one home stratum per mark: the order never changes, so nothing pops or shimmers
    const home = clamp(z + (layer === FLECK ? Math.max(0, lift) * 0.5 : 0), -1, 1);
    marks.push({
      layer, kind, x, y, z, own, ux, uy, travel, lift,
      curve: Number.isFinite(guide.curve) ? guide.curve : 0,
      order: Math.round((home + 1) * 7) * 4 + layer + hash(id, 14) * 0.99,
      bend: (hash(group, 44) - 0.35) * Math.min(7, travel * 0.3),
      length: length * (1 - 0.46 * edge),
      size: size * (0.83 + 0.34 * hash(id, 7)) * (1 - 0.26 * edge),
      opacity,
      cycles: layer === FLECK ? cycles + 1 : cycles,
      phase: layer === FLECK ? hash(id, 15) : phase,
      wet: land || kind === 'sky' ? 0 : 1,
      air: aerated(kind) ? smooth(95, 200, lum) : 0,
      shade: 0.95 + 0.1 * hash(id, 9),
      hue: (hash(id, 16) - 0.5) * 0.045,
      spread: hash(id, 17) - 0.5,
      rank: hash(id, 18),
      key: hash(id, 3),
      sx: swayed.sx,
      sy: swayed.sy,
      rest: swayed.rest,
      parts: swayed.parts.filter((p) => Math.hypot(p[1], p[2]) > 0.15),
      // the night sky over the Sound barely glimmers
      hush: name === 'Sound' && kind === 'sky' ? 0.2 : 1,
    });
  };

  const grid = (layer, spacing, salt, visit) => {
    const columns = Math.ceil((WIDE + 6) / spacing), rows = Math.ceil((HIGH + 6) / spacing);
    for (let row = 0; row < rows; row++) {
      for (let col = 0; col < columns; col++) {
        const id = salt + row * columns + col;
        const x = -3 + (col + 0.5 + (hash(id, 1) - 0.5) * 0.9) * spacing;
        const y = -3 + (row + 0.5 + (hash(id, 2) - 0.5) * 0.9) * spacing;
        visit(layer, id, x, y, read(x, y));
      }
    }
  };

  // a sparse staggered backing of broad opaque dabs beneath everything, so stretched paint
  // never opens onto bare ground; it moves as the underpaint does
  const spacing = 8;
  for (let row = 0; row < Math.ceil((HIGH + 6) / spacing); row++) {
    for (let col = 0; col < Math.ceil((WIDE + 6) / spacing); col++) {
      const id = 400000 + row * 1000 + col;
      const x = -3 + (col + (row % 2 ? 0.75 : 0.25) + (hash(id, 1) - 0.5) * 0.3) * spacing;
      const y = -3 + (row + 0.5 + (hash(id, 2) - 0.5) * 0.3) * spacing;
      make(UNDER, id, x, y, read(x, y));
      Object.assign(marks[marks.length - 1], {
        backing: true, size: 4.5, length: 13, opacity: 1, order: hash(id, 14) - 2,
      });
    }
  }

  grid(UNDER, 5.35, 0, make);
  grid(FINE, 4.05, 100000, make);
  grid(ACCENT, 9, 200000, (layer, id, x, y, guide) => {
    const { kind } = guide;
    if (directed ? !STREAMS.has(kind) : kind === 'sky' || kind === 'land') return;
    const share = directed ? 0.55 : kind === 'face' || kind === 'lip' ? 0.8 : 0.3;
    if (hash(id, 19) < share) make(layer, id, x, y, guide);
  });
  grid(FLECK, 7, 300000, (layer, id, x, y, guide) => {
    const { kind } = guide;
    const share = kind === 'jet' ? (name === 'Sound' ? 0.58 : 0.75) : kind === 'lip' ? 0.5 : kind === 'foam' ? 0.07 : 0;
    if (hash(id, 19) < share) make(layer, id, x, y, guide);
  });

  return marks.sort((a, b) => a.order - b.order);
}

// What draw reads of a sown mark: one run of doubles a mark, at these places.
const STRIDE = 31;
const X = 0, Y = 1, Z = 2, UX = 3, UY = 4, TRAVEL = 5, LIFT = 6, BEND = 7, LENGTH = 8, SIZE = 9,
  OPACITY = 10, CYCLES = 11, PHASE = 12, WET = 13, AIR = 14, SHADE = 15, HUE = 16, SPREAD = 17,
  RANK = 18, KEY = 19, SX = 20, SY = 21, REST = 22, HUSH = 23, OWN_R = 24, OWN_G = 25, OWN_B = 26,
  LAYER = 27, LAND = 28, BACKING = 29, PARTS_END = 30;

// sow sorts far to near after making its marks, so they and their arrays lie scattered in memory;
// packing them in draw order keeps each frame's walk local. Doubles keep every value exactly.
// parts holds every mark's swell parts end to end, four numbers each (lag, x, y, z).
function pack(marks) {
  const data = new Float64Array(marks.length * STRIDE);
  let count = 0;
  for (let i = 0; i < marks.length; i++) count += marks[i].parts.length;
  const parts = new Float64Array(count * 4);
  let end = 0;
  for (let i = 0; i < marks.length; i++) {
    const s = marks[i], o = i * STRIDE;
    data[o + X] = s.x; data[o + Y] = s.y; data[o + Z] = s.z;
    data[o + UX] = s.ux; data[o + UY] = s.uy;
    data[o + TRAVEL] = s.travel; data[o + LIFT] = s.lift; data[o + BEND] = s.bend;
    data[o + LENGTH] = s.length; data[o + SIZE] = s.size; data[o + OPACITY] = s.opacity;
    data[o + CYCLES] = s.cycles; data[o + PHASE] = s.phase;
    data[o + WET] = s.wet; data[o + AIR] = s.air; data[o + SHADE] = s.shade; data[o + HUE] = s.hue;
    data[o + SPREAD] = s.spread; data[o + RANK] = s.rank; data[o + KEY] = s.key;
    data[o + SX] = s.sx; data[o + SY] = s.sy; data[o + REST] = s.rest; data[o + HUSH] = s.hush;
    data[o + OWN_R] = s.own[0]; data[o + OWN_G] = s.own[1]; data[o + OWN_B] = s.own[2];
    data[o + LAYER] = s.layer;
    data[o + LAND] = s.kind === 'land' ? 1 : 0;
    data[o + BACKING] = s.backing ? 1 : 0;
    for (let k = 0; k < s.parts.length; k++) {
      for (let j = 0; j < 4; j++) parts[end++] = s.parts[k][j];
    }
    data[o + PARTS_END] = end;
  }
  return { data, parts };
}

export function surf(art, name) {
  const view = VIEWS[name] || VIEWS.Glass;
  const { data, parts } = pack(sow(art, chart(name, art), stir(name), name));

  return {
    full: true,
    ocean: true,
    suspended: true,
    relief: true,
    stableRows: true, // every mark is put every frame, in one order
    editions: [name],
    draw(t, controls = {}, put) {
      const motion = control(controls.motion, 0, 1.6);
      const foam = control(controls.foam, 0.3, 1.4);
      const relief = control(controls.relief, 0, 1.6);
      // the clock wraps exactly, and stands still with no motion
      const time = motion > 0 && Number.isFinite(t) ? (((t % LOOP) + LOOP) % LOOP) / LOOP : 0;
      const reach = Math.min(1, motion), fades = smooth(0, 0.12, motion);
      const here = [0, 0, 0];

      for (let o = 0, from = 0; o < data.length; o += STRIDE) {
        const layer = data[o + LAYER], ux = data[o + UX], uy = data[o + UY];
        const x0 = data[o + X], y0 = data[o + Y], z0 = data[o + Z], phase = data[o + PHASE];
        const air = data[o + AIR], wet = data[o + WET];
        let x = x0, y = y0, dz = 0, lean = 0, opacity = data[o + OPACITY], airy = 0, stretch = 1, grow = 1;
        let tx = 0, ty = 0; // a fleck's tail, set where it flies

        if (data[o + LAND] === 1) {
          // fixed marks only breathe, well under a pixel
          const a = Math.sin(TAU * (time + phase)) * 0.22 * motion;
          x += ux * a;
          y += uy * a;
        } else if (layer === UNDER) {
          // the underpaint only sways, so nothing opens beneath the travelling paint
          const travel = data[o + TRAVEL];
          const w = TAU * (time * Math.min(2, data[o + CYCLES]) + phase);
          const a = Math.sin(w) * Math.min(2.4, travel * 0.11) * motion;
          const arc = Math.cos(w) * Math.min(0.7, travel * 0.035) * motion;
          x += ux * a - uy * arc;
          y += uy * a + ux * arc;
          dz = data[o + LIFT] * 0.2 * Math.sin(w) * motion;
        } else {
          const travel = data[o + TRAVEL], spread = data[o + SPREAD], rank = data[o + RANK];
          const q = fract(time * data[o + CYCLES] + phase);
          const born = smooth(0, 0.18, q), gone = 1 - smooth(layer === FLECK ? 0.45 : 0.78, 1, q);
          opacity *= mix(1, born * gone, fades * data[o + HUSH]);
          dz = data[o + LIFT] * (q - 0.5) * motion;
          if (layer === FLECK) {
            // shed from the crest: flies along its way, scatters, drops and thins
            const length = data[o + LENGTH];
            const far = (travel * 0.7 + 6) * motion;
            const side = spread * far * 0.9 * q;
            const drop = far * 0.55 * q * q;
            const vx = ux * far - uy * spread * far * 0.9;
            const vy = uy * far + ux * spread * far * 0.9 + far * 1.1 * q;
            x += ux * far * q - uy * side;
            y += uy * far * q + ux * side + drop;
            const speed = Math.hypot(vx, vy);
            airy = smooth(0, 0.5, q);
            grow = 1 + reach * (0.25 - 0.65 * q);
            // flecks exist only in motion, and more of them with more foam
            opacity *= fades * clamp((foam / 1.4 - rank) * 5 + 0.6);
            const long = length / (speed || 1);
            stretch = 0;
            tx = speed ? vx * long : ux * length;
            ty = speed ? vy * long : uy * length;
          } else {
            const bend = data[o + BEND];
            const u = q - 0.5;
            const along = u * travel * (layer === ACCENT ? 0.85 : 0.7) * motion;
            const arc = (u * u - 1 / 12) * bend * 4 * reach;
            const scatter = air * spread * q * q * 9 * motion;
            x += ux * along - uy * (arc + scatter);
            y += uy * along + ux * (arc + scatter);
            lean = (u * bend * 8 * reach) / Math.max(4, travel);
            airy = air * smooth(0.35, 0.9, q) * reach;
            stretch = 1 - 0.4 * airy;
            grow = 1 + air * reach * 0.3 * Math.sin(Math.PI * q) * (rank - 0.3);
          }
        }

        const z = clamp(z0 + dz, -1, 1);
        const shift = z - z0;
        if (shift !== 0 && relief > 0) {
          const push = shift * relief;
          x += view.ox * push + (x0 - view.cx) * 0.012 * push;
          y += view.oy * push + (y0 - view.cy) * 0.012 * push;
        }

        // the paint it set out with, leaning on what the art shows where it is now
        let r = data[o + OWN_R], g = data[o + OWN_G], b = data[o + OWN_B];
        if (x !== x0 || y !== y0) {
          sample(art, x, y, here);
          const carried = layer === FLECK ? 0.15 : 0.6;
          r = mix(r, here[0], carried);
          g = mix(g, here[1], carried);
          b = mix(b, here[2], carried);
        }
        const hue = data[o + HUE];
        const lift = data[o + SHADE] * (air > 0 ? 1 + (foam - 1) * 0.07 * air : 1);
        r *= lift * (1 + hue);
        g *= lift;
        b *= lift * (1 - hue);

        // depth in colour: receding paint cools into shadow, nearer water is lit, near foam warms
        const deep = relief * wet;
        if (deep > 0) {
          const back = Math.max(0, -z) * deep, front = Math.max(0, z) * deep;
          r *= 1 - 0.11 * back + 0.035 * front;
          g *= 1 - 0.045 * back + 0.045 * front;
          b *= 1 + 0.025 * back + 0.01 * front;
        }
        const white = clamp(
          (layer === FLECK ? 0.45 + 0.45 * airy : airy * 0.4 + air * Math.max(0, shift) * relief * 0.9)
            * (0.7 + 0.3 * foam),
        );
        if (white > 0) {
          r = mix(r, WARM_WHITE[0], white);
          g = mix(g, WARM_WHITE[1], white);
          b = mix(b, WARM_WHITE[2], white);
        }
        if (layer === ACCENT) {
          r = mix(r, 226, 0.09);
          g = mix(g, 240, 0.11);
          b = mix(b, 222, 0.09);
        }

        // the secondary swell moves the paint after it has taken its colour
        const firm = Math.min(1, relief);
        let heave = 0;
        x += data[o + SX] * firm;
        y += data[o + SY] * firm;
        const rest = data[o + REST];
        for (const to = data[o + PARTS_END]; from < to; from += 4) {
          const p = (surge(fract(time - parts[from])) - rest) * reach * firm;
          x += parts[from + 1] * p;
          y += parts[from + 2] * p;
          heave += parts[from + 3] * p;
        }
        // nearer paint catches the light, sinking paint cools
        r *= 1 + 0.2 * heave;
        g *= 1 + 0.18 * heave;
        b *= 1 + 0.09 * heave;

        // dabs only ever swell with a heave, so none shrinks to open a hole
        const scale = (1 + 0.24 * Math.max(0, heave)) * grow * (1 + relief * wet * (0.13 * z0 + 0.34 * shift))
          * (air > 0 ? 1 + 0.12 * (foam - 1) * air : 1);
        let dx, dy;
        if (stretch === 0) {
          dx = tx;
          dy = ty;
        } else {
          const long = Math.min(39, data[o + LENGTH] * stretch * Math.max(0.6, scale))
            / (lean === 0 ? 1 : Math.hypot(1, lean));
          dx = (ux - uy * lean) * long;
          dy = (uy + ux * lean) * long;
        }
        const size = data[o + SIZE];
        put(x, y, dx, dy, data[o + BACKING] === 1 ? size : clamp(size * scale, 0.5, 5),
          clamp(r, 0, 255), clamp(g, 0, 255), clamp(b, 0, 255), clamp(opacity), data[o + KEY],
          clamp(z + heave, -1, 1));
      }
    },
  };
}
