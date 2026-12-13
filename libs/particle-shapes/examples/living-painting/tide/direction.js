// Direction: four 4:3 paintings repainted in the wave studies' dabs, each mark travelling the way its
// own stroke points. No camera, no picture underneath, no trails.
//   direction(art, name) -> { full, ocean, suspended, relief, directional, editions, draw(t, controls, put) }
// art is raw 960x720 RGBA; name is 'Ember', 'Gust', 'Falls' or 'Veil'; direction-guides.js composes each.
// t 0..12 loops seamlessly. controls: motion 0..1.6 (0 freezes), stroke 0..1.6 (0 leaves dabs),
// relief 0..1.6.
// put(x, y, dx, dy, size, r, g, b, opacity, key, z): z is the mark's own depth, positive toward us.
import { field } from './direction-guides.js';
import { sample, sow } from './surf.js';

const LOOP = 12, TAU = Math.PI * 2;
const UNDER = 0, ACCENT = 2; // sow's layers

// How each painting leans a mark that changes depth (pixels per unit of z), and about which point.
const VIEWS = {
  Ember: { ox: 3, oy: 7, cx: 480, cy: 390 },
  Gust: { ox: -4, oy: 6, cx: 480, cy: 360 },
  Falls: { ox: 2, oy: 8, cx: 480, cy: 340 },
  Veil: { ox: 4, oy: 6, cx: 480, cy: 320 },
};

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const control = (v, lo, hi) => clamp(Number.isFinite(v) ? v : 1, lo, hi);

// A sown mark copied into one shape. sow sorts far to near after making its marks, so they lie
// scattered in memory; copying in draw order keeps each frame's walk local. Guides bind to these copies.
const pack = (s) => ({
  layer: s.layer, kind: s.kind, backing: s.backing === true,
  x: s.x, y: s.y, z: s.z, ux: s.ux, uy: s.uy, own: s.own.slice(),
  travel: s.travel, lift: s.lift, curve: s.curve, cycles: s.cycles, phase: s.phase,
  length: s.length, size: s.size, opacity: s.opacity,
  wet: s.wet, shade: s.shade, hue: s.hue, spread: s.spread, rank: s.rank, key: s.key,
  // its place in the anchored tremble, as sine and cosine
  sin: Math.sin(TAU * s.phase), cos: Math.cos(TAU * s.phase),
  // filled by the guides that need them
  tie: null, veil: null, pour: null,
});

export function direction(art, name) {
  const view = VIEWS[name] || VIEWS.Ember;
  const guide = field(name, art);
  const marks = sow(art, (x, y, r, g, b) => guide.at(x, y, r, g, b), null, name).map(pack);
  for (const s of marks) guide.bind?.(s);
  // Veil's anchored paint keeps the colour it was bound with, softened, through its tremble
  const holds = name === 'Veil';

  return {
    full: true,
    ocean: true,
    suspended: true,
    relief: true,
    directional: true,
    // one order every frame; only a guide's extras, put last, are left out altogether at motion 0
    stableRows: true,
    editions: [name],
    draw(t, controls = {}, put) {
      const motion = control(controls.motion, 0, 1.6);
      const stroke = control(controls.stroke, 0, 1.6);
      const relief = control(controls.relief, 0, 1.6);
      // the clock wraps exactly, and stands still with no motion
      const time = motion > 0 && Number.isFinite(t) ? (((t % LOOP) + LOOP) % LOOP) / LOOP : 0;
      const reach = Math.min(1, motion), fades = smooth(0, 0.12, motion);
      const here = [0, 0, 0];
      const tremble = TAU * time * 2, sin = Math.sin(tremble), cos = Math.cos(tremble);

      guide.begin?.(time, motion);
      for (const s of marks) {
        const { layer, kind } = s;
        let x = s.x, y = s.y, dz = 0, fade = 1, grow = 1, shine = 1;
        let ux = s.ux, uy = s.uy; // the way the mark points, always the way it is going
        let q = 0, travel = 0; // its lifetime and stride, for marks that travel

        if (kind === 'land') {
          // fixed marks only tremble, well under a pixel
          const a = (sin * s.cos + cos * s.sin) * 0.22 * motion;
          x += ux * a;
          y += uy * a;
        } else if (kind === 'root') {
          // rooted: breathe() bends the blade below, this is only its own shiver
          const a = Math.sin(TAU * (time * 2 + s.phase)) * 0.2 * motion;
          x -= uy * a;
          y += ux * a;
        } else if (layer === UNDER) {
          // the underpaint only sways, so nothing opens beneath the travelling paint
          const w = TAU * (time * Math.min(2, s.cycles) + s.phase);
          const a = Math.sin(w) * clamp(s.travel * 0.09, 0.2, 2.4) * motion;
          const arc = Math.cos(w) * Math.min(0.5, s.travel * 0.025) * motion;
          x += ux * a - uy * arc;
          y += uy * a + ux * arc;
          dz = s.lift * 0.2 * Math.sin(w) * motion;
        } else {
          q = fract(time * s.cycles + s.phase);
          const born = smooth(0, 0.18, q), gone = 1 - smooth(0.78, 1, q);
          fade = mix(1, born * gone, fades);
          const v = q - 0.5;
          travel = Math.max(1.5, s.travel) * (0.85 + 0.3 * s.rank) * motion;
          const bend = s.curve + (s.curve ? s.spread * 0.16 * s.curve : 0);
          // along an arc of constant turn, or straight
          if (Math.abs(bend) > 1e-4) {
            const cos = Math.cos(bend * v), sin = Math.sin(bend * v);
            ux = s.ux * cos - s.uy * sin;
            uy = s.uy * cos + s.ux * sin;
            x += ((uy - s.uy) / bend) * travel;
            y -= ((ux - s.ux) / bend) * travel;
          } else {
            x += ux * travel * v;
            y += uy * travel * v;
          }
          dz = s.lift * v * motion;
          const swell = Math.sin(Math.PI * q) * reach;
          if (kind === 'mist') grow = 1 + 0.18 * swell;
          if (kind === 'glow') {
            grow = 1 + 0.14 * swell;
            shine = 1 + 0.14 * swell;
          }
        }

        const travelled = y; // before depth leans it
        let z = clamp(s.z + dz, -1, 1);
        const push = (z - s.z) * relief;
        x += view.ox * push + (s.x - view.cx) * 0.012 * push;
        y += view.oy * push + (s.y - view.cy) * 0.012 * push;

        // the paint it set out with, leaning on what the art shows where it is now
        let r = s.own[0], g = s.own[1], b = s.own[2];
        if ((x !== s.x || y !== s.y) && !(holds && kind === 'land')) {
          sample(art, x, y, here);
          const carried = kind === 'glow' && layer !== UNDER ? 0.2 : 0.6;
          r = mix(r, here[0], carried);
          g = mix(g, here[1], carried);
          b = mix(b, here[2], carried);
        }

        // its cluster's own stir moves the paint after it has taken its colour
        const breath = guide.breathe?.(s, time, motion, travelled, q, travel);
        let tilt = 0;
        if (breath) {
          const [bx = 0, by = 0, bz = 0, light = 1, turn = 0] = breath;
          x += bx;
          y += by;
          shine *= light;
          tilt = turn;
          const near = clamp(z + bz, -1, 1);
          const lean = (near - z) * relief;
          x += view.ox * lean;
          y += view.oy * lean;
          z = near;
        }
        if (tilt) {
          const cos = Math.cos(tilt), sin = Math.sin(tilt);
          if (kind === 'root') {
            // turn about the lower end of the blade, which stays where it is rooted
            const half = (s.uy > 0 ? -0.5 : 0.5) * s.length;
            const vx = s.ux * half, vy = s.uy * half;
            x += vx * cos - vy * sin - vx;
            y += vy * cos + vx * sin - vy;
          }
          const tx = ux * cos - uy * sin;
          uy = uy * cos + ux * sin;
          ux = tx;
        }

        r *= s.shade * shine * (1 + s.hue);
        g *= s.shade * shine;
        b *= s.shade * shine * (1 - s.hue);

        // depth in colour: receding paint cools into shadow, nearer paint is lit
        const deep = relief * s.wet;
        if (deep > 0) {
          const back = Math.max(0, -z) * deep, front = Math.max(0, z) * deep;
          r *= 1 - 0.11 * back + 0.035 * front;
          g *= 1 - 0.045 * back + 0.045 * front;
          b *= 1 + 0.025 * back + 0.01 * front;
        }
        if (layer === ACCENT) {
          r = mix(r, 255, 0.07);
          g = mix(g, 255, 0.07);
          b = mix(b, 255, 0.06);
        }

        const scale = grow * (1 + relief * s.wet * (0.13 * s.z + 0.34 * (z - s.z)));
        const long = Math.min(39, s.length * Math.max(0.6, scale)) * stroke;
        put(x, y, ux * long, uy * long, s.backing ? s.size : clamp(s.size * scale, 0.5, 5),
          clamp(r, 0, 255), clamp(g, 0, 255), clamp(b, 0, 255), clamp(s.opacity * fade), s.key, z);
      }

      guide.extra?.(time, motion, relief, stroke, put);
    },
  };
}
