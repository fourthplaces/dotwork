import test from 'node:test';
import assert from 'node:assert/strict';
import { bindParticleBehaviors } from '../src/motion/behaviors.js';
import { pictureField } from '../examples/living-painting/picture-field.js';

const all = n => new Uint8Array(n).fill(1);
const still = bound => ({ bound, begin() {}, pose() {} });
const log = (calls, label, bound) => ({
  bound,
  begin: (t, env) => calls.push([label, 'begin', t, env]),
  pose: (i, mark) => {
    calls.push([label, 'pose', i]);
    mark.trail.push(label);
  }
});

test('the first eligible listed behaviour owns a mark, settled at the binding', () => {
  const first = still([1, 1, 1, 0, 0]), second = still(all(5));
  let asked = 0;
  const field = bindParticleBehaviors(5, [
    { name: 'a', part: first, eligible: i => (asked++, i !== 1) },
    { name: 'b', part: second }
  ], { eligible: (i, name) => !(i === 2 && name === 'a') && i !== 4 });
  assert.deepEqual([...field.owner], [1, 2, 2, 2, 0]);
  assert.deepEqual([...field.bound], [1, 1, 1, 1, 0]);
  assert.deepEqual(field.names, ['a', 'b']);
  assert.equal(field.ownerName(0), 'a');
  assert.equal(field.ownerName(4), null);
  const before = asked;
  first.bound[0] = 0;
  field.begin(1, {});
  assert.equal(field.pose(0, {}), true);
  assert.equal(field.owner[0], 1);
  assert.equal(asked, before);
});

test('depth is the owner\'s alone, and null where no owned mark has one', () => {
  const a = { ...still([1, 0, 0]), depth: [0.25, 0.9, -1] },
    b = { ...still([1, 1, 1]), depth: [0.7, -1, 0] },
    field = bindParticleBehaviors(3, [{ name: 'a', part: a }, { name: 'b', part: b }]);
  assert.deepEqual([...field.depth], [0.25, -1, 0]);
  assert.equal(bindParticleBehaviors(3, [{ name: 'a', part: still(all(3)) }]).depth, null);
});

test('a frame begins each part once, then poses owner, modifiers and constraints in order', () => {
  const calls = [], env = { wind: 3 };
  const field = bindParticleBehaviors(
    3,
    [{ name: 'owner', part: log(calls, 'owner', [1, 1, 0]) }],
    {
      constraints: [{ name: 'pin', part: log(calls, 'pin', [0, 1, 1]) }],
      modifiers: [
        { name: 'one', part: log(calls, 'one') },
        { name: 'two', part: log(calls, 'two'), eligible: (i, owner) => owner === 'owner' && i === 1 }
      ]
    }
  );
  field.begin(4, env);
  assert.deepEqual(calls.map(c => c[0]), ['owner', 'one', 'two', 'pin']);
  assert.ok(calls.every(c => c[2] === 4 && c[3] === env));
  const marks = [0, 1, 2].map(() => ({ trail: [] }));
  assert.deepEqual(marks.map((mark, i) => field.pose(i, mark)), [true, true, false]);
  assert.deepEqual(marks.map(m => m.trail), [['owner', 'one'], ['owner', 'one', 'two', 'pin'], []]);
});

test('a stateful reaction sees time run backwards', () => {
  let last = -Infinity, sum = 0;
  const trail = {
    begin(t) {
      if (t < last) sum = 0;
      last = t;
      sum++;
    },
    pose(i, mark) {
      mark.x += sum;
    }
  };
  const field = bindParticleBehaviors(1, [{ name: 'a', part: still(all(1)) }], {
    modifiers: [{ name: 'trail', part: trail }]
  });
  const at = t => {
    const mark = { x: 0 };
    field.begin(t, {});
    field.pose(0, mark);
    return mark.x;
  };
  assert.deepEqual([at(1), at(2), at(0), at(1)], [1, 2, 1, 2]);
});

test('ambiguous or incomplete input is refused at the binding', () => {
  const part = still(all(2)), ok = { name: 'a', part };
  assert.throws(() => bindParticleBehaviors(-1, []), RangeError);
  assert.throws(() => bindParticleBehaviors(1.5, []), RangeError);
  assert.throws(() => bindParticleBehaviors(2, {}), TypeError);
  assert.throws(() => bindParticleBehaviors(2, [{ part }]), /name/);
  assert.throws(() => bindParticleBehaviors(2, [ok, { name: 'a', part: still(all(2)) }]), /twice/);
  assert.throws(() => bindParticleBehaviors(2, [ok, { name: 'b', part }]), /already listed/);
  assert.throws(() => bindParticleBehaviors(2, [ok], { modifiers: [{ name: 'a', part: { pose() {} } }] }), /twice/);
  assert.throws(() => bindParticleBehaviors(2, [{ name: 'a', part: { pose() {} } }]), /bound, begin, pose/);
  assert.throws(() => bindParticleBehaviors(3, [ok]), /shorter/);
  assert.throws(() => bindParticleBehaviors(2, [{ name: 'a', part: { ...still(all(2)), depth: [1] } }]), /shorter/);
  assert.throws(() => bindParticleBehaviors(2, [{ ...ok, eligible: true }]), /eligible/);
  assert.throws(() => bindParticleBehaviors(2, [ok], { modifier: [] }), /unknown option/);
  assert.throws(() => bindParticleBehaviors(2, Array.from({ length: 256 }, () => ok)), /twice/);
  assert.equal(bindParticleBehaviors(0, []).pose(0, {}), false);
});

test('more than 255 behaviours each keep their own marks', () => {
  // (behaviour j wants mark j alone)
  const entries = n =>
    Array.from({ length: n }, (_, j) => ({
      name: 'b' + j,
      part: {
        bound: Array.from({ length: n }, (_, i) => i === j),
        begin() {},
        pose: (i, mark) => {
          mark.by = j;
        }
      }
    }));
  assert.ok(bindParticleBehaviors(255, entries(255)).owner instanceof Uint8Array);
  const field = bindParticleBehaviors(256, entries(256), {
    modifiers: [{ name: 'note', part: { pose: (i, mark) => (mark.noted = true) } }]
  });
  assert.ok(field.owner instanceof Uint32Array);
  assert.equal(field.owner[255], 256);
  assert.equal(field.ownerName(255), 'b255');
  const mark = {};
  assert.equal(field.pose(255, mark), true);
  assert.deepEqual(mark, { by: 255, noted: true });
});

// ------------------------------------------------------------ THE FIELD ITSELF
// (blue sky over green land)
const picture = () => {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let y = 0, o = 0; y < 360; y++)
    for (let x = 0; x < 480; x++, o += 3) rgb.set(y < 180 ? [90, 150, 220] : [70, 140, 50], o);
  return rgb;
};
const SPEC = { kind: 'grass', line: 0.5 };
const shot = (field, t) => {
  const { n, now } = field.frame(t);
  return { n, x: now.x.slice(0, n), y: now.y.slice(0, n) };
};

// (an author's own: lifts every other mark, more as time goes; a root holds some of them down)
const lift = {
  name: 'lift',
  config: { speed: 10 },
  make: ({ speed }, { HX, HY }, count) => {
    const bound = new Uint8Array(count);
    for (let i = 0; i < count; i += 2) bound[i] = 1;
    let rise = 0;
    return {
      bound,
      depth: new Float32Array(count).fill(0.5),
      begin: t => {
        rise = speed * t;
      },
      pose: (i, mark) => {
        mark.x = HX[i];
        mark.y = HY[i] - rise;
        mark.dx = mark.dy = mark.calm = 0;
      }
    };
  }
};
const sway = {
  name: 'sway',
  make: () => ({
    pose: (i, mark) => {
      mark.x += 7;
    }
  })
};
const roots = {
  name: 'roots',
  make: (config, { HX, HY }, count) => {
    const bound = new Uint8Array(count);
    for (let i = 0; i < count; i += 4) bound[i] = 1;
    return {
      bound,
      pose: (i, mark) => {
        mark.x = HX[i];
        mark.y = HY[i];
      }
    };
  }
};

test('the field takes an author\'s behaviour and reactions without a change of its own', () => {
  const rgb = picture(),
    field = pictureField(rgb, SPEC, { behaviors: [lift], modifiers: [sway], constraints: [roots] });
  assert.deepEqual(field.behaviorNames, ['lift']);
  const { x: HX, y: HY } = field.homes, frame = shot(field, 3);
  assert.equal(frame.n, field.roles.length);
  let pinned = 0, lifted = 0;
  for (let i = 0; i < frame.n; i++) {
    if (!field.owner[i]) continue;
    assert.equal(i % 2, 0);
    assert.ok(Math.abs(field.depth[i] - 0.5) < 1e-6);
    const pin = i % 4 === 0, x = pin ? HX[i] : HX[i] + 7, y = pin ? HY[i] : HY[i] - 30;
    assert.ok(Math.abs(frame.x[i] - (x - 480) / 400) < 1e-4, `x of ${i}`);
    assert.ok(Math.abs(frame.y[i] - (y - 360) / 400) < 1e-4, `y of ${i}`);
    if (pin) pinned++;
    else lifted++;
  }
  assert.ok(pinned > 1000 && lifted > 1000);
  // (only the recipe's marks are compared: the rest answer to the field's own wind)
  const owned = f => [...f.y].filter((_, i) => field.owner[i]);
  assert.notDeepEqual(owned(shot(field, 8)), owned(frame));
  assert.deepEqual(owned(shot(field, 3)), owned(frame));
});

test('the field\'s own behaviours come first, and its spoken-for marks are never given away', () => {
  const rgb = picture(),
    spec = { ...SPEC, flock: {}, anchors: [[[100, 500], [500, 500], [500, 700], [100, 700]]] },
    plain = pictureField(rgb, spec),
    greedy = {
      name: 'greedy',
      make: (config, rows, count) => still(all(count))
    },
    field = pictureField(rgb, spec, { behaviors: [greedy] });
  assert.deepEqual(field.behaviorNames, ['flock', 'greedy']);
  assert.ok(plain.owner.some(o => o === 1));
  assert.deepEqual(field.flockGroups, plain.flockGroups);
  let spoken = 0;
  for (let i = 0; i < field.roles.length; i++) {
    const role = field.roles[i];
    assert.equal(field.owner[i] === 1, plain.owner[i] === 1);
    if (role >= 13 && role <= 24) {
      spoken++;
      assert.notEqual(field.owner[i], 2);
    } else assert.ok(field.owner[i]);
  }
  assert.ok(spoken > 0);
});

test('without extras the field is as it was, and bad extras are refused', () => {
  const rgb = picture(), plain = pictureField(rgb, SPEC), empty = pictureField(rgb, SPEC, {});
  assert.equal('owner' in plain, false);
  assert.equal('behaviorNames' in plain, false);
  assert.deepEqual(shot(empty, 2), shot(plain, 2));
  assert.throws(() => pictureField(rgb, SPEC, { behaviours: [] }), /unknown extras/);
  assert.throws(() => pictureField(rgb, SPEC, { behaviors: [{ name: 'x' }] }), /name, make/);
  assert.throws(() => pictureField(rgb, SPEC, { behaviors: [{ ...lift, name: 'flock' }] }), /taken/);
  assert.throws(() => pictureField(rgb, SPEC, { behaviors: [lift, lift] }), /twice/);
});
