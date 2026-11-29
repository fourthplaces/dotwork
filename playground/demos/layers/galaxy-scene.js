// A spiral galaxy, as painted layers. Craig: "what about a galaxy now? Or the milky way? 3D this time with spirals."
// The galaxy is ONE painting, seen from straight above, on a layer that is TILTED IN SPACE and thick in the middle: a
// disc. Its two arrows are the doodle's own two arms, and its particles run along them toward the heart. A second, small
// galaxy far off is the same painting on another layer, tilted another way. Behind them, a field of stars.
const GALAXY_ARMS = [[[0.5458,0.4742],[0.5402,0.4516],[0.5283,0.431],[0.5106,0.4155],[0.4882,0.408],[0.4632,0.411],[0.4382,0.426],[0.4166,0.4534],[0.4017,0.4919],[0.3967,0.5386],[0.4041,0.5891],[0.4253,0.6374],[0.46,0.677],[0.5065,0.7012],[0.5607,0.7039],[0.6172,0.6807],[0.6691,0.63],[0.7088,0.553],[0.729,0.4548],[0.7234,0.3441],[0.688,0.233],[0.6216,0.1356],[0.5273,0.0671]],[[0.4542,0.5258],[0.4598,0.5484],[0.4717,0.569],[0.4894,0.5845],[0.5118,0.592],[0.5368,0.589],[0.5618,0.574],[0.5834,0.5466],[0.5983,0.5081],[0.6033,0.4614],[0.5959,0.4109],[0.5747,0.3626],[0.54,0.323],[0.4935,0.2988],[0.4393,0.2961],[0.3828,0.3193],[0.3309,0.37],[0.2912,0.447],[0.271,0.5452],[0.2766,0.6559],[0.312,0.767],[0.3784,0.8644],[0.4727,0.9329]]];      // the doodle's two arms, from the heart outward, in the painting's measure
const GALAXY_LAYERS = typeof PAINTINGS_GALAXY === 'undefined' ? null : { wide: 2.4, layers: [
  { id: 'stars',      label: 'the stars',        painting: PAINTINGS_GALAXY.stars,  depth: 2.2, size: 1.7, density: 0.35 },
  { id: 'galaxy_far', label: 'a far galaxy',     painting: PAINTINGS_GALAXY.galaxy, depth: 1.5, size: 0.28, at: [-0.85, -0.5], density: 1.2,
    tilted: { pitch: 0.7, yaw: -0.8 }, bulge: { size: 0.12, amount: 0.25 } },
  { id: 'galaxy',     label: 'the galaxy',       painting: PAINTINGS_GALAXY.galaxy, depth: 0,   size: 1.15, at: [0, 0.05], density: 1.3,
    tilted: { pitch: 0.72, yaw: 0.18 }, bulge: { size: 0.09, amount: 0.1 },
    // "speed" below 0 runs an arrow from its far end to its start: here, from the arm's tip in toward the heart.
    // "run": a stroke runs a third of the arm and starts again somewhere on it (a trial, 21 November; without it the arms' tips grew fat).
    arrows: GALAXY_ARMS.map(path => ({ path, speed: -0.06, reach: 0.075, run: 0.33 })) },
] };
