// A self-test for rng.js with no Node: run it with macOS's JavaScriptCore,
//   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc -m libs/spices/js/rng.test.js
// or import it from a page. Prints "rng: ok" or throws with what differs.
//
// The seed vectors come from Engine/Tests/LayerThingEngineTests/MetalSourceTests.swift
// (seedHashIsStable), where the engine pins MetalSource.seedFloats.

import { rng, rng_hash, rng_seedFloats } from "./rng.js";

const say = typeof print === "function" ? print : console.log;
const f32 = (n) => Math.fround(Math.fround(n) / Math.fround(65535));
const vectors = {
  "a1": [17703, 46405, 4871, 2204],
  "": [8997, 33826, 40164, 52210],
  "riso": [46718, 63593, 17439, 45595],
};

const failures = [];
for (const [seed, parts] of Object.entries(vectors)) {
  const want = parts.map(f32);
  const got = rng_seedFloats(seed);
  if (got.length !== 4 || got.some((v, i) => v !== want[i])) {
    failures.push(`rng_seedFloats(${JSON.stringify(seed)}) = ${got} but the engine gives ${want}`);
  }
}
for (const seed of ["a", "zz9", "a very long seed string", "é", "🌀"]) {
  const got = rng_seedFloats(seed);
  if (got.some((v) => !(v >= 0 && v <= 1))) failures.push(`rng_seedFloats(${JSON.stringify(seed)}) = ${got} is outside 0..1`);
}
if (rng_hash("a1") !== rng_hash("a1") || rng("a1", "p")() !== rng("a1", "p")()) failures.push("rng is not repeatable");

if (failures.length) throw new Error("rng: " + failures.join("; "));
say("rng: ok");
