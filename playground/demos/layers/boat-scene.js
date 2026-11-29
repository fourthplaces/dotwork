// A boat at night, as painted layers. This is the whole of what the scene says: plain data, from the back of the stage
// to the front. Every painting is one doodle made into one illustration (demos/layers/doodles, demos/layers/out).
// The same scene can be painted in more than one manner: it is given its paintings, and says only where each goes.
// THE ARROWS. Craig: "I want the particles to move on the wave ... swirly arrows with particles going in the direction."
// A wave's arrow is the doodle's own wave line, so its particles run along the wave. (The line is the middle of the
// doodle's ribbon, in the painting's measure from 0 to 1.) "way" is 1 to run right and -1 to run left.
const alongWave = (speed, way) => [{ speed: speed * way, path: Array.from({ length: 33 }, (_, n) => { const x = n * 32;
  return [x / 1024, ((340 + 38 * Math.sin(x / 52)) + (470 + 14 * Math.sin(x / 52 + 0.6))) / 2 / 768]; }) }];
// The sky's swirls, in the Starry Night painting: three spirals and one long sweep, placed BY EYE on that painting by
// Claude, standing in for arrows an author would draw. "reach" is how far from its line an arrow gathers dots.
const SWIRLS = [
  { speed: 0.07, reach: 0.05,  swirl: { at: [0.39, 0.33], size: 0.2,  turns: 1.75 } },
  { speed: 0.06, reach: 0.04,  swirl: { at: [0.80, 0.24], size: 0.14, turns: 1.5 } },
  { speed: 0.05, reach: 0.03,  swirl: { at: [0.79, 0.53], size: 0.08, turns: 1.25 } },
  { speed: 0.06, reach: 0.045, path: [[0, 0.5], [0.15, 0.55], [0.32, 0.6], [0.48, 0.56], [0.6, 0.47], [0.68, 0.42]] },
];
// THE BIRD is a painting whose doodle said which part is which: a body, a left wing, a right wing. Each wing swings
// about its own shoulder, the tip a little after the root. (The first bird painting had two heads; see the notes.)
const boatLayers = (PAINTINGS, bird, sky = { density: 2.5, slide: -0.008 }) => ({ wide: 2.4, layers: [
  { id: 'sky',       label: 'the sky',          painting: PAINTINGS.sky,       depth: 1.4,   size: 1.35, ...sky },
  { id: 'clouds',    label: 'the clouds',       painting: PAINTINGS.clouds,    depth: 0.9,   size: 1.1,  at: [0, -0.42], density: 1.4, slide: -0.02 },
  { id: 'bird_far',  label: 'a bird, far',      painting: bird,      depth: 0.7,   size: 0.13, at: [-0.5, -0.5],  density: 4, slide: 0.05, swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.45, pace: 0.8, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.45, pace: 0.8, lag: 0.25 }] },
  { id: 'bird_mid',  label: 'a bird',           painting: bird,      depth: 0.3,   size: 0.18, at: [0.6, -0.25],  density: 4, slide: 0.08, swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.45, pace: 0.7, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.45, pace: 0.7, lag: 0.25 }] },
  { id: 'wave_far',  label: 'the far wave',     painting: PAINTINGS.wave_far,  depth: 0.25,  size: 1.3,  at: [0, 0.36], density: 1.1, arrows: alongWave(0.05, 1) },
  { id: 'boat',      label: 'the boat',         painting: PAINTINGS.boat,      depth: 0,     size: 0.8,  at: [0, -0.06], density: 4, swing: { about: [0.5, 0.82], angle: 0.05, pace: 0.16 } },
  { id: 'wave_mid',  label: 'the middle wave',  painting: PAINTINGS.wave_mid,  depth: -0.3,  size: 1.3,  at: [0, 0.6], density: 1.1, arrows: alongWave(0.07, -1) },
  { id: 'bird_near', label: 'a bird, near',     painting: bird,      depth: -0.5,  size: 0.24, at: [-0.1, -0.68], density: 4, slide: 0.12, swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.45, pace: 0.6, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.45, pace: 0.6, lag: 0.25 }] },
  { id: 'wave_near', label: 'the near wave',    painting: PAINTINGS.wave_near, depth: -0.65, size: 1.3,  at: [0, 0.84], density: 1.1, arrows: alongWave(0.1, 1) },
] });
const BOAT_LAYERS = boatLayers(PAINTINGS, BIRDS.flat);                       // flat, as in a children's picture book
const BOAT_LAYERS_STARRY = typeof PAINTINGS_STARRY !== 'undefined' ? boatLayers(PAINTINGS_STARRY, BIRDS.starry, { density: 1.1, depth: 0.9, arrows: SWIRLS }) : null;      // in a Starry Night manner: its sky fills its canvas, so it is less dense, and it swirls
