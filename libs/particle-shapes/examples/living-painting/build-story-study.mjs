#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build-story-study.mjs boat|maple OUTPUT_HTML [ORIGINAL_EXAMPLES_DIR] [DEFAULT_LOOK]
// One offline HTML page playing an original reference scene (zero-based scene 1) under the four
// paint studies (paint-studies.js). maple: the-gull.json, its manifest paintings inlined as scripts
// from ORIGINAL_EXAMPLES_DIR (as dist/pipeline-proof/gull-page.mjs). boat: boat-and-waves.book.json
// with examples/paperclip/boat-voyage/assets/paintings/<name>.json inlined.
// Query: ?look=fine|flowing|impasto|living (else DEFAULT_LOOK, else flowing). Keys 1-4 switch look,
// Space pauses. ?capture: no autoplay; window.study.render(seconds) paints that moment
// (?capture&continuous keeps painter history across contiguous calls).
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '../../../..');
const FINDING = path.resolve(HERE, '../finding-light');
const LOOKS = ['fine', 'flowing', 'impasto', 'living'];
const PAGE = 1, SIZE = [960, 720];
const JS_IDENT = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

const [story, outArg, rootArg, lookArg] = process.argv.slice(2);
const fallback = lookArg || 'flowing';
if (!['boat', 'maple'].includes(story) || !outArg || (story === 'maple' && !rootArg) || !LOOKS.includes(fallback)) {
  console.error('usage: node build-story-study.mjs boat|maple OUTPUT_HTML [ORIGINAL_EXAMPLES_DIR] [fine|flowing|impasto|living]');
  console.error('       (maple needs ORIGINAL_EXAMPLES_DIR)');
  process.exit(2);
}
const text = (file) => fs.readFileSync(file, 'utf8');
const safeScript = (s) => s.replace(/<\/script/gi, '<\\/script').replace(/<!--/g, '<\\!--');
const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')
  .replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');

let book, scripts = [], groups = null, paintings = null;
if (story === 'maple') {
  const gull = JSON.parse(text(path.join(FINDING, 'the-gull.json')));
  const listed = gull.paintings || {};
  const root = path.resolve(rootArg);
  scripts = Object.values(listed).map(({ file }) => text(path.join(root, file)));
  groups = Object.fromEntries(Object.entries(listed).map(([g, { kept }]) => [g, kept]));
  for (const [g, name] of Object.entries(groups)) {
    if (typeof name !== 'string' || !JS_IDENT.test(name)) {
      console.error(`the-gull.json: paintings.${g}.kept must be a plain JS identifier, got ${JSON.stringify(name)}`);
      process.exit(2);
    }
  }
  const { paintings: _, ...said } = gull;
  book = said;
} else {
  const doc = JSON.parse(text(path.join(FINDING, 'boat-and-waves.book.json')));
  const names = new Set();
  JSON.stringify(doc.book, (k, v) => (k === 'painting' && typeof v === 'string' && names.add(v), v));
  const dir = path.join(REPO, 'examples/paperclip/boat-voyage/assets/paintings');
  paintings = {};
  for (const n of names) paintings[n] = JSON.parse(text(path.join(dir, `${n}.json`)));
  delete doc.book.paintings;
  book = doc.book;
}
const scenes = book.scenes || [];
if (!(PAGE < scenes.length)) {
  console.error(`scene ${PAGE} out of range: ${story} has ${scenes.length} scenes`);
  process.exit(2);
}
const job = { story, size: SIZE, page: PAGE, look: fallback, book, groups, paintings };

const ENTRY = `
import * as PS from '../../src/index.js';
import { PAINT_STUDIES } from './paint-studies.js';
const JOB = window.__JOB;
const LOOKS = ${JSON.stringify(LOOKS)};
const KEPT = window.__KEPT || {};
const kept = (name) => {
  if (!Object.hasOwn(KEPT, name)) throw new Error('No kept painting global called ' + name);
  return KEPT[name];
};
const groups = JOB.groups && Object.fromEntries(Object.entries(JOB.groups).map(([g, name]) => [g, kept(name)]));
const paintingNamed = (name) => {
  let painting;
  if (groups) { const [group, called] = String(name).split('.'); painting = groups[group] && groups[group][called]; }
  else painting = JOB.paintings[name];
  if (!painting) throw new Error('The book has no painting called ' + name);
  return painting;
};
const [W, H] = JOB.size;
const canvas = document.createElement('canvas');
canvas.width = W; canvas.height = H;
document.body.appendChild(canvas);
const fit = () => {
  const s = Math.min(innerWidth / W, innerHeight / H);
  canvas.style.transform = 'translate(-50%,-50%) scale(' + s + ')';
};
addEventListener('resize', fit);
fit();
const q = new URLSearchParams(location.search);
const capture = q.has('capture'), continuous = capture && q.has('continuous');
let look = LOOKS.includes(q.get('look')) ? q.get('look') : JOB.look;
const painter = PS.strokePainter(canvas);
painter.wear(PAINT_STUDIES[look]);
const built = PS.bookOf({ book: JOB.book, paintingNamed }, { rate: 60, budget: 45000 });
const picture = built.picture(JOB.page);
picture.at(0);
painter.card.of(picture);
const show = PS.createShow(built, { page: JOB.page, strokes: painter.strokes });
let lastT = null;
const restart = () => { painter.setTransparent(false); lastT = null; };
const render = (seconds) => {
  const t = Math.max(0, Number(seconds) || 0);
  if ((capture && !continuous) || lastT === null || t < lastT || t - lastT > 0.12) restart();
  lastT = t;
  painter.setClock(t);
  painter.paint(show.at(Math.round(t * 60)));
  return t;
};
const setLook = (name) => {
  if (!LOOKS.includes(name)) return look;
  look = name;
  painter.wear(PAINT_STUDIES[look]);
  restart();
  return look;
};
window.study = { render, setLook, get look() { return look; } };
if (capture) render(0);
else {
  let clock = 0, prev = null, paused = false, dirty = true;
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : Math.min(Math.max(0, (now - prev) / 1000), 0.05);
    prev = now;
    if (paused && !dirty) return;
    if (!paused) clock += dt;
    dirty = false;
    render(clock);
  };
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.code === 'Space') { e.preventDefault(); paused = !paused; dirty = true; }
    else if (e.key >= '1' && e.key <= '4') { setLook(LOOKS[e.key - 1]); dirty = true; }
  });
  requestAnimationFrame(loop);
}
`;
const bundled = await build({
  stdin: { contents: ENTRY, resolveDir: HERE, sourcefile: 'story-study-entry.js', loader: 'js' },
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

// The maple paintings' kept globals (validated identifiers above), bound directly after the
// original painting scripts and before the bundle: no eval in the page.
const keptNames = groups ? [...new Set(Object.values(groups))] : [];
const keptScript = keptNames.length
  ? `<script>window.__KEPT = { ${keptNames.map((n) => `${JSON.stringify(n)}: ${n}`).join(', ')} };</script>\n`
  : '';

const html = `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${story} · paint study</title>
<style>html,body{margin:0;height:100%;overflow:hidden;background:rgb(7,12,20)}canvas{position:fixed;left:50%;top:50%;width:${SIZE[0]}px;height:${SIZE[1]}px;transform-origin:50% 50%;display:block}</style></head>
<body>
${scripts.map((s) => `<script>${safeScript(s)}</script>`).join('\n')}
${keptScript}<script>window.__JOB = ${safeJson(job)};</script>
<script>${safeScript(bundled.outputFiles[0].text)}</script>
</body></html>
`;
const out = path.resolve(outArg);
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB, ${story} scene ${PAGE}, default look ${fallback})`);
