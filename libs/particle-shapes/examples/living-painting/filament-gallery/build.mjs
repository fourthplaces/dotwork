#!/usr/bin/env node
// Usage: node build.mjs <artdir> <out.html> [<thumbdir>]
// Bundles viewer.js + scenes.js + the Brushwork painter (esbuild) into one self-contained offline
// HTML file. <artdir> holds <id>-reference.jpg for the surf and directed studies, The Bend's five
// planes in Bend/peeled/ and the boat book's paintings in layers/. <thumbdir>, if given, may hold
// <id>.jpg for any scene.
// With --photos it builds the photos edition instead: <artdir> holds only <id>.jpg for each
// photograph in photo-list.js.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { readBoatPaintings } from './boat-data.mjs';
import { PHOTOS } from './photo-list.js';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const photos = args.includes('--photos');
const [artArg, outArg, thumbArg] = args.filter((arg) => arg !== '--photos');
if (!artArg || !outArg) {
  console.error('usage: node build.mjs <artdir> <out.html> [<thumbdir>] [--photos]');
  process.exit(2);
}

// The ids of scenes.js (it is not imported here: it needs its bundled neighbours and a page).
const IDS = photos ? PHOTOS.map(([id]) => id)
  : ['Boat', 'Glass', 'Gust', 'Falls', 'Bend', 'Lace', 'Ember', 'Sound', 'Veil'];
// [script id suffix, file within <artdir>]. Boat paints from its book, which the bundle holds.
const PICTURES = photos ? IDS.map((id) => [id, `${id}.jpg`]) : [
  ...['Glass', 'Gust', 'Falls', 'Lace', 'Ember', 'Sound', 'Veil'].map((id) => [id, `${id}-reference.jpg`]),
  ...['sky_base_0', 'clouds_1', 'far_2', 'near_3', 'foreground_4'].map((file, i) => [
    `Bend-${['sky', 'clouds', 'valley', 'boat', 'reeds'][i]}`, `Bend/peeled/${file}.png`,
  ]),
];

const embed = (id, path) => {
  const type = path.endsWith('.png') ? 'image/png' : 'image/jpeg';
  return `<script type="text/plain" id="${id}">data:${type};base64,${readFileSync(path).toString('base64')}</script>`;
};
const data = PICTURES.map(([id, file]) => embed(`art-${id}`, join(resolve(artArg), file)));
// "<" is escaped so no string in the data can end the element early.
if (!photos) {
  const boat = JSON.stringify(readBoatPaintings(artArg)).replaceAll('<', '\\u003c');
  data.push(`<script id="boat-paintings" type="application/json">${boat}</script>`);
}
if (thumbArg) {
  for (const id of IDS) {
    const path = join(resolve(thumbArg), `${id}.jpg`);
    if (existsSync(path)) data.push(embed(`thumb-${id}`, path));
  }
}

const built = await build({
  entryPoints: [join(here, 'viewer.js')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  define: { PHOTO_EDITION: String(photos) },
  logLevel: 'warning',
});
const code = built.outputFiles[0].text.replace(/<\/(script)/gi, '<\\/$1');
if (/<!--/.test(code)) console.warn('warning: bundle contains "<!--"; check the inline script parses');

const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Filament · Brushwork</title><link rel="icon" href="data:,"><style>html,body{margin:0;background:#12100d}</style></head>
<body>
${data.join('\n')}
<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024 / 1024).toFixed(1)} MB)`);
