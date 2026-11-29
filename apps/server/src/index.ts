import { readFile } from 'node:fs/promises';
import { createServer, type IncomingMessage } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { createYoga } from 'graphql-yoga';
import { makeAuth } from './auth.ts';
import { makeBackup, restoreBackup } from './backup.ts';
import { connect } from './db.ts';
import { publishMissing, recordMissing } from './history.ts';
import { renderScene } from '@dotwork/importer';
import { drawn } from './scenes.ts';
import { schema, traceMissing, type Ctx } from './schema.ts';
import { seed } from './seed.ts';
import { diskStorage, typeOf } from './storage.ts';

const PORT = Number(process.env.PORT || 4000);
const DATABASE_URL = process.env.DATABASE_URL || 'pglite://./data/pg';
const FILES_DIR = process.env.FILES_DIR || './data/files';

// The Studio's lock. On a public server it must be set; on your own machine it may be left out.
const auth = makeAuth(process.env.STUDIO_PASSWORD || undefined, process.env.SESSION_SECRET || '');
if (!auth.required && process.env.NODE_ENV === 'production') { console.error('Set STUDIO_PASSWORD before running this in public: without it anyone could edit the pages.'); process.exit(1); }
if (!auth.required) console.log('No STUDIO_PASSWORD is set, so the Studio is open to anyone who can reach this machine.');
// When the Reader and the Studio have been built, the server hands them out itself: the Reader at /, the Studio at /studio/.
const WEB_READER = process.env.WEB_READER, WEB_STUDIO = process.env.WEB_STUDIO;
const TYPES: Record<string, string> = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.ico': 'image/x-icon', '.json': 'application/json', '.woff2': 'font/woff2', '.map': 'application/json' };
async function page(dir: string, path: string): Promise<{ bytes: Buffer; type: string; fresh: boolean } | null> {
  const file = normalize(path).replace(/^([/\\]|\.\.)+/, '');
  for (const name of [file, 'index.html']) {
    if (!name || name.endsWith('/')) continue;
    try { return { bytes: await readFile(join(dir, name)), type: TYPES[extname(name)] || 'application/octet-stream', fresh: name === 'index.html' }; } catch { /* try the next */ }
  }
  return null;
}
const body = (req: IncomingMessage) => new Promise<string>((done) => { let s = ''; req.on('data', (c) => { if (s.length < 10000) s += c; }); req.on('end', () => done(s)); });

const db = await connect(DATABASE_URL);
if (await seed(db)) console.log('Started with the three pages the Reader began with.');
const storage = diskStorage(FILES_DIR);

const traced = await traceMissing({ db, storage });
if (traced) console.log(`Traced ${traced} sketch${traced === 1 ? '' : 'es'} into particle pictures.`);
await recordMissing(db);
await publishMissing(db);

const yoga = createYoga({ schema, context: ({ request }): Ctx => ({ db, storage, authed: auth.signedIn(request.headers.get('cookie')) }), graphqlEndpoint: '/graphql', landingPage: false });

createServer(async (req, res) => {
  const url = new URL(req.url || '/', 'http://localhost');
  if (url.pathname.startsWith('/files/')) {
    try {
      const key = decodeURIComponent(url.pathname.slice('/files/'.length));
      const bytes = await storage.get(key);
      if (!bytes) { res.writeHead(404).end('Not found'); return; }
      res.writeHead(200, { 'content-type': typeOf(key), 'cache-control': 'public, max-age=3600' }).end(bytes);
    } catch { res.writeHead(400).end('Bad request'); }
    return;
  }
  if (url.pathname === '/health') { res.writeHead(200).end('ok'); return; }
  if (url.pathname.startsWith('/auth/')) {
    const json = (code: number, data: unknown, cookie?: string) => res.writeHead(code, { 'content-type': 'application/json', 'cache-control': 'no-store', ...(cookie ? { 'set-cookie': cookie } : {}) }).end(JSON.stringify(data));
    const secure = req.headers['x-forwarded-proto'] === 'https';
    if (url.pathname === '/auth/me') return void json(200, { required: auth.required, signedIn: auth.signedIn(req.headers.cookie) });
    if (url.pathname === '/auth/signout' && req.method === 'POST') return void json(200, { signedIn: false }, auth.cookie(false, secure));
    if (url.pathname === '/auth/signin' && req.method === 'POST') {
      let given = '';
      try { given = String(JSON.parse(await body(req)).password || ''); } catch { /* treated as a wrong password */ }
      const result = auth.check(given);
      if (result === 'ok') return void json(200, { signedIn: true }, auth.cookie(true, secure));
      return void json(result === 'wait' ? 429 : 401, { signedIn: false, message: result === 'wait' ? 'Too many tries. Wait a minute, then try again.' : 'That password is not right.' });
    }
    return void json(404, { message: 'Not found' });
  }
  if (url.pathname.startsWith('/still/')) {                 // a still of one picture as it now stands, for the Studio
    if (!auth.signedIn(req.headers.cookie)) { res.writeHead(401).end('Sign in first'); return; }
    const mark = (await db.query<{ scene: unknown }>('select scene from marker where id = $1', [decodeURIComponent(url.pathname.slice('/still/'.length).replace(/\.png$/, ''))])).rows[0];
    if (!mark?.scene) { res.writeHead(404).end('Not found'); return; }
    res.writeHead(200, { 'content-type': 'image/png', 'cache-control': 'private, max-age=86400' }).end(renderScene(await drawn(db, mark.scene), 256));
    return;
  }
  if (url.pathname.startsWith('/data/')) {                  // a backup of everything, down or up; for the author only
    if (!auth.signedIn(req.headers.cookie)) { res.writeHead(401, { 'content-type': 'application/json' }).end(JSON.stringify({ message: 'Sign in to the Studio first.' })); return; }
    try {
      if (url.pathname === '/data/backup' && req.method === 'GET') {
        const bytes = await makeBackup(db, storage);
        res.writeHead(200, { 'content-type': 'application/zip', 'content-length': bytes.length, 'content-disposition': `attachment; filename="dotwork-${new Date().toISOString().slice(0, 10)}.zip"`, 'cache-control': 'no-store' }).end(bytes);
        return;
      }
      if (url.pathname === '/data/restore' && req.method === 'POST') {
        const chunks: Buffer[] = [];
        for await (const c of req) chunks.push(c as Buffer);
        const done = await restoreBackup(db, storage, Buffer.concat(chunks));
        res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(done));
        return;
      }
    } catch (err) { res.writeHead(400, { 'content-type': 'application/json' }).end(JSON.stringify({ message: String((err as Error).message || err) })); return; }
    res.writeHead(404).end('Not found'); return;
  }
  if (url.pathname.startsWith('/graphql')) return yoga(req, res);
  if (req.method === 'GET' && (WEB_READER || WEB_STUDIO)) {
    if (url.pathname === '/studio') { res.writeHead(302, { location: '/studio/' }).end(); return; }
    const studio = url.pathname.startsWith('/studio/');
    const dir = studio ? WEB_STUDIO : WEB_READER;
    const found = dir ? await page(dir, studio ? url.pathname.slice('/studio/'.length) : url.pathname.slice(1)) : null;
    if (found) { res.writeHead(200, { 'content-type': found.type, 'cache-control': found.fresh ? 'no-cache' : 'public, max-age=31536000, immutable' }).end(found.bytes); return; }
  }
  return yoga(req, res);
}).listen(PORT, () => console.log(`Server ready at http://localhost:${PORT}/graphql`));
