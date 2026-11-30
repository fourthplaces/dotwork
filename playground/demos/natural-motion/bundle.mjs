// THE PAGE, PACKED TO STAND ALONE (for a link that has no server behind it): node bundle.mjs <folder>.
// It copies the fork's files beside the page, and writes the book and only the paintings its forms name into
// data.js, so that the page fetches and runs nothing.
import fs from 'node:fs';
import vm from 'node:vm';
const out = process.argv[2];
if (!out) throw new Error('Say the folder to pack into');
const here = new URL('./', import.meta.url),
  read = file => fs.readFileSync(new URL(file, here), 'utf8');
fs.mkdirSync(out + '/shapes', { recursive: true });
for (const file of fs.readdirSync(new URL('../../../packages/particle-shapes/src/', here)))
  if (file.endsWith('.js'))
    fs.copyFileSync(new URL('../../../packages/particle-shapes/src/' + file, here), out + '/shapes/' + file);
const book = JSON.parse(read('book.json')),
  named = new Set(
    Object.values(book.entities).flatMap(entity => Object.values(entity.forms).map(form => form.painting))
  ),
  paintings = {};
for (const [group, { file, kept }] of Object.entries(book.paintings)) {
  // (the paintings' files write for a page, and say "window")
  const world = { window: {} };
  vm.runInNewContext(read('../' + file) + '\nkept = ' + kept + ';', world);
  for (const called in world.kept)
    if (named.has(group + '.' + called)) (paintings[group] ||= {})[called] = world.kept[called];
}
for (const name of named) {
  const [group, called] = name.split('.');
  if (!(paintings[group] && paintings[group][called])) throw new Error('The book has no painting called ' + name);
}
fs.writeFileSync(out + '/data.js', 'export default ' + JSON.stringify({ book, paintings }) + ';\n');
let page = read('index.html');
const swap = (a, b) => {
  if (!page.includes(a)) throw new Error('The page has no: ' + a);
  page = page.replace(a, b);
};
swap("from '/shapes/index.js'", "from './shapes/index.js'");
swap("from '/shapes/index.js'", "from './shapes/index.js'");
swap("import { readInPage } from '../described-shapes/read.js';", "import DATA from './data.js';");
swap(
  "const written = await readInPage('../', 'natural-motion/book.json'),",
  `const { paintings: listed, ...said } = DATA.book;
const written = {
    book: said,
    paintingNamed: name => {
      const [group, called] = String(name).split('.');
      return DATA.paintings[group][called];
    }
  },`
);
fs.writeFileSync(out + '/index.html', page);
// (and the brief for whoever is handed the packed page to work on)
if (fs.existsSync(new URL('BRIEF.md', here))) fs.copyFileSync(new URL('BRIEF.md', here), out + '/BRIEF.md');
console.log('packed into ' + out + ': ' + [...named].join(', '));
