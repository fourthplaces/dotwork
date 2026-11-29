// (The ground runs from as far back as the mountain's foot to well in front of the stage, and each tree stands at the
// depth of the ground under its foot. Craig, of the first try: "there needs to be more depth here, right?")
// A landscape at night, as painted layers: a sky, a mountain behind, a meadow, a river running through it, a few trees.
// Craig: "a landscape with water running through it and trees, kind of sparse ... a mountain in the background, still
// this layered approach." Plain data, from the back of the stage to the front. Each painting is one doodle made into one
// illustration (demos/layers/doodles, demos/layers/out-land); the sky is the boat scene's own, and so is the bird.
const tree = (id, label, painting, depth, size, at, pace) => ({ id, label, painting, depth, size, at, density: 4,
  swing: { about: [0.5, 0.9], angle: 0.02, pace } });             // a tree sways a little about its foot
// THE LINES OF A HILL. Craig: "the hills should utilize the line bezier curves." The hill's doodle is three smooth lines:
// its top, and two more lying over it the way the ground lies. Each is an arrow drawn on the hill, and the hill's paint
// runs along the one nearest it, to and fro (yoyo), so every stroke on a hill bends with the hill. The lines are in the
// painting's measure, from 0 to 1, and are the doodle's own (see doodles/hill.png); a line is a smooth curve through its points.
const hillLine = (share, lower) => Array.from({ length: 17 }, (_, n) => { const x = 60 + n * 56.5; return [x / 1024, (560 - 150 * share * Math.exp(-(((x - 512) / 330) ** 2)) + lower) / 768]; });
const OVER_THE_HILL = [{ path: hillLine(1, 10), speed: 0.03, yoyo: 16 }, { path: hillLine(0.55, 34), speed: -0.03, yoyo: 19 }, { path: hillLine(0.2, 62), speed: 0.03, yoyo: 23 }];
const LAND_LAYERS = typeof PAINTINGS_LAND === 'undefined' || typeof PAINTINGS_HILL === 'undefined' ? null : { wide: 2.4, layers: [
  { id: 'sky',      label: 'the sky',      painting: PAINTINGS_STARRY.sky,  depth: 1.4,  size: 1.35, at: [0, -0.3], density: 0.6, arrows: SWIRLS },
  { id: 'mountain', label: 'the mountain', painting: PAINTINGS_LAND.mountain, depth: 0.9, size: 0.95, at: [0, -0.42], density: 1.6 },
  { id: 'bird_far', label: 'a bird, far',  painting: BIRDS.starry, depth: 0.7,  size: 0.14, at: [-0.4, -0.55], density: 4, slide: 0.04, swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.45, pace: 0.8, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.45, pace: 0.8, lag: 0.25 }] },
  { id: 'meadow',   label: 'the meadow',   painting: PAINTINGS_LAND.meadow, depth: 0.35, lies: { far: 2.5, near: -1.6 }, size: 1.3,  at: [0, 0.38], density: 0.45, under: 'river' },      // the ground lies back
  // THE HILLS AND THE MEADOW PART FOR THE RIVER ("under"): where the water runs they sink to just behind it, as a valley does.
  // THREE HILLS, one painting used three times. Each lies back up its own slope and swells toward the viewer in its middle,
  // so it is a rounded hill in the scene and not a flat cut-out. Craig: "Can we add some hills to this scene? ... 3D hills."
  // And of the first, which were steep: "hills should be very gentle." So the hill is low and wide, and swells only a little.
  { id: 'hill_far',  label: 'a far hill',  painting: PAINTINGS_HILL.hill, lies: { far: 1.0,  near: 0.7 },  swell: 0.12, size: 1.0,  at: [-0.7, -0.2],   density: 1, under: 'river', arrows: OVER_THE_HILL },
  { id: 'hill_mid',  label: 'a hill',      painting: PAINTINGS_HILL.hill, lies: { far: 0.75, near: 0.4 },  swell: 0.14, size: 1.15, at: [0.75, -0.2],   density: 1, under: 'river', arrows: OVER_THE_HILL },
  { id: 'hill_near', label: 'a near hill', painting: PAINTINGS_HILL.hill, lies: { far: 0.4,  near: 0 },    swell: 0.14, size: 1.0,  at: [-0.85, 0.02],  density: 1, under: 'river', arrows: OVER_THE_HILL },
  tree('tree_far_a', 'a far tree',  PAINTINGS_LAND.tree_round, 0.85, 0.2, [-0.18, 0.04], 0.13),
  tree('tree_far_b', 'a far cypress', PAINTINGS_LAND.tree_tall, 0.8, 0.26, [0.44, 0], 0.11),
  // THE RIVER RUNS: its arrow is the doodle's own river line. Because the river lies back, that is from far off to the front.
  { id: 'river',    label: 'the river',    painting: PAINTINGS_LAND.river,  depth: 0.1,  lies: { far: 1.3, near: -1.3 }, size: 0.62, at: [0.05, 0.52], density: 4,      // and so does the river on it
    arrows: [{ speed: 0.09, path: [[540, 120], [600, 250], [470, 400], [560, 560], [400, 768]].map(([x, y]) => [x / 1024, y / 768]) }] },
  tree('tree_mid',  'a tree',       PAINTINGS_LAND.tree_round, 0.4, 0.36, [-0.52, 0.16], 0.1),
  tree('tree_near', 'a near cypress', PAINTINGS_LAND.tree_tall, 0.1, 0.58, [0.86, 0.26], 0.08),
] };

// WHAT COMES OUT OF THE RULES. Craig: "This should all be emergent ... natural affordances to the system, natural effects,
// even stuff that might be layered on top of each other." Each of these is only scene data: layers that use the parts the
// engine already has. No twinkle, no mist and no firefly is written anywhere in code. The page can put each in or leave it out.
const LAND_EMERGENT = typeof PAINTINGS_LAND === 'undefined' ? null : {
  // STARS THAT TWINKLE (parts 6 and 5). Each star's dots run a very short arrow of their own. At its end a particle is let
  // go and fades; a new one is supplied at the start and fades in. Each at its own moment: so the star comes and goes.
  twinkle: { label: 'Stars that twinkle', why: 'a very short arrow: let go, supplied again', add: [
    { id: 'twinkle', label: 'stars that twinkle', painting: PAINTINGS.sky, depth: 1.25, size: 2.2, at: [-0.9, -0.75], density: 0.8, runs: { by: [0, 0.012], speed: 0.005 } } ] },
  // MIST (part 7). A layer of very low density that is not held closely: faint, few, wandering far. That is all mist is.
  mist: { label: 'Mist over the meadow', why: 'very low density, loosely held', add: [
    { id: 'mist', label: 'mist', painting: PAINTINGS.clouds, depth: 0.45, size: 1.7, at: [0.1, 0.22], density: 0.1, loose: true, slide: 0.008 } ] },
  // FIREFLIES (parts 6 and 7). A few gold specks, loosely held, each running a long slow arrow upward and starting again.
  fireflies: { label: 'Fireflies', why: 'sparse, loose, each on a long slow arrow', add: [
    { id: 'fireflies', label: 'fireflies', painting: PAINTINGS.sky, depth: -0.8, size: 1.0, at: [0.1, 0.5], density: 0.12, loose: true, runs: { by: [0.08, -0.55], speed: 0.04 } } ] },
  // WIND IN THE GRASS (part 6). Two arrows drawn across the meadow: the grass near them runs along them.
  wind: { label: 'Wind in the grass', why: 'two arrows drawn on the meadow', change: { meadow: { arrows: [
    { speed: 0.05, reach: 0.05, path: [[0, 0.56], [0.2, 0.5], [0.42, 0.57], [0.64, 0.5], [0.85, 0.56], [1, 0.52]] },
    { speed: -0.04, reach: 0.045, path: [[0, 0.78], [0.25, 0.83], [0.5, 0.76], [0.75, 0.84], [1, 0.78]] } ] } } },
  // THE GROUND BREATHES (part 8). The whole meadow swings a very little about a line far below it.
  sway: { label: 'The ground sways', why: 'swing, small and slow', change: { meadow: { swing: { about: [0.5, 4], angle: 0.006, pace: 0.11 } } } },
  // HAZE (part 7). Not a layer: the scene says that the farther back a layer is, the less dense it is. See "haze" in layers.js.
  haze: { label: 'Haze by density, not by darkening', why: 'a far layer is less dense', scene: { haze: 0.8 } },
  // A SHOOTING STAR, NOW AND THEN (part 6). A handful of specks high up, each on one long fast arrow.
  shooting: { label: 'Falling stars', why: 'a few specks, each on a long fast arrow', add: [
    { id: 'shooting', label: 'falling stars', painting: PAINTINGS.sky, depth: 1.0, size: 1.4, at: [-0.2, -0.75], density: 0.05, runs: { by: [0.9, 0.5], speed: 0.45 } } ] },
};

// The landscape with some of those put in: "on" is the list of their names. This is the scene the page plays.
const landScene = on => { let layers = LAND_LAYERS.layers.map(l => ({ ...l })), says = {};
  for (const key of on) { const e = LAND_EMERGENT[key]; if (!e) continue;
    if (e.add) layers.push(...e.add);
    if (e.change) layers = layers.map(l => e.change[l.id] ? { ...l, ...e.change[l.id] } : l);
    if (e.scene) says = { ...says, ...e.scene }; }
  return { ...LAND_LAYERS, ...says, layers }; };
