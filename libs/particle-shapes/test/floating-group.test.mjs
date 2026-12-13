import assert from 'node:assert/strict';
import { test } from 'node:test';

import { createFloatingGroup } from '../src/index.js';

/* Every scene here is made up: no book, no art and no page is needed. */

const PERIOD = 144;
/* Times spread over one whole loop, none of them special. */
const TIMES = Array.from({ length: 48 }, (_, i) => i * 3 + 0.7);

const actor = (id, x, y, z = 0, radius = 10) => ({ id, x, y, z, radius });

const loose = () => [
  actor('a', 260, 250, -40),
  actor('b', 420, 440, 30),
  actor('c', 560, 270, 0),
  actor('d', 690, 430, 60),
  actor('e', 480, 350, -20),
];

/* Six by four, staggered, with neighbors between 32 and 40 px apart. */
const dense = () =>
  Array.from({ length: 24 }, (_, i) => {
    const column = i % 6;
    const row = Math.floor(i / 6);
    return actor(`dot-${i}`, 380 + column * 36 + (row % 2) * 12, 305 + row * 34);
  });

const ROUTE = ['c', 'a', 'd'];
const threaded = (options = {}) =>
  createFloatingGroup({ actors: loose(), thread: { follows: ROUTE }, ...options });

/* A copy of everything in a frame, safe to keep while the frame is rewritten. */
const snapshot = (frame) => ({
  x: Array.from(frame.x),
  y: Array.from(frame.y),
  z: Array.from(frame.z),
  thread: {
    x: Array.from(frame.thread?.x ?? []),
    y: Array.from(frame.thread?.y ?? []),
    z: Array.from(frame.thread?.z ?? []),
    anchorSamples: Array.from(frame.thread?.anchorSamples ?? []),
  },
  waves: frame.waves.map(({ x, y, z, radius, alpha }) => ({ x, y, z, radius, alpha })),
});

const positions = (frame) => [...frame.x, ...frame.y, ...frame.z];
const history = (group, gather) =>
  TIMES.flatMap((seconds) => positions(group.at(seconds, gather)));
const farthest = (a, b) => a.reduce((most, value, i) => Math.max(most, Math.abs(value - b[i])), 0);
const active = (frame) => frame.waves.filter((wave) => wave.alpha > 0).length;

/* Compares two snapshots number by number. */
function assertNear(actual, expected, tolerance, path = 'frame') {
  if (typeof expected === 'number') {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${path}: ${actual} is not ${expected}`);
    return;
  }
  assert.deepEqual(Object.keys(actual), Object.keys(expected), path);
  for (const key of Object.keys(expected)) {
    assertNear(actual[key], expected[key], tolerance, `${path}.${key}`);
  }
}

function assertAnchored(group, follows, frame) {
  const { thread } = frame;
  assert.ok(thread.anchorSamples instanceof Int32Array);
  assert.equal(thread.anchorSamples.length, follows.length);
  follows.forEach((id, i) => {
    const body = group.ids.indexOf(id);
    const sample = thread.anchorSamples[i];
    assert.ok(sample >= 0 && sample < thread.x.length, `sample of ${id} is on the thread`);
    assert.equal(thread.x[sample], frame.x[body], `x of ${id}`);
    assert.equal(thread.y[sample], frame.y[body], `y of ${id}`);
    assert.equal(thread.z[sample], frame.z[body], `z of ${id}`);
  });
}

test('a group keeps the input order and writes into the same buffers', () => {
  const group = threaded({ clusters: true });
  assert.deepEqual([...group.ids], ['a', 'b', 'c', 'd', 'e']);
  assert.equal(group.period, PERIOD);

  const frame = group.at(1);
  assert.equal(frame, group.frame);
  const { x, y, z, thread, waves } = frame;
  const { anchorSamples } = thread;
  const threadX = thread.x;
  const slots = [...waves];
  for (const axis of [x, y, z]) {
    assert.ok(axis instanceof Float32Array);
    assert.equal(axis.length, 5);
  }

  const next = group.at(57.3, 0.5);
  assert.equal(next, frame);
  assert.equal(next.x, x);
  assert.equal(next.y, y);
  assert.equal(next.z, z);
  assert.equal(next.thread, thread);
  assert.equal(next.thread.x, threadX);
  assert.equal(next.thread.anchorSamples, anchorSamples);
  assert.equal(next.waves, waves);
  assert.equal(next.waves.length, slots.length);
  slots.forEach((slot, i) => assert.equal(next.waves[i], slot));
});

test('the thread passes exactly through its moving anchors, in route order', () => {
  for (const follows of [ROUTE, ['e', 'b', 'd', 'a', 'c']]) {
    const group = createFloatingGroup({ actors: loose(), thread: { follows }, clusters: true });
    const first = positions(group.at(TIMES[0]));
    let travelled = 0;
    for (const seconds of TIMES) {
      const frame = group.at(seconds);
      assertAnchored(group, follows, frame);
      travelled = Math.max(travelled, farthest(positions(frame), first));
      for (const value of [...frame.thread.x, ...frame.thread.y, ...frame.thread.z]) {
        assert.ok(Number.isFinite(value));
      }
    }
    assert.ok(travelled > 0.5, 'the anchors move');
  }
});

test('seeking is repeatable, takes negative times and closes the loop', () => {
  const group = threaded({ clusters: true });
  const other = threaded({ clusters: true });
  other.at(99);

  for (const seconds of [0, 12.5, 71, 143]) {
    const expected = snapshot(group.at(seconds));
    group.at(seconds + 31);
    assert.deepEqual(snapshot(group.at(seconds)), expected);
    assert.deepEqual(snapshot(other.at(seconds)), expected);
    assertNear(snapshot(group.at(seconds - PERIOD)), expected, 1e-3);
    assertNear(snapshot(group.at(seconds + PERIOD)), expected, 1e-3);
  }

  const start = positions(group.at(0));
  assert.ok(farthest(positions(group.at(PERIOD - 0.001)), start) < 0.5, 'no jump before the seam');
  assert.ok(farthest(positions(group.at(0.001)), start) < 0.5, 'no jump after the seam');
});

test('the period only changes how fast the loop plays', () => {
  const slow = threaded({ clusters: true });
  const fast = threaded({ clusters: true, period: PERIOD / 2 });
  assert.equal(fast.period, PERIOD / 2);
  for (const seconds of TIMES) {
    assertNear(snapshot(fast.at(seconds / 2)), snapshot(slow.at(seconds)), 1e-4);
  }
});

test('each seed gives its own motion', () => {
  assert.ok(farthest(history(threaded()), history(threaded({ seed: 7 }))) > 0.1);

  const signature = (clusterSeed) => {
    const group = createFloatingGroup({ actors: dense(), clusters: true, clusterSeed });
    return TIMES.map((seconds) => snapshot(group.at(seconds)));
  };
  assert.notDeepEqual(signature(1), signature(2));
});

test('a thread without tension moves nothing; with tension it pulls but stays anchored', () => {
  const free = createFloatingGroup({ actors: loose() });
  const slack = createFloatingGroup({ actors: loose(), thread: { follows: ROUTE, tension: 0 } });
  const taut = createFloatingGroup({ actors: loose(), thread: { follows: ROUTE, tension: 2 } });

  for (const seconds of TIMES) {
    assert.deepEqual(positions(slack.at(seconds)), positions(free.at(seconds)));
    assertAnchored(slack, ROUTE, slack.frame);
    assertAnchored(taut, ROUTE, taut.at(seconds));
  }
  assert.ok(farthest(history(taut), history(slack)) > 0.01);
});

test('repulsion pushes crowded bodies apart and can be turned off', () => {
  const crowded = [actor('left', 470, 360, 0, 30), actor('right', 490, 360, 0, 30)];
  const spread = (repulsion) => {
    const group = createFloatingGroup({ actors: crowded, repulsion });
    return TIMES.reduce((sum, seconds) => {
      const { x, y } = group.at(seconds);
      return sum + Math.hypot(x[1] - x[0], y[1] - y[0]);
    }, 0);
  };
  assert.ok(spread(1) > spread(0));
});

test('gathering a dense group sends several wavefronts at once', () => {
  const group = createFloatingGroup({ actors: dense(), clusters: true });
  let most = 0;
  for (let seconds = 0; seconds < PERIOD; seconds += 0.5) {
    const frame = group.at(seconds);
    most = Math.max(most, active(frame));
    for (const { x, y, z, radius, alpha } of frame.waves) {
      assert.ok([x, y, z, radius, alpha].every(Number.isFinite));
      assert.ok(radius >= 0 && alpha >= 0 && alpha <= 1);
    }
  }
  assert.ok(most >= 2, `at most ${most} wavefront at a time`);
});

test('no gathering means no clustering and no waves', () => {
  const clustered = createFloatingGroup({ actors: dense(), clusters: true });
  const plain = createFloatingGroup({ actors: dense() });

  assert.ok(farthest(history(clustered, 1), history(clustered, 0)) > 0.1);
  for (const seconds of TIMES) {
    clustered.at(seconds);
    assert.deepEqual(positions(clustered.at(seconds, 0)), positions(plain.at(seconds, 0)));
    assert.equal(active(clustered.frame), 0);
    assert.equal(active(plain.at(seconds)), 0);
  }
});

test('groups of none and of one body work', () => {
  const none = createFloatingGroup({ actors: [], thread: { follows: [] }, clusters: true });
  const nothing = none.at(20);
  assert.deepEqual([...none.ids], []);
  assert.equal(positions(nothing).length, 0);
  assert.equal(nothing.thread.anchorSamples.length, 0);
  assert.equal(active(nothing), 0);

  const one = createFloatingGroup({
    actors: [actor('only', 480, 360)],
    thread: { follows: ['only'] },
    clusters: true,
  });
  for (const seconds of TIMES) {
    const frame = one.at(seconds);
    assert.ok(positions(frame).every(Number.isFinite));
    assertAnchored(one, ['only'], frame);
  }
});

test('malformed actors and routes are refused', () => {
  const good = actor('a', 1, 2, 3, 4);
  const bad = [
    { id: '' },
    { id: 5 },
    { x: NaN },
    { y: Infinity },
    { z: undefined },
    { radius: 0 },
    { radius: -1 },
    { radius: NaN },
  ];
  for (const change of bad) {
    assert.throws(() => createFloatingGroup({ actors: [{ ...good, ...change }] }));
  }
  assert.throws(() => createFloatingGroup({ actors: [good, { ...good }] }));
  assert.throws(() => createFloatingGroup({ actors: [good], thread: { follows: ['missing'] } }));
  assert.throws(() => createFloatingGroup({ actors: [good], thread: { follows: ['a', 'a'] } }));
});

test('a group owns its scene and needs no page', () => {
  assert.equal(globalThis.document, undefined);

  const actors = loose().map(Object.freeze);
  const follows = Object.freeze([...ROUTE]);
  const group = createFloatingGroup({ actors: Object.freeze(actors), thread: { follows } });
  const expected = snapshot(group.at(40));

  createFloatingGroup({ actors: dense(), clusters: true, seed: 3 }).at(40);
  assert.deepEqual(snapshot(group.at(40)), expected);

  const mine = loose();
  const kept = createFloatingGroup({ actors: mine, thread: { follows: ROUTE } });
  mine[0].x += 500;
  mine.pop();
  assert.deepEqual(snapshot(kept.at(40)), expected);
});

test('an idle wave slot is all zeros, whatever was sought before', () => {
  const group = createFloatingGroup({ actors: dense(), clusters: true });
  let idle = 0;
  for (const seconds of [...TIMES, ...[...TIMES].reverse()]) {
    for (const wave of group.at(seconds).waves) {
      if (wave.alpha > 0) continue;
      idle += 1;
      assert.deepEqual({ ...wave }, { x: 0, y: 0, z: 0, radius: 0, alpha: 0 });
    }
  }
  assert.ok(idle > 0, 'some slot was idle');
});

test('a time or gather that is not finite falls back to the start or the designed pull', () => {
  const group = threaded({ clusters: true });
  const start = snapshot(group.at(0));
  const designed = snapshot(group.at(20, 1));
  for (const value of [NaN, Infinity, -Infinity, undefined]) {
    group.at(77);
    assert.deepEqual(snapshot(group.at(value)), start);
    assert.deepEqual(snapshot(group.at(20, value)), designed);
  }
});

test('gains outside 0 to 4 and periods that are not positive are refused', () => {
  for (const value of [-0.1, 4.1, 1e9, NaN, Infinity, '1']) {
    assert.throws(() => threaded({ repulsion: value }), TypeError);
    assert.throws(
      () => createFloatingGroup({ actors: loose(), thread: { follows: ROUTE, tension: value } }),
      TypeError,
    );
  }
  for (const period of [0, -144, NaN, Infinity, '144']) {
    assert.throws(() => threaded({ period }), TypeError);
  }
});

test('the strongest gains stay near the resting places', () => {
  const actors = dense();
  const group = createFloatingGroup({
    actors,
    thread: { follows: actors.map(({ id }) => id), tension: 4 },
    repulsion: 4,
  });
  for (const seconds of TIMES) {
    const { x, y, z } = group.at(seconds);
    actors.forEach((rest, i) => {
      const off = [x[i] - rest.x, y[i] - rest.y, z[i] - rest.z];
      assert.ok(off.every((d) => Math.abs(d) <= 20), `${rest.id} strayed by ${off}`);
    });
  }
});
