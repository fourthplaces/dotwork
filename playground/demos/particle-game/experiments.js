// EXPERIMENTS, written by hand at Craig's word, to see what the rules as they stand can already tell. Nothing here
// adds a rule: every scene is shapes, colours, densities, arrows and swings. What each shows, and what it could not do,
// is in docs/particle-studio.md.
const EXPERIMENTS = (() => {
  let s = 777; const R = () => { s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const grass = { id: 'grass', label: 'grass', form: 'blades', at: [0, 0.62, 0.4], size: [3.2, 0.14, 1.0], count: 420, particles: ['green', 'leaf'], density: 0.5 };
  // Something falling everywhere at once is ONE shape: a band whose line runs downward, made as wide and deep as the sky.
  const falling = (id, label, particle, density, speed, tight) => ({ id, label, form: 'band', path: [[0, -0.75, 0.4], [0, -0.1, 0.4], [0, 0.6, 0.4]],
    width: 1.0, thickness: 3.0, particles: [particle], density, tight, arrow: { speed } });

  // Grass that sways: every blade is a part of its own, turning about a line across its own foot. A wave passes along
  // them because each starts a little later than the one beside it, and a blade's tip follows its foot.
  const swaying = (() => { const dots = [], swing = [];
    for (let b = 1; b <= 240; b++) { const x = (R() * 2 - 1) * 1.5, z = 0.1 + R() * 0.7, tall = 0.16 + R() * 0.14, lean = (R() - 0.5) * 0.05;
      for (let k = 0; k < 14; k++) { const t = R(); dots.push([x + lean * t, 0.62 - tall * t, z, R() < 0.5 ? 0 : 1, b]); }
      swing.push({ part: b, hinge: [[x, 0.62, z - 0.1], [x, 0.62, z + 0.1]], angle: 0.22, pace: 0.22, phase: x * 0.18, lag: 0.9 }); }
    return { id: 'swaying_grass', label: 'grass swaying', density: 1.5, particles: ['green', 'leaf'], dots, swing }; })();

  // A bead of light running along the golden thread: a small lump that travels the thread's own line, as a cloud travels.
  const thread = typeof GOLDEN_THREAD !== 'undefined' ? GOLDEN_THREAD.shapes[0] : null;
  const bead = (n, at) => { const dots = []; for (let i = 0; i < 300; i++) { let x, y, z; do { x = R() * 2 - 1; y = R() * 2 - 1; z = R() * 2 - 1; } while (x * x + y * y + z * z > 1); dots.push([at[0] + x * 0.035, at[1] + y * 0.035, at[2] + z * 0.035, 0]); }
    return { id: 'bead_' + n, label: 'a bead of light on the thread', density: 4, tight: true, particles: ['snow'], dots, arrow: { path: thread.path, speed: 0.3 } }; };

  // A CABIN IN THE WOODS, warm inside. Nothing here is solid, so the warmth shows through the walls: a soft lump of gold
  // and ember fills the room, the windows are thick with gold, and a little of it lies on the snow outside the door.
  const cabin = (() => {
    // The gable end faces the viewer: a peaked roof over a door with a window on either side. x is across, z is away.
    const cx = 0.1, cz = 1.0, wide = 0.8, deep = 0.9, floor = 0.62, eave = 0.3, ridge = 0.0;
    const left = cx - wide / 2, right = cx + wide / 2, front = cz - deep / 2, back = cz + deep / 2;
    const COURSES = 6, log = (floor - eave) / COURSES / 2, out = 0.055;       // six logs to a wall, each this thick, their ends standing out at the corners
    const door = (x, y) => Math.abs(x - cx) < 0.07 && y > 0.37, pane = (x, y) => Math.abs(Math.abs(x - cx) - 0.24) < 0.075 && y > 0.37 && y < 0.5;
    const sidePane = (z, y) => Math.abs(z - cz) < 0.11 && y > 0.37 && y < 0.5;
    const walls = [], roof = [], lit = [];
    // One dot on the outward face of a round log. Lighter on its upper side, dark underneath, so each log shows.
    const onLog = () => { const a = (R() - 0.5) * Math.PI; return { rise: Math.sin(a) * log, bulge: Math.cos(a) * log, which: a < -0.4 ? 1 : a > 0.6 ? 2 : 0 }; };
    for (let i = 0; i < 9000; i++) {
      const course = Math.floor(R() * COURSES), { rise, bulge, which } = onLog(), wall = R();
      if (wall < 0.3) {                                   // the near wall, with its door and windows
        const x = left - out + R() * (wide + out * 2), y = floor - (course * 2 + 1) * log + rise;
        if (door(x, y) || pane(x, y)) lit.push([x, y, front + 0.01, door(x, y) ? 1 : 0]); else walls.push([x, y, front - bulge, which]);
      } else if (wall < 0.5) walls.push([left - out + R() * (wide + out * 2), floor - (course * 2 + 1) * log + rise, back + bulge, which]);
      else {                                              // the side walls: their logs lie half a log higher, and cross the others at the corners
        const z = front - out + R() * (deep + out * 2), y = floor - (course * 2 + 2) * log + rise, near = wall < 0.78;
        if (near && sidePane(z, y)) lit.push([right + 0.01, y, z, 0]); else walls.push([near ? right + bulge : left - bulge, y, z, which]);
      }
    }
    for (let i = 0; i < 2600; i++) {                      // the gable: the logs go on up, shorter and shorter, to the ridge
      const rows = 5, row = Math.floor(R() * rows), { rise, bulge, which } = onLog(), y = eave - (row * 2 + 1) * (eave - ridge) / rows / 2 + rise * 0.9;
      const half = wide / 2 * Math.max(0, (y - ridge) / (eave - ridge)); walls.push([cx + (R() * 2 - 1) * half, y, R() < 0.6 ? front - bulge : back + bulge, which]);
    }
    for (let i = 0; i < 5200; i++) {                      // the roof: two slopes from the ridge down past the walls, deep in snow, with a dark edge at the front
      const side = R() < 0.5 ? -1 : 1, down = R(), z = front - 0.1 + R() * (deep + 0.2), edge = R() < 0.12;
      roof.push([cx + side * down * (wide / 2 + 0.1), ridge - 0.02 + down * (eave - ridge + 0.05) - (edge ? 0 : R() * 0.025), edge ? front - 0.1 : z, edge ? 1 : 0]);
    }
    const stack = [cx + 0.2, cz + 0.2];                   // where the chimney stands, on the right slope toward the back
    return [
      { id: 'warmth', label: 'the warmth inside the cabin', form: 'blob', at: [cx, 0.45, cz], size: [wide * 0.8, 0.28, deep * 0.8], particles: ['gold', 'ember'], density: 0.5, tight: true },
      { id: 'cabin_walls', label: 'the log walls', density: 3, particles: ['earth', 'fur', 'dark_fur'], dots: walls },
      { id: 'cabin_roof', label: 'the roof, under snow', density: 1.5, particles: ['snow', 'dark_fur'], dots: roof },
      { id: 'cabin_windows', label: 'the lit windows and the door', density: 4, particles: ['gold', 'ember'], dots: lit },
      { id: 'light_on_snow', label: 'the light on the snow outside', form: 'ground', at: [cx, 0.615, front - 0.24], size: [0.6, 0.4], particles: ['gold'], density: 0.3, tight: true },
      { id: 'chimney', label: 'the chimney', form: 'column', from: [stack[0], 0.2, stack[1]], to: [stack[0], -0.12, stack[1]], width: 0.1, particles: ['mist', 'earth'], density: 1.5 },
      { id: 'chimney_smoke', label: 'smoke from the chimney', form: 'band', path: [[stack[0], -0.14, stack[1]], [stack[0] + 0.07, -0.38, stack[1] + 0.05], [stack[0] - 0.05, -0.62, stack[1] + 0.1], [stack[0] + 0.14, -0.92, stack[1] + 0.2]],
        width: 0.16, thickness: 0.16, particles: ['mist', 'snow'], density: 0.22, arrow: { speed: 0.1 } },
    ];
  })();
  // Pines: three skirts of needles on a short trunk, the upper side of each skirt under snow.
  const pines = [[-1.35, 1.3, 0.95], [-0.85, 1.75, 1.15], [-0.5, 1.1, 0.8], [0.85, 1.65, 1.1], [1.25, 1.15, 0.9], [1.6, 1.8, 1.2], [0.55, 2.1, 1.0], [-0.1, 2.2, 1.05]].map(([x, z, tall], n) => {
    const dots = [];
    for (let i = 0; i < 2600; i++) { const tier = Math.floor(R() * 3), down = Math.sqrt(R()), turn = R() * 6.283, top = 0.62 - tall * (1 - tier * 0.27), reach = tall * (0.16 + tier * 0.07) * down;
      dots.push([x + Math.cos(turn) * reach, top + down * tall * 0.36, z + Math.sin(turn) * reach, R() < 0.3 + 0.2 * (1 - down) ? 1 : 0]); }
    for (let i = 0; i < 160; i++) dots.push([x + (R() - 0.5) * 0.03, 0.62 - R() * tall * 0.2, z + (R() - 0.5) * 0.03, 2]);
    return { id: 'pine_' + (n + 1), label: 'a pine under snow', density: 0.35, tight: true, particles: ['pine', 'snow', 'dark_fur'], dots }; });

  const lump = (id, size, density) => ({ id, label: 'a ball', form: 'shell', at: [0, 0.05, 0.4], size: [size, size, size], particles: ['gold'], density, tight: true });
  return {
    particles: {},
    scenes: {
      'Rain on grass': [grass, { id: 'cloud', label: 'a rain cloud', form: 'blob', at: [0, -0.72, 0.4], size: [3.0, 0.3, 1.0], particles: ['mist'], density: 0.3 }, falling('rain', 'rain', 'water', 0.1, 0.5, true)],
      'Snow falling on a cabin in the woods': [
        { id: 'drift', label: 'snow on the ground', form: 'mound', at: [0, 0.62, 0.9], size: [3.6, 0.1, 2.0], peaks: [[-0.6, 0.8, 0.6], [0.5, 0.6, 0.7]], particles: ['snow'], density: 0.14, tight: true },
        ...cabin, ...pines, falling('snow', 'snow', 'snow', 0.03, 0.14, false)],
      'A fire throwing sparks': [
        { id: 'embers', label: 'the bed of the fire', form: 'blob', at: [0, 0.56, 0.4], size: [0.5, 0.12, 0.3], particles: ['ember', 'rose'], density: 1 },
        { id: 'flame', label: 'the flame', form: 'band', path: [[0, 0.56, 0.4], [-0.03, 0.4, 0.4], [0.04, 0.24, 0.4], [0, 0.08, 0.4]], width: 0.2, thickness: 0.16, particles: ['ember', 'gold'], top: { particle: 1, above: 0.5 }, density: 0.9, arrow: { speed: 0.35 } },
        { id: 'sparks', label: 'sparks rising', form: 'band', path: [[0, 0.1, 0.4], [0.1, -0.2, 0.45], [-0.08, -0.5, 0.5], [0.15, -0.85, 0.6]], width: 0.5, thickness: 0.5, particles: ['gold', 'ember'], density: 0.05, tight: true, arrow: { speed: 0.4 } }],
      'Grass swaying': [swaying],
      'A bead of light on the thread': thread ? [thread, bead(1, thread.path[8]), bead(2, thread.path[28]), bead(3, thread.path[48])] : [],
    },
    // Laid over the scene of two people. Nothing passes from one person to the other. Something comes out of the middle
    // of the sphere they share: one arrow that starts at its centre and forks six ways, each curling outward and away.
    // It is there twice: as a faint stream, and as twelve small musical notes in the colours of the rainbow. Each note is a whole shape that takes one way
    // through, picks another every time it starts again, and rocks from side to side as it goes.
    shared: (() => {
      // Six ways, all of them very nearly straight up, a little apart, each with a slight waver.
      const up = (x, z, lean) => ({ particle: 0, path: [[x * 0.4, -0.1, 0.5 + z * 0.4], [x * 0.8 + lean, -0.4, 0.5 + z * 0.8], [x - lean, -0.7, 0.5 + z], [x + lean * 0.5, -1.0, 0.5 + z]] });
      const tree = { particle: 0, path: [[0, 0.145, 0.5], [0, 0.09, 0.5], [0, 0.03, 0.5]], then: [up(-0.2, 0.05, 0.03), up(-0.11, -0.1, -0.03), up(-0.03, 0.1, 0.02), up(0.05, -0.05, -0.02), up(0.13, 0.1, 0.03), up(0.22, -0.02, -0.03)] };
      // A note, drawn where the tree begins: a round head leaning a little, a stem up its right side, and a flag from the top.
      const note = n => { const at = tree.path[0], dots = [], big = 0.028;
        for (let i = 0; i < 260; i++) { const r = R();
          if (r < 0.55) { let x, y; do { x = R() * 2 - 1; y = R() * 2 - 1; } while (x * x + y * y > 1); dots.push([at[0] + (x * 0.9 - y * 0.3) * big, at[1] + (y * 0.62 - x * 0.2) * big, at[2] + (R() - 0.5) * 0.01, 0, 1]); }
          else if (r < 0.85) { const t = R(); dots.push([at[0] + big * 0.85, at[1] - t * big * 3.2, at[2], 0, 1]); }
          else { const t = R(); dots.push([at[0] + big * 0.85 + t * big * 0.9, at[1] - big * 3.2 + t * big * 1.3 + Math.sin(t * 3) * big * 0.3, at[2], 0, 1]); } }
        return { id: 'note_' + n, label: 'a note', density: 4, tight: true, particles: [['rose', 'ember', 'gold', 'green', 'water', 'violet'][n % 6]], dots,
          arrow: { tree, speed: 0.11, first: n, start: n / 12 },
          swing: [{ part: 1, hinge: [[at[0], at[1], at[2] - 0.2], [at[0], at[1], at[2] + 0.2]], angle: 0.35, pace: 0.45, phase: n * 0.17 }] }; };
      return [{ id: 'from_the_middle', label: 'what comes out of the sphere they share', density: 0.25, tight: true, width: 0.004, particles: ['gold', 'snow'], arrow: { speed: 0.16, tree } },
        ...[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map(note)]; })(),
    // Scenes shown one after another. Each is a list of shapes, or the name of a scene on the page.
    stories: {
      'A ball gathering and bursting': { every: 3.5, scenes: [[lump('ball', 1.3, 0.5)], [lump('ball', 0.16, 4)], [lump('ball', 1.3, 0.5)], [lump('ball', 0.16, 4)]] },
      'One thing becoming another': { every: 7, scenes: ['Rabbit', 'Cloud', 'Rain on grass', 'Two people, each in a sphere, and a sphere where they overlap', 'Yin and yang', 'A golden thread'] },
    },
  };
})();
if (typeof module !== 'undefined') module.exports = EXPERIMENTS;
