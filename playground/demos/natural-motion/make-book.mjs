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
const book = {
  title: 'The boat and the gull',
  // THE WAYS FROM ONE SCENE TO THE NEXT, as the shapes page has them (../described-shapes/make-book.mjs): the wind is
  // the gull's book's own; then a morph, a burst, a swirl and a whirl; then the engine's other rivers. The page picks
  // one ("change", below, is the book's). Craig, 29 November: "we have a number of effects we worked on, would be
  // lovely to see how they work".
  changes: {
    // (seen all the way, as the others are: paint is solid, standing or flying)
    wind: { ...gull.changes.page, duration: 3.5, shows: 1 },
    morph: { duration: 2.4, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
      paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 } },
    burst: { duration: 3.6, river: 'burst', keeps: 1, shows: 1, drift: 0.35,
      paces: { least: 0.75, most: 0.97, far: 3, uneven: 0.3, gusts: 0 } },
    swirl: { duration: 4.2, river: 'swirl', keeps: 1, shows: 1, drift: 0.3,
      paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 } },
    whirl: { duration: 4.6, river: 'whirl', whirl: { turns: 1 }, shows: 1, drift: 0.3,
      paces: { least: 0.6, most: 0.9, far: 3, uneven: 0.25, gusts: 0.15 } },
    ...Object.fromEntries(Object.entries(RIVERS_TO_TRY).map(([name, river]) => [name, { duration: 4.2, river, keeps: 1,
      shows: 1, drift: 0.3, paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 } }]))
  },
  change: 'wind',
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
