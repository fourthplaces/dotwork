// A SPREAD WITH BEATS: one character who goes all the way through, things that bleed into other things, and more than
// one moment on a page.
//
// Craig, 21 November: "Let's do another real spread of the book. Let's have characters run through the book too and see
// how different elements can bleed into one another, how there might be specific beats within a scene, how there might
// be specific beats within a character. I'm going to throw the whole kitchen sink at it and see what we got."
// Asked three things first, he chose: stand-in words; the characters already painted; and a tap for each beat.
//
// THE WORDS ARE A STAND-IN, written by Claude so that the pictures and the pacing can be tried. They are not the book's
// words. The author writes those.
//
// WHAT A BEAT IS. A page used to be one picture, changed only by turning it. A BEAT is one moment of a page: a line of
// words, and the scene as it stands at that moment. Going from a beat to the next is the same thing as turning a page,
// only smaller: the next scene is shown, what keeps its id stays (and goes to its new place if it has one), and the rest
// lets go and is reused. So nothing new was needed in the engine for a beat. What is new is only in how the book is
// written down: as beats, and not as pages.
//
// THREE KINDS OF BEAT are tried here:
//   in a scene       something comes into it or goes out of it (the leaves begin to fall; the fireflies come out)
//   in a character   the same bird, as another version of herself (perched, lifting, gliding, skimming), somewhere else
//   a bleed          one thing becomes another, because the next scene gives another thing its id (the tree's leaves
//                    become the valley's trees and its mountain; the river becomes a wave)
// Every layer is an entity. One that is in the next beat too (the same id) is taken from where it is to where that beat
// has it, with its paint; if it is another picture there, its paint goes to its new spots inside it. Paint that changes
// entity, comes, or goes, journeys by the beat's wind ("by").
const SPREAD = (() => {
  // THE BIRD is one of the cast (cast.js): one entity, with versions. A beat says which she is shown as, and where.
  const bird = (x, y, size, depth, version, faces) => CAST.as(CAST.her, version, x, y, size, depth, faces);
  // A scene with some of its layers left out, some given other ids, some changed, and others added.
  const made = (scene, { without = [], ids = {}, change = {}, add = [] }) => ({ ...scene, layers: [
    ...scene.layers.filter(l => !without.includes(l.id)).map(l => ({ ...l, ...(change[l.id] || {}), id: ids[l.id] || l.id, entity: l.id })), ...add] });
  const LEAVES = ['leaf_1', 'leaf_2', 'leaf_3', 'leaf_4', 'leaf_5'], BIRDS_OF_THE_SEA = ['bird_far', 'bird_mid', 'bird_near'];
  // THE BLEEDS, said once. The valley takes the tree's ids: its two near trees are the tree's side leaves, its mountain
  // the tree's crown, its meadow the tree's ground. The sea takes the valley's: a wave is the river, another the ground,
  // the far one the mountain, and the clouds the trees.
  const VALLEY = { tree_mid: 'maple_left', tree_near: 'maple_right', mountain: 'maple_top', meadow: 'ground' };
  const SEA = { wave_mid: 'river', wave_near: 'ground', wave_far: 'maple_top', clouds: 'maple_left' };
  const valley = (emergent, her) => made(landScene(emergent), { without: ['bird_far'], ids: VALLEY, add: [her] });
  return { beats: [
    // PAGE ONE: the tree.
    { page: 1, by: 'ribbons', line: 'A bird sat in the last tree to keep its leaves.',
      scene: made(MAPLE_LAYERS, { without: LEAVES, add: [bird(0.44, -0.3, 0.09, -0.55, 'perched')] }) },
    { page: 1, by: 'ribbons', line: 'The wind asked for them, one at a time.',                                  // in the scene: the leaves begin to fall
      scene: made(MAPLE_LAYERS, { add: [bird(0.44, -0.3, 0.09, -0.55, 'perched')] }) },
    { page: 1, by: 'rising', line: 'When the tree had given enough, she let go too.',                           // in the character: she lifts
      scene: made(MAPLE_LAYERS, { add: [bird(0.1, -0.72, 0.12, -0.6, 'climbing', 'left')] }) },      // she goes up and to the left: seen from the side, facing left
    // PAGE TWO: the valley. (A bleed: the tree becomes the valley.)
    { page: 2, by: 'rising', line: 'Below her, what had fallen was already a field.',
      scene: valley(['wind'], bird(-0.42, -0.5, 0.12, 0.1, 'skimming', 'left')) },      // still going left
    { page: 2, by: 'ribbons', line: 'She came down to where the evening was lighting its lamps.',               // in the scene: the fireflies; in her: she comes low
      scene: valley(['wind', 'fireflies', 'twinkle'], bird(0.12, 0.12, 0.13, -0.3, 'skimming', 'right')) },      // SHE TURNS: now she goes right. The scene is the same, so the turn can be watched
    // PAGE THREE: the sea. (A bleed: the river becomes a wave.)
    { page: 3, by: 'ribbons', line: 'The river she followed opened, and a boat was waiting where it opened.',
      scene: made(BOAT_LAYERS_STARRY, { without: BIRDS_OF_THE_SEA, ids: SEA, change: { boat: { painted: 'left', faces: 'right' } }, add: [bird(0.6, -0.34, 0.11, -0.2, 'skimming', 'right')] }) },
    { page: 3, by: 'ribbons', line: 'She folded her wings on its mast.',                                        // in the character: she lands
      scene: made(BOAT_LAYERS_STARRY, { without: BIRDS_OF_THE_SEA, ids: SEA, change: { boat: { painted: 'left', faces: 'right' } }, add: [bird(0.0, -0.5, 0.075, -0.1, 'perched')] }) },
    { page: 3, by: 'swirl', line: 'And the water carried them both.',                                            // two characters, moving as one
      scene: made(BOAT_LAYERS_STARRY, { without: BIRDS_OF_THE_SEA, ids: SEA, change: { boat: { painted: 'left', faces: 'right', at: [0.62, -0.02], size: 0.5, depth: 0.2 } }, add: [bird(0.62, -0.3, 0.05, 0.14, 'perched')] }) },
  ] };
})();
if (typeof module !== 'undefined') module.exports = SPREAD;
