// The living painting's standalone galaxy (examples/living-painting/galaxy.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { galaxy } from '../examples/living-painting/galaxy.js';
import { gestureField } from '../examples/living-painting/gestures.js';

const gull = JSON.parse(readFileSync(new URL('../examples/finding-light/the-gull.json', import.meta.url), 'utf8'));
const ARROWS = gull.entities.galaxy.forms.galaxy_galaxy.arrows;
const PX = 0.0025, page = (X, Y) => [(X - 480) * PX, (Y - 360) * PX];
const G = galaxy(ARROWS);
const snap = (f) => ({ path: f.path.slice(), seen: f.now.seen.slice(), r: f.now.r.slice(), z: f.now.z.slice(), long: f.long.slice() });

test('standard frame shape, finite values, 18-28k rows', () => {
  assert.equal(G.duration, 24);
  assert.ok(G.n >= 18000 && G.n <= 28000, `n ${G.n}`);
  const f = G.frame(3.7);
  assert.equal(f.n, G.n); assert.equal(f.places, 3); assert.equal(f.path.length, G.n * 6);
  for (const k of ['here', 'seen', 'size', 'z', 'r', 'g', 'b']) { assert.equal(f.now[k].length, G.n); assert.ok(f.now[k].every(Number.isFinite), k); }
  assert.ok(f.now.here.every((v) => v === 1));
  assert.ok(f.now.seen.every((v) => v >= 0 && v <= 1));
  assert.ok(f.path.every(Number.isFinite) && f.long.every((v) => v >= 0 && Number.isFinite(v)));
  assert.ok(f.now.size.every((v) => v > 0 && v * 3.08 < 12), 'sizes within raw px');
  assert.equal(G.frame(5), f, 'arrays are reused');
});

test('deterministic and an exact 24 s loop, for any seed', () => {
  const a = snap(G.frame(2.5)), b = snap(galaxy(ARROWS).frame(26.5)), c = snap(G.frame(-21.5));
  for (const k of Object.keys(a)) { assert.deepEqual(a[k], b[k], k); assert.deepEqual(a[k], c[k], k); }
  const s = snap(galaxy(ARROWS, { seed: 9 }).frame(2.5));
  assert.notDeepEqual(s.path, a.path);
});

test('composition: large tilted spiral slightly right of centre, inky ground mostly empty', () => {
  const f = G.frame(0);
  let sx = 0, sy = 0, w = 0;
  const xs = [], ys = [];
  for (let j = 0; j < f.n; j++) {
    const s = f.now.seen[j]; if (s < 0.3 || f.now.z[j] === 1) continue;
    const x = f.path[j * 6 + 4], y = f.path[j * 6 + 5];
    sx += x * s; sy += y * s; w += s; xs.push(x); ys.push(y);
  }
  // span of the central 99% per axis: a few faint wisps deliberately run off the page
  const span = (v) => {
    v.sort((p, q) => p - q);
    const q = (t) => v[Math.min(v.length - 1, Math.floor(t * (v.length - 1)))];
    return q(0.995) - q(0.005);
  };
  const width = span(xs), height = span(ys);
  const [cx, cy] = page(508, 368);
  assert.ok(Math.abs(sx / w - cx) < 0.12 && Math.abs(sy / w - cy) < 0.12, `centroid ${sx / w},${sy / w}`);
  assert.ok(width > 0.7 * 2.4 && width < 2.45, `width ${width}`);
  assert.ok(height > 0.55 * 1.8 && height < 1.85, `height ${height}`);
  // a faint sister high left
  const [sxp, syp] = page(110, 100);
  let near = 0;
  for (let j = 0; j < f.n; j++) if (f.now.z[j] < 1 && Math.hypot(f.path[j * 6 + 4] - sxp, f.path[j * 6 + 5] - syp) < 0.12) near++;
  assert.ok(near > 200, `sister ${near}`);
});

test('paint travels inward with short tails; the camera rocks only when moving', () => {
  const still = galaxy(ARROWS, { moving: false });
  const f0 = snap(still.frame(10)), f1 = snap(still.frame(10.25)), g0 = snap(G.frame(10));
  const [cx, cy] = page(508, 368);
  // 3D radius from the centre; the z scale matches galaxy.js
  const rad = (f, j) => Math.hypot(f.path[j * 6 + 4] - cx, f.path[j * 6 + 5] - cy, (f.z[j] - 0.5) * 4);
  let inward = 0, out = 0, maxLong = 0;
  for (let j = 0; j < G.n; j++) {
    maxLong = Math.max(maxLong, f0.long[j], g0.long[j]);
    if (f0.seen[j] < 0.25 || f1.seen[j] < 0.25 || f0.z[j] === 1) continue;
    const r0 = rad(f0, j), r1 = rad(f1, j);
    if (r0 < 0.26) continue; // the orbital core circles rather than falls
    if (r1 < r0) inward++; else out++;
  }
  assert.ok(inward > 10 * out, `inward ${inward} vs ${out}`);
  assert.ok(maxLong < 45 * PX, `tails ${maxLong / PX}px`);
  const a = still.frame(0).path.slice(0, 6), b = still.frame(6).path.slice(0, 6);
  assert.deepEqual(a, b, 'stars locked without camera motion');
  const m = G.frame(0).path.slice(0, 6), mm = G.frame(6).path.slice(0, 6);
  assert.notDeepEqual(m, mm, 'camera trucks stars when moving');
});

// tilt: rows from MAIN0 on are the main disc (stars layer 0, sister layer 1 come first)
const MAIN0 = 1540 + 320 * ARROWS.length + 80;
const T64 = galaxy(ARROWS, { tilt: 64 });
const spans = (f) => {
  const xs = [], ys = [];
  for (let j = MAIN0; j < f.n; j++) if (f.now.seen[j] > 0.3) { xs.push(f.path[j * 6 + 4]); ys.push(f.path[j * 6 + 5]); }
  const q = (v, t) => (v.sort((a, b) => a - b), v[Math.floor(t * (v.length - 1))]);
  return [q(xs, 0.99) - q(xs, 0.01), q(ys, 0.99) - q(ys, 0.01)];
};

test('tilt: foreshortened plane with the same marks and timing', () => {
  assert.equal(T64.n, G.n);
  const [w0, h0] = spans(galaxy(ARROWS, { tilt: 0 }).frame(4)), [w, h] = spans(T64.frame(4));
  assert.ok(h / w < 0.65 * (h0 / w0), `aspect ${h / w} vs face-on ${h0 / w0}`);
  for (const t of [4, 13.3]) { // green is not depth-tinted: the same marks, colours and timing
    const sorted = (f) => Array.from(f.now.g).sort((a, b) => a - b);
    assert.deepEqual(sorted(T64.frame(t)), sorted(G.frame(t)), `t ${t}`);
  }
  assert.deepEqual(galaxy(ARROWS, { tilt: 200 }).frame(3).path, galaxy(ARROWS, { tilt: 80 }).frame(3).path, 'clamped');
  assert.deepEqual(snap(galaxy(ARROWS, { tilt: 'x' }).frame(3)), snap(G.frame(3)), 'non-numeric is the original');
});

test('tilt: camera locked by default while paint flows; exact 24 s loop', () => {
  const a = snap(T64.frame(2)), b = snap(T64.frame(8));
  assert.deepEqual(a.path.slice(0, 1540 * 6), b.path.slice(0, 1540 * 6), 'stars still');
  let moved = 0;
  for (let j = MAIN0; j < T64.n; j++) if (a.path[j * 6 + 4] !== b.path[j * 6 + 4]) moved++;
  assert.ok(moved > 0.9 * (T64.n - MAIN0), `moved ${moved}`);
  const c = snap(T64.frame(26)), d = snap(T64.frame(-22));
  for (const k of Object.keys(a)) { assert.deepEqual(a[k], c[k], k); assert.deepEqual(a[k], d[k], k); }
  const m = galaxy(ARROWS, { tilt: 64, moving: true });
  assert.notDeepEqual(m.frame(0).path.slice(0, 6), m.frame(6).path.slice(0, 6), 'moving trucks explicitly');
});

test('tilt: near (lower) marks drawn larger than far (upper) ones', () => {
  const f = T64.frame(5);
  let near = 0, far = 0, nn = 0, fn = 0;
  for (let j = MAIN0; j < f.n; j++) {
    const s = f.now.size[j], d = (f.now.z[j] - 0.5) * 4; // z = .5 + .25 d
    if (d < -0.4) { near += s; nn++; } else if (d > 0.4) { far += s; fn++; }
  }
  assert.ok(nn > 500 && fn > 500, `${nn} ${fn}`);
  assert.ok(near / nn > 1.25 * (far / fn), `near ${near / nn} far ${far / fn}`);
  const sizes = Array.from(f.now.size.slice(MAIN0), (s, i) => s * (1 + 0.34 * (f.now.z[MAIN0 + i] - 0.5) * 4));
  const base = Array.from(galaxy(ARROWS, { tilt: 0 }).frame(5).now.size.slice(MAIN0));
  sizes.sort((a, b) => a - b); base.sort((a, b) => a - b);
  assert.ok(sizes.every((s, i) => Math.abs(s - base[i]) < 1e-4), 'undoing perspective gives the original sizes');
  let lowY = 0, lowZ = 0, hiY = 0, hiZ = 0; // the lower half of the page is the nearer half
  for (let j = MAIN0; j < f.n; j++) { const y = f.path[j * 6 + 5]; if (y > 0.1) { lowY++; lowZ += f.now.z[j]; } else if (y < -0.3) { hiY++; hiZ += f.now.z[j]; } }
  assert.ok(lowZ / lowY < hiZ / hiY, 'lower is nearer');
});

// trailScale: only the tails (path rows 0 and 1, and long) change
const heads = (f) => { const h = new Float32Array(f.n * 2); for (let j = 0; j < f.n; j++) { h[j * 2] = f.path[j * 6 + 4]; h[j * 2 + 1] = f.path[j * 6 + 5]; } return h; };
const body = (f) => ({ head: heads(f), seen: f.now.seen.slice(), r: f.now.r.slice(), g: f.now.g.slice(), b: f.now.b.slice(), z: f.now.z.slice(), size: f.now.size.slice() });
const ratios = (a, b) => { const out = []; for (let j = 0; j < a.long.length; j++) if (a.long[j] > 1e-4) out.push(b.long[j] / a.long[j]); return out; };
const median = (v) => (v.sort((p, q) => p - q), v[Math.floor(v.length / 2)]);

test('trailScale: default 1, clamped to [.05, 6], non-finite is 1', () => {
  const base = snap(G.frame(7.3));
  for (const ts of [1, undefined, NaN, Infinity, 'x']) assert.deepEqual(snap(galaxy(ARROWS, { trailScale: ts }).frame(7.3)), base, String(ts));
  assert.deepEqual(snap(galaxy(ARROWS, { trailScale: 60 }).frame(3)), snap(galaxy(ARROWS, { trailScale: 6 }).frame(3)), 'upper clamp');
  assert.deepEqual(snap(galaxy(ARROWS, { trailScale: -2 }).frame(3)), snap(galaxy(ARROWS, { trailScale: 0.05 }).frame(3)), 'lower clamp');
});

test('trailScale: heads, colours, visibility, depth and sizes unchanged; tails scale; deterministic', () => {
  for (const ts of [0.21, 0.83, 1.54, 4.3]) {
    const S = galaxy(ARROWS, { trailScale: ts });
    assert.equal(S.n, G.n);
    for (const t of [1.1, 13.7]) {
      const a = G.frame(t), A = body(a), al = a.long.slice(), b = S.frame(t), B = body(b);
      for (const k of Object.keys(A)) assert.deepEqual(B[k], A[k], `ts ${ts} t ${t} ${k}`);
      assert.notDeepEqual(b.long, al, `ts ${ts}: tails change`);
    }
    assert.deepEqual(snap(galaxy(ARROWS, { trailScale: ts }).frame(5.5)), snap(S.frame(5.5)), 'deterministic');
    assert.deepEqual(snap(S.frame(29.5)), snap(S.frame(5.5)), 'exact 24 s loop');
  }
  // stars never trail
  const f = galaxy(ARROWS, { trailScale: 4.3 }).frame(2);
  for (let j = 0; j < 1540; j++) assert.equal(f.long[j], 0);
});

test('trailScale: short trails shrink by it; long ones keep a stable 40% of short particles', () => {
  const t = 9.2, one = snap(G.frame(t));
  const fine = median(ratios(one, snap(galaxy(ARROWS, { trailScale: 0.5 }).frame(t))));
  assert.ok(Math.abs(fine - 0.5) < 0.05, `median ratio ${fine}`);
  const tide = ratios(one, snap(galaxy(ARROWS, { trailScale: 4.3 }).frame(t)));
  const short = tide.filter((r) => r < 2).length / tide.length, long = tide.filter((r) => r > 3.4).length / tide.length;
  assert.ok(short > 0.3 && short < 0.55, `short ${short}`);
  assert.ok(long > 0.35, `long ${long}`);
  // projected 2D lengths are not proportional (foreshortening, curved offset strokes): instead every
  // row's long is exactly its projected path length, tail->mid + mid->head
  const f = galaxy(ARROWS, { trailScale: 4.3 }).frame(t);
  for (let j = 0; j < f.n; j++) {
    const o = j * 6, p = f.path;
    const len = Math.hypot(p[o + 2] - p[o], p[o + 3] - p[o + 1]) + Math.hypot(p[o + 4] - p[o + 2], p[o + 5] - p[o + 3]);
    assert.ok(Math.abs(f.long[j] - len) < 1e-6, `row ${j}: long ${f.long[j]} vs path ${len}`);
  }
});

test('flecks: mostly dots among a few long strokes; heads unchanged', () => {
  const t = 9.2, one = snap(G.frame(t)), a = G.frame(t), A = heads(a);
  const F = galaxy(ARROWS, { trailScale: 3.6, flecks: true }), b = F.frame(t);
  assert.equal(F.n, G.n);
  assert.deepEqual(heads(b), A, 'same heads');
  const r = ratios(one, snap(b));
  const long = r.filter((v) => v > 2).length / r.length;
  assert.ok(median(r) < 0.25, `median ratio ${median(r)}`);
  assert.ok(long >= 0.1, `long ${long}`);
});

test('trailScale: core arcs stay within .52 rad', () => {
  // dth is .1 to .3: at 5.2 every full-scale arc already reaches the .52 cap, so going to 6 leaves
  // those ~60% of the 2480 heart marks exactly as they were, while every arm tail still grows
  const a = snap(galaxy(ARROWS, { trailScale: 6 }).frame(4)), b = snap(galaxy(ARROWS, { trailScale: 5.2 }).frame(4));
  let same = 0, grew = 0;
  for (let j = MAIN0; j < a.long.length; j++) {
    if (!(b.long[j] > 1e-5)) continue;
    if (Math.abs(a.long[j] - b.long[j]) < 1e-6) same++; else if (a.long[j] > b.long[j]) grew++;
  }
  assert.ok(same > 1200 && same < 2480, `capped core arcs ${same}`);
  assert.ok(grew > 10 * same, `arm tails grew ${grew}`);
});

test('palette: blue/cyan and gold clusters, no white blob at the heart', () => {
  const f = G.frame(4);
  let blue = 0, gold = 0, white = 0;
  for (let j = 0; j < f.n; j++) {
    if (f.now.seen[j] < 0.3) continue;
    const r = f.now.r[j], g = f.now.g[j], b = f.now.b[j];
    if (b > r + 40) blue++; else if (r > b + 50) gold++;
    if (r > 250 && g > 250 && b > 250) white++;
  }
  assert.ok(blue > 1500 && gold > 1500, `blue ${blue} gold ${gold}`);
  assert.equal(white, 0);
});

// finger currents (gestures.js) on the galaxy, as galaxy-viewer.js wires them: the head is the particle
const ring = (cx, cy, r, k = 64) => Array.from({ length: k + 1 }, (_, i) => [cx + r * Math.cos((i / k) * Math.PI * 2), cy + ((r * 4) / 3) * Math.sin((i / k) * Math.PI * 2)]);
const sweep = (x0, y0, x1, y1, k = 40) => Array.from({ length: k + 1 }, (_, i) => [x0 + ((x1 - x0) * i) / k, y0 + ((y1 - y0) * i) / k]);
const CIRCLE = [{ points: ring(486 / 960, 336 / 720, 0.16), loop: true }]; // round on the tilted disc's centre
const OPEN = [{ points: sweep(0.25, 0.42, 0.8, 0.6) }];
const OVERLAP = [OPEN[0], CIRCLE[0]];
const STROKES = { circle: CIRCLE, open: OPEN, overlap: OVERLAP };
const LENGTHS = [{ trailScale: 1 }, { trailScale: 0.21 }, { trailScale: 4.3 }, { trailScale: 3.6, flecks: true }];
const fieldFor = (S, strokes) => gestureField(Array.from({ length: S.n }, () => ({ kind: 'sky_base' })), 1.2, 0.9, strokes, { period: 24 });
const rowLen = (p, j) => { const o = j * 6; return Math.hypot(p[o + 2] - p[o], p[o + 3] - p[o + 1]) + Math.hypot(p[o + 4] - p[o + 2], p[o + 5] - p[o + 3]); };

test('gestures: the galaxy names its head as the gesture anchor', () => {
  assert.equal(G.frame(0).gestureAnchor, 2);
  assert.equal(galaxy(ARROWS, { tilt: 64, trailScale: 4.3, flecks: true }).frame(3).gestureAnchor, 2);
});

test('gestures: carried heads and visibility do not depend on trail length (circle, open line, overlap; still and moving)', () => {
  for (const moving of [false, true]) {
    const scenes = LENGTHS.map((o) => galaxy(ARROWS, { tilt: 64, moving, ...o }));
    for (const [name, strokes] of Object.entries(STROKES)) {
      const fields = scenes.map((S) => fieldFor(S, strokes));
      assert.equal(fields[0].strokes, strokes.length, `${name} strokes`);
      for (const t of [0.4, 7.3, 15.95, 23.6]) {
        const ref = fields[0](scenes[0].frame(t), t), H = heads(ref), V = ref.now.seen.slice(), Z = ref.now.z.slice();
        for (let s = 1; s < scenes.length; s++) {
          const f = fields[s](scenes[s].frame(t), t), tag = `${name} moving ${moving} ${JSON.stringify(LENGTHS[s])} t ${t}`;
          assert.deepEqual(heads(f), H, `${tag}: heads`);
          assert.deepEqual(f.now.seen, V, `${tag}: seen`);
          assert.deepEqual(f.now.z, Z, `${tag}: z`);
          // rigid: every carried mark keeps its exact painted length
          for (let j = 0; j < f.n; j += 7) assert.ok(Math.abs(rowLen(f.path, j) - f.long[j]) < 2e-5, `${tag}: row ${j} length`);
        }
      }
    }
  }
});

test('gestures: a midpoint anchor would tie motion to trail length (why the head is named)', () => {
  const a = galaxy(ARROWS, { tilt: 64 }), b = galaxy(ARROWS, { tilt: 64, trailScale: 4.3 });
  const fa = fieldFor(a, OVERLAP), fb = fieldFor(b, OVERLAP), t = 7.3;
  const A = a.frame(t), B = b.frame(t);
  delete A.gestureAnchor; delete B.gestureAnchor; // the old default: sampled and turned at the midpoint
  const ha = heads(fa(A, t)), hb = heads(fb(B, t));
  A.gestureAnchor = 2; B.gestureAnchor = 2; // (restore the reused frame objects)
  assert.notDeepEqual(ha, hb);
});

test('gestures: currents really carry the heads and the subject responds', () => {
  const S = galaxy(ARROWS, { tilt: 64 }), [cx, cy] = page(486, 336);
  for (const [name, strokes] of Object.entries(STROKES)) {
    const field = fieldFor(S, strokes);
    for (const t of [3.1, 11.7]) {
      const H0 = heads(S.frame(t)), f = field(S.frame(t), t), H1 = heads(f);
      let moved = 0, far = 0, main = 0;
      for (let j = MAIN0; j < f.n; j++) {
        if (f.now.seen[j] < 0.05) continue;
        main++;
        const d = Math.hypot(H1[j * 2] - H0[j * 2], H1[j * 2 + 1] - H0[j * 2 + 1]);
        if (d > 2 * PX) moved++;
        if (d > 20 * PX) far++;
      }
      assert.ok(moved > 0.08 * main,`${name} t ${t}: moved ${moved} of ${main}`);
      assert.ok(far > 200, `${name} t ${t}: carried far ${far}`);
    }
  }
  // the circle turns the disc about its centre: visible heads near the nucleus change angle
  const field = fieldFor(S, CIRCLE), t = 5;
  const H0 = heads(S.frame(t)), f = field(S.frame(t), t), H1 = heads(f);
  let turned = 0, near = 0;
  for (let j = MAIN0; j < f.n; j++) {
    const x0 = H0[j * 2] - cx, y0 = H0[j * 2 + 1] - cy;
    if (f.now.seen[j] < 0.05 || Math.hypot(x0, y0) > 0.25) continue;
    near++;
    const a = Math.atan2(H1[j * 2 + 1] - cy, H1[j * 2] - cx) - Math.atan2(y0, x0);
    if (Math.abs(Math.atan2(Math.sin(a), Math.cos(a))) > 0.05) turned++;
  }
  assert.ok(near > 500 && turned > 0.5 * near, `turned ${turned} of ${near}`);
});

test('gestures: deterministic, an exact 24 s loop and a seamless seam on the galaxy', () => {
  for (const moving of [false, true]) {
    const opts = { tilt: 64, moving, trailScale: 3.6, flecks: true };
    const S = galaxy(ARROWS, opts), field = fieldFor(S, OVERLAP);
    const at = (t) => { const f = field(S.frame(t), t); return { h: heads(f), s: f.now.seen.slice() }; };
    const a = at(6.25);
    assert.deepEqual(at(30.25), a, 'loop +24');
    assert.deepEqual(at(-17.75), a, 'loop -24');
    const S2 = galaxy(ARROWS, opts), f2 = fieldFor(S2, OVERLAP)(S2.frame(6.25), 6.25);
    assert.deepEqual({ h: heads(f2), s: f2.now.seen.slice() }, a, 'fresh scene and field');
    // across the seam heads move no more than across any ordinary step of the same length
    const jump = (p, q) => {
      const v = [];
      for (let j = MAIN0; j < p.h.length / 2; j++) if (Math.min(p.s[j], q.s[j]) > 0.05) v.push(Math.hypot(q.h[j * 2] - p.h[j * 2], q.h[j * 2 + 1] - p.h[j * 2 + 1]));
      v.sort((x, y) => x - y);
      return v[Math.floor(0.99 * (v.length - 1))];
    };
    const dt = 1 / 30, seam = jump(at(24 - dt), at(0));
    let ordinary = 0;
    for (const t of [2, 9, 13, 19]) ordinary = Math.max(ordinary, jump(at(t), at(t + dt)));
    assert.ok(seam < 1.5 * ordinary + PX, `moving ${moving}: seam ${seam / PX}px vs ${ordinary / PX}px`);
  }
});
