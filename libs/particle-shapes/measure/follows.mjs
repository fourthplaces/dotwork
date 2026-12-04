// HOW CLOSELY A STROKE FOLLOWS THE WAY ITS DOT CAME, through a page turn AS THE PAGE PLAYS IT: the
// strokes are asked about the scene until the tap, and about the change from then on.
// Stands behind docs/particle-coming-and-going.md, sections 16 and 21 (their tables).
//
//   node --max-old-space-size=6000 measure/follows.mjs
//
// (Section 16 was first measured with the strokes asked about the change all along. That is not
// how the page plays, and the number was wrong for what the page showed. This is the right way.)
//
// For each length of stroke, at moments through the turn: of the strokes of dots that travel, how
// many in a hundred are, somewhere along them, more than a dot's width (0.006) off where their
// dot really was at that moment.
import { engine, bookOf, sameChance } from './shared.mjs';

const rate = 120,
  TAP = 1200,
  FIRST = 60,
  WINDOW = engine.JUDGED.window * rate,
  book = bookOf(rate, 12000),
  // (the turn itself, to ask where each of its dots really was: a change says so of any tick)
  c = engine.createShow(book, { page: 7, random: sameChance() }).tap(8, TAP).change;

// What every dot really did, tick by tick. (A change says where its dots were before its tap too.)
const xs = [],
  ys = [],
  ids = [];
for (let t = FIRST; t <= TAP + WINDOW; t++) {
  const d = c.at(t);
  xs.push(Float32Array.from(d.x));
  ys.push(Float32Array.from(d.y));
  ids.push(Int32Array.from(d.id));
}
// Where a dot really was at a moment, which need not be a whole tick.
const reallyAt = (i, when) => {
  const lo = Math.floor(when),
    hi = Math.min(xs.length - 1, lo + 1),
    w = when - lo;
  return [xs[lo][i] + (xs[hi][i] - xs[lo][i]) * w, ys[lo][i] + (ys[hi][i] - ys[lo][i]) * w];
};
// How far a stroke is, at its worst, from where its dot really was: looked at every sixteenth.
function worstOf(s, i, k, tail) {
  const K = s.places;
  let worst = 0;
  for (let e = 1; e < 16; e++) {
    const part = e / 16,
      f = part * (K - 1),
      j = Math.min(K - 2, Math.floor(f)),
      u = f - j,
      o = (i * K + j) * 2,
      x = s.path[o] + (s.path[o + 2] - s.path[o]) * u,
      y = s.path[o + 1] + (s.path[o + 3] - s.path[o + 1]) * u,
      [tx, ty] = reallyAt(i, k - tail * (1 - part));
    worst = Math.max(worst, Math.hypot(x - tx, y - ty));
  }
  return worst;
}
// How far a dot really went in the time a stroke looks back.
function wentIn(i, k, tail) {
  let far = 0;
  for (let e = 1; e <= 16; e++) {
    const a = k - tail + Math.round((tail * (e - 1)) / 16),
      b = k - tail + Math.round((tail * e) / 16);
    far += Math.hypot(xs[b][i] - xs[a][i], ys[b][i] - ys[a][i]);
  }
  return far;
}

console.log('page 8 to page 9, ' + rate + ' ticks a second, a window of ' + WINDOW + ' ticks');
console.log('strokes off their dot\'s way, in a hundred, so many ticks after the tap:\n');
for (const tail of [12, 40, 120, 240, 500]) {
  // (the same turn again, shown as a page shows it, with a stroke of this length)
  const show = engine.createShow(book, { page: 7, tail, random: sameChance() }),
    row = [];
  show.tap(8, TAP);
  for (let t = TAP - tail - 80; t <= TAP + WINDOW; t++) {
    const s = show.at(t);
    if (t < TAP || (t - TAP) % 120 !== 90) continue;
    const k = t - FIRST;
    let off = 0,
      looked = 0;
    for (let i = 0; i < c.n; i += 3) {
      const travels = c.kindOf(i) === 'became' && ids[k][i] >= 0 && ids[k - tail][i] === ids[k][i];
      if (!travels || wentIn(i, k, tail) < 0.02) continue;
      looked++;
      if (worstOf(s, i, k, tail) > 0.006) off++;
    }
    row.push((t - TAP + ': ').padStart(6) + (looked ? ((100 * off) / looked).toFixed(0) : '-'));
  }
  console.log(('a stroke of ' + tail + ' ticks').padEnd(24) + row.join('  '));
}
