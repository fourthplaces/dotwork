#!/usr/bin/env node
// Usage: node libs/particle-shapes/examples/living-painting/build-picture-book.mjs SOURCES_DIR OUTPUT.html
// One offline HTML page, "Field Book": a gallery of up to 20 scenes, each a doodle, its illustration and
// the illustration played as live Brushwork by picture-book.js (bundled inline).
// SOURCES_DIR holds
//   scenes.json   [{ title, sketch, kind, line, crop?: [x, y, width, height] }]  (crop in atlas pixels)
//   <sketch>.png  the original doodles, inlined as they are
//   atlas.png     the illustrations, 4 equal columns x 5 rows, scenes row-major
// The atlas is cut into 640x480 JPEG previews here, by ffmpeg, at build time only.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const COLS = 4, ROWS = 5, INSET = 4;
const fail = (message) => { console.error(message); process.exit(2); };

const [srcArg, outArg, ...extra] = process.argv.slice(2);
if (!srcArg || !outArg || extra.length) fail('usage: node build-picture-book.mjs SOURCES_DIR OUTPUT.html');
const src = path.resolve(srcArg);
const safeScript = (s) => s.replace(/<\/script/gi, '<\\/script').replace(/<!--/g, '<\\!--');
const safeJson = (v) => JSON.stringify(v)
  .replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')
  .replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');

let specs;
try { specs = JSON.parse(fs.readFileSync(path.join(src, 'scenes.json'), 'utf8')); } catch (e) { fail(`scenes.json: ${e.message}`); }
if (!Array.isArray(specs) || !specs.length || specs.length > COLS * ROWS) fail(`scenes.json: expected an array of 1..${COLS * ROWS} scenes`);

// (the atlas size, from its PNG header)
const atlas = path.join(src, 'atlas.png');
let head;
try { head = fs.readFileSync(atlas).subarray(0, 24); } catch (e) { fail(`atlas.png: ${e.message}`); }
if (head.length < 24 || head.toString('latin1', 1, 4) !== 'PNG') fail('atlas.png: not a PNG');
const AW = head.readUInt32BE(16), AH = head.readUInt32BE(20);
const cw = AW / COLS, ch = AH / ROWS;

// (the written review, by scene title: "## 01 Title", then **Feedback**, **Motion audit**, **Pipeline** and **Check** lines)
function readReviews(file) {
  let text;
  try { text = fs.readFileSync(file, 'utf8'); } catch (e) {
    if (e.code !== 'ENOENT') fail(`${file}: ${e.message}`);
    console.warn(`no review notes: ${file} is missing`);
    return new Map();
  }
  const reviews = new Map();
  let review = null, key = null;
  for (const line of text.split(/\r?\n/)) {
    if (/^#{1,6}\s/.test(line)) {
      const heading = /^## \d{2} (.+?)\s*$/.exec(line);
      review = heading ? {} : null;
      if (heading) reviews.set(heading[1], review);
      key = null;
    } else if (review) {
      const field = /^\*\*(Feedback|Motion audit|Pipeline|Check)\*\*\s*(.*)$/.exec(line);
      if (field) { key = field[1] === 'Motion audit' ? 'audit' : field[1].toLowerCase(); review[key] = field[2].trim(); }
      else if (!line.trim()) key = null;
      else if (key) review[key] += ' ' + line.trim();
    }
  }
  return reviews;
}
const reviews = readReviews(path.join(HERE, '../../../../docs/brushwork-field-book.md'));

const sketches = {};
const scenes = specs.map((spec, i) => {
  const at = `scenes.json[${i}]`;
  if (!spec || typeof spec !== 'object' || typeof spec.title !== 'string') fail(`${at}: needs a title`);
  if (typeof spec.sketch !== 'string' || !spec.sketch || spec.sketch !== path.basename(spec.sketch) || spec.sketch.startsWith('.')) {
    fail(`${at}: sketch must be a plain file name without .png`);
  }
  if (!Object.hasOwn(sketches, spec.sketch)) {
    try {
      sketches[spec.sketch] = 'data:image/png;base64,' + fs.readFileSync(path.join(src, spec.sketch + '.png')).toString('base64');
    } catch (e) { fail(`${at}: ${e.message}`); }
  }
  let x, y, w, h;
  if (spec.crop !== undefined) {
    if (!Array.isArray(spec.crop) || spec.crop.length !== 4 || !spec.crop.every(Number.isFinite)) fail(`${at}: crop must be [x, y, width, height]`);
    [x, y, w, h] = spec.crop.map(Math.round);
    if (x < 0 || y < 0 || w < 1 || h < 1 || x + w > AW || y + h > AH) fail(`${at}: crop is outside the ${AW}x${AH} atlas`);
  } else {
    x = Math.round((i % COLS) * cw) + INSET;
    y = Math.round(Math.floor(i / COLS) * ch) + INSET;
    w = Math.floor(cw) - 2 * INSET;
    h = Math.floor(ch) - 2 * INSET;
    if (w < 1 || h < 1) fail(`atlas.png: ${AW}x${AH} is too small for ${COLS}x${ROWS} cells`);
  }
  let jpeg;
  try {
    jpeg = execFileSync('ffmpeg', ['-loglevel', 'error', '-i', atlas, '-vf', `crop=${w}:${h}:${x}:${y},scale=640:480`,
      '-frames:v', '1', '-q:v', '2', '-f', 'image2pipe', '-vcodec', 'mjpeg', 'pipe:1'], { maxBuffer: 64 * 1024 * 1024 });
  } catch (e) { fail(`${at}: ffmpeg: ${String(e.stderr || e.message).trim()}`); }
  if (!jpeg.length) fail(`${at}: ffmpeg made no picture`);
  const review = reviews.get(spec.title);
  return { ...spec, ...(review && { review }), art: 'data:image/jpeg;base64,' + jpeg.toString('base64') };
});

const bundled = await build({
  entryPoints: [path.join(HERE, 'picture-book.js')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  write: false,
  logLevel: 'silent',
});

const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Field Book</title>
<style>html,body{margin:0;height:100%;overflow:hidden;background:#08171c}</style></head>
<body>
<script>window.__FIELD = ${safeJson({ scenes, sketches })};</script>
<script>${safeScript(bundled.outputFiles[0].text)}</script>
</body></html>
`;
const out = path.resolve(outArg);
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024).toFixed(0)} KB, ${scenes.length} scenes, ${Object.keys(sketches).length} sketches)`);
