#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/rust-comparison/serve.mjs [port]
// The comparison page on loopback, with the synthetic works in fixtures.js. Build the two engines first
// with build.sh. Only the paths in ROUTES are served. /rust-player.js is bundled once, at startup.
import fs from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { catalog, hillside } from './fixtures.js';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SHAPES = path.resolve(HERE, '../..');
const ROOT = path.resolve(SHAPES, '../..');
const BUILDS = path.join(ROOT, 'dist/brushwork-comparison');
const esbuild = createRequire(path.join(SHAPES, 'package.json'))('esbuild');

const [portArg = '59160', ...extra] = process.argv.slice(2);
const port = Number(portArg);
if (extra.length || !Number.isInteger(port) || port < 1 || port > 65535) {
  console.error('usage: node serve.mjs [port]');
  process.exit(2);
}
const HOST = `127.0.0.1:${port}`;
const ORIGIN = `http://${HOST}`;

const TYPES = {
  '.html': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8', '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm', '.wgsl': 'text/wgsl; charset=utf-8',
};
// the page may load nothing from the network
const CSP = "default-src 'self' 'unsafe-inline' 'unsafe-eval' data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'";

const player = await esbuild.build({
  absWorkingDir: ROOT, // (so that the bundle's path comments name nothing outside the repository)
  entryPoints: [path.join(HERE, 'rust-player.js')],
  alias: {
    '@dotwork/particle-shapes': path.join(SHAPES, 'src/index.js'),
    'brushwork-catalog': path.join(HERE, 'fixtures.js'),
  },
  bundle: true,
  format: 'esm',
  platform: 'browser',
  target: 'es2022',
  charset: 'utf8',
  write: false,
  logLevel: 'error',
});

const comparison = {
  standalone: true,
  baseline: 'Git 30f00d1',
  defaultId: 'tide',
  shortcuts: [['tide', 'Tide'], ['native-hillside', 'Hillside']],
  layers: '/layers',
};

// every path this server answers: a `body` held in memory, or a `file` read on each request
const ROUTES = new Map([
  ['/', { file: path.join(HERE, 'rust.html'), type: TYPES['.html'] }],
  ['/rust.html', { file: path.join(HERE, 'rust.html'), type: TYPES['.html'] }],
  ['/rust.css', { file: path.join(HERE, 'rust.css'), type: TYPES['.css'] }],
  ['/rust.js', { file: path.join(HERE, 'rust.js'), type: TYPES['.js'] }],
  ['/rust-player.js', { body: player.outputFiles[0].text, type: TYPES['.js'] }],
  ['/catalog.json', { body: JSON.stringify(catalog), type: TYPES['.json'] }],
  ['/comparison.json', { body: JSON.stringify(comparison), type: TYPES['.json'] }],
  ['/layers', { file: path.join(HERE, 'layers.html'), type: TYPES['.html'] }],
  ['/layers.css', { file: path.join(HERE, 'layers.css'), type: TYPES['.css'] }],
  ['/layers.js', { file: path.join(HERE, 'layers.js'), type: TYPES['.js'] }],
  ['/layer-edits.js', { file: path.join(HERE, 'layer-edits.js'), type: TYPES['.js'] }],
  ['/surface.js', { file: path.join(HERE, 'surface.js'), type: TYPES['.js'] }],
  ['/budget.js', { file: path.join(HERE, 'budget.js'), type: TYPES['.js'] }],
  ['/rust-before/hillside.json', { body: JSON.stringify(hillside), type: TYPES['.json'] }],
  // the compiled multi-scene book, prepared by its own build: served by this one name, nothing else from dist
  ['/voyage.json', { file: path.join(BUILDS, 'voyage.json'), type: TYPES['.json'] }],
]);
if (!fs.existsSync(path.join(BUILDS, 'voyage.json'))) console.warn('missing voyage.json: build the Voyage book first');
for (const folder of ['rust-before', 'rust-after'])
  for (const name of ['brushwork.js', 'brushwork_bg.wasm', 'brushwork_strokes.wgsl', 'brushwork_present.wgsl']) {
    const file = path.join(BUILDS, folder, name);
    if (!fs.existsSync(file)) console.warn(`missing ${folder}/${name}: run build.sh`);
    ROUTES.set(`/${folder}/${name}`, { file, type: TYPES[path.extname(name)] });
  }

function allowed(req) {
  const { origin } = req.headers;
  const site = req.headers['sec-fetch-site'];
  return req.headers.host === HOST && (!origin || origin === ORIGIN) &&
    (!site || site === 'same-origin' || site === 'none');
}

function send(req, res, status, type, body, headers = {}) {
  res.writeHead(status, {
    'Content-Type': type,
    'Content-Length': Buffer.byteLength(body),
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'same-origin',
    ...(type === TYPES['.html'] ? { 'Content-Security-Policy': CSP } : {}),
    ...headers,
  });
  res.end(req.method === 'HEAD' ? undefined : body);
}

const refuse = (req, res, status, headers) => send(req, res, status, TYPES['.txt'], `${status}\n`, headers);

const server = createServer(async (req, res) => {
  if (!allowed(req)) return refuse(req, res, 403);
  if (req.method !== 'GET' && req.method !== 'HEAD') return refuse(req, res, 405, { Allow: 'GET, HEAD' });
  const route = ROUTES.get(req.url.split('?', 1)[0]);
  if (!route) return refuse(req, res, 404);
  let { body } = route;
  if (body === undefined) {
    try {
      body = await fs.promises.readFile(route.file);
    } catch {
      return refuse(req, res, 404);
    }
  }
  send(req, res, 200, route.type, body);
});
server.on('error', (error) => {
  console.error(error.message);
  process.exit(1);
});
server.listen(port, '127.0.0.1', () => console.log(`${ORIGIN}/`));
