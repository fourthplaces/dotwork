#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build-fold.mjs OUTPUT_HTML
// Bundles fold-viewer.js + fold-sphere.js + the Brushwork painter (esbuild) into one
// self-contained offline HTML file (the viewer brings its own CSS and controls).
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const [outArg] = process.argv.slice(2);
if (!outArg) {
  console.error('usage: node build-fold.mjs OUTPUT_HTML');
  process.exit(2);
}

const built = await build({
  stdin: {
    contents: "import { start } from './fold-viewer.js';\nstart();",
    resolveDir: here,
    sourcefile: 'fold-entry.js',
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

const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Involution</title><link rel="icon" href="data:,"><style>html,body{margin:0;background:rgb(7,14,25)}</style></head>
<body>
<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB)`);
