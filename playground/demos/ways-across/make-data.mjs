// THE ART FOR "WAYS ACROSS", written out: node make-data.mjs (in this folder). It writes night-data.json.
// The book's own paintings (../layers, by way of ../natural-motion's packed page), cut down to what this page shows:
// for each dot where it is, its colour, which way a stroke lies there and how much room it has, and its part.
import fs from 'node:fs';
import vm from 'node:vm';
const book = JSON.parse(fs.readFileSync(new URL('../natural-motion/book.json', import.meta.url), 'utf8'));
const KEEP = { 'starry.sky': 9000, 'starry.clouds': 4000, 'starry.wave_far': 6000, 'starry.wave_mid': 6000,
  'starry.wave_near': 6000, 'boat.v135': 8000, 'boat.v180': 8000, 'bird.starry': 9000, 'bird_side.starry': 6000 };
const out = { paintings: {}, waves: {}, swirls: [], scenes: book.scenes };
for (const [group, { file, kept }] of Object.entries(book.paintings)) {
  const world = { window: {} };
  vm.runInNewContext(fs.readFileSync(new URL('../' + file, import.meta.url), 'utf8') + '\nkept = ' + kept + ';', world);
  for (const called in world.kept) {
    const name = group + '.' + called, n = KEEP[name];
    if (!n) continue;
    const p = world.kept[called], cut = row => (row ? Array.from(row).slice(0, n) : null);
    out.paintings[name] = { palette: p.palette, painted: p.painted, parts: p.parts || null,
      x: cut(p.x), y: cut(p.y), c: cut(p.c), w: cut(p.w), ra: cut(p.ra), rl: cut(p.rl), p: cut(p.p) };
  }
}
for (const name of ['wave_far', 'wave_mid', 'wave_near']) {
  const form = Object.values(book.entities[name].forms)[0];
  out.waves[name] = form.arrows.map(a => ({ speed: a.speed, path: a.path }));
}
out.swirls = Object.values(book.entities.sky.forms)[0].arrows;
fs.writeFileSync(new URL('night-data.json', import.meta.url), JSON.stringify(out) + '\n');
console.log(Object.entries(out.paintings).map(([k, v]) => k + ' ' + v.x.length).join(', '));
console.log(JSON.stringify(out.waves).slice(0, 300), JSON.stringify(out.swirls).slice(0, 700));
