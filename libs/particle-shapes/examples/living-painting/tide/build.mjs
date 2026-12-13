#!/usr/bin/env node
// Usage: node build.mjs reference.jpg OUTPUT.html
//          [--impact | --flume flume.bin | --ocean recording.bin [--no-rocks | --headland]
//           | --studies recording.bin | --crest recording.bin | --current recording.bin
//           | --undercurrent recording.bin | --suspended recording.bin | --surf Glass|Sound|Lace|Breakers
//           | --direction Ember|Gust|Falls|Veil]
// --surf builds one of the four surf studies (surf.js), which need no recording.
// --direction builds one of the four directed-paint studies (direction.js), which need none either.
// Bundles viewer.js + the surf scene + the Brushwork painter (esbuild) into one self-contained
// offline HTML file with the reference picture inside it. --impact builds Rockfall, the study
// where whitewater.js drives the water against the rocks. --flume builds The Breakers, Rockfall
// with its face following the particle paths extracted from a flume.bin. --ocean builds Riptide,
// whose moving water is all one recorded 3D simulation (played by ocean.js), embedded in the page;
// --no-rocks leaves the rocks undrawn, to compare with a rock-free recording. --headland builds
// Headland: the same recording seen by the camera in headland.js, over its own rocks and beach.
// --studies builds Sea studies: six particle choreographies of the picture (sea.js: studies.js and
// curls.js), all driven by the profile field.js extracts from the recording here; only the profile
// is embedded. --crest builds Crest (crest.js), a wave from the user's own gesture that can be turned,
// driven by the same build-time profile as --studies. --current builds Current (current.js), the
// Breakers painting study, from that profile too. --undercurrent builds Undercurrent
// (undercurrent.js), Current with one body of water that gathers, falls and settles, likewise.
// --suspended builds Suspended (suspended.js), that wave held at its peak with the water moving
// inside it, likewise.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const here = dirname(fileURLToPath(import.meta.url));
const [inArg, outArg, flag, fileArg, option] = process.argv.slice(2);
// Scenes driven by the build-time profile; each is exported by ./<scene>.js under that name.
const profileScene = new Map([
  ['--studies', { scene: 'sea', title: 'Sea studies' }],
  ['--crest', { scene: 'crest', title: 'Crest' }],
  ['--current', { scene: 'current', title: 'Current' }],
  ['--undercurrent', { scene: 'undercurrent', title: 'Undercurrent' }],
  ['--suspended', { scene: 'suspended', title: 'Suspended' }],
]).get(flag);
if (!inArg || !outArg || ((profileScene || flag === '--flume' || flag === '--ocean') && !fileArg)
  || (flag === '--ocean' && ![undefined, '--no-rocks', '--headland'].includes(option))
  || (flag === '--surf' && !['Glass', 'Sound', 'Lace', 'Breakers'].includes(fileArg))
  || (flag === '--direction' && !['Ember', 'Gust', 'Falls', 'Veil'].includes(fileArg))) {
  console.error('usage: node build.mjs reference.jpg OUTPUT.html [--impact | --flume flume.bin | --ocean recording.bin [--no-rocks | --headland] | --studies recording.bin | --crest recording.bin | --current recording.bin | --undercurrent recording.bin | --suspended recording.bin | --surf Glass|Sound|Lace|Breakers | --direction Ember|Gust|Falls|Veil]');
  process.exit(2);
}
const impact = flag === '--impact';
const headland = flag === '--ocean' && option === '--headland';
const surf = flag === '--surf';
const direction = flag === '--direction';
const title = profileScene?.title
  ?? (surf || direction ? fileArg : null)
  ?? (headland ? 'Headland' : flag === '--ocean' ? 'Riptide' : flag === '--flume' ? 'The Breakers' : impact ? 'Rockfall' : 'Undertow');

// The recording: u32 magic, particle count, frame count, FPS, then 8 bytes a particle a frame.
let recording = null;
function readRecording(name) {
  const file = readFileSync(resolve(name));
  const bad = file.length < 16 || file.readUInt32LE(0) !== 0x33415657
    || file.length !== 16 + file.readUInt32LE(4) * file.readUInt32LE(8) * 8;
  if (bad) {
    console.error(`${name}: not an ocean recording (bad magic or length)`);
    process.exit(1);
  }
  return file;
}
if (flag === '--ocean') recording = readRecording(fileArg);

let entry = `import { start } from './viewer.js';
start(document.getElementById('tide-art').textContent);`;
if (impact) {
  entry = `import { start } from './viewer.js';
import { whitewater } from './whitewater.js';
start(document.getElementById('tide-art').textContent, () => whitewater());`;
} else if (surf) {
  entry = `import { start } from './viewer.js';
import { surf } from './surf.js';
start(document.getElementById('tide-art').textContent, (art) => surf(art, ${JSON.stringify(fileArg)}), ${JSON.stringify(title)});`;
} else if (direction) {
  entry = `import { start } from './viewer.js';
import { direction } from './direction.js';
start(document.getElementById('tide-art').textContent, (art) => direction(art, ${JSON.stringify(fileArg)}), ${JSON.stringify(title)});`;
} else if (profileScene) {
  const { scene } = profileScene;
  const { extractTide } = await import('./field.js');
  const file = readRecording(fileArg);
  const profile = extractTide(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength));
  // HTML safety: escape "<" so the script literal cannot end the element early.
  const literal = JSON.stringify(profile).replaceAll('<', '\\u003c');
  entry = `import { start } from './viewer.js';
import { ${scene} } from './${scene}.js';
const profile = ${literal};
start(document.getElementById('tide-art').textContent, (art) => ${scene}(art, profile), ${JSON.stringify(title)});`;
} else if (flag === '--flume') {
  const { extract } = await import('./flume.js');
  const file = readFileSync(resolve(fileArg));
  const profile = extract(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength));
  entry = `import { start } from './viewer.js';
import { whitewater } from './whitewater.js';
const profile = ${JSON.stringify(profile)};
start(document.getElementById('tide-art').textContent, (art) => whitewater(profile, art), ${JSON.stringify(title)});`;
} else if (flag === '--ocean') {
  const made = headland ? 'ocean(bytes.buffer, art, true, headland(art))'
    : option ? '({ ...ocean(bytes.buffer, art, false), hideRocks: true })' : 'ocean(bytes.buffer, art)';
  // Decoded a chunk at a time (a multiple of 4 characters): the text runs to tens of megabytes.
  entry = `import { start } from './viewer.js';
import { ocean } from './ocean.js';
${headland ? "import { headland } from './headland.js';\n" : ''}const text = document.getElementById('tide-ocean').textContent;
const pad = text.endsWith('==') ? 2 : text.endsWith('=') ? 1 : 0;
const bytes = new Uint8Array((text.length / 4) * 3 - pad);
for (let at = 0, to = 0; at < text.length; at += 1 << 20) {
  const chunk = atob(text.slice(at, at + (1 << 20)));
  for (let i = 0; i < chunk.length; i++) bytes[to++] = chunk.charCodeAt(i);
}
start(document.getElementById('tide-art').textContent, (art) => ${made},${JSON.stringify(title)});`;
}

const built = await build({
  stdin: {
    contents: entry,
    resolveDir: here,
    sourcefile: 'tide-entry.js',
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
const art = `data:image/jpeg;base64,${readFileSync(resolve(inArg)).toString('base64')}`;

const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${title}</title><link rel="icon" href="data:,"><style>html,body{margin:0;background:#0a1220}</style></head>
<body>
<script type="text/plain" id="tide-art">${art}</script>
${recording ? `<script type="text/plain" id="tide-ocean">${recording.toString('base64')}</script>\n` : ''}<script>${code}</script>
</body></html>
`;
const out = resolve(outArg);
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, html);
console.log(`wrote ${out} (${(html.length / 1024 / 1024).toFixed(1)} MB)`);
