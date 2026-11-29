// THE STAGE'S CLOCK.   node --test packages/particle-game/test/clock.test.mjs
// See "THE CLOCK" in src/stage.js. Two rules:
//   1. The picture keeps time with the world: as many seconds go by in it as have gone by.
//   2. Time spent on work that is not a picture (showing a scene, making one) is not counted. The picture pauses for
//      it, and does not then leap to catch up: not in the next picture, and not in the one after.
// WHAT FOLLOWS FROM THEM, and is held here: all the time that went by, but for the work, is in the picture; and no
// picture is given more than went by, free of work, since the one before. That may be more than one picture's time (a
// tap late in a picture's time, then work: the time before the tap went by too), and never the work itself.
//   (Claude had it that no picture after a tap was given more than a picture and a quarter. Astra, 22 November: a tap
//    15.8 thousandths after a picture, then 35 of work, and the next is given 31.7 at 60 a second. The rules give that,
//    rightly: the first claim was not the rules'.)
// Craig, 22 November, of a tap: "janky", "still flashing". A tap held the picture still and the next picture took
// three steps at once. Claude's first putting right set the clock back by a sixtieth of a second at the next picture;
// Astra, reviewing, measured the leap one picture later (steps of 16.7, 66.7, 33.3, 16.7 thousandths after a tap of
// 45), since the moment a picture is stamped with may already be old when it is drawn. This holds the rule itself, with
// a clock that is told the time: a film stepped evenly cannot show a freeze, and nothing else was testing it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const box = { console, Math }; box.window = box; vm.createContext(box);
vm.runInContext(fs.readFileSync(path.join(here, '..', 'src', 'stage.js'), 'utf8') + '\n;window.__ = { createClock };', box);
const { createClock } = box.__;

const RATES = [30, 60, 120], near = (a, b, by = 1e-6) => Math.abs(a - b) <= by;
// Pictures at these moments (thousandths of a second): what each was given, in seconds.
const run = (clock, stamps) => stamps.map(now => clock.tick(now).dt);
const sum = list => list.reduce((a, b) => a + b, 0);

for (const rate of RATES) {
  const every = 1000 / rate;

  test(`at ${rate} pictures a second it keeps time with the world`, () => {
    const clock = createClock(), stamps = Array.from({ length: 200 }, (_, n) => 5000 + n * every), given = run(clock, stamps);
    assert.equal(given[0], 0, 'the first picture has nothing before it');
    for (const dt of given.slice(1)) assert.ok(near(dt * 1000, every), `a picture was given ${dt * 1000}, not ${every}`);
    assert.ok(near(sum(given) * 1000, 199 * every, 1e-4));
  });

  // A scene is shown between two pictures: "held" thousandths in which nothing is drawn. The next picture comes at
  // the first moment for one after that. "aged": it is stamped with the moment it was due, though, which is long past.
  for (const held of [20, 45, 80, 138]) for (const aged of [false, true]) for (const late of [0.1, 0.95]) {
    test(`at ${rate}, a scene shown in ${held}, ${late} of the way to the next picture${aged ? ', which is stamped with an old moment' : ''}: no leap after`, () => {
      const clock = createClock(), before = Array.from({ length: 10 }, (_, n) => n * every), tap = before[9] + late * every;
      run(clock, before); clock.out(held);
      const next = Math.ceil((tap + held) / every) * every, after = Array.from({ length: 8 }, (_, n) => next + n * every);
      if (aged) after.unshift(before[9] + every);
      const given = run(clock, after);
      // (no picture is given more than a picture's time and the time before the tap: never any of the work)
      for (const dt of given) assert.ok(dt * 1000 <= every * (1 + late) + 1e-6, `a picture after the tap was given ${(dt * 1000).toFixed(1)} thousandths: ${given.map(d => (d * 1000).toFixed(1))}`);
      // ... and all the time that went by, but for the showing, is in the picture
      assert.ok(near(sum(given) * 1000, after[after.length - 1] - before[9] - held, 1e-4), `${sum(given) * 1000} went by in the picture`);
    });
  }

  // The engine shows a scene by itself, inside a step (a boat's turn): the stage learns of it only after that picture.
  test(`at ${rate}, a scene shown inside a step (49 thousandths): no leap after`, () => {
    const clock = createClock(), before = Array.from({ length: 10 }, (_, n) => n * every); run(clock, before); clock.out(49);
    const next = Math.ceil((before[9] + 49) / every) * every, given = run(clock, Array.from({ length: 8 }, (_, n) => next + n * every));
    for (const dt of given) assert.ok(dt * 1000 <= every * 1.25 + 1e-6, `given ${given.map(d => (d * 1000).toFixed(1))}`);
  });
}

test('work measured by the clock itself is taken out the same way', () => {
  let time = 0; const clock = createClock(() => time); clock.tick(0); clock.tick(16);
  assert.equal(clock.apart(() => { time += 80; return 'done'; }), 'done');
  assert.ok(near(clock.tick(112).dt, 0.016));
});

test('a picture that is only slow is still followed by steps to catch up, none longer than a thirtieth of a second', () => {
  const clock = createClock(); clock.tick(0);
  const slow = clock.tick(90); assert.ok(near(slow.dt, 0.09)); assert.equal(slow.steps, 3); assert.ok(slow.dt / slow.steps <= 0.034);
  const stopped = clock.tick(5090); assert.ok(near(stopped.dt, 0.1), 'never more than a tenth of a second, whatever went by');
});

test('a picture in which no time went by takes no step', () => {
  const clock = createClock(); clock.tick(0); clock.tick(16); clock.out(40);
  assert.deepEqual({ ...clock.tick(32) }, { dt: 0, steps: 0 });
});

// (Astra, 22 November: a scene shown and made BEFORE the first picture, as every page does, was owed by the pictures
//  after: 80 thousandths of work held the picture still for its first 80.)
test('work done before the first picture is not owed by the pictures after it', () => { const clock = createClock(); clock.out(80);
  assert.equal(clock.tick(1000).dt, 0); assert.ok(near(clock.tick(1016).dt, 0.016), 'the second picture was held back'); });
