// A trial of changes of scene, written by hand at Craig's word: "if we have a boat on a river, and then the river turns into
// an ocean, and the boat turns into a surfboard ... Or if it turns into waves. Then we pan the camera into the ocean."
// Three scenes. What makes one thing BECOME another is only that it keeps its id: the water is "water" in all three, and
// the boat, the surfboard and the last wave are all "craft". The engine then carries each one's particles across (Stay).
const TRANSITIONS = (() => {
  let s = 2024; const R = () => { s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const river = [[-2.6, 0.52, 1.5], [-1.4, 0.55, 1.0], [-0.3, 0.56, 0.75], [0.8, 0.58, 0.45], [2.6, 0.6, 0.1]];

  // A small boat, drawn at "at", lying along the river: a hull open at the top, a mast, and a sail.
  const boat = (at, k = 1, part = 0) => { const dots = [];
    for (let i = 0; i < 2600; i++) { const r = R();
      if (r < 0.6) { const u = R() * 2 - 1, a = R() * Math.PI, w = Math.sqrt(1 - u * u); dots.push([at[0] + u * 0.26 * k, at[1] + Math.sin(a) * w * 0.09 * k, at[2] + Math.cos(a) * w * 0.08 * k, 0, part]); }
      else if (r < 0.7) dots.push([at[0] + 0.02 * k, at[1] - R() * 0.36 * k, at[2], 0, part]);
      else { const up = R(), out = R() * (1 - up); dots.push([at[0] + (0.03 + out * 0.2) * k, at[1] - (0.04 + up * 0.3) * k, at[2], 1, part]); } }
    return dots; };
  // A surfboard: a long flat leaf, nose a little up.
  const board = at => { const dots = [];
    for (let i = 0; i < 2000; i++) { const u = R() * 2 - 1, half = 0.07 * Math.pow(1 - Math.abs(u) ** 2.2, 0.6), v = (R() * 2 - 1) * half;
      dots.push([at[0] + u * 0.3, at[1] - 0.03 - Math.max(0, u) ** 2 * 0.05, at[2] + v, R() < 0.2 ? 1 : 0]); }
    return dots; };

  const shore = (id, z, deep) => ({ id, label: 'grass on the bank', form: 'blades', at: [0, 0.6, z], size: [4.6, 0.12, deep], count: 320, particles: ['green', 'leaf'], density: 0.35 });
  const sea = { id: 'water', label: 'the ocean', form: 'ground', at: [0, 0.56, 1.3], size: [5.2, 3.4], particles: ['water'], density: 0.45, tight: true };
  const roll = [[0, 0.5, 3.0], [0, 0.47, 1.6], [0, 0.5, 0.4], [0, 0.56, -0.5]];        // the way a wave comes in: from far off toward the viewer
  // A wave: a long crest lying across, drawn at some distance and travelling whole along "roll".
  const wave = (id, z, label) => ({ id, label: label || 'a wave coming in', form: 'band', path: [[-2.4, 0.48, z], [-0.8, 0.45, z + 0.06], [0.8, 0.46, z - 0.05], [2.4, 0.48, z]],
    width: 0.16, thickness: 0.09, particles: ['snow', 'water'], density: 0.8, arrow: { path: roll, speed: 0.11 } });

  // WATER THAT READS AS WATER. What worked for the river was that it runs. So the sea here is not a still field of dots:
  // it is nine long currents lying side by side from near to far, each running the same way along a gently rolling line.
  const current = n => { const z = -0.25 + n * 0.3, lift = 0.03 * Math.sin(n * 1.7), path = [];
    for (let i = 0; i <= 8; i++) { const x = -2.8 + i * 0.7; path.push([x, 0.56 + lift + 0.022 * Math.sin(i * 1.3 + n * 2.1), z + 0.05 * Math.sin(i * 0.9 + n)]); }
    return { id: 'water_' + n, label: 'a current of the water', form: 'band', path, width: 0.3, thickness: 0.035, particles: n % 3 ? ['water'] : ['water', 'mist'], density: 0.6, arrow: { speed: 0.13 + 0.03 * (n % 3) } }; };
  const afloat = [0, 0.55, 0.65];      // where the boat sits: its hull half under the water's line
  const boatInWater = { label: 'A boat in water', view: [0.3, 0.14], shapes: [
    ...[0, 1, 2, 3, 4, 5, 6, 7, 8].map(current),
    // The boat does not travel. The water runs past it, and it rocks a little about the line of its keel.
    { id: 'craft', label: 'the boat, rocking', density: 3, particles: ['earth', 'snow'], dots: boat(afloat, 2.2, 1),
      swing: [{ part: 1, hinge: [[afloat[0] - 0.5, afloat[1] + 0.1, afloat[2]], [afloat[0] + 0.5, afloat[1] + 0.1, afloat[2]]], angle: 0.07, pace: 0.22 }] } ] };

  // THE SECOND TRIAL, at Craig's word: "a boat on a river moving into the ocean, and they're becoming waves."
  // The ocean is the running water of "A boat in water", never a still field. One current is "water", the river's own id,
  // so the river becomes a current of the ocean; the boat is the river's boat, the same size, so all of it stays.
  const out = [0, 0.55, 0.8];          // where the boat sits on the ocean, between two currents
  const open = { label: 'The boat on the ocean', camera: [{ yaw: 0.3, pitch: 0.14, hold: 4 }, { yaw: 0.2, pitch: 0.12, at: [0, 0.4, 0.8], zoom: 1.5, hold: 30 }], shapes: [
    ...[0, 1, 2, 3, 4, 5, 6, 7, 8].map(n => ({ ...current(n), id: n === 3 ? 'water' : 'water_' + n })),
    { id: 'craft', label: 'the boat, rocking', density: 3, particles: ['earth', 'snow'], dots: boat(out, 1, 1),
      swing: [{ part: 1, hinge: [[out[0] - 0.3, out[1] + 0.05, out[2]], [out[0] + 0.3, out[1] + 0.05, out[2]]], angle: 0.07, pace: 0.22 }] } ] };
  // Then all of it becomes waves. There is no flat water under them: each current becomes one crest, where it lay, and
  // the boat becomes one more, brighter. Every crest travels whole toward the viewer, so the water still reads by running.
  const crest = (id, z, bright) => ({ id, label: bright ? 'the wave that was the boat' : 'a wave that was a current', form: 'band',
    path: [[-2.6, 0.5, z], [-0.9, 0.46, z + 0.07], [0.9, 0.47, z - 0.06], [2.6, 0.5, z]], width: 0.11, thickness: 0.1,
    particles: bright ? ['snow'] : ['water', 'water', 'mist'], density: bright ? 1.4 : 0.8, arrow: { path: roll, speed: 0.11 } });
  const allWaves = { label: 'All of it waves', camera: [{ yaw: 0.2, pitch: 0.12, at: [0, 0.4, 0.8], zoom: 1.5, hold: 3 }, { yaw: -0.1, pitch: 0.2, at: [0, 0.4, 0.9], zoom: 1.25, hold: 30 }], shapes: [
    ...[0, 1, 2, 3, 4, 5, 6, 7, 8].map(n => crest(n === 3 ? 'water' : 'water_' + n, -0.25 + n * 0.3)), crest('craft', out[2], true) ] };

  return {
    boatInWater, open, allWaves,
    river: { label: 'A boat on a river', view: [0.25, 0.12], shapes: [
      { id: 'water', label: 'the river', form: 'band', path: river, width: 0.5, thickness: 0.04, particles: ['water'], density: 0.6, arrow: { speed: 0.2 } },
      shore('bank_far', 1.7, 0.7), shore('bank_near', -0.05, 0.35),
      { id: 'craft', label: 'the boat, going upstream', density: 3, particles: ['earth', 'snow'], dots: boat([0.9, 0.5, 0.42]), arrow: { path: [...river].reverse(), speed: 0.07 } } ] },
    ocean: { label: 'A surfboard on the ocean', camera: [{ yaw: 0.15, pitch: 0.16, hold: 5 }, { yaw: 0, pitch: 0.12, at: [0, 0.3, 1.0], zoom: 1.5, hold: 9 }], shapes: [
      sea, wave('wave_1', 2.6), wave('wave_2', 1.7), wave('wave_3', 0.2),
      { id: 'craft', label: 'the surfboard, riding a wave', density: 3, particles: ['snow', 'gold'], dots: board([0.2, 0.44, 0.95]), arrow: { path: roll, speed: 0.11 } },
      wave('wave_4', 0.95) ] },
    waves: { label: 'Only waves', camera: [{ yaw: -0.15, pitch: 0.08, at: [0, 0.38, 0.9], zoom: 1.9, hold: 12 }], shapes: [
      sea, wave('wave_1', 2.6), wave('wave_2', 1.7), wave('wave_3', 0.2), wave('wave_4', 0.95), wave('craft', 1.3, 'the wave that was the surfboard') ] },
  };
})();
if (typeof module !== 'undefined') module.exports = TRANSITIONS;
