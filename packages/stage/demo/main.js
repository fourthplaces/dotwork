// A place to look at the stage by itself: a few scenes written by hand, and buttons to go between them.
// Nothing here knows about pages, the Studio or the AI.
import { createStage } from '../src/stage.js';

const ring = (n, r, cx = 0, cy = 0) => { const p = []; for (let i = 0; i < n; i++) { const a = (i / n) * Math.PI * 2; p.push(cx + Math.cos(a) * r, cy + Math.sin(a) * r); } return p; };
const disc = (n, r) => { const p = []; for (let i = 0; i < n; i++) { const a = i * 2.39996, d = r * Math.sqrt((i + 0.5) / n); p.push(Math.cos(a) * d, Math.sin(a) * d); } return p; };
const spiral = (n, turns, r) => { const p = []; for (let i = 0; i < n; i++) { const t = i / n, a = t * turns * Math.PI * 2, d = 0.06 + t * r; p.push(Math.cos(a) * d, Math.sin(a) * d); } return p; };
/** Words as points: drawn to a hidden canvas and sampled where the ink is. */
function words(text, n) {
  const c = document.createElement('canvas'); c.width = 600; c.height = 200;
  const x = c.getContext('2d'); x.fillStyle = '#fff'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.font = '500 150px Georgia, serif'; x.fillText(text, 300, 100);
  const d = x.getImageData(0, 0, 600, 200).data, ink = [];
  for (let i = 0; i < 600 * 200; i++) if (d[i * 4 + 3] > 128) ink.push(i);
  const p = []; for (let k = 0; k < n; k++) { const i = ink[Math.floor(((k * 7919) % ink.length))]; p.push(((i % 600) - 300) / 250, -(Math.floor(i / 600) - 100) / 250); }
  return p;
}

const SCENES = {
  'A ring and its centre': { layers: [
    { id: 'ring', color: 'spectrum', alpha: 0.9, knobs: { turn: 0.5, breathe: 1 }, speed: 0.6, points: ring(5200, 0.95) },
    { id: 'core', color: '#fff1d6', size: 1.2, knobs: { shimmer: 1 }, points: disc(1800, 0.22) } ] },
  // two frames in one scene: a spiral that becomes two rings, by itself, four seconds in
  'A spiral that becomes rings': { frames: [
    { id: 'spiral', layers: [{ id: 'arm', color: 'spectrum', knobs: { turn: 0.3 }, points: spiral(7000, 3.2, 1.1) }] },
    { id: 'rings', layers: [{ id: 'outer', color: '#8bb8ff', knobs: { turn: -0.4 }, points: ring(4200, 1.0) }, { id: 'inner', color: '#ffd86f', knobs: { turn: 0.6 }, points: ring(2400, 0.5) }] } ],
    steps: [{ at: 4, over: 3, frame: 'rings' }] },
  'A word': { layers: [{ id: 'word', color: '#ffffff', size: 0.9, knobs: { shimmer: 1 }, points: words('light', 7000) }] },
  // movement the knobs cannot say: written for this layer
  'A wave through rings': { layers: [{ id: 'rings', color: 'spectrum', knobs: { wave: 1.5, wander: 1 },
    code: 'vec3 move(vec3 home, float seed, float t) {\n  float r = length(home.xy);\n  vec2 dir = r > 0.001 ? home.xy / r : vec2(0.0);\n  vec2 fly = 0.04 * K_wander * vec2(sin(t * (0.6 + seed) + seed * 40.0), cos(t * (0.5 + hash(seed)) + seed * 17.0));\n  return vec3(home.xy + dir * sin(r * 9.0 - t * 1.5) * 0.06 * K_wave + fly, home.z);\n}',
    points: [...ring(3000, 0.45), ...ring(3600, 0.8), ...ring(4200, 1.15)] }] },
  'Many more than before': { layers: [{ id: 'field', color: 'spectrum', alpha: 0.7, knobs: { drift: 1 }, points: disc(26000, 1.45) }] },
};

const stage = createStage({ canvas: document.querySelector('canvas'), count: 36000 });
const nav = document.getElementById('scenes'), note = document.getElementById('note');
if (!stage) note.textContent = 'This browser cannot draw the stage.';
else {
  const buttons = [];
  const press = (id) => { stage.show(id); buttons.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.id === (id || '')))); };
  const add = (label, id) => { const b = document.createElement('button'); b.type = 'button'; b.textContent = label; b.dataset.id = id || ''; b.addEventListener('click', () => press(id)); nav.appendChild(b); buttons.push(b); };
  Object.keys(SCENES).forEach((id) => { stage.load(id, SCENES[id]); add(id, id); });
  add('No scene: back to the background', null);
  // going between scenes faster than the particles can arrive: every change starts from wherever they have got to
  let hurry = null;
  const fast = document.createElement('button'); fast.type = 'button'; fast.textContent = 'Jump about, fast';
  fast.addEventListener('click', () => { if (hurry) { clearInterval(hurry); hurry = null; fast.setAttribute('aria-pressed', 'false'); return; } const ids = Object.keys(SCENES); let k = 0; fast.setAttribute('aria-pressed', 'true'); hurry = setInterval(() => press(ids[(k = (k + 1 + Math.floor(Math.random() * (ids.length - 1))) % ids.length)]), 700); });
  nav.appendChild(fast);
  setInterval(() => { const c = stage.census(); note.textContent = `${c.all.toLocaleString()} particles, always. ${c.inScene.toLocaleString()} are in the scene; the rest are the background.`; }, 500);
  window.__stage = stage; window.__show = press;
}
