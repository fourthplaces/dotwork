// A BOOK'S PICTURES, AS A SHORT RECORD: for each page at some ticks, for each entity, how many rows
// it has and one number made of every dot of it (where it is, its colour, its size, how much is
// seen and here, and which dot it is). Two books with the same record have the same dots.
//   node packages/particle-engine/test/as-it-was.mjs      writes the record of the book as it is
import { PROPS } from '../src/index.js';
import { heldIn } from './shared.mjs';

const TICKS = [0, 137, 1000];
function recordOf(book) {
  const bits = new Uint32Array(1),
    asBits = new Float32Array(bits.buffer),
    pages = [];
  for (let page = 0; page < book.count; page++) {
    const picture = book.picture(page),
      entities = {};
    for (const tick of TICKS) {
      const d = picture.at(tick);
      for (const held of heldIn(picture)) {
        const first = held.first,
          one = (entities[held.entity] ||= { rows: 0, dots: TICKS.map(() => 2166136261) }),
          k = TICKS.indexOf(tick);
        if (k === 0) one.rows += held.points;
        let h = one.dots[k];
        for (let i = first; i < first + held.points; i++) {
          for (const prop of PROPS) {
            asBits[0] = d[prop][i];
            h = Math.imul(h ^ bits[0], 16777619);
          }
          h = Math.imul(h ^ d.id[i], 16777619);
        }
        one.dots[k] = h >>> 0;
      }
    }
    pages.push(entities);
  }
  return pages;
}

export { recordOf };

if (import.meta.url === 'file://' + process.argv[1]) {
  const { writeFileSync } = await import('node:fs'),
    { book } = await import('./the-book.mjs');
  writeFileSync(
    new URL('./the-book-as-it-was.json', import.meta.url),
    JSON.stringify(recordOf(book)) + '\n'
  );
  console.log('written');
}
