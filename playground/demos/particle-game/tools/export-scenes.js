'use strict';
/* Writes ../scene-files.js: a few of the hand-coded scenes in scenes.js, written out as plain data in the scene
   file's form (see ../scene-file.js). It exists to test whether a file can say everything the code says.
   Run from this folder:  node export-scenes.js                                                              */
const fs = require('fs'), path = require('path'), here = path.join(__dirname, '..');
global.window = {}; eval(fs.readFileSync(path.join(here, '../particles-3d/rabbit.js'), 'utf8'));
eval(fs.readFileSync(path.join(here, 'scenes.js'), 'utf8') + ';global.UNIVERSE=UNIVERSE;global.SHAPES=SHAPES;');

const idOf = name => name.replace(/ /g, '_');
let seed = 7; const R = () => { seed |= 0; seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const round = v => Math.round(v * 1000) / 1000;

// Dots taken from a coded shape: where a point is, and which of the shape's particles it is for.
function dotsOf(shape, count, keep = () => true) {
  const ids = [], dots = [];
  for (let tries = 0; dots.length < count && tries < count * 40; tries++) {
    const spot = shape.spot(R); if (!keep(spot)) continue;
    const id = idOf(typeof shape.of === 'function' ? shape.of(spot) : shape.of); if (!ids.includes(id)) ids.push(id);
    dots.push([...shape.at(spot).map(round), ids.indexOf(id)]);
  }
  return { particles: ids, dots };
}
const still = (id, label, shape, count) => ({ id, label, density: shape.density ?? 1, ...dotsOf(shape, count) });
const running = (id, label, shape, count, line, keep) => ({ id, label, density: shape.density ?? 1, ...dotsOf(shape, count, keep), arrow: { path: line.map(p => p.map(round)), speed: shape.arrow.speed } });
const along = (shape, rest, steps) => Array.from({ length: steps + 1 }, (_, i) => shape.at([i / steps, ...rest]));

const river = SHAPES.river(), wind = SHAPES.wind(), rainbow = ['rose', 'ember', 'gold', 'green', 'water', 'violet'], arms = SHAPES.spirals(rainbow, 1.5, 0.45, 0.03);
const cloud = (n, ...args) => { const shape = SHAPES.driftingCloud(...args), made = dotsOf(shape, 1800), mean = c => made.dots.reduce((s, d) => s + d[c], 0) / made.dots.length;
  return { id: 'cloud_' + n, label: 'cloud ' + n, density: shape.density, ...made, arrow: { path: [[-2, round(mean(1)), round(mean(2))], [2, round(mean(1)), round(mean(2))]], speed: shape.arrow.speed } }; };

const file = {
  particles: Object.fromEntries(Object.entries(UNIVERSE).map(([name, p]) => [idOf(name), { label: p.label || name, color: p.color }])),
  scenes: {
    riverbank: { label: 'Rabbit by a river', shapes: [
      running('river', 'the river', river, 2500, along(river, [0, 0], 14)),
      still('rabbit', 'the rabbit', SHAPES.rabbit(1.1, -0.1, -0.25, -0.2), 3500) ] },
    drifting: { label: 'Clouds drifting', view: [0.1, 0.12], shapes: [cloud(1, 0.28, -0.48, -0.25), cloud(2, 0.6, -0.62, 0.2, 0.7), cloud(3, 0.85, -0.42, -0.5, 0.5)] },
    breeze: { label: 'Wind over grass', view: [0.2, 0.12], shapes: [
      ...Array.from({ length: 8 }, (_, k) => running('wind_' + (k + 1), 'wind, line ' + (k + 1), wind, 500, along(wind, [k, 0, 0], 48), spot => spot[1] === k)),
      still('grass', 'the grass', SHAPES.grass(), 3000) ] },
    rainbow: { label: 'Rainbow spirals', view: [0.6, 0.9], shapes:
      rainbow.map((hue, k) => running('arm_' + idOf(hue), 'the ' + hue + ' arm', arms, 900, along(arms, [k, 0, 0], 70), spot => spot[1] === k)) },
  },
};
const text = JSON.stringify(file);
fs.writeFileSync(path.join(here, 'scene-files.js'), '// Written by tools/export-scenes.js. Everything after the equals sign is one scene file, as plain JSON.\nconst SCENE_FILE = ' + text + ';\nif (typeof module !== "undefined") module.exports = SCENE_FILE;\n');
console.log('wrote scene-files.js: ' + Math.round(text.length / 1024) + ' KB, ' + Object.keys(file.particles).length + ' particles, scenes: ' + Object.entries(file.scenes).map(([id, s]) => id + ' (' + s.shapes.length + ' shapes)').join(', '));
