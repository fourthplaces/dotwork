// THE CARD'S CHECKS, BY ONE COMMAND (docs/particle-architecture.md, A).
//   npm run checks            from packages/particle-engine
//   node packages/particle-engine/checks/run.mjs
//
// The book's page is worked out on the graphics card. The processor's working-out is the one that
// is right, and the card is held against it by pages, which live here beside this (list.mjs lists
// them). The engine's tests cannot run a graphics card. This does: it serves the pages, opens
// each in a browser with no window, reads what the page says of itself, and ends badly if any did
// not say yes.
//
// IT USES THE BROWSER THAT IS ALREADY ON THE MACHINE, and brings nothing in. Told no other
// (CHROME=/path/to/it), it looks where Chrome is kept on a Mac.
//
// WHAT IT DOES NOT HOLD: another machine's graphics card. A card may round a sum differently from
// the one this ran on.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHECKS, saidYes } from './list.mjs';

// How long one page may take, in thousandths of a second of its own time, before it is taken to
// have said nothing.
const LONGEST = 600000;
const USUAL = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

// A port nothing is using: so that this never meets a server someone has open.
const freePort = () =>
  new Promise(found => {
    const probe = createServer();
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => found(port));
    });
  });
// The pages, served as they are served by hand (playground/demos/serve.py, which lends this folder the
// address /checks/): until told to stop.
async function served() {
  const port = await freePort(),
    serve = fileURLToPath(new URL('../../../playground/demos/serve.py', import.meta.url)),
    server = spawn('python3', [serve, String(port)], { stdio: 'ignore' });
  for (let tries = 0; tries < 50; tries++) {
    const up = await fetch('http://127.0.0.1:' + port + '/checks/list.mjs')
      .then(answer => answer.ok)
      .catch(() => false);
    if (up) return { at: 'http://127.0.0.1:' + port + '/checks/', stop: () => server.kill() };
    await new Promise(next => setTimeout(next, 100));
  }
  server.kill();
  throw new Error('The pages could not be served: playground/demos/serve.py did not answer');
}
// WHAT ONE PAGE SAYS OF ITSELF: its title, once it has run. ("browser": the browser's own file.
// "kept": a folder of its own for the browser to keep its things in, and not the user's.)
function saidBy(browser, kept, address) {
  const ran = spawnSync(
      browser,
      [
        ...['--headless=new', '--no-first-run', '--disable-extensions'],
        ...['--user-data-dir=' + kept, '--virtual-time-budget=' + LONGEST, '--dump-dom', address]
      ],
      { encoding: 'utf8', maxBuffer: 1 << 28 }
    ),
    title = /<title>([^<]*)<\/title>/.exec(ran.stdout || '');
  return title ? title[1] : '';
}

// EVERY CHECK, in turn. It gives each with what it said and whether that was yes. "pages": which
// to run ([page, what it holds]); not told, all of them. "from": where they are; not told, the
// pages are served here.
async function checked(pages = CHECKS, from = null) {
  const browser = process.env.CHROME || USUAL;
  if (!existsSync(browser))
    throw new Error(
      'No browser at ' + browser + ': say where one is (CHROME=/path/to/it), and run this again'
    );
  const server = from ? null : await served(),
    kept = mkdtempSync(join(tmpdir(), 'card-checks-'));
  try {
    return pages.map(([page, what]) => {
      const said = saidBy(browser, kept, (from ?? server.at) + page);
      return { page, what, said, yes: saidYes(said) };
    });
  } finally {
    if (server) server.stop();
    rmSync(kept, { recursive: true, force: true });
  }
}

// RUN AS A COMMAND: each check on a line, and a bad end if any did not say yes.
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const all = await checked();
  for (const one of all)
    console.log(
      (one.yes ? 'yes  ' : 'NO   ') + one.what + ': ' + (one.said || 'it said nothing')
    );
  const no = all.filter(one => !one.yes).length;
  console.log(
    no ? no + ' of ' + all.length + ' did not say yes' : 'all ' + all.length + ' yes: the card'
  );
  process.exit(no ? 1 : 0);
}

export { checked };
