#!/usr/bin/env node
// Usage: node encounters/build.mjs FIELD_BOOK.html OUTPUT.html
// One offline page of three interactive studies, their pictures and specs taken from a built Field Book.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PICK = { lake: 'A Moonlit Mile', birds: 'The Long Grass', leaves: 'Copper October' };
const fail = (message) => { console.error(message); process.exit(2); };

const [srcArg, outArg, ...extra] = process.argv.slice(2);
if (!srcArg || !outArg || extra.length) fail('usage: node encounters/build.mjs FIELD_BOOK.html OUTPUT.html');

// (the Field Book's data is plain JSON with every "<" escaped, so it ends at the first closing tag)
let data;
try {
  const found = /window\.__FIELD = (\{[\s\S]*?\});<\/script>/.exec(fs.readFileSync(srcArg, 'utf8'));
  if (!found) fail(`${srcArg}: no Field Book data`);
  data = JSON.parse(found[1]);
} catch (e) { fail(`${srcArg}: ${e.message}`); }

const studies = Object.fromEntries(Object.entries(PICK).map(([key, title]) => {
  const scene = data.scenes?.find((s) => s.title === title);
  if (!scene) fail(`${srcArg}: no scene "${title}"`);
  const { review, sketch, ...spec } = scene;
  return [key, spec];
}));

const bundled = await build({
  entryPoints: [path.join(HERE, 'viewer.js')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

const safeScript = (s) => s.replace(/<\/script/gi, '<\\/script').replace(/<!--/g, '<\\!--');
const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replaceAll(String.fromCharCode(8232), '\\u2028').replaceAll(String.fromCharCode(8233), '\\u2029');
const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Skipping stones</title></head>
<body>
<script>window.__STUDIES = ${safeJson(studies)};</script>
<script>${safeScript(bundled.outputFiles[0].text)}</script>
</body></html>
`;
const out = path.resolve(outArg);
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB)`);
