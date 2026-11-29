#!/usr/bin/env node
/* A check, not a test of looks: it loads the engine and every scene exactly as the page does, plays each scene for a few
   seconds with no screen, and fails if anything throws or breaks a rule that can be counted.

     node tools/check.js

   What it checks of every scene:
     - it can be shown and stepped without an error
     - it has points, and no more than the budget
     - there are never more particles than the engine has room for
     - a still scene (no arrows, no swings) fills: nearly every point has its particle
   And of every change in a story: the particles at any moment are no more than the larger scene needs, with a little over.
   It also plays the scenes written as layers (demos/layers): see the end of this file. */
const fs = require('fs'), path = require('path'), vm = require('vm');
const here = path.join(__dirname, '..');
const page = fs.readFileSync(path.join(here, 'index.html'), 'utf8');
const files = [...page.matchAll(/<script src="([^"]+)"><\/script>/g)].map(m => m[1]).filter(f => f !== 'draw.js');   // drawing needs a screen
const source = files.map(f => fs.readFileSync(path.join(here, f), 'utf8').replace(/^'use strict';/, '')).join('\n;\n');
const box = { console, Math, module: undefined };
box.window = box; vm.createContext(box);
vm.runInContext(source + '\n;window.__ = { createGame, ALL, SCENES, NUMBERS };', box, { filename: 'the page' });
const { createGame, ALL, SCENES, NUMBERS } = box.__;

const game = createGame(ALL), wrong = [], STEP = 1 / 60;
const play = seconds => { let most = 0; for (let i = 0; i < seconds * 60; i++) { game.step(STEP); if (i % 15 === 0) most = Math.max(most, game.tally().particles); } return most; };
const moving = scene => scene.shapes.some(s => s.arrow || s.swing);

let played = 0;
for (const [name, scene] of Object.entries(SCENES)) {
  if (name === 'Nothing') continue;
  try {
    game.show({ shapes: [] }); play(1);
    game.show(scene); const most = play(scene.poses ? 1 : 6), t = game.tally();
    if (!t.points) wrong.push(name + ': it has no points');
    if (t.points > NUMBERS.budget) wrong.push(name + ': ' + t.points + ' points is over the budget');
    if (most > game.CAP) wrong.push(name + ': more particles than there is room for');
    if (!moving(scene) && !scene.poses && t.full < 0.97 * t.points) wrong.push(name + ': a still scene, yet only ' + t.full + ' of ' + t.points + ' points have their particle');
    if (scene.poses) for (let i = 1; i < scene.poses.length; i++) {
      const before = game.tally().particles; game.show(scene.poses[i]); const peak = play(scene.every), now = game.tally();
      if (peak > Math.max(before, now.points) * 1.15 + 200) wrong.push(name + ', change ' + i + ': ' + peak + ' particles at once, where ' + Math.max(before, now.points) + ' were needed');
    }
    played++;
  } catch (error) { wrong.push(name + ': ' + error.message); }
}
// THE SCENES WRITTEN AS LAYERS (demos/layers). They are not on the playground's page, so they are loaded here: what a
// layer is, the paintings as dots, and the scenes. Each is played as the layers page plays it, with one shared palette,
// and each change from one to the next is played too. Checked of each: no error; it has points; there are never more
// particles than the engine has room for; and after a few seconds nearly every point has its particle, moving or not.
let layered = 0;
try {
  const there = path.join(here, '..', 'layers'), more = ['../particle-game/layers.js', 'paintings.js', 'paintings-starry.js', 'paintings-land.js', 'paintings-hill.js', 'paintings-galaxy.js', 'paintings-bird.js', 'paintings-maple.js', 'paintings-autumn.js', 'boat-scene.js', 'land-scene.js', 'galaxy-scene.js', 'maple-scene.js', '../story/story.js'];
  vm.runInContext(more.map(f => fs.readFileSync(path.join(there, f), 'utf8').replace(/^'use strict';/, '')).join('\n;\n') +
    '\n;window.___ = { layersFile, scenes: { "A boat, flat": BOAT_LAYERS, "A boat, starry": BOAT_LAYERS_STARRY, "A landscape, with everything put in": landScene(Object.keys(LAND_EMERGENT)), "A galaxy": GALAXY_LAYERS, "A maple in autumn": MAPLE_LAYERS, "The story, page one": STORY.pages[0].scene, "The story, page two": STORY.pages[1].scene, "The story, page three": STORY.pages[2].scene } };', box, { filename: 'the layers' });
  const { layersFile, scenes } = box.___, palette = layersFile.share(Object.values(scenes), 64), stage = createGame(palette.universe, { budget: 48000, nearby: 0.08, sight: 0.25 });
  for (const [name, scene] of Object.entries(scenes)) {
    try {
      stage.show({ shapes: layersFile.shapes(scene, palette.names) }); let most = 0;
      for (let i = 0; i < 5 * 60; i++) { stage.step(STEP); if (i % 15 === 0) most = Math.max(most, stage.tally().particles); }
      const t = stage.tally();
      if (!t.points) wrong.push(name + ' (layers): it has no points');
      if (most > stage.CAP) wrong.push(name + ' (layers): more particles than there is room for');
      if (t.full < 0.9 * t.points) wrong.push(name + ' (layers): only ' + t.full + ' of ' + t.points + ' points have their particle');
      layered++;
    } catch (error) { wrong.push(name + ' (layers): ' + error.message); }
  }
} catch (error) { wrong.push('The scenes written as layers could not be loaded: ' + error.message); }

console.log(played + ' scenes played, and ' + layered + ' written as layers.');
if (wrong.length) { console.log('\nWRONG:\n  ' + wrong.join('\n  ')); process.exit(1); }
console.log('Nothing wrong was found.');
