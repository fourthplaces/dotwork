import test from 'node:test';
import assert from 'node:assert/strict';

import { current } from '../examples/living-painting/tide/carry.js';
import { extract, roll } from '../examples/living-painting/tide/flume.js';
import { tide } from '../examples/living-painting/tide/tide.js';

const FPS = 30;
const FRAMES = 43; // 0..1.4 s
const COLUMN = 180;
const HEADER = 16 + 261 * 4;

// Synthetic flume.bin. The first column is rightmost at t=1 s (x 14..15) and
// runs forward, its crest faster than its foot. The second column trails at
// t=1 s but leads at t=0, so picking the rightmost particle per frame is wrong.
function recording() {
  const count = COLUMN * 2;
  const buffer = new ArrayBuffer(HEADER + FRAMES * count * 16);
  const view = new DataView(buffer);
  [12345, count, FRAMES, FPS].forEach((value, i) => view.setUint32(i * 4, value, true));
  for (let f = 0; f < FRAMES; f++) {
    const t = f / FPS;
    for (let n = 0; n < count; n++) {
      const rank = (n % COLUMN) / (COLUMN - 1);
      const x = n < COLUMN ? 14 + rank + (1 + 2 * rank) * (t - 1) : 12.5 - 2.5 * (t - 1);
      const y = (0.1 + 2.68 * rank) * (0.6 + 0.4 * t);
      const at = HEADER + (f * count + n) * 16;
      view.setFloat32(at, x, true);
      view.setFloat32(at + 4, y, true);
    }
  }
  return buffer;
}

const profile = extract(recording());
const CONTROLS = { height: 1, peel: 1, foam: 1, impact: 1 };
const DRY = { ...CONTROLS, impact: 0 };
const FIELDS = ['x', 'z', 'h', 'vx', 'vz', 'vh', 'foam', 'alpha'];
const COUNT = 900;

test('extract follows particle identity, ordered by height', () => {
  assert.equal(profile.fps, FPS);
  assert.ok(profile.tracks.length > 1);
  let below = -Infinity;
  for (const track of profile.tracks) {
    assert.equal(track.length, profile.frames * 2);
    const x1 = track[FPS * 2];
    const y1 = track[FPS * 2 + 1];
    assert.ok(x1 >= 14 - 1e-3 && x1 <= 15 + 1e-3, 'rightmost column at t=1');
    assert.ok(track[0] <= 13 + 1e-3, 'same particle at t=0, not the new rightmost one');
    assert.ok(y1 >= below, 'ordered foot to crest');
    below = y1;
  }
});

test('extract rejects malformed and truncated recordings', () => {
  const good = recording();
  const bad = good.slice(0);
  new DataView(bad).setUint32(0, 1, true);
  for (const input of [new ArrayBuffer(0), good.slice(0, HEADER - 4), good.slice(0, -4), bad, new Uint8Array(good)]) {
    assert.throws(() => extract(input));
  }
});

test('roll throws the crest forward, away from the foot', () => {
  const crest = roll(profile, 383, 1, 1.2, 270, 1, 0.5, {});
  const foot = roll(profile, 383, 0.02, 1.2, 270, 1, 0.5, {});
  assert.ok(crest.vx > 0 && crest.vz > 0, 'forward momentum');
  assert.ok(crest.vx > foot.vx);
  assert.ok(crest.x - foot.x > 30);
  assert.ok(crest.h - foot.h > 100);
});

test('profiled current is finite, deterministic and loops in 12 s', () => {
  const first = current(COUNT, profile);
  const second = current(COUNT, profile);
  for (let i = 0; i < COUNT; i += 7) {
    for (let t = 0; t < 12; t += 0.37) {
      const a = first.sample(i, t, CONTROLS, {});
      const b = second.sample(i, t, CONTROLS, {});
      const looped = first.sample(i, t + 12, CONTROLS, {});
      assert.deepEqual(a, b);
      for (const field of FIELDS) {
        assert.ok(Number.isFinite(a[field]), `${field} at i=${i} t=${t}`);
        assert.ok(Math.abs(a[field] - looped[field]) < 1e-5, `${field} loops at i=${i} t=${t}`);
      }
    }
  }
});

test('visible water never jumps between frames', () => {
  const water = current(COUNT, profile);
  const step = 1 / 120;
  for (const controls of [CONTROLS, DRY]) {
    for (let i = 0; i < COUNT; i += 11) {
      let last = water.sample(i, 0, controls, {});
      for (let t = step; t <= 12 + step; t += step) {
        const next = water.sample(i, t, controls, {});
        if (Math.min(last.alpha, next.alpha) > 0.05) {
          const moved = Math.hypot(next.x - last.x, next.z - last.z, next.h - last.h);
          assert.ok(moved < 30, `jumped ${moved} at i=${i} t=${t}`);
        }
        last = next;
      }
    }
  }
});

test('view moves marks at different depths in parallax, and resets', () => {
  const scene = tide(new Uint8ClampedArray(960 * 720 * 4), () => ({
    depth: true,
    prepare() {},
    back() {},
    front(put) {
      put(480, 320, 0, 0, 1, 10, 90, 250, 1, 0.3, 250);
      put(480, 320, 0, 0, 1, 10, 90, 250, 1, 0.4, 520);
    },
  }));
  // Copied at once: the next frame reuses the arrays.
  const lastTwoX = (controls) => {
    const { n, now } = scene.frame(1, 'Dots', controls);
    return [now.x[n - 2], now.x[n - 1]];
  };
  const center = lastTwoX({ view: 0 });
  const left = lastTwoX({ view: -1 });
  const right = lastTwoX({ view: 1 });

  assert.equal(center[0], center[1]);
  assert.ok((left[1] - left[0]) * (right[1] - right[0]) < 0, 'opposite directions');
  assert.deepEqual(lastTwoX({}), center);
});

test('impact 0 removes collisions without altering free flight', () => {
  const water = current(COUNT, profile);
  for (let i = 0; i < COUNT; i += 3) {
    for (let t = 0; t < 12; t += 0.25) {
      const dry = water.sample(i, t, DRY, {});
      assert.equal(dry.hit, 0);
      const wet = water.sample(i, t, CONTROLS, {});
      if (wet.hit === 0) {
        for (const field of ['x', 'z', 'h']) assert.equal(wet[field], dry[field]);
      }
    }
  }
});
