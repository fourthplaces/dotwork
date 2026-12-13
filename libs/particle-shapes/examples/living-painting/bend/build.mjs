#!/usr/bin/env node
// Usage: node build.mjs <dir> <out.html>
// Bundles viewer.js + scene.js + the Brushwork painter (esbuild) into one self-contained offline
// HTML file. <dir> holds Doodle.png, Hero.png and the five peeled layers in peeled/.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const [dirArg, outArg] = process.argv.slice(2);
if (!dirArg || !outArg) {
  console.error('usage: node build.mjs <dir> <out.html>');
  process.exit(2);
}

// [script id suffix, file within <dir>]; the layer ids are the keys makeBend takes.
const PICTURES = [
  ['sketch', 'Doodle.png'],
  ['hero', 'Hero.png'],
  ['sky', 'peeled/sky_base_0.png'],
  ['clouds', 'peeled/clouds_1.png'],
  ['valley', 'peeled/far_2.png'],
  ['boat', 'peeled/near_3.png'],
  ['reeds', 'peeled/foreground_4.png'],
];
const data = PICTURES.map(([id, file]) => {
  const bytes = readFileSync(join(resolve(dirArg), file));
  return `<script type="text/plain" id="bend-${id}">data:image/png;base64,${bytes.toString('base64')}</script>`;
});

const built = await build({
  entryPoints: [join(here, 'viewer.js')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'warning',
});
const code = built.outputFiles[0].text.replace(/<\/(script)/gi, '<\\/$1');
if (/<!--/.test(code)) console.warn('warning: bundle contains "<!--"; check the inline script parses');

const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>The Bend</title><link rel="icon" href="data:,"><style>html,body{margin:0;background:#12100d}</style></head>
<body>
${data.join('\n')}
<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024 / 1024).toFixed(1)} MB)`);
