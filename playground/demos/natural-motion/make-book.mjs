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

const book = {
  title: 'The boat and the gull',
  changes: { page: { ...gull.changes.page, duration: 3.5, shows: 0.5 } },
  change: 'page',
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
