// THE PAGE, PACKED TO STAND ALONE (for a link that has no server behind it): node bundle.mjs <folder>.
// It copies the fork's files and the glue's beside the page, and writes the book, the story and the one
// painting the book uses (the Starry Night sky) into data.js, so that the page fetches and runs nothing.
import fs from 'node:fs';
import vm from 'node:vm';
const out = process.argv[2];
if (!out) throw new Error('Say the folder to pack into');
const here = new URL('./', import.meta.url),
  read = file => fs.readFileSync(new URL(file, here), 'utf8'),
  copy = (from, to) => {
    fs.mkdirSync(out + '/' + to, { recursive: true });
    for (const file of fs.readdirSync(new URL(from, here)))
      if (file.endsWith('.js')) fs.copyFileSync(new URL(from + file, here), out + '/' + to + '/' + file);
  };
copy('../../../packages/particle-shapes/src/', 'shapes');
copy('../../../packages/particle-glue/src/', 'glue');
const book = JSON.parse(read('book.json')),
  story = JSON.parse(read('story.json')),
  world = {};
vm.runInNewContext(read('../layers/paintings-starry.js') + '\nkept = PAINTINGS_STARRY;', world);
const paintings = { starry: { sky: world.kept.sky } };
fs.writeFileSync(out + '/data.js', 'export default ' + JSON.stringify({ book, story, paintings }) + ';\n');
let page = read('index.html');
const swap = (a, b) => {
  if (!page.includes(a)) throw new Error('The page has no: ' + a);
  page = page.replace(a, b);
};
swap("from '/shapes/index.js'", "from './shapes/index.js'");
swap("from '/shapes/index.js'", "from './shapes/index.js'");
swap("from '/glue/index.js'", "from './glue/index.js'");
swap("import { readInPage } from './read.js';", "import DATA from './data.js';");
swap("await (await fetch(folder + 'story.json')).json()", 'DATA.story');
swap(
  "const written = await readInPage('../'),",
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
console.log('packed into ' + out);
