// Written by hand at Craig's word: a path that branches like a river into its delta, or a tree of the animal kingdom.
// It is ONE shape with one arrow, and the arrow forks: a trunk, two limbs, four branches, eight twigs. A particle runs
// up the trunk, and as it comes toward each fork it picks, by chance, which way to go. Each line asks for its own
// colour, so a particle turns colour as it takes a branch. (An earlier version was eight separate lines laid side by side.)
const BRANCHING = (() => {
  const X = 0.68, P = (x, y, z) => [+(x * X).toFixed(3), y, z];      // drawn in to fit the view
  const twig = (mid, tip, particle) => ({ path: [P(...mid), P(...tip)], particle });
  const tree = { particle: 0, path: [P(-3.6, 0.12, 0.4), P(-2.3, 0.12, 0.4), P(-1.0, 0.12, 0.4)], then: [
    { particle: 1, path: [P(-0.55, -0.1, 0.48), P(-0.15, -0.26, 0.55)], then: [
      { particle: 3, path: [P(0.3, -0.42, 0.63), P(0.65, -0.52, 0.7)], then: [twig([1.2, -0.63, 0.78], [1.7, -0.72, 0.85], 3), twig([1.2, -0.48, 0.65], [1.75, -0.44, 0.6], 4)] },
      { particle: 4, path: [P(0.3, -0.18, 0.5), P(0.65, -0.12, 0.45)], then: [twig([1.15, -0.17, 0.5], [1.65, -0.2, 0.55], 4), twig([1.1, -0.04, 0.37], [1.55, 0.02, 0.3], 5)] } ] },
    { particle: 2, path: [P(-0.55, 0.32, 0.32), P(-0.15, 0.48, 0.25)], then: [
      { particle: 6, path: [P(0.25, 0.38, 0.28), P(0.55, 0.3, 0.3)], then: [twig([1.05, 0.24, 0.35], [1.55, 0.2, 0.4], 6), twig([1.1, 0.37, 0.22], [1.65, 0.42, 0.15], 7)] },
      { particle: 7, path: [P(0.25, 0.62, 0.17), P(0.55, 0.72, 0.1)], then: [twig([1.0, 0.68, 0.15], [1.45, 0.64, 0.2], 7), twig([1.05, 0.82, 0.02], [1.55, 0.9, -0.05], 8)] } ] } ] };
  return { label: 'A path that branches', shapes: [
    { id: 'tree', label: 'the path, forking three times', density: 3, tight: true, width: 0.004,
      particles: ['snow', 'gold', 'water', 'ember', 'rose', 'violet', 'leaf', 'green', 'mist'], arrow: { tree, speed: 0.24 } } ] };
})();
if (typeof module !== 'undefined') module.exports = BRANCHING;
