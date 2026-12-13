#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build-maple-turn.mjs OUTPUT_HTML ORIGINAL_EXAMPLES_DIR [--draw]
// --draw (optional, last): the page sets window.__DRAW = true before the bundled script runs, turning on
// the draw-a-current control. Without it window.__DRAW is false.
// --river [ART]: the river viewer; with ART (a file named 01-... or 07-...) its maple is re-made as
// particles from that illustration by maple-study.mjs (ffmpeg, build time only; no picture or path kept).
// One offline HTML page: the-gull.json scene 1 (maple) turning to scene 10 (galaxy), played by
// maple-turn.js (bundled inline). The book's manifest paintings are inlined as scripts from
// ORIGINAL_EXAMPLES_DIR and their kept globals bound by validated identifier, as build-story-study.mjs.
// Query: ?route=windings|whirl|swirl|wind  ?look=paint|dots  ?budget=N  ?capture (&scale=1..2)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { mapleStudy } from './maple-study.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const FINDING = path.resolve(HERE, '../finding-light');
const FROM = 1, TO = 10, SIZE = [960, 720];
const JS_IDENT = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

const [outArg, rootArg, drawArg, artArg, ...extra] = process.argv.slice(2);
if (!outArg || !rootArg || (drawArg !== undefined && drawArg !== '--draw' && drawArg !== '--river') ||
  (artArg !== undefined && drawArg !== '--river') || extra.length) {
  console.error('usage: node build-maple-turn.mjs OUTPUT_HTML ORIGINAL_EXAMPLES_DIR [--draw | --river [01-ART.png | 07-ART.png]]');
  process.exit(2);
}
const draw = drawArg === '--draw'; // window.__DRAW in the page; false unless asked for
// (--river, instead of --draw: the second viewer, river-viewer.js, over the same book, groups and kept scripts)
const river = drawArg === '--river';
const text = (file) => fs.readFileSync(file, 'utf8');
const safeScript = (s) => s.replace(/<\/script/gi, '<\\/script').replace(/<!--/g, '<\\!--');
const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')
  .replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');

const gull = JSON.parse(text(path.join(FINDING, 'the-gull.json')));
const listed = gull.paintings || {};
const root = path.resolve(rootArg);
const scripts = Object.values(listed).map(({ file }) => text(path.join(root, file)));
const groups = Object.fromEntries(Object.entries(listed).map(([g, { kept }]) => [g, kept]));
for (const [g, name] of Object.entries(groups)) {
  if (typeof name !== 'string' || !JS_IDENT.test(name)) {
    console.error(`the-gull.json: paintings.${g}.kept must be a plain JS identifier, got ${JSON.stringify(name)}`);
    process.exit(2);
  }
}
const { paintings: _, ...book } = gull;
const count = (book.scenes || []).length;
if (!(TO < count)) {
  console.error(`scene ${TO} out of range: the-gull.json has ${count} scenes`);
  process.exit(2);
}
const job = { size: SIZE, from: FROM, to: TO, book, groups };
// (--river ART: the maple re-made as particles from the named illustration, read here and only here)
if (artArg !== undefined) {
  try {
    job.maple = mapleStudy(path.resolve(artArg));
  } catch (e) {
    console.error(e.message);
    process.exit(2);
  }
  console.log(`maple study: ${job.maple.book ? 'book' : 'dusk'}, ${job.maple.dabs.length / 3} dabs, ${job.maple.homes.length} homes`);
}

const bundled = await build({
  entryPoints: [path.join(HERE, river ? 'river-viewer.js' : 'maple-turn.js')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

const keptNames = [...new Set(Object.values(groups))];
const keptScript = `<script>window.__KEPT = { ${keptNames.map((n) => `${JSON.stringify(n)}: ${n}`).join(', ')} };</script>`;

const html = `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${river ? 'River wind' : 'maple turn'}</title>
<style>html,body{margin:0;height:100%;overflow:hidden;background:rgb(7,12,20)}canvas:not(.lp-ink){position:fixed;inset:0;margin:auto;width:min(100vw,133.3333vh);height:min(75vw,100vh);display:block}</style></head>
<body>
${scripts.map((s) => `<script>${safeScript(s)}</script>`).join('\n')}
${keptScript}
<script>window.__JOB = ${safeJson(job)};</script>
<script>window.__DRAW = ${draw ? 'true' : 'false'};</script>
<script>${safeScript(bundled.outputFiles[0].text)}</script>
</body></html>
`;
const out = path.resolve(outArg);
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB, scenes ${FROM} -> ${TO})`);
