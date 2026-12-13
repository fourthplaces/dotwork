// THE CARD'S CHECKS: which pages they are, how near the card must be to the processor, and how a
// page is judged. Said once, for the pages themselves, for the page that runs them all
// (index.html) and for the command that runs them with no window (run.mjs).
//
// Each is a page that puts into its title how many of its lines said yes.
export const CHECKS = [
  ['painter-test.html', 'the drawing'],
  ['card-test.html', 'the card, asked'],
  ['card-scene-test.html', 'a scene on the card, against the processor'],
  ['card-change-test.html', 'a change on the card, against the processor'],
  ['card-strokes-test.html', 'the strokes on the card, against the processor'],
  ['card-picture-test.html', 'the picture from the card, against the picture from the processor'],
  ['card-wind-test.html', 'a turn’s wind on the card, against the processor']
];
// HOW NEAR THE CARD MUST BE TO THE PROCESSOR to be the same:
//   place    a ten-thousandth of the page, for where a dot is, and for a stroke's places and length
//   look     a thousandth of the way from dark to light, for a colour, a size, and how much is seen
//   age      so much of a tick, for how long a dot has been
//   screen   so many of 255, for a colour of one dot of the screen, in a picture painted
export const NEAR = { place: 1e-4, look: 1e-3, age: 0.05, screen: 6 };
// A CHECK HAS SAID YES if its title begins "all so many yes", and more than none: a page that
// looked at nothing has not said yes; nor has one that has not finished, or was not there.
export const saidYes = title => /^all [1-9]\d* yes\b/.test(title || '');
// (whether it has said anything yet: a title of a page still working says neither)
export const hasSaid = title => /\b(yes|NO)\b/.test(title || '');

// WHAT THE CARD REFUSES: every limit it has, by the words it says. Each is said plainly when the
// thing is made, and leaves nothing of the thing on the card. Each is provoked by a page
// (card-scene-test.html, by its name here), but one that is a device's and cannot be. That the
// card refuses nothing that is not listed here is held by test/refused.test.mjs.
export const REFUSED = [
  ['made', 'a thing that does not say what it is made of', /does not say what it is made of/],
  ['sum', 'a shape the card has no sum for', /has no sum for the shape/],
  ['swings', 'a shape with more than four swings', /more swings than the card is given room for/],
  ['members', 'a shape that may show more than 65,535 dots', /more dots than the card can take/],
  ['places', 'a change drawn toward more than 32 places', /more places than the card has room/],
  ['grid', 'a grid bigger than this graphics card can hold', /This graphics card cannot hold/],
  ['device', 'a device that cannot write whole numbers into a sheet', /cannot write a sheet of whole/]
];
// (which of them no page can provoke: it is the device's own)
export const OF_THE_DEVICE = ['device'];
