// Stroke frames and the transitions between them, on synthetic marks.
//   node --test libs/particle-shapes/test/stroke-transition.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  freezeStrokeFrame,
  copyStrokeFrameInto,
  createStrokeOrder,
  createStrokeDepthOrder,
  trackStrokeMotion,
  planStrokeWind,
  createStrokeTransition
} from '../src/index.js';

const DURATION = 2.5;
const NOW = ['seen', 'here', 'size', 'z', 'r', 'g', 'b'];

// Bent strokes, their heads at (x, row), with no length beyond the way through them.
function frame(places, count, x) {
  const out = {
    n: count,
    places,
    path: new Float32Array(count * places * 2),
    long: new Float32Array(count),
    keys: Float32Array.from({ length: count }, (_, i) => (i + 1) / (count + 1)),
    now: Object.fromEntries(NOW.map(name => [name, new Float32Array(count).fill(1)]))
  };
  for (let i = 0; i < count; i++)
    for (let p = 0; p < places; p++) {
      const t = places > 1 ? p / (places - 1) : 1,
        a = (i * places + p) * 2;
      out.path.set([x - 0.04 * (1 - t), i * 0.05 + 0.02 * t * (1 - t)], a);
      if (p)
        out.long[i] += Math.hypot(out.path[a] - out.path[a - 2], out.path[a + 1] - out.path[a - 1]);
    }
  return out;
}
const head = (f, i, axis = 0) => f.path[((i + 1) * f.places - 1) * 2 + axis];
const near = (a, b, within = 1e-5) => assert.ok(Math.abs(a - b) <= within, `${a} is not ${b}`);

// a row's places, said as 5 where 5 are shown
function placesOf(from, i, want) {
  const own = Array.from(from.path.subarray(i * from.places * 2, (i + 1) * from.places * 2));
  if (from.places === want) return own;
  const [a, b, c, d, e, f] = own;
  return [a, b, (a + c) / 2, (b + d) / 2, c, d, (c + e) / 2, (d + f) / 2, e, f];
}
function sameRow(shown, row, from, i) {
  const got = shown.path.subarray(row * shown.places * 2, (row + 1) * shown.places * 2);
  placesOf(from, i, shown.places).forEach((value, k) => near(got[k], value));
  near(shown.long[row], from.long[i]);
}

test('3 and 5 place pictures keep their ends, at 5 places when asked', () => {
  for (const samePicture of [false, true])
    for (const [a, b] of [
      [3, 5],
      [5, 3],
      [5, 5]
    ])
      for (const [m, n] of [
        [6, 4],
        [4, 6]
      ]) {
        const source = freezeStrokeFrame(frame(a, m, -0.3)),
          destination = frame(b, n, 0.3),
          sample = createStrokeTransition(source, destination, { samePicture, fullPaths: true }),
          offset = samePicture ? 0 : m;
        for (let f = 0; f <= 20; f++) {
          const shown = sample(destination, f / 20, null, { trail: 1 });
          assert.equal(shown.places, 5);
          assert.ok(shown.path.every(Number.isFinite) && shown.long.every(Number.isFinite));
          if (f === 0) for (let i = 0; i < m; i++) sameRow(shown, i, source, i);
          if (f === 20) for (let i = 0; i < n; i++) sameRow(shown, offset + i, destination, i);
        }
        const plain = createStrokeTransition(source, destination, { samePicture });
        assert.equal(plain(destination, 0.5).places, 3);
      }
});

test('a landing is soft: the last samples close on the live destination without a jump', () => {
  const destination = frame(3, 12, 0.3),
    sample = createStrokeTransition(freezeStrokeFrame(frame(3, 12, -0.3)), destination, {
      duration: DURATION
    });
  let last = copyStrokeFrameInto(sample(destination, 0.9, null, { trail: 1 }));
  for (let step = 181; step <= 200; step++) {
    const shown = sample(destination, step / 200, null, { trail: 1 });
    for (let i = 12; i < 24; i++) near(head(shown, i), head(last, i), 0.05);
    last = copyStrokeFrameInto(shown, last);
  }
  for (let i = 0; i < 12; i++) sameRow(last, 12 + i, destination, i);
});

test('a plan made from no more than it reads gives the same flight', () => {
  const source = freezeStrokeFrame(frame(3, 8, -0.3)),
    destination = frame(3, 6, 0.3),
    bare = ({ n, places, path, now }) => ({
      n,
      places,
      path: path.slice(),
      now: { seen: now.seen, here: now.here }
    }),
    prepared = planStrokeWind(bare(source), bare(destination), { compact: true }),
    a = createStrokeTransition(source, destination, { prepared }),
    b = createStrokeTransition(source, destination, { compact: true });
  assert.deepEqual(
    freezeStrokeFrame(a(destination, 0.6)),
    freezeStrokeFrame(b(destination, 0.6))
  );
});

test('a redirected turn carries its motion on', () => {
  const tracker = trackStrokeMotion(),
    live = frame(3, 1, 0);
  tracker.record(live, 0, 'a');
  for (let k = 0; k < live.path.length; k += 2) live.path[k] += 0.02;
  tracker.record(live, 0.05, 'a');
  const velocity = tracker.capture();
  near(velocity[0], 0.4);
  const destination = frame(3, 1, -1),
    sample = createStrokeTransition(freezeStrokeFrame(live), destination, {
      samePicture: true,
      velocity
    });
  assert.ok(head(sample(destination, 0.02), 0) > head(live, 0) + 0.005);
});

test('a kept frame is its own, and its buffer is used again only if it fits', () => {
  const live = frame(3, 2, 0),
    kept = copyStrokeFrameInto(live);
  live.path.fill(9);
  near(head(kept, 0), 0);
  assert.equal(copyStrokeFrameInto(frame(3, 2, 0.5), kept), kept);
  near(head(kept, 0), 0.5);
  assert.notEqual(copyStrokeFrameInto(frame(3, 3, 0), kept), kept);
});

// every number of a frame different from every other, so a field read from the wrong place shows
function numbered(places, count, from) {
  const out = frame(places, count, 0);
  let next = from;
  const fill = row => row.forEach((_, k) => (row[k] = next++ / 64));
  [out.path, out.long, out.keys, ...NOW.map(name => out.now[name])].forEach(fill);
  // (seen and here stay painted)
  out.now.seen.fill(1);
  out.now.here.fill(1);
  return out;
}
const asPlain = ({ n, places, path, long, keys, now }) => ({
  n,
  places,
  path: Array.from(path),
  long: Array.from(long),
  keys: Array.from(keys),
  now: Object.fromEntries(NOW.map(name => [name, Array.from(now[name])]))
});

test('3 place rows are read whole: every place, field and key, from typed or plain arrays', () => {
  const source = numbered(3, 4, 1),
    destination = numbered(3, 4, 500);
  for (const said of [f => f, asPlain]) {
    const to = said(destination),
      sample = createStrokeTransition(said(source), to, { samePicture: true });
    for (const [u, want] of [
      [0, source],
      [1, destination]
    ]) {
      const shown = sample(to, u);
      assert.deepEqual(shown.path, want.path);
      assert.deepEqual(shown.keys, want.keys);
      for (const name of NOW) assert.deepEqual(shown.now[name], want.now[name], name);
    }
  }
});

test('rows of other than 3 places are still read at their tail, middle and head', () => {
  const source = numbered(4, 3, 1),
    shown = createStrokeTransition(source, source, { samePicture: true })(source, 0);
  assert.equal(shown.places, 3);
  for (let i = 0; i < 3; i++) {
    const own = source.path.subarray(i * 8, i * 8 + 8);
    assert.deepEqual(Array.from(shown.path.subarray(i * 6, i * 6 + 6)), [
      own[0],
      own[1],
      (own[2] + own[4]) / 2,
      (own[3] + own[5]) / 2,
      own[6],
      own[7]
    ]);
  }
});

test('a copy into a buffer takes its own rows only, from longer or plain arrays, and shares nothing', () => {
  const long = numbered(3, 5, 1),
    short = { ...long, n: 3 },
    want = freezeStrokeFrame(short);
  for (const source of [short, { ...asPlain(long), n: 3 }]) {
    const buffer = freezeStrokeFrame(numbered(3, 3, 900));
    assert.equal(copyStrokeFrameInto(source, buffer), buffer);
    assert.deepEqual(buffer, want);
    buffer.path.fill(0);
    buffer.now.r.fill(0);
    assert.equal(source.path[0], want.path[0]);
    assert.equal(source.now.r[0], want.now.r[0]);
  }
  const buffer = freezeStrokeFrame(numbered(3, 3, 900));
  copyStrokeFrameInto({ ...short, keys: undefined }, buffer);
  assert.deepEqual(buffer.keys, freezeStrokeFrame({ ...short, keys: undefined }).keys);
  assert.equal(copyStrokeFrameInto(buffer, buffer), buffer);
  assert.deepEqual(buffer.path, want.path);
});

test('a plain or oversized frame is frozen as typed arrays of its own rows only', () => {
  const long = numbered(3, 5, 1),
    want = freezeStrokeFrame({ ...long, n: 3 });
  assert.equal(want.path.length, 18);
  assert.equal(want.keys.length, 3);
  const plain = { ...asPlain(long), n: 3 },
    kept = freezeStrokeFrame(plain);
  assert.deepEqual(kept, want);
  plain.path[0] = -1;
  plain.now.r[0] = -1;
  assert.deepEqual(kept, want);
});

test('rows are held to their identities, and handed back in paint order', () => {
  const first = { ...frame(3, 3, 0), ids: [2, 0, 1] },
    order = createStrokeOrder(first),
    next = { ...frame(3, 3, 0.5), ids: [0, 1, 2] };
  next.now.r.set([10, 11, 12]);
  const held = order(next);
  assert.deepEqual(Array.from(held.drawOrder), [1, 2, 0]);
  assert.deepEqual(Array.from(held.now.r), [12, 10, 11]);
  const painted = createStrokeDepthOrder()(held, null, held.drawOrder);
  assert.deepEqual(Array.from(painted.now.r), [10, 11, 12]);
  assert.equal(createStrokeOrder(frame(3, 2, 0))(next), next);
});

test('a repeated id is refused without harm, and a good reorder after it is whole', () => {
  const order = createStrokeOrder({ ...frame(3, 3, 0), ids: [0, 1, 2] }),
    good = { ...frame(3, 3, 0.25), ids: [1, 2, 0] };
  good.now.r.set([10, 11, 12]);
  const held = order(good),
    kept = freezeStrokeFrame(held),
    bad = { ...frame(3, 3, 0.75), ids: [2, 0, 2] };
  assert.throws(() => order(bad), /duplicate id 2/);
  assert.deepEqual(freezeStrokeFrame(held), kept);
  assert.deepEqual(Array.from(held.drawOrder), [1, 2, 0]);
  const next = { ...frame(3, 3, 0.5), ids: [2, 0, 1] };
  next.now.r.set([20, 21, 22]);
  const after = order(next);
  assert.deepEqual(Array.from(after.drawOrder), [2, 0, 1]);
  assert.deepEqual(Array.from(after.now.r), [21, 22, 20]);
  for (let i = 0; i < 3; i++) near(head(after, i), 0.5);
});

test('a frame that would be read wrongly is refused', () => {
  const good = frame(3, 4, 0);
  assert.throws(() => freezeStrokeFrame({ ...good, places: 0 }), /places/);
  assert.throws(() => freezeStrokeFrame({ ...good, places: 5 }), /path/);
  assert.throws(() => freezeStrokeFrame({ ...good, now: { seen: good.now.seen } }), /now\.here/);
  assert.throws(() => createStrokeTransition(good, { ...good, long: undefined }), /long/);
  assert.throws(() => createStrokeOrder({ ...good, ids: [0, 1, 1, 3] }), /ids/);
  const sample = createStrokeTransition(freezeStrokeFrame(good), good);
  assert.throws(() => sample(good, 0.5, frame(3, 2, 0)), /fewer rows/);
});
