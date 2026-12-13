#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build-galaxy.mjs OUTPUT_HTML
// Bundles galaxy-viewer.js + galaxy.js + the Brushwork painter (esbuild) and inlines the galaxy
// arrows from ../finding-light/the-gull.json into one self-contained offline HTML file. Optional env
// PAINT_LOOK=<paint study>|filament sets the page's default look (?look still wins); unset keeps drift.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { PAINT_STUDIES } from './paint-studies.js';

const here = dirname(fileURLToPath(import.meta.url));
const [outArg] = process.argv.slice(2);
if (!outArg) {
  console.error('usage: node build-galaxy.mjs OUTPUT_HTML');
  process.exit(2);
}
// Optional PAINT_LOOK=fine|flowing|impasto|living|filament: the page's default look (?look still wins).
const paintLook = process.env.PAINT_LOOK || null;
const PAINT_LOOKS = [...Object.keys(PAINT_STUDIES), 'filament'];
if (paintLook !== null && !PAINT_LOOKS.includes(paintLook)) {
  console.error(`PAINT_LOOK=${JSON.stringify(paintLook)} is not a default look; use one of: ${PAINT_LOOKS.join(', ')}`);
  process.exit(2);
}
const gull = JSON.parse(readFileSync(resolve(here, '../finding-light/the-gull.json'), 'utf8'));
const arrows = gull?.entities?.galaxy?.forms?.galaxy_galaxy?.arrows;
if (!Array.isArray(arrows) || !arrows.length) {
  console.error('the-gull.json: entities.galaxy.forms.galaxy_galaxy.arrows missing or empty');
  process.exit(1);
}

const built = await build({
  stdin: {
    contents: `import { start } from './galaxy-viewer.js';
start(JSON.parse(document.getElementById('galaxy-arrows').textContent)${paintLook ? `, ${JSON.stringify(paintLook)}` : ''});`,
    resolveDir: here,
    sourcefile: 'galaxy-entry.js',
    loader: 'js',
  },
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')
  .replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');
const code = built.outputFiles[0].text.replace(/<\/(script)/gi, '<\\/$1');
if (/<!--/.test(code)) console.warn('warning: bundle contains "<!--"; check the inline script parses');

const html = `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Tidal · Brushwork</title><style>html,body{margin:0;background:rgb(8,14,26)}</style></head>
<body>
<script type="application/json" id="galaxy-arrows">${safeJson(arrows)}</script>
<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB, ${arrows.length} arrows)`);
