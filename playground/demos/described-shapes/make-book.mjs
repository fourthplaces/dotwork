// THE BOOK OF DESCRIBED SHAPES, written out: node make-book.mjs (in this folder). It writes book.json and story.json.
//
// Every shape here is SAID IN WORDS where a form would name a painting (packages/particle-shapes/src/described.js).
// The sky behind them is the book's own Starry Night painting, taken from the gull's book as it is said there.
import fs from 'node:fs';
const gull = JSON.parse(fs.readFileSync(new URL('../book/the-gull.json', import.meta.url), 'utf8'));

// The shapes, each said once. (A shape said the same way twice is the one painting: so the four bands of the
// galaxy are four parts of the same dots.)
const GALAXY = { shape: 'galaxy', dots: 60000 },
  EARTH = { shape: 'earth', dots: 70000 },
  MAPLE = { shape: 'maple', dots: 90000 },
  WHIRL = { shape: 'whirlwind', dots: 30000 },
  ATOM = { shape: 'atom', dots: 24000 },
  HELIX = { shape: 'double helix', dots: 24000 };
// An entity with one form, "is".
const one = (painting, more = {}, entity = {}) => ({ density: 2, ...entity, forms: { is: { painting, stroke: 0.7, ...more } } }),
  part = (painting, only, seconds, more = {}) => one(painting, { only, spin: { duration: seconds }, ...more });

const entities = {
  sky: { label: 'the sky', density: 0.45, forms: { night: gull.entities.sky.forms.starry_sky } },
  // A GALAXY: its heart goes round six times faster than its rim. One word: an orbit.
  // A GALAXY, AS ONE IS SEEN. Its arms go round as one (or they would wind themselves up); its heart is round,
  // and goes round faster; its halo hardly at all.
  galaxy: one(GALAXY, { only: 'disc', spin: { duration: 80 } }, { density: 3 }),
  galaxy_core: one(GALAXY, { only: 'core', flows: [{ kind: 'orbit', duration: 14, inner: 3 }] }, { density: 3 }),
  galaxy_halo: one(GALAXY, { only: 'halo', spin: { duration: 220 } }, { density: 3 }),
  // THE EARTH: it turns under its clouds, which go round a little faster. "solid": its far side is not seen.
  earth: one(EARTH, { only: 'surface', solid: true, spin: { duration: 60 }, stroke: 0.3 }, { density: 3.2 }),
  earth_clouds: one(EARTH, { only: 'clouds', solid: true, spin: { duration: 47 }, stroke: 0.5 }, { density: 3.2 }),
  earth_air: one(EARTH, { only: 'air', solid: true, spin: { duration: 90 } }, { density: 3.2 }),
  // A MAPLE, DESIGNED. All of it turns slowly, and is wrung a little by the wind, its top after its foot; its
  // leaves tremble; those in the air drift.
  maple: one(MAPLE, { only: 'leaves', spin: { duration: 150 }, stroke: 0.6, flows: [
    { kind: 'twist', angle: 0.05, duration: 7, waves: 0.4 },
    { kind: 'wander', far: 0.005, duration: 2.4, grain: 6, loose: 0.6 }] }, { density: 3.2 }),
  maple_wood: one(MAPLE, { only: 'wood', spin: { duration: 150 }, stroke: 0.2,
    flows: [{ kind: 'twist', angle: 0.05, duration: 7, waves: 0.4 }] }, { density: 3.2 }),
  maple_fallen: one(MAPLE, { only: 'fallen', spin: { duration: 150 }, stroke: 0.4,
    flows: [{ kind: 'wander', far: 0.004, duration: 3, grain: 4, loose: 0.6 }] }, { density: 3.2 }),
  maple_falling: one(MAPLE, { only: 'falling', spin: { duration: 150 }, stroke: 1, flows: [
    { kind: 'wander', far: 0.05, duration: 7, grain: 1.6, loose: 0.3 },
    { kind: 'wave', far: 0.03, duration: 4, waves: 1.2, moves: 'across', along: 'upright' }] }, { density: 3.2 }),
  // A TORUS KNOT: its dots run along the cord, while the whole of it goes slowly round a line that leans.
  knot: one({ shape: 'torus knot', winds: 2, loops: 3, dots: 30000 }, {
    flows: [{ kind: 'torus', duration: 30, ring: 0.3, winds: 2, loops: 3 }],
    spin: { duration: 40, axis: [0.35, 1, 0.2] }, stroke: 1 }),
  // A DOUBLE HELIX: it goes round its own upright, and is wrung a little, to and fro.
  helix: one(HELIX, { spin: { duration: 9 }, flows: [{ kind: 'twist', angle: 0.7, duration: 7, waves: 0.8 }] }),
  // AN ATOM: each ring is leaned its own way by the scene, and spins; what is on it goes round. Its heart trembles.
  atom_heart: part(ATOM, 'nucleus', 7, { flows: [{ kind: 'wander', far: 0.012, duration: 0.9, grain: 3, loose: 0.3 }] }),
  atom_ring_1: part(ATOM, 'ring_1', 3.1),
  atom_ring_2: part(ATOM, 'ring_2', 3.7),
  atom_ring_3: part(ATOM, 'ring_3', 4.3),
  // A WHIRLWIND: three times quicker at the ground than at its top, and it sways as it goes.
  whirlwind: one(WHIRL, { flows: [
    { kind: 'orbit', duration: 7, foot: 3.5 },
    { kind: 'wave', far: 0.05, duration: 5, waves: 0.7, moves: 'across', along: 'upright' }] }),
  // A FLOCK THAT FOLDS: dots near one another drift together, and a slow wave runs down its length.
  flock: one({ shape: 'flock', dots: 7000 }, { stroke: 1, flows: [
    { kind: 'wander', far: 0.11, duration: 11, grain: 0.8, loose: 0.04 },
    { kind: 'wave', far: 0.07, duration: 6, waves: 1.3 }] }),
  // A SHELL that swells from its middle out.
  shell: one({ shape: 'shell', dots: 30000 }, { stroke: 0.6, spin: { duration: 110, axis: 'depth' },
    flows: [{ kind: 'pulse', far: 0.012, duration: 5, waves: 1.5 }] }),
  // A TORUS whose skin rolls through its own middle, as a smoke ring's does.
  torus: one({ shape: 'torus', dots: 7000 }, { flows: [{ kind: 'torus', duration: 9, ring: 0.31, winds: 0.15, loops: 1, axis: 'upright' }] }),
  // A BALL with waves running over it.
  ball: one({ shape: 'ball', dots: 6000, bands: 5 }, { spin: { duration: 16 }, flows: [{ kind: 'pulse', far: 0.07, duration: 2.5, waves: 3 }] }),
  // A SHAPE NOBODY DESCRIBED, SAID BY ITS SUMS (formula.js). A curve: three sums of "t". This one is a knot.
  curve: one({ shape: 'curve', dots: 7000, thick: 0.03,
    across: '0.78 * cos(3 * tau * t + 0.2)', down: '0.78 * cos(2 * tau * t + 0.7)', deep: '0.78 * cos(7 * tau * t)' }, {
    stroke: 1, spin: { duration: 26, axis: [0.3, 1, 0.1] }, flows: [{ kind: 'pulse', far: 0.04, duration: 5, waves: 1.5 }] }),
  // And a surface: three sums of "u" and "v". This one is a band with one side.
  band: one({ shape: 'surface', dots: 8000,
    across: '(0.68 + (v - 0.5) * 0.56 * cos(pi * u)) * cos(tau * u)', down: '(v - 0.5) * 0.56 * sin(pi * u)',
    deep: '(0.68 + (v - 0.5) * 0.56 * cos(pi * u)) * sin(tau * u)', colour: 'v' }, {
    stroke: 1, spin: { duration: 22 }, flows: [{ kind: 'wave', far: 0.03, duration: 4, waves: 1.5 }] })
};

const sky = { sky: { as: 'night', at: [0, -0.125], size: 1.35, depth: 0.58 } },
  lean = angle => ({ axis: 'across', angle }),
  // (each thing is held by its entity's own name: held by the same name in two scenes, it is the same thing, and
  // is carried whole from one to the other; a name is one entity for the whole book)
  held = things => ({ ...sky, ...things }),
  flat = (more = {}) => ({ size: 0.62, turn: lean(-1.05), ...more }),
  ring = turns => ({ size: 0.56, turn: turns }),
  stands = { size: 0.6, turn: lean(-0.25) },
  // (the three parts of the galaxy, held alike)
  galaxyAt = how => ({ galaxy: how, galaxy_core: how, galaxy_halo: how });
const scenes = [
  { name: 'galaxy', holds: held(galaxyAt({ size: 0.82, turn: lean(-0.95) })) },
  { name: 'earth', holds: held(Object.fromEntries(['earth', 'earth_clouds', 'earth_air'].map(name =>
      [name, { size: 0.72, turn: { axis: 'depth', angle: 0.41 } }]))) },
  { name: 'maple', holds: held(Object.fromEntries(['maple_wood', 'maple', 'maple_fallen', 'maple_falling'].map(name =>
      [name, { size: 0.8, at: [0, -0.07], turn: lean(-0.16) }]))) },
  { name: 'knot', holds: held({ knot: { size: 0.6 } }) },
  { name: 'helix', holds: held({ helix: { size: 0.66, turn: { axis: 'depth', angle: 0.35 } } }) },
  { name: 'atom', holds: held({
      atom_heart: { size: 0.56 },
      // (three rings alike, each seen as a narrow oval, a third of a half turn apart: the sign of an atom)
      atom_ring_1: ring([lean(-0.36)]),
      atom_ring_2: ring([lean(-0.36), { axis: 'depth', angle: 1.047 }]),
      atom_ring_3: ring([lean(-0.36), { axis: 'depth', angle: -1.047 }]) }) },
  { name: 'whirlwind', holds: held({ whirlwind: stands }) },
  { name: 'flock', holds: held({ flock: { size: 0.8 } }) },
  { name: 'shell', holds: held({ shell: { size: 0.6 } }) },
  { name: 'torus', holds: held({ torus: { size: 0.62, turn: lean(-1.0) } }) },
  { name: 'ball', holds: held({ ball: { size: 0.5 } }) },
  { name: 'curve', holds: held({ curve: { size: 0.6 } }) },
  { name: 'band', holds: held({ band: { size: 0.64, turn: lean(-0.75) } }) },
  { name: 'all', holds: held({
      knot: { size: 0.34, at: [-0.27, -0.12] }, helix: { size: 0.34, at: [0.3, -0.08] },
      ...galaxyAt(flat({ size: 0.42, at: [0, 0.16] })), ball: { size: 0.16, at: [0, -0.22] } }) }
];

// THE ENGINE'S OTHER RIVERS, by what the page calls each (river-kinds.js says what each is).
const RIVERS_TO_TRY = {
  winding: 'wind', wandering: 'wander', loops: 'loops', 'two streams': 'two', 'two windings': 'windings',
  'three streams': 'three', 'many rivers': 'many', 'each its own way': 'own', 'through the middle': 'middle'
};
const book = {
  title: 'Shapes said in words',
  // THE WAYS FROM ONE SCENE TO THE NEXT. The wind is the book's own. The others are what particle engines most
  // often do: a morph (every dot straight to its place, in full sight), a burst (thrown out into a cloud, and
  // gathered), and a swirl (all of it round one whirl). The page picks one ("change", below, is the book's).
  changes: {
    wind: { ...gull.changes.page, duration: 4.5 },
    morph: { duration: 2.4, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
      paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 } },
    burst: { duration: 3.6, river: 'burst', keeps: 1, shows: 1, drift: 0.35,
      paces: { least: 0.75, most: 0.97, far: 3, uneven: 0.3, gusts: 0 } },
    swirl: { duration: 4.2, river: 'swirl', keeps: 1, shows: 1, drift: 0.3,
      paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 } },
    // (Craig, 29 November: "Wondering if the animations are also by force as well? Like swirl". The swirl above is a
    // line drawn at the tap that every dot is drawn toward. This is a whirl that carries them: turn.js, "whirlBetween")
    whirl: { duration: 4.6, river: 'whirl', whirl: { turns: 1 }, shows: 1, drift: 0.3,
      paces: { least: 0.6, most: 0.9, far: 3, uneven: 0.25, gusts: 0.15 } },
    // (Craig, 29 November: "I liked swirl and wind", and of this page, "this is honestly the best one". So: the
    // engine's other rivers, each as the swirl is: every dot in sight all the way, carried on a river of that kind)
    ...Object.fromEntries(Object.entries(RIVERS_TO_TRY).map(([name, river]) => [name, { duration: 4.2, river, keeps: 1,
      shows: 1, drift: 0.3, paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 } }]))
  },
  change: 'wind',
  paintings: { starry: gull.paintings.starry },
  entities,
  scenes
};
const story = {
  text:
    'Say a galaxy, and its heart goes round faster than its arms.\n\nSay the earth, and it turns under its clouds.\n\n' +
    'Say a maple in its autumn, leaf by leaf.\n\nSay a knot: one cord that winds twice round and meets itself.\n\n' +
    'Say a helix, two strands and the rungs between them.\n\nSay an atom, and each ring leans its own way.\n\n' +
    'Say a whirlwind, quickest at the ground.\n\nSay a flock.\n\nSay a shell.\n\nSay a torus, or only a ball.\n\n' +
    'Or say a thing nobody has described, only its sums: a curve, or a band with one side.\n\n' +
    'Each is a painting made by formula. So the engine already knows how to hold it, turn it, and carry it away on the wind, together.',
  opens: 'galaxy',
  cues: ['earth', 'maple', 'knot', 'helix', 'atom', 'whirlwind', 'flock', 'shell', 'torus', 'ball', 'curve', 'band'].map(word => ({ at: { word }, go: word }))
    .concat([{ at: { word: 'together' }, go: 'all' }])
};
fs.writeFileSync(new URL('book.json', import.meta.url), JSON.stringify(book, null, 1));
// (no words: each cue is a numbered part of its own)
const NUM = ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve", "Thirteen", "Fourteen", "Fifteen", "Sixteen", "Seventeen", "Eighteen", "Nineteen", "Twenty"];
const plain = { text: [...story.cues, null].map((_, i) => NUM[i] + '.').join('\n\n'), opens: story.opens,
  cues: story.cues.map((c, i) => ({ at: { paragraph: i + 1 }, go: c.go })) };
fs.writeFileSync(new URL('story.json', import.meta.url), JSON.stringify(plain, null, 1));
console.log('written: book.json (' + scenes.length + ' scenes), story.json');
