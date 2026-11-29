// A WHOLE BOOK, END TO END: twelve pages, four places, two of the cast, written down as PLAIN DATA.
//
// Craig, 22 November: "I'm thinking about a whole storybook demonstration to see this thing working end to end. Nothing
// rather complicated, sophisticated, just to really sort of like push the boundaries of this." Asked which story:
// "Anyone, just make something up." And what it is for, after: "making sure that the APIs fit for something like a
// visual editor ... Those doodles become sprites that have pictures taken from different angles. The sprites come in,
// and those can be crafted by an AI to tell a story and follow words."
//
// THE WORDS ARE A STAND-IN, written by Claude so that the pictures and the pacing can be tried. They are not the book's
// words. The author writes those.
//
// SO IT IS WRITTEN AS AN EDITOR OR AN AI WOULD WRITE IT: "BOOK_SAID" below is words and numbers only. No functions, no
// paintings, nothing that could not be typed into a form or sent as JSON. "bookFrom" reads it and makes the beats the
// page plays. Whatever the story needed that could NOT be said so is noted where it came up, marked "NOT DATA": that
// list is what stands between the engine as it is and an editor.
//
// WHAT IT TRIES THAT THE TWO STORIES BEFORE IT DID NOT:
//   four places in one book              a tree, a valley, the sea, the night sky; the paint of each becomes the next
//   a thing that leaves and comes back   the gull begins in the tree and ends in it; the tree is gone for nine pages
//   one of the cast going for good       the boat comes in on page five and is not in the last
//   every wind there is                  five, each used at least once
const BOOK_SAID = {
  title: 'Tree, valley and sea',
  // THE PLACES. "of": which painted place it is. "takes": whose paint each of its things takes when the story comes
  // here from somewhere else (its own name: the name of the thing whose paint it takes). "without": things of the
  // painted place this story leaves out. "goesBy": how far each thing goes by, for one unit the story has gone along.
  places: {
    tree: { of: 'maple' },
    valley: { of: 'land', lit: ['wind'], without: ['bird_far'],
      takes: { tree_mid: 'maple_left', tree_near: 'maple_right', mountain: 'maple_top', meadow: 'ground' },
      goesBy: { mountain: 0.25, tree_far_a: 0.45, tree_far_b: 0.45, tree_mid: 0.8, tree_near: 1, hill_far: 0.5, hill_mid: 0.5, hill_near: 0.7 } },
    sea: { of: 'sea', without: ['boat', 'bird_far', 'bird_mid', 'bird_near'],
      takes: { wave_mid: 'river', wave_near: 'ground', wave_far: 'maple_top', clouds: 'maple_left' } },
    night: { of: 'galaxy', takes: { stars: 'sky', galaxy: 'river', galaxy_far: 'ground' } },
  },
  // THE BEATS. One moment each: a line, the place, the wind the change comes by, and where each of the cast is.
  //   her:  { as: which she is shown as, at: [across, down], size, depth, faces }
  //   boat: { bow: the way her bow points in degrees (0 left, 90 toward us, 180 right), at, size,
  //           on: what she stands on, round: ways her bow points on the way to this one }
  //   leaves: 'held' or 'falling' (the tree's);  lit: what the valley has in it;  along: how far the story has gone
  //   takes: seconds the move takes
  beats: [
    { page: 1, by: 'rising', place: 'tree', leaves: 'held', line: '',
      her: { as: 'perched', at: [0.44, -0.3], size: 0.09, depth: -0.55 } },
    { page: 2, by: 'ribbons', place: 'tree', leaves: 'falling', line: '',
      her: { as: 'perched', at: [0.44, -0.3], size: 0.09, depth: -0.55 } },
    { page: 3, by: 'rising', place: 'tree', leaves: 'falling', line: '',
      her: { as: 'climbing', at: [0.1, -0.72], size: 0.12, depth: -0.6, faces: 'left' } },
    { page: 4, by: 'rising', place: 'valley', line: '',
      her: { as: 'skimming', at: [-0.42, -0.5], size: 0.12, depth: 0.1, faces: 'left' } },
    { page: 5, by: 'ribbons', place: 'valley', line: '',
      her: { as: 'gliding', at: [0.0, 0.14], size: 0.06, depth: 0.4 }, boat: { bow: 68, at: [0.1, 0.3], size: 0.12, on: 'river' } },
    { page: 6, by: 'ribbons', place: 'valley', takes: 3, line: '',
      her: { as: 'gliding', at: [0.22, 0.2], size: 0.09, depth: 0.1 }, boat: { bow: 135, at: [0.0, 0.5], size: 0.26, on: 'river', round: [90, 112] } },
    { page: 7, by: 'ribbons', place: 'valley', along: 0.4, line: '',
      her: { as: 'skimming', at: [0.34, 0.22], size: 0.1, depth: -0.1, faces: 'right' }, boat: { bow: 180, at: [0.0, 0.52], size: 0.3, on: 'river' } },
    { page: 8, by: 'one_stroke', place: 'valley', along: 1.2, lit: ['wind', 'fireflies', 'twinkle'], line: '',
      her: { as: 'skimming', at: [0.4, 0.18], size: 0.1, depth: -0.1, faces: 'right' }, boat: { bow: 180, at: [0.0, 0.52], size: 0.3, on: 'river' } },
    { page: 9, by: 'ribbons', place: 'sea', line: '',
      her: { as: 'gliding', at: [0.5, -0.42], size: 0.1, depth: -0.1 }, boat: { bow: 135, at: [0, -0.02], size: 0.62 } },
    { page: 10, by: 'swirl', place: 'sea', line: '',
      her: { as: 'perched', at: [0.02, -0.56], size: 0.075, depth: -0.1 }, boat: { bow: 180, at: [0, -0.06], size: 0.9 } },
    { page: 11, by: 'two_eddies', place: 'night', line: '',
      her: { as: 'perched', at: [0.01, 0.28], size: 0.033, depth: -0.05 }, boat: { bow: 180, at: [0, 0.5], size: 0.4 } },
    { page: 12, by: 'rising', place: 'tree', leaves: 'held', line: '',
      her: { as: 'perched', at: [0.44, -0.3], size: 0.09, depth: -0.55 } },
  ],
};

// READING IT. A beat becomes a scene: the painted place, with what the story leaves out left out, each thing under the
// name of whose paint it takes, the land as far along as the story has gone, and the cast where the beat has them.
//
// NOT DATA, 1: THE PAINTED PLACES. "of" names a place that is made in code (layers/maple-scene.js and its like: its
//   paintings, what runs along what line, what swings). A place cannot yet be said as data: it holds paintings, which
//   are rows of numbers known by which they are, and for the sea, lines worked out by a function.
// NOT DATA, 2: THE CAST. The gull and the boat are made in code too (cast.js): each a thing with its versions.
// NOT DATA, 3: WHAT A PLACE HAS IN IT ("lit", "leaves"). Each place has its own way of saying what is switched on: the
//   valley by a list of names, the tree by which of its layers are left out. There is not one way.
const bookFrom = said => {
  const PLACES = { maple: () => MAPLE_LAYERS, land: lit => landScene(lit || []), sea: () => BOAT_LAYERS_STARRY, galaxy: () => GALAXY_LAYERS };
  const LEAVES = ['leaf_1', 'leaf_2', 'leaf_3', 'leaf_4', 'leaf_5'];
  const beats = said.beats.map(b => { const place = said.places[b.place], painted = PLACES[place.of](b.lit || place.lit);
    const without = [...(place.without || []), ...(b.leaves === 'held' ? LEAVES : [])], takes = place.takes || {}, moved = {};
    if (b.along) for (const id in place.goesBy || {}) { const l = painted.layers.find(l => l.id === id); if (l) moved[id] = { at: [l.at[0] - b.along * place.goesBy[id], l.at[1]] }; }
    const cast = [];
    if (b.boat) cast.push({ ...CAST.as(CAST.boat, CAST.viewAt(b.boat.bow), b.boat.at[0], b.boat.at[1], b.boat.size, 0), ...(b.boat.on ? { on: b.boat.on } : {}), ...(b.boat.round ? { through: b.boat.round.map(CAST.viewAt) } : {}) });
    if (b.her) cast.push(CAST.as(CAST.her, b.her.as, b.her.at[0], b.her.at[1], b.her.size, b.her.depth, b.her.faces));
    // (Each thing of a place is its own entity, by the name the place has for it; "id" is whose paint it takes.)
    const layers = [...painted.layers.filter(l => !without.includes(l.id)).map(l => ({ ...l, ...(moved[l.id] || {}), id: takes[l.id] || l.id, entity: l.id })), ...cast];
    return { page: b.page, by: b.by, line: b.line, scene: { ...painted, layers, ...(b.takes ? { takes: b.takes } : {}) } }; });
  return { title: said.title, beats };
};
const BOOK = typeof CAST === 'undefined' || typeof MAPLE_LAYERS === 'undefined' ? null : bookFrom(BOOK_SAID);
if (typeof module !== 'undefined') module.exports = { BOOK_SAID, bookFrom, BOOK };
