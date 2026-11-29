// THE PAGE, PACKED TO STAND ALONE: node bundle.mjs <folder>. It copies the four files of the fork that make a
// described shape beside the page, and points the page at them.
import fs from 'node:fs';
const out = process.argv[2];
if (!out) throw new Error('Say the folder to pack into');
const here = new URL('./', import.meta.url);
fs.mkdirSync(out + '/shapes', { recursive: true });
for (const file of ['described.js', 'chance.js', 'formula.js', 'land.js'])
  fs.copyFileSync(new URL('../../../packages/particle-shapes/src/' + file, here), out + '/shapes/' + file);
const page = fs.readFileSync(new URL('index.html', here), 'utf8');
if (!page.includes("from '/shapes/described.js'")) throw new Error('The page does not take the shapes as expected');
fs.writeFileSync(out + '/index.html', page.replace("from '/shapes/described.js'", "from './shapes/described.js'"));
console.log('packed into ' + out);
