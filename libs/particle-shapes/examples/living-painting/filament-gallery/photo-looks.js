// The photos edition's further Brushwork styles: entries of ../filters.js, by their own keys,
// beside the gallery's Filament, Oil and Dots (scenes.js).
import { FILTERS } from '../filters.js';

export const PHOTO_LOOKS = [
  'study:flowing', 'impasto', 'oil on linen', 'gallery oil', 'gouache studio', 'fine gouache',
  'natural layered', 'watercolour', 'ink', 'chalk', 'blueprint', 'moonlight', 'pointillist', 'mosaic',
];

// A photograph is some 80,000 close-set marks, far more than a book's page. Where a preset would
// close up into one dark or blurred mass at that density, it is thinned here.
const TUNING = {
  // Ink darkens at every overlap: finer, paler strokes. Its two colours are turned about, so that
  // what is dark in the photograph stays dark on the paper.
  ink: { wideBy: 0.6, strength: 0.34, glow: 0, low: [16, 16, 24], high: [232, 230, 226] },
  watercolour: { wideBy: 3.2, strength: 0.22, glow: 0.3 },
  chalk: { wideBy: 1.15 },
  // A wide glow about every mark washes the photograph out.
  moonlight: { glow: 0.15, glowWide: 3 },
  // Its dabs are the dots' small ones here: a little wider, to meet.
  pointillist: { wideBy: 3.1 },
};

// These marks stand where their dot is, so they are painted from the Dots frame.
const STANDING = new Set(['soft', 'ring', 'tile', 'star']);

/** The looks above that take the Dots frame; every other takes the stroke frame. */
export const STANDING_LOOKS = PHOTO_LOOKS.filter((key) => STANDING.has(FILTERS[key].wear.mark));

/**
 * One wear a further look.
 * @param {object} still Style words that keep a frame a function of its time alone.
 */
export function photoWears(still) {
  return Object.fromEntries(PHOTO_LOOKS.map((key) => [key, { ...FILTERS[key].wear, ...TUNING[key], ...still }]));
}
