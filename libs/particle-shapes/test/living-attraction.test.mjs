import test from 'node:test';
import assert from 'node:assert/strict';
import { attract } from '../examples/living-painting/attraction.js';
import { change, dots, createStrokes } from '../src/index.js';

// Six constant dots:
//   0,1  became pair, 0.055 apart on the x axis (inside radius, outside the soft core)
//   2,3  became pair, 0.006 apart (inside the 0.12 * radius soft core)
//   4    became, isolated
//   5    protected row (same / goes / comes) sitting right next to pair 0,1
const N = 6;
const RADIUS = 0.1;
const TAP = 60;
const TAKES = 120;
const RESTS = 6;
const MID = TAP + TAKES / 2;
const BASE_X = [-0.0275, 0.0275, 0.5, 0.506, -0.6, 0];
const BASE_Y = [0, 0, 0.5, 0.5, -0.6, 0.03];
const BASE_Z = [0, 0, 0.1, 0.1, 0.2, 0.3];

function fixture(protectedKind = 'same') {
  const x = Float32Array.from(BASE_X);
  const y = Float32Array.from(BASE_Y);
  const z = Float32Array.from(BASE_Z);
  const id = Float32Array.from([0, 1, 2, 3, 4, 5]);
  const frame = { x, y, z, id };
  const past = { x, y };
  const change = {
    n: N,
    retold: 0,
    kindOf: (i) => (i === 5 ? protectedKind : 'became'),
    made: {
      tap: TAP,
      lasts: 120,
      wait: new Int32Array(N),
      takes: new Int32Array(N).fill(TAKES),
      rests: new Int32Array(N).fill(RESTS),
    },
    at: () => frame,
    was: () => past,
  };
  return { change, x, y, z, id };
}

const make = (kind) => {
  const f = fixture(kind);
  return { ...f, thing: attract(f.change, { rate: 60, radius: RADIUS }) };
};

// Results reuse buffers, so always copy.
const snap = (r) => ({
  x: Float32Array.from(r.x),
  y: Float32Array.from(r.y),
  z: r.z ? Float32Array.from(r.z) : null,
  id: r.id ? Float32Array.from(r.id) : null,
});
const snapAt = (thing, tick) => snap(thing.at(tick));

const dist = (s, a, b) => Math.hypot(s.x[a] - s.x[b], s.y[a] - s.y[b]);
const BASE = { x: Float32Array.from(BASE_X), y: Float32Array.from(BASE_Y) };
const moved = (s, i) => Math.hypot(s.x[i] - BASE.x[i], s.y[i] - BASE.y[i]);
const EPS = 1e-6;

test('wrapper keeps the same surface', () => {
  const { thing } = make();
  assert.equal(typeof thing.at, 'function');
  assert.equal(typeof thing.was, 'function');
  assert.equal(typeof thing.setForces, 'function');
  const s = thing.at(MID);
  for (const k of ['x', 'y', 'z', 'id']) {
    assert.ok(s[k] instanceof Float32Array, `${k} is a Float32Array`);
    assert.equal(s[k].length, N);
  }
  assert.deepEqual(Array.from(s.id), [0, 1, 2, 3, 4, 5]);
});

test('pure attraction draws a 0.055 pair closer at mid flight', () => {
  const { thing } = make();
  thing.setForces(1, 0);
  const s = snapAt(thing, MID);
  const d = dist(s, 0, 1);
  assert.ok(d < dist(BASE, 0, 1) - EPS, `pair should close, got ${d}`);
  assert.ok(d > 0, 'pair should not collapse');
  // still ordered along the axis: they approach, they do not swap
  assert.ok(s.x[0] < s.x[1]);
  assert.ok(moved(s, 0) > EPS && moved(s, 1) > EPS);
  for (const i of [0, 1]) assert.ok(Number.isFinite(s.x[i]) && Number.isFinite(s.y[i]));
});

test('soft repulsion pushes a 0.006 pair apart', () => {
  const { thing } = make();
  thing.setForces(1, 0);
  const s = snapAt(thing, MID);
  assert.ok(dist(s, 2, 3) > dist(BASE, 2, 3) + 1e-7, `pair should open, got ${dist(s, 2, 3)}`);
  assert.ok(Number.isFinite(s.x[2]) && Number.isFinite(s.x[3]));
});

test('spin is tangential and reverses with its sign', () => {
  const a = make();
  a.thing.setForces(0, 1);
  const cw = snapAt(a.thing, MID);
  const b = make();
  b.thing.setForces(0, -1);
  const ccw = snapAt(b.thing, MID);

  for (const i of [0, 1]) {
    const dx1 = cw.x[i] - BASE.x[i];
    const dy1 = cw.y[i] - BASE.y[i];
    const dx2 = ccw.x[i] - BASE.x[i];
    const dy2 = ccw.y[i] - BASE.y[i];
    assert.ok(Math.hypot(dx1, dy1) > EPS, `dot ${i} should be spun`);
    assert.ok(Math.hypot(dx2, dy2) > EPS, `dot ${i} should be spun the other way`);
    // pair lies on the x axis, so tangential means mostly y
    assert.ok(Math.abs(dy1) > Math.abs(dx1), `dot ${i} moves across the pair axis`);
    assert.ok(dx1 * dx2 + dy1 * dy2 < 0, `dot ${i} reverses with spin sign`);
  }

  // same wrapper, flipped live
  a.thing.setForces(0, -1);
  const flipped = snapAt(a.thing, MID);
  assert.ok((flipped.y[0] - BASE.y[0]) * (cw.y[0] - BASE.y[0]) < 0);
});

test('an isolated became dot is left alone', () => {
  for (const [pull, spin] of [[1, 1], [1, 0], [0, 1]]) {
    const { thing } = make();
    thing.setForces(pull, spin);
    for (const tick of [TAP + 20, MID, TAP + TAKES - 20]) {
      const s = snapAt(thing, tick);
      assert.ok(moved(s, 4) < 1e-7, `isolated dot moved at ${tick} with (${pull},${spin})`);
    }
  }
});

test('setForces(0, 0) is the exact baseline', () => {
  const { thing } = make();
  thing.setForces(0, 0);
  for (const tick of [0, TAP, TAP + 17, MID, TAP + TAKES, 400]) {
    const s = snapAt(thing, tick);
    assert.deepEqual(Array.from(s.x), Array.from(BASE.x), `x at ${tick}`);
    assert.deepEqual(Array.from(s.y), Array.from(BASE.y), `y at ${tick}`);
    assert.deepEqual(Array.from(s.z), Array.from(Float32Array.from(BASE_Z)), `z at ${tick}`);
  }
  const ago = new Float32Array(N).fill(7);
  const w = snap(thing.was(MID, ago));
  assert.deepEqual(Array.from(w.x), Array.from(BASE.x));
  assert.deepEqual(Array.from(w.y), Array.from(BASE.y));
});

test('forces default to 1 each', () => {
  const a = make();
  const b = make();
  b.thing.setForces(1, 1);
  const sa = snapAt(a.thing, MID);
  const sb = snapAt(b.thing, MID);
  assert.deepEqual(Array.from(sa.x), Array.from(sb.x));
  assert.deepEqual(Array.from(sa.y), Array.from(sb.y));
  assert.ok(moved(sa, 0) > EPS, 'defaults are active');
});

test('protected rows neither move nor pull', () => {
  const reference = make('same');
  reference.thing.setForces(1, 0);
  const ref = snapAt(reference.thing, MID);

  for (const kind of ['same', 'goes', 'comes']) {
    const { thing } = make(kind);
    for (const tick of [TAP + 10, MID, TAP + TAKES - 10]) {
      const s = snapAt(thing, tick);
      assert.equal(s.x[5], BASE.x[5], `${kind} x at ${tick}`);
      assert.equal(s.y[5], BASE.y[5], `${kind} y at ${tick}`);
    }
    // The protected dot sits above the pair's midpoint; if it pulled, the
    // pair would lift toward it under pure attraction.
    thing.setForces(1, 0);
    const s = snapAt(thing, MID);
    for (const i of [0, 1]) {
      assert.ok(Math.abs(s.y[i] - BASE.y[i]) < 1e-7, `${kind} row pulled dot ${i}`);
      assert.ok(Math.abs(s.x[i] - ref.x[i]) < 1e-7, `${kind} row changed dot ${i}`);
    }
  }
});

test('nothing is displaced at flight endpoints or during rests', () => {
  const { thing } = make();
  const ticks = [0, TAP - 1, TAP, TAP + TAKES, TAP + TAKES + 1, TAP + TAKES + RESTS, TAP + TAKES + RESTS + 30];
  for (const tick of ticks) {
    const s = snapAt(thing, tick);
    for (let i = 0; i < N; i++) {
      assert.ok(moved(s, i) < 1e-7, `dot ${i} displaced at tick ${tick}`);
    }
  }
});

test('the wrapped change is not mutated', () => {
  const { thing, change, x, y, z, id } = make();
  const wait = Int32Array.from(change.made.wait);
  const takes = Int32Array.from(change.made.takes);
  const rests = Int32Array.from(change.made.rests);
  const ago = Float32Array.from([0, 3, 6, 9, 12, 15]);
  const agoCopy = Float32Array.from(ago);

  thing.at(MID);
  thing.was(MID, ago);
  thing.setForces(1, -1);
  thing.at(MID + 11);
  thing.was(MID + 11, ago);

  assert.deepEqual(Array.from(x), Array.from(BASE.x));
  assert.deepEqual(Array.from(y), Array.from(BASE.y));
  assert.deepEqual(Array.from(z), Array.from(Float32Array.from(BASE_Z)));
  assert.deepEqual(Array.from(id), [0, 1, 2, 3, 4, 5]);
  assert.deepEqual(Array.from(change.made.wait), Array.from(wait));
  assert.deepEqual(Array.from(change.made.takes), Array.from(takes));
  assert.deepEqual(Array.from(change.made.rests), Array.from(rests));
  assert.deepEqual(Array.from(ago), Array.from(agoCopy));
  assert.equal(change.n, N);
  assert.equal(change.retold, 0);
});

test('was(tick, ago) matches at(tick - ago[i]) per dot', () => {
  const { thing } = make();
  const tick = MID + 20;
  const ago = Float32Array.from([0, 10, 20, 30, 40, 60]);
  const w = snap(thing.was(tick, ago));
  assert.equal(w.x.length, N);
  assert.equal(w.y.length, N);
  for (let i = 0; i < N; i++) {
    const s = snapAt(thing, tick - ago[i]);
    assert.ok(Math.abs(w.x[i] - s.x[i]) < EPS, `x[${i}] ${w.x[i]} vs ${s.x[i]}`);
    assert.ok(Math.abs(w.y[i] - s.y[i]) < EPS, `y[${i}] ${w.y[i]} vs ${s.y[i]}`);
  }
  // zero lag is the present frame
  const now = snapAt(thing, tick);
  const w0 = snap(thing.was(tick, new Float32Array(N)));
  for (let i = 0; i < N; i++) {
    assert.ok(Math.abs(w0.x[i] - now.x[i]) < EPS);
    assert.ok(Math.abs(w0.y[i] - now.y[i]) < EPS);
  }
});

test('results do not depend on seek order', () => {
  const ticks = [TAP + 15, TAP + 45, MID, TAP + 90, TAP + 110];
  const forward = make();
  const want = ticks.map((t) => snapAt(forward.thing, t));

  const backward = make();
  const order = [4, 0, 3, 1, 2, 2, 0, 4];
  for (const k of order) {
    const got = snapAt(backward.thing, ticks[k]);
    assert.deepEqual(Array.from(got.x), Array.from(want[k].x), `x at ${ticks[k]}`);
    assert.deepEqual(Array.from(got.y), Array.from(want[k].y), `y at ${ticks[k]}`);
  }

  // interleaving was() does not disturb at()
  backward.thing.was(MID, new Float32Array(N).fill(25));
  const again = snapAt(backward.thing, ticks[1]);
  assert.deepEqual(Array.from(again.x), Array.from(want[1].x));
  assert.deepEqual(Array.from(again.y), Array.from(want[1].y));

  // revisiting on the first wrapper is stable too
  const revisit = snapAt(forward.thing, ticks[0]);
  assert.deepEqual(Array.from(revisit.x), Array.from(want[0].x));
  assert.deepEqual(Array.from(revisit.y), Array.from(want[0].y));
});

// A static 3x3 picture of real dots. Row 0 is the same dot in both pictures;
// the other 8 rows belong to different homes and entities in each.
function picture(cx, homeBase, entityBase) {
  const n = 9;
  const d = dots(n);
  d.seen.fill(1);
  d.size.fill(1);
  d.r.fill(240);
  const home = new Int32Array(n), place = new Int32Array(n), entity = new Int32Array(n);
  for (let i = 0; i < n; i++) {
    d.x[i] = cx + ((i % 3) - 1) * 0.022;
    d.y[i] = (Math.floor(i / 3) - 1) * 0.022;
    home[i] = i === 0 ? 0 : homeBase + i;
    place[i] = i;
    entity[i] = i === 0 ? 1 : entityBase + i;
  }
  return { n, home, place, entity, at: () => d, was: () => ({ x: d.x, y: d.y }) };
}

test('real change: river pairs are attracted, apart (wind) rows are not', () => {
  const told = { ticks: 120, brush: 6, chance: 7 };
  const A = picture(-0.2, 0, 10);
  const B = picture(0.2, 100, 50);
  const river = change(A, B, told, 0);
  const wind = change(A, B, { ...told, apart: { mode: 'starry' } }, 0);
  assert.equal(river.count.became, 8);
  assert.equal(wind.count.became, 0);

  const pulled = attract(river);
  const blown = attract(wind);
  assert.equal(pulled.affected, 8);
  assert.equal(blown.affected, 0);

  const strokes = createStrokes({ tail: 6 });
  const pathOf = (thing) => strokes.at(thing, 60).path.slice();
  const riverPath = pathOf(river);
  const windPath = pathOf(wind);
  const per = riverPath.length / 9; // floats per row

  // forces on (the default): the retained row keeps its path exactly
  assert.deepEqual(pathOf(pulled).subarray(0, per), riverPath.subarray(0, per));
  // wind rows are never touched, forces on or not
  assert.deepEqual(pathOf(blown), windPath);
  // forces off: the whole original path, bit for bit
  pulled.setForces(0, 0);
  assert.deepEqual(pathOf(pulled), riverPath);
});

test("real change: set('shows') turns only mid-flight sight, live", () => {
  const river = change(
    picture(-0.2, 0, 10),
    picture(0.2, 100, 50),
    { ticks: 120, brush: 6, chance: 7, shows: 0.04, resting: 12 },
    0
  );
  const thing = attract(river);
  const strokes = createStrokes({ tail: 6 });
  const rows = [...Array(river.n).keys()];
  const flying = rows.filter((i) => river.kindOf(i) === 'became');
  const mid = 60;
  const TOL = 1e-3;
  assert.equal(river.kindOf(0), 'same');
  assert.equal(flying.length, 8);

  // Engine buffers are reused: copy everything before asking again.
  const look = (tick) => {
    const now = thing.at(tick);
    const direct = {
      seen: Array.from(now.seen),
      id: Array.from(now.id),
      x: Array.from(now.x),
      y: Array.from(now.y),
    };
    const s = strokes.at(thing, tick);
    return { ...direct, strokeSeen: Array.from(s.now.seen), path: Array.from(s.path) };
  };
  const settled = () => ({
    began: river.began,
    lasts: river.lasts,
    tap: river.made.tap,
    madeLasts: river.made.lasts,
    fromRow: Array.from(river.fromRow),
    toRow: Array.from(river.toRow),
    kind: Array.from(river.made.kind),
    wait: Array.from(river.made.wait),
    takes: Array.from(river.made.takes),
    rests: Array.from(river.made.rests),
  });
  const sees = (got, want, label) => {
    for (const seen of [got.seen, got.strokeSeen]) {
      assert.equal(seen[0], 1, `${label}: the retained dot stays in full sight`);
      for (const i of flying)
        assert.ok(Math.abs(seen[i] - want) < TOL, `${label}: row ${i} seen ${seen[i]}, want ${want}`);
    }
  };

  const record = settled();
  assert.equal(record.rests[0], 0);
  for (const i of flying) assert.equal(record.rests[i], 12);

  const first = look(mid);
  sees(first, 0.04, 'made at 0.04');

  for (const amount of [1, 0, 0.04]) {
    const [before, wrapped] = [river.retold, thing.retold];
    river.set('shows', amount);
    assert.equal(river.shows, amount);
    assert.notEqual(river.retold, before, `retold at ${amount}`);
    assert.notEqual(thing.retold, wrapped, `wrapper retold at ${amount}`);

    const got = look(mid);
    sees(got, amount, `turned to ${amount}`);
    // only sight is turned: which dot, where it is, and its stroke are as they were
    assert.deepEqual(got.id, first.id, `id at ${amount}`);
    assert.deepEqual(got.x, first.x, `x at ${amount}`);
    assert.deepEqual(got.y, first.y, `y at ${amount}`);
    assert.deepEqual(got.path, first.path, `stroke paths at ${amount}`);
    // and so are pairing, rests and time
    assert.deepEqual(settled(), record, `record at ${amount}`);

    // it leaves and arrives in full sight, and smoothly near both ends
    for (const end of [0, 120]) sees(look(end), 1, `end ${end} at ${amount}`);
    if (amount < 1) {
      const seenAt = (tick) => look(tick).seen;
      const [d1, d6, d11] = [1, 6, 11].map(seenAt);
      const [a109, a114, a119] = [109, 114, 119].map(seenAt);
      for (const i of flying) {
        assert.ok(d1[i] < 1 && d1[i] > 0.95, `departs smoothly: ${d1[i]}`);
        assert.ok(d1[i] > d6[i] && d6[i] > d11[i] && d11[i] >= amount - TOL, 'fades out by degrees');
        assert.ok(a119[i] < 1 && a119[i] > 0.95, `arrives smoothly: ${a119[i]}`);
        assert.ok(a119[i] > a114[i] && a114[i] > a109[i] && a109[i] >= amount - TOL, 'comes up by degrees');
      }
      for (const seen of [d1, d6, d11, a109, a114, a119]) assert.equal(seen[0], 1);
    }
  }

  // back where it began
  const back = look(mid);
  for (const i of rows) assert.ok(Math.abs(back.seen[i] - first.seen[i]) < TOL);

  // refused, and nothing turned
  const [before, wrapped] = [river.retold, thing.retold];
  for (const bad of [-1, 1.1, NaN]) assert.throws(() => river.set('shows', bad), `refuses ${bad}`);
  assert.equal(river.shows, 0.04);
  assert.equal(river.retold, before);
  assert.equal(thing.retold, wrapped);
  assert.deepEqual(settled(), record);
  sees(look(mid), 0.04, 'after refusals');
});
