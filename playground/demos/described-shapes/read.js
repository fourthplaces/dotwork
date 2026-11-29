/* ============================================================
   THE BOOK'S FILES, READ: for a page and for a test alike

   A book is two things. THE BOOK ITSELF is plain data, in the engine's own words (the engine's src/said.js), in one
   file, book.json. ITS PAINTINGS are rows of numbers, written as plain scripts that each leave a group of them
   under a name (docs/particle-ledger.md, 2.7: kept as they are). THE BOOK SAYS WHICH: its "paintings" are, for each
   group, the file it is in and the name its script leaves.

   Neither is part of the engine, and nor is this. It hands the engine the book, without the list of its paintings,
   and a way to have a painting by its name ("land.river": its group, and its name there). The engine reads no file.

   Its paths are from the folder of the demos, playground/demos.
   ============================================================ */
const BOOK = 'described-shapes/book.json';

// THE PAINTINGS THE BOOK LISTS, looked over: each group's file, and the name its script leaves.
// (Only a file of the paintings' folder, and only a name a script may leave: whatever names them
// is run.)
function listedIn(book) {
  const listed = book.paintings;
  if (!listed || typeof listed !== 'object')
    throw new Error('The book must list its paintings: for each group, its file and its name');
  for (const [group, { file, kept }] of Object.entries(listed)) {
    if (!/^layers\/[-\w]+\.js$/.test(file))
      throw new Error('The paintings of ' + group + ' are not in a file of the paintings: ' + file);
    if (!/^[A-Z][A-Z_]*$/.test(kept))
      throw new Error('The paintings of ' + group + ' are not kept under a name: ' + kept);
  }
  return listed;
}
// WHAT IS HANDED ON: the book in the engine's words, and its paintings by name. "keptAs": what a
// script left under a name.
function handedOn(book, listed, keptAs) {
  const groups = Object.fromEntries(
      Object.entries(listed).map(([group, { kept }]) => [group, keptAs(kept)])
    ),
    { paintings, ...rest } = book;
  function paintingNamed(name) {
    const [group, called] = String(name).split('.'),
      painting = groups[group] && groups[group][called];
    if (!painting) throw new Error('The book has no painting called ' + name);
    return painting;
  }
  return { book: rest, paintingNamed };
}

// IN A PAGE: the book, and then each painting's file as a script of the page, one after another.
// "from": where the folder of the demos is, from the page that asks (a page in a folder of its
// own there says '../').
async function readInPage(from = '../', which = BOOK) {
  const answer = await fetch(from + which);
  if (!answer.ok) throw new Error('The book could not be read: ' + which);
  const book = await answer.json(),
    listed = listedIn(book);
  for (const { file } of Object.values(listed))
    await new Promise((done, failed) => {
      const script = document.createElement('script');
      script.src = from + file;
      script.onload = done;
      script.onerror = () => failed(new Error('The book could not be read: ' + file));
      document.head.appendChild(script);
    });
  // (a script's name is the page's own, and is asked of the page as a script would ask it)
  return handedOn(book, listed, kept => (0, eval)(kept));
}
// IN NODE (a test, a measuring script): each painting's file run as a script, as a page runs it.
const reads = {};
async function readInNode(which = BOOK) {
  let read = reads[which];
  if (!read) {
    const [fs, vm, url] = await Promise.all([import('node:fs'), import('node:vm'), import('node:url')]),
      demos = new URL('../', import.meta.url),
      textOf = file => fs.readFileSync(url.fileURLToPath(new URL(file, demos)), 'utf8'),
      book = JSON.parse(textOf(which)),
      listed = listedIn(book);
    // (the paintings' files write for a page, and say "window": here that is node's own world)
    globalThis.window = globalThis;
    for (const { file } of Object.values(listed))
      vm.runInThisContext(textOf(file), { filename: file });
    read = reads[which] = { book, listed, kept: Object.fromEntries(
      Object.values(listed).map(({ kept }) => [kept, vm.runInThisContext(kept)])
    ) };
  }
  // (the book is handed out afresh each time: whoever is given it may write on their own)
  return handedOn(JSON.parse(JSON.stringify(read.book)), read.listed, kept => read.kept[kept]);
}

export { BOOK, readInPage, readInNode };
