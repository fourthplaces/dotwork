// Field Book: a picture book of scenes, each a doodle, its illustration, and the illustration played as
// live Brushwork with wind drawn on it at any time. Bundled into one offline page by build-picture-book.mjs
// (which sets window.__FIELD = { scenes: [{ title, sketch, kind, line, art }], sketches: { name: dataUrl } }).
// Painted only by pictureField(rgb, spec).frame(t, dotsOnly) -> PS.strokePainter(canvas).paint(frame).
// Deep link: #1..#N. Keys: left/right scene, 1 2 3 4 stage, T tour, N notes, B dots, D depth, G replay breeze, Space pause,
// Z undo, X clear. Opened with ?breeze, or as Passing-Breeze.html, it starts on the breeze scene with the camera still.
// Opened as Cloud-Lab.html, it starts on #11 (Cloud Country) with the camera still and the moist air on.
// Tour (never on its own): doodle, illustration, live Brushwork, then the next scene; any manual move ends it.
import * as PS from '../../src/index.js';
import { LOOKS, DEFAULT_FILTER, FILTERS, FILTER_GROUPS } from './filters.js';
import { drawControl, cleanStrokes } from './draw.js';
import { pictureField } from './picture-field.js';
import { layeredPicture } from './picture-depth.js';
import { createNotes } from './picture-notes.js';

const { scenes: SCENES, sketches: SKETCHES } = window.__FIELD;
const N = SCENES.length, W = 960, H = 720, AW = 480, AH = 360, ASPECT = 4 / 3, GAP = 8;
const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5];
const STAGES = ['Doodle', 'Illustration', 'Brushwork', 'Compare'];
const DEPTHS = [['parallax', 'Parallax'], ['still', 'Still camera'], ['layers', 'Show layers']];
const TOUR = [1.7, 2.2, 8],TOUR_WAIT = 6; // (seconds a tour holds each stage; the longest it waits on a decode)
const BREEZES = [[0, 'Calm'], [1, 'Gentle'], [1.55, 'Brisk']], BREEZE_RAMP = 0.55; // (seconds to change strength)
const BREEZE_PAGE = new URLSearchParams(location.search).has('breeze') || location.pathname.split('/').pop() === 'Passing-Breeze.html';
const CLOUD_PAGE = location.pathname.split('/').pop() === 'Cloud-Lab.html';
const CLOUD_MODES = [['air', 'Air'], ['drift', 'Drift'], ['solo', 'Solo']], SOLO_GROUND = [8, 23, 28];
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const pad = (n) => String(n).padStart(2, '0');

// ---- the page -------------------------------------------------------------------------------
const CSS = `
:root{--bg:#08171c;--panel:#0c2027;--type:#efe6d2;--dim:rgba(239,230,210,.56);--line:rgba(239,230,210,.14);--ochre:#c89b4c}
.lp-bar{display:none!important}
.fb{position:fixed;inset:0;display:grid;grid-template-rows:auto minmax(0,1fr) auto;background:var(--bg);color:var(--type);font:500 12px/1 ui-sans-serif,-apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;letter-spacing:.03em;-webkit-font-smoothing:antialiased;user-select:none;-webkit-user-select:none;-webkit-tap-highlight-color:transparent;overscroll-behavior:none}
.fb-top,.fb-bot{display:flex;align-items:center;justify-content:center;gap:8px;min-width:0}
.fb-top{padding:max(6px,env(safe-area-inset-top)) max(12px,env(safe-area-inset-right)) 6px max(12px,env(safe-area-inset-left))}
.fb-bot{padding:6px max(12px,env(safe-area-inset-right)) max(6px,env(safe-area-inset-bottom)) max(12px,env(safe-area-inset-left))}
.fb-brand{flex:none;font:italic 400 15px/1 "Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif;letter-spacing:.02em;color:var(--type);padding-right:6px}
.fb-nav,.fb-seg{display:flex;align-items:center;flex:0 1 auto;min-width:0}
.fb-nav{gap:3px}
.fb-num{flex:none;padding:0 4px;color:var(--ochre);font-variant-numeric:tabular-nums}
.fb-num i{font-style:normal;color:var(--dim)}
.fb-line{flex:1 1 0;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font:italic 400 13px/1.4 "Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif;letter-spacing:.01em;color:var(--dim);padding:0 6px}
.fb button{all:unset;box-sizing:border-box;flex:none;display:inline-grid;place-items:center;height:28px;min-width:28px;border-radius:7px;color:var(--type);cursor:pointer;white-space:nowrap;transition:color .2s,border-color .2s,background .2s}
.fb button:hover{color:var(--ochre)}
.fb button:active{background:rgba(239,230,210,.07)}
.fb button:disabled{opacity:.3;cursor:default;color:var(--type);background:none}
.fb button:focus-visible,.fb select:focus-visible{outline:1px solid var(--ochre);outline-offset:1px}
.fb svg{width:15px;height:15px;fill:none;stroke:currentColor;stroke-width:1.4;stroke-linecap:round;stroke-linejoin:round}
.fb select{all:unset;-webkit-appearance:none;appearance:none;box-sizing:border-box;display:block;height:28px;padding:0 9px;border:1px solid var(--line);border-radius:7px;font:inherit;line-height:26px;color:var(--type);background:rgba(239,230,210,.03);cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;transition:color .2s,border-color .2s}
.fb select:hover{border-color:rgba(200,155,76,.5)}
.fb select option,.fb select optgroup{background:#0c2027;color:#efe6d2}
.fb .fb-title{flex:0 1 210px;width:210px;min-width:0;font:400 14px/26px "Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif;letter-spacing:.01em}
.fb .fb-filter{flex:0 1 160px;width:160px;min-width:0}
.fb .fb-speed{flex:none;width:54px;padding:0 4px;text-align:center;text-align-last:center;font-variant-numeric:tabular-nums}
.fb-seg{border:1px solid var(--line);border-radius:8px;padding:1px;gap:1px}
.fb .fb-seg button{height:24px;padding:0 10px;border-radius:6px;color:var(--dim)}
.fb .fb-seg button:hover{color:var(--type)}
.fb .fb-seg button[aria-pressed=true]{background:rgba(200,155,76,.16);color:var(--ochre)}
.fb .fb-seg button:last-child{margin-left:5px}
.fb .fb-text{padding:0 10px;border:1px solid var(--line)}
.fb .fb-text[aria-pressed=true]{border-color:var(--ochre);color:var(--ochre)}
.fb .fb-tour[aria-pressed=true]{background:rgba(200,155,76,.16)}
.fb-hint{flex:0 1 auto;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;padding:0 4px;font:italic 400 13px/1.4 "Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif;letter-spacing:.01em;color:var(--dim);transition:opacity .5s}
.fb-hint.fb-gone{opacity:0}
.fb-still .fb-bot>*{opacity:.35;pointer-events:none}
.fb-breeze{display:flex;align-items:center;gap:3px;flex:0 1 auto;min-width:0}
.fb-breeze[hidden]{display:none}
.fb .fb-breeze select{flex:0 1 128px;width:128px;min-width:0}
.fb .fb-cloud{flex:0 1 128px;width:128px;min-width:0}
.fb .fb-cloud[hidden]{display:none}
.fb-mid{display:grid;place-items:center;min-width:0;min-height:0;overflow:hidden}
.fb-stage{display:flex;flex-wrap:wrap;justify-content:center;align-content:center;gap:${GAP}px}
.fb-pane{display:none;box-sizing:border-box;width:var(--pw,320px);height:var(--ph,240px);border-radius:2px;background:var(--panel);box-shadow:0 0 0 1px rgba(239,230,210,.07),0 10px 34px rgba(0,0,0,.4)}
img.fb-pane{object-fit:contain;-webkit-user-drag:none;-webkit-touch-callout:none}
canvas.fb-pane{touch-action:none;cursor:crosshair}
.fb[data-stage="0"] .fb-sketch,.fb[data-stage="1"] .fb-art,.fb[data-stage="2"] .fb-live,.fb[data-stage="3"] .fb-pane{display:block}
@media (pointer:coarse){.fb button,.fb select{height:34px}.fb button{min-width:34px}.fb select{line-height:32px}.fb .fb-title{line-height:32px}.fb .fb-seg button{height:30px}}
.fb{container-type:inline-size}
.fb-seg{flex:none;max-width:100%}
.fb .fb-depth{flex:0 1 124px;width:124px;min-width:0}
.fb[data-depth=layers] .fb-hint{display:block;opacity:1;color:var(--type)}
@container (max-width:920px){.fb-brand,.fb-line{display:none}}
@container (max-width:700px){.fb-hint{display:none}.fb-top{flex-wrap:wrap;row-gap:5px}.fb-nav{flex:1 1 100%}.fb .fb-title{flex:1 1 0;width:auto}.fb .fb-seg button{padding:0 8px}.fb .fb-filter{flex:1 1 0;width:auto}.fb-bot{gap:6px}.fb[data-depth=layers] .fb-bot{flex-wrap:wrap;row-gap:4px}.fb[data-depth=layers] .fb-hint{order:1;flex:1 1 100%;text-align:center}}
@container (max-width:400px){.fb-top,.fb-bot{gap:4px;padding-left:max(8px,env(safe-area-inset-left));padding-right:max(8px,env(safe-area-inset-right))}.fb .fb-seg button{padding:0 5px;font-size:11px;letter-spacing:0}.fb .fb-seg button:last-child{margin-left:1px}.fb .fb-text{padding:0 6px;font-size:11px;letter-spacing:0}.fb select{padding:0 6px}.fb .fb-speed{width:48px;padding:0 2px}}
@container (max-width:700px){.fb[data-breeze] .fb-bot{flex-wrap:wrap;row-gap:4px}.fb .fb-breeze{order:2;flex:1 1 100%;justify-content:center}}
@container (max-width:400px){.fb[data-breeze] .fb-depth{flex-basis:104px}}
@container (max-width:920px){.fb[data-cloud]:not([data-depth=layers]) .fb-hint{display:none}}
@container (max-width:700px){.fb[data-cloud] .fb-bot{flex-wrap:wrap;row-gap:4px}.fb .fb-cloud{order:2;flex:1 1 100%;width:100%}}
@media (max-height:420px){.fb-top{padding-top:max(3px,env(safe-area-inset-top));padding-bottom:3px}.fb-bot{padding-top:3px;padding-bottom:max(3px,env(safe-area-inset-bottom))}}`;
document.head.appendChild(Object.assign(document.createElement('style'), { textContent: CSS }));

const icon = (d) => `<svg viewBox="0 0 20 20" aria-hidden="true">${d}</svg>`;
const ICON = {
  prev: '<path d="M12 5l-5 5 5 5"/>', next: '<path d="M8 5l5 5-5 5"/>',
  pause: '<path d="M7.5 5v10M12.5 5v10"/>', play: '<path d="M7 4.8v10.4l8-5.2z"/>',
  reset: '<path d="M5.2 7.5A5.5 5.5 0 1 1 4.5 10"/><path d="M5 4v3.6h3.6"/>',
  replay: '<path d="M5.5 5v10"/><path d="M15 5.2L8.2 10l6.8 4.8z"/>',
};
const root = document.createElement('div');
root.className = 'fb';
root.innerHTML = `
<header class="fb-top">
  <span class="fb-brand">Field Book</span>
  <div class="fb-nav" role="group" aria-label="Scene">
    <button data-a="prev" aria-label="Previous scene" title="Previous (←)">${icon(ICON.prev)}</button>
    <span class="fb-num" data-a="num"></span>
    <select class="fb-title" data-a="scene" aria-label="Scene">${SCENES.map((s, i) => `<option value="${i}">${esc(s.title)}</option>`).join('')}</select>
    <button data-a="next" aria-label="Next scene" title="Next (→)">${icon(ICON.next)}</button>
  </div>
  <span class="fb-line" data-a="line"></span>
  <div class="fb-seg" role="group" aria-label="View">${STAGES.map((s, i) => `<button data-stage="${i}" aria-pressed="false" title="${s} (${i + 1})">${s}</button>`).join('')}</div>
  <button class="fb-text fb-tour" data-a="tour" aria-pressed="false" title="Tour: doodle, illustration, Brushwork, next scene (T)">Tour</button>
  <button class="fb-text" data-a="notes" aria-pressed="false" aria-expanded="false" aria-controls="fb-notes" title="Notes (N)">Notes</button>
</header>
<main class="fb-mid"><div class="fb-stage">
  <img class="fb-pane fb-sketch" alt="Doodle" draggable="false">
  <img class="fb-pane fb-art" alt="Illustration" draggable="false">
  <canvas class="fb-pane fb-live" width="${W}" height="${H}" aria-label="Brushwork"></canvas>
</div></main>
<footer class="fb-bot" role="toolbar" aria-label="Brushwork">
  <button data-a="play" aria-label="Pause" title="Pause (Space)"></button>
  <select class="fb-filter" data-a="filter" aria-label="Brushwork filter" title="Brushwork filter">${FILTER_GROUPS.map((g) => `<optgroup label="${esc(g.label)}">${
    g.keys.map((k) => `<option value="${esc(k)}">${esc(FILTERS[k].label)}</option>`).join('')}</optgroup>`).join('')}</select>
  <select class="fb-depth" data-a="depth" aria-label="Depth" title="Depth layers: warm is near, cool is far (D)">${DEPTHS.map(([v, label]) => `<option value="${v}">${label}</option>`).join('')}</select>
  <select class="fb-cloud" data-a="cloud" aria-label="Cloud layer" title="Cloud layer" hidden>${CLOUD_MODES.map(([v, label]) => `<option value="${v}">Clouds · ${label}</option>`).join('')}</select>
  <span class="fb-breeze" data-a="breeze-group" role="group" aria-label="Breeze" hidden>
    <select data-a="breeze" aria-label="Breeze strength" title="Breeze strength · G replays">${BREEZES.map(([v, label]) => `<option value="${v}">Breeze · ${label}</option>`).join('')}</select>
    <button data-a="replay" aria-label="Replay breeze" title="Replay breeze (G)">${icon(ICON.replay)}</button>
  </span>
  <button class="fb-text" data-a="dots" aria-pressed="false" title="Raw dots (B)">Dots</button>
  <span class="fb-hint" data-a="hint">Draw on the painting to make wind</span>
  <button data-a="reset" aria-label="Reset wind" title="Reset wind (X) · undo (Z)">${icon(ICON.reset)}</button>
  <select class="fb-speed" data-a="speed" aria-label="Speed" title="Speed">${SPEEDS.map((s) => `<option value="${s}">${s}×</option>`).join('')}</select>
</footer>`;
document.body.appendChild(root);
const el = (a) => root.querySelector(`[data-a="${a}"]`);
const mid = root.querySelector('.fb-mid'), stageEl = root.querySelector('.fb-stage');
const sketchImg = root.querySelector('.fb-sketch'), artImg = root.querySelector('.fb-art');
const canvas = root.querySelector('canvas');
const segs = [...root.querySelectorAll('.fb-seg button')];
const notes = createNotes({
  scenes: SCENES,
  onToggle: (open) => {
    if (open) stopTour();
    el('notes').setAttribute('aria-pressed', String(open));
    el('notes').setAttribute('aria-expanded', String(open));
    layout();
    control.refresh();
  },
  onNav: (step) => { stopTour(); go(state.index + step); },
  onEdit: () => stopTour(), // (the scene never changes under someone typing)
});

// ---- the painter, the scene ---------------------------------------------------------------------
const painter = PS.strokePainter(canvas); // (the one painter, kept for every scene)
const pen = Object.assign(document.createElement('canvas'), { width: AW, height: AH }).getContext('2d', { willReadFrequently: true });
const state = { index: -1, stage: 2, filter: DEFAULT_FILTER, dots: false, depth: BREEZE_PAGE || CLOUD_PAGE ? 'still' : 'parallax', cloud: 'air', speed: 1, breeze: 1, time: 0, playing: true, dirty: true };
const breeze = { from: 1, now: 1, u: 1 }; // (the strength on its way to state.breeze)
let scene = null, token = 0, lastT = null, wind = [], control = null;
const tour = { on: false, phase: 0, t: 0, wait: 0 };

const wearNow = () => {
  const wear = state.dots ? LOOKS.dots.wear : FILTERS[state.filter].wear;
  if (state.cloud === 'solo') return { ...wear, ground: SOLO_GROUND };
  return scene && scene.ground ? { ...wear, ground: scene.ground } : wear;
};
const fresh = () => { lastT = null; state.dirty = true; };
const worn = () => { painter.wear(wearNow()); fresh(); sync(); };
const draw = (t) => {
  if (lastT === null || t < lastT || t - lastT > 0.12) painter.setTransparent(false); // (trails cleared)
  lastT = t;
  painter.setClock(t);
  painter.paint(scene.frame(t, state.dots, state.depth));
};

// ---- wind -----------------------------------------------------------------------------------
const windCopy = () => wind.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop }));
const blown = (list) => {
  wind = cleanStrokes(list, ASPECT);
  if (scene) scene.setStrokes(windCopy());
  fresh();
  sync();
};
const resetWind = () => { if (wind.length) { control.setStrokes([]); blown([]); } };

// ---- breeze ---------------------------------------------------------------------------------
const settleBreeze = () => {
  breeze.now = breeze.from = state.breeze;
  breeze.u = 1;
  scene?.setBreeze?.(breeze.now);
};
const setBreeze = (amount) => {
  stopTour();
  state.breeze = amount;
  if (state.playing && state.stage >= 2) { breeze.from = breeze.now; breeze.u = 0; }
  else { settleBreeze(); fresh(); }
  sync();
};
const breezeTick = (dt) => { // (real seconds, whatever the painting's speed)
  if (breeze.u >= 1) return;
  breeze.u = Math.min(1, breeze.u + dt / BREEZE_RAMP);
  breeze.now = breeze.from + (state.breeze - breeze.from) * breeze.u * breeze.u * (3 - 2 * breeze.u);
  scene?.setBreeze?.(breeze.now);
};
const replayBreeze = () => { // (the same painting and drawn wind, from its first moment)
  if (!SCENES[state.index]?.breeze) return;
  stopTour();
  Object.assign(state, { depth: 'still', speed: 1, time: 0, playing: true });
  settleBreeze();
  if (state.stage < 2) setStage(2);
  fresh();
  sync();
};

// ---- cloud layer ----------------------------------------------------------------------------
const setCloud = (mode) => { // (same scene, clock, wind and camera: only how the clouds are shown)
  stopTour();
  state.cloud = mode;
  scene?.setCloudMode?.(mode);
  worn();
};

// ---- switching ------------------------------------------------------------------------------
const hashIndex = () => { const n = /^#\d{1,3}$/.test(location.hash) ? +location.hash.slice(1) : 0; return n >= 1 && n <= N ? n - 1 : -1; };
async function go(to) {
  const i = ((to % N) + N) % N;
  if (i === state.index) return;
  const mine = ++token, spec = SCENES[i];
  state.index = i;
  scene = null; // (nothing of the last scene is painted again)
  wind = [];
  state.cloud = 'air'; // (each new scene opens on its own model)
  control.setStrokes([]);
  sketchImg.src = SKETCHES[spec.sketch] || '';
  artImg.src = spec.art;
  document.title = `${spec.title} · Field Book`;
  if (hashIndex() !== i) {
    try { history.replaceState(null, '', '#' + (i + 1)); } catch { location.replace('#' + (i + 1)); }
  }
  sync();
  const img = new Image();
  img.src = spec.art;
  try { await img.decode(); } catch { return; }
  if (mine !== token) return; // (another scene was chosen meanwhile)
  pen.drawImage(img, 0, 0, AW, AH);
  const px = pen.getImageData(0, 0, AW, AH).data, rgb = new Uint8Array(AW * AH * 3);
  for (let p = 0, o = 0; o < rgb.length; p += 4, o += 3) { rgb[o] = px[p]; rgb[o + 1] = px[p + 1]; rgb[o + 2] = px[p + 2]; }
  scene = layeredPicture(pictureField(rgb, spec), spec);
  state.time = 0;
  settleBreeze();
  worn();
}

// ---- stages and their fit ---------------------------------------------------------------------
function layout() {
  const w = mid.clientWidth - 16, h = mid.clientHeight - 8, n = state.stage === 3 ? 3 : 1;
  let best = 0, bestCols = 1;
  for (let cols = n; cols >= 1; cols--) {
    const rows = Math.ceil(n / cols);
    const pw = Math.min((w - GAP * (cols - 1)) / cols, ((h - GAP * (rows - 1)) / rows) * ASPECT);
    if (pw > best) { best = pw; bestCols = cols; }
  }
  const pw = Math.max(40, Math.floor(best));
  stageEl.style.setProperty('--pw', pw + 'px');
  stageEl.style.setProperty('--ph', Math.round(pw / ASPECT) + 'px');
  stageEl.style.width = (bestCols * pw + (bestCols - 1) * GAP) + 'px';
}
const setStage = (s) => {
  state.stage = clamp(s | 0, 0, 3);
  root.dataset.stage = String(state.stage);
  layout();
  fresh();
  control && control.refresh(); // (the ink overlay follows the canvas to its new place)
  sync();
};
const setDots = (on) => { state.dots = !!on; worn(); };
const setDepth = (mode) => { stopTour(); state.depth = mode; fresh(); sync(); };
const cycleDepth = () => setDepth(DEPTHS[(DEPTHS.findIndex(([v]) => v === state.depth) + 1) % DEPTHS.length][0]);

// ---- the tour ---------------------------------------------------------------------------------
const tourPhase = (p) => { tour.phase = p; tour.t = 0; tour.wait = 0; setStage(p); };
const stopTour = () => { if (tour.on) { tour.on = false; sync(); } };
const startTour = () => { tour.on = true; state.playing = true; tourPhase(0); }; // (from the scene now showing)
const toggleTour = () => { if (tour.on) stopTour(); else startTour(); };
const tourTick = (dt) => { // (dt: real seconds since the last frame)
  if (!tour.on) return;
  if (tour.phase === 2 && !scene) { // (the live stage's time starts once its picture is decoded)
    tour.wait += dt;
    if (tour.wait < TOUR_WAIT) return;
  } else {
    tour.t += dt;
    if (tour.t < TOUR[tour.phase]) return;
  }
  if (tour.phase < 2) tourPhase(tour.phase + 1);
  else { go(state.index + 1); tourPhase(0); }
};
const togglePlay = () => { stopTour(); state.playing = !state.playing; state.dirty = true; sync(); };

function sync() {
  const i = Math.max(0, state.index), spec = SCENES[i];
  el('num').innerHTML = `${pad(i + 1)}<i> / ${pad(N)}</i>`;
  if (+el('scene').value !== i) el('scene').value = String(i);
  const line = [spec.note, spec.line].filter((s) => typeof s === 'string' && s).join(' · ');
  el('line').textContent = line;
  el('line').title = line;
  notes.show(i);
  segs.forEach((b, k) => b.setAttribute('aria-pressed', String(k === state.stage)));
  el('tour').setAttribute('aria-pressed', String(tour.on));
  el('tour').title = tour.on ? 'Stop the tour (T)' : 'Tour: doodle, illustration, Brushwork, next scene (T)';
  root.classList.toggle('fb-still', state.stage < 2);
  el('play').innerHTML = icon(state.playing ? ICON.pause : ICON.play);
  el('play').title = `${state.playing ? 'Pause' : 'Play'} (Space)`;
  el('play').setAttribute('aria-label', state.playing ? 'Pause' : 'Play');
  el('dots').setAttribute('aria-pressed', String(state.dots));
  if (el('filter').value !== state.filter) el('filter').value = state.filter;
  if (+el('speed').value !== state.speed) el('speed').value = String(state.speed);
  el('reset').disabled = wind.length === 0;
  el('breeze-group').hidden = !spec.breeze;
  root.toggleAttribute('data-breeze', !!spec.breeze);
  if (+el('breeze').value !== state.breeze) el('breeze').value = String(state.breeze);
  el('cloud').hidden = !spec.clouds?.physics;
  root.toggleAttribute('data-cloud', !!spec.clouds?.physics);
  if (el('cloud').value !== state.cloud) el('cloud').value = state.cloud;
  if (el('depth').value !== state.depth) el('depth').value = state.depth;
  root.dataset.depth = state.depth;
  el('hint').textContent = state.depth === 'layers' ? 'Warm near · cool far' : 'Draw on the painting to make wind';
  el('hint').classList.toggle('fb-gone', wind.length > 0);
}

// ---- wiring ---------------------------------------------------------------------------------
control = drawControl(canvas, {
  strokes: wind, aspect: ASPECT,
  onChange: (list) => { stopTour(); blown(list); },
  onPause: togglePlay,
  isPaused: () => !state.playing,
});
canvas.addEventListener('pointerdown', stopTour, true); // (a hand on the painting ends the tour)
// (pressed by a pointer, a button takes no focus: Space stays pause)
for (const b of root.querySelectorAll('button')) b.addEventListener('pointerdown', (e) => e.preventDefault());
el('prev').onclick = () => { stopTour(); go(state.index - 1); };
el('next').onclick = () => { stopTour(); go(state.index + 1); };
el('scene').onchange = (e) => { stopTour(); go(+e.target.value); e.target.blur(); };
segs.forEach((b, k) => { b.onclick = () => { stopTour(); setStage(k); }; });
el('tour').onclick = toggleTour;
el('notes').onclick = notes.toggle;
el('play').onclick = togglePlay;
el('dots').onclick = () => setDots(!state.dots);
el('reset').onclick = resetWind;
el('filter').onchange = (e) => {
  if (Object.hasOwn(FILTERS, e.target.value)) { state.filter = e.target.value; state.dots = false; worn(); }
  e.target.blur();
};
el('depth').onchange = (e) => { setDepth(e.target.value); e.target.blur(); };
el('breeze').onchange = (e) => { setBreeze(+e.target.value); e.target.blur(); };
el('cloud').onchange = (e) => { setCloud(e.target.value); e.target.blur(); };
el('replay').onclick = replayBreeze;
el('speed').onchange = (e) => {
  const s = +e.target.value;
  state.speed = SPEEDS.includes(s) ? s : 1;
  e.target.blur();
  sync();
};

addEventListener('keydown', (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const tag = e.target && e.target.tagName, k = e.key.toLowerCase();
  if (e.code === 'Space') {
    if (tag === 'BUTTON' || tag === 'SELECT' || tag === 'TEXTAREA' || tag === 'INPUT') return; // (theirs to act on)
    e.preventDefault();
    if (!e.repeat) togglePlay();
  } else if (k === 'escape') { if (tag === 'SELECT') e.target.blur(); else notes.setOpen(false); }
  else if (tag === 'SELECT' || tag === 'INPUT' || tag === 'TEXTAREA') return;
  else if (k === 'arrowleft' || k === 'arrowright') { e.preventDefault(); stopTour(); go(state.index + (k === 'arrowleft' ? -1 : 1)); }
  else if (k >= '1' && k <= '4') { if (!e.repeat) { stopTour(); setStage(+k - 1); } }
  else if (k === 't') { if (!e.repeat) toggleTour(); }
  else if (k === 'n') { if (!e.repeat) { e.preventDefault(); notes.toggle(); } }
  else if (k === 'b') { if (!e.repeat) setDots(!state.dots); }
  else if (k === 'd') { if (!e.repeat) cycleDepth(); }
  else if (k === 'g') { if (!e.repeat) replayBreeze(); }
  // (Z undo and X clear are the draw control's own)
});
addEventListener('hashchange', () => { const i = hashIndex(); if (i >= 0) { stopTour(); go(i); } });
addEventListener('resize', layout);
addEventListener('orientationchange', () => setTimeout(layout, 120));
if (window.ResizeObserver) new ResizeObserver(layout).observe(mid);

setStage(2);
const firstScene = () => {
  const asked = hashIndex();
  if (asked >= 0) return asked;
  if (CLOUD_PAGE) return Math.min(10, N - 1); // (#11, Cloud Country)
  return Math.max(0, BREEZE_PAGE ? SCENES.findIndex((s) => s.breeze?.chaff) : 0);
};
go(firstScene());

let prev = null;
const loop = (now) => {
  requestAnimationFrame(loop);
  const dt = prev === null ? 0 : clamp((now - prev) / 1000, 0, 0.05);
  tourTick(prev === null ? 0 : clamp((now - prev) / 1000, 0, 0.25)); // (real elapsed, so a slow frame rate never slows the tour)
  prev = now;
  if (state.playing) breezeTick(dt);
  if (!scene || state.stage < 2 || (!state.playing && !state.dirty)) return;
  if (state.playing) state.time += dt * state.speed;
  state.dirty = false;
  draw(state.time);
};
requestAnimationFrame(loop);
