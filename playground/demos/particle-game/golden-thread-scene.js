// Written by hand at Craig's word: a golden thread that doodles across the whole view in long curves and loops, and
// particles following it. The line is worked out here from a few waves laid over one another, then given to the scene
// as drawn points; the scene file smooths a curve through them. It is there twice: still and faint, and as particles
// running along it by an arrow.
const GOLDEN_THREAD = (() => {
  const path = [], TAU = Math.PI * 2;
  for (let i = 0; i <= 60; i++) { const s = i / 60;
    path.push([+(-2.7 + 5.4 * s + 0.5 * Math.sin(TAU * 5 * s)).toFixed(3),                                    // across, doubling back five times: the loops
               +(0.22 + 0.55 * Math.sin(TAU * 2.5 * s + 0.6) + 0.28 * Math.cos(TAU * 5 * s)).toFixed(3),       // up and down the whole height
               +(0.4 + 0.35 * Math.sin(TAU * 1.5 * s)).toFixed(3)]); }                                       // nearer and farther
  return { label: 'A golden thread', shapes: [
    { id: 'thread', label: 'the thread, still and faint', form: 'band', path, width: 0.002, thickness: 0.002, particles: ['gold'], density: 0.12, tight: true },
    { id: 'followers', label: 'the particles following it', form: 'band', path, width: 0.002, thickness: 0.002, particles: ['gold'], density: 3, tight: true, arrow: { speed: 0.22 } } ] };
})();
if (typeof module !== 'undefined') module.exports = GOLDEN_THREAD;
