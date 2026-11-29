// THE CAST: the entities that go all the way through a story, each said once, with its versions.
//
// An entity has VERSIONS: each a picture of it doing one thing, which may move within itself. A beat says which it is
// shown as, where, how large, and which way it faces. (Craig, 21 November: "I may have a bird. I define the first
// version of the bird ... a side profile ... a fourth version where it's drinking water.")
//   paint     its paint is its own: never thinned to make room; counted at the size said, so it is the same particles
//             whatever size it is shown; and, with "as", the same amount of paint in every version of it
//   arc       going from where it is to where the next beat has it, it goes on a low arc, as a bird flies
//             (without, level, as a boat goes on water)
// The doodle for the side view of the bird is a stand-in by Claude.
const CAST = (() => {
  const wings = (angle, pace) => [{ part: 'left', about: [0.451, 0.52], angle, pace, phase: 0, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -angle, pace, phase: 0, lag: 0.25 }];
  const wing = (angle, pace) => [{ part: 'wing', about: [0.5, 0.5], angle, pace, phase: 0, lag: 0.2 }];
  // THE BIRD. Two paintings of her from the front, one from the side. About 900 particles: at 300 she was a scatter of dabs.
  // (She is counted as she is gliding, in every version: the same paint however she is seen. Without that she had 44
  //  fewer dots from the side than from the front; and since a scene's paint is shared out among everything in it, each
  //  time she turned, every hill and tree and the sky was given one or two dots more, out of nothing. Craig, 22
  //  November, of the land between two scenes: "Like they were removed and re-added.")
  const her = { id: 'her', label: 'the bird', density: 4, paint: { size: 0.24, as: 'gliding' }, arc: true, versions: {
    perched: { painting: BIRDS.flat, swing: wings(0.3, 0.3), still: true },       // the plainer painting of her, and her wings held at rest
    lifting: { painting: BIRDS.starry, swing: wings(0.78, 1.25) },                // from the front, beating hard
    gliding: { painting: BIRDS.starry, swing: wings(0.24, 0.3) },                 // the same, hardly beating
    skimming: { painting: BIRDS_SIDE.starry, swing: wing(0.5, 0.8) },             // from the side: she faces right, as painted
    climbing: { painting: BIRDS_SIDE.starry, swing: wing(0.7, 1.3) } } };         // the same from the side, beating hard
  // THE BOAT: ONE BOAT, SEEN FROM SIXTEEN SIDES. Craig, 22 November: "I want you to render different views. Do the
  // sailboat in isolation ... Like you're taking a picture from all different angles."
  // It is one model, built from the one painting of it (layers/tools/boat-model.py), and looked at from each side in
  // turn (layers/tools/model-to-views.py). So every view is the same boat, with the same paint, at the same size.
  //   (Two ways came first. Each side painted from its own doodle was another boat each time. A model made from the
  //    painting by a service was the painting on a thin card.)
  // A VIEW IS NAMED BY WHERE HER BOW POINTS, in degrees: 0, to the left, as she was painted; 90, toward us; 180, to the
  // right; 270, away from us. Her versions are those views ("v000", "v022" ... "v338"). She rocks in all of them.
  const rocks = { about: [0.5, 0.8], angle: 0.05, pace: 0.16 };
  // (She is counted as she is seen three quarters on, in every view: the same paint from every side.)
  const boat = { id: 'boat', label: 'the boat', density: 4, paint: { size: 0.7, as: 'v045' },
    versions: Object.fromEntries(Object.entries(BOAT_VIEWS).map(([view, painting]) => [view, { painting, swing: rocks }])) };
  // The view of her nearest to a way her bow points (in degrees, any number).
  const VIEWS = Object.keys(BOAT_VIEWS).map(v => Number(v.slice(1)));
  const viewAt = degrees => { const d = ((degrees % 360) + 360) % 360; let best = VIEWS[0], least = 999; for (const v of VIEWS) { const off = Math.min(Math.abs(v - d), 360 - Math.abs(v - d)); if (off < least) { least = off; best = v; } } return 'v' + String(best).padStart(3, '0'); };
  // One of the cast, as a beat has it: which version, where, how large, how deep, and which way it faces.
  const as = (thing, version, x, y, size, depth, faces) => ({ ...thing, as: version, at: [x, y], size, depth, ...(faces ? { faces } : {}) });
  return { her, boat, as, viewAt, views: VIEWS };
})();
if (typeof module !== 'undefined') module.exports = CAST;
