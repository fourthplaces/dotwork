// The living painting's slow rolling waves (examples/living-painting/waves.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { waves } from '../examples/living-painting/waves.js';

const HW = 1.2, PX = HW / 480, P = 12;
const W = waves(HW, P);
const page = (X, Y) => [(X - 480) * PX, (Y - 360) * PX]; // 960x720 px → centred page
const [NX, NY] = page(261, 420), SEAM = page(216, 0)[0];
const o = [0, 0];
const ts = Array.from({ length: 121 }, (_, i) => (i * P) / 120);
const peak = (f) => { let mx = 0, my = 0; for (const t of ts) { f(t); mx = Math.max(mx, Math.abs(o[0])); my = Math.max(my, Math.abs(o[1])); } return [mx / PX, my / PX]; };
const capeAt = (X, Y) => (t) => W.cape(...page(X, Y), t, NX, NY, SEAM, o);

const samplers = {
  cape: (x, y, t) => W.cape(x, y, t, NX, NY, SEAM, o),
  meadow: (x, y, t) => W.meadow(x, y, t, o),
  canopy: (x, y, t) => W.canopy(x, y, t, 3, 0.6, o),
  cloud: (x, y, t) => W.cloud(x, y, t, o),
};

test('every field loops on the period with continuous velocity and reuses out', () => {
  for (const [name, f] of Object.entries(samplers)) {
    for (const [X, Y] of [[130, 520], [180, 470], [600, 200], [820, 650]]) {
      const [x, y] = page(X, Y);
      for (const t of [0, 1.3, 7.9]) {
        const a = f(x, y, t).slice(), b = f(x, y, t + P).slice();
        assert.ok(Math.abs(a[0] - b[0]) < 1e-9 && Math.abs(a[1] - b[1]) < 1e-9, `${name} periodic`);
        assert.equal(f(x, y, t), o, `${name} returns out`);
      }
      // velocity continuity across the loop seam: forward difference at P-h vs 0
      const h = 1e-3, v = (t) => { const a = f(x, y, t).slice(), b = f(x, y, t + h); return [(b[0] - a[0]) / h, (b[1] - a[1]) / h]; };
      const va = v(P - h), vb = v(0);
      assert.ok(Math.hypot(va[0] - vb[0], va[1] - vb[1]) < 1e-2 * HW, `${name} velocity continuous`);
    }
  }
});

test('cape: collar pinned, flying edge billows big, inside smaller, seam soft', () => {
  const [ch, cv] = peak(capeAt(262, 421));
  assert.ok(ch < 0.2 && cv < 0.2, 'collar pinned');
  const [eh, ev] = peak(capeAt(119, 510));
  assert.ok(eh >= 9 && eh <= 14, `edge horizontal ${eh}`);
  assert.ok(ev >= 14 && ev <= 20, `edge vertical ${ev}`);
  const [, iv] = peak(capeAt(175, 490));
  assert.ok(iv >= 3 && iv < ev, `inside vertical ${iv}`);
  const [sh, sv] = peak(capeAt(212, 563));
  assert.ok(sv >= 2 && sv < 8 && sh < 6, `seam hem ${sh} ${sv}`);
  // flies left of a left seam
  let left = 0; for (const t of ts) left = Math.min(left, capeAt(119, 510)(t)[0]);
  assert.ok(left < -5 * PX);
});

test('cape: crest travels neck → hem in ~4 s and never folds over', () => {
  const crest = (X, Y) => { let best = -1, bt = 0; for (let i = 0; i < 1200; i++) { const t = (i * P) / 1200; const v = -capeAt(X, Y)(t)[1]; if (v > best) { best = v; bt = t; } } return bt; };
  const lag = ((crest(130, 515) - crest(215, 455)) % P + P) % P;
  assert.ok(lag > 1.5 && lag < 5, `crest lag ${lag}`);
  const h = 2;
  for (const t of [0, 3, 6, 9]) for (let X = 110; X <= 260; X += 10) for (let Y = 420; Y <= 570; Y += 10) {
    const p = capeAt(X, Y)(t).slice(), a = capeAt(X + h, Y)(t).slice(), b = capeAt(X, Y + h)(t).slice();
    const j00 = 1 + (a[0] - p[0]) / (h * PX), j01 = (b[0] - p[0]) / (h * PX);
    const j10 = (a[1] - p[1]) / (h * PX), j11 = 1 + (b[1] - p[1]) / (h * PX);
    assert.ok(j00 * j11 - j01 * j10 > 0.25, `fold at ${X},${Y},${t}`);
  }
});

test('cape mirrors when the seam is right of the neck', () => {
  for (const t of [0.5, 4, 9.2]) {
    const L = W.cape(NX - 0.2, NY + 0.15, t, NX, NY, NX - 0.1, [0, 0]);
    const R = W.cape(NX + 0.2, NY + 0.15, t, NX, NY, NX + 0.1, [0, 0]);
    assert.ok(Math.abs(L[0] + R[0]) < 1e-12 && Math.abs(L[1] - R[1]) < 1e-12);
  }
});

test('meadow: amplitudes, swell range, crests roll right → left', () => {
  let b = 0, k = 0, s = 0;
  for (let X = 0; X <= 960; X += 20) for (let Y = 360; Y <= 720; Y += 40) for (const t of [0, 2, 4, 6, 8, 10]) {
    const [x, y] = page(X, Y); W.meadow(x, y, t, o);
    b = Math.max(b, Math.abs(o[0])); k = Math.max(k, Math.abs(o[1]));
    const v = W.swell(x, y, t); assert.ok(v >= -1 && v <= 1); s = Math.max(s, v);
  }
  assert.ok(b > 0.24 && b <= 0.3 + 1e-9, `base ${b}`);
  assert.ok(k > 0.14 && k <= 0.19 + 1e-9, `tip ${k}`);
  assert.ok(s > 0.8);
  // s(x + c t) with c > 0 moves left: ∂s/∂t correlates positively with ∂s/∂x
  let corr = 0; const e = 1e-4;
  for (let X = 0; X <= 960; X += 15) for (let Y = 360; Y <= 720; Y += 60) for (const t of [0, 3, 6, 9]) {
    const [x, y] = page(X, Y), s0 = W.swell(x, y, t);
    corr += (W.swell(x, y, t + e) - s0) * (W.swell(x + e, y, t) - s0);
  }
  assert.ok(corr > 0, 'crests roll right → left');
});

test('canopy: 2-3 px inside, 4-6 px outside, clumps differ, spatially smooth', () => {
  const pk = (reach, group) => { let m = 0; for (const t of ts) for (const X of [300, 335, 370, 405, 440]) { W.canopy(...page(X, 250), t, group, reach, o); m = Math.max(m, Math.hypot(o[0], o[1]) / PX); } return m; };
  const inner = pk(0, 0), outer = pk(1, 0);
  assert.ok(inner >= 1.4 && inner <= 3.0, `inner ${inner}`);
  assert.ok(outer >= 3.5 && outer <= 6.1, `outer ${outer}`);
  const a = W.canopy(...page(400, 250), 2, 1, 0.5, [0, 0]), b = W.canopy(...page(400, 250), 2, 2, 0.5, [0, 0]);
  assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) > 0.05 * PX, 'groups jiggle independently');
  const c = W.canopy(...page(401, 250), 2, 1, 0.5, [0, 0]);
  assert.ok(Math.hypot(a[0] - c[0], a[1] - c[1]) < 0.6 * PX, 'no cuts between neighbours');
});

test('cloud: broad orbit 12-18 px by 5-9 px, never static', () => {
  for (const [X, Y] of [[100, 80], [480, 150], [850, 60], [300, 240]]) {
    const [h, v] = peak((t) => W.cloud(...page(X, Y), t, o));
    assert.ok(h >= 11.9 && h <= 18.1, `h ${h}`);
    assert.ok(v >= 4.9 && v <= 9.1, `v ${v}`);
    for (const t of ts) {
      const a = W.cloud(...page(X, Y), t, [0, 0]), b = W.cloud(...page(X, Y), t + 0.05, [0, 0]);
      assert.ok(Math.hypot(b[0] - a[0], b[1] - a[1]) / PX > 0.05, 'moving');
    }
  }
});
