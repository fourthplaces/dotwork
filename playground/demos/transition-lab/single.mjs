// THE PAGE AS ONE FILE: node single.mjs <file>. The four files of the fork that make a described shape are set
// inside the page, each in a room of its own, so that the one file can be opened, or handed to someone, alone.
import fs from 'node:fs';
const out = process.argv[2];
if (!out) throw new Error('Say the file to write');
const here = new URL('./', import.meta.url);
const sourceOf = file => fs.readFileSync(new URL('../../../packages/particle-shapes/src/' + file, here), 'utf8');
// (a file's own words, without what it takes and gives; and what it gives, as the room's answer)
const roomOf = (file, takes = '') => {
  const source = sourceOf(file),
    gives = source.match(/^export \{([^}]*)\};?\s*$/m);
  if (!gives) throw new Error(file + ' does not give as expected');
  const body = source.replace(/^import .*$/gm, '').replace(gives[0], '');
  if (/^(import|export) /m.test(body)) throw new Error(file + ' takes or gives in a way not known here');
  return '(() => {\n' + takes + body + '\nreturn {' + gives[1] + '};\n})()';
};
const rooms =
  'const chanceRoom = ' + roomOf('chance.js') + ';\n' +
  'const formulaRoom = ' + roomOf('formula.js') + ';\n' +
  'const landRoom = ' + roomOf('land.js') + ';\n' +
  'const { described } = ' +
  roomOf('described.js', 'const { seedOf, sourceOf } = chanceRoom, { summed } = formulaRoom, { landAt } = landRoom;\n') +
  ';\n';
const page = fs.readFileSync(new URL('index.html', here), 'utf8'),
  taken = "import { described } from '/shapes/described.js';";
if (!page.includes(taken)) throw new Error('The page does not take the shapes as expected');
fs.writeFileSync(out, page.replace(taken, () => '// ---- THE SHAPES (packages/particle-shapes/src), set inside ----\n' + rooms + '// ---- THE LAB ----'));
console.log('written: ' + out);
