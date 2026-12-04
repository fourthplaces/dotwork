// Checks the bridge's port of the engine's StateMachine, curves and Dials.clamp against the
// engine's own answers. Run with Node or macOS's JavaScriptCore:
//   node libs/bridge/states.test.js
//   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m libs/bridge/states.test.js
// Prints "states: ok" with the counts, or throws with the first differences.
//
// states.vectors.json holds each case (a look, its inputs, input events, base values and times)
// with the values and layer states the engine's StateMachine.evaluate gave for it, plus curve
// samples and Dials.clamp results. It was written by a throwaway Swift program that imports the
// built LayerThingEngine and runs every case; nothing here regenerates it. When the engine's
// rules change, generate it again the same way.
//
// JavaScriptCore must match the Swift vectors exactly. Node/V8 uses different libm
// implementations for exp/cos/sin: allow at most four relative machine epsilons
// for state/curve results there. Dial clamping remains exact on every runtime.

const here = (name) => import.meta.url.replace(/^file:\/\//, "").replace(/[^/]*$/, "") + name;
const say = typeof print === "function" ? print : console.log;
const isNode = typeof process !== "undefined" && Boolean(process.versions?.node);
const readText = isNode ? (await import("node:fs")).readFileSync : (path) => readFile(path);
if (isNode) await import("./layerthing.js");
else load(here("layerthing.js"));
const { evaluate, clamp, curve, parseCurve } = globalThis.layerthingStates;
const vectors = JSON.parse(readText(here("states.vectors.json"), "utf8"));

const failures = [];
let checks = 0;
const show = (v) => JSON.stringify(v);
const equal = (a, b, exact = false) => {
  if (typeof a === "number" && typeof b === "number") return a === b || (Number.isNaN(a) && Number.isNaN(b)) ||
    (!exact && isNode && Number.isFinite(a) && Number.isFinite(b) &&
     Math.abs(a - b) <= 4 * Number.EPSILON * Math.max(1, Math.abs(a), Math.abs(b)));
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return a === b;
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every((k) => k in b && equal(a[k], b[k], exact));
};
const expectEqual = (got, want, what, exact = false) => {
  checks += 1;
  if (!equal(got, want, exact)) failures.push(`${what}: got ${show(got)}, engine ${show(want)}`);
};

for (const c of vectors.cases) {
  c.runs.forEach(({ run, expect }, i) => {
    for (const want of expect) {
      const got = evaluate(c.look, { inputs: run.inputs, events: run.events, time: want.time, base: run.base });
      const what = `${c.name}, run ${i + 1}, t=${want.time}`;
      for (const id of new Set([...Object.keys(got.values), ...Object.keys(want.values)])) {
        expectEqual(got.values[id], want.values[id], `${what}, ${id}`);
      }
      expectEqual(got.layers, want.layers, `${what}, layers`);
    }
  });
}

for (const { curve: name, known, samples } of vectors.curves) {
  expectEqual(parseCurve(name) !== null, known, `curve ${show(name)} known`);
  const f = curve(name);
  for (const [t, y] of samples) expectEqual(f(t), y, `curve ${show(name)} at ${t}`);
}

for (const { spec, cases } of vectors.clamps) {
  for (const [value, want] of cases) expectEqual(clamp(spec, value), want, `clamp ${show(spec)} ${show(value)}`, true);
}

if (failures.length) {
  throw new Error(`states: ${failures.length} of ${checks} checks differ:\n` + failures.slice(0, 40).join("\n"));
}
say(`states: ok (${checks} checks)`);
