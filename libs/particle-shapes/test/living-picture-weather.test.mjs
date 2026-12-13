import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';

// (one flat synthetic picture, 480 x 360)
const picture = (r, g, b) => {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let o = 0; o < rgb.length; o += 3) rgb.set([r, g, b], o);
  return rgb;
};
const box = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const within = (field, i, x0, y0, x1, y1) =>
  field.homes.x[i] > x0 && field.homes.x[i] < x1 && field.homes.y[i] > y0 && field.homes.y[i] < y1;
const snapshot = (field, t, dotsOnly = false) => {
  const f = field.frame(t, dotsOnly);
  return { x: f.now.x.slice(0, f.n), y: f.now.y.slice(0, f.n), path: f.path.slice(0, f.n * 6) };
};

test('anchored building stays put, whatever the colour and the drawn wind', () => {
  const field = pictureField(picture(140, 180, 230), {
    kind: 'poplar', line: 0.7, anchors: [box(300, 100, 600, 400)]
  });
  const marks = [];
  for (let i = 0; i < field.roles.length; i++)
    if (within(field, i, 300, 100, 600, 400)) {
      assert.equal(field.roles[i], 24);
      marks.push(i);
    }
  assert.ok(marks.length > 100);
  const a = snapshot(field, 1);
  field.setStrokes([[[0, 250], [480, 250], [960, 250]]]);
  const b = snapshot(field, 4);
  for (const i of marks)
    assert.ok(Math.hypot(a.x[i] - b.x[i], a.y[i] - b.y[i]) * 400 < 0.2);
});

test('pond: the leaf keeps its identity, the water ripples, dots agree with paint', () => {
  const field = pictureField(picture(200, 160, 60), {
    kind: 'leaf', line: 0.5,
    pond: { leaf: box(400, 320, 560, 440), stem: box(560, 370, 620, 390) }
  });
  let leaf = -1;
  const water = [];
  for (let i = 0; i < field.roles.length; i++) {
    const inside = within(field, i, 400, 320, 560, 440) || within(field, i, 560, 370, 620, 390);
    assert.equal(field.roles[i], inside ? 8 : 5);
    if (inside) leaf = i;
    else water.push(i);
  }
  assert.ok(leaf >= 0 && water.length > 1000);
  const a = snapshot(field, 1), b = snapshot(field, 2.5);
  assert.ok(water.some(i => Math.hypot(a.x[i] - b.x[i], a.y[i] - b.y[i]) * 400 > 1));
  const dots = snapshot(field, 2.5, true);
  for (const i of water.slice(0, 500)) {
    const o = i * 6;
    for (const [axis, at] of [[dots.x, 0], [dots.y, 1]]) {
      // (the middle of the quadratic stroke is where the dot is)
      const mid = 0.25 * b.path[o + at] + 0.5 * b.path[o + 2 + at] + 0.25 * b.path[o + 4 + at];
      assert.ok(Math.abs(mid - axis[i]) < 1e-5);
    }
  }
});

test('after rain: the mist stays alive with no wind config, and in explicit calm', () => {
  for (const wind of [{}, { breeze: { strength: 0 } }]) {
    const field = pictureField(picture(150, 185, 225), { kind: 'clouds', line: 0.7,
      rainbow: { arc: [[100, 300], [480, 120], [860, 300]], ridge: [[0, 500], [960, 500]] },
      ...wind
    });
    const colours = t => {
      const { n, now } = field.frame(t);
      return [now.r.slice(0, n), now.g.slice(0, n), now.b.slice(0, n)];
    };
    const a = colours(2), b = colours(4.5);
    assert.ok(a.some((channel, c) => channel.some((v, i) => Math.abs(v - b[c][i]) > 0.5)));
  }
});

test('after rain: the mist is painted, finite, and dots sit at stroke centres', () => {
  const field = pictureField(picture(150, 185, 225), { kind: 'clouds', line: 0.7,
    rainbow: { arc: [[100, 300], [480, 120], [860, 300]], ridge: [[0, 500], [960, 500]] }
  });
  const a = snapshot(field, 2), dots = snapshot(field, 2, true);
  assert.ok(a.x.length > 1000);
  // (marks well up in the sky: the mist's own, and the quiet ones about it)
  for (let i = 0; i < field.roles.length; i += 97) {
    if (field.homes.y[i] > 360) continue;
    const o = i * 6;
    assert.ok(Number.isFinite(a.x[i]) && Number.isFinite(a.y[i]));
    assert.ok(Math.abs((a.path[o] + a.path[o + 4]) / 2 - dots.x[i]) < 1e-5);
    assert.ok(Math.abs((a.path[o + 1] + a.path[o + 5]) / 2 - dots.y[i]) < 1e-5);
  }
});
