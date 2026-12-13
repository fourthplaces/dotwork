// Coastal rigs: short tufted grass, the rocking sailboat, the gull's swing toward the viewer.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { lanterns } from '../examples/living-painting/lanterns.js';
import { sailing, HULL } from '../examples/living-painting/sailing.js';
import { gull, BODY, WING, FAR_WING } from '../examples/living-painting/gull.js';

test('grass: many short, broken flecks that hold still at the root', () => {
  const scene = {
    n: 0, long: new Float32Array(0), keys: new Float32Array(0), path: new Float32Array(0),
    now: { r: [], g: [], b: [], size: [], seen: [], here: [] },
  };
  const glade = lanterns({ homes: { x: [], y: [] } }, { lights: [] }, new Float32Array(0));
  const out = glade.frame(scene, 0);
  assert.ok(glade.grass >= 3000);
  const before = out.path.slice(), sizes = out.now.size.slice();
  glade.frame(scene, 2.5);
  assert.deepEqual(out.now.size, sizes, 'no shimmer');
  const row = new Map(Array.from(glade.ids, (id, i) => [id, i]));
  for (let blade = 0; blade < glade.grass; blade += 4) {
    const root = row.get(blade), tip = row.get(blade + 3);
    assert.ok(Math.abs(out.path[root * 6] - before[root * 6]) < 1e-6, 'rooted');
    assert.ok(out.now.size[tip] < out.now.size[root] * 0.3, 'fine tip');
    // (root to tip in page px: the old blades reached about 170)
    const tall = (out.path[root * 6 + 1] - out.path[tip * 6 + 5]) * 400;
    assert.ok(tall > 0 && tall < 90, `height ${tall}`);
    // (a gap between one dash and the next)
    assert.ok(out.path[row.get(blade + 1) * 6 + 1] < out.path[root * 6 + 5]);
  }
});

const boatSpec = { pivot: [480, 500], rigid: [[[400, 480], [570, 480], [545, 505], [420, 505]]] };
const angleOf = boat => {
  const a = boat.pose(HULL, 480, 500, {}), b = boat.pose(HULL, 560, 500, {});
  return Math.atan2(b.y - a.y, b.x - a.x);
};

test('rock is opt-in: a longer lift shared by boat and water, with a slight pitch', () => {
  const plain = sailing(boatSpec), off = sailing({ ...boatSpec, rock: 0 }), boat = sailing({ ...boatSpec, rock: 1 });
  let lift = 0, pitch = 0;
  for (let t = 0; t < 20; t += 0.05) {
    for (const s of [plain, off, boat]) s.begin(t, null, 1, 0);
    assert.equal(off.swell(300, 600), plain.swell(300, 600));
    assert.equal(angleOf(off), angleOf(plain));
    const p = boat.pose(HULL, 480, 500, {});
    assert.ok(Math.abs(p.y - 500 - boat.swell(480, 500)) < 1e-9, 'seated');
    assert.equal(boat.swell(480, 380), 0, 'horizon still');
    lift = Math.max(lift, Math.abs(boat.swell(480, 600) - plain.swell(480, 600)));
    pitch = Math.max(pitch, Math.abs(angleOf(boat) - angleOf(plain)));
  }
  assert.ok(lift > 5 && lift <= 5.5 + 1e-9, `lift ${lift}`);
  assert.ok(pitch > 0.005 && pitch <= 0.03 + 1e-10, `pitch ${pitch}`);
});

const bird = {
  body: [[453, 312], [560, 262], [690, 228], [763, 215], [846, 263], [760, 285], [660, 320], [540, 325]],
  wing: [[572, 280], [545, 215], [480, 110], [359, 18], [470, 45], [545, 110], [620, 170], [690, 228], [630, 262]],
  shoulder: [620, 265], elbow: [586, 184], wrist: [545, 120], tip: [359, 18],
};
const at = (rig, part, [x, y]) => rig.pose(part, x, y, { x: 0, y: 0, turn: 0 });
const dist = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

test('toward: the near wing grows on the downstroke, the far wing stays smaller', () => {
  const flat = gull(bird), deep = gull({ ...bird, toward: 1 });
  let grown = 0, apart = 0;
  for (let t = 0; t < 40; t += 1 / 60) {
    flat.begin(t, 0);
    deep.begin(t, 0);
    const s = at(deep, WING, bird.shoulder), tip = at(deep, WING, bird.tip);
    grown = Math.max(grown, dist(s, tip) / dist(at(flat, WING, bird.shoulder), at(flat, WING, bird.tip)));
    apart = Math.max(apart, dist(s, tip) / dist(at(deep, FAR_WING, bird.shoulder), at(deep, FAR_WING, bird.tip)));
    for (const p of [bird.shoulder, [572, 280], [640, 262]])
      assert.ok(dist(at(deep, WING, p), at(deep, BODY, p)) < 3, `attached at ${p}`);
    for (const p of [...bird.wing, ...bird.body]) {
      const q = at(deep, deep.role(...p) || WING, p);
      assert.ok(q.x > 0 && q.x < 960 && q.y > 0 && q.y < 720, `in frame ${q.x},${q.y}`);
    }
  }
  assert.ok(grown > 1.15, `grown ${grown}`);
  assert.ok(apart > 1.3, `near over far ${apart}`);
});

test('toward: smooth, unfolded, seekable', () => {
  const rig = gull({ ...bird, toward: 1 }), other = gull({ ...bird, toward: 1 });
  const points = [];
  for (let x = 360; x <= 690; x += 6) for (let y = 20; y <= 280; y += 6) if (rig.role(x, y) === WING) points.push([x, y]);
  let prev = null, jump = 0, spin = 0, flipped = Infinity;
  for (let t = 0; t < 30; t += 1 / 60) {
    rig.begin(t, 0);
    const now = [];
    for (const part of [WING, FAR_WING]) for (const [x, y] of points) {
      const p = at(rig, part, [x, y]), r = at(rig, part, [x + 1, y]), d = at(rig, part, [x, y + 1]);
      now.push(p);
      flipped = Math.min(flipped, (r.x - p.x) * (d.y - p.y) - (r.y - p.y) * (d.x - p.x));
    }
    if (prev) for (let i = 0; i < now.length; i++) {
      jump = Math.max(jump, dist(now[i], prev[i]));
      spin = Math.max(spin, Math.abs(now[i].turn - prev[i].turn));
    }
    prev = now;
  }
  assert.ok(flipped > 0, `local area ${flipped}`);
  assert.ok(jump < 22, `per frame ${jump}px`);
  assert.ok(spin < 0.15, `turn per frame ${spin}`);
  rig.begin(7.1, 0.3);
  other.begin(99, -1);
  other.begin(7.1, 0.3);
  assert.deepEqual(at(rig, WING, bird.tip), at(other, WING, bird.tip));
});
