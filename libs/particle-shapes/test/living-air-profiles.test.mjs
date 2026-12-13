import test from "node:test";
import assert from "node:assert/strict";
import { moistAir } from "../examples/living-painting/moist-air.js";
import { CLOUD } from "../examples/living-painting/picture-clouds.js";

const DT = 1 / 24;

/** the same marks in the same places for every weather */
function bank() {
  const x = [], y = [];
  for (const [left, top] of [[200, 120], [940, 160]])
    for (let u = 0; u < 180; u += 4) for (let v = 0; v < 90; v += 4) x.push(left + u), y.push(top + v);
  return { roles: new Uint8Array(x.length).fill(CLOUD), x: Float32Array.from(x), y: Float32Array.from(y), count: x.length };
}
const marks = bank();
const make = config => moistAir({ ...marks, config });
const run = (air, steps) => {
  for (let n = 0; n < steps; n++) air.step(DT, n * DT * 8, null, null, 1, n * DT);
  return air;
};
const snapshot = air => Object.fromEntries(["u", "v", "T", "qv", "ql"].map(k => [k, Array.from(air.state[k])]));
const apart = (a, b) => Math.max(...a.map((value, i) => Math.abs(value - b[i])));
const velocityApart = (a, b) => Math.max(apart(a.u, b.u), apart(a.v, b.v));

test("the stated defaults are exactly the unconfigured air", () => {
  const stated = { humidity: 0.72, lapse: 6.5, shear: 0.9, water: 1, thermals: 9 };
  assert.deepEqual(snapshot(run(make(stated), 120)), snapshot(run(make(), 120)));
});

test("each weather control alone changes how the same marks move", () => {
  const usual = snapshot(run(make(), 120));
  for (const config of [
    { humidity: 0.95 },
    { lapse: 9 },
    { shear: -2 },
    { water: 1.8 },
    { thermals: 3 },
    { inversion: [170, 100] },
  ]) {
    const changed = snapshot(run(make(config), 120));
    assert.ok(velocityApart(changed, usual) > 0.01, JSON.stringify(config));
  }
});

test("humidity moistens only the air, and liquid scales only the droplets", () => {
  const usual = snapshot(make()), humid = snapshot(make({ humidity: 0.95 })), laden = snapshot(make({ water: 1.5 }));
  assert.deepEqual(humid.T, usual.T);
  assert.deepEqual(humid.ql, usual.ql);
  assert.ok(humid.qv.every((q, c) => q >= usual.qv[c]) && apart(humid.qv, usual.qv) > 1e-4);
  assert.deepEqual(laden.T, usual.T);
  assert.deepEqual(laden.qv, usual.qv);
  assert.ok(laden.ql.every((q, c) => Math.abs(q - 1.5 * usual.ql[c]) < 1e-8));
});

test("shear sets which way the upper air outruns the lower", () => {
  const lead = shear => {
    const air = run(make({ shear, heat: 0 }), 1), { nx, ny, u } = air.state;
    const row = j => u.subarray(j * nx, (j + 1) * nx).reduce((sum, a) => sum + a, 0) / nx;
    return row(0) - row(ny - 1);
  };
  assert.ok(lead(4) > lead(0.9) && lead(0.9) > lead(0) && lead(0) > lead(-4));
  assert.ok(lead(4) > 0 && lead(-4) < 0);
});

test("a stable layer stops a rising thermal, and leaves still air still", () => {
  const nothing = { roles: new Uint8Array(0), x: new Float32Array(0), y: new Float32Array(0), count: 0 };
  const rise = config => {
    const air = moistAir({ ...nothing, config }), { nx, T } = air.state;
    for (let j = 30; j < 38; j++) for (let i = 46; i < 54; i++) T[j * nx + i] = 2;
    // upward speed above the thermal (vy < 0 is up); at[n] is after n steps
    const at = [0];
    for (let n = 1; n <= 420; n++) {
      air.step(DT);
      at[n] = -air.sample(500, 180, {}).vy;
    }
    return { peak: Math.max(...at.slice(0, 241)), at };
  };
  const open = rise({}), capped = rise({ inversion: [235, 100] });
  // The cap does not prevent the transient: both thermals shoot up at first,
  // the capped one less far. What it stops is the sustained rise, which
  // reverses early under the stable layer while open air keeps climbing.
  assert.ok(open.peak > 0.1 && capped.peak > 0.1, `peaks: capped ${capped.peak}, open ${open.peak}`);
  assert.ok(capped.peak < open.peak, `peaks: capped ${capped.peak}, open ${open.peak}`);
  const sustained = `step 360: capped ${capped.at[360]}, open ${open.at[360]}`;
  assert.ok(capped.at[360] > 0 && open.at[360] > 0, sustained);
  assert.ok(capped.at[360] < 0.75 * open.at[360], sustained);
  const late = `step 420: capped ${capped.at[420]}, open ${open.at[420]}`;
  assert.ok(capped.at[420] <= 0, late);
  assert.ok(open.at[420] > 0.05, late);

  const still = run(moistAir({ ...nothing, config: { inversion: [235, 100], lapse: 9.5 } }), 120);
  assert.ok(still.state.u.every(a => Math.abs(a) < 1e-6) && still.state.v.every(a => Math.abs(a) < 1e-6));
});

test("controls are clamped and thermals are whole", () => {
  const at = config => snapshot(run(make(config), 24));
  assert.deepEqual(
    at({ humidity: 9, lapse: 99, shear: 99, water: 9, thermals: 99 }),
    at({ humidity: 0.98, lapse: 9.5, shear: 4, water: 1.8, thermals: 22 }),
  );
  assert.deepEqual(
    at({ humidity: 0, lapse: 0, shear: -99, water: 0, thermals: 0 }),
    at({ humidity: 0.45, lapse: 1, shear: -4, water: 0.25, thermals: 2 }),
  );
  assert.deepEqual(at({ thermals: 5.2 }), at({ thermals: 5 }));
});

test("the four cloud scenarios repeat exactly and stay bounded", () => {
  const scenarios = {
    stratus: { humidity: 0.96, lapse: 4, shear: 0.5, water: 0.8, thermals: 3, heat: 0.3, inversion: [180, 100] },
    cumulus: { humidity: 0.7, lapse: 7.5, shear: 0.9, water: 1, thermals: 9, heat: 1.3 },
    altocumulus: { humidity: 0.8, lapse: 6, shear: 3.5, water: 0.6, thermals: 22, heat: 0.7, inversion: [110, 70] },
    towering: { humidity: 0.9, lapse: 9.5, shear: 0.3, water: 1.8, thermals: 5, heat: 2 },
  };
  for (const [name, config] of Object.entries(scenarios)) {
    const air = run(make(config), 1200), first = snapshot(air);
    for (const [k, field] of Object.entries(first)) assert.ok(field.every(Number.isFinite), `${name} ${k}`);
    assert.ok([...first.u, ...first.v].every(a => Math.abs(a) <= 6), name);
    assert.ok(first.T.every(a => Math.abs(a) <= 4), name);
    assert.ok(first.qv.every(a => a >= 0) && first.ql.every(a => a >= 0 && a <= 0.00401), name);
    air.reset();
    assert.deepEqual(snapshot(run(air, 1200)), first, name);
  }
});
