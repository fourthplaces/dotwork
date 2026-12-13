#!/usr/bin/env node
// Usage: node build.mjs INPUT.bin OUTPUT.html ['{"start":0,"end":8,"rate":0.5,"model":"coast","noblob":false}']
// Bundles viewer.js + the scene model + the Brushwork painter (esbuild) into one self-contained
// offline HTML file with the recording inside it. With noblob, INPUT.bin is not read and the
// page waits for window.prepare(arrayBuffer).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const [inArg, outArg, optionsArg = '{}'] = process.argv.slice(2);
if (!inArg || !outArg) {
  console.error('usage: node build.mjs INPUT.bin OUTPUT.html [options JSON]');
  process.exit(2);
}
const options = JSON.parse(optionsArg);
const model = options.model === 'coast' ? './coast.js' : './section.js';

const built = await build({
  stdin: {
    contents: `import { section } from '${model}';
import { start } from './viewer.js';
start(section, ${JSON.stringify(options)});`,
    resolveDir: here,
    sourcefile: 'shoal-entry.js',
    loader: 'js',
  },
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

const code = built.outputFiles[0].text.replace(/<\/(script)/gi, '<\\/$1');
if (/<!--/.test(code)) console.warn('warning: bundle contains "<!--"; check the inline script parses');

const data = options.noblob
  ? ''
  : `<script type="text/plain" id="shoal-data">${readFileSync(resolve(inArg)).toString('base64')}</script>\n`;

// (joined, not one template: the recording is large)
const html = [
  `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Shoal</title><link rel="icon" href="data:,"><style>html,body{margin:0;background:#070e19}</style></head>
<body>
`,
  data,
  `<script>${code}</script>
</body></html>
`,
].join('');
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024 / 1024).toFixed(1)} MB)`);
