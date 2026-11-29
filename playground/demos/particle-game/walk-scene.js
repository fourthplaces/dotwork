// A trial, written by hand: a person walking. It uses only what the rules have: an arrow to carry the whole person along
// the ground, and swing for the legs and arms. The dots are the man's, from his 3D model. Which dots are a leg or an arm
// is decided here by where they are on the body (below the hip; out at the sides), since a model does not say.
const WALK_SCENE = (() => {
  if (typeof DOODLE_MODELS === 'undefined') return null;
  const m = DOODLE_MODELS.models.man, height = 0.97, foot = [-1.7, 0.62, 0.5], pace = 0.5, stride = 0.42;
  const hip = 0.03, shoulder = -0.32;                                   // in the model: it runs from -0.5 (top of the head) to 0.5 (the feet)
  const place = ([x, y, z]) => [foot[0] - z * height, foot[1] - (0.5 - y) * height, foot[2] + x * height];      // turned to face the way he walks, +x
  const part = ([x, y]) => y > hip ? (x < 0 ? 1 : 2) : (Math.abs(x) > 0.085 && y > shoulder ? (x < 0 ? 3 : 4) : 0);   // 1, 2 the legs; 3, 4 the arms
  const dots = m.dots.map(d => [...place(d), d[3], part(d)]);
  const across = y => [place([-0.2, y, 0]), place([0.2, y, 0])];        // a line from side to side through the body, at that height
  const legs = across(hip), arms = across(shoulder), lag = 0.25;        // the foot follows the hip a little late, the hand the shoulder
  return { label: 'A person walking', shapes: [
    { id: 'walker', label: 'a man walking', density: 3, particles: m.particles, dots,
      arrow: { path: [[-1.7, 0.62, 0.5], [0, 0.62, 0.5], [2.4, 0.62, 0.5]], speed: stride * 2 * pace },      // two steps to a beat
      swing: [ { part: 1, hinge: legs, angle: 0.42, pace, lag }, { part: 2, hinge: legs, angle: -0.42, pace, lag },
               { part: 3, hinge: arms, angle: -0.3, pace, lag }, { part: 4, hinge: arms, angle: 0.3, pace, lag } ] },
    { id: 'ground', label: 'the ground', form: 'ground', particles: ['earth', 'green'], density: 0.1, at: [0, 0.62, 0.6], size: [4.4, 1.2] } ] };
})();
if (typeof module !== 'undefined') module.exports = WALK_SCENE;
