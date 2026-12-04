// THE FORCES OF A CHANGE: an ease that is what a body does, and air that is stirred.
//   node --test packages/particle-shapes/test/forces.test.mjs
//
// Craig, 29 November: "keep the transitions we had and modify them with different knobs. My
// sense is that there's more of a force part of transitions that we can include ... A natural
// movement." "I just want something to feel more natural, and I think the tweening kind of
// doesn't feel as natural as I would like."
//
// Both are worked out from the tick and nothing else, as all of a change is: so any moment may
// still be asked for, in any order (src/ease.js, "carried"; src/change.js, "airOf").
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { change, riverBetween } from '../src/index.js';
import { whirledAt } from '../src/line.js';
import { easeOf } from '../src/ease.js';
import { PAGE } from '../src/page.js';
import { made, how, rows, cloud, boatHere } from './by-hand.mjs';
import { movedAt, seaAt, beatAt, turnAbout, TURNS_NOTHING } from '../src/standing.js';
import { readBook } from '../src/index.js';
import { JOINTS, bonesAt, bent } from '../src/shape-at.js';
import { flowKept, flown } from '../src/flows.js';
import { wayOf } from '../src/standing.js';
import { written } from './the-book.mjs';
import { row } from './by-hand.mjs';
import { ownOf } from '../src/strokes.js';
import { sceneOf } from '../src/scene.js';
import { paletteOf } from '../src/palette.js';

const with_ = say => {
  const copy = JSON.parse(JSON.stringify(written.book));
  say(copy);
  return () => readBook(copy, written.paintingNamed);
};

test('an ease from forces sets out from rest, goes at one speed in its stream, and settles: never back, never past', () => {
  const ease = easeOf({ lifts: 0.3, settles: 0.4 });
  assert.equal(ease(0), 0);
  assert.equal(ease(1), 1);
  let was = 0;
  for (let k = 1; k <= 2000; k++) {
    const now = ease(k / 2000);
    assert.ok(now >= was && now <= 1, 'at ' + k / 2000 + ': ' + was + ' then ' + now);
    was = now;
  }
  // (from rest: in its first hundredth it has gone far less than a hundredth of its way)
  assert.ok(ease(0.01) < 0.001, 'it leaps off: ' + ease(0.01));
  // (in its stream it goes at one speed: three equal times, all but equal ways)
  const [a, b, c] = [ease(0.45) - ease(0.4), ease(0.5) - ease(0.45), ease(0.55) - ease(0.5)];
  assert.ok(Math.abs(a - b) < 0.002 && Math.abs(b - c) < 0.002, [a, b, c].join(' '));
  // (and it is long in the last of its way: at four fifths of its time, all but a fortieth)
  assert.ok(ease(0.8) > 0.975 && ease(0.8) < 1, 'it has not settled: ' + ease(0.8));
  // (and at the end it is all but still)
  assert.ok(1 - ease(0.999) < 0.0001);
});

test('told neither a lift nor a settling, it is the stream alone: one speed all the way', () => {
  const ease = easeOf({});
  for (const u of [0.1, 0.37, 0.9]) assert.ok(Math.abs(ease(u) - u) < 1e-12);
});

test('an ease from forces has only its two words, each a share', () => {
  assert.throws(() => easeOf({ lifts: 0.2, bounce: 1 }), /nothing called bounce/);
  assert.throws(() => easeOf({ lifts: 2 }), /shares/);
});

const leaves = cloud(60, 3, 'leaves', -0.6, 0.3),
  water = cloud(60, 9, 'water', 0.7, 0.3),
  river = (from, to) => riverBetween(from, to, 2),
  told = more => how({ river, chance: 4, ...more }),
  AIR = { stirs: 0.05, eddies: 0.3, turns: 60 },
  [P, Q] = [[...boatHere, ...leaves], [...boatHere, ...water]],
  between = more => change(made(P), made(Q), told(more), 0);

test('stirred air pushes aside the dots that are on the wind, and no others; none sets out or lands anywhere else', () => {
  const still = between(),
    stirred = between({ air: AIR });
  assert.ok(stirred.count.became > 0 && stirred.count.same > 0);
  for (const tick of [0, 100, 130])
    rows(stirred, tick).forEach((v, k) => {
      const w = rows(still, tick)[k];
      assert.deepEqual([v.x, v.y], [w.x, w.y], 'at ' + tick + ', a ' + v.kind);
    });
  let most = 0;
  rows(stirred, 50).forEach((v, k) => {
    const w = rows(still, 50)[k],
      off = Math.hypot(v.x - w.x, v.y - w.y);
    if (v.kind === 'same') assert.equal(off, 0, 'a thing that stays is stirred');
    else most = Math.max(most, off);
    assert.ok(off <= AIR.stirs * PAGE.wide + 1e-6, 'pushed farther than it says: ' + off);
  });
  assert.ok(most > 0.2 * AIR.stirs * PAGE.wide, 'nothing is stirred: ' + most);
});

test('it is worked out from the tick alone: asked again, or in another order, the same; and where a dot was is where it was', () => {
  const stirred = between({ air: AIR }),
    at = tick => rows(stirred, tick).map(v => [v.x, v.y]),
    mid = at(40);
  at(90);
  at(10);
  assert.deepEqual(at(40), mid);
  // (the second question, dots.js: a travelling dot, so many ticks ago, is where it was then)
  const then = at(33),
    ago = new Float32Array(stirred.n).fill(7),
    was = stirred.was(40, ago);
  rows(stirred, 40).forEach((v, k) => {
    if (v.kind !== 'became') return;
    assert.ok(Math.abs(was.x[k] - then[k][0]) < 1e-6 && Math.abs(was.y[k] - then[k][1]) < 1e-6);
  });
});

test('still air is no air: said with nothing to stir it, a change is as it was', () => {
  assert.equal(between().made.air, null);
  assert.equal(between({ air: { stirs: 0 } }).made.air, null);
  assert.throws(() => between({ air: { gusty: 1 } }), /nothing called gusty/);
});

// A WHIRL (src/turn.js, "whirlBetween"; src/line.js, "whirledAt"). Craig, 29 November: "Wondering
// if the animations are also by force as well? Like swirl".
import { pageTurn } from '../src/turn.js';

const whirled = more =>
    pageTurn(made(P), made(Q), { rate: 60, comes: 0, river: 'whirl', chance: 4, ...more }, 0).change,
  outFrom = (whirl, v) => Math.hypot(v.x - whirl.x, v.y - whirl.y);

test('a whirl carries its dots round one middle: each sets out from its place and lands on its place, and goes evenly out or in', () => {
  const c = whirled(),
    { whirl } = c.made,
    last = c.lasts,
    [first, mid, end] = [rows(c, 0), rows(c, Math.round(last / 2)), rows(c, last)],
    still = pageTurn(made(P), made(Q), { rate: 60, comes: 0, river: 'straight', chance: 4 }, 0).change;
  assert.ok(whirl && c.count.became > 0);
  let round = 0;
  first.forEach((v, k) => {
    if (v.kind !== 'became') return assert.equal(whirl.sweep[k], 0, 'a ' + v.kind + ' is swept');
    assert.notEqual(whirl.sweep[k], 0);
    // (never farther out than the farther of its two ends, nor nearer in than the nearer)
    const [a, b, m] = [outFrom(whirl, v), outFrom(whirl, end[k]), outFrom(whirl, mid[k])];
    assert.ok(m <= Math.max(a, b) + 1e-6 && m >= Math.min(a, b) - 1e-6, [a, m, b].join(' '));
    round = Math.max(round, Math.abs(whirl.sweep[k]));
  });
  // (and it lands where a change that goes straight lands)
  rows(still, still.lasts).forEach((v, k) => {
    assert.ok(Math.abs(v.x - end[k].x) < 1e-6 && Math.abs(v.y - end[k].y) < 1e-6);
  });
  assert.ok(round > Math.PI, 'nothing goes round: ' + round);
});

test('the nearer the middle, the quicker round: a dot that keeps as far out goes round evenly, one that comes in goes round late', () => {
  const whirl = { x: 0, y: 0, least: 0.01 },
    at = (ax, bx, share) => whirledAt(whirl, ax, 0, bx, 0, 2 * Math.PI, share, [0, 0]),
    roundAt = ([x, y]) => (Math.atan2(y, x) + 2 * Math.PI) % (2 * Math.PI);
  // (as far out at both ends: a quarter of its time, a quarter of the way round)
  assert.ok(Math.abs(roundAt(at(1, 1, 0.25)) - Math.PI / 2) < 1e-9);
  // (coming in from four times as far: half its time gone, and it has gone a fifth of the way)
  assert.ok(Math.abs(roundAt(at(4, 1, 0.5)) - (2 * Math.PI) / 5) < 1e-9);
});

test('a whirl says only its turns', () => {
  assert.throws(() => whirled({ whirl: { pull: 1 } }), /nothing called pull/);
  assert.ok(whirled({ whirl: { turns: 0 } }).made.whirl);
});

// MOTION THAT IS WHAT A BODY DOES (src/standing.js): Craig, the same day: "This even goes for
// animations for things like the boat, things like the seagull, all motions actually."
const TIP = turnAbout([0, 0, 1], 1),
  // (how far a turn about the line into the page is, read off its table: standing.js, "turnAbout")
  tipOf = (motions, moment) => {
    const { by } = movedAt(motions, moment, { move: [0, 0, 0] }),
      at = TIP.findIndex((v, n) => n !== 0 && Math.abs(Math.abs(v) - Math.sin(1)) < 1e-12);
    return Math.asin(by[at]) * Math.sign(TIP[at]);
  },
  riding = more => [
    { axis: [0, 0, 1], through: [0, 0, 0], angle: 0.1, pace: 0.25, phase: 0, ...more }
  ];

test('what rides water is lifted as high as the water is and tipped as steep, never past what it is told; and no rise is the last one over again', () => {
  const [water, next] = [[0, 0], [0, 0]];
  let [highest, steepest, unlike] = [0, 0, 0];
  for (let turn = 0; turn < 200; turn += 0.013) {
    seaAt(turn, 0, water);
    seaAt(turn + 1, 0, next);
    assert.ok(Math.abs(water[0]) <= 1 && Math.abs(water[1]) <= 1, 'at ' + turn + ': ' + water);
    highest = Math.max(highest, Math.abs(water[0]));
    steepest = Math.max(steepest, Math.abs(water[1]));
    unlike = Math.max(unlike, Math.abs(water[0] - next[0]));
    // (the thing itself: lifted by the water's height, tipped by its steepness; up the page is
    // less)
    const motions = riding({ rides: 0.03 }),
      moment = turn / 0.25,
      { move } = movedAt(motions, moment, { move: [0, 0, 0] });
    assert.ok(Math.abs(move[1] + 0.03 * water[0]) < 1e-12, 'lifted, at ' + turn);
    const tipped = Math.abs(tipOf(motions, moment)) - 0.1 * Math.abs(water[1]);
    assert.ok(Math.abs(tipped) < 1e-9, 'tipped, at ' + turn);
  }
  assert.ok(highest > 0.9 && steepest > 0.9, 'it comes near all: ' + highest + ', ' + steepest);
  assert.ok(unlike > 0.5, 'a round later the water is elsewhere: ' + unlike);
});

test('what has weight answers the water late: tipped as a cork was a little before, and not as it will be', () => {
  const [cork, hull] = [[0, 0], [0, 0]];
  let [late, early, most] = [0, 0, 0];
  for (let turn = 0; turn < 400; turn += 0.01) {
    seaAt(turn, 0.6, hull);
    most = Math.max(most, Math.abs(hull[1]));
    late += hull[1] * seaAt(turn - 0.1, 0, cork)[1];
    early += hull[1] * seaAt(turn + 0.1, 0, cork)[1];
  }
  assert.ok(late > 0 && late > 2 * Math.abs(early), 'late ' + late + ', early ' + early);
  assert.ok(most <= 1 && most > 0.9, 'and still as far as it is told, at the most: ' + most);
  // (with no weight it is the cork)
  assert.deepEqual(seaAt(3.7, 0, [0, 0]), seaAt(3.7, undefined, [0, 0]));
});

test('a beat with a power stroke goes as far each way, and is longer going down than coming up; with none it is the sine', () => {
  for (const part of [0, 0.1, 0.37, 0.8])
    assert.equal(beatAt(part, 0), Math.sin(2 * Math.PI * part));
  let [top, bottom, down, up, was] = [0, 0, 0, 0, beatAt(0, 0.5)];
  for (let k = 1; k <= 10000; k++) {
    const now = beatAt(k / 10000, 0.5);
    [top, bottom] = [Math.max(top, now), Math.min(bottom, now)];
    if (now < was) down++;
    else up++;
    was = now;
  }
  assert.ok(top > 0.9999 && bottom < -0.9999, top + ' ' + bottom);
  assert.ok(down > 1.4 * up, 'down for ' + down + ', up for ' + up);
  // (and said the other way, it is the other stroke that is slow)
  assert.ok(Math.abs(beatAt(0.3, -0.5) + beatAt(0.8, 0.5)) < 1e-12);
});

test('a body that answers a beat is carried up as the beat comes down, and turns nothing', () => {
  const motions = [
    { axis: [0, 0, 1], angle: 0, pace: 2, phase: 0.1, power: 0.5, through: [0, 0, 0], lifts: 0.04 }
  ];
  for (const moment of [0, 0.07, 0.31, 12.5]) {
    const { by, move } = movedAt(motions, moment, { move: [0, 0, 0] }),
      part = 2 * moment + 0.1;
    assert.deepEqual([...by], [...TURNS_NOTHING]);
    // (down the page is more: so it is carried up the page as the beat goes down)
    assert.ok(Math.abs(move[1] - 0.04 * beatAt(part - Math.floor(part), 0.5)) < 1e-12);
  }
});

test('a book says them of a swing, and each only where it can be: riding and weight of the whole thing, an answer of a part', () => {
  const boat = swing => with_(book => {
      for (const form of Object.values(book.entities.boat.forms))
        form.swing = { ...form.swing, ...swing };
    }),
    wings = swing => with_(book => {
      const form = book.entities.her.forms.lifting;
      form.swing = form.swing.map(one => ({ ...one, ...swing }));
    });
  boat({ rides: 0.02, heavy: 0.6 })();
  wings({ power: 0.5, answers: 0.03 })();
  assert.throws(wings({ rides: 0.02 }), /rides water is of the whole thing/);
  assert.throws(boat({ answers: 0.03 }), /Only a swing of a part/);
  assert.throws(boat({ heavy: 0.6 }), /heavy only as it rides water/);
  assert.throws(wings({ power: 1 }), /power as a share/);
});

// BONES (src/shape-at.js): Craig, the same day: "Sideways view of gull looks a bit robotic.
// Flapping its wings. Tim (co-founder) says these objects need 'bones'."
const limb = (more = {}) => ({
  ...{ pace: 0.5, phase: 0.1, power: 0.3 },
  chain: {
    axis: [0, 0, 1],
    joints: [
      { x: 0, y: 0, dx: 1, dy: 0, soft: 1, angle: 0.6, set: 0.1, late: 0 },
      { x: 1, y: 0, dx: 1, dy: 0, soft: 0.2, angle: 0.4, set: 0, late: 0.25 },
      { x: 2, y: 0, dx: 1, dy: 0, soft: 0.2, angle: 0.5, set: 0, late: 0.3 }
    ],
    ...more
  }
});

test('a limb turns at its root as a stiff part did, and bends again at each joint: none of it torn, none of it stretched', () => {
  const swing = limb(),
    now = bonesAt(swing, 0.37, new Float64Array(JOINTS * 4)),
    [a, b] = [[0, 0, 0], [0, 0, 0]];
  // (short of its first joint a dot is turned by the root alone: as far from the root as it was)
  bent(swing, now, 0.6, 0.05, a);
  assert.ok(Math.abs(Math.hypot(a[0], a[1]) - Math.hypot(0.6, 0.05)) < 1e-12);
  assert.ok(Math.abs(Math.atan2(a[1], a[0]) - Math.atan2(0.05, 0.6) - now[3]) < 1e-12);
  // (each joint is where the joints before it carried it: as far from the one before as painted)
  assert.ok(Math.abs(Math.hypot(now[4] - now[0], now[5] - now[1]) - 1) < 1e-12);
  assert.ok(Math.abs(Math.hypot(now[8] - now[4], now[9] - now[5]) - 1) < 1e-12);
  // (along the whole limb, two dots a hair apart are still a hair apart: it bends in a curve)
  let [most, turned] = [0, 0];
  for (let x = 0; x < 3; x += 0.001) {
    bent(swing, now, x, 0, a);
    bent(swing, now, x + 0.001, 0, b);
    most = Math.max(most, Math.hypot(b[0] - a[0], b[1] - a[1]));
    assert.equal(a[2], 0, 'it turns on its painting');
  }
  assert.ok(most < 0.0011, 'torn or stretched: ' + most);
  // (and past its last joint it is turned by all three)
  bent(swing, now, 2.8, 0, a);
  bent(swing, now, 2.9, 0, b);
  turned = Math.atan2(b[1] - a[1], b[0] - a[0]);
  assert.ok(Math.abs(turned - (now[3] + now[7] + now[11])) < 1e-9, 'the tip lies ' + turned);
});

test('a joint is late: it is as far bent as the root was, so much of a round before', () => {
  const swing = limb(),
    [now, then] = [new Float64Array(JOINTS * 4), new Float64Array(JOINTS * 4)];
  bonesAt(swing, 1.9, now);
  bonesAt(swing, 1.9 - 0.25 / 0.5, then);
  // (the root's angle then, less its middle, by how far each goes)
  assert.ok(Math.abs(now[7] / 0.4 - (then[3] - 0.1) / 0.6) < 1e-12);
});

test('on a hinge a part swings out of its painting: as far along the hinge as it was, narrower across it, and so much deeper', () => {
  const swing = limb({ axis: [1, 0, 0] }),
    now = bonesAt(swing, 0.8, new Float64Array(JOINTS * 4)),
    at = bent(swing, now, 0.5, -0.3, [0, 0, 0]);
  assert.ok(Math.abs(at[0] - 0.5) < 1e-12);
  assert.ok(Math.abs(at[1] + 0.3 * Math.cos(now[3])) < 1e-12);
  assert.ok(Math.abs(at[2] + 0.3 * Math.sin(now[3])) < 1e-12);
});

test('a book says bones only of a part: a hinge, where its swing is set, and two joints at the most', () => {
  const wing = swing =>
      with_(book => {
        const form = book.entities.her.forms.skimming;
        form.swing = form.swing.map(({ lag, ...one }) => ({ ...one, ...swing }));
      }),
    joint = { about: [-0.08, -0.12], angle: 0.3, late: 0.25 };
  wing({ hinge: [1, -0.15], set: 1, joints: [joint, { ...joint, about: [-0.14, -0.2] }] })();
  assert.throws(wing({ joints: [joint, joint, joint] }), /two joints at the most/);
  assert.throws(wing({ joints: [joint], lag: 0.2 }), /it says no lag/);
  assert.throws(wing({ hinge: [0, 0] }), /hinge .* is a line/);
  assert.throws(wing({ joints: [{ angle: 0.3 }] }), /must say where it is/);
  assert.throws(
    with_(book => {
      for (const form of Object.values(book.entities.boat.forms))
        form.swing = { ...form.swing, set: 0.2 };
    }),
    /Only a part of/
  );
});

// THE SEA (src/flows.js, "swell"; src/page.js, SEA): water with waves on it, and what rides it.
const swellOf = more =>
    flowKept({ kind: 'swell', far: 0.02, duration: 4, waves: 1.3, ...more }, wayOf, 'the sea'),
  drop = (flow, x, t) => flown([flow], [x, 0.1, 0], 1, t, 0.5);

test('a drop of a swell goes round and comes back: never farther than it is told, forward on the crest, and nowhere on the whole', () => {
  for (const waves of [1.3, -0.8]) {
    const flow = swellOf({ waves });
    let [across, down, most] = [0, 0, 0];
    for (let t = 0; t < 400; t += 0.05) {
      const [x, y] = drop(flow, 0.2, t);
      across += x - 0.2;
      down += y - 0.1;
      most = Math.max(most, Math.hypot(x - 0.2, y - 0.1));
    }
    assert.ok(most <= 0.02 + 1e-12 && most > 0.017, 'as far as ' + most);
    assert.ok(Math.abs(across) / 8000 < 2e-4 && Math.abs(down) / 8000 < 2e-4, 'it is carried off');
    // (where it is highest of a long while, it is going the way the waves go)
    let [top, when] = [1, 0];
    for (let t = 0; t < 40; t += 0.01) {
      const y = drop(flow, 0.2, t)[1];
      if (y < top) [top, when] = [y, t];
    }
    const going = drop(flow, 0.2, when + 0.01)[0] - drop(flow, 0.2, when - 0.01)[0];
    assert.equal(Math.sign(going), Math.sign(waves), 'on its crest it goes ' + going);
  }
});

test('what rides the water is lifted as the water under it is: the same sea, wherever along it the thing sits', () => {
  const flow = swellOf(),
    water = [0, 0];
  for (const x of [0, -0.17, 0.31])
    for (const t of [0, 0.7, 3.3, 51.9]) {
      // (the swing's round is the chief train's: so many rounds have passed; and it sits so
      // many of its waves along)
      seaAt(t / 4, 0, water, 1.3 * x);
      assert.ok(Math.abs(0.1 - drop(flow, x, t)[1] - 0.02 * water[0]) < 1e-12, 'at ' + x + ', ' + t);
    }
});

test('water carries a stroke whole: asked where a dot was, the swell is as it is now, and only the paint has run', () => {
  const flow = swellOf();
  // (the same place, asked for a moment before: where the water has it now)
  assert.deepEqual(flown([flow], [0.2, 0.1, 0], 1, 6.4, 0.5, 7), drop(flow, 0.2, 7));
  // (and a flow that is the dot's own going is as it was then)
  const round = flowKept({ kind: 'orbit', duration: 5 }, wayOf, 'a wheel');
  assert.deepEqual(
    flown([round], [0.2, 0.1, 0], 1, 6.4, 0.5, 7),
    flown([round], [0.2, 0.1, 0], 1, 6.4, 0.5)
  );
});

// ---------------------------------------------------------------
// EVEN DOTS, AND A THING THAT GROWS ITS DOTS OF ITSELF. Craig, 29 November, of the gull shown
// near: "When the seagull zooms in, can we keep the dot size the same? They get really big when
// zooming in". (src/said.js, "evenDots"; src/scene.js, "room"; src/change.js, "grownOfItself".)
const GULL = { ax: 0.2, ay: -0.1, bx: -0.3, by: 0.25, grows: 3 },
  // (a gull of sixteen places on a grid, far off; and near, three times as big, somewhere
  // else, with forty-eight places more among them)
  inHer = k => [((k % 8) - 3.5) * 0.01, ((k >> 3) - 3.5) * 0.01],
  herFar = Array.from({ length: 16 }, (_, k) => {
    const [x, y] = inHer(k * 4);
    return row(GULL.ax + x, GULL.ay + y, 'gull|gliding', k * 4, 'gull');
  }),
  herNear = Array.from({ length: 64 }, (_, k) => {
    const [x, y] = inHer(k);
    return row(GULL.bx + x * GULL.grows, GULL.by + y * GULL.grows, 'gull|gliding', k, 'gull');
  }),
  far_ = made([...herFar, ...cloud(40, 5, 'sea', 0, 0.5)]),
  near_ = made([...herNear, ...cloud(40, 6, 'sky', 0, 0.5)]);

test('a thing with more dots in the scene come to grows them of itself: each comes up at its own place in the thing as it stood, and is carried out with the dots beside it, by no river and on no wind', () => {
  const c = change(far_, near_, how({ river: riverBetween, drift: 0.2, air: { stirs: 0.1 } }));
  assert.deepEqual({ ...c.count }, { same: 16, turned: 0, became: 40, goes: 0, comes: 48 });
  const [first, half, last] = [rows(c, 0), rows(c, 50), rows(c, 100)];
  let grew = 0;
  for (const v of first) {
    if (v.kind !== 'comes') continue;
    grew++;
    const k = near_.place[v.to],
      [x, y] = inHer(k),
      [mid, end] = [half[v.i], last[v.i]];
    // (unseen, where that place of hers is in the gull as she was)
    assert.ok(Math.abs(v.x - (GULL.ax + x)) < 1e-5 && Math.abs(v.y - (GULL.ay + y)) < 1e-5, k);
    assert.equal(v.seen, 0);
    // (half way, half way and half seen: straight, as the dots she keeps go)
    assert.ok(Math.abs(mid.x - (GULL.ax + x + GULL.bx + x * GULL.grows) / 2) < 1e-5, 'aside ' + k);
    assert.ok(Math.abs(mid.y - (GULL.ay + y + GULL.by + y * GULL.grows) / 2) < 1e-5, 'aside ' + k);
    assert.ok(Math.abs(mid.seen - 0.5) < 1e-5);
    // (and at the end it is her dot, where it stands)
    assert.ok(Math.abs(end.x - (GULL.bx + x * GULL.grows)) < 1e-5 && end.seen === 1);
  }
  assert.equal(grew, 48);
  // (and a dot she keeps is beside the same dots all the way: one of hers that came up between
  // two she kept is between them still)
  const hers = v => v.to >= 0 && near_.home[v.to] === near_.home[0],
    at = k => half.find(v => hers(v) && near_.place[v.to] === k);
  assert.ok(Math.abs(at(2).x - (at(0).x + at(4).x) / 2) < 1e-5);
});

test('and one with fewer sinks them back into itself: each goes out of sight where its place is in the thing as it is come to', () => {
  const c = change(near_, far_, how({ river: riverBetween, drift: 0.2 }));
  assert.deepEqual({ ...c.count }, { same: 16, turned: 0, became: 40, goes: 48, comes: 0 });
  const [first, almost] = [rows(c, 0), rows(c, 99.999)];
  for (const v of first) {
    if (v.kind !== 'goes') continue;
    const [x, y] = inHer(near_.place[v.from]),
      end = almost[v.i];
    assert.equal(v.seen, 1);
    assert.ok(Math.abs(end.x - (GULL.ax + x)) < 1e-3 && Math.abs(end.y - (GULL.ay + y)) < 1e-3);
    assert.ok(end.seen < 1e-3);
  }
});

test('a thing that keeps too few dots to say where its places are, grows none of itself: what is left over goes as it did', () => {
  const few = made([...herFar.slice(0, 4), ...cloud(40, 5, 'sea', 0, 0.5)]),
    c = change(few, near_, how({ river: riverBetween }));
  assert.deepEqual({ ...c.count }, { same: 4, turned: 0, became: 40, goes: 0, comes: 60 });
  assert.ok(!c.made.grown.some(Boolean));
});

test('a book whose dots are even: a thing shown bigger has no bigger dots but more of them, though its paint is its own', () => {
  const painting = {
      ...{ picture: 'by hand', width: 10, height: 10, painted: 1, palette: ['#ff0000'] },
      ...{ x: [5], y: [5], c: [0] }
    },
    framed = evenDots => {
      const read = readBook(
        {
          ...(evenDots === undefined ? {} : { evenDots }),
          entities: { it: { paint: { size: 0.4 }, forms: { one: { painting: 'p' } } } },
          scenes: [{ holds: { it: { size: 0.8 } } }]
        },
        () => painting
      );
      return sceneOf(read.scenes[0], paletteOf(read.paintings, 4)).entities.it;
    };
  for (const as of [undefined, false])
    assert.deepEqual([framed(as).scale, framed(as).room], [2, 1]);
  assert.deepEqual([framed(true).scale, framed(true).room], [1, 4]);
  assert.throws(() => framed('yes'), /evenDots/);
});

test("each dot's own chance is the dot's, not its row's: the same dot has the same one in the scene left, in the change and in the scene come to", () => {
  const c = change(far_, near_, how({ river: riverBetween })),
    [left, own, come] = [ownOf(far_), ownOf(c), ownOf(near_)];
  let [same, became, comes] = [0, 0, 0];
  for (const v of rows(c, 0)) {
    if (v.kind === 'same') {
      same++;
      assert.equal(left[v.from], come[v.to]);
      assert.equal(own[v.i], come[v.to]);
    } else if (v.kind === 'became') {
      // (a dot that becomes another is the one it is going to be, from the tap on)
      became++;
      assert.equal(own[v.i], come[v.to]);
    } else if (v.kind === 'comes') {
      comes++;
      assert.equal(own[v.i], come[v.to]);
    }
  }
  assert.deepEqual([same, became, comes], [16, 40, 48]);
  // (and no two places of one thing have the same: of sixty-four, all but a few differ widely)
  assert.ok(new Set(Array.from(come.slice(0, 64), v => v.toFixed(3))).size > 58);
  assert.ok(come.every(v => v >= 0 && v < 1));
  assert.equal(ownOf(c), own, 'worked out once');
});

test('apart: nothing crosses from one entity to another; particles swirl organically and waves keep their heading', () => {
  // A flowing sea (moving right) and a low boat (still) leave; a high gull (still) arrives.
  const wave = Array.from({ length: 30 }, (_, k) =>
      row(-1 + (k / 29) * 2, 0.5, 'wave', k, 'wave', { red: 210, vx: 0.015 })
    ),
    boat = Array.from({ length: 20 }, (_, k) =>
      row(-0.2 + (k % 5) * 0.1, 0.1 + Math.floor(k / 5) * 0.08, 'boat', k, 'boat', { red: 230 })
    ),
    gull = Array.from({ length: 20 }, (_, k) =>
      row(-0.2 + (k % 5) * 0.1, -0.3 + Math.floor(k / 5) * 0.06, 'gull', k, 'gull', { red: 220 })
    ),
    withVel = list => {
      const base = made(list),
        vx = Float32Array.from(list, r => r.vx || 0);
      return {
        ...base,
        was(tick, ago) {
          const d = base.at(tick),
            x = d.x.slice(),
            y = d.y.slice();
          for (let i = 0; i < base.n; i++) x[i] -= vx[i] * ago[i];
          return { x, y };
        }
      };
    };
  const A = withVel([...wave, ...boat]),
    B = withVel(gull),
    c = change(A, B, how({ apart: true, river: riverBetween, ease: 'linear' }), 0);
  assert.equal(c.count.became, 0, 'no paint crosses between entities');
  assert.equal(c.count.goes, 50);
  assert.equal(c.count.comes, 20);
  const { carry, drift, wait, takes } = c.made;
  // Wave dots are carried as flowing (2) and drift rightward (+x) without lifting high.
  for (let i = 0; i < 30; i++) {
    assert.equal(carry[i], 2);
    assert.ok(drift.x[i] > 0.3, 'wave drifts in heading direction');
    assert.ok(drift.y[i] > -0.2, 'wave does not lift into the sky');
  }
  // Boat dots peel off organically with varied curl paths and timings.
  const boatWaits = new Set();
  for (let i = 30; i < 50; i++) {
    assert.equal(carry[i], 1);
    assert.ok(Math.hypot(drift.x[i], drift.y[i]) > 0.3);
    boatWaits.add(wait[i]);
  }
  assert.ok(boatWaits.size > 3, 'boat particles peel organically, not all on one tick');
  // Gull dots arrive as organic swirling particles (1).
  for (let i = 50; i < 70; i++) {
    assert.equal(carry[i], 1);
    assert.ok(Math.hypot(drift.x[i], drift.y[i]) > 0.3);
  }
  // Just before lifting off, a particle stays opaque and full bright colour.
  const startBoat = c.at(Math.round(wait[30] + takes[30] * 0.05));
  assert.equal(startBoat.seen[30], 1, 'particle stays opaque as it starts peeling off');
  assert.equal(startBoat.r[30], 230, 'particle keeps full colour at departure');
  // Mid-departure, paint contrast-fades into the background colour before dropping seen.
  const midWave = c.at(Math.round(wait[0] + takes[0] * 0.5));
  assert.equal(midWave.seen[0], 1, 'particle stays opaque while contrast-fading into background');
  assert.ok(midWave.r[0] < 25, 'particle blends into background by mid-flight');
  // Arriving particles stay blended into the background in flight and fade in upon arrival.
  const midGullR = c.at(Math.round(wait[50] + takes[50] * 0.4)).r[50];
  const lateGullR = c.at(Math.round(wait[50] + takes[50] * 0.96)).r[50];
  assert.ok(midGullR < 25, 'arriving particle stays blended into background in flight');
  assert.ok(lateGullR > 200, 'arriving particle blooms back to full colour upon arrival');
  // Every wind variation keeps entities apart and waves flowing along their heading.
  for (const mode of ['starry', 'trade', 'vortices', 'tide', 'gather', 'still']) {
    const v = change(A, B, how({ apart: { mode }, river: riverBetween, ease: 'linear' }), 0);
    assert.equal(v.count.became, 0, mode + ': no cross-entity pairing');
    assert.ok(v.made.drift.x[0] > 0.2, mode + ': wave drifts forward');
    assert.ok(v.made.drift.y[0] > -0.2, mode + ': wave stays out of sky');
  }
  // Same-place beat: when most of the scene stays put, newcomers emerge gently in place
  // (carry = 3, zero cross-screen drift) instead of flying in from off-screen.
  const stable = Array.from({ length: 120 }, (_, k) =>
      row(-0.6 + (k % 12) * 0.1, -0.4 + Math.floor(k / 12) * 0.08, 'tree', k, 'tree', { red: 180 })
    ),
    leaves = Array.from({ length: 12 }, (_, k) =>
      row(-0.1 + k * 0.02, -0.1, 'leaves', k, 'leaves', { red: 240 })
    ),
    beat = change(made(stable), made([...stable, ...leaves]), how({ apart: true, ease: 'linear' }), 0);
  assert.equal(beat.count.same, 120);
  assert.equal(beat.count.comes, 12);
  for (let i = 120; i < 132; i++) {
    assert.equal(beat.made.carry[i], 3, 'newcomer emerges in place on a same-place beat');
    assert.equal(beat.made.drift.x[i], 0, 'no cross-screen drift when emerging in place');
    assert.equal(beat.made.drift.y[i], 0, 'no cross-screen drift when emerging in place');
  }
  // Explicit per-entity emerge override works even during a full world change.
  const gullId = B.entity[0],
    over = change(A, B, how({ apart: { emerge: [gullId] }, ease: 'linear' }), 0);
  assert.equal(over.made.carry[50], 3, 'explicit emerge keeps entity in place during world change');
  assert.equal(over.made.drift.x[50], 0);
  assert.equal(over.made.carry[30], 1, 'other entities still ride the wind');
  // Backward depth order: an arriving background entity (river) renders BEFORE a staying
  // foreground entity (boat), matching destination paint order with zero depth inversion.
  const boatStay = Array.from({ length: 10 }, (_, k) =>
      row(0, 0.1 + k * 0.01, 'boat', k, 'boat', { red: 230 })
    ),
    riverBg = Array.from({ length: 10 }, (_, k) =>
      row(0, -0.2 + k * 0.04, 'river', k, 'river', { red: 120, vy: 0.04 })
    ),
    back = change(made(boatStay), made([...riverBg, ...boatStay]), how({ apart: true }), 0);
  // First 10 rows must be river (COMES, toRow 0..9), next 10 must be boat (SAME, toRow 10..19).
  for (let i = 0; i < 10; i++) {
    assert.equal(back.made.toRow[i], i, 'arriving background river paints first');
    assert.equal(back.made.carry[i], 1, 'vertical river swirls organically (not rigid wave flow)');
  }
  for (let i = 10; i < 20; i++) assert.equal(back.made.toRow[i], i, 'staying boat paints on top');
});
