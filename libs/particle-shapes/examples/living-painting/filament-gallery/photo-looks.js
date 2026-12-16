// The photos edition's further Brushwork styles: entries of ../filters.js, by their own keys,
// beside the gallery's Filament, Oil and Dots (scenes.js).
import { FILTERS } from '../filters.js';

export const PHOTO_LOOKS = [
  'study:fine', 'study:flowing', 'study:impasto', 'study:living', 'painted', 'brushed',
];

const TUNING = {
  'study:fine': { wideBy: 1.0, strength: 1.15 },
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
