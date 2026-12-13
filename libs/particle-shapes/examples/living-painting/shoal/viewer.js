// Shoal viewer: the Brushwork painter over one section of the recorded field, with a slim
// control bar under the scene. With ?capture there is no UI and no animation loop: a caller
// drives window.shoal.render(t, look). Scene times are physical seconds.
import { strokePainter, STYLES } from '../../../src/index.js';
import { FILTERS } from '../filters.js';

const WIDTH = 1280, HEIGHT = 720;
const SECTION = { cx: 13, cy: 0.4, width: 15, spacing: 0.045 };
const SPEEDS = [0.25, 0.5, 1];

const CSS = `
*{box-sizing:border-box}
html,body{margin:0;height:100%;background:#070e19;color:#c9d6e8;font:13px/1.2 system-ui,-apple-system,"Segoe UI",sans-serif}
.shoal{display:flex;flex-direction:column;align-items:center;justify-content:center;min-height:100%}
.shoal canvas{display:block;width:min(100vw,calc((100vh - 56px) * 16 / 9));aspect-ratio:16/9}
.bar{display:flex;align-items:center;gap:12px;width:min(100vw,calc((100vh - 56px) * 16 / 9));min-width:min(100vw,560px);min-height:56px;padding:8px 14px;background:#0b1526;border-top:1px solid #1b2a44;flex-wrap:wrap}
.bar b{font-weight:500;letter-spacing:.18em;text-transform:uppercase;font-size:12px;color:#e8eef8}
.bar button,.bar select{font:inherit;color:inherit;background:#101d33;border:1px solid #223452;border-radius:6px;height:30px;padding:0 10px;cursor:pointer}
.bar button:hover,.bar select:hover{border-color:#3b5582}
.bar :focus-visible{outline:2px solid #7fa6e0;outline-offset:1px}
.bar input{flex:1;min-width:120px;accent-color:#7fa6e0}
.bar output{font-variant-numeric:tabular-nums;color:#8fa3c2;min-width:11ch;text-align:right}
`;

function make(buffer, options) {
  const scene = section(buffer);
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  // The painter sizes a canvas by its place on screen when it has one: hold the backing fixed.
  Object.defineProperties(canvas, { clientWidth: { value: 0 }, clientHeight: { value: 0 } });
  const painter = strokePainter(canvas);
  // No trails, history or time-varying grain in any look: a frame depends only on its time.
  const still = { ground: scene.ground, trail: 0, twinkle: 0, accumulate: 0 };
  const looks = {
    Dots: { ...STYLES.painted, ...still },
    Gouache: {
      ...STYLES.brushed, wideBy: 1.04, big: 1, strength: 1.3, dab: 0.74, bristles: 6,
      vivid: 1, dry: 0.45, longest: 18, grain: 0.5, ...still,
    },
    Oil: { ...FILTERS.maple.wear, ...still },
  };
  let worn = null;
  const paint = (t, look = 'Gouache') => {
    const name = Object.hasOwn(looks, look) ? look : 'Gouache';
    if (name !== worn) painter.wear(looks[(worn = name)]);
    const at = Math.min(scene.duration, Math.max(0, t));
    // Resets the painterly history, so a jump in time leaves no ghost of the last frame.
    painter.setTransparent(false);
    painter.setClock(at);
    painter.paint(scene.frame(at, name === 'Dots'));
  };
  return { scene, canvas, paint };
}

let section;

function show({ scene, canvas, paint }, options) {
  const start = Math.min(scene.duration, Math.max(0, options.start || 0));
  const end = Math.min(scene.duration, Math.max(start, options.end || scene.duration));
  const step = 1 / (scene.fps || 30);
  let rate = options.rate || 0.5;
  let t = start, look = 'Gouache', painted = 'Gouache', playing = true, last = null, dirty = true;

  const style = document.createElement('style');
  style.textContent = CSS;
  document.head.append(style);
  const root = document.createElement('main');
  root.className = 'shoal';
  const bar = document.createElement('div');
  bar.className = 'bar';
  const speeds = SPEEDS.includes(rate) ? SPEEDS : [...SPEEDS, rate].sort((a, b) => a - b);
  bar.innerHTML = `<b>Shoal</b>
<button type="button" data-play></button>
<button type="button" data-replay title="Replay (R)">Replay</button>
<input type="range" aria-label="Time" min="0" step="any">
<output></output>
<select data-look aria-label="Look (B toggles dots)"><option>Dots</option><option selected>Gouache</option><option>Oil</option></select>
<select data-speed aria-label="Speed">${speeds.map((s) => `<option value="${s}">${s}×</option>`).join('')}</select>`;
  root.append(canvas, bar);
  document.body.append(root);

  const $ = (selector) => bar.querySelector(selector);
  const play = $('[data-play]'), slider = $('input'), time = $('output');
  const lookSelect = $('[data-look]'), speed = $('[data-speed]');
  slider.max = String(end - start);
  speed.value = String(rate);

  const label = () => { play.textContent = playing ? 'Pause' : 'Play'; };
  const seek = (to) => { t = Math.min(end, Math.max(start, to)); dirty = true; };
  const toggle = () => { playing = !playing; label(); };
  const replay = () => { seek(start); playing = true; label(); };
  const wear = (name) => {
    if (name !== 'Dots') painted = name;
    look = lookSelect.value = name;
    dirty = true;
  };

  play.onclick = toggle;
  $('[data-replay]').onclick = replay;
  slider.oninput = () => seek(start + Number(slider.value));
  lookSelect.onchange = () => { wear(lookSelect.value); lookSelect.blur(); };
  speed.onchange = () => { rate = Number(speed.value); speed.blur(); };
  addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key === ' ') toggle();
    else if (key === 'b') wear(look === 'Dots' ? painted : 'Dots');
    else if (key === 'r') replay();
    else if (key === 'arrowleft' || key === 'arrowright') {
      playing = false;
      label();
      seek(t + (key === 'arrowleft' ? -step : step));
    } else return;
    event.preventDefault();
  });

  const tick = (now) => {
    if (playing && last !== null) {
      // (a tab that was away resumes where it was)
      const next = t + Math.min(0.1, (now - last) / 1000) * rate;
      t = next > end ? start : next;
      dirty = true;
    }
    last = now;
    if (dirty) {
      dirty = false;
      paint(t, look);
      slider.value = String(t - start);
      time.textContent = `${(t - start).toFixed(2)} / ${(end - start).toFixed(2)} s`;
    }
    requestAnimationFrame(tick);
  };
  label();
  requestAnimationFrame(tick);
}

function open(buffer, options) {
  const made = make(buffer, options);
  const { scene, canvas, paint } = made;
  window.shoal = {
    duration: scene.duration,
    render(t, look = 'Gouache') {
      paint(t, look);
      return canvas.toDataURL('image/jpeg', 0.97);
    },
  };
  if (new URLSearchParams(location.search).has('capture')) document.body.append(canvas);
  else show(made, options);
}

// The embedded recording, decoded in pieces; its text is dropped from the page afterwards.
function embedded() {
  const node = document.getElementById('shoal-data');
  const text = node.textContent;
  const padding = text.endsWith('==') ? 2 : text.endsWith('=') ? 1 : 0;
  const bytes = new Uint8Array((text.length / 4) * 3 - padding);
  const CHUNK = 1 << 20; // (a multiple of 4, so each piece decodes by itself)
  for (let at = 0, to = 0; at < text.length; at += CHUNK) {
    const piece = atob(text.slice(at, at + CHUNK));
    for (let i = 0; i < piece.length; i++) bytes[to++] = piece.charCodeAt(i);
  }
  node.remove();
  return bytes.buffer;
}

export function start(model, options = {}) {
  section = (buffer) => model(buffer, { ...SECTION, ...options });
  if (options.noblob) window.prepare = (buffer) => open(buffer, options);
  else open(embedded(), options);
}
