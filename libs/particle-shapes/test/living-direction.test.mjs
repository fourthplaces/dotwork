import assert from 'node:assert/strict';
import test from 'node:test';

import { spine } from '../examples/living-painting/tide/aurora.js';
import { field } from '../examples/living-painting/tide/direction-guides.js';
import { direction } from '../examples/living-painting/tide/direction.js';
import { tide } from '../examples/living-painting/tide/tide.js';
import { profile, wheatWind } from '../examples/living-painting/tide/wheat.js';

const art = new Uint8ClampedArray(960 * 720 * 4);
for (let p = 0; p < art.length; p += 4) {
  const x = (p / 4) % 960, y = Math.floor(p / 4 / 960);
  art[p] = (x * 255) / 959;
  art[p + 1] = (y * 255) / 719;
  art[p + 2] = 255 - ((x + y) * 255) / 1678;
  art[p + 3] = 255;
}

const BASE = { edition: 0, motion: 1, stroke: 1, relief: 1 };

function marks(painting, t, controls = {}) {
  const all = [];
  painting.draw(t, { ...BASE, ...controls }, (...mark) => all.push(mark));
  return all;
}

// Largest difference between two lists of marks.
function apart(a, b) {
  assert.equal(a.length, b.length);
  let most = 0;
  for (let i = 0; i < a.length; i++) {
    for (let j = 0; j < a[i].length; j++) {
      if (!Object.is(a[i][j], b[i][j])) most = Math.max(most, Math.abs(a[i][j] - b[i][j]) || Infinity);
    }
  }
  return most;
}

// A frame through the adapter, copied: its arrays are reused from one call to the next.
function frame(scene, t, controls) {
  const { n, places, now, path, long } = scene.frame(t, 'Oil', controls);
  return {
    n,
    path: path.slice(0, n * places * 2),
    long: long.slice(0, n),
    z: now.z.slice(0, n),
  };
}

// Each stroke's centre: halfway between its first and last places.
function centres({ n, path }) {
  return Array.from({ length: n }, (_, i) => {
    const p = i * 6;
    return [(path[p] + path[p + 4]) / 2, (path[p + 1] + path[p + 5]) / 2];
  });
}

for (const name of ['Ember', 'Gust', 'Falls', 'Veil']) {
  test(`${name}: finite, bounded, deterministic and seamless`, () => {
    const painting = direction(art, name);
    for (const key of ['full', 'ocean', 'suspended', 'relief', 'directional']) assert.equal(painting[key], true, key);
    assert.deepEqual(painting.editions, [name]);
    for (const t of [0, 3.7, 8]) {
      const all = marks(painting, t);
      assert.ok(all.length > 0 && all.length < 110000, `${all.length} marks`);
      assert.ok(all.every((mark) => mark.every(Number.isFinite)), `finite at t=${t}`);
    }
    assert.equal(apart(marks(painting, 3.7), marks(direction(art, name), 3.7)), 0);
    assert.ok(apart(marks(painting, 0), marks(painting, 12)) < 1e-3, 'loops over 12 s');
  });

  test(`${name}: moves with time, and holds still at motion 0`, () => {
    const painting = direction(art, name);
    assert.ok(apart(marks(painting, 1), marks(painting, 4)) > 0.1);
    assert.ok(apart(marks(painting, 1, { motion: 0 }), marks(painting, 4, { motion: 0 })) < 1e-9);
  });

  test(`${name}: stroke sets the length and leaves the centres; defaults and Depth`, () => {
    const scene = tide(art, (pixels) => direction(pixels, name));
    assert.equal(scene.directional, true);
    const dabs = frame(scene, 2, { stroke: 0 });
    const usual = frame(scene, 2, {});
    const longer = frame(scene, 2, { stroke: 1.6 });
    assert.ok(dabs.n > 0 && dabs.long.every((length) => length === 0), 'dabs have no length');
    const total = ({ long }) => long.reduce((sum, length) => sum + length, 0);
    assert.ok(total(usual) > 0);
    assert.ok(total(longer) > total(usual));
    const at = centres(usual);
    for (const other of [dabs, longer]) {
      assert.equal(other.n, usual.n);
      assert.ok(centres(other).every(([x, y], i) => Math.abs(x - at[i][0]) < 1e-5 && Math.abs(y - at[i][1]) < 1e-5));
    }

    assert.deepEqual(frame(scene, 2, { motion: 1, stroke: 1, relief: 1 }), usual);
    assert.ok(usual.z.some((z) => z !== 0), 'has depth');
    assert.ok(frame(scene, 2, { relief: 0 }).z.every((z) => z === 0), 'Depth 0 is flat');
  });
}

// A canvas of one colour, so where the paint goes comes from the composition alone.
function flat(r, g, b) {
  const pixels = new Uint8ClampedArray(960 * 720 * 4);
  for (let p = 0; p < pixels.length; p += 4) pixels.set([r, g, b, 255], p);
  return pixels;
}

// Velocities (px/s) of the clearly visible, travelling marks near a point, over several moments.
// A mark keeps its place in the draw order and its key, which pairs it with itself a frame later.
function travelling(painting, cx, cy, reach = 24, visible = 0.4, moving = (vx, vy) => Math.hypot(vx, vy) > 5) {
  const dt = 1 / 60, hits = [];
  for (const t of [0.7, 2.1, 3.4, 5.2, 6.9, 8.3, 9.8, 11.2]) {
    const a = marks(painting, t), b = marks(painting, t + dt);
    assert.equal(a.length, b.length);
    for (let i = 0; i < a.length; i++) {
      const [x, y, dx, dy, , , , , opacity, key] = a[i];
      if (Math.abs(x - cx) > reach || Math.abs(y - cy) > reach || opacity < visible) continue;
      assert.equal(b[i][9], key, 'stable identity');
      if (b[i][8] < visible) continue;
      const vx = (b[i][0] - x) / dt, vy = (b[i][1] - y) / dt;
      if (moving(vx, vy)) hits.push({ vx, vy, dx, dy });
    }
  }
  assert.ok(hits.length >= 20, `only ${hits.length} travelling marks near ${cx},${cy}`);
  return hits;
}

const share = (hits, test) => hits.filter(test).length / hits.length;
const along = ({ vx, vy, dx, dy }) => vx * dx + vy * dy > 0;

test('Falls: water in the curtain travels down, and its dabs point the way they go', () => {
  const hits = travelling(direction(flat(190, 235, 215), 'Falls'), 450, 340);
  const down = share(hits, ({ vx, vy }) => vy > Math.abs(vx));
  assert.ok(down > 0.75, `predominantly down: ${down}`);
  assert.ok(share(hits, along) > 0.85, `oriented with travel: ${share(hits, along)}`);
});

test('Ember: orange paint in the fire flows upward', () => {
  const hits = travelling(direction(flat(240, 130, 40), 'Ember'), 460, 360);
  const up = share(hits, ({ vy }) => vy < 0);
  assert.ok(up > 0.7, `predominantly up: ${up}`);
  assert.ok(share(hits, along) > 0.7, `oriented with travel: ${share(hits, along)}`);
});

test('Gust: wheat is rooted, the farmhouse is fixed, and the gust differs by place and time', () => {
  const guide = field('Gust', flat(210, 170, 80));
  assert.equal(guide.at(520, 540, 210, 170, 80).kind, 'root');
  assert.equal(guide.at(205, 200, 220, 200, 170).kind, 'land');
  assert.equal(guide.breathe({ kind: 'land', layer: 1, x: 205, y: 200, rank: 0.5 }, 0.3, 1), null);

  // one column of blade heights each, since a blade's foot does not move
  const sway = (x, u) => {
    let sum = 0;
    for (let y = 500; y <= 600; y += 8) {
      sum += guide.breathe({ kind: 'root', layer: 1, x, y, rank: 0.5 }, u, 1)?.[0] ?? 0;
    }
    return sum;
  };
  assert.ok(Math.abs(sway(520, 0.1) - sway(520, 0.25)) > 0.5, 'changes with time');
  assert.ok(Math.abs(sway(520, 0.1) - sway(660, 0.1)) > 0.5, 'changes with place');
});

test('Veil: light along the hem progresses rightward', () => {
  const painting = direction(flat(60, 230, 150), 'Veil');
  for (const [x, y] of [[260, 250], [720, 350]]) {
    // the paint is slow and soft; sideways speed tells it from backing that only rides the spring
    const hits = travelling(painting, x, y, 12, 0.15, (vx) => Math.abs(vx) > 3);
    const right = share(hits, ({ vx }) => vx > 0);
    assert.ok(right > 0.75, `rightward at ${x},${y}: ${right}`);
  }
});

test('Veil: a visible stream keeps flowing gently rightward along the lower hem', () => {
  const guide = field('Veil', flat(60, 230, 150));
  const paint = (u) => {
    const all = [];
    guide.begin(u, 1);
    guide.extra(u, 1, 1, 1, (...mark) => all.push(mark));
    return all;
  };
  const dt = 1 / 60;
  for (let moment = 0; moment <= 24; moment++) {
    // the last moment steps across the loop's wrap
    const u = moment < 24 ? moment / 24 : 1 - dt / 24;
    const a = paint(u), b = paint((u + dt / 12) % 1);
    assert.equal(a.length, b.length);
    for (const cx of [260, 720]) {
      const speeds = [];
      for (let i = 0; i < a.length; i++) {
        const [x, y, , , , , , , opacity, key] = a[i];
        if (Math.abs(x - cx) > 30 || opacity < 0.15) continue;
        const carrier = spine(x, u);
        if (Math.abs(y - (carrier.y - 6)) > 10) continue;
        assert.equal(b[i][9], key, 'stable identity');
        if (b[i][8] < 0.15) continue;
        // travel along the hem, less the carrier's own sideways sway
        const vx = (b[i][0] - x - (spine(x, (u + dt / 12) % 1).dx - carrier.dx)) / dt;
        if (Math.abs(vx) > 3) speeds.push(vx);
      }
      const where = `x=${cx} u=${u.toFixed(3)}`;
      assert.ok(speeds.length >= 5, `only ${speeds.length} stream marks at ${where}`);
      const right = speeds.filter((v) => v > 0).length / speeds.length;
      assert.ok(right > 0.9, `rightward at ${where}: ${right}`);
      const fastest = Math.max(...speeds.map(Math.abs));
      assert.ok(fastest < 15, `${fastest} px/s at ${where}`);
    }
  }
});

test('Veil: the spine swings fully but gently at 60 Hz, all the way round the loop', () => {
  const columns = Array.from({ length: 241 }, (_, i) => i * 4);
  const FRAMES = 720; // 12 s
  const sway = Array.from({ length: FRAMES }, (_, f) => columns.map((x) => spine(x, f / FRAMES)));
  let speed = 0, push = 0, swing = 0;
  for (let f = 0; f < FRAMES; f++) {
    const before = sway[(f + FRAMES - 1) % FRAMES], now = sway[f], after = sway[(f + 1) % FRAMES];
    for (let i = 0; i < columns.length; i++) {
      const a = before[i], b = now[i], c = after[i];
      swing = Math.max(swing, Math.abs(b.dy));
      speed = Math.max(speed, Math.hypot(c.dx - b.dx, c.dy - b.dy) * 60);
      push = Math.max(push, Math.hypot(c.dx - 2 * b.dx + a.dx, c.dy - 2 * b.dy + a.dy) * 3600);
    }
  }
  assert.ok(swing >= 9 && swing <= 11, `the hem swings ${swing}, not 9..11 px`);
  assert.ok(speed < 15, `${speed} px/s`);
  assert.ok(push < 40, `${push} px/s²`);
});

test('Falls: long strokes in the drop, short ones in the foam and mist, whatever was drawn before', () => {
  const water = flat(190, 235, 215);
  const painting = direction(water, 'Falls');
  const moving = marks(painting, 3.7);

  const typical = (top, bottom) => {
    const lengths = moving
      .filter(([x, y, , , , , , , opacity]) => x > 370 && x < 580 && y > top && y < bottom && opacity >= 0.3)
      .map(([, , dx, dy]) => Math.hypot(dx, dy))
      .sort((a, b) => a - b);
    assert.ok(lengths.length > 50, `only ${lengths.length} visible marks at y ${top}..${bottom}`);
    return lengths[lengths.length >> 1];
  };
  const drop = typical(250, 420), foot = typical(505, 570);
  assert.ok(drop > 3 * foot, `median length ${drop} in the drop, ${foot} at the foot`);

  // the same instance, taken to stillness and back, matches fresh ones
  const frozen = marks(painting, 3.7, { motion: 0 });
  assert.equal(apart(frozen, marks(direction(water, 'Falls'), 3.7, { motion: 0 })), 0);
  assert.equal(apart(marks(painting, 3.7), moving), 0);
});

test('Veil: the spine stays coherent, carries its pulses rightward and wraps smoothly', () => {
  const columns = Array.from({ length: 241 }, (_, i) => i * 4);
  const sway = (u) => columns.map((x) => spine(x, u));

  let torn = 0, jump = 0, moved = 0;
  let before = sway(0);
  for (let frame = 1; frame <= 360; frame++) {
    const now = sway((frame % 360) / 360); // the last step is the wrap
    for (let i = 0; i < now.length; i++) {
      const step = Math.hypot(now[i].dx - before[i].dx, now[i].dy - before[i].dy);
      jump = Math.max(jump, step);
      moved = Math.max(moved, Math.abs(now[i].dy));
      if (i) torn = Math.max(torn, Math.hypot(now[i].dx - now[i - 1].dx, now[i].dy - now[i - 1].dy));
    }
    before = now;
  }
  assert.ok(torn < 1.5, `neighbours 4 px apart differ by ${torn}`);
  assert.ok(jump < 1.5, `a node jumps ${jump} in one frame`);
  assert.ok(moved > 5, `the hem only swings ${moved}`);

  // the shift along x that best carries one moment onto a slightly later one
  const misfit = new Map();
  for (let u = 0; u < 1; u += 0.05) {
    const early = sway(u), late = sway(u + 0.01);
    for (let shift = -12; shift <= 12; shift++) {
      let sum = 0;
      for (let i = 12; i < early.length - 12; i++) sum += (late[i].dy - early[i - shift].dy) ** 2;
      misfit.set(shift, (misfit.get(shift) ?? 0) + sum);
    }
  }
  const [best] = [...misfit].sort((a, b) => a[1] - b[1])[0];
  assert.ok(best > 0, `best shift is ${best * 4} px`);

  assert.ok(columns.every((x) => spine(x, 0.3, 0).dx === 0 && spine(x, 0.3, 0).dy === 0), 'still at motion 0');
});

test('Veil: the ribbon underpaint rides the spine and the mountain does not', () => {
  const guide = field('Veil', flat(60, 230, 150));
  const dab = (x, y) => ({
    kind: 'land', layer: 0, backing: true, x, y, own: [60, 230, 150],
    rank: 0.5, key: 0.3, length: 5, size: 2, opacity: 1,
  });
  const ribbon = dab(400, spine(400, 0, 0).y - 10), mountain = dab(400, 600);
  guide.bind(ribbon);
  guide.bind(mountain);

  for (const u of [0.1, 0.35, 0.6, 0.85]) {
    guide.begin(u, 1);
    const [bx, by] = guide.breathe(ribbon, u, 1);
    const hem = spine(ribbon.x, u);
    assert.ok(Math.hypot(bx - hem.dx, by - hem.dy) < 1e-6, `follows the hem at u=${u}`);
    assert.equal(guide.breathe(mountain, u, 1), null);
  }
});

test('Gust: two-joint blades differ by seed, stay rooted and keep their brightness', () => {
  const wind = wheatWind();
  const response = (id) => {
    const blade = wind.blade(id, 500, 560);
    return Array.from({ length: 60 }, (_, i) => {
      const { low, high } = wind.pose(blade, i / 60);
      return [low, high];
    });
  };
  const one = response(1), two = response(2);
  const most = (difference) => Math.max(...one.map((_, i) => Math.abs(difference(i))));
  assert.ok(most((i) => one[i][0] - one[i][1]) > 0.1, 'lower and upper joints differ');
  assert.ok(most((i) => two[i][0] - two[i][1]) > 0.1, 'lower and upper joints differ');
  assert.ok(most((i) => one[i][0] - two[i][0]) > 0.1, 'seeds differ below');
  assert.ok(most((i) => one[i][1] - two[i][1]) > 0.1, 'seeds differ above');
  assert.deepEqual(profile(0), { low: 0, high: 0 });

  const guide = field('Gust', flat(210, 170, 80));
  const lights = [0.1, 0.3, 0.5, 0.7, 0.9].map(
    (u) => guide.breathe({ kind: 'root', layer: 1, x: 520, y: 540, rank: 0.5 }, u, 1)?.[3],
  );
  assert.deepEqual(lights, [1, 1, 1, 1, 1]);

  const paint = (u) => {
    const all = [];
    guide.extra(u, 1, 1, 1, (...mark) => all.push(mark.slice(5, 9).join()));
    return all;
  };
  const early = paint(0.1), late = paint(0.45);
  assert.ok(early.length > 0);
  assert.equal(late.length, early.length);
  assert.equal(late.filter((colour, i) => colour !== early[i]).length, 0, 'straws keep their colour');
});
