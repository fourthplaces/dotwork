// The whole path, driven through a real browser, the way the author and a reader would go:
//   sign in → drop a PDF on a folder → pages arrive → edit one → add a recording → publish →
//   point the home rabbit at the collection → read and play it in the Reader.
//
//   pnpm e2e path/to/export.pdf            (uses Chrome on this machine; set CHROME to its path if it is not found)
//
// It builds the Reader and the Studio, starts the server on a spare port with an empty database of
// its own, and leaves your real pages alone. Screenshots land in e2e-shots/.
import { spawn, execSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { chromium } from 'playwright-core';

const pdf = process.argv[2] && resolve(process.argv[2]);
if (!pdf) { console.error('Give the path of a PDF exported from the tablet:  pnpm e2e path/to/export.pdf'); process.exit(1); }
const root = resolve(import.meta.dirname, '..'), PORT = 4310, BASE = 'http://localhost:' + PORT, PASSWORD = 'e2e-password';
const shots = join(root, 'e2e-shots'); mkdirSync(shots, { recursive: true });
const tmp = mkdtempSync(join(tmpdir(), 'fl-e2e-'));

// a twelve-second tone stands in for a recording
function tone(file) {
  const rate = 8000, n = rate * 12, buf = Buffer.alloc(44 + n * 2);
  buf.write('RIFF', 0); buf.writeUInt32LE(36 + n * 2, 4); buf.write('WAVEfmt ', 8); buf.writeUInt32LE(16, 16); buf.writeUInt16LE(1, 20); buf.writeUInt16LE(1, 22);
  buf.writeUInt32LE(rate, 24); buf.writeUInt32LE(rate * 2, 28); buf.writeUInt16LE(2, 32); buf.writeUInt16LE(16, 34); buf.write('data', 36); buf.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) buf.writeInt16LE(Math.round(2500 * Math.sin(i / 7)), 44 + i * 2);
  writeFileSync(file, buf); return file;
}
const wav = tone(join(tmp, 'voice.wav'));

console.log('Building the Reader and the Studio…');
execSync('pnpm --filter @dotwork/reader build', { cwd: root, stdio: 'ignore' });
execSync('pnpm --filter @dotwork/studio build', { cwd: root, stdio: 'ignore', env: { ...process.env, BASE: '/studio/' } });

const server = spawn('npx', ['tsx', 'src/index.ts'], { cwd: join(root, 'apps/server'), stdio: ['ignore', 'pipe', 'pipe'], detached: true,
  env: { ...process.env, NODE_ENV: 'production', PORT: String(PORT), STUDIO_PASSWORD: PASSWORD, DATABASE_URL: 'pglite://' + join(tmp, 'pg'), FILES_DIR: join(tmp, 'files'),
    WEB_READER: join(root, 'apps/reader/dist'), WEB_STUDIO: join(root, 'apps/studio/dist') } });
const stop = () => { try { process.kill(-server.pid); } catch { /* already gone */ } };   // the server and what it started
let log = ''; server.stdout.on('data', (d) => (log += d)); server.stderr.on('data', (d) => (log += d));
for (let i = 0; i < 80 && !log.includes('Server ready'); i++) await new Promise((r) => setTimeout(r, 250));
if (!log.includes('Server ready')) { console.error('The server did not start:\n' + log); stop(); process.exit(1); }

const steps = []; let failed = null, browser;
const step = async (name, fn) => { if (failed) return; try { const note = await fn(); steps.push('  ok   ' + name + (note ? '  (' + note + ')' : '')); } catch (err) { failed = name; steps.push('  FAIL ' + name + '\n       ' + String(err.message || err).split('\n').slice(0, 3).join(' ')); } };
/** Drops a file on an element, as if it had been dragged in from the desktop. */
async function drop(page, selector, file, type) {
  const b64 = readFileSync(file).toString('base64');
  await page.evaluate(({ selector, b64, name, type }) => {
    const bin = atob(b64), u = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i);
    const dt = new DataTransfer(); dt.items.add(new File([u], name, { type }));
    const el = document.querySelector(selector);
    for (const ev of ['dragover', 'drop']) el.dispatchEvent(new DragEvent(ev, { bubbles: true, cancelable: true, dataTransfer: dt }));
  }, { selector, b64, name: basename(file), type });
}

try {
  browser = await chromium.launch({ ...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }), args: ['--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'] });
  const errors = [];
  const studio = await browser.newPage({ viewport: { width: 1280, height: 860 } });
  studio.on('pageerror', (e) => errors.push('Studio: ' + e.message));
  let first = '', count = 0;

  await step('The Studio asks for the password and lets the author in', async () => {
    await studio.goto(BASE + '/studio/'); await studio.fill('.gate input', PASSWORD); await studio.keyboard.press('Enter'); await studio.waitForSelector('.side .row');
  });
  await step('A PDF dropped on a folder becomes pages', async () => {
    await studio.click('.side .row:has-text("More Stories") .open');
    await drop(studio, '.main', pdf, 'application/pdf');
    await studio.waitForSelector('.progress', { timeout: 15000 });
    await studio.waitForFunction(() => !document.querySelector('.progress') && document.querySelectorAll('.cell:not(.new)').length > 0, null, { timeout: 180000 });
    const names = await studio.$$eval('.cell:not(.new) .name', (e) => e.map((x) => x.textContent));
    count = names.length; first = names[0];
    await studio.screenshot({ path: join(shots, '1-imported.png') });
    return count + ' pages, first is “' + first + '”';
  });
  await step('A page opens in the editor with its text, and its sketches where they were drawn', async () => {
    // a page with sketches: each must sit between lines, not above them all
    await studio.click('.cell:has-text("Balance")'); await studio.waitForSelector('.wr-sketch');
    const order = await studio.$$eval('.writer .ProseMirror > *', (e) => e.map((x) => (x.classList.contains('wr-sketch') ? 'S' : 'p')).join(''));
    if (!/^p+Sp/.test(order)) throw new Error('The sketches are not in among the lines: ' + order);
    await studio.click('.side .row:has-text("More Stories") .open'); await studio.waitForSelector('.cells');
    await studio.click('.cell:not(.new)'); await studio.waitForSelector('.editor .title');
    await studio.waitForFunction(() => (document.querySelector('.writer .ProseMirror')?.textContent || '').length > 0);
    const lines = await studio.$$eval('.writer .ProseMirror > p', (e) => e.length), sketches = await studio.$$eval('.wr-sketch', (e) => e.length);
    await studio.waitForSelector('.panel canvas');
    return lines + ' lines, ' + sketches + ' sketch' + (sketches === 1 ? '' : 'es');
  });
  await step('Typing is saved and kept in history', async () => {
    await studio.click('.writer .ProseMirror p'); await studio.keyboard.press('Control+End'); await studio.keyboard.type('\nA line added by the test.'); await studio.click('.title');
    await studio.waitForTimeout(1500); await studio.reload(); await studio.waitForSelector('.editor .title');
    await studio.waitForFunction(() => (document.querySelector('.writer .ProseMirror')?.textContent || '').includes('A line added by the test.'));
    const points = Number(await studio.getAttribute('.history input', 'max')) + 1;
    return points + ' points in history';
  });
  await step('Highlighted words can be given particles; the marker stays on its words through typing and a reload', async () => {
    const line = studio.locator('.writer .ProseMirror p', { hasText: 'A line added by the test.' });
    await line.click();
    await line.evaluate((el) => { const t = el.firstChild, r = document.createRange(); r.setStart(t, 2); r.setEnd(t, 12); const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r); });
    await studio.getByRole('button', { name: 'Attach particles to these words' }).click();
    await studio.waitForSelector('.wr-mark');
    await studio.waitForFunction(() => /line added/.test(document.querySelector('.threadhead p')?.textContent || ''));     // the companion has turned to the marker
    await line.click({ position: { x: 2, y: 8 } }); await studio.keyboard.press('Home'); await studio.keyboard.type('Now: '); await studio.click('.title');
    await studio.waitForTimeout(1500); await studio.reload(); await studio.waitForSelector('.wr-mark');
    const words = await studio.textContent('.wr-mark');
    if (words !== 'line added') throw new Error('The marker is on “' + words + '”, not on the words it was put on.');
    return 'on “' + words + '”';
  });
  await step('The bar under the preview offers to play, record and upload', async () => {
    const offers = await studio.$$eval('.audio button', (e) => e.map((x) => x.getAttribute('aria-label')));
    for (const want of ['Play the page through, without a recording', 'Record this page', 'Upload a recording']) if (!offers.includes(want)) throw new Error('The bar is missing: ' + want);
    if (await studio.$('.panel .play')) throw new Error('The preview should have no play button of its own');
  });
  await step('The page cannot be published without a recording', async () => {
    if (!(await studio.$('.pub .btn:disabled'))) throw new Error('The Publish button should be greyed out until there is a recording');
  });
  await step('A recording dropped on the editor is attached', async () => {
    await drop(studio, '.editor', wav, 'audio/wav'); await studio.waitForSelector('.audio .time');
    await studio.waitForFunction(() => /0:12/.test(document.querySelector('.audio .time').textContent));
  });
  await step('The preview reads along while the recording plays', async () => {
    const before = await studio.$eval('.panel .stepper p', (e) => e.textContent);
    await studio.click('.audio .round'); await studio.waitForTimeout(7000);
    const during = await studio.$eval('.panel .stepper p', (e) => e.textContent);
    await studio.screenshot({ path: join(shots, '2-editor.png') });
    await studio.click('.audio .round');
    if (during === before) throw new Error('The preview stayed on “' + before + '”');
  });
  await step('The page, then its folder, are published', async () => {
    await studio.click('.pub .btn'); await studio.click('.dialog .primary'); await studio.waitForSelector('.pub .btn.quiet');
    await studio.click('.side .row:has-text("More Stories") .open'); await studio.waitForSelector('.cells');
    if (await studio.$('.side .row.dim:has-text("More Stories")')) {        // a hidden folder is published; a visible one is left as it is
      await studio.hover('.side .row:has-text("More Stories")'); await studio.click('.side .row:has-text("More Stories") .eye:not(.more)'); await studio.click('.dialog .primary');
    }
    await studio.waitForSelector('.side .row:has-text("More Stories"):not(.hid)');
  });
  await step('Editing a published page changes nothing for readers until it is published again', async () => {
    const seen = () => studio.evaluate(async () => (await (await fetch('/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query: '{ library { collections { id chapters { pages { lines { text } } } } } }' }) })).json()).data.library.collections.find((c) => c.id === 'dotwork').chapters[0].pages[0].lines.map((l) => l.text).join('|'));
    await studio.click('.side .row:has-text("More Stories") .open'); await studio.click('.cell:not(.new)'); await studio.waitForSelector('.pub .btn.quiet');
    const before = await seen();
    await studio.click('.writer .ProseMirror p'); await studio.keyboard.press('Control+End'); await studio.keyboard.type('\nWritten after publishing.'); await studio.click('.title');
    await studio.waitForSelector('.pub:has-text("Publish changes")');
    if ((await seen()) !== before) throw new Error('Readers saw the edit before it was published');
    await studio.click('.pub .btn'); await studio.click('.dialog .primary'); await studio.waitForSelector('.pub .btn.quiet');
    if (!(await seen()).includes('Written after publishing.')) throw new Error('Readers did not get the published changes');
    const dots = await studio.$$eval('.history b', (e) => e.map((x) => x.className || 'ring'));
    await studio.click('.side .row:has-text("More Stories") .open'); await studio.waitForSelector('.cells');
    return 'history shows ' + dots.length + ' published points, one live';
  });
  await step('The home rabbit is pointed at the collection, and that change is published', async () => {
    await studio.click('.side .row:has-text("Welcome") .open'); await studio.waitForSelector('.editor .title');
    // on a new empty line, the plus in the margin offers a rabbit
    await studio.click('.writer .ProseMirror p:last-of-type'); await studio.keyboard.press('End'); await studio.keyboard.press('Enter');
    await studio.click('.wr-plus .icon'); await studio.click('.wr-plus .menu button'); await studio.fill('.wr-pick .input', 'More Stories'); await studio.keyboard.press('Enter');
    await studio.waitForSelector('.wr-rabbit[data-rabbit="/dotwork"]');
    await studio.click('.title'); await studio.waitForSelector('.pub:has-text("Publish changes")');
    await studio.click('.pub .btn'); await studio.click('.dialog .primary'); await studio.waitForSelector('.pub .btn.quiet');
  });

  const reader = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  reader.on('pageerror', (e) => errors.push('Reader: ' + e.message));
  await step('A reader with no password cannot see drafts or edit', async () => {
    await reader.goto(BASE + '/');
    const out = await reader.evaluate(async () => (await fetch('/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query: '{ folders { id } }' }) })).json());
    if (!out.errors) throw new Error('The folders were readable without signing in');
    const lib = await reader.evaluate(async () => (await fetch('/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query: '{ library { collections { id chapters { pages { title } } } } }' }) })).json());
    const pages = lib.data.library.collections.find((c) => c.id === 'dotwork')?.chapters.flatMap((c) => c.pages) || [];
    if (pages.length !== 1) throw new Error('Readers should see exactly the one published page, and see ' + pages.length);
    return 'of ' + count + ' imported pages, readers see 1';
  });
  await step('The Reader opens on the poem, and the rabbit leads to the new page', async () => {
    await reader.waitForSelector('#lines p'); await reader.waitForTimeout(1200);
    for (let i = 0; i < 4; i++) await reader.keyboard.press('ArrowDown');
    await reader.waitForSelector('#enter.on'); await reader.waitForTimeout(900); await reader.screenshot({ path: join(shots, '3-home.png') });
    await reader.click('#enter'); await reader.waitForFunction(() => location.hash.startsWith('#/dotwork/'), null, { timeout: 8000 });
    await reader.waitForTimeout(2500);
    const title = await reader.$eval('#lines p', (e) => e.textContent);
    if (title !== first) throw new Error('Expected “' + first + '”, found “' + title + '”');
  });
  await step('Play starts the recording and the lines follow it', async () => {
    await reader.click('#play'); await reader.waitForTimeout(6000);
    const at = await reader.evaluate(() => [...document.querySelectorAll('#lines p')].findIndex((p) => p.classList.contains('now')));
    await reader.screenshot({ path: join(shots, '4-reading.png') });
    if (at < 1) throw new Error('After six seconds the Reader was still on its first line');
    return 'on line ' + (at + 1) + ' after six seconds';
  });
  await step('Nothing went wrong on either page', async () => { if (errors.length) throw new Error(errors.join(' | ')); });
} catch (err) { failed = failed || 'starting the browser'; steps.push('  FAIL ' + String(err.message || err).split('\n')[0]); }

if (browser) await browser.close();
stop();
console.log('\n' + steps.join('\n') + '\n\n' + (failed ? 'Stopped at: ' + failed : 'The whole path works.') + '  Screenshots: e2e-shots/');
process.exit(failed ? 1 : 0);
