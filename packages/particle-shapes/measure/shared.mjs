// WHAT THE MEASURING SCRIPTS SHARE: the engine and the book.
//
// These scripts are not tests. A test says yes or no. These print the numbers that the design
// pages quote (docs/particle-coming-and-going.md, docs/particle-clean.md), so that anyone can run
// them again and see whether a number still holds. Each says at its top what it stands behind.
//
//   npm run measure            all of them (a few minutes)
//   node measure/swap.mjs      one of them
//
// They run in node, and take the engine as a page does: through its front door. They show the
// book as a page does: by the engine's own show (src/show.js), so what is measured is what a page
// plays. A time printed here is close to a browser's on the same machine.
import * as engine from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';

const written = await readInNode();
export { engine };

// The book at a rate, with so many dots to a page (32,000 is about what the book's page has in
// the pane Craig looks at it in).
export const bookOf = (rate, budget = 32000) =>
  engine.bookOf(written, { rate, budget: budget });

// (a source of chance that says the same every run, and how all the stroke is added up: the
// tests' own, so that a script and a test mean the same by them)
export { sameChance, allTheStroke } from '../test/shared.mjs';
