// Written by hand at Craig's word: a yin-yang. A flat disc facing the viewer, in two colours, each with an eye of the
// other. It turns slowly one way and then back, by swing about a line through its middle. The dots are made on loading.
const YIN_YANG = (() => {
  let s = 90210; const R = () => { s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const at = [0, -0.08, 0.3], big = 0.72, half = big / 2, eye = big / 7;
  // Which colour a place on the disc is: 0 light, 1 dark. x is to the right and y is downward, from the middle.
  const colour = (x, y) => {
    const upper = Math.hypot(x, y + half), lower = Math.hypot(x, y - half);
    if (upper < eye) return 1; if (lower < eye) return 0;            // the two eyes
    if (upper < half) return 0; if (lower < half) return 1;          // the two heads
    return x > 0 ? 0 : 1; };                                         // and the rest, split down the middle
  const dots = [];
  while (dots.length < 9000) { const x = (R() * 2 - 1) * big, y = (R() * 2 - 1) * big; if (x * x + y * y > big * big) continue;
    dots.push([at[0] + x, at[1] + y, at[2] + (R() - 0.5) * 0.03, colour(x, y), 1]); }
  return {
    particles: { ink: { label: 'ink', color: '#46506A' } },
    label: 'Yin and yang',
    shapes: [{ id: 'yin_yang', label: 'the disc', density: 2, tight: true, particles: ['snow', 'ink'], dots,
      swing: [{ part: 1, hinge: [[at[0], at[1], at[2] - 0.5], [at[0], at[1], at[2] + 0.5]], angle: 3.1416, pace: 0.04 }] }] };   // half a turn each way, 25 seconds there and back
})();
if (typeof module !== 'undefined') module.exports = YIN_YANG;
