// A wind transition follows each mark by its row, so with constant settings every row must hold the
// same mark at every time, faded or covered ones included.
import test from 'node:test';
import assert from 'node:assert/strict';
import { makeBend } from '../examples/living-painting/bend/scene.js';
import { makePhoto } from '../examples/living-painting/filament-gallery/photos.js';
import { makeWheat } from '../examples/living-painting/filament-gallery/wheat-sky.js';

const WIDE = 960, HIGH = 720;

// synthetic art: colour(x, y) answers [r, g, b], or null for clear paint
function picture(colour) {
  const art = new Uint8ClampedArray(WIDE * HIGH * 4);
  for (let y = 0, o = 0; y < HIGH; y++) {
    for (let x = 0; x < WIDE; x++, o += 4) {
      const rgb = colour(x, y);
      if (rgb) art.set([...rgb, 255], o);
    }
  }
  return art;
}
const mix = (a, b, q) => a + (b - a) * q;

// the frame's arrays are reused, so they are copied out
function copy(frame) {
  const { n, keys, now, path } = frame;
  return {
    n,
    keys: keys.slice(0, n),
    seen: now.seen.slice(0, n),
    path: path.slice(0, n * 6),
    r: now.r.slice(0, n), g: now.g.slice(0, n), b: now.b.slice(0, n),
    size: now.size.slice(0, n), z: now.z.slice(0, n),
  };
}

function holdsRows(times, shot, name) {
  const first = shot(times[0]);
  assert.ok(first.n > 0, name);
  for (const t of times.slice(1)) {
    const later = shot(t);
    assert.equal(later.n, first.n, `${name}: count at ${t} s`);
    assert.deepEqual(later.keys, first.keys, `${name}: keys at ${t} s`);
    assert.ok(later.seen.every((v) => v >= 0 && v <= 1), `${name}: seen at ${t} s`);
  }
}

const TIMES = [0, 0.37, 2, 5.3, 9, 13.7, 18, 27.1, 41, 63];

test('The Bend: every row holds its mark, in place and in gusts', () => {
  const band = (x, y) => (x + 2 * y) % 24;
  const bend = makeBend({
    sky: picture((x, y) => [60 + band(x, y), 100, 190 - y / 8]),
    clouds: picture((x, y) => ([[180, 80], [520, 60], [790, 100]]
      .some(([cx, cy]) => ((x - cx) / 90) ** 2 + ((y - cy) / 32) ** 2 < 1) ? [225, 215 + band(x, y), 220] : null)),
    valley: picture((x, y) => (y < 200 ? null : y < 300 ? [70, 110 + band(x, y), 80] : [175, 120 + band(x, y), 80])),
    boat: picture((x, y) => {
      const sail = y >= 236 && y < 450 && Math.abs(x - 517) < (y - 230) * 0.45;
      const hull = y >= 450 && y <= 496 && x >= 406 && x <= 629;
      return sail ? [230, 190 + band(x, y), 140] : hull ? [90, 45 + band(x, y), 35] : null;
    }),
    reeds: picture((x, y) => (y >= 420 && [70, 153, 680, 767, 820].some((bx) => Math.abs(x - bx) < 9)
      ? [110 + band(x, y), 90, 40] : null)),
  });
  const shot = (controls) => (t) => copy(bend.frame(Math.min(18, t), 'Oil', { ...controls, ambient: t }));
  holdsRows(TIMES, shot({ wind: 0 }), 'in place');
  holdsRows(TIMES, shot({ wind: 1.6, motion: 1.6 }), 'gusts');
  holdsRows(TIMES, shot({ wind: 1.6, show: [true, true, false, true, true] }), 'valley off');
  // fading paint is kept, unseen
  assert.ok(TIMES.some((t) => shot({})(t).seen.includes(0)));
  // a layer switched off still leaves the frame
  assert.ok(shot({ show: [true, false, true, true, true] })(9).n < shot({})(9).n);
});

test('photographs: every row holds its mark', () => {
  const art = {
    maple: picture((x, y) =>
      x >= 600 && x < 660 ? [28, 20, 18]
        : (x - 250) ** 2 + (y - 260) ** 2 < 150 ** 2 ? [214, 96, 32]
          : [110, 160, 225]),
    merced: picture((x, y) =>
      y > 575 ? (x > 360 && x < 440 && y < 600 ? [34, 32, 30] : [76, 118, 122])
        : y < 200 ? [105, 160, 228]
          : x < 300 ? [62, 112, 48] : [165, 155, 145]),
    green: picture((x, y) => {
      const q = Math.min(1, y / 380);
      if (y <= 380 && x >= mix(450, 395, q) && x <= mix(720, 750, q)) return [200, 212, 220];
      if (y > 380 && y < 640 && x > 200 && x < 700) return [70, 95, 112];
      return x < 300 ? [42, 92, 38] : [34, 30, 26];
    }),
    prairie: picture((x, y) =>
      y >= mix(364, 341, x / 960) ? [86, 130, 48]
        : y >= mix(330, 267, x / 960) ? [232, 190, 92]
          : [92 + ((x >> 5) % 3) * 14, 108, 134]),
  };
  for (const [id, pixels] of Object.entries(art)) {
    const photo = makePhoto(pixels, id);
    for (const clouds of ['air', 'drift', 'off']) {
      holdsRows([0, 1.3, 7, 24, 61.5, 190], (t) => copy(photo.frame(t, 'Oil', { clouds })), `${id} ${clouds}`);
    }
  }
});

test('September Wheat: covered cloud marks keep their rows and paint nothing', () => {
  const inEllipse = (x, y, cx, cy, rx, ry) => Math.hypot((x - cx) / rx, (y - cy) / ry);
  const art = picture((x, y) => {
    let c = [70 + y * 0.2, 125 + y * 0.2, 190 + y * 0.1];
    const d = Math.min(inEllipse(x, y, 400, 74, 295, 50), inEllipse(x, y, 698, 137, 245, 42));
    const q = Math.max(0, Math.min(1, (1.1 - d) / 0.3));
    c = c.map((v, j) => v + ([242, 228, 198][j] - v) * q);
    if (y >= 205) c = [190 + ((x * 7 + y * 3) % 40), 140 + ((x + y * 5) % 30), 60];
    if (x >= 180 && x <= 256 && y >= 182 && y < 215) c = [165, 75, 50];
    if (inEllipse(x, y, 277, 205, 17, 70) <= 1) c = [35, 60, 38];
    return c;
  });
  const plain = makeWheat(art), stable = makeWheat(art, { stableRows: true });

  // only the marks that show, whole
  const visible = (s) => Array.from({ length: s.n }, (_, i) => i).filter((i) => s.seen[i] > 0)
    .map((i) => [s.keys[i], ...s.path.subarray(i * 6, i * 6 + 6), s.r[i], s.g[i], s.b[i], s.size[i], s.seen[i], s.z[i]].join());

  for (const [name, controls] of [['in place', { wind: 0 }], ['gusts', { wind: 1.6 }]]) {
    holdsRows(TIMES, (t) => copy(stable.frame(t, 'Oil', controls)), name);
    let covered = 0;
    for (const t of TIMES) {
      const kept = copy(stable.frame(t, 'Oil', controls));
      const dropped = copy(plain.frame(t, 'Oil', controls));
      covered += kept.n - dropped.n; // the rows plain lets go of
      assert.deepEqual(visible(kept), visible(dropped), `${name}: looks the same at ${t} s`);
    }
    assert.ok(covered > 0, `${name}: nothing was ever covered`);
  }
  assert.ok(stable.frame(9, 'Oil', { clouds: 'off' }).n < stable.frame(9, 'Oil').n);
});
