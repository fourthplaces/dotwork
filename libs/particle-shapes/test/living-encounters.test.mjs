import test from 'node:test';
import assert from 'node:assert/strict';
import { encounter, smooth } from '../examples/living-painting/encounters/encounters.js';

const NOW = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here', 'id'];

// A field of still marks: each { x, y, role, owner?, rgb? }, written afresh at every frame.
function fieldOf(marks) {
  const n = marks.length;
  const flock = marks.flatMap((m, i) => (m.owner === 1 ? [i] : []));
  return {
    ...(flock.length && {
      flockGroups: Array.from({ length: flock.length / 3 }, (_, b) => flock.slice(b * 3, b * 3 + 3)),
    }),
    roles: Uint8Array.from(marks, (m) => m.role),
    owner: Uint8Array.from(marks, (m) => m.owner ?? 0),
    homes: { x: Float32Array.from(marks, (m) => m.x), y: Float32Array.from(marks, (m) => m.y) },
    frame(t, dots) {
      const f = {
        n, path: new Float32Array(n * 6), keys: Float32Array.from(marks, (_, i) => (i % 17) / 17),
        long: new Float32Array(n), now: Object.fromEntries(NOW.map((k) => [k, new Float32Array(n)])),
      };
      marks.forEach((m, i) => {
        const half = dots ? 0 : 3, [r, g, b] = m.rgb ?? [60, 80, 120];
        for (let k = 0; k < 3; k++) {
          f.path[i * 6 + k * 2] = (m.x + (k - 1) * half - 480) / 400;
          f.path[i * 6 + k * 2 + 1] = (m.y - 360) / 400;
        }
        Object.assign(f.now.x, { [i]: f.path[i * 6 + 4] });
        f.now.y[i] = f.path[i * 6 + 5];
        f.now.r[i] = r; f.now.g[i] = g; f.now.b[i] = b;
        f.now.size[i] = 1; f.now.seen[i] = 0.9; f.now.here[i] = 1;
      });
      return f;
    },
  };
}
const grid = (x0, y0, cols, rows, step, extra) =>
  Array.from({ length: cols * rows }, (_, i) => ({ x: x0 + (i % cols) * step, y: y0 + ((i / cols) | 0) * step, ...extra }));
const at = (study, f, i) => {
  const o = study.row(i) * 6;
  return [f.path[o + 2] * 400 + 480, f.path[o + 3] * 400 + 360];
};
const moved = (study, field, t, i) => {
  const [x, y] = at(study, study.frame(t), i);
  return Math.hypot(x - field.homes.x[i], y - field.homes.y[i]);
};

const LAKE = { lake: [[300, 480], [900, 480], [900, 700], [300, 700]] };
const lakeMarks = () => [...grid(320, 500, 56, 18, 10, { role: 5 }), ...grid(100, 500, 10, 10, 10, { role: 0 })];
// (50 birds, each left wing, right wing, body; then the grass)
const birdMarks = () => [
  ...grid(370, 120, 10, 5, 14, { role: 14, owner: 1 })
    .flatMap((m) => [{ ...m, x: m.x - 4 }, { ...m, x: m.x + 4 }, m]),
  ...grid(40, 600, 10, 4, 10, { role: 2 }),
];
const leafMarks = () => [
  ...grid(300, 180, 30, 20, 7, { role: 4, rgb: [210, 90, 40] }),
  ...grid(300, 620, 20, 4, 7, { role: 2, rgb: [90, 120, 40] }),
  ...grid(470, 360, 3, 10, 7, { role: 11, rgb: [90, 60, 40] }),
];

test('easing is flat at both ends and clamped', () => {
  assert.equal(smooth(0, 1, -2), 0);
  assert.equal(smooth(0, 1, 0.5), 0.5);
  assert.equal(smooth(0, 1, 3), 1);
  assert.ok(smooth(0, 1, 0.001) < 1e-5);
});

for (const [kind, marks, spec] of [['lake', lakeMarks, LAKE], ['birds', birdMarks, {}], ['leaves', leafMarks, {}]]) {
  test(`${kind}: still before a gesture, deterministic after it, and reset forgets it`, () => {
    const make = () => encounter(kind, fieldOf(marks()), spec);
    const study = make(), twin = make(), idle = make();
    assert.ok(study.trigger(study.example, 1));
    assert.ok(twin.trigger(twin.example, 1));
    assert.deepEqual(study.frame(0.9).path, idle.frame(0.9).path);
    const first = study.frame(2.2).path.slice();
    assert.notDeepEqual(first, idle.frame(2.2).path);
    study.frame(6);
    assert.deepEqual(study.frame(2.2).path, first);
    assert.deepEqual(twin.frame(2.2).path, first);
    assert.ok(study.frame(2.2).path.every(Number.isFinite));
    study.reset();
    assert.deepEqual(study.frame(2.2).path, idle.frame(2.2).path);
  });

  test(`${kind}: a gesture starts without a jump and its list stays bounded`, () => {
    const study = encounter(kind, fieldOf(marks()), spec);
    const rest = study.frame(1).path.slice();
    study.trigger(study.example, 1);
    study.frame(1.01).path.forEach((v, k) => assert.ok(Math.abs(v - rest[k]) * 400 < 1.5));
    for (let i = 0; i < 30; i++) study.trigger(study.example, 1 + i);
    assert.ok(study.events.length <= 6);
  });

  test(`${kind}: every particle keeps one row`, () => {
    const study = encounter(kind, fieldOf(marks()), spec);
    const rows = marks().map((_, i) => study.row(i));
    assert.equal(new Set(rows).size, rows.length);
  });
}

test('a stone moves water only, and never onto land', () => {
  const marks = lakeMarks(), field = fieldOf(marks), study = encounter('lake', field, LAKE);
  assert.equal(study.trigger([60, 100, 200, 100], 0), false);
  assert.ok(study.trigger([560, 584, 815, 490], 0));
  let most = 0;
  for (const t of [0.3, 1, 2, 3]) {
    const f = study.frame(t);
    marks.forEach((m, i) => {
      const [x, y] = at(study, f, i), far = Math.hypot(x - m.x, y - m.y);
      if (m.role !== 5) assert.ok(far < 1e-3);
      else most = Math.max(most, far);
    });
  }
  assert.ok(most > 3);
  assert.ok(moved(study, field, 20, 0) < 1e-3);
});

test('birds part and come together again; the grass is left alone', () => {
  const marks = birdMarks(), field = fieldOf(marks), idle = encounter('birds', field, {});
  const study = encounter('birds', field, {});
  assert.equal(study.trigger([400, 650, 400, 650], 0), false);
  assert.ok(study.trigger([430, 138, 430, 138], 0));
  const gap = (s, t) => {
    const f = s.frame(t);
    // (row 17: the body of a bird in the top row, near the middle)
    return Math.hypot(...at(s, f, 17).map((v, k) => v - at(idle, idle.frame(t), 17)[k]));
  };
  assert.ok(gap(study, 1) > 10);
  assert.ok(gap(study, 8) < 1e-3);
  assert.ok(moved(study, field, 1, marks.length - 1) < 1e-3);
});

test("a bird's wings and body are shifted exactly alike", () => {
  const marks = birdMarks(), field = fieldOf(marks), study = encounter('birds', field, {});
  assert.ok(study.trigger(study.demo(30), 30));
  const f = study.frame(31);
  const shift = (i) => at(study, f, i).map((v, k) => v - (k ? field.homes.y[i] : field.homes.x[i]));
  for (const group of field.flockGroups) {
    const body = shift(group[2]);
    for (const i of group) shift(i).forEach((v, k) => assert.ok(Math.abs(v - body[k]) < 1e-3));
  }
});

test('a few crown dabs fall to the grass and return; the trunk stays', () => {
  const marks = leafMarks(), field = fieldOf(marks), study = encounter('leaves', field, {});
  assert.ok(study.trigger([400, 250, 500, 250], 0));
  const loose = study.events[0].leaves.flatMap((leaf) => leaf.group.marks);
  assert.ok(loose.length >= 24 && loose.length <= 84);
  assert.ok(loose.every((i) => marks[i].role === 4));
  const landed = study.frame(9.8);
  assert.ok(loose.every((i) => at(study, landed, i)[1] > 590));
  assert.ok(moved(study, field, 2, marks.length - 1) < 1e-3);
  assert.ok(moved(study, field, 14, loose[0]) < 1e-3);
  assert.ok(Math.abs(study.frame(14).now.seen[study.row(loose[0])] - 0.9) < 1e-6);
});
