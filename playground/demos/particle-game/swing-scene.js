// A trial, written by hand: a bird whose wings swing. Each wing's dots are marked as a part (the fifth number), and the
// shape says that the part turns about a line along the body, to and fro. Nothing else is said; the engine does the rest.
const SWING_SCENES = (() => {
  let s = 4211; const R = () => { s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  // A bird facing +x: a body, and two wings out along z, a little lifted. Part 1 is the wing toward the viewer, part 2 the far one.
  const bird = (id, at, size, pace, phase, arrow) => { const dots = [];
    for (let i = 0; i < 2600; i++) {
      if (R() < 0.28) { const a = R() * 6.283, r = Math.sqrt(R()), u = R() * 2 - 1, w = Math.sqrt(1 - u * u);
        dots.push([at[0] + u * 0.24 * size, at[1] + Math.sin(a) * r * w * 0.05 * size, at[2] + Math.cos(a) * r * w * 0.06 * size, 0, 0]); }
      else { const side = R() < 0.5 ? -1 : 1, t = Math.sqrt(R()), chord = (1 - 0.75 * t) * 0.2 * size;
        dots.push([at[0] - t * 0.14 * size + (R() - 0.3) * chord, at[1] - t * 0.05 * size + (R() - 0.5) * 0.015 * size, at[2] + side * t * 0.5 * size, 1, side < 0 ? 1 : 2]); }
    }
    const hinge = [[at[0] - 0.2 * size, at[1], at[2]], [at[0] + 0.2 * size, at[1], at[2]]];      // along the body, through the shoulders
    return { id, label: 'a bird', density: 1, particles: ['pale_fur', 'snow'], dots, arrow,
      swing: [{ part: 1, hinge, angle: -0.55, pace, phase, lag: 0.3 / size }, { part: 2, hinge, angle: 0.55, pace, phase, lag: 0.3 / size }] }; };      // the wing tip follows about a seventh of a beat after the shoulder
  const cloud = (id, x, y, z, speed) => ({ id, label: 'a cloud drifting', form: 'blob', at: [x, y, z], size: [1.4, 0.3, 0.6], particles: ['mist'], density: 0.3, arrow: { path: [[-2.6, y, z], [2.6, y, z]], speed } });
  const flight = (y, z, dip) => [[-2.6, y, z], [-1.3, y - dip, z + 0.15], [0, y, z - 0.1], [1.3, y - dip, z + 0.15], [2.6, y, z]];
  return {
    still: { label: 'A bird beating its wings', shapes: [bird('bird', [0, -0.05, 0], 1.5, 0.5, 0)] },
    flying: { label: 'Birds flying among clouds', shapes: [
      bird('bird_1', [-1.6, -0.1, 0.3], 0.9, 0.5, 0, { path: flight(-0.1, 0.3, 0.12), speed: 0.34 }),
      bird('bird_2', [-0.4, -0.38, 1.0], 0.8, 0.6, 0.3, { path: flight(-0.38, 1.0, 0.08), speed: 0.3 }),
      bird('bird_3', [0.9, 0.12, 0.6], 0.8, 0.55, 0.6, { path: flight(0.12, 0.6, 0.1), speed: 0.32 }),
      cloud('cloud_a', -0.9, -0.6, 2.4, 0.05), cloud('cloud_b', 1.0, -0.3, 3.1, 0.04)] },
  };
})();
if (typeof module !== 'undefined') module.exports = SWING_SCENES;
