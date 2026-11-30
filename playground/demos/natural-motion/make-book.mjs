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
// A CHANGE OF SCENE IS A WIND: ALL THE PAINT THAT LEAVES RIDES ITS STREAMS, IN FULL SIGHT. Craig, 29 November, 11:27
// at night, of this page held to the ledger's rules for fading (paint dimmed to four tenths, held still a second,
// and only what was near used again): "still no bueno. not at all like the wind we created. Far from it. See for
// yourself". Seen: on the shapes page (../described-shapes, "swirl": "this is honestly the best one") the whole
// picture becomes long streams of paint, every dot in sight all the way. Here hardly anything travelled. So:
//   shows 1, rests 0      paint is seen all the way, and sets out at once
//   reuses 1, reach 0     all the paint that can be is used again, however far
//   drift 1               what has no place rides the same streams, a page's width or so, and thins out as it goes
//   onward 0              it joins its stream from where it is (sent straight on the way it was heading, the sea's
//                         paint was straws pointing every way, and no stream)
//   alike 1               what only goes leaves as what only comes arrives, played backwards
// (The page lays over these: each dot takes six tenths of the change, "in step"; a stroke in flight reaches back a
// fifth of a second and is up to sixteen widths long, so that a stream is long strokes and not short marks.)
const WIND = { duration: 4.2, keeps: 1, alike: 1, shows: 1, rests: 0, reuses: 1, reach: 0, drift: 1, onward: 0 };
const book = {
  title: 'The boat and the gull',
  // THE WAYS FROM ONE SCENE TO THE NEXT: ONE WIND, AND THE STREAMS IT GOES BY. Craig, 22 November: "The animations
  // should be relatively consistent between all effects. The only thing that really should change is how these
  // strokes are grouped together. And maybe ... what their path might be". So every way here is WIND, above, and says
  // only its river. (29 November: "I liked swirl and wind".)
  changes: {
    'any wind': { ...WIND, river: 'chance' },
    straight: { ...WIND, river: 'straight', keeps: 0 },
    burst: { ...WIND, river: 'burst' },
    swirl: { ...WIND, river: 'swirl' },
    whirl: { ...WIND, river: 'whirl', whirl: { turns: 1 } },
    ...Object.fromEntries(Object.entries(RIVERS_TO_TRY).map(([name, river]) => [name, { ...WIND, river }]))
  },
  change: 'swirl',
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
