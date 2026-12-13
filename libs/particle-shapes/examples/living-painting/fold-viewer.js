// "Involution": a standalone Brushwork art page. fold-sphere.js -> strokePainter. No history is
// kept between frames (trails are real paths), so any time and set of pushes draws the same picture.
// Keys: Space play/pause, D dots, H hide the controls, R reset (time and pushes too). A tap or click
// on the globe pushes it there, a drag turns it.
// ?capture: no UI, no autoplay; window.study.render(seconds, {tilt, yaw, chaos, trail, dots, look}),
// window.study.push(t, x, y, {tilt, yaw, chaos}), window.study.clearPushes().
import * as PS from '../../src/index.js';
import { foldSphere } from './fold-sphere.js';
import { FILTERS, FILTER_GROUPS } from './filters.js';

const GROUND = [7, 14, 25];
const W = 1440, H = 1080;
const DEFAULTS = { tilt: 23, yaw: 0, chaos: 1, trail: 0.55, dots: false, look: 'pigment' };
const SPEED = 0.5;
const PORTRAIT_ZOOM = 1.42; // on a tall stage the globe fills about 85% of the width; only dark sides are cut
const MAX_DT = 0.05;

const PIGMENT = {
  ...PS.STYLES.brushed, wideBy: 1, fat: 1.2, big: 1.15, vary: 0.58, dab: 0.72, dry: 0.78, grain: 0.7,
  bristles: 6, strength: 1.22, vivid: 1.1, longest: 20, glow: 0.05, glowWide: 3,
};

// every brush on the same navy ground, with no history; ink would vanish on it, so it lies as paint
const onNavy = (style) => ({
  ...style, ground: GROUND, accumulate: 0, trail: 0, twinkle: 0, framed: 0,
  ...(style.blend === 'ink' ? { blend: 'paint' } : null),
});

const CSS = `
html,body{margin:0;height:100%;overflow:hidden;background:rgb(${GROUND})}
body{--ink:#8f9bb0;--bright:#d9dee8;--gold:#b59a5b;--line:#24304a;--bar:calc(68px + env(safe-area-inset-bottom,0px));
  color:var(--ink);font:11px/1 ui-sans-serif,system-ui,sans-serif;letter-spacing:.06em;-webkit-tap-highlight-color:transparent}
.iv-stage{position:fixed;left:0;right:0;top:0;bottom:var(--bar);overflow:hidden;touch-action:none;cursor:grab;user-select:none;-webkit-user-select:none}
.iv-stage:active{cursor:grabbing}
.iv-stage canvas{position:absolute;left:50%;top:50%;display:block;transform-origin:50% 50%}
.iv-bar{position:fixed;left:0;right:0;bottom:0;height:var(--bar);box-sizing:border-box;padding:0 20px env(safe-area-inset-bottom,0px);
  display:flex;align-items:center;gap:28px;overflow-x:auto;overflow-y:hidden;scrollbar-width:none;white-space:nowrap}
.iv-bar::-webkit-scrollbar{display:none}
.iv-bar>:first-child{margin-left:auto}.iv-bar>:last-child{margin-right:auto}
.iv-bar>*{flex:none}
.iv-bar label{display:flex;align-items:center;gap:10px}
.iv-bar output{width:4ch;text-align:right;color:var(--bright);font-variant-numeric:tabular-nums;letter-spacing:0}
button,select{font:inherit;letter-spacing:inherit;color:var(--ink);background:transparent;border:0;cursor:pointer}
button{display:inline-grid;place-items:center;min-width:32px;height:32px;padding:0 6px;border-radius:16px}
button:hover,select:hover{color:var(--bright)}
button[aria-pressed="true"]{color:var(--gold);box-shadow:inset 0 0 0 1px var(--gold)}
button svg{width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
select{height:32px;border-bottom:1px solid var(--line);border-radius:0;padding:0 2px}
select option,select optgroup{background:rgb(${GROUND});color:var(--bright)}
input[type=range]{-webkit-appearance:none;appearance:none;width:84px;height:28px;margin:0;background:transparent;cursor:pointer}
input[type=range]::-webkit-slider-runnable-track{height:1px;background:var(--line)}
input[type=range]::-webkit-slider-thumb{-webkit-appearance:none;width:9px;height:9px;margin-top:-4px;border:0;border-radius:50%;background:var(--bright)}
input[type=range]::-moz-range-track{height:1px;background:var(--line)}
input[type=range]::-moz-range-thumb{width:9px;height:9px;border:0;border-radius:50%;background:var(--bright)}
input[type=range]:active::-webkit-slider-thumb{background:var(--gold)}
input[type=range]:active::-moz-range-thumb{background:var(--gold)}
:focus-visible{outline:1px solid var(--gold);outline-offset:2px}
.iv-show{position:fixed;right:12px;bottom:calc(12px + env(safe-area-inset-bottom,0px));opacity:.35;display:none}
.iv-show:hover,.iv-show:focus-visible{opacity:1}
.iv-hint{position:fixed;left:0;right:0;bottom:calc(var(--bar) + 10px);margin:0;text-align:center;pointer-events:none;
  opacity:.7;transition:opacity .6s}
.iv-hint.iv-used{opacity:0}
body.iv-bare .iv-hint{display:none}
body.iv-bare{--bar:0px}
body.iv-bare .iv-bar{visibility:hidden}
body.iv-bare .iv-show{display:inline-grid}
body.iv-capture .iv-show{display:none}
body.iv-capture .iv-stage{cursor:default}
@media (max-width:1100px){.iv-bar{gap:18px;padding-left:14px;padding-right:14px}input[type=range]{width:64px}}
@media (max-width:700px){body{--bar:calc(60px + env(safe-area-inset-bottom,0px))}.iv-bar{gap:16px}
  button{min-width:40px;height:40px;border-radius:20px}select{height:40px}input[type=range]{width:88px;height:40px}}
`;

const icon = (d) => `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="${d}"/></svg>`;
const PLAY = icon('M5 3.5v9l7.5-4.5z'), PAUSE = icon('M5.5 3.5v9M10.5 3.5v9');
const RESET = icon('M3.5 8a4.5 4.5 0 1 0 1.4-3.3M4.5 2v3h3');
const HIDE = icon('M3 6l5 5 5-5'), SHOW = icon('M3 10l5-5 5 5');

const slider = (name, label, min, max, step) =>
  `<label>${label}<input type="range" name="${name}" min="${min}" max="${max}" step="${step}"><output aria-hidden="true"></output></label>`;

const brushes = () => `<option value="pigment">Pigment</option>${FILTER_GROUPS.map((g) =>
  `<optgroup label="${g.label.replace(/&/g, '&amp;')}">${g.keys.map((k) =>
    `<option value="${k}">${FILTERS[k].label}</option>`).join('')}</optgroup>`).join('')}`;

const BAR = () => `
<button type="button" data-act="play" title="Play or pause (Space)"></button>
<select name="speed" aria-label="Speed">${[0.25, 0.5, 1, 1.5, 2].map((v) => `<option value="${v}">${v}×</option>`).join('')}</select>
${slider('chaos', 'Chaos', 0, 2, 0.05)}
${slider('trail', 'Trail', 0, 2.5, 0.05)}
${slider('tilt', 'Tilt', -90, 90, 1)}
<button type="button" data-act="dots" title="Dots (D)">Dots</button>
<select name="look" aria-label="Brush">${brushes()}</select>
<button type="button" data-act="reset" title="Reset (R)" aria-label="Reset">${RESET}</button>
<button type="button" data-act="hide" title="Hide controls (H)" aria-label="Hide controls">${HIDE}</button>`;

export function start() {
  const capture = new URLSearchParams(location.search).has('capture');
  const add = (parent, tag, props) => parent.appendChild(Object.assign(document.createElement(tag), props));
  add(document.head, 'style', { textContent: CSS });
  const stage = add(document.body, 'main', { className: 'iv-stage' });
  const canvas = add(stage, 'canvas', { width: W, height: H });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Involution, a sphere of paint strokes folding through itself. Tap to stir it, drag to turn it.');
  if (capture) document.body.classList.add('iv-bare', 'iv-capture');

  // The painter sizes its backing store from the CSS size times the pixel ratio: so the CSS size is
  // chosen to give 1440 x 1080, and a transform fits that to the stage.
  const fit = () => {
    const dpr = devicePixelRatio || 1, cw = W / dpr, ch = H / dpr;
    canvas.style.width = `${cw}px`;
    canvas.style.height = `${ch}px`;
    const sw = stage.clientWidth, sh = stage.clientHeight;
    const scale = Math.min((sw / cw) * (sh > sw ? PORTRAIT_ZOOM : 1), sh / ch);
    canvas.style.transform = `translate(-50%,-50%) scale(${scale})`;
  };
  fit();

  const painter = PS.strokePainter(canvas);
  const sphere = foldSphere();
  let worn = null;
  const wear = (look, dots) => {
    const key = dots ? 'dots' : look;
    if (key === worn) return;
    const style = dots ? PS.STYLES.painted : Object.hasOwn(FILTERS, look) ? FILTERS[look].wear : PIGMENT;
    painter.wear(onNavy(style));
    worn = key;
  };
  const draw = (t, { look, ...o }) => {
    wear(look, o.dots);
    painter.setClock(t);
    painter.paint(sphere.frame(t, o));
  };

  window.study = {
    render(seconds, overrides = {}) {
      const t = Number(seconds) || 0;
      draw(t, { ...DEFAULTS, ...overrides });
      return t;
    },
    push(t, x, y, overrides = {}) {
      return sphere.push(Number(t) || 0, x, y, { ...DEFAULTS, ...overrides });
    },
    clearPushes() {
      sphere.clearPushes();
    },
  };

  if (capture) {
    let last = [0, {}];
    const render = window.study.render;
    window.study.render = (t, overrides) => render(...(last = [t, overrides]));
    window.study.render(0);
    addEventListener('resize', () => { fit(); render(...last); });
    return window.study;
  }

  const bar = add(document.body, 'div', { className: 'iv-bar', innerHTML: BAR() });
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', 'Playback and view');
  const show = add(document.body, 'button', { type: 'button', className: 'iv-show', innerHTML: SHOW, title: 'Show controls (H)' });
  show.setAttribute('aria-label', 'Show controls');
  const hint = add(document.body, 'p', { className: 'iv-hint', textContent: 'Tap to stir · Drag to turn' });
  const button = (act) => bar.querySelector(`[data-act="${act}"]`);
  const field = (name) => bar.querySelector(`[name="${name}"]`);

  const state = { ...DEFAULTS };
  let clock = 0, speed = SPEED, playing = true, dirty = true, prev = null;

  const sync = () => {
    for (const name of ['chaos', 'trail', 'tilt']) {
      const input = field(name);
      input.value = state[name];
      const text = name === 'tilt' ? `${Math.round(state.tilt)}°` : state[name].toFixed(2);
      input.nextElementSibling.textContent = text;
      input.setAttribute('aria-valuetext', text);
    }
    field('speed').value = String(speed);
    field('look').value = state.look;
    button('play').innerHTML = playing ? PAUSE : PLAY;
    button('play').setAttribute('aria-label', playing ? 'Pause' : 'Play');
    button('dots').setAttribute('aria-pressed', String(state.dots));
  };
  const changed = () => { dirty = true; sync(); };

  const setHidden = (hidden) => {
    const held = bar.contains(document.activeElement) || document.activeElement === show;
    document.body.classList.toggle('iv-bare', hidden);
    fit();
    if (held) (hidden ? show : button('hide')).focus({ preventScroll: true });
    dirty = true;
  };
  const toggleHidden = () => setHidden(!document.body.classList.contains('iv-bare'));
  const acts = {
    play: () => { playing = !playing; changed(); },
    dots: () => { state.dots = !state.dots; changed(); },
    reset: () => { Object.assign(state, DEFAULTS); sphere.clearPushes(); clock = 0; speed = SPEED; playing = true; changed(); },
    hide: toggleHidden,
  };

  // after a mouse or touch press the control lets go of the keyboard, so Space stays play / pause
  const release = (e) => { if (e.detail > 0) e.target.closest('button')?.blur(); };
  bar.addEventListener('click', (e) => {
    const b = e.target.closest('button[data-act]');
    if (!b) return;
    release(e);
    acts[b.dataset.act]();
  });
  show.addEventListener('click', (e) => { release(e); setHidden(false); });
  bar.addEventListener('input', (e) => {
    const { name, value } = e.target;
    if (name === 'speed') speed = Number(value);
    else if (name === 'look') { state.look = value; state.dots = false; } // choosing a brush leaves Dots
    else state[name] = Number(value);
    changed();
  });
  bar.addEventListener('pointerup', (e) => { if (e.target.type === 'range') e.target.blur(); });

  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tag = e.target.tagName;
    if (tag === 'SELECT') return; // its own keys
    const key = e.key.toLowerCase();
    if (e.code === 'Space') {
      if (tag === 'BUTTON') return; // a focused button is pressed natively
      e.preventDefault();
      if (!e.repeat) acts.play();
    } else if (e.repeat) return;
    else if (key === 'd') acts.dots();
    else if (key === 'h') toggleHidden();
    else if (key === 'r') acts.reset();
  });

  // a drag turns; a still tap on the painting pushes the globe there
  const stir = (clientX, clientY) => {
    const r = canvas.getBoundingClientRect();
    const u = (clientX - r.left) / r.width, v = (clientY - r.top) / r.height;
    if (u < 0 || u > 1 || v < 0 || v > 1) return;
    if (!sphere.push(clock, (u - 0.5) * 2.4, (v - 0.5) * 1.8, state)) return;
    playing = true;
    changed();
  };
  let drag = null;
  stage.addEventListener('pointerdown', (e) => {
    if (!e.isPrimary || e.button !== 0) return;
    document.activeElement?.blur?.();
    stage.setPointerCapture(e.pointerId);
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, moved: false };
  });
  stage.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    if (Math.hypot(e.clientX - drag.x0, e.clientY - drag.y0) > 6) drag.moved = true;
    if (!drag.moved) return;
    state.yaw = ((state.yaw + (e.clientX - drag.x) * 0.35 + 540) % 360 + 360) % 360 - 180;
    state.tilt = Math.min(90, Math.max(-90, state.tilt + (e.clientY - drag.y) * 0.3));
    drag.x = e.clientX;
    drag.y = e.clientY;
    changed();
  });
  stage.addEventListener('pointerup', (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    if (!drag.moved) stir(e.clientX, e.clientY);
    hint.classList.add('iv-used');
    drag = null;
  });
  stage.addEventListener('pointercancel', () => { drag = null; });
  addEventListener('resize', () => { fit(); dirty = true; });

  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : Math.min(Math.max(0, (now - prev) / 1000), MAX_DT);
    prev = now;
    if (playing) clock += dt * speed;
    else if (!dirty) return;
    dirty = false;
    draw(clock, state);
  };
  sync();
  requestAnimationFrame(loop);
  return window.study;
}
