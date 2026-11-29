'use strict';
/* ============================================================
   THE UNIVERSE AND THE SCENES

   This file is content: what an author, or an AI reading an
   author's doodle, would supply. None of it is rules.

   A shape says only four things:
     of       which particle its points are for (a name, or a
              choice made point by point)
     density  how present it is (1 if not given)
     spot     how to choose a point of the shape, given a source
              of random numbers. Any list of numbers will do.
     at       where that point is: [x, y, z]. y is downward and z
              is away.
   and, if things run along it:
     arrow    { speed }. The first number of a spot is then how
              far along the arrow it is, from 0 at the tail to 1
              at the head.

   A shape never says how many points it has. The game works that
   out from its density and the space it takes up.
   ============================================================ */

const UNIVERSE = {
  snow:   { color: '#F4F1E8' },
  earth:  { color: '#C9A36B' },
  water:  { color: '#6FB7FF' },
  green:  { color: '#7FD68A' },
  ember:  { color: '#FF8A4C' },
  rose:   { color: '#FF5A78' },
  gold:   { color: '#FFD95A' },
  violet: { color: '#A98BFF' },
  // These were once made of the ones above, by recipe. Now each is only a colour. Leaf and mist keep the blend they had.
  leaf:       { color: '#7ACCB1' },
  mist:       { color: '#C8DEF0' },
  pine:       { color: '#2F8A57' },
  dark_fur:   { label: 'dark fur', color: '#8D613C' },
  fur:        { color: '#C09B7E' },
  pale_fur:   { label: 'pale fur', color: '#F0DCC4' },
};

// A point somewhere inside a ball of radius 1.
function inBall(R) { let x, y, z; do { x = R() * 2 - 1; y = R() * 2 - 1; z = R() * 2 - 1; } while (x * x + y * y + z * z > 1); return [x, y, z]; }
const GROUND = 0.62;

const SHAPES = {
  // Blades standing on a round patch of ground, each leaning its own way.
  grass(cx = 0, cz = 0, radius = 1, blades = 70) {
    const lean = []; let s = 5; const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (let b = 0; b < blades; b++) { const a = r() * 6.283, d = Math.sqrt(r()) * radius; lean.push([cx + Math.cos(a) * d, cz + Math.sin(a) * d, 0.28 + r() * 0.24, (r() - 0.5) * 0.22, (r() - 0.5) * 0.22]); }
    return { name: 'grass', of: 'leaf',
      spot: R => [Math.floor(R() * blades), R()],
      at: ([b, t]) => { const [x, z, h, lx, lz] = lean[b]; return [x + lx * t * t, GROUND - h * t, z + lz * t * t]; } };
  },

  // A few soft lumps, filled through. Half as dense as a rabbit.
  cloud(cx = 0.1, cy = -0.5, cz = 0, size = 1) {
    const lumps = [[-0.52, 0, 0, 0.3], [-0.18, -0.1, 0.06, 0.36], [0.2, -0.04, -0.05, 0.32], [0.48, 0.03, 0.03, 0.22], [0, 0.05, -0.1, 0.3]];
    return { name: 'cloud', of: 'mist', density: 0.5,
      spot: R => [Math.floor(R() * lumps.length), ...inBall(R)],
      at: ([l, x, y, z]) => { const [lx, ly, lz, r] = lumps[l]; return [cx + (lx + x * r) * size, cy + (ly + y * r * 0.62) * size, cz + (lz + z * r) * size]; } };
  },

  // A whole cloud that travels: the same lumps, bunched together on an arrow that crosses from one side to the other.
  driftingCloud(start = 0.5, cy = -0.5, cz = 0, size = 0.6, speed = 0.09) {
    const still = SHAPES.cloud(0, cy, cz, size), LEFT = -2, SPAN = 4;
    return { name: 'drifting cloud', of: 'mist', density: 0.5, arrow: { speed },
      spot: R => { const inner = still.spot(R), x = still.at(inner)[0]; return [((start + x / SPAN) % 1 + 1) % 1, x, ...inner]; },
      at: ([u, x, ...inner]) => { const p = still.at(inner); return [LEFT + SPAN * u, p[1], p[2]]; } };
  },

  // A winding band of water with an arrow along it.
  river(speed = 0.25) {
    const centre = u => { const x = -1.15 + 2.3 * u; return [x, 0.5 + 0.09 * Math.sin(x * 2.2), 0.3 * Math.sin(x * 1.7)]; };
    return { name: 'river', of: 'water', density: 0.6, arrow: { speed },
      spot: R => [R(), (R() - 0.5) * 0.03, (R() - 0.5) * 0.26],
      at: ([u, dy, dz]) => { const c = centre(u); return [c[0], c[1] + dy, c[2] + dz]; } };
  },

  // Air: a few lines crossing the sky, each with one curl. The least dense thing there is.
  wind(lines = 8, speed = 0.3, loop = 0.07, density = 0.15) {      // loop: how big each line's curl is; 0 for none      // a gentle wind. Speed is the arrow's; any wind can be given its own
    let s = 51; const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
    const curl = Array.from({ length: lines }, () => 0.2 + r() * 0.45), phase = Array.from({ length: lines }, () => r() * 6.283), gusts = Array.from({ length: lines }, () => [r(), r(), r()]);
    return { name: 'wind', of: 'snow', density, arrow: { speed },
      // It comes in gusts: on each line, three bunches, not an even stream.
      spot: R => { const k = Math.floor(R() * lines), g = Math.floor(R() * 3); return [((gusts[k][g] + (R() - 0.5) * 0.42) % 1 + 1) % 1, k, (R() - 0.5) * 0.012, (R() - 0.5) * 0.02]; },
      at: ([u, k, dy, dz]) => { const x = -1.35 + 2.7 * u, t = (u - curl[k]) / 0.17, turn = t > 0 && t < 1 ? t * 6.283 : 0;
        return [x - loop * Math.sin(turn), -0.62 + k * 0.12 + 0.07 * Math.sin(x * 2.6 + phase[k]) - loop * (1 - Math.cos(turn)) + dy, (k % 3 - 1) * 0.4 + 0.16 * Math.sin(x * 1.9 + phase[k] * 2) + dz]; } };
  },

  // Spirals that wind in to the middle and sink, like a whirlpool. Each arm is for a different particle.
  spirals(hues = ['water'], turns = 3.5, speed = 0.6, width = 0.07) {
    return { name: 'spirals', of: ([, k]) => hues[k], arrow: { speed },
      spot: R => [R(), Math.floor(R() * hues.length), (R() - 0.5) * 0.04, (R() - 0.5) * width],
      at: ([u, k, dy, dr]) => { const r = 1.05 * Math.sqrt(1 - u) + dr, th = turns * 6.283 * (1 - Math.sqrt(1 - u)) + k / hues.length * 6.283;
        return [Math.cos(th) * r, -0.32 + 0.9 * u * u + dy, Math.sin(th) * r]; } };
  },

  // The rabbit: dots from a generated 3D model (../particles-3d/rabbit.js). Each takes the nearest of three furs.
  rabbit(size = 1.5, dx = 0, dy = 0, dz = 0) {
    const model = (window.GENERATED || {}).rabbit; if (!model) return null;
    const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)), furs = ['dark_fur', 'fur', 'pale_fur'];
    const as = model.palette.map(c => { const a = hex(c); let best = furs[0], least = Infinity; for (const f of furs) { const b = hex(UNIVERSE[f].color), d = (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2; if (d < least) { least = d; best = f; } } return best; });
    return { name: 'rabbit', of: ([i]) => as[model.dots[i][3]],
      spot: R => [Math.floor(R() * model.dots.length)],
      at: ([i]) => { const d = model.dots[i]; return [d[0] * size + dx, d[1] * size + dy, d[2] * size + dz]; } };
  },

  // A range of three peaks, a long way off, with snow above a certain height.
  mountains() {
    const peaks = [[-1.6, 1.5, 1.9], [0.5, 2.3, 2.4], [2.4, 1.7, 2.0]];
    const height = (x, z) => { let h = 0; for (const [px, ph, pw] of peaks) h = Math.max(h, ph * Math.max(0, 1 - Math.abs(x - px) / pw) ** 1.3);
      return h * Math.max(0, 1 - ((z - 3.85) / 0.6) ** 2) * (0.9 + 0.12 * Math.sin(x * 5 + z * 3) + 0.06 * Math.sin(x * 13)); };
    const spot = R => { for (;;) { const x = (R() * 2 - 1) * 3.9, z = 3.3 + R() * 1.1; if (height(x, z) >= 0.04) return [x, z]; } };
    return { name: 'mountains', of: ([x, z]) => height(x, z) > 1.25 + 0.12 * Math.sin(x * 7) ? 'snow' : 'earth', density: 0.8,
      spot, at: ([x, z]) => [x, GROUND - height(x, z), z] };
  },

  // The land between here and there: green, with patches of bare earth, widening as it goes back.
  plain() {
    return { name: 'land', of: ([x, z]) => Math.sin(x * 2.3 + 1) * Math.sin(z * 1.7) > 0.45 ? 'earth' : 'green',
      spot: R => { const z = -0.75 + R() * 4.1; return [(R() * 2 - 1) * Math.min(3.9, 1.5 + 0.75 * (z + 0.75)), z]; },
      at: ([x, z]) => [x, GROUND + 0.02 + 0.025 * Math.sin(x * 3 + z * 2), z] };
  },

  // A tree: a trunk of earth and a crown of pine.
  trunk(x, z, h) { return { name: 'trunk', of: 'earth', spot: R => [R(), (R() - 0.5) * 0.02, (R() - 0.5) * 0.02], at: ([t, dx, dz]) => [x + dx, GROUND - t * h * 0.55, z + dz] }; },
  crown(x, z, h) { return { name: 'crown', of: 'pine', spot: inBall, at: ([a, b, c]) => [x + a * h * 0.3, GROUND - h * 0.72 + b * h * 0.36, z + c * h * 0.3] }; },
};

const trees = [[-1.05, 0.25, 0.5], [-0.7, 0.45, 0.62], [-0.3, 0.3, 0.44], [0.25, 0.5, 0.58], [0.62, 0.2, 0.5], [0.95, 0.42, 0.66], [1.2, 0.1, 0.46]]
  .flatMap(t => [SHAPES.trunk(...t), SHAPES.crown(...t)]);
const rainbow = ['rose', 'ember', 'gold', 'green', 'water', 'violet'];
const has = shapes => shapes.filter(Boolean);

const SCENES = {
  'Nothing': { shapes: [] },
  'Grass': { shapes: [SHAPES.grass()] },
  'Cloud': { shapes: [SHAPES.cloud()] },
  'Two clouds': { shapes: [SHAPES.cloud(-0.7, -0.4, 0, 0.7), SHAPES.cloud(0.8, -0.55, 0, 0.7)] },
  'Rabbit': { shapes: has([SHAPES.rabbit()]) },
  'Rabbit and grass': { shapes: has([SHAPES.rabbit(1.1, -0.6, 0.1, 0), SHAPES.grass(0.55, 0, 0.55, 40)]) },
  'River': { shapes: [SHAPES.river()] },
  'Rabbit by a river': { shapes: has([SHAPES.river(), SHAPES.rabbit(1.1, -0.1, -0.25, -0.2)]) },
  'Spiral': { shapes: [SHAPES.spirals(['water'])] },
  'Rainbow spirals': { shapes: [SHAPES.spirals(rainbow, 1.5, 0.45, 0.03)], view: [0.6, 0.9] },
  'Wind over grass': { shapes: [SHAPES.wind(), SHAPES.grass()], view: [0.2, 0.12] },
  'Wind through trees': { view: [0.15, 0.1], shapes: [SHAPES.wind(), ...trees, SHAPES.grass(0, 0.72, 0.9, 40)] },
  'Clouds drifting': { shapes: [SHAPES.driftingCloud(0.28, -0.48, -0.25), SHAPES.driftingCloud(0.6, -0.62, 0.2, 0.7), SHAPES.driftingCloud(0.85, -0.42, -0.5, 0.5)], view: [0.1, 0.12] },
  'Landscape': { view: [0, 0.09], shapes: [
    SHAPES.mountains(), SHAPES.plain(), ...trees, SHAPES.grass(0, 0.72, 0.9, 40),
    SHAPES.driftingCloud(0.25, -0.58, -0.3), SHAPES.driftingCloud(0.58, -0.7, 0.1, 0.65), SHAPES.driftingCloud(0.8, -0.5, -0.55, 0.5),
    SHAPES.wind() ] },
};
