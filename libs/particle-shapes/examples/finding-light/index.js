// Finding Light example books & scenes for @dotwork/particle-shapes.
// Pure self-contained ES modules + plain JSON books (zero external dependencies).

export { createHillBook } from './hill-book.js';
export { createEddyBook } from './eddy-book.js';
export { createReflectionsBook } from './reflections-book.js';
export { createEntitiesBook } from './entities-book.js';
export { createSketchesBook } from './sketches-book.js';
export { createHillsideGestures } from './hillside-gestures.js';
export * as entities from './entities.js';
export * as paintLayer from './paint-layer.js';

export const FINDING_LIGHT_EXAMPLES = [
  {
    id: 'hill-wind',
    title: 'Hill & Uphill Wind',
    kind: 'js',
    entry: './hill-book.js',
    exportName: 'createHillBook',
    scenes: ['Hill & Wind', 'Ridge, Near', 'Rising Gusts', 'Starry Ascent'],
  },
  {
    id: 'reflections',
    title: 'Reflections & Tree of Light',
    kind: 'js',
    entry: './reflections-book.js',
    exportName: 'createReflectionsBook',
    scenes: ['Phasing Orb', 'Overlap & Thread', 'Rippling Mandala', 'Water Coin', 'Tree of Light'],
  },
  {
    id: 'entities',
    title: 'Primitives & Paint Layer Lab',
    kind: 'js',
    entry: './entities-book.js',
    exportName: 'createEntitiesBook',
    scenes: ['Two Meeting', 'Flower of Life (3D)', 'Floating Spheres (XYZ)', 'Paint Layer (3D)'],
  },
  {
    id: 'sketches',
    title: 'Living Sketchbook',
    kind: 'js',
    entry: './sketches-book.js',
    exportName: 'createSketchesBook',
    scenes: [
      'Pure Yang & Yin',
      'Earth in the Meeting',
      'Source Horizon',
      'Ego & Subconscious',
      'No Self',
      'Idea → Forms',
      'Collective Star',
    ],
  },
  {
    id: 'river-eddies',
    title: 'River & Two-Boulder Eddies',
    kind: 'js',
    entry: './eddy-book.js',
    exportName: 'createEddyBook',
    scenes: ['River & Eddies', 'Upper Eddy, Near', 'Lower Eddy, Near'],
  },
  {
    id: 'hillside-gestures',
    title: 'Wind on the Hillside',
    kind: 'js',
    entry: './hillside-gestures.js',
    exportName: 'createHillsideGestures',
    scenes: ['breeze'],
  },
  {
    id: 'boat-and-waves',
    title: 'The Boat and the Gull',
    kind: 'json',
    entry: './boat-and-waves.book.json',
    scenes: 6,
  },
  {
    id: 'gull-story',
    title: 'The Gull Who Went With the Leaves',
    kind: 'json',
    entry: './the-gull.json',
    storyEntry: './the-gull-story.json',
    scenes: 12,
  },
];
