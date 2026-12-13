#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build.mjs INPUT_BOOK OUTPUT_HTML [DIRECTION_JSON]
// Bundles viewer.js + interpret.js + the Brushwork painter (esbuild) and inlines the book and
// direction JSON into one self-contained offline HTML file. Optional env PAINT_LOOK=<paint study>
// sets the page's default look (a valid ?look still wins); unset keeps the oil default.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { PAINT_STUDIES } from './paint-studies.js';

const here = dirname(fileURLToPath(import.meta.url));

const [bookArg, outArg, dirArg] = process.argv.slice(2);
if (!bookArg || !outArg) {
  console.error('usage: node build.mjs INPUT_BOOK OUTPUT_HTML [DIRECTION_JSON]');
  process.exit(2);
}
// Optional PAINT_LOOK=fine|flowing|impasto|living: the page's default paint study (?look still wins).
const paintLook = process.env.PAINT_LOOK || null;
if (paintLook !== null && !Object.hasOwn(PAINT_STUDIES, paintLook)) {
  console.error(`PAINT_LOOK=${JSON.stringify(paintLook)} is not a paint study; use one of: ${Object.keys(PAINT_STUDIES).join(', ')}`);
  process.exit(2);
}
const readJson = (p) => JSON.parse(readFileSync(resolve(p), 'utf8'));
const book = readJson(bookArg);
const direction = dirArg ? readJson(dirArg) : {};

const built = await build({
  stdin: {
    contents: `import { start } from './viewer.js';
const read = (id) => JSON.parse(document.getElementById(id).textContent);
start(read('living-book'), read('living-direction')${paintLook ? `, ${JSON.stringify(paintLook)}` : ''});`,
    resolveDir: here,
    sourcefile: 'living-painting-entry.js',
    loader: 'js',
  },
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

// JSON inside <script type="application/json">: escape '<' (no </script>, no <!--) and the JS
// line separators; the code itself gets every '</script' neutralised.
const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')
  .replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');
const code = built.outputFiles[0].text.replace(/<\/(script)/gi, '<\\/$1');
if (/<!--/.test(code)) console.warn('warning: bundle contains "<!--"; check the inline script parses');

const html = `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>living painting</title></head>
<body>
<script type="application/json" id="living-book">${safeJson(book)}</script>
<script type="application/json" id="living-direction">${safeJson(direction)}</script>
<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB)`);
