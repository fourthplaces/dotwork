// A source of chance that says the same things in the same order every time: so that a test, or
// two runs of a measuring script, can be set side by side.
export const sameChance =
  (seed = 31) =>
  () =>
    (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;
