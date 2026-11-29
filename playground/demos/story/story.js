// ONE SPREAD OF A BOOK, END TO END: three pages, a character who goes from page to page, and things that become other things.
//
// THE WORDS ARE LEFT OUT: only the pictures and the way between them.
//
// THE PICTURES are the three scenes already painted in layers (demos/layers), put in an order that makes a journey: a
// valley with a river, the sea, the stars. Nothing was painted for this. What makes it a story is only THE IDS:
//   - "flock_1" to "flock_5" are five small birds, on every page. So they are the same five birds, and at each turn
//     each flies to where the next page has it. (First there was one large gull. Craig: "way too big"; and then:
//     "if we have multiple birds moving from scene to scene, that can be sort of like a consistent motif.")
//   - "sky" is the sky on pages one and two and the field of stars on page three.
//   - "water" is the river, then the middle wave, then the great galaxy: the water she follows becomes the stars.
//   - "ground" is the meadow, then the near wave. "far" is the mountain, then the far wave, then the far galaxy.
// Whatever keeps its id keeps its particles (Stay, rule 4). Everything else lets go and is reused.
//
// EACH PAGE SAYS THE WIND IT COMES BY ("by", the id of a wind in particle-game/winds.js): the valley by the rising wind,
// the sea by the ribbons, the stars by a swirl. (Of the five winds the library keeps.) Craig, 21 November, asked whether the book should
// name a wind for each turn of the page: "Yes, wire the book". Which wind suits which page is Claude's first guess,
// and is one word to change.
const STORY = (() => {
  // A scene with some of its layers given other ids, some left out, and the flock put in. "where" is, for each of the five
  // birds, [x, y, size, depth]. Each bird beats at its own pace, a little out of step with the others.
  const page = (scene, ids, without, where) => ({ ...scene, layers: [
    ...scene.layers.filter(l => !without.includes(l.id)).map(l => ({ ...l, id: ids[l.id] || l.id, entity: l.id })),
    ...where.map(([x, y, size, depth], n) => { const pace = 0.5 + 0.07 * n, phase = n * 0.23;
      return { id: 'flock_' + (n + 1), label: 'a bird', painting: BIRDS.starry, density: 4, size, at: [x, y], depth, arc: true, takes: 2.6,
        swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.5, pace, phase, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.5, pace, phase, lag: 0.25 }] }; }) ] });
  return { pages: [
    { by: 'rising', words: ['·'],
      scene: page(landScene(['twinkle', 'mist', 'fireflies', 'wind']), { river: 'water', meadow: 'ground', mountain: 'far' }, ['bird_far'],
        [[-0.45, -0.5, 0.15, -0.3], [-0.12, -0.62, 0.12, 0.1], [0.22, -0.45, 0.1, 0.4], [-0.72, -0.28, 0.11, 0.2], [0.5, -0.66, 0.09, 0.6]]) },
    { by: 'ribbons', words: ['·'],
      scene: page(BOAT_LAYERS_STARRY, { wave_mid: 'water', wave_near: 'ground', wave_far: 'far' }, ['bird_far', 'bird_mid', 'bird_near'],
        [[0.62, -0.5, 0.16, -0.3], [0.86, -0.36, 0.13, 0], [0.4, -0.66, 0.12, 0.2], [1.0, -0.6, 0.1, 0.4], [0.72, -0.72, 0.09, 0.6]]) },
    { by: 'swirl', words: ['·'],
      scene: page(GALAXY_LAYERS, { galaxy: 'water', stars: 'sky', galaxy_far: 'far' }, [],
        [[0.3, -0.52, 0.12, 0.2], [0.55, -0.62, 0.1, 0.4], [0.08, -0.66, 0.09, 0.5], [0.76, -0.5, 0.08, 0.7], [0.42, -0.74, 0.07, 0.9]]) },
  ] };
})();
if (typeof module !== 'undefined') module.exports = STORY;
