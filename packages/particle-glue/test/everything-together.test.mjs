// EVERYTHING TOGETHER: the bar every step of the work is held to.
//   node --test packages/particle-glue/test/everything-together.test.mjs
//
// Craig, 28 November: "I want to make sure that as we animate, we can jump between pages, we can
// jump between words, the transitions work, the wind effects work, everything works."
//
// So: the whole gull book, with its winds, its swings and its runs all going, and the gull's
// story on one page over it (with its cues that go to a whole state, and those that set one
// thing otherwise). The reading jumps to words and the show is tapped to pages, by
// chance, many times, most of them while a change is still going. And all the while:
//   1  EVERY DOT IS A NUMBER             at every tick, whatever was asked
//   2  NO DOT THAT IS SEEN JUMPS         from one tick to the next, through every change
//   3  THE STAGE ENDS WHERE THE READING IS   the state that stands at the last word, dot for dot
//                                        as a show that had only ever shown that state
//   4  ITS MOTIONS NEVER STOPPED         that state is still moving, as it would have been
//   5  ANY TICK MAY BE ASKED AGAIN       back through the whole of it, in any order: the same dots
// By three different chances. A step that breaks any of these is not done.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { bookOf, createShow, PROPS } from '../../particle-engine/src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { readStory, createReading } from '../src/index.js';

const written = await readInNode(),
  told = JSON.parse(
    await readFile(new URL('../../../playground/demos/one-page/story.json', import.meta.url), 'utf8')
  ),
  RATE = 60,
  story = readStory(told),
  // (the story sets two differences on the way: the show is told each as the reading comes to
  // it, and nothing of the story is put in the book)
  book = bookOf(written, { rate: RATE, budget: 3000 });
// (chance that is the same every time: so a failure can be had again)
const chanceFrom = seed => () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;
// (the dots a show gives at a tick, the first so many of each prop: to hold against another time)
const some = (show, tick) => {
  const now = show.at(tick).now;
  return ['x', 'y', 'seen'].map(prop => Array.from(now[prop].subarray(0, 400)));
};

for (const seed of [3, 41, 977])
  test('pages and words jumped between by chance ' + seed + ', in the middle of changes, with every motion going', () => {
    const random = chanceFrom(seed),
      between = (least, most) => least + Math.floor(random() * (most - least + 1)),
      show = createShow(book, { page: book.named(story.opens), random: chanceFrom(seed + 1) }),
      reading = createReading(story, show, { names: book.names }),
      kept = [];
    let tick = 0,
      was = null,
      most = 0,
      changing = 0,
      state = story.opens;
    // WHAT IS SEEN AT A TICK, held against the tick before. While one thing is shown (a scene, or
    // a change), each dot is in a row of its own and keeps its name: so it is that dot that is
    // followed. AT A SEAM, where another thing begins to be shown (a tap; a change let go), the
    // rows are other rows: there, every dot plainly seen has a seen dot close by on the other
    // side of the seam, both ways. Nothing appears from nowhere, and nothing is gone.
    const plainly = (d, least) => {
      const out = [];
      for (let i = 0; i < d.id.length; i++)
        if (d.id[i] >= 0 && d.seen[i] * d.here[i] > least) out.push(d.x[i], d.y[i]);
      return out;
    };
    const farthestFrom = (these, those) => {
      let worst = 0;
      for (let i = 0; i < these.length; i += 2) {
        let near = Infinity;
        for (let j = 0; j < those.length && near > 1e-4; j += 2)
          near = Math.min(near, Math.hypot(these[i] - those[j], these[i + 1] - those[j + 1]));
        worst = Math.max(worst, near);
      }
      return worst;
    };
    let shownWas = null,
      dotsWas = null,
      seams = 0,
      mostAtSeam = 0;
    const look = () => {
      const shown = show.shown(tick),
        d = show.at(tick).now,
        now = new Map();
      for (let i = 0; i < d.id.length; i++) {
        if (d.id[i] < 0) continue;
        for (const prop of PROPS)
          if (!Number.isFinite(d[prop][i]))
            assert.fail('at tick ' + tick + ' a dot has no ' + prop + ': ' + d[prop][i]);
        if (d.seen[i] * d.here[i] > 0.2) now.set(i + ':' + d.id[i], [d.x[i], d.y[i]]);
      }
      if (shown === shownWas) {
        for (const [name, [x, y]] of now) {
          const before = was.get(name);
          if (before) most = Math.max(most, Math.hypot(x - before[0], y - before[1]));
        }
      } else if (shownWas) {
        seams++;
        mostAtSeam = Math.max(
          mostAtSeam,
          farthestFrom(plainly(d, 0.5), plainly(dotsWas, 0.2)),
          farthestFrom(plainly(dotsWas, 0.5), plainly(d, 0.2))
        );
      }
      was = now;
      shownWas = shown;
      // (a copy: what a show gives is its own rows, written over at the next tick)
      dotsWas = { id: d.id.slice(), x: d.x.slice(), y: d.y.slice(), seen: d.seen.slice(), here: d.here.slice() };
      if (random() < 0.02) kept.push([tick, some(show, tick)]);
    };
    for (let step = 0; step < 36; step++) {
      // (mostly soon, while the last change is still going; now and then after it has ended)
      for (let wait = random() < 0.75 ? between(4, 150) : between(300, 700); wait > 0; wait--) {
        tick++;
        look();
      }
      if (show.turning(tick)) changing++;
      const how = random();
      if (how < 0.5) state = reading.to(between(0, story.count), tick);
      else if (how < 0.8) show.tap((state = book.names[between(0, book.count - 1)]), tick);
      // (a page on, or a page back, as a page that is tapped does)
      else {
        const n = (book.named(state) + (random() < 0.5 ? 1 : book.count - 1)) % book.count;
        show.tap(n, tick);
        state = book.names[n];
      }
      assert.equal(show.state(tick), state, 'the show is going to ' + state);
    }
    assert.ok(changing > 12, 'asked in the middle of a change ' + changing + ' times of 36');
    // 2 (a dot in a page turn goes fast, but it goes: a jump is most of a page in one tick)
    assert.ok(most < 0.12, 'the most a seen dot moved in one tick: ' + most);
    assert.ok(seams > 36, seams + ' seams were crossed');
    assert.ok(mostAtSeam < 0.05, 'the farthest a dot was from any dot, across a seam: ' + mostAtSeam);
    console.log('  chance ' + seed + ': ' + most + ' in a tick; ' + mostAtSeam + ' across ' + seams + ' seams');
    // 3, 4: when the last change is over, it is that state and nothing else, and still moving
    for (let wait = 0; wait < 900; wait++) {
      tick++;
      if (wait % 9 === 0) look();
    }
    assert.equal(show.turning(tick), null);
    const alone = createShow(book, { page: book.named(state) });
    assert.deepEqual(some(show, tick), some(alone, tick), 'as if only ' + state + ' had been shown');
    assert.notDeepEqual(some(show, tick + 40)[0], some(show, tick)[0], 'and its motions go on');
    // 5: back through all of it, the latest first and then the earliest
    assert.ok(kept.length > 20, kept.length + ' ticks were kept to ask again');
    const again = [...kept].reverse().concat(kept.slice(0, 8));
    for (const [at, dots] of again) assert.deepEqual(some(show, at), dots, 'tick ' + at + ', asked again');
  });
