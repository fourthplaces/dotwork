// TO THE OCEAN: a boat goes down a river to the sea, seen from the side and from the front, and a gull goes with it.
//
// Craig, 22 November: "Can we have the boat change directions? ... Can we make it change so that it's fronting face
// towards me? It would be lovely to be able to see this boat floating down a river with different angles, for example,
// and the seagull following. And then it reaches the ocean somehow with waves. If we can make it into the story of
// trying to reach the ocean. With mountains and trees going by. This would be kind of a fun story."
//
// THE WORDS ARE A STAND-IN, written by Claude so that the pictures and the pacing can be tried. They are not the book's
// words. The author writes those.
//
// It is written as beats (see spread.js for what a beat is). What is tried here that the first spread did not:
//   a thing seen from other sides       the boat is one boat seen from sixteen sides (cast.js)
//   two of the cast together            the gull keeps with the boat, beat by beat
//   the land going by                   from one beat to the next the mountain and the trees are further along: they are
//                                       the same things (the same ids), somewhere else, so they are carried there
//   arriving                            the valley becomes the sea: the river is a wave, the meadow another, the
//                                       mountain the far one
const RIVER = (() => {
  // ("on": what the boat stands on. On the river it is as far off as the river is where the boat is; "depth" is then not used.)
  // HOW SHE IS SEEN FOLLOWS THE WAY SHE IS GOING. The boat is one boat seen from sixteen sides (cast.js), and a beat says
  // where her bow points, in degrees: 0 to the left, 90 toward us, 180 to the right, 270 away.
  // The river runs toward us, down the page. So coming down it her bow is toward us (90), a little to one side or the
  // other as the river bends. Where we go alongside her and the land goes by, her bow is to the right (180), and she
  // stays where she is on the page.
  //   (First she was shown from the side while she came down the page, and went at right angles to the way she pointed.
  //    Craig, 22 November: "the boat is still moving sideways down the river". Then from three quarters on, whose hull
  //    still lies across the page: "Still sideways".)
  // ("on": what she stands on. On the river she is as far off as the river is where she is.)
  // ("round": ways her bow points on the way to this one. She comes round through those views as she goes.)
  const boat = (bow, x, y, size, on, round) => ({ ...CAST.as(CAST.boat, CAST.viewAt(bow), x, y, size, 0), ...(on ? { on } : {}), ...(round ? { through: round.map(CAST.viewAt) } : {}) });
  const gull = (version, x, y, size, depth, faces) => CAST.as(CAST.her, version, x, y, size, depth, faces);
  const made = (scene, { without = [], ids = {}, change = {}, add = [] }) => ({ ...scene, layers: [
    ...scene.layers.filter(l => !without.includes(l.id)).map(l => ({ ...l, ...(change[l.id] || {}), id: ids[l.id] || l.id, entity: l.id })), ...add] });
  // THE VALLEY, with the land a little further along each time ("by": how far the near things have gone by, to the left;
  // the far ones go by less, as they do from a boat). What is in the next beat too, further along, is taken there by the game.
  const valley = (by, cast) => { const land = landScene(['wind']), moved = {};
    for (const [id, share] of [['mountain', 0.25], ['tree_far_a', 0.45], ['tree_far_b', 0.45], ['tree_mid', 0.8], ['tree_near', 1], ['hill_far', 0.5], ['hill_mid', 0.5], ['hill_near', 0.7]]) {
      const l = land.layers.find(l => l.id === id); if (l) moved[id] = { at: [l.at[0] - by * share, l.at[1]] }; }
    return made(land, { without: ['bird_far'], change: moved, add: cast }); };
  // THE SEA takes the valley's ids: a wave is the river, another the meadow, the far one the mountain, and the clouds a tree.
  const SEA = { wave_mid: 'river', wave_near: 'meadow', wave_far: 'mountain', clouds: 'tree_mid' };
  const sea = cast => made(BOAT_LAYERS_STARRY, { without: ['boat', 'bird_far', 'bird_mid', 'bird_near'], ids: SEA, add: cast });
  // (Coming toward us she is never shown from dead ahead, nor from 112: in both she is a thin stripe, her sails edge on.
  //  From 68, 45 and 135 her pointed bow and her open sails are both seen.)
  return { title: 'To the ocean', beats: [
    // PAGE ONE: far up the river. She comes down it toward us.
    { page: 1, by: 'rising', line: 'A small boat set out where the river was still young.',
      scene: valley(0, [boat(68, 0.1, 0.3, 0.12, 'river'), gull('gliding', 0.0, 0.14, 0.06, 0.4)]) },
    { page: 1, by: 'ribbons', line: 'The river turned, and she turned with it.',                                 // nearer, and the bend is the other way: her bow swings across
      scene: { ...valley(0, [boat(135, 0.0, 0.5, 0.26, 'river', [90, 112]), gull('gliding', 0.22, 0.2, 0.09, 0.1)]), takes: 3 } },      // (a trial, 22 November: she comes round, over three seconds)
    // PAGE TWO: we go alongside her. She stays where she is on the page, and the land goes by.
    { page: 2, by: 'ribbons', line: 'The mountains went by,',
      scene: valley(0.4, [boat(180, 0.0, 0.52, 0.3, 'river'), gull('skimming', 0.34, 0.22, 0.1, -0.1, 'right')]) },
    { page: 2, by: 'ribbons', line: 'and then the trees.',
      scene: valley(1.2, [boat(180, 0.0, 0.52, 0.3, 'river'), gull('skimming', 0.4, 0.18, 0.1, -0.1, 'right')]) },
    // PAGE THREE: she comes on again, and the gull goes ahead.
    { page: 3, by: 'ribbons', line: 'Every bend looked like the last one.',
      scene: valley(1.6, [boat(68, 0.03, 0.66, 0.36, 'river'), gull('gliding', 0.36, 0.2, 0.1, -0.1)]) },
    { page: 3, by: 'rising', line: 'So the gull flew on ahead to see.',                                           // the gull, small and far off up the valley; the boat nearest of all
      scene: valley(2.0, [boat(45, 0.04, 0.74, 0.42, 'river'), gull('climbing', 0.5, -0.5, 0.06, 0.8, 'right')]) },
    // PAGE FOUR: the sea. (A bleed: the valley becomes the sea.)
    { page: 4, by: 'ribbons', line: 'And then the banks fell away.',
      scene: sea([boat(135, 0, -0.02, 0.62), gull('gliding', 0.5, -0.42, 0.1, -0.1)]) },
    { page: 4, by: 'swirl', line: 'The ocean had been coming to meet her the whole time.',                       // the boat as she was painted, on the waves; the gull comes back to her mast
      scene: sea([boat(180, 0, -0.06, 0.9), gull('perched', 0.02, -0.56, 0.075, -0.1)]) },
  ] };
})();
if (typeof module !== 'undefined') module.exports = RIVER;

// THE BOAT ALONE, turning. Craig, 22 November: "Do the sailboat in isolation." One beat for each side she is seen from,
// all the way round, with nothing else in the picture. For looking at each view, and at how she goes from one to the next.
const BOAT_ALONE = { title: 'The boat alone', beats: CAST.views.map(bow => ({ page: 1 + Math.floor(bow / 90), by: 'ribbons',
  line: 'Her bow ' + (bow === 0 ? 'to the left' : bow === 90 ? 'toward us' : bow === 180 ? 'to the right' : bow === 270 ? 'away from us' : 'at ' + bow + ' degrees') + '.',
  scene: { wide: 2.4, layers: [CAST.as(CAST.boat, CAST.viewAt(bow), 0, -0.05, 0.9, 0)] } })) };
