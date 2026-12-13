/* ============================================================
   CHANCE

   Chance comes from names and numbers: so the same moment, and the same turn, has the same answer however it was
   come to. Whoever wants another chance says another number.

   One place takes a number from the machine: a page turn told neither its chance nor where to take it from
   (turn.js). Nothing else in the engine does, and a test holds that (test/wiring.test.mjs).
   ============================================================ */

// A number from a name: the same name is always the same number.
const seedOf = text => {
  let h = 2166136261;
  for (let k = 0; k < text.length; k++) h = Math.imul(h ^ text.charCodeAt(k), 16777619);
  return h >>> 0;
};
// THE NUMBERS CHANCE IS MIXED WITH, said once: the graphics card and the card's own check of
// chance say the sums below again in their own words, with these numbers (card-scene.js,
// "again"; checks/card-test.html).
//   place   a place's; the first of two numbers; and what makes a whole number its own
//   round   a round's; and the second of two numbers
//   step    the step of a run
//   first, second   what each of two numbers is first moved by
//   last    the last mixing of two numbers
//   whole   how many whole numbers of 32 places of two there are: a chance is one of so many
const MIXED = {
  place: 2654435761,
  round: 2246822519,
  step: 0x6d2b79f5,
  first: 0x9e3779b9,
  second: 0x7f4a7c15,
  last: 3266489917,
  whole: 4294967296
};
// A number from 0 to 1 that two numbers settle between them: the same two, the same answer.
const chanceOf = (a, b) => {
  let h = Math.imul(a ^ MIXED.first, MIXED.place) ^ Math.imul((b | 0) + MIXED.second, MIXED.round);
  h ^= h >>> 15;
  h = Math.imul(h, MIXED.round);
  h ^= h >>> 13;
  h = Math.imul(h, MIXED.last);
  h ^= h >>> 16;
  return (h >>> 0) / MIXED.whole;
};
// A run of numbers from 0 to 1, one at each asking, that a number sets off: the same number, the
// same run. (For making a thing once, where many numbers are wanted in a row.)
const sourceOf = seed => () => {
  seed |= 0;
  seed = (seed + MIXED.step) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / MIXED.whole;
};

// A WHOLE NUMBER'S OWN: another whole number, and a number from 0 to 1, that it alone settles. The
// same number, the same answer. (It is multiplied as any number is, not as a whole one; past a
// few million the two are not the same, and what the book plays now is by this one.)
const ownBitsOf = n => (n * MIXED.place) >>> 0;
const ownOf = n => ownBitsOf(n) / MIXED.whole;
// EACH IN TURN: so many things in a mixed order that a name settles, each once before any twice.
// It gives which one the first asking has, the second ...; and after the last, the first again.
const inTurn = (count, name) => {
  const order = Array.from({ length: count }, (_, i) => i);
  let seed = 7;
  for (const letter of String(name)) seed = (seed * 31 + letter.charCodeAt(0)) >>> 0;
  for (let i = count - 1; i > 0; i--) {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    const j = seed % (i + 1),
      was = order[i];
    order[i] = order[j];
    order[j] = was;
  }
  return nth => order[nth % (count || 1)];
};

// THE CHANCE OF ONE ROUND OF ONE PLACE: a place on a line holds one point after another, and
// where each begins is taken by chance. Which chance depends only on whose it is ("seed"), which
// place, and which round. (The graphics card says the same sum in its own words:
// card-scene.js, "again".)
const roundSource = (seed, place, round) =>
  sourceOf(Math.imul(seed ^ (place + 1), MIXED.place) ^ Math.imul(round, MIXED.round));

// A ROW'S PLAIN CHANCE: the key of a mark whose frame says none, by its row. It is the same at
// every stage (painting, drifting, keeping, carrying over), so such a mark keeps its own.
const plainKey = i => Math.abs((Math.sin(i * 12.9898) * 43758.5453) % 1);

export { MIXED, seedOf, chanceOf, sourceOf, roundSource, ownBitsOf, ownOf, inTurn, plainKey };
