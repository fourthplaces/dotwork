// WHAT A STROKE LOSES WHEN WHAT IS SHOWN CHANGES: at the tap (the scene, then the change from it)
// and when the change is let go (then the scene it came to).
// Stands behind docs/particle-coming-and-going.md, section 20 ("After", its first three rows),
// and docs/particle-clean.md, section 7.
//
//   node measure/swap.mjs
//
// For each length of stroke: all the stroke there is on the tick before and on the tick of each
// change in what is shown, and how many strokes are longer than a hundredth. Nothing should be
// lost.
import { engine, bookOf, sameChance, allTheStroke } from './shared.mjs';

const RATE = 60,
  book = bookOf(RATE, 12000),
  tap = 700;
console.log('page 8 to page 9, ' + RATE + ' ticks a second, the turn as judged\n');
for (const tail of [12, 40, 120, 500]) {
  const show = engine.createShow(book, { page: 7, tail, random: sameChance() }),
    last = tap + engine.JUDGED.window * RATE + tail + 2;
  let was = null;
  for (let tick = tap - tail - 20; tick <= last; tick++) {
    if (tick === tap) show.tap(8, tick);
    const thing = show.shown(tick),
      is = { thing, ...allTheStroke(show.at(tick)) };
    const when = tick === tap ? 'at the tap' : 'let go';
    if (was && thing !== was.thing)
      console.log(
        ('a stroke of ' + tail + ' ticks, ' + when + ':').padEnd(36) +
          ('all the stroke ' + was.long.toFixed(1) + ' -> ' + is.long.toFixed(1)).padEnd(38) +
          ('strokes ' + was.some + ' -> ' + is.some).padEnd(26) +
          ((100 * (is.long - was.long)) / was.long).toFixed(1) +
          ' in a hundred'
      );
    was = is;
  }
}
