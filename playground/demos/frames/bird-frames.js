// ONE BIRD, MOVED TWO WAYS, to test an idea of Craig's (21 November): that a thing with frames and a scene with frames
// are the same abstraction.
//
// THE BIRD is a painting made from a doodle that has a stroke for each part: a body, a left wing, a right wing
// (demos/layers/doodles/bird-parts.png). So every dot knows which part it is, and each wing can turn about its own
// shoulder, the tip a little after the root. It is written as one layer (particle-game/layers.js).
// (The first version of this page used an earlier painting, cut down the middle to make "wings". Craig: "those birds
// look totally strange. I don't even know if those are birds." That painting had two heads. See the notes.)
//
//   - BY SWING: the bird as it is. One shape that never changes; its wings turn by the rule (rule 8).
//   - BY FRAMES: the very same shape, STOPPED at a moment of its beat, and shown again and again under ONE ID, each time
//     stopped a little later. Nothing in it moves. Because it keeps its id, its particles stay with it and go to where
//     their points now are (Stay, rule 4). That is exactly what a change of scene is, for one thing.
// So a frame here is not another drawing: it is the same points, each where the beat has it at that moment.
const birdFrames = (() => {
  const pace = 0.5, painting = BIRDS.flat;
  const wings = [{ part: 'left', about: [0.451, 0.52], angle: 0.45, pace, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.45, pace, lag: 0.25 }];
  const made = (id, x) => layersFile.shapes({ wide: 2.4, layers: [{ id, label: id, painting, size: 0.62, at: [x, 0], density: 4, swing: wings }] })[0];
  return { pace, universe: layersFile.universe({ layers: [{ id: 'bird_swing', painting }, { id: 'bird_frames', painting }] }),
    bySwing: x => ({ ...made('bird_swing', x), name: 'the bird, by swing' }),
    // Frame "k" of "n" in one beat: where the swinging bird would be at that moment, and held there.
    byFrames: (x, k, n) => { const whole = made('bird_frames', x), moment = (k + 0.5) / n / pace;
      return { ...whole, name: 'the bird, by frames', swing: false, at: spot => whole.at(spot, moment) }; } };
})();
if (typeof module !== 'undefined') module.exports = birdFrames;
