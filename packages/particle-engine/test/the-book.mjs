// THE BOOK ITSELF, for the tests that are held on its real scenes: its pictures, the valley and the
// sea (pages 8 and 9), and a change from the one to the other. Made once for each test file.
import { bookOf, change, riverBetween } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import {
  paced
} from './by-hand.mjs';

const written = await readInNode();
// The book, with fewer dots than a full page; its valley and its sea; and the turn between them.
const book = bookOf(written, { rate: 60, budget: 12000 });
const valley = book.picture(7),
  sea = book.picture(8),
  toSea = change(
    valley,
    sea,
    { ticks: 240, river: (from, to) => riverBetween(from, to, 7), paces: paced },
    30
  );
// One step of how much of a dot is here: what a tick is of the time a dot takes to come or go.
// (The book here counts 60 ticks a second.)
const STEP = 1 / book.rate / book.comes + 1e-3;
// A shorter turn between the same two, set out later: for the strokes' tests.
const longer = change(
  valley,
  sea,
  { ticks: 120, river: (from, to) => riverBetween(from, to, 7), paces: paced },
  400
);

export {
  written,
  book,
  valley,
  sea,
  toSea,
  STEP,
  longer
};
