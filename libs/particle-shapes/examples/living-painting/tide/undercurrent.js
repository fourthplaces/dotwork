// Undercurrent: the Breakers painting as one 12 s wave. The same dabs gather, stand in the
// painting's own pose at t=4, pitch forward and fall, run out as foam and settle.
//   undercurrent(art, profile) -> the `full` impact tide.js takes
// controls: motion 0..1.6 (0 holds the peak), foam 0.3..1.4, break 0..1.3 (0 is Current itself).
// Current draws every dab; its `put` is wrapped to carry each one along the event, so at t=4 the
// wave is Current's. Under all of it lies one continuous painted sky and sea.
import { current } from './current.js';
import { foam as makeFoam } from './foam.js';

const WIDE = 960, LOOP = 12, TAU = Math.PI * 2;
const BASE = 345, HORIZON = 204, MID = 465;
const BUCKETS = 6, UNDER = 400;
const CREAM = [244, 236, 208], DEEP = [24, 70, 78], HOLLOW = [58, 112, 108];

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

const isSky = (y, r, g, b) => y < 305 && r > b + 28 && r > g + 24;
// 1 for a colour that can only be the sunset
const sunset = (r, g, b) => smooth(28, 42, r - g) * smooth(57, 73, r - b);
const isLand =(x, y, r, g, b) => (r > b + 6 && r + g + b < 500
  && ((x < 395 && y > 462 && y < 598) || (x > 595 && y > 392 && y < 572) || (x > 462 && x < 618 && y > 502 && y < 628)))
  || (y > 390 && r > b + 24 && r >= g + 6);
// Soft patches about 40 px across, 0 in a hollow and 1 in a lobe.
const lobeAt = (x, y) => smooth(-0.3, 0.3, Math.sin(x * 0.071 + y * 0.043) * Math.sin(x * 0.029 - y * 0.083 + 1.7));

// The mean colour of each row over some spans, of the pixels that pass; gaps take the row above.
function rows(art, spans, pass, start) {
  let last = start;
  return Array.from({ length: UNDER }, (_, y) => {
    const sum = [0, 0, 0];
    let count = 0;
    for (const [from, to] of spans) {
      for (let x = from; x < to; x += 5) {
        const p = (y * WIDE + x) * 4, r = art[p], g = art[p + 1], b = art[p + 2];
        if (!pass(y, r, g, b)) continue;
        sum[0] += r; sum[1] += g; sum[2] += b; count++;
      }
    }
    if (count > 4) last = sum.map((v) => v / count);
    return last;
  });
}

// Rows averaged with their neighbours, so the underpainting has no ruled bands.
const soften = (list, reach) => list.map((_, y) => {
  const near = list.slice(Math.max(0, y - reach), y + reach + 1);
  return [0, 1, 2].map((c) => near.reduce((sum, v) => sum + v[c], 0) / near.length);
});

// Where the painted water first meets the sky, column by column.
function readTop(art, isOpen) {
  const found = [];
  for (let x = 0; x <= WIDE; x += 8) {
    let top = HORIZON;
    for (let y = 40, run = 0; y < HORIZON; y += 2) {
      const at = Math.min(WIDE - 1, x), p = (y * WIDE + at) * 4;
      run = isOpen(at, y, art[p], art[p + 1], art[p + 2]) ? 0 : run + 1;
      if (run === 6) {
        top = y - 10;
        break;
      }
    }
    found.push(top);
  }
  return (x) => {
    const at = clamp(x / 8, 0, found.length - 1.001), i = at | 0;
    const a = found[Math.max(0, i - 1)], d = found[Math.min(found.length - 1, i + 2)];
    return mix((a + found[i] * 2 + found[i + 1]) / 4, (found[i] + found[i + 1] * 2 + d) / 4, at - i);
  };
}

export function undercurrent(art, profile) {
  const under = current(art, profile);
  const spray = makeFoam(art, profile);
  const skyLeft = soften(rows(art, [[0, 190]], isSky, [214, 128, 70]), 3);
  const skyRight = soften(rows(art, [[770, 955]], isSky, [214, 128, 70]), 3);
  const sea = soften(rows(art, [[0, 955]], (y, r, g, b) => y >= HORIZON && !isSky(y, r, g, b) && g > r + 8 && r < 150, [34, 86, 94]), 4);
  const skyAt = (x, y) => {
    const j = clamp(Math.round(y), 0, HORIZON - 1), q = smooth(150, 810, x);
    return [0, 1, 2].map((c) => mix(skyLeft[j][c], skyRight[j][c], q));
  };
  // how surely a colour is the deep orange of the open sky around it
  const skyness = (x, y, r, g, b, near = 24, far = 52) => {
    if (y >= HORIZON + 10 || !(r > b + 20)) return 0;
    const own = skyAt(x, y);
    return 1 - smooth(near, far, Math.hypot(r - own[0], g - own[1], b - own[2]));
  };
  const top = readTop(art, (x, y, r, g, b) => isSky(y, r, g, b) && skyness(x, y, r, g, b, 30, 90) > 0.5);

  const windowAt = (x) => smooth(20, 290, x) * (1 - smooth(655, 935, x));
  const off = (x) => Math.min(1, Math.abs(x - MID) / 290);
  // the low swell the wave gathers from, and the calm water it leaves
  const lowH = (x) => clamp((BASE - (165 + 45 * off(x) * off(x))) / Math.max(1, BASE - top(x)));
  const calmH = (x) => clamp((BASE - (246 + 8 * Math.sin(x * 0.017))) / Math.max(1, (BASE - top(x)) * 0.5));
  const gathered = (x, key, t) => smooth(0.6 + 0.75 * off(x) + 0.35 * key, 4, t);
  const settled = (x, key, t) => smooth(5 + 0.7 * off(x) + 0.3 * key, 8.4 + 0.7 * off(x) + 0.3 * key, t);
  // the lip starts left of centre and peels along the crest
  const peelAt = (x) => 4.2 + 0.75 * Math.min(1, Math.abs(x - 400) / 330);

  // The whole sky and far water, painted once in two layers: broad dabs, then finer ones.
  const veil = [];
  for (const [spacing, salt, size] of [[8, 400000, 4.6], [6, 500000, 2.7]]) {
    const columns = Math.ceil(WIDE / spacing) + 1;
    for (let row = 0; row * spacing < UNDER; row++) {
      for (let col = 0; col < columns; col++) {
        const id = salt + row * columns + col;
        const x = col * spacing + (hash(id, 1) - 0.5) * spacing * 1.3;
        const y = row * spacing + (hash(id, 2) - 0.5) * spacing * 1.1;
        const water = y >= HORIZON, far = 1 - smooth(HORIZON, 320, y);
        let own, shade, angle, length;
        if (water) {
          const lift = far * 0.16;
          own = sea[clamp(Math.round(y), HORIZON, UNDER - 1)].map((v, c) => mix(v, [118, 160, 148][c], lift));
          // long patches of light and shadow, as the rest of the water is painted
          shade = 1 + 0.13 * Math.sin(x * 0.031 + y * 0.17) * Math.sin(x * 0.013 - y * 0.09)
            + 0.2 * (hash(id, 3) - 0.5);
          angle = 0.09 * Math.sin(x * 0.02 + y * 0.1) + 0.08 * (hash(id, 8) - 0.5);
          length = mix(9, 6, far) + 9 * hash(id, 4);
        } else {
          own = skyAt(x, y);
          // outside the wave the painting's own sky is used where it is clear
          if (x < 150 || x > 810) {
            const p = (clamp(Math.round(y), 0, HORIZON - 1) * WIDE + clamp(Math.round(x), 0, WIDE - 1)) * 4;
            const q = skyness(x, y, art[p], art[p + 1], art[p + 2]) * (1 - smooth(110, 150, x) * (1 - smooth(810, 850, x)));
            own = own.map((v, c) => mix(v, art[p + c], q));
          }
          shade = 0.97 + 0.06 * hash(id, 3);
          const nearSea = smooth(160, HORIZON, y);
          angle = mix(-0.27 + 0.13 * Math.sin(x * 0.009 + y * 0.022), 0, nearSea);
          length = mix(10, 6, nearSea) + 9 * hash(id, 4);
        }
        veil.push({
          x, y, water,
          ux: Math.cos(angle), uy: Math.sin(angle), length,
          size: size * (0.85 + 0.3 * hash(id, 5)),
          r: own[0] * shade, g: own[1] * shade, b: own[2] * shade,
          phase: hash(id, 6), key: hash(id, 7),
        });
      }
    }
  }

  // Dabs in flight and the land are held back: thrown water goes over the face, rocks over both.
  const air = Array.from({ length: BUCKETS }, () => []);
  const land = [];

  return {
    full: true,
    ocean: true,
    breaking: true,
    editions: ['Undercurrent'],
    draw(t, controls = {}, put) {
      const motion = clamp(Number.isFinite(controls.motion) ? controls.motion : 1, 0, 1.6);
      const amount = clamp(Number.isFinite(controls.break) ? controls.break : 1, 0, 1.3);
      if (!amount) {
        under.draw(t, controls, put);
        return;
      }
      // frozen means the painting's own pose
      const time = motion ? clamp(Number.isFinite(t) ? t : 0, 0, LOOP) : 4;
      const tint = Math.min(1, amount);
      // how far the painted whites are from being there, and how far the wave has left its pose
      const calm = tint * (time <= 4 ? 1 - smooth(1.2, 4, time) : smooth(5.2, 7.8, time));
      const away = tint * (time <= 4 ? 1 - smooth(1.5, 3.8, time) : smooth(4.6, 6.4, time));

      for (const s of veil) {
        const slide = (fract((time * motion) / (s.water ? 4.5 : 6.5) + s.phase) - 0.5) * (s.water ? 14 : 9);
        put(s.x + s.ux * slide, s.y + s.uy * slide, s.ux * s.length, s.uy * s.length, s.size,
          s.r, s.g, s.b, 1, s.key);
      }

      for (const bucket of air) bucket.length = 0;
      land.length = 0;

      // Away from the pose only the sunset may sit high in the sky. Every moving dab is judged where
      // it lands, under a soft bound that lifts as the wave gathers and drops as it comes down.
      const rise = time <= 4 ? tint * smooth(1.5, 2.8, time) * (1 - smooth(3.2, 4, time)) : 0;
      const bounded = (x, y, dx, dy, size, r, g, b, opacity, key) => {
        const closed = time <= 4 ? 1 - smooth(1, 3.5, time) : smooth(5.15 + 0.25 * off(x), 6.75, time);
        if (closed > 0) {
          let bound = mix(-30, time <= 4 ? 140 + 25 * off(x) * off(x) : 196, closed);
          // a smaller break leaves the bound nearer the painted crest
          if (tint < 1) bound = mix(Math.min(bound, top(x) - 30), bound, tint);
          opacity *= mix(smooth(bound - 12.5, bound + 12.5, y), 1, sunset(r, g, b));
        }
        put(x, y, dx, dy, size, r, g, b, opacity, key);
      };

      under.draw(t, controls, (x, y, dx, dy, size, r, g, b, opacity, key) => {
        if (isLand(x, y, r, g, b)) return land.push([x, y, dx, dy, size, r, g, b, opacity, key]);

        const clear = skyness(x, y, r, g, b);
        const crest = top(x);
        // 1 in the body of the wave, 0 for the fringe that hangs above its painted edge
        const body = smooth(crest - 14, crest - 2, y);

        // open sky: it keeps its place and its colour
        const still = sunset(r, g, b) * Math.max(smooth(0, 0.5, clear), 1 - body);

        // old white water goes back into the sea, all but a few broken traces
        const white = smooth(130, 195, r * 0.3 + g * 0.59 + b * 0.11) * (1 - clear) * (1 - still);
        if (calm > 0 && white > 0 && y > 40) {
          const own = sea[clamp(Math.round(y), HORIZON, UNDER - 1)];
          const q = calm * white * (key < 0.07 ? 0.5 : 0.96);
          const shade = 0.88 + 0.26 * fract(key * 7.3);
          r = mix(r, own[0] * shade, q);
          g = mix(g, own[1] * shade, q);
          b = mix(b, own[2] * shade, q);
        }
        // foam coming back on the rise is warm cream and soft, never a grey film
        const fresh = rise * white;
        if (fresh > 0) {
          r = mix(r, CREAM[0], fresh * 0.5);
          g = mix(g, CREAM[1], fresh * 0.5);
          b = mix(b, CREAM[2], fresh * 0.5);
          opacity *= 1 - 0.35 * fresh;
        }
        // doubtful warm dabs above the painted edge fade as the wave leaves
        if (y < HORIZON) opacity *= 1 - away * (1 - body) * (1 - still) * smooth(12, 30, r - g);

        const k2 = fract(key * 13.17 + 0.31), k3 = fract(key * 29.71 + 0.57);
        const inside = y < BASE ? windowAt(x + (k2 - 0.5) * 44) : 0;
        // all the water flies together, fringe included, so none of it hangs at the old crest
        const gain = amount * inside * (1 - still);
        if (!(gain > 0)) return bounded(x, y, dx, dy, size, r, g, b, opacity, key);

        const high = Math.max(1, BASE - crest);
        const v = clamp((BASE - y) / high);

        if (time <= 4) {
          const u = gathered(x, key, time);
          const orbit = Math.sin(Math.PI * u) * v;
          const h = mix(lowH(x), 1, u);
          const nx = x + ((x - MID) * 0.1 * (1 - u) * v - orbit * (10 + 30 * k2)) * gain;
          const ny = y + ((BASE - y) * (1 - h) + orbit * (k3 - 0.62) * 22) * gain;
          return bounded(nx, ny,dx, dy + orbit * gain * (k2 - 0.5) * 5, size, r, g, b, opacity, key);
        }

        // the face sinks on its own clock, in shadow while the lip is over it
        const f = settled(x, key, time);
        const h = mix(1, calmH(x), f);
        const faceX = x + Math.sin(Math.PI * f) * (k2 - 0.25) * 26;
        const faceY = BASE - (BASE - y) * h;
        const a = peelAt(x) + 0.35 * (1 - v) + 0.3 * k2;
        const lip = smooth(0.43, 0.57, v + (key - 0.5) * 0.12);
        const shadow = tint * inside * (1 - lip) * smooth(0.15, 0.5, v) * smooth(4.4, 5.3, time) * (1 - smooth(6.2, 7.8, time));
        const fr = mix(r, DEEP[0], shadow * 0.55), fg = mix(g, DEEP[1], shadow * 0.55), fb = mix(b, DEEP[2], shadow * 0.55);
        // the lip leans out before it lets go
        const lean = 18 * smooth(4, a, time) * lip;
        const fall = 1.45 + 0.55 * k3;
        const s = clamp((time - a) / fall);
        if (!(lip > 0) || !(s > 0)) {
          return bounded(x + (mix(faceX, x, lip) - x + lean) * gain, y + (mix(faceY, y, lip) - y) * gain,
            dx, dy, size, fr, fg, fb, opacity, key);
        }

        // thrown in loose clumps: forward and toward us, over the top, then faster and faster down
        const lobe = lobeAt(x, y);
        const wind = Math.sin(x * 0.047 + y * 0.061), gust = Math.sin(x * 0.033 - y * 0.052 + 2);
        const tau = Math.max(0, time - a - fall);
        const reach = 52 + 58 * k2 + 26 * wind;
        const floor = 308 + (key - 0.5) * 44 + (1 - v) * 44 + 16 * k3 + 24 * gust;
        const hop = 26 + 24 * key + 16 * wind;
        const run = 1 - Math.exp(-tau * 0.75);
        const spread = clamp((x - 430) / 150, -0.8, 1);
        const boil = Math.sin(tau * (3 + 2 * k2) + key * TAU) * 7 * Math.exp(-tau * 0.6) * smooth(0, 0.3, tau);
        const lipX = x + 18 + reach * (1 - Math.pow(1 - s, 1.7)) + run * spread * (36 + 110 * k3)
          + 22 * gust * s;
        const lipY = y + (floor - y) * s * s - hop * 4 * s * (1 - s) * (1 - s) + run * (10 + 92 * k2 * k2) + boil;
        const nx = x + (mix(faceX, lipX, lip) - x) * gain;
        const ny = y + (mix(faceY, lipY, lip) - y) * gain;

        // the stroke turns with its path, then lies down into the run of the foam
        const vx = reach * 1.7 * Math.pow(1 - s, 0.7);
        const vy = 2 * s * (floor - y) - hop * 4 * (1 - s) * (1 - 3 * s);
        const speed = Math.hypot(vx, vy) || 1, long = Math.hypot(dx, dy);
        const turn = smooth(0, 0.3, s) * lip * tint, flat = smooth(0, 0.6, tau) * lip * tint;
        const fleck = 1 - (k2 < 0.6 ? 0.45 : 0) * smooth(0.15, 0.65, s) * lip * tint;
        const stretch = long * (1 + (key < 0.06 ? 0.7 : 0) * turn) * fleck;
        const way = spread < 0 ? -1 : 1;
        const ndx = mix(mix(dx * fleck, (vx / speed) * stretch, turn), way * stretch, flat);
        const ndy = mix(mix(dy * fleck, (vy / speed) * stretch, turn), (k3 - 0.5) * 0.35 * stretch, flat);

        // white lobes with teal hollows between them, some of the water rolling down still dark
        const falling = smooth(0.05, 0.65, s) * lip * tint;
        const pale = falling * (k3 < 0.68 ? mix(0.08, 0.86, lobe) : 0.12);
        const hollow = falling * (1 - lobe) * 0.55;
        const shade = 0.9 + 0.15 * k2;
        const gone = smooth(8.4 + 1.7 * key, 10.2 + 1.8 * key, time) * lip * tint;
        const solid = Math.min(1, opacity * (1 + 0.25 * pale)) * (1 - 0.3 * hollow) * (1 - gone);
        const near = 1 + 0.18 * s * s * (1 - 0.7 * run) * lip * tint;
        const bucket = Math.min(BUCKETS - 1, (s * (0.35 + 0.65 * k2) * BUCKETS) | 0);
        air[bucket].push([nx, ny, ndx, ndy, size * near,
          mix(mix(fr, HOLLOW[0], hollow), CREAM[0] * shade, pale),
          mix(mix(fg, HOLLOW[1], hollow), CREAM[1] * shade, pale),
          mix(mix(fb, HOLLOW[2], hollow), CREAM[2] * shade, pale),
          solid, key]);
      });

      for (const bucket of air) for (const mark of bucket) bounded(...mark);
      for (const mark of land) put(...mark);

      if (motion > 0) {
        // the loose water is broken into the same lobes and hollows while the wave comes down
        const broken = smooth(5, 5.7, time) * (1 - smooth(8, 9.2, time));
        spray(time, controls, (x, y, dx, dy, size, r, g, b, opacity, key) => {
          const hollow = broken * (1 - lobeAt(x * 1.3, y * 1.3));
          bounded(x, y, dx * (1 - 0.25 * broken), dy * (1 - 0.25 * broken), size * (1 - 0.2 * hollow),
            mix(r, HOLLOW[0], hollow * 0.6), mix(g, HOLLOW[1], hollow * 0.6), mix(b, HOLLOW[2], hollow * 0.6),
            opacity * (1 - 0.2 * broken) * (1 - 0.5 * hollow), key);
        });
      }
    },
  };
}
