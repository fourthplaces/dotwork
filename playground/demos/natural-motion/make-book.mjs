// THE BOOK OF THE BOAT AND THE GULL, written out: node make-book.mjs (in this folder). It writes book.json.
//
// Craig, 29 November: "I just want something to feel more natural, and I think the tweening kind of doesn't feel as
// natural as I would like. This even goes for animations for things like the boat, things like the seagull, all
// motions actually."
//
// Everything here is the gull's book as it is said there (../book/the-gull.json): its night sea, its boat and its
// bird, with nothing changed. THE PAGE lays the forces over it (index.html, "natural"): so the book as it was and
// the book with forces can be looked at side by side.
import fs from 'node:fs';
const gull = JSON.parse(fs.readFileSync(new URL('../book/the-gull.json', import.meta.url), 'utf8'));

const { sky, clouds, wave_far, wave_mid, wave_near, boat, her } = gull.entities,
  // (the night sea, as the gull's book holds it where the boat is near: but for whose paint it was given)
  sea = Object.fromEntries(
    ['sky', 'clouds', 'wave_far', 'wave_mid', 'wave_near'].map(name => {
      const { paintFrom, ...placed } = gull.scenes[8].holds[name];
      return [name, placed];
    })
  ),
  only = (entity, forms) => ({ ...entity, forms: Object.fromEntries(forms.map(form => [form, entity.forms[form]])) });

// THE ENGINE'S OTHER RIVERS, by what the page calls each (river-kinds.js says what each is).
const RIVERS_TO_TRY = {
  winding: 'wind', wandering: 'wander', loops: 'loops', 'two streams': 'two', 'two windings': 'windings',
  'three streams': 'three', 'many rivers': 'many', 'each its own way': 'own', 'through the middle': 'middle'
};
// A CHANGE OF SCENE, BY THE RULES CRAIG GAVE FOR ONE (the ledger's numbers):
//   alike, shows, rests   5.18: paint that leaves goes out of sight where it is, and comes up where it lands; never
//                         both plainly seen and on its way. 6.7 "Arriving would mirror the decay element ... One
//                         function. Mirrored." 5.11, his settled pace: a change of 6 seconds, six tenths lost to
//                         sight ("I still want to see the windy, shadowy shapes"), one second to leave
//   reach, reuses         5.2 "a particle can only go so far": paint is used again only by a place within a fifth
//                         of the page, the nearest first. The rest goes, and the rest of the new comes (6.12: with
//                         none used again it is his plainest change, "go and come"; 6.13 "Winds are essential")
//   onward, drift         6.2 "The direction of where the strokes are headed should remain persistent through all
//                         transitions"; and what only goes drifts a little way, and no farther
//   no paces              6.8 "Every leaving and every arriving in change takes the same time." 5.5 "all the colors
//                         kind of come in at the same time"
// (What is the same in both scenes is not touched, 6.1, and nothing overshoots, 6.4: those are the engine's.)
const RULES = { duration: 6, keeps: 1, alike: 1, shows: 0.4, rests: 1, reuses: 1, reach: 0.2, drift: 0.08,
  onward: 0.12 };
const book = {
  title: 'The boat and the gull',
  // THE WAYS FROM ONE SCENE TO THE NEXT: ONE SET OF RULES, AND A WIND TO PICK. Craig, 29 November, of every way tried
  // here before: "None of these are landing. I think we had some formulas defined for the engine. Basic rules about
  // how particles should behave". They are his, of 21 to 24 November (docs/particle-ledger.md, sections 5 to 7), and
  // RULES, above, is those. And 7.3: "The animations should be relatively consistent between all effects. The only
  // thing that really should change is how these strokes are grouped together. And maybe ... what their path might
  // be". So every way here is the same rules, and says only its river.
  changes: {
    'any wind': { ...RULES, river: 'chance' },
    straight: { ...RULES, river: 'straight', keeps: 0 },
    burst: { ...RULES, river: 'burst' },
    swirl: { ...RULES, river: 'swirl' },
    whirl: { ...RULES, river: 'whirl', whirl: { turns: 1 } },
    ...Object.fromEntries(Object.entries(RIVERS_TO_TRY).map(([name, river]) => [name, { ...RULES, river }]))
  },
  change: 'any wind',
  paintings: Object.fromEntries(['starry', 'boat', 'bird', 'bird_side'].map(group => [group, gull.paintings[group]])),
  entities: {
    sky: only(sky, ['starry_sky_3']),
    clouds,
    wave_far,
    wave_mid,
    wave_near,
    boat: { ...only(boat, ['v135', 'v180']), paint: { ...boat.paint, as: 'v135' } },
    her: only(her, ['lifting', 'gliding', 'skimming', 'climbing'])
  },
  scenes: [
    { name: 'boat', holds: { ...sea, boat: { as: 'v135', at: [0, -0.008], size: 0.62 } } },
    { name: 'boat, near', holds: { ...sea, boat: { as: 'v180', at: [0, -0.025], size: 0.9 } } },
    { name: 'gull, lifting', holds: { sky: sea.sky, clouds: sea.clouds, her: { as: 'lifting', at: [0, -0.05], size: 0.7 } } },
    { name: 'gull, gliding', holds: { sky: sea.sky, clouds: sea.clouds, her: { as: 'gliding', at: [0, -0.05], size: 0.8 } } },
    { name: 'gull, skimming', holds: { ...sea, her: { as: 'skimming', at: [0, -0.02], size: 0.7 } } },
    { name: 'both', holds: { ...sea, boat: { as: 'v135', at: [-0.08, 0.02], size: 0.55 },
        // (she is far off here, and so stands farther back than the boat: the painter may fade what is far)
        her: { as: 'gliding', at: [0.22, -0.2], size: 0.26, depth: 0.25 } } }
  ]
};
fs.writeFileSync(new URL('book.json', import.meta.url), JSON.stringify(book, null, 1));
console.log('written: book.json (' + book.scenes.length + ' scenes)');
