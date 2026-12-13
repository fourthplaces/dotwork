// The photos edition's four source photographs, in the order they hang:
// [id (the file <id>.jpg in the art dir), title, credit, source page].
const FILE = 'https://commons.wikimedia.org/wiki/File:';

export const PHOTOS = [
  ['Maple', 'October Light', 'C. E. Price', `${FILE}Red_maple_tree_in_autumn_fall.jpg`],
  ['Green', 'Bridal Veil', 'Tim Mossholder', `${FILE}Green_cascade_in_Bridal_Veil_Falls_%28Unsplash%29.jpg`],
  ['Merced', 'Along the Merced', 'Jon Sullivan', `${FILE}El_capitan_and_merced_river_in_Yosemite_park.jpg`],
  ['Prairie', 'Before the Rain', 'National Park Service', `${FILE}June_2006_rain_on_the_prairie_%280577e1ea-8448-4378-af63-74b6f60edeb3%29.jpg`],
];

// Each photograph's particle layers that can be hidden, by scene id: the names photos.js knows.
export const PHOTO_LAYERS = {
  Maple: ['sky', 'branches', 'leaves'],
  Green: ['rocks', 'foliage', 'fall', 'spray', 'outflow'],
  Merced: ['sky', 'granite', 'trees', 'river', 'reflections'],
  Prairie: ['sky', 'clouds', 'field', 'blades'],
};
