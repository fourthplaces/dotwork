import assert from 'node:assert/strict';
import test from 'node:test';
import { tide } from '../examples/living-painting/tide/tide.js';

const WIDE = 960, HIGH = 720, UNIT = 2.4 / WIDE;
const FIELDS = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here'];
const DEFAULTS = { height: 1, peel: 1, foam: 1 };

// peach sky, teal sea, warm rocks
function art() {
  const data = new Uint8ClampedArray(WIDE * HIGH * 4);
  for (let y = 0, p = 0; y < HIGH; y++) {
    const c = y < HIGH / 3 ? [246, 170, 116] : y < 550 ? [24, 92, 106] : [184, 118, 58];
    for (let x = 0; x < WIDE; x++, p += 4) {
      data[p] = c[0]; data[p + 1] = c[1]; data[p + 2] = c[2]; data[p + 3] = 255;
    }
  }
  return data;
}

const painting = tide(art());

// frame() reuses its arrays, so anything compared later has to be copied out.
function snap(t, look = 'Oil', controls = DEFAULTS) {
  const f = painting.frame(t, look, controls);
  const { n, places } = f;
  const out = { n, places };
  for (const k of FIELDS) out[k] = f.now[k].slice(0, n);
  out.path = f.path.slice(0, n * places * 2);
  out.long = f.long.slice(0, n);
  out.keys = f.keys.slice(0, n);
  return out;
}

const ARRAYS = [...FIELDS, 'path', 'long', 'keys'];

// The first difference, or '' when the frames are identical: keeps failures short.
function difference(a, b) {
  if (a.n !== b.n) return `count ${a.n} != ${b.n}`;
  for (const k of ARRAYS) {
    for (let i = 0; i < a[k].length; i++) {
      if (!Object.is(a[k][i], b[k][i])) return `${k}[${i}] ${a[k][i]} != ${b[k][i]}`;
    }
  }
  return '';
}

function checkPainted(f, label) {
  assert.ok(f.n > 0 && f.n < 110000, `${label}: count ${f.n}`);
  for (const k of ARRAYS) {
    const bad = f[k].findIndex((v) => !Number.isFinite(v));
    assert.equal(bad, -1, `${label}: ${k}[${bad}] is not finite`);
  }
  assert.ok(f.seen.some((v) => v > 0), `${label}: nothing visible`);
}

test('frames are finite and bounded at the control extremes', () => {
  checkPainted(snap(0), 'default');
  checkPainted(snap(3.5, 'Oil', { height: 0.6, peel: 0, foam: 0.3 }), 'low');
  checkPainted(snap(8.25, 'Oil', { height: 1.08, peel: 1.4, foam: 1.4 }), 'high');
});

test('a time repaints identically after scrubbing and after a loop', () => {
  const first = snap(3.5);
  painting.frame(9.75, 'Dots', { height: 0.7, peel: 1.3, foam: 0.5 });
  painting.frame(0.125, 'Oil', DEFAULTS);
  assert.equal(difference(first, snap(3.5)), '', 'after scrubbing');
  assert.equal(difference(first, snap(15.5)), '', 'after 12 s');
});

test('dots have no length and sit at the centres of the brush paths', () => {
  const brush = snap(3.5), dots = snap(3.5, 'Dots');
  assert.equal(dots.n, brush.n);
  let wrong = '';
  for (let i = 0; i < dots.n && !wrong; i++) {
    const p = i * dots.places * 2, last = p + (dots.places - 1) * 2;
    const x = dots.path[p], y = dots.path[p + 1];
    if (dots.keys[i] !== brush.keys[i]) wrong = `key ${i}`;
    else if (dots.long[i] !== 0) wrong = `length of dot ${i}`;
    else if (dots.path[last] !== x || dots.path[last + 1] !== y) wrong = `path of dot ${i}`;
    else if (Math.abs((brush.path[p] + brush.path[last]) / 2 - x) > 1e-5
      || Math.abs((brush.path[p + 1] + brush.path[last + 1]) / 2 - y) > 1e-5) wrong = `centre ${i}`;
  }
  assert.equal(wrong, '');
});

test('height, peel and foam each change the painting', () => {
  const base = snap(3.5);
  for (const [name, value] of [['height', 0.7], ['peel', 0.2], ['foam', 0.4]]) {
    const changed = snap(3.5, 'Oil', { ...DEFAULTS, [name]: value });
    assert.notEqual(difference(base, changed), '', `${name} had no effect`);
  }
});

// Visible pale paint below the horizon, weighted by how much of it shows.
function surfCentre(t) {
  const f = painting.frame(t, 'Oil', DEFAULTS);
  const { r, g, b, x, y, seen, size } = f.now;
  let sx = 0, sy = 0, weight = 0;
  for (let i = 0; i < f.n; i++) {
    if (r[i] < 180 || g[i] < 175 || b[i] < 145 || y[i] < (220 - HIGH / 2) * UNIT) continue;
    const w = seen[i] * size[i] * size[i];
    sx += x[i] * w; sy += y[i] * w; weight += w;
  }
  assert.ok(weight > 0, `no visible surf at t=${t}`);
  return [sx / weight, sy / weight];
}

test('the visible surf moves through the loop', () => {
  const [x, y] = surfCentre(0);
  const moved = Math.max(...[2, 4.5, 7, 9.5].map((t) => {
    const [u, v] = surfCentre(t);
    return Math.hypot(u - x, v - y);
  }));
  assert.ok(moved > UNIT, `surf centre moved only ${moved / UNIT} px`);
});
