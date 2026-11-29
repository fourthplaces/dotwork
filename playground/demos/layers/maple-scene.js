// A Japanese maple in autumn, with leaves falling. Craig: "Can we add a scene with a japanese 3d maple + fall colors +
// falling leaves?" Plain data, from the back of the stage to the front.
//
// THE TREE IS ONE PAINTING, made from a doodle with a stroke group for each part: a trunk that forks, and three clouds of
// leaves (doodles/maple.png). Each part is a layer of its own ("only"), at its own depth: one cloud behind the trunk, one
// level with it, one in front, each swelling toward the viewer in its middle. So the tree has depth; tilt the view to see.
// Each cloud sways a little about the place where its limb meets it, and its strokes slide along the brush's way.
//
// A FEW LEAVES FALL, one at a time, slowly. Craig: "It should be a lot more subtle than this. It looks just totally
// chaotic right now. I want like very few leaves to fall at a time ... Everything should feel much more zen."
// Each is the one small painting of a leaf, on a layer of its own, with an arrow drawn from where it hangs down to the
// ground, winding from side to side as a leaf does (rule 6). It is let go at the ground and starts again at the top. Five
// leaves, each at its own slow speed, so that they do not keep time.
// A leaf is STRUNG OUT along its arrow and each of its particles drifts a little (vary), so it comes down as a short
// line that follows its path and bends with it, like a leaf catching the wind, and not as a lump. Nothing else in the scene moves much: the sky turns
// very slowly, the clouds of leaves barely sway, and the paint slides only a little.
// (Tried before this and taken out: eight large leaves and a drift of specks; the tree shedding its leaves, which fell
// like shooting stars; and whole clouds of leaves streaming down, which was chaos.)
const MAPLE_LAYERS = typeof MAPLE_TREE === 'undefined' || typeof AUTUMN === 'undefined' ? null : (() => {
  const tree = MAPLE_TREE.tree, where = { size: 1.0, at: [0.12, -0.06] };
  const cloud = (part, depth, about, pace) => ({ id: 'maple_' + part, label: 'leaves, ' + part, painting: tree, only: part, ...where, depth, swell: 0.16, density: 2.2,
    swing: { about, angle: 0.012, pace: pace * 0.5 }, stroke: 0.2 });
  // A falling leaf: where it starts, how far back, how fast, and which way it winds first (1 or -1). The path is in the
  // leaf's own painting's measure: about a dozen of its heights down.
  const leaf = (n, x, y, depth, speed, wind) => ({ id: 'leaf_' + n, label: 'a falling leaf', painting: AUTUMN.leaf, size: 0.1, at: [x, y], depth, density: 4,
    arrows: [{ speed, strung: 0.1, vary: 1, path: [[0.5, 0.5], [0.5 + 1.5 * wind, 2.8], [0.5 - 1.2 * wind, 5.4], [0.5 + 1.4 * wind, 8.0], [0.5 - 0.6 * wind, 10.6], [0.5 + 0.3 * wind, 13.0]] }] });
  return { wide: 2.4, layers: [
    { id: 'sky',    label: 'the sky',    painting: PAINTINGS_STARRY.sky, depth: 1.4, size: 1.35, at: [0, -0.3], density: 0.5, arrows: SWIRLS.map(a => ({ ...a, speed: a.speed * 0.3 })) },      // the sky turns very slowly
    { id: 'ground', label: 'the ground', painting: AUTUMN.ground, depth: 0.35, lies: { far: 2.3, near: -1.6 }, size: 1.3, at: [0, 0.4], density: 0.45, stroke: 0.15 },
    cloud('left', 0.45, [0.36, 0.42], 0.07),
    { id: 'maple_trunk', label: 'the trunk', painting: tree, only: 'trunk', ...where, depth: 0, density: 4 },
    cloud('top', 0.05, [0.52, 0.34], 0.06),
    cloud('right', -0.4, [0.68, 0.44], 0.08),
    leaf(1, -0.45, -0.3, 0.45, 0.028, 1), leaf(2, 0.1, -0.5, 0.05, 0.022, -1), leaf(3, 0.62, -0.28, -0.35, 0.026, 1), leaf(4, -0.12, -0.2, -0.6, 0.019, -1), leaf(5, 0.4, -0.4, 0.2, 0.024, 1),
  ] };
})();
