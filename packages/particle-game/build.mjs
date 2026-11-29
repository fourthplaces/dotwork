// BUILDS THE PACKAGE from the four sources, which stay where every demo page and the engine's check use them
// (playground/demos/particle-game). Nothing is copied by hand: this joins them, adds the stage, and writes
//   dist/particle-game.js          for a program that imports it
//   dist/particle-game.global.js   for a page that loads it with a script tag (one name: particleGame)
//   playground/demos/lib/particle-game.js   the same as the second, where the demo pages' server can reach it
// "node build.mjs --check" writes nothing: it says whether what is written is what would be built now.
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = dirname(fileURLToPath(import.meta.url)), root = join(here, '..', '..'), source = join(root, 'playground', 'demos', 'particle-game');
const PARTS = [['game.js', ['createGame', 'NUMBERS', 'journey']], ['layers.js', ['layersFile']], ['winds.js', ['WINDS', 'WINDS_LIST', 'windsFile']], ['draw.js', ['createView']], ['dabs.js', ['createDabs', 'createDabView']], ['draw-card.js', ['createCardView']]];
const version = JSON.parse(readFileSync(join(here, 'package.json'), 'utf8')).version, from = {};
let body = '';
for (const [file, gives] of PARTS) {
  const text = readFileSync(join(source, file), 'utf8'); from[file] = createHash('sha256').update(text).digest('hex').slice(0, 12);
  const inner = text.replace(/^'use strict';\s*/, '').replace(/^if \(typeof module !== 'undefined'\).*$/m, '');
  body += `// ---------------------------------------------------------------- ${file}\nconst { ${gives.join(', ')} } = (() => {\n${inner}\nreturn { ${gives.join(', ')} };\n})();\n\n`;
}
const stage = readFileSync(join(here, 'src', 'stage.js'), 'utf8'); from['stage.js'] = createHash('sha256').update(stage).digest('hex').slice(0, 12);
body += `// ---------------------------------------------------------------- the stage\n${stage}\nconst VERSION = ${JSON.stringify(version)}, BUILT_FROM = ${JSON.stringify(from)};\n`;
const NAMES = 'createStage, settledFrom, SETTLED, WINDS, WINDS_LIST, windsFile, layersFile, createGame, createView, createDabs, createDabView, createCardView, journey, VERSION, BUILT_FROM';
const head = `// @dotwork/particle-game ${version}. BUILT by packages/particle-game/build.mjs: do not edit; edit the sources and build again.\n`;
const outputs = [
  [join(here, 'dist', 'particle-game.js'), head + body + `export { ${NAMES} };\n`],
  [join(here, 'dist', 'particle-game.global.js'), head + `'use strict';\nconst particleGame = (() => {\n${body}return { ${NAMES} };\n})();\n`],
];
outputs.push([join(root, 'playground', 'demos', 'lib', 'particle-game.js'), outputs[1][1]]);
if (process.argv.includes('--check')) {
  const stale = outputs.filter(([path, text]) => !existsSync(path) || readFileSync(path, 'utf8') !== text).map(([path]) => path);
  if (stale.length) { console.error('NOT UP TO DATE (run: node build.mjs):\n  ' + stale.join('\n  ')); process.exit(1); }
  console.log('The package is up to date with its sources.');
} else {
  for (const [path, text] of outputs) { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, text); console.log('wrote ' + path.replace(root + '/', '') + ' (' + Math.round(text.length / 1024) + ' KB)'); }
  console.log('built from: ' + Object.entries(from).map(([f, h]) => f + ' ' + h).join(', '));
}
