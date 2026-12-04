// WHAT THINGS COST TO WORK OUT: a tick of a page at rest, the making of a change, the tick of the
// tap, and a tick through the turn; each with the strokes, at several lengths of stroke.
// Stands behind docs/particle-coming-and-going.md, section 21 ("Speed"), and
// docs/particle-clean.md, section 7.
//
//   node --max-old-space-size=6000 measure/cost.mjs
//
// In node, loaded as a browser loads it: close to what a screen shows on the same machine. The
// book's page prints its own cost as it plays ("a tick takes ... ms to work out").
import { engine, bookOf, sameChance } from './shared.mjs';

const rate = 120,
  book = bookOf(rate),
  ms = () => performance.now(),
  middle = list => list.slice().sort((a, b) => a - b)[list.length >> 1],
  // (the turn from one page to another, set out at a tick: a show of its own makes it)
  turn = (from, to, tick, seed) =>
    engine.createShow(book, { page: from, random: sameChance(seed) }).tap(to, tick).change;

// Each layer by itself, on the turn from page 8 to page 9.
{
  const P = book.picture(7),
    // (a page is a thing made of things, each with a top layer of its own)
    tops = P.made.things.map(thing => thing.made.top),
    Q = book.picture(8),
    c = turn(7, 8, 2000, 9),
    timed = (what, ask) => {
      const times = [];
      for (let k = 0; k < 40; k++) {
        const t0 = ms();
        ask(2100 + k * 7);
        times.push(ms() - t0);
      }
      console.log((what + ':').padEnd(52) + middle(times).toFixed(1) + ' ms a tick');
    };
  console.log('page 8 to page 9, ' + P.n + ' and ' + Q.n + ' dots, each layer by itself\n');
  timed('the top layers, one page', t => tops.forEach(top => top.at(t / rate)));
  timed('a picture of it (the top layer and its dots)', t => P.at(t));
  timed('a change (two pictures, and the line between)', t => c.at(t));
}
// Making a change.
{
  console.log('');
  for (const [a, b] of [
    [7, 8],
    [0, 1],
    [3, 4]
  ]) {
    book.picture(a).at(700);
    book.picture(b).at(700);
    const times = [];
    for (let k = 0; k < 5; k++) {
      const t0 = ms();
      turn(a, b, 700, 9 + k);
      times.push(ms() - t0);
    }
    console.log(
      ('making the change, page ' + (a + 1) + ' to ' + (b + 1) + ':').padEnd(52) +
        middle(times).toFixed(0) +
        ' ms'
    );
  }
}
// As a page plays it: the show, with a stroke of some length.
console.log('');
for (const tail of [12, 120, 500]) {
  const show = engine.createShow(book, { page: 7, tail, random: sameChance(9) }),
    tap = 700,
    rest = [],
    after = [];
  let atTap = 0;
  for (let tick = tap - tail - 60; tick <= tap + 300; tick++) {
    if (tick === tap) show.tap(8, tick);
    const t0 = ms();
    show.at(tick);
    const took = ms() - t0;
    if (tick === tap) atTap = took;
    else if (tick > tap) after.push(took);
    else if (tick > tap - 40) rest.push(took);
  }
  console.log(
    ('with a stroke of ' + tail + ' ticks:').padEnd(28) +
      ('at rest ' + middle(rest).toFixed(1) + ' ms a tick;').padEnd(30) +
      ('the tick of the tap ' + atTap.toFixed(0) + ' ms;').padEnd(30) +
      'the 300 ticks after it ' +
      middle(after).toFixed(1) +
      ' ms a tick'
  );
}
