// The rules the server enforces, checked through the API itself.
// Runs with Postgres inside the process, so it needs nothing installed:  pnpm test
import assert from 'node:assert/strict';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { before, test } from 'node:test';
import { createYoga } from 'graphql-yoga';
import { connect, upgrade } from '../src/db.ts';
import { recordMissing } from '../src/history.ts';
import { keepCues, schema } from '../src/schema.ts';
import { seed } from '../src/seed.ts';
import { diskStorage } from '../src/storage.ts';

let yoga: { fetch: (url: string, init: RequestInit) => Response | Promise<Response> };

async function run(query: string, variables?: Record<string, unknown>): Promise<{ data?: any; errors?: { message: string }[] }> {
  const res = await yoga.fetch('http://test/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query, variables }) });
  return res.json() as any;
}
const ok = async (query: string, variables?: Record<string, unknown>) => { const out = await run(query, variables); assert.equal(out.errors, undefined, out.errors?.[0]?.message ?? ''); return out.data; };

async function attachRecording(pageId: string) {
  const form = new FormData();
  form.append('operations', JSON.stringify({ query: 'mutation($pageId: ID!, $file: File!) { setRecording(pageId: $pageId, file: $file) { hasAudio } }', variables: { pageId, file: null } }));
  form.append('map', JSON.stringify({ 0: ['variables.file'] }));
  form.append('0', new File([new Uint8Array([82, 73, 70, 70])], 'voice.wav', { type: 'audio/wav' }));
  const res = await yoga.fetch('http://test/graphql', { method: 'POST', body: form });
  const out = (await res.json()) as any;
  assert.equal(out.errors, undefined, out.errors?.[0]?.message ?? '');
}

before(async () => {
  const db = await connect('pglite://memory');
  (globalThis as any).__db = db;
  await seed(db);
  await recordMissing(db);
  yoga = createYoga<{}, any>({ schema, context: { db, storage: diskStorage(mkdtempSync(join(tmpdir(), 'fl-test-'))) }, logging: false });
});

test('a new database starts with the home poem and the first two pages', async () => {
  const { library } = await ok('{ library { home { title } collections { title chapters { title pages { title } } } } }');
  assert.equal(library.home.title, 'Welcome');
  assert.deepEqual(library.collections[0].chapters[0].pages.map((p: any) => p.title), ['Who Goes There?', 'Echo on the Hill']);
});

test('a page cannot be made visible without a recording', async () => {
  const { createPage } = await ok('mutation { createPage(folderId: "sample-stories", title: "Quiet") { id visible } }');
  assert.equal(createPage.visible, false);
  const refused = await run('mutation($id: ID!) { setPageVisible(id: $id, visible: true) { id } }', { id: createPage.id });
  assert.match(refused.errors![0].message, /needs a recording/);
  await attachRecording(createPage.id);
  const shown = await ok('mutation($id: ID!) { setPageVisible(id: $id, visible: true) { visible } }', { id: createPage.id });
  assert.equal(shown.setPageVisible.visible, true);
  // taking the recording off the draft leaves what readers see alone, but the draft cannot be published as it is
  const removed = await ok('mutation($id: ID!) { removeRecording(pageId: $id) { visible hasAudio changed publishable } }', { id: createPage.id });
  assert.deepEqual(removed.removeRecording, { visible: true, hasAudio: false, changed: true, publishable: false });
  const again = await run('mutation($id: ID!) { publishPage(id: $id) { id } }', { id: createPage.id });
  assert.match(again.errors![0].message, /needs a recording/);
});

test('readers see a page only when it, its folder and its book are all visible', async () => {
  const { createFolder: book } = await ok('mutation { createFolder(title: "Book") { id } }');
  const { createFolder: chapter } = await ok('mutation($p: ID) { createFolder(title: "Chapter", parentId: $p) { id parentId } }', { p: book.id });
  assert.equal(chapter.parentId, book.id);
  const { createPage: page } = await ok('mutation($f: ID!) { createPage(folderId: $f, title: "Deep") { id } }', { f: chapter.id });
  await attachRecording(page.id);
  await ok('mutation($id: ID!) { setPageVisible(id: $id, visible: true) { id } }', { id: page.id });
  const titles = async () => (await ok('{ library { collections { title chapters { title pages { title } } } } }')).library.collections.find((c: any) => c.title === 'Book');
  assert.equal(await titles(), undefined);                               // the book is hidden
  await ok('mutation($id: ID!) { setFolderVisible(id: $id, visible: true) { id } }', { id: book.id });
  assert.deepEqual((await titles()).chapters, []);                       // the chapter is still hidden
  await ok('mutation($id: ID!) { setFolderVisible(id: $id, visible: true) { id } }', { id: chapter.id });
  assert.deepEqual((await titles()).chapters, [{ title: 'Chapter', pages: [{ title: 'Deep' }] }]);
});

test('folders nest one level and no deeper', async () => {
  const { createFolder: a } = await ok('mutation { createFolder(title: "A") { id } }');
  const { createFolder: b } = await ok('mutation($p: ID) { createFolder(title: "B", parentId: $p) { id } }', { p: a.id });
  const deeper = await run('mutation($p: ID) { createFolder(title: "C", parentId: $p) { id } }', { p: b.id });
  assert.match(deeper.errors![0].message, /cannot hold more folders/);
  const { createFolder: other } = await ok('mutation { createFolder(title: "Other") { id } }');
  const bookIntoBook = await run('mutation($ids: [ID!]!, $p: ID) { orderFolders(ids: $ids, parentId: $p) { id } }', { ids: [a.id], p: other.id });
  assert.match(bookIntoBook.errors![0].message, /holds folders cannot go inside/);
});

test('history only grows, and going back changes the draft, not what readers see', async () => {
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Remembered") { id } }');
  const save = (lines: string[]) => ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { id } }', { id: page.id, lines });
  const history = async () => (await ok('query($id: ID!) { page(id: $id) { visible hasAudio lines { text } history { id kind live } } }', { id: page.id })).page;
  await save(['Remembered', 'First.']);
  await save(['Remembered', 'First.']);                                  // nothing changed: no new point
  await attachRecording(page.id);
  await ok('mutation($id: ID!) { setPageVisible(id: $id, visible: true) { id } }', { id: page.id });
  await save(['Remembered', 'Second.']);
  let now = await history();
  assert.deepEqual(now.history.map((h: any) => h.kind), ['createPage', 'savePageText', 'setRecording', 'savePageText']);
  assert.deepEqual(now.history.map((h: any) => h.live), [false, false, true, false]);            // published as it stood with its recording
  const firstEdit = now.history[1].id;
  const { past } = await ok('query($p: ID!, $at: ID!) { past(pageId: $p, pointId: $at) { audioUrl lines { text } } }', { p: page.id, at: firstEdit });
  assert.deepEqual(past, { audioUrl: null, lines: [{ text: 'Remembered' }, { text: 'First.' }] });
  await ok('mutation($p: ID!, $at: ID!) { restorePoint(pageId: $p, pointId: $at) { id } }', { p: page.id, at: firstEdit });
  now = await history();
  assert.equal(now.lines[1].text, 'First.');
  assert.deepEqual([now.visible, now.hasAudio], [true, false]);
  assert.equal(now.history.length, 5);                                   // the later points are still there
  assert.equal(now.history[4].kind, 'restore');
});

test('a line keeps its picture cue when the text around it changes', () => {
  const old = [{ text: 'Title', cue: { field: 0.1, stage: 0 } }, { text: 'One', cue: { field: 1, stage: 1 } }, { text: 'Two', cue: { field: 1, stage: 3 } }];
  const next = keepCues(old, ['Title', 'New line', 'One', 'Two reworded', 'Two']);
  assert.deepEqual(next.map((l) => (l.cue as any).stage), [0, 0, 1, 1, 3]);
});

test('with no key set, the companion says no AI is connected', async () => {
  delete process.env.ANTHROPIC_API_KEY;
  assert.equal((await ok('{ aiReady }')).aiReady, false);
  const out = await run('mutation { converse(pageId: "who-goes-there", message: "Hello") { reply } }');
  assert.match(out.errors![0].message, /No AI is connected/);
});

test('pages can sit outside any folder, and the first of them is home', async () => {
  const { createPage: page } = await ok('mutation { createPage(title: "About") { id folderId } }');
  assert.equal(page.folderId, null);
  const { loose } = await ok('{ loose { id } }');
  assert.deepEqual(loose.map((p: any) => p.id), ['welcome', page.id]);
  await ok('mutation($ids: [ID!]!) { orderPages(ids: $ids) }', { ids: [page.id, 'welcome'] });
  assert.equal((await ok('{ homePage { id } }')).homePage.id, page.id);
  // readers meet the first visible one; the new page has no recording, so it is still the poem
  assert.equal((await ok('{ library { home { id } } }')).library.home.id, 'welcome');
  await ok('mutation($ids: [ID!]!) { orderPages(ids: $ids) }', { ids: ['welcome', page.id] });
});

test('links and rabbits are read out of a line', async () => {
  const { pieces, plain, rabbitOf } = await import('../../../packages/content/src/index.ts');
  assert.deepEqual(pieces('A [deeper truth](/sample-stories) inside'), [{ text: 'A ' }, { text: 'deeper truth', to: '/sample-stories' }, { text: ' inside' }]);
  assert.equal(plain('A [deeper truth](/sample-stories) inside'), 'A deeper truth inside');
  assert.equal(rabbitOf('[rabbit](/sample-stories)'), '/sample-stories');
  assert.equal(rabbitOf('The [rabbit](/x) ran'), null);
});

test('without signing in, only the library can be read', async () => {
  const db = await connect('pglite://memory');
  await seed(db);
  const locked = createYoga<{}, any>({ schema, context: { db, storage: diskStorage(mkdtempSync(join(tmpdir(), 'fl-test-'))), authed: false }, logging: false });
  const ask = async (query: string) => (await locked.fetch('http://test/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query }) })).json() as any;
  assert.equal((await ask('{ library { home { title } } }')).data.library.home.title, 'Welcome');
  assert.match((await ask('{ folders { id } }')).errors[0].message, /Sign in/);
  assert.match((await ask('mutation { deletePage(id: "welcome") }')).errors[0].message, /Sign in/);
  assert.equal((await ask('{ library { home { title } } }')).data.library.home.title, 'Welcome');
});

test('a session is good only with the right password and until it runs out', async () => {
  const { makeAuth } = await import('../src/auth.ts');
  const auth = makeAuth('opensesame');
  assert.equal(auth.check('nope'), 'wrong');
  assert.equal(auth.check('opensesame'), 'ok');
  const cookie = auth.cookie(true, false).split(';')[0];
  assert.equal(auth.signedIn(cookie), true);
  assert.equal(auth.signedIn(cookie.slice(0, -2) + 'xx'), false);
  assert.equal(makeAuth('another').signedIn(cookie), false);
  assert.equal(makeAuth(undefined).signedIn(null), true);
});

test('a backup carries everything to another Studio', async () => {
  const { makeBackup, restoreBackup } = await import('../src/backup.ts');
  const from = await connect('pglite://memory'), fromFiles = diskStorage(mkdtempSync(join(tmpdir(), 'fl-test-')));
  await seed(from); await recordMissing(from);
  const a = createYoga<{}, any>({ schema, context: { db: from, storage: fromFiles }, logging: false });
  const ask = async (y: any, query: string) => { const out = (await (await y.fetch('http://test/graphql', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query }) })).json()) as any; assert.equal(out.errors, undefined, out.errors?.[0]?.message); return out.data; };
  const { createFolder: inner } = await ask(a, 'mutation { createFolder(title: "Drafts", parentId: "sample-stories") { id } }');
  await ask(a, `mutation { createPage(folderId: "${inner.id}", title: "Deep") { id } }`);
  await ask(a, 'mutation { savePageText(id: "welcome", lines: ["Welcome", "A new first line", "[rabbit](/sample-stories)"]) { id } }');
  await fromFiles.put('audio/x.wav', new Uint8Array([1, 2, 3]));
  await from.query(`update page set audio_key = 'audio/x.wav' where id = 'who-goes-there'`);
  const zip = await makeBackup(from, fromFiles);

  const to = await connect('pglite://memory'), toFiles = diskStorage(mkdtempSync(join(tmpdir(), 'fl-test-')));
  await seed(to);
  const done = await restoreBackup(to, toFiles, zip);
  assert.equal(done.files, 1);
  const b = createYoga<{}, any>({ schema, context: { db: to, storage: toFiles }, logging: false });
  const want = '{ folders { id parentId title pages { id title hasAudio } } loose { id } page(id: "welcome") { lines { text } history { kind } } }';
  assert.deepEqual(await ask(b, want), await ask(a, want));
  assert.deepEqual([...(await toFiles.get('audio/x.wav'))!], [1, 2, 3]);
  // a broken file changes nothing
  await assert.rejects(restoreBackup(to, toFiles, Buffer.from('not a zip at all, just some words')), /not a backup/);
  assert.deepEqual(await ask(b, want), await ask(a, want));
});

test('readers keep seeing the published version while the page is edited', async () => {
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Steady") { id } }');
  const save = (lines: string[]) => ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { id } }', { id: page.id, lines });
  const seen = async () => (await ok('{ library { collections { chapters { pages { id title lines { text } } } } } }')).library.collections.flatMap((c: any) => c.chapters).flatMap((c: any) => c.pages).find((p: any) => p.id === page.id);
  const mine = async () => (await ok('query($id: ID!) { page(id: $id) { visible changed lines { text } history { published live } } }', { id: page.id })).page;
  await save(['Steady', 'As published.']);
  await attachRecording(page.id);
  await ok('mutation($id: ID!) { publishPage(id: $id) { id } }', { id: page.id });
  assert.equal((await mine()).changed, false);

  await save(['Steady, renamed', 'Rewritten, not yet published.']);
  assert.deepEqual((await seen()).lines.map((l: any) => l.text), ['Steady', 'As published.']);
  assert.equal((await seen()).title, 'Steady');
  assert.equal((await mine()).changed, true);

  await ok('mutation($id: ID!) { publishPage(id: $id) { id } }', { id: page.id });
  assert.deepEqual((await seen()).lines.map((l: any) => l.text), ['Steady, renamed', 'Rewritten, not yet published.']);
  const now = await mine();
  assert.equal(now.changed, false);
  assert.equal(now.history.filter((h: any) => h.published).length, 2);
  assert.equal(now.history.filter((h: any) => h.live).length, 1);

  await save(['Steady, renamed', 'A change to throw away.']);
  await ok('mutation($id: ID!) { discardChanges(id: $id) { id } }', { id: page.id });
  assert.deepEqual([(await mine()).changed, (await mine()).lines[1].text], [false, 'Rewritten, not yet published.']);

  await ok('mutation($id: ID!) { unpublishPage(id: $id) { id } }', { id: page.id });
  assert.equal(await seen(), undefined);
  assert.equal((await mine()).lines[1].text, 'Rewritten, not yet published.');
});

test('erasing part of a sketch leaves those particles out, and can be undone', async () => {
  const { applyDirection } = await import('../src/ai.ts');
  const scene: any = { v: 2, scale: 1, mist: 0.5, layers: [{ id: 'lines', kind: 'lines', note: '', color: '#fff', knobs: {}, speed: 1, size: 1, alpha: 1, density: 1, points: [-0.9, 0.9, 0, 0, 0.9, -0.9] }] };
  const erased = applyDirection(scene, 0, 3, { erase: [{ left: 0, top: 0, right: 0.2, bottom: 0.2 }] }).scene as any;   // the top left corner
  assert.deepEqual(erased.holes, [[0, 0, 0.2, 0.2]]);
  assert.equal(erased.layers[0].points.length, 6);                    // the points themselves are kept, so it can be undone
  assert.deepEqual((applyDirection(erased, 0, 3, { restore: true }).scene as any).holes, []);
});

test('an animation is on the page while the text refers to it; taken out of the text it is kept, and history brings it back', async () => {
  const { keep } = await import('../src/scenes.ts');
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Marked") { id } }');
  const db = (globalThis as any).__db;
  // an animation with nothing under it, as the companion makes them
  const scene = await keep(db, { v: 2, scale: 1, mist: 0.5, layers: [{ id: 'drawn-a', drawn: true, kind: 'lines', note: '', color: '#fff', knobs: {}, speed: 1, size: 1, alpha: 1, density: 1, points: [0, 0, 0.5, 0.5] }] });
  await db.query(`insert into marker (id, page_id, scene) values ('made1', $1, $2)`, [page.id, JSON.stringify(scene)]);
  const save = (lines: string[]) => ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { lines { text } markers { id kind line words stillUrl sources { url } scene } history { id } } }', { id: page.id, lines }).then((d) => d.savePageText);
  const where = (p: any) => p.markers.map((m: any) => [m.id, m.kind, m.line, m.words]);
  // a line of its own gives it a place
  const kept = await save(['Marked', 'One.', '[picture](~made1)', 'Two.']);
  assert.deepEqual(where(kept), [['made1', 'block', 2, null]]);
  assert.match(kept.markers[0].stillUrl, /^\/still\/made1\.png/);
  // what a layer is made of is stored apart from the scene, and put back when the scene is asked for
  assert.equal(scene.layers[0].points, undefined);
  assert.match(scene.layers[0].shape, /^shp_/);
  assert.deepEqual(kept.markers[0].scene.layers[0].points, [0, 0, 0.5, 0.5]);
  const withIt = kept.history[kept.history.length - 1].id;
  // the same animation, moved onto words: it is wherever the text says it is
  assert.deepEqual(where(await save(['Marked', 'One.', '[Two](~made1).'])), [['made1', 'words', 2, 'Two']]);
  // a mark on words not seen before makes a new animation, with nothing drawn yet
  const two = await save(['Marked', '[One](~mark-new).', '[Two](~made1).']);
  assert.deepEqual([where(two), two.markers[0].scene.layers], [[['mark-new', 'words', 1, 'One'], ['made1', 'words', 2, 'Two']], []]);
  // out of the text: off the page, but kept
  assert.deepEqual(where(await save(['Marked', 'One.', 'Two.'])), []);
  assert.equal((await db.query(`select removed from marker where id = 'made1'`)).rows[0].removed, true);
  // typing the mark back returns it, as it was
  assert.deepEqual((await save(['Marked', 'One.', 'Two.', '[picture](~made1)'])).markers[0].scene.layers[0].points, [0, 0, 0.5, 0.5]);
  // and so does going back to when it was there
  await save(['Marked', 'One.', 'Two.']);
  const back = (await ok('mutation($p: ID!, $at: ID!) { restorePoint(pageId: $p, pointId: $at) { lines { text } markers { id kind line } } }', { p: page.id, at: withIt })).restorePoint;
  assert.deepEqual([back.markers, back.lines[2].text], [[{ id: 'made1', kind: 'block', line: 2 }], '[picture](~made1)']);
});

test('a marker has its own kept conversation, in which only its picture can be changed', async () => {
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Talk") { id } }');
  await ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { id } }', { id: page.id, lines: ['Talk', 'We [never](~mark-talk) [left](~mark-other).'] });
  // a stand-in for the AI: it tries to draw into the other marker, then answers
  const real = globalThis.fetch, asked: any[] = [];
  process.env.ANTHROPIC_API_KEY = 'test';
  globalThis.fetch = (async (_url: any, init: any) => {
    const body = JSON.parse(init.body); asked.push(body);
    const last = body.messages[body.messages.length - 1];
    const out = typeof last.content === 'string'
      ? { stop_reason: 'tool_use', content: [{ type: 'tool_use', id: 't1', name: 'change_picture', input: { pictureId: 'mark-other', draw: [{ id: 'ring', paths: [{ d: 'M50 15 A35 35 0 1 1 49.9 15 Z' }] }] } }] }
      : { stop_reason: 'end_turn', content: [{ type: 'text', text: 'A ring, turning.' }] };
    return new Response(JSON.stringify(out), { headers: { 'content-type': 'application/json' } });
  }) as any;
  try {
    const say = (message: string, markerId?: string) => ok('mutation($p: ID!, $m: String!, $k: ID) { converse(pageId: $p, message: $m, markerId: $k) { reply changedMarkers page { markers { id scene } } } }', { p: page.id, m: message, k: markerId }).then((d) => d.converse);
    const first = await say('A slow ring.', 'mark-talk');
    assert.deepEqual(first.changedMarkers, ['mark-talk']);                // the open marker, whatever the AI named
    assert.deepEqual(first.page.markers.map((m: any) => [m.id, m.scene.layers.length]), [['mark-talk', 1], ['mark-other', 0]]);
    assert.equal(asked[0].tools.some((t: any) => t.name === 'add_picture'), false);
    await say('Is the second line clear?');                               // the page's own conversation
    await say('Slower.', 'mark-talk');
    // the second time, the AI was handed what was said before in this conversation, and not the page's
    const sent = asked[asked.length - 2].messages.map((m: any) => (typeof m.content === 'string' ? m.content : '')).join('\n');
    assert.match(sent, /A slow ring\./); assert.match(sent, /A ring, turning\./); assert.doesNotMatch(sent, /second line clear/);
    const thread = (markerId?: string) => ok('query($p: ID!, $k: ID) { thread(pageId: $p, markerId: $k) { who text } }', { p: page.id, k: markerId }).then((d) => d.thread.map((m: any) => m.who + ': ' + m.text));
    assert.deepEqual(await thread('mark-talk'), ['author: A slow ring.', 'ai: A ring, turning.', 'author: Slower.', 'ai: A ring, turning.']);
    assert.deepEqual(await thread(), ['author: Is the second line clear?', 'ai: A ring, turning.']);
  } finally { globalThis.fetch = real; delete process.env.ANTHROPIC_API_KEY; }
});

test('an image can be placed in the page or kept with a marker; the AI is shown it and can trace it', async () => {
  const { renderScene } = await import('@dotwork/importer');
  const drawing = () => new Uint8Array(renderScene({ v: 2, scale: 1, mist: 0, layers: [{ id: 'a', kind: 'lines', note: '', color: '#ffffff', knobs: {}, speed: 1, size: 2, alpha: 1, density: 1, points: [0, 0, 0.3, 0.3, -0.3, 0.2] }] } as any, 96));   // any picture will do: a dark square with a few dots
  const send = async (query: string, variables: Record<string, unknown>, name: string, bytes: Uint8Array) => {
    const form = new FormData();
    form.append('operations', JSON.stringify({ query, variables: { ...variables, file: null } })); form.append('map', JSON.stringify({ 0: ['variables.file'] })); form.append('0', new File([bytes as any], name));
    return (await (await yoga.fetch('http://test/graphql', { method: 'POST', body: form })).json()) as any;
  };
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Images") { id } }');
  await ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { id } }', { id: page.id, lines: ['Images', 'We [never](~mark-img) left.'] });
  // placed in the page: a marker of its own, traced straight away
  const placed = (await send('mutation($p: ID!, $file: File!) { addImage(pageId: $p, line: 1, file: $file) { id kind line sources { origin use } scene } }', { p: page.id }, 'ring.png', drawing())).data.addImage;
  assert.deepEqual([placed.kind, placed.line, placed.sources, placed.scene.aspect, placed.scene.layers.length > 0], ['block', 2, [{ origin: 'document', use: 'traced' }], 1, true]);
  assert.equal((await ok('query($p: ID!) { page(id: $p) { lines { text } } }', { p: page.id })).page.lines[2].text, `[picture](~${placed.id})`);   // on a line of its own, after the line asked for
  assert.match((await send('mutation($p: ID!, $file: File!) { addImage(pageId: $p, line: 1, file: $file) { id } }', { p: page.id }, 'notes.txt', new Uint8Array([1, 2, 3]))).errors[0].message, /not an image/);
  // kept with a marker: only looked at
  const kept = (await send('mutation($m: ID!, $file: File!) { addSource(markerId: $m, file: $file) { sources { id origin use url } } }', { m: 'mark-img' }, 'idea.png', drawing())).data.addSource.sources;
  assert.deepEqual(kept.map((x: any) => [x.origin, x.use]), [['chat', 'reference']]);
  const real = globalThis.fetch, asked: any[] = [];
  process.env.ANTHROPIC_API_KEY = 'test';
  globalThis.fetch = (async (_url: any, init: any) => {
    const body = JSON.parse(init.body); asked.push(body);
    const last = body.messages[body.messages.length - 1];
    const out = typeof last.content === 'string' ? { stop_reason: 'tool_use', content: [{ type: 'tool_use', id: 't1', name: 'trace_image', input: { imageId: kept[0].id } }] } : { stop_reason: 'end_turn', content: [{ type: 'text', text: 'Traced.' }] };
    return new Response(JSON.stringify(out), { headers: { 'content-type': 'application/json' } });
  }) as any;
  try {
    const out = (await ok('mutation($p: ID!, $i: [ID!]) { converse(pageId: $p, message: "Make it out of this.", markerId: "mark-img", images: $i) { page { markers { id scene sources { use } } } } }', { p: page.id, i: [kept[0].id] })).converse;
    const first = asked[0].messages[0].content;
    assert.ok(first.some((b: any) => b.type === 'text' && b.text.includes('Image ' + kept[0].id)) && first.some((b: any) => b.type === 'image'));
    assert.ok(asked[0].tools.some((t: any) => t.name === 'trace_image'));
    assert.match(asked[0].messages[asked[0].messages.length - 1].content, /giving you image/);
    const mine = out.page.markers.find((m: any) => m.id === 'mark-img');
    assert.ok(mine.scene.layers.length > 0 && mine.scene.layers.every((l: any) => l.id.startsWith('img-')));
    assert.deepEqual(mine.sources, [{ use: 'traced' }]);
    const thread = (await ok('query($p: ID!) { thread(pageId: $p, markerId: "mark-img") { who images } }', { p: page.id })).thread;
    assert.deepEqual(thread.map((m: any) => [m.who, m.images.length]), [['author', 1], ['ai', 0]]);
  } finally { globalThis.fetch = real; delete process.env.ANTHROPIC_API_KEY; }
});

test('the companion sets how a picture moves and changes over time, and looks at it moving before it answers', async () => {
  const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Moves") { id } }');
  await ok('mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { id } }', { id: page.id, lines: ['Moves', '[Floating Leaf](~mark-move).'] });
  const real = globalThis.fetch, asked: any[] = [];
  process.env.ANTHROPIC_API_KEY = 'test';
  globalThis.fetch = (async (_url: any, init: any) => {
    const body = JSON.parse(init.body); asked.push(body);
    const last = body.messages[body.messages.length - 1];
    const out = typeof last.content === 'string'
      ? { stop_reason: 'tool_use', content: [{ type: 'tool_use', id: 't1', name: 'change_picture', input: { pictureId: 'mark-move', draw: [{ id: 'ring', paths: [{ d: 'M50 15 A35 35 0 1 1 49.9 15 Z' }], knobs: { turn: 0.4, breathe: 1 }, speed: 0.5 }], steps: [{ at: 'start', over: 3, from: 'mist' }, { at: { word: 1 }, over: 2, layers: { 'drawn-ring': { knobs: { scatter: 1 } } } }, { at: 'end', over: 2, to: 'fall' }] } }] }
      : { stop_reason: 'end_turn', content: [{ type: 'text', text: 'It gathers, turns, and scatters on “Mind”.' }] };
    return new Response(JSON.stringify(out), { headers: { 'content-type': 'application/json' } });
  }) as any;
  try {
    const frame = { label: 'arriving (0.9s)', image: 'data:image/jpeg;base64,/9j/4AAQ' };
    const first = (await ok('mutation($p: ID!) { converse(pageId: $p, message: "Gather from mist, scatter on Leaf.", markerId: "mark-move", canLook: true) { reply look { token markerId } page { markers { id scene } } } }', { p: page.id })).converse;
    // it has changed the picture, and stopped to look before answering
    assert.deepEqual([first.reply, first.look.markerId], ['', 'mark-move']);
    const scene = first.page.markers[0].scene;
    assert.deepEqual([scene.layers[0].knobs, scene.layers[0].speed], [{ shimmer: 1, turn: 0.4, breathe: 1 }, 0.5]);
    assert.deepEqual(scene.steps, [{ at: 'start', over: 3, from: 'mist' }, { at: { word: 1 }, over: 2, layers: { 'drawn-ring': { knobs: { scatter: 1 } } } }, { at: 'end', over: 2, to: 'fall' }]);
    assert.deepEqual((await ok('query($p: ID!) { thread(pageId: $p, markerId: "mark-move") { who } }', { p: page.id })).thread, []);      // nothing is kept until it has answered
    const then = (await ok('mutation($t: ID!, $f: [FrameInput!]!) { look(token: $t, frames: $f) { reply look { token } } }', { t: first.look.token, f: [frame] })).look;
    assert.deepEqual([then.reply, then.look], ['It gathers, turns, and scatters on “Mind”.', null]);
    // the frames reached it, after the result of its change, with their labels
    const sent = asked[asked.length - 1].messages.at(-1).content;
    assert.deepEqual(sent.map((b: any) => b.type).slice(-3), ['text', 'text', 'image']);
    assert.match(sent.at(-2).text, /arriving/);
    assert.deepEqual((await ok('query($p: ID!) { thread(pageId: $p, markerId: "mark-move") { who } }', { p: page.id })).thread.map((m: any) => m.who), ['author', 'ai']);
    assert.match((await run('mutation($t: ID!) { look(token: $t, frames: []) { reply } }', { t: first.look.token })).errors![0].message, /stopped waiting/);
  } finally { globalThis.fetch = real; delete process.env.ANTHROPIC_API_KEY; }
});

test('a written behaviour is looked over before it is kept', async () => {
  const { lintCode, applyDirection } = await import('../src/ai.ts');
  const good = 'vec3 move(vec3 home, float seed, float t) {\n  float a = t * 0.2 * K_spin + seed * 6.28;\n  for (int i = 0; i < 4; i++) { a += 0.01; }\n  return home + 0.05 * vec3(cos(a), sin(a), 0.0);\n}';
  assert.equal(lintCode(good), null);
  assert.match(lintCode('float f() { return 1.0; }')!, /must define/);
  assert.match(lintCode(good + '\n#define X 1')!, /may not use "#"/);
  assert.match(lintCode(good.replace('home +', 'gl_Position.xyz +'))!, /may not use "gl_Position"/);
  assert.match(lintCode(good.replace('i < 4', 'i < 4000'))!, /loop/);
  assert.match(lintCode(good.replace('for (int i = 0; i < 4; i++) { a += 0.01; }', 'while (true) {}'))!, /may not use "while"/);
  // a good one is kept on its layer, with the knob it names; a bad one is not, and the rest of the change still happens
  const scene: any = { v: 2, scale: 1, mist: 0.5, layers: [{ id: 'lines', kind: 'lines', note: '', color: '#fff', knobs: { shimmer: 1 }, speed: 1, size: 1, alpha: 1, density: 1, points: [0, 0, 0.5, 0.5] }] };
  const kept = applyDirection(scene, 0, 3, { layers: [{ id: 'lines', code: good, knobs: { spin: 2 } }] });
  assert.deepEqual([(kept.scene.layers[0] as any).code, (kept.scene.layers[0] as any).knobs, kept.problems], [good, { shimmer: 1, spin: 2 }, []]);
  const refused = applyDirection(kept.scene, 0, 3, { layers: [{ id: 'lines', code: 'void main() {}', alpha: 0.5 }] });
  assert.deepEqual([(refused.scene.layers[0] as any).code, refused.scene.layers[0].alpha, refused.problems.length], [good, 0.5, 1]);
  assert.equal((applyDirection(kept.scene, 0, 3, { layers: [{ id: 'lines', code: null }] }).scene.layers[0] as any).code, undefined);
});

test('data from before markers is carried over: nothing is lost and a published page does not read as changed', async () => {
  const { carryOver } = await import('../src/scenes.ts');
  const { changedSince, publishedState } = await import('../src/history.ts');
  const old = await connect('pglite://memory', 10);                       // the tables as they were before markers
  const layer = (id: string, motion: string, points: number[], more = {}) => ({ id, kind: 'lines', note: '', color: '#ffffff', motion, size: 1, alpha: 1, density: 1, points, ...more });
  const sceneThen = { v: 1, scale: 1.2, mist: 0.5, layers: [layer('lines', 'orbit', [0, 0, 0.5, 0.5]), layer('wash1', 'drift', [0.1, 0.1])], holes: [[0, 0, 0.1, 0.1]] };
  const settings = (sc: any) => ({ ...sc, layers: sc.layers.map(({ points, ...rest }: any) => rest) });
  await old.query(`insert into page (id, title, position, visible, lines, published_id) values ('p1', 'Old', 0, true, $1, 'r2')`, [JSON.stringify([{ text: 'Old', cue: { field: 1, stage: 0 } }, { text: 'A line.', cue: { field: 1, stage: 0 } }])]);
  await old.query(`insert into picture (id, page_id, position, sketch_key, width, height, scene, chat) values ('pic1', 'p1', 1, 'sketches/p1-0.png', 400, 200, $1, $2)`, [JSON.stringify(sceneThen), JSON.stringify([{ who: 'author', text: 'Softer.' }, { who: 'ai', text: 'Done.' }])]);
  const lines = [{ text: 'Old', cue: { field: 1, stage: 0 } }, { text: 'A line.', cue: { field: 1, stage: 0 } }];
  // an earlier point, when the lines shimmered; then the published one, which is the page as it stands
  const earlier = { ...sceneThen, layers: [layer('lines', 'shimmer', [0, 0, 0.5, 0.5]), sceneThen.layers[1]] };
  await old.query(`insert into revision (id, page_id, seq, kind, state) values ('r1', 'p1', 0, 'import', $1)`, [JSON.stringify({ lines, audioKey: null, pictures: [{ id: 'pic1', fromLine: 0, settings: settings(earlier) }] })]);
  await old.query(`insert into revision (id, page_id, seq, kind, state, published_at) values ('r2', 'p1', 1, 'publish', $1, now())`, [JSON.stringify({ pictures: [{ settings: settings(sceneThen), id: 'pic1', fromLine: 1 }], audioKey: null, lines })]);

  // bring the same database up to date, as starting the new server does
  const db = await upgrade(old);

  const mark = (await db.query<any>(`select * from marker where id = 'pic1'`)).rows[0];
  assert.deepEqual([mark.scene.v, mark.scene.aspect, 'line' in mark], [2, 2, false]);
  // where it sat is now in the text: a line of its own under the line it sat under
  assert.deepEqual((await db.query<any>(`select lines from page where id = 'p1'`)).rows[0].lines.map((l: any) => l.text), ['Old', 'A line.', '[picture](~pic1)']);
  assert.deepEqual(mark.scene.layers.map((l: any) => [l.id, l.knobs, typeof l.shape, l.points, l.motion]), [['lines', { turn: 1 }, 'string', undefined, undefined], ['wash1', { drift: 1 }, 'string', undefined, undefined]]);
  assert.deepEqual((await db.query<any>('select points from shape where id = $1', [mark.scene.layers[0].shape])).rows[0].points, [0, 0, 0.5, 0.5]);
  assert.deepEqual((await db.query<any>(`select file_key, origin, use, width, height from source where marker_id = 'pic1'`)).rows, [{ file_key: 'sketches/p1-0.png', origin: 'pdf', use: 'traced', width: 400, height: 200 }]);
  assert.deepEqual((await db.query<any>(`select who, text from message where marker_id = 'pic1' order by at`)).rows, [{ who: 'author', text: 'Softer.' }, { who: 'ai', text: 'Done.' }]);
  // history holds the text as it was, marks included, and each animation's whole scene as it was at that point
  const live = await publishedState(db, 'p1');
  assert.deepEqual([live!.lines.map((l) => l.text), live!.markers.map((m) => m.id), (live!.markers[0].scene as any).layers[0].knobs], [['Old', 'A line.', '[picture](~pic1)'], ['pic1'], { turn: 1 }]);
  const first = (await db.query<any>(`select state from revision where id = 'r1'`)).rows[0].state;
  assert.deepEqual([first.pictures, first.lines.map((l: any) => l.text), first.markers[0].scene.layers[0].knobs, first.markers[0].scene.layers[0].shape], [undefined, ['Old', '[picture](~pic1)', 'A line.'], { shimmer: 1 }, mark.scene.layers[0].shape]);   // it sat a line higher then
  assert.equal(await changedSince(db, 'p1'), false);
  assert.equal(await carryOver(db), 0);                                    // a second time, there is nothing left to do
  // a marker on words from the step between is carried too: see the next test
});

test('markers kept beside the text are written into it: on their words, or on a line of their own, here and in history', async () => {
  const { changedSince, publishedState } = await import('../src/history.ts');
  const { layOnto } = await import('../src/align.ts');
  const old = await connect('pglite://memory', 13);                       // as it was when a marker's place was kept beside the text
  const cue = { field: 1, stage: 0 }, scene = { v: 2, scale: 1, mist: 0.5, aspect: 1, layers: [{ id: 'a', shape: 'shp_x', knobs: {}, speed: 1 }], holes: [], steps: [] };
  const lines = ['Then', 'I like to call [this place](/x) Floating Leaf.', '[rabbit](/collections)', 'We still stay.'].map((text) => ({ text, cue }));
  const timings = { for: 'Then\nI like to call this place Floating Leaf.\n\nWe still stay.', lines: [{ start: 0, end: 1, words: [0] }, { start: 1, end: 4, words: [1, 1.3, 1.6, 1.9, 2.2, 2.5, 3, 3.5] }, null, { start: 5, end: 6, words: [5, 5.3, 5.6] }] };
  await old.query(`insert into page (id, title, position, visible, lines, published_id, audio_key, timings) values ('p2', 'Then', 0, true, $1, 'q1', 'audio/x.mp3', $2)`, [JSON.stringify(lines), JSON.stringify(timings)]);
  const markers = [{ id: 'sketch1', kind: 'block', line: 1, starts: null, ends: null, words: null }, { id: 'mk-words', kind: 'words', line: 1, starts: 20, ends: 39, words: 'place Floating Leaf' }, { id: 'sketch2', kind: 'block', line: 1, starts: null, ends: null, words: null }, { id: 'mk-gone', kind: 'words', line: 3, starts: 3, ends: 8, words: 'never' }];
  for (const m of markers) await old.query('insert into marker (id, page_id, kind, line, starts, ends, words, scene, removed) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)', [m.id, 'p2', m.kind, m.line, m.starts, m.ends, m.words, JSON.stringify(scene), m.id === 'mk-gone']);
  await old.query(`insert into revision (id, page_id, seq, kind, state, published_at) values ('q1', 'p2', 0, 'publish', $1, now())`, [JSON.stringify({ lines, audioKey: 'audio/x.mp3', timings, markers: markers.filter((m) => m.id !== 'mk-gone').map((m) => ({ ...m, scene })) })]);
  const db = await upgrade(old);
  const want = ['Then', 'I like to call [this ](/x)[place](/x ~mk-words)[ Floating Leaf](~mk-words).', '[picture](~sketch1)', '[picture](~sketch2)', '[rabbit](/collections)', 'We still stay.'];
  const now = (await db.query<any>(`select lines, timings from page where id = 'p2'`)).rows[0];
  assert.deepEqual(now.lines.map((l: any) => l.text), want);                 // the one taken off the page before is not put back
  const live = await publishedState(db, 'p2');
  assert.deepEqual([live!.lines.map((l) => l.text), live!.markers.map((m) => Object.keys(m).sort().join())], [want, ['id,scene', 'id,scene', 'id,scene']]);
  assert.equal(await changedSince(db, 'p2'), false);                         // readers' version and the draft still agree
  // the recording's timings still fit: the words as read have not changed, only what is marked and which lines are not read
  assert.deepEqual(layOnto(now.timings, want), [timings.lines[0], timings.lines[1], null, null, null, timings.lines[3]]);
  assert.equal(layOnto(now.timings, [...want.slice(0, 5), 'We still stay at all.']), null);
});

test('the words a speech service heard are put back onto the page\'s lines', async () => {
  const { ontoLines, textOf, fits } = await import('../src/align.ts');
  const lines = ['Who Goes There?', 'Some people call this [place](/x) the sea.', '[rabbit](/sample-stories)', 'We still stay.'];
  assert.equal(textOf(lines), 'Who Goes There?\nSome people call this place the sea.\n\nWe still stay.');
  // the service cut "Who Goes There?" as three words but "still stay." as one run, and split "sea." in two
  const heard = [['Who', 0, 0.4], ['Goes', 0.4, 0.6], ['There?', 0.6, 1], ['Some', 2, 2.2], ['people', 2.2, 2.6], ['call', 2.6, 2.8], ['this', 2.8, 3], ['place', 3, 3.3], ['the', 3.3, 3.4], ['sea', 3.4, 3.8], ['.', 3.8, 3.9], ['We', 5, 5.2], ['stillstay.', 5.2, 6]].map(([text, start, end]) => ({ text, start, end })) as any;
  const timed = ontoLines(lines, heard);
  assert.deepEqual(timed[0], { start: 0, end: 1, words: [0, 0.4, 0.6] });
  assert.deepEqual(timed[1], { start: 2, end: 3.9, words: [2, 2.2, 2.6, 2.8, 3, 3.3, 3.4] });
  assert.equal(timed[2], null);                                       // the rabbit is not read
  assert.deepEqual(timed[3]!.words, [5, 5.2]);                         // "stay." was inside the service's run: it has no time of its own
  assert.equal(fits({ for: textOf(lines), lines: timed }, lines), true);
  assert.equal(fits({ for: textOf(lines), lines: timed }, [...lines, 'A new line.']), false);
});

test('a recording is timed when a speech service is connected, and timed again when published after an edit', async () => {
  const { createServer } = await import('node:http');
  let calls = 0;
  // stands in for the speech service: says every word takes half a second
  const fake = createServer((req, res) => { const chunks: Buffer[] = []; req.on('data', (c) => chunks.push(c)); req.on('end', () => {
    calls++;
    const body = Buffer.concat(chunks).toString('latin1'), text = /name="text"\r\n\r\n([\s\S]*?)\r\n--/.exec(body)![1];
    const words = text.split(/\s+/).filter(Boolean).map((w, i) => ({ text: w, start: i * 0.5, end: i * 0.5 + 0.4, loss: 0.1 }));
    res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ characters: [], words, loss: 0.1 }));
  }); });
  await new Promise<void>((done) => fake.listen(0, done));
  process.env.ELEVENLABS_API_KEY = 'test'; process.env.ELEVENLABS_BASE_URL = 'http://localhost:' + (fake.address() as any).port;
  try {
    const { createPage: page } = await ok('mutation { createPage(folderId: "sample-stories", title: "Timed") { id } }');
    await ok('mutation($id: ID!) { savePageText(id: $id, lines: ["Timed", "One two three."]) { id } }', { id: page.id });
    await attachRecording(page.id);
    const read = async () => (await ok('query($id: ID!) { page(id: $id) { timing timings { start end words } } }', { id: page.id })).page;
    for (let i = 0; i < 40 && (await read()).timing !== 'ready'; i++) await new Promise((r) => setTimeout(r, 50));
    assert.deepEqual(await read(), { timing: 'ready', timings: [{ start: 0, end: 0.4, words: [0] }, { start: 0.5, end: 1.9, words: [0.5, 1, 1.5] }] });
    // the words change: the old timings no longer fit, so they are not handed out
    await ok('mutation($id: ID!) { savePageText(id: $id, lines: ["Timed", "One two three four."]) { id } }', { id: page.id });
    assert.deepEqual(await read(), { timing: 'stale', timings: null });
    // publishing times them again, so readers get words that land on the voice
    await ok('mutation($id: ID!) { publishPage(id: $id) { id } }', { id: page.id });
    assert.equal((await read()).timings[1].words.length, 4);
    // once published, with its timings, the page is not "changed": nothing is waiting to be published
    const after = (await ok('query($id: ID!) { page(id: $id) { changed visible history { kind } } }', { id: page.id })).page;
    assert.deepEqual([after.visible, after.changed], [true, false]);
    await ok('mutation($id: ID!) { savePageText(id: $id, lines: ["Timed", "One two three four."]) { id } }', { id: page.id });      // saving the same words adds no point
    assert.equal((await ok('query($id: ID!) { page(id: $id) { history { kind } } }', { id: page.id })).page.history.length, after.history.length);
    const seen = (await ok('{ library { collections { chapters { pages { id timings { words } } } } } }')).library.collections.flatMap((c: any) => c.chapters).flatMap((c: any) => c.pages).find((p: any) => p.id === page.id);
    assert.equal(seen.timings[1].words.length, 4);
    assert.equal(calls, 2);
  } finally { delete process.env.ELEVENLABS_API_KEY; delete process.env.ELEVENLABS_BASE_URL; fake.close(); }
});
