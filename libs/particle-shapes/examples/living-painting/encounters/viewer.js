// Three small encounters with a painting, on one live canvas. Bundled into one offline page by
// build.mjs, which sets window.__STUDIES = { lake: spec, birds: spec, leaves: spec }.
// ?scene=lake|birds|leaves opens one. ?capture stops the animation loop: await window.ready, then
// window.study.render(t).
import * as PS from '../../../src/index.js';
import { LOOKS, FILTERS } from '../filters.js';
import { pictureField } from '../picture-field.js';
import { encounter } from './encounters.js';

const W = 960, H = 720, AW = 480, AH = 360, EXAMPLE_AT = 0.45;
const SCENES = {
  lake: { title: 'Skipping stones', say: 'Drag across the water to skip a stone.', still: 1.9 },
  birds: { title: 'Murmuration', say: 'Tap or sweep through the flock.', still: 1.7,
    extra: { flock: { count: 72, center: [430, 165], span: 280, speed: 26 } } },
  leaves: { title: 'Last leaves', say: 'Brush the crown to loosen a few leaves.', still: 4.2 },
};
const WEARS = {
  paint: ['Maple brush', FILTERS.maple.wear],
  dots: ['Dots', LOOKS.dots.wear],
  gouache: ['Gouache Studio', { ...PS.STYLES['gouache studio'], trail: 0, accumulate: 0, relief: 0.12, twinkle: 0 }],
};

const CSS = `
:root{--ink:#0b1626;--ivory:#efe6d2;--dim:rgba(239,230,210,.6);--line:rgba(239,230,210,.18);--ochre:#d0a45a;
  --serif:"Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif}
html,body{margin:0;height:100%;overflow:hidden;background:var(--ink)}
body{display:grid;grid-template-rows:auto minmax(0,1fr) auto;height:100dvh;color:var(--ivory);
  font:13px/1.4 ui-sans-serif,-apple-system,"Helvetica Neue",Arial,sans-serif;-webkit-tap-highlight-color:transparent}
nav,footer,.bar{display:flex;flex-wrap:wrap;justify-content:center;align-items:center;gap:6px}
nav{gap:4px 22px;padding:max(12px,env(safe-area-inset-top)) 12px 8px}
footer{flex-direction:column;padding:8px 12px max(12px,env(safe-area-inset-bottom))}
p{margin:0;font:italic 15px/1.4 var(--serif);color:var(--dim);text-align:center}
button,select{box-sizing:border-box;min-height:34px;padding:0 13px;border:1px solid var(--line);border-radius:8px;
  background:transparent;color:var(--ivory);font:inherit;cursor:pointer}
option{background:var(--ink)}
button:hover,select:hover{border-color:var(--ochre)}
button:focus-visible,select:focus-visible{outline:2px solid var(--ochre);outline-offset:2px}
nav button{border:0;border-bottom:1px solid transparent;border-radius:0;padding:0 2px;font:italic 19px/1.2 var(--serif);color:var(--dim)}
nav button[aria-current=true]{color:var(--ivory);border-color:var(--ochre)}
main{container-type:size;display:grid;place-items:center;min-height:0;margin:0 12px}
canvas{width:min(100cqw,133.333cqh);aspect-ratio:4/3;touch-action:none;cursor:crosshair;box-shadow:0 12px 40px rgba(0,0,0,.45)}
@media (max-width:480px){nav{gap:4px 14px}nav button{font-size:16px}button,select{padding:0 9px}}`;
document.head.appendChild(Object.assign(document.createElement('style'), { textContent: CSS }));
document.body.innerHTML = `
<nav aria-label="Study">${Object.entries(SCENES).map(([key, s]) => `<button data-scene="${key}">${s.title}</button>`).join('')}</nav>
<main><canvas width="${W}" height="${H}" aria-label="Living painting"></canvas></main>
<footer>
  <p></p>
  <div class="bar">
    <button data-a="play"></button>
    <button data-a="restart">Restart</button>
    <button data-a="try">Try a gesture</button>
    <button data-a="speed"></button>
    <select data-a="look" aria-label="Style">${Object.entries(WEARS).map(([key, [label]]) => `<option value="${key}">${label}</option>`).join('')}</select>
  </div>
</footer>`;

const query = new URLSearchParams(location.search);
const capture = query.has('capture');
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const el = (a) => document.querySelector(`[data-a="${a}"]`);
const canvas = document.querySelector('canvas');
// The painter sizes a canvas by its place on screen: a capture holds the backing at 960 x 720.
if (capture) Object.defineProperties(canvas, { clientWidth: { value: 0 }, clientHeight: { value: 0 } });
const painter = PS.strokePainter(canvas);
const state = { scene: null, look: 'paint', time: 0, speed: 1, playing: !reduced, dirty: false };
const loaded = new Map();
let study = null, field = null, lastT = null, asked = 0;

const draw = () => {
  if (!study) return;
  const t = state.time;
  if (lastT === null || t < lastT || t - lastT > 0.12) painter.setTransparent(false); // (cleared on a cut)
  lastT = t;
  painter.setClock(t);
  painter.paint(study.frame(t, state.look === 'dots'));
  state.dirty = false;
};
const wear = () => {
  const style = WEARS[state.look][1];
  painter.wear(field?.ground ? { ...style, ground: field.ground } : style);
  lastT = null;
  state.dirty = true;
};
const sync = () => {
  el('play').textContent = state.playing ? 'Pause' : 'Play';
  el('speed').textContent = state.speed === 1 ? 'Normal speed' : 'Slow';
  for (const b of document.querySelectorAll('[data-scene]'))
    b.setAttribute('aria-current', String(b.dataset.scene === state.scene));
};
const restart = () => {
  if (!study) return;
  study.reset();
  study.trigger(study.demo(EXAMPLE_AT), EXAMPLE_AT);
  state.time = reduced && !capture ? SCENES[state.scene].still : 0;
  state.playing = !reduced;
  lastT = null;
  state.dirty = true;
  sync();
};

async function paintField(key) {
  const spec = { ...window.__STUDIES[key], ...SCENES[key].extra };
  const img = new Image();
  img.src = spec.art;
  await img.decode();
  const pen = Object.assign(document.createElement('canvas'), { width: AW, height: AH })
    .getContext('2d', { willReadFrequently: true });
  pen.drawImage(img, 0, 0, AW, AH);
  const px = pen.getImageData(0, 0, AW, AH).data, rgb = new Uint8Array(AW * AH * 3);
  for (let p = 0, o = 0; o < rgb.length; p += 4, o += 3) rgb.set(px.subarray(p, p + 3), o);
  const made = pictureField(rgb, spec);
  return { field: made, study: encounter(key, made, spec) };
}

async function open(key) {
  const mine = ++asked;
  state.scene = key;
  study = null;
  document.querySelector('p').textContent = SCENES[key].say;
  document.title = SCENES[key].title;
  sync();
  if (!loaded.has(key)) loaded.set(key, await paintField(key));
  if (mine !== asked) return;
  ({ field, study } = loaded.get(key));
  wear();
  restart();
  draw();
}

const gesture = (points) => {
  if (!study?.trigger(points, state.time)) return;
  state.playing = true;
  state.dirty = true;
  sync();
};
let down = null;
const at = (e) => {
  const box = canvas.getBoundingClientRect();
  return [((e.clientX - box.left) * W) / box.width, ((e.clientY - box.top) * H) / box.height];
};
canvas.addEventListener('pointerdown', (e) => {
  if (!e.isPrimary || e.button) return;
  down = at(e);
  canvas.setPointerCapture(e.pointerId);
});
canvas.addEventListener('pointerup', (e) => {
  if (e.isPrimary && down) gesture([...down, ...at(e)]);
  down = null;
});
canvas.addEventListener('pointercancel', () => (down = null));

for (const b of document.querySelectorAll('[data-scene]')) b.onclick = () => open(b.dataset.scene);
el('play').onclick = () => { state.playing = !state.playing; sync(); };
el('restart').onclick = restart;
el('try').onclick = () => study && gesture(study.demo(state.time));
el('speed').onclick = () => { state.speed = state.speed === 1 ? 0.4 : 1; sync(); };
el('look').onchange = (e) => { state.look = e.target.value; wear(); draw(); };

window.study = {
  render(t) {
    state.time = t;
    draw();
  },
};
const first = query.get('scene');
window.ready = open(Object.hasOwn(SCENES, first) ? first : 'lake');

if (!capture) {
  // (a new size empties the canvas: paint it again, paused or not)
  new ResizeObserver(() => {
    lastT = null;
    state.dirty = true;
  }).observe(canvas);
  let prev = null;
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : Math.min(0.05, Math.max(0, (now - prev) / 1000));
    prev = now;
    if (!study || (!state.playing && !state.dirty)) return;
    if (state.playing) state.time += dt * state.speed;
    draw();
  };
  requestAnimationFrame(loop);
}
