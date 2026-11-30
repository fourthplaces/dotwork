// WHAT IS SHOWN: the fourth owner.
//   node --test packages/particle-engine/test/show.test.mjs
//
// Craig's record names four owners (docs/particle-ledger.md, 2.1): the drawing, the dots moving,
// the scene that holds them, and the story's timing. The engine was built with three. What is
// shown, and when, lived in the script of a page; pages, tests and measuring scripts each wrote it
// out by hand, seven times, and the copies differed (docs/particle-clean.md, T1 to T14).
// Written before the layer.
//   "This whole thing should be pretty much functional ... There should be like global state, no
//    hidden state within functions."                          so: what was tapped, and nothing else
//   "I should be able to define at any point where the frames stand so I can basically sort of
//    like animate back in time or forward in time."           so: asked about any tick, either way
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  bookOf,
  dotsFor,
  dotsAt,
  madeBefore,
  PLAIN,
  createShow,
  rateFrom,
  ticksDue,
  RIVERS,
  dots
} from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
// (a page turn by itself is the show's inner part: taken from its own file)
import { pageTurn } from '../src/turn.js';
import { sameChance, allTheStroke } from './shared.mjs';

const written = await readInNode(),
  RATE = 60,
  book = bookOf(written, { rate: RATE, budget: 4000 }),
  // (what a page turn must be told that is the book's)
  ofBook = { rate: RATE, comes: book.comes };
// (the page turn Craig judged by eye: the gull book's own manner, laid over a plain turn)
const JUDGED = { ...PLAIN, ...written.book.changes.page };
const showOf = (more = {}) => createShow(book, { page: 7, random: sameChance(5), ...more });
// (a stroke is told in seconds: so many ticks of this book's, and how many ticks a show's is)
const secondsOf = ticks => ticks / RATE,
  ticksOf = show => Math.round(show.settings.stroke * RATE);

// Craig's rule for a change, held for a stroke too: what takes time is said in seconds. Measured
// before this was so: a stroke of 12 ticks was exactly twice as long on a screen of 60 pictures a
// second as on one of 120 (docs/particle-foundation.md, Fix 2).
test('how long a stroke is, is told in seconds: on a screen of 60 pictures a second and on one of 120, the same stroke looks back over the same time, and is as long', () => {
  const longOn = rate => {
    const onScreen = bookOf(written, { rate, budget: 4000 }),
      show = createShow(onScreen, { page: 8, random: sameChance(5), stroke: 0.2 });
    assert.equal(show.settings.stroke, 0.2, 'it says its stroke in seconds');
    // (three seconds in, at rest)
    const s = show.at(3 * rate);
    assert.equal(allTheStroke(s).some > 100, true, 'dots are moving');
    // (and a change is let go so many seconds after its window: its stroke, or the book's own
    // longest brush if that is more)
    const turn = show.tap(9, 4 * rate),
      ends = 4 * rate + turn.change.lasts,
      back = Math.round(Math.max(0.2, onScreen.brushMost) * rate);
    assert.ok(show.turning(ends + back - 1) === turn);
    assert.ok(show.turning(ends + back) === null);
    return allTheStroke(s).long;
  };
  const slow = longOn(60),
    fast = longOn(120);
  const said = 'all the stroke: ' + slow + ' at 60, ' + fast + ' at 120';
  assert.ok(Math.abs(slow - fast) < 0.02 * fast, said);
  assert.throws(() => showOf({ tail: 12 }), /tail/, 'it is not told in ticks');
  const settled = showOf().settings.stroke;
  assert.equal(settled, 0.1, 'told nothing: a tenth of a second, as Craig judged it');
});
test('before anything is tapped, the page it was made on is shown: at any tick, the dots of that scene', () => {
  const show = showOf();
  assert.equal(show.shown(0), book.picture(7));
  assert.equal(show.shown(900), book.picture(7));
  assert.equal(show.page(900), 7);
  assert.equal(show.turning(900), null);
  const s = show.at(40),
    scene = book.picture(7).at(40);
  assert.equal(s.n, book.picture(7).n);
  assert.deepEqual(Array.from(s.now.x.subarray(0, 50)), Array.from(scene.x.subarray(0, 50)));
});

test('a tap shows a change from then on: from what was shown to the page asked for, for the window judged', () => {
  const show = showOf(),
    turn = show.tap(8, 100);
  assert.equal(turn.tick, 100);
  assert.equal(turn.page, 8);
  assert.equal(turn.change.from, book.picture(7));
  assert.equal(turn.change.to, book.picture(8));
  assert.equal(turn.change.lasts, JUDGED.duration * RATE, 'the duration is said in seconds');
  assert.ok(RIVERS.includes(turn.went), 'it says which kind of river it went by');
  assert.equal(show.shown(99), book.picture(7), 'the tick before the tap');
  assert.equal(show.shown(100), turn.change);
  assert.equal(show.turning(250), turn);
  assert.equal(show.page(100), 8);
  assert.equal(show.page(99), 7);
});

test('a change is let go when no stroke looks back into it, and not before: as far back as travelling paint reaches, or the book\'s own longest brush if that is more', () => {
  // (the book's own longest brush: a tenth of a second where nobody says, and more where the
  // book says more. A stroke shorter than it, and one longer, are both tried.)
  const own = Math.round(book.brushMost * RATE);
  assert.ok(own >= 6, 'the book\'s own paint has a brush of a tenth of a second or more');
  for (const stroke of [0, own - 1, own + 72]) {
    const show = showOf({ stroke: secondsOf(stroke) }),
      turn = show.tap(8, 100),
      ends = 100 + turn.change.lasts,
      tail = Math.max(stroke, own);
    // (told as two yeses, not as the things themselves: a no would write both things out)
    assert.ok(show.shown(ends - 1) === turn.change);
    const looks = 'a stroke of ' + stroke + ' still looks back';
    assert.ok(show.shown(ends + tail - 1) === turn.change, looks);
    assert.ok(show.shown(ends + tail) === book.picture(8), 'a stroke of ' + stroke);
    assert.equal(show.turning(ends + tail), null);
    assert.ok(show.last(ends + tail) === turn, 'the turn last made is still told');
  }
});

test('it is worked out from the tick and what was tapped: a tick back goes into the change again, and before the tap the scene left is shown', () => {
  const show = showOf(),
    turn = show.tap(8, 100),
    after = 100 + turn.change.lasts + ticksOf(show) + 30;
  assert.equal(show.shown(after), book.picture(8));
  assert.equal(show.shown(180), turn.change, 'back into the change');
  assert.equal(show.shown(60), book.picture(7), 'and back before it');
  assert.equal(show.shown(after), book.picture(8), 'and on again');
  const a = Array.from(show.at(180).now.x.subarray(0, 200));
  show.at(after);
  show.at(20);
  assert.deepEqual(Array.from(show.at(180).now.x.subarray(0, 200)), a, 'asked in any order');
});

test('tapped while a change is still going, the next sets out from that change, which goes on under it', () => {
  const show = showOf(),
    first = show.tap(8, 100),
    second = show.tap(9, 190);
  assert.equal(second.change.from, first.change);
  assert.equal(second.change.to, book.picture(9));
  assert.equal(show.shown(189), first.change);
  assert.equal(show.shown(190), second.change);
  assert.equal(show.page(190), 9);
});

test('tapped for the page it is already going to, nothing happens; it says its state by name; and the scenes do not go round', () => {
  const show = showOf();
  assert.equal(show.tap(7, 50), null);
  const turn = show.tap(8, 100);
  assert.equal(show.tap(8, 130), null);
  assert.equal(show.last(130), turn);
  assert.equal(show.state(99), book.names[7]);
  assert.equal(show.state(100), book.names[8]);
  // (what comes after the last scene is for whoever taps to say: a book of pages says the first)
  assert.throws(() => showOf({ page: book.count - 1 }).tap(book.count, 10), /has no scene 12/);
  assert.throws(() => showOf({ page: 0 }).tap(-1, 10), /has no scene -1/);
});

test('stepped back and tapped there, what was tapped after that tick is gone', () => {
  const show = showOf(),
    first = show.tap(8, 100);
  show.tap(9, 400);
  const again = show.tap(10, 200);
  assert.equal(again.change.from, first.change);
  assert.equal(show.shown(450), again.change, 'the turn made at 400 is no longer shown');
  assert.equal(show.page(450), 10);
  assert.equal(show.last(150), first, 'the turn made at 100 still is');
  assert.equal(show.taps, 2);
});

test('every tap is kept, and it is all that is kept: stepped back any distance, it shows what was shown then, dot for dot', () => {
  const show = showOf({ duration: 1, stroke: 0 });
  let tick = 0;
  const turns = [],
    seen = [];
  for (const page of [8, 9, 10, 11, 0, 1]) {
    turns.push(show.tap(page, (tick += 200)));
    seen.push(Array.from(show.at(tick + 20).now.x.subarray(0, 300)));
  }
  assert.equal(show.taps, 6);
  assert.equal(show.shown(100), book.picture(7), 'before the first tap: the page it was made on');
  assert.equal(show.page(100), 7);
  assert.equal(show.page(450), 9);
  assert.equal(show.shown(390), book.picture(8));
  turns.forEach((turn, n) => {
    const at = 200 * (n + 1) + 20;
    assert.equal(show.last(at), turn, 'the turn made then is the turn told');
    assert.deepEqual(Array.from(show.at(at).now.x.subarray(0, 300)), seen[n], 'tap ' + n);
  });
  // (the changes themselves are not all held: one let go is made again, the same, when asked)
  assert.ok(show.kept <= 3, 'it holds ' + show.kept + ' changes');
});

test('a change let go is made again as it was: by its own chance, as it was told then, and from the change it set out from', () => {
  const show = showOf({ duration: 3 }),
    first = show.tap(8, 100),
    second = show.tap(9, 160);
  show.set('duration', 1);
  const mid = Array.from(show.at(200).now.x.subarray(0, 300)),
    made = second.change;
  let tick = 1000;
  for (const page of [10, 11, 0, 1, 2]) show.tap(page, (tick += 400));
  show.at(tick + 500);
  assert.notEqual(second.change, made, 'the second change was let go, and is made again');
  assert.equal(second.change.lasts, made.lasts, 'as long as it was told then');
  assert.equal(second.change.from, first.change, 'from the change it set out from');
  assert.deepEqual(Array.from(show.at(200).now.x.subarray(0, 300)), mid);
});

test('every tap is another chance, from the source it was given: the same source is the same show, dot for dot', () => {
  const play = seed => {
    const show = showOf({ random: sameChance(seed) }),
      a = show.tap(8, 100),
      b = show.tap(9, 500);
    /* (half way through the first turn: every dot, those that go by the river among them) */
    return { a, b, x: Array.from(show.at(250).now.x) };
  };
  const one = play(5),
    same = play(5),
    other = play(6);
  assert.deepEqual(one.x, same.x);
  assert.notDeepEqual(one.x, other.x);
  assert.equal(one.a.went, same.a.went);
  /* (and from one tap to the next it is another chance) */
  assert.notEqual(one.a.chance, one.b.chance);
});

test('a kind of river may be chosen; left to chance, it is one of them; and a page that says its own goes by that: the nearest said', () => {
  // (pages of the book that say no river for the move to them, and one that says one; from 0)
  const scenes = written.book.scenes,
    says = n => scenes[n].change && scenes[n].change.river,
    none = scenes.map((_, n) => n).filter(n => n > 0 && !says(n)),
    own = scenes.findIndex((_, n) => says(n)),
    kind = RIVERS.find(one => one.id !== says(own)),
    show = showOf({ river: kind.id });
  assert.ok(none.length >= 2 && own > 0);
  assert.equal(show.tap(none[0], 100).went, kind);
  assert.equal(show.tap(none[1], 600).went, kind);
  assert.equal(show.tap(own, 1200).went.id, says(own), 'the page says its own');
  assert.throws(() => showOf({ river: 'no such river' }), /river/);
  // (and left to chance: told none, each turn goes by one of them)
  const left = showOf();
  for (const [to, tick] of [[none[0], 100], [none[1], 900], [none[0], 1700]])
    assert.ok(RIVERS.includes(left.tap(to, tick).went));
});

test('with a long stroke or a short one, no stroke is lost when the change is shown in place of the scene, nor the scene in place of the change', () => {
  for (const tail of [12, 40, 120, 500]) {
    const show = showOf({ stroke: secondsOf(tail), duration: 2 }),
      tap = 700,
      // (how far back the show keeps: this stroke, or the book's own longest brush if more)
      kept = Math.max(tail, Math.round(book.brushMost * RATE));
    let was = null,
      swaps = 0;
    for (let tick = tap - tail - 12; tick <= tap + 2 * RATE + kept + 2; tick++) {
      if (tick === tap) show.tap(8, tick);
      const before = was && was.thing,
        thing = show.shown(tick),
        all = allTheStroke(show.at(tick)).long;
      if (before && thing !== before) {
        swaps++;
        assert.ok(
          Math.abs(all - was.all) < 0.012 * was.all + 0.05,
          'a stroke of ' + tail + ': all the stroke went from ' + was.all + ' to ' + all
        );
      }
      was = { thing, all };
    }
    assert.equal(swaps, 2, 'a stroke of ' + tail + ': what is shown changed ' + swaps + ' times');
  }
});

// A PAGE TURN AS CRAIG JUDGED IT. The numbers he judged were in a page's sliders, twice; the
// engine's own were others; and four hand-made copies disagreed. They were the engine's for a
// while, said once. Since 28 November they are the book's: a manner it names, "page" (ledger
// 11.68: how a change looks is said, and not built in). What takes time is said in seconds.
test('the page turn Craig judged is the book\'s own manner, said once: its window, how much of a dot is seen on its way, how it is paced; and a turn told nothing is plain', () => {
  assert.deepEqual(
    { ...JUDGED, ease: null },
    {
      duration: 5,
      ease: null,
      keeps: 1,
      // (28 November: "I want the flying particles to fade out more." It was a tenth.)
      shows: 0.04,
      // (28 November: everything arrives on the wind and leaves on it. By eye, to be judged.)
      drift: 0.3,
      paces: { least: 0.3, most: 0.7, far: 2.2, uneven: 0.3, gusts: 0.5 },
      air: null,
      onward: 0,
      reuses: 1,
      alike: 0,
      gathered: 0,
      apart: 0,
      reach: 0,
      rests: null,
      whirl: null,
      river: 'chance'
    }
  );
  assert.deepEqual(book.ownChange, written.book.changes.page);
  assert.deepEqual({ ...PLAIN, ease: null }, {
    ...{ duration: 2, ease: null, keeps: 1, shows: 1, drift: 0, paces: null, air: null },
    ...{ onward: 0, reuses: 1, alike: 0, reach: 0, rests: null, whirl: null, river: 'chance' },
    ...{ gathered: 0, apart: 0 }
  });
  const plain = pageTurn(book.picture(7), book.picture(8), { ...ofBook, chance: 3 }, 30);
  assert.equal(plain.change.lasts, 120, 'two seconds, and every dot the whole of it');
  const turn = pageTurn(book.picture(7), book.picture(8), {
    ...JUDGED,
    ...ofBook,
    rate: 120,
    random: sameChance(3)
  }, 30);
  assert.equal(turn.change.lasts, 600, 'five seconds, at 120 ticks a second');
  assert.equal(turn.change.began, 30);
  assert.ok(turn.change.count.became > 100, 'paint goes by the river');
  const d = turn.change.at(330);
  let dim = 0,
    travels = 0;
  for (let i = 0; i < turn.change.n; i++)
    if (turn.change.kindOf(i) === 'became' && d.id[i] >= 0) {
      travels++;
      if (d.seen[i] < 0.5) dim++;
    }
  assert.ok(dim > 0.5 * travels, 'half way, only ' + dim + ' of ' + travels + ' are less seen');
});

test('a page turn may be told otherwise, by name; a name it has not is refused', () => {
  const turn = pageTurn(book.picture(7), book.picture(8), {
    ...ofBook,
    duration: 2,
    shows: 1,
    random: sameChance(3)
  }, 0);
  assert.equal(turn.change.lasts, 120);
  assert.throws(
    () => pageTurn(book.picture(7), book.picture(8), { ...ofBook, speed: 2 }, 0),
    /speed/
  );
  assert.throws(() => pageTurn(book.picture(7), book.picture(8), { comes: 0.5 }, 0), /rate/);
});

test('a page turn told its chance needs no other source of it: the same number, the same river and the same dots to the same places', () => {
  const turnBy = (chance, more = {}) =>
      pageTurn(book.picture(7), book.picture(8), { ...ofBook, chance, ...more }, 0),
    one = turnBy(41),
    again = turnBy(41),
    other = turnBy(42);
  assert.equal(one.chance, 41);
  assert.equal(one.went, again.went);
  assert.deepEqual([...one.change.toRow], [...again.change.toRow]);
  assert.notDeepEqual([...one.change.toRow], [...other.change.toRow]);
  const kinds = new Set();
  for (let chance = 1; chance < 60; chance++) kinds.add(turnBy(chance).went.id);
  assert.ok(kinds.size > 6, 'by chance, only ' + kinds.size + ' kinds of river in 59 turns');
  assert.throws(
    () => turnBy(41, { random: sameChance(1) }),
    /chance/,
    'told both, which is it to be?'
  );
});

test('a show told its chance makes every turn by it: two shows of one book, told one chance, turn alike; told its chance and a source of it, it is refused', () => {
  const turnOf = chance => showOf({ random: undefined, chance }).tap(8, 100),
    one = turnOf(41),
    again = turnOf(41);
  assert.equal(one.chance, 41);
  assert.equal(one.went, again.went);
  assert.deepEqual([...one.change.toRow], [...again.change.toRow]);
  assert.notDeepEqual([...one.change.toRow], [...turnOf(42).change.toRow]);
  assert.throws(() => showOf({ chance: 41 }).tap(8, 100), /not both/);
});

test('a show is told who works its strokes out, and asks that one: what it gives at a tick is their answer, and how long a stroke is, is theirs to keep', () => {
  const askedOf = [],
    // (strokes of another kind: they keep a stroke's length as the even number at or under it,
    // and answer with what they were asked)
    others = told => {
      const even = ticks => Math.round(ticks) - (Math.round(ticks) % 2);
      let tail = even(told.tail);
      return {
        get tail() {
          return tail;
        },
        set(name, ticks) {
          assert.equal(name, 'tail');
          tail = even(ticks);
        },
        at(thing, tick) {
          askedOf.push(thing);
          return { thing, tick, by: 'the others' };
        },
        letGo() {
          askedOf.push('let go');
        }
      };
    },
    show = showOf({ strokes: others, stroke: secondsOf(13) });
  // (what it was told is the stroke of paint that travels, in whole ticks; how far back is kept
  // is its strokes' own, and it asks them)
  assert.equal(ticksOf(show), 13);
  const given = show.at(5);
  assert.equal(given.by, 'the others');
  assert.equal(given.thing, show.shown(5));
  show.set('stroke', secondsOf(31));
  assert.equal(ticksOf(show), 31);
  // (and a change is let go a stroke's length after its window, by their length)
  const turn = show.tap(8, 100),
    ends = 100 + turn.change.lasts;
  assert.equal(show.turning(ends + 29), turn);
  assert.equal(show.turning(ends + 30), null);
  assert.equal(showOf().at(5).now.n, book.picture(7).n, 'told none, they are the engine\'s own');
  // (a show that is done with gives back what its strokes keep: theirs to do, and it asks them)
  show.letGo();
  assert.equal(askedOf.pop(), 'let go');
  const own = showOf();
  own.at(5);
  own.letGo();
  assert.equal(own.at(5).now.n, book.picture(7).n, 'and may be asked again after');
});

test('a river needs paint to gather: between two scenes of a few dots each, every way is straight, and nothing fails', () => {
  const few = n => {
    const d = dots(n);
    d.seen.fill(1);
    for (let i = 0; i < n; i++) d.x[i] = i * 0.1;
    return {
      n,
      at: () => d,
      home: Int32Array.from({ length: n }, (_, i) => 9000 + n * 100 + i),
      place: new Int32Array(n),
      entity: Int32Array.from({ length: n }, (_, i) => 9500 + n * 100 + i)
    };
  };
  for (const [a, b] of [
    [0, 5],
    [3, 3],
    [11, 40]
  ]) {
    const turn = pageTurn(few(a), few(b), { ...ofBook, random: sameChance(1) }, 0);
    assert.equal(turn.change.river, null, a + ' and ' + b + ' dots');
    turn.change.at(100);
  }
});

test('what it was told may be turned while it plays, by name: the stroke, and the ease of the change now going; the rest is heard at the next tap', () => {
  const show = showOf(),
    turn = show.tap(8, 100);
  assert.throws(() => show.set('speed', 2), /speed/);
  show.set('stroke', secondsOf(40));
  assert.equal(ticksOf(show), 40);
  assert.equal(show.shown(100 + turn.change.lasts + 39), turn.change, 'the longer stroke is heard');
  show.set('stroke', secondsOf(12.6));
  const whole = 'a stroke is a whole number of ticks, and it says so';
  assert.equal(show.settings.stroke, secondsOf(13), whole);
  const told = turn.change.retold;
  show.set('ease', [0, 0, 1, 1]);
  assert.notEqual(turn.change.retold, told, 'the change now going is retold');
  assert.deepEqual(turn.change.ease, [0, 0, 1, 1]);
  show.set('duration', 1);
  assert.equal(show.tap(9, 2000).change.lasts, RATE, 'the next turn is by the new window');
});

// THE BOOK IS THE BOOK'S. A show reads its book and changes nothing of it: its rate, and how long
// a dot takes to come and go, are the book's to say. (As first built, a show set the book's
// "comes" when it was made, so two shows of one book overwrote each other; and a show could be
// told a rate other than its book's.)
test('a show changes nothing of its book: two shows of one book do not touch each other, and neither can be told what is the book\'s', () => {
  const was = book.comes,
    one = showOf(),
    two = showOf({ duration: 2 });
  assert.equal(book.comes, was);
  assert.throws(() => showOf({ rate: 120 }), /rate/);
  assert.throws(() => showOf({ comes: 2 }), /comes/);
  assert.throws(() => one.set('comes', 2), /comes/);
  assert.equal(one.tap(8, 10).change.lasts, 5 * RATE);
  assert.equal(two.tap(8, 10).change.lasts, 2 * RATE);
  assert.equal(one.settings.duration, 5);
  assert.equal(book.comes, was);
});
test('a show is made on a page the book has; and a page turn is told only what a page turn has', () => {
  assert.throws(() => showOf({ page: 99 }), /page 99/);
  assert.throws(() => showOf({ page: -1 }), /page -1/);
  assert.throws(
    () => pageTurn(book.picture(7), book.picture(8), { ...ofBook, tail: 40 }, 0),
    /tail/,
    'how long a stroke is, is not a page turn\'s'
  );
  assert.throws(() => pageTurn(book.picture(7), book.picture(8), { rate: RATE }, 0), /comes/);
});

// HOW MANY DOTS A BOOK HAS. One number says it; the rest follows. (On the page, a budget asked
// for without its amount stopped the page with an error.)
test('how many dots a book has is one number, and how thickly each thing is painted follows from it; a screen has its share by its size', () => {
  assert.deepEqual(dotsFor(48000), { budget: 48000, amount: 2.5, full: 1 });
  assert.deepEqual(dotsFor(24000), { budget: 24000, amount: 1.25, full: 0.5 });
  assert.equal(dotsAt(2.4 * 495, 1.8 * 495), 48000);
  assert.equal(dotsAt(4000, 3000), 48000, 'never more than all');
  assert.equal(dotsAt(240, 180), Math.round(48000 * 0.3), 'never under three tenths');
  assert.equal(dotsAt(1.2 * 495, 5000), 24000);
  assert.throws(() => bookOf(written, { rate: 60, budget: 9000, amount: 1 }), /amount/);
  for (const budget of [3000, 6000, 20000])
    assert.ok(bookOf(written, { rate: 60, budget: budget }).picture(7).n > 0, budget + ' dots');
});

// A cold reader found it (docs/particle-architecture.md, section 9): tapped three times, stepped
// back to before the two turns a show keeps, and tapped there, the new turn set out from the page
// the show was made on, at rest: not from the change that was showing.
test('stepped back past several turns, and tapped there: the new turn sets out from what was showing then, and says the page that was shown', () => {
  const show = showOf({ page: 0 });
  show.tap(1, 100);
  show.tap(2, 150);
  show.tap(3, 200);
  const was = show.shown(120),
    pageThen = show.page(120);
  assert.ok(was.made.lasts, 'a change was showing at tick 120');
  const turn = show.tap(5, 120);
  assert.equal(turn.change.from, was, 'it sets out from what was showing');
  assert.equal(turn.left, pageThen, 'and says the page that was shown');
  assert.equal(show.shown(119), was, 'and a tick before it, that is still what is shown');
  assert.equal(show.page(119), pageThen);
});

test('every scene may be made before the first is shown: one page at a time, saying how far it has come', async () => {
  const fresh = bookOf(written, { rate: RATE, budget: 3000 }),
    said = [];
  await madeBefore(fresh, (n, all) => said.push(n + ' of ' + all));
  assert.deepEqual(
    said,
    Array.from({ length: fresh.count }, (_, n) => n + 1 + ' of ' + fresh.count)
  );
  // (and each is made, in order: asked for, and asked about its first tick)
  const asked = [],
    three = { count: 3, picture: n => ({ at: tick => asked.push([n, tick]) }) };
  await madeBefore(three);
  assert.deepEqual(asked, [
    [0, 0],
    [1, 0],
    [2, 0]
  ]);
  // (and whoever else works the dots out is told each picture too, after it is made: the
  // graphics card, which would otherwise make a scene at the first tap to its page)
  const told = [];
  await madeBefore(three, () => {}, picture => told.push(picture.at(7)));
  assert.equal(told.length, 3, 'each picture is handed to whoever else works it out');
  assert.equal(asked.length, 9, 'after it was made');
});

// WHAT A TICK IS: one picture of this screen. THE PICTURE KEEPS TIME WITH THE WORLD: when the
// screen cannot draw every tick, the ticks not drawn are passed over.
test('a screen\'s rate is the usual one nearest to how often it drew; and the ticks due since the last picture are at least one and at most eight', () => {
  const every = ms => Array.from({ length: 24 }, (_, k) => 1000 + k * ms);
  assert.equal(rateFrom(every(1000 / 60)), 60);
  assert.equal(rateFrom(every(8.4)), 120);
  assert.equal(rateFrom(every(7)), 144);
  // (a page just opened draws late: its first few pictures are left out)
  const late = [0, 40, 80, 120, 160, 176.7, 193.3, 210, 226.7];
  assert.equal(rateFrom(late), 60, 'the first few pictures were counted');
  const hiccup = every(1000 / 60);
  hiccup[12] += 40;
  for (let k = 13; k < 24; k++) hiccup[k] += 40;
  assert.equal(rateFrom(hiccup), 60, 'one late picture does not change it');
  assert.equal(ticksDue(120, 8.3), 1);
  assert.equal(ticksDue(120, 16.7), 2);
  assert.equal(ticksDue(120, 0.5), 1);
  assert.equal(ticksDue(120, 5000), 8);
});
