// River wind: the river scene of the-gull.json, played without end, with wind drawn on it at any time.
// Bundled into one offline page by build-maple-turn.mjs --river (which sets window.__JOB and window.__KEPT).
// Painted only by riverScene(built).frame(t, dotsOnly) -> PS.strokePainter(canvas).paint(frame).
// Query: ?filter=KEY  ?look=dots  ?wind  ?capture (&scale=1..2)
import * as PS from '../../src/index.js';
import { LOOKS, DEFAULT_FILTER, FILTERS, FILTER_GROUPS, FILTER_KEYS } from './filters.js';
import { drawControl, cleanStrokes } from './draw.js';
import { riverScene } from './river-scene.js';

const JOB = window.__JOB, KEPT = window.__KEPT || {};
const RATE = 60, BUDGET = 25000, ASPECT = 4 / 3, IDLE = 4000;
const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5];
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const num = (v, d) => (v === null || v === '' || !Number.isFinite(+v) ? d : +v);
const q = new URLSearchParams(location.search);
const capture = q.has('capture');

// ---- the book, the scene, the painter ------------------------------------------------------
const groups = Object.fromEntries(Object.entries(JOB.groups).map(([g, name]) => {
  if (!Object.hasOwn(KEPT, name)) throw new Error('No kept painting global called ' + name);
  return [g, KEPT[name]];
}));
const paintingNamed = (name) => {
  const [group, called] = String(name).split('.');
  const painting = groups[group] && groups[group][called];
  if (!painting) throw new Error('The book has no painting called ' + name);
  return painting;
};
const [W, H] = JOB.size;
const scale = capture ? clamp(num(q.get('scale'), 1), 1, 2) : 1;
const canvas = document.createElement('canvas');
canvas.width = Math.round(W * scale);
canvas.height = Math.round(H * scale);
if (capture) { const dpr = window.devicePixelRatio || 1; canvas.style.width = (canvas.width / dpr) + 'px'; canvas.style.height = (canvas.height / dpr) + 'px'; }
canvas.style.touchAction = 'none';
document.body.appendChild(canvas);

const built = PS.bookOf({ book: JOB.book, paintingNamed }, { rate: RATE, budget: BUDGET });
const scene = riverScene(built, JOB.maple);
// (the illustrated studies' paper: warm faded cream for the book, muted dusky petrol for the dusk)
const GROUND = JOB.maple ? (JOB.maple.book ? [248, 214, 160] : [25, 47, 58]) : null;
const painter = PS.strokePainter(canvas);

const state = {
  // (the Brushwork filter the brush wears; kept while the raw dots are looked at)
  filter: Object.hasOwn(FILTERS, q.get('filter')) ? q.get('filter') : DEFAULT_FILTER,
  dots: q.get('look') === 'dots',
  speed: 1, time: 0, playing: false, dirty: true,
};
const wearNow = () => {
  const wear = state.dots ? LOOKS.dots.wear : FILTERS[state.filter].wear;
  return GROUND ? { ...wear, ground: GROUND } : wear;
};
painter.wear(wearNow());

// ---- painting a moment ----------------------------------------------------------------------
// (going backwards, scene.frame begins its physics again itself; only the painter's trails are cleared here)
let lastT = null;
const draw = (t) => {
  if (lastT === null || t < lastT || t - lastT > 0.12) painter.setTransparent(false);
  lastT = t;
  painter.setClock(t);
  painter.paint(scene.frame(t, state.dots));
};
const fresh = () => { lastT = null; state.dirty = true; };

let ui = null, control = null;
const worn = () => { painter.wear(wearNow()); fresh(); ui && ui.sync(); };
const setFilter = (key) => {
  if (!Object.hasOwn(FILTERS, key)) return state.filter;
  state.filter = key;
  state.dots = false; // (choosing a filter is choosing the brush)
  worn();
  return state.filter;
};
const stepFilter = (by) => {
  const n = FILTER_KEYS.length;
  return setFilter(FILTER_KEYS[(FILTER_KEYS.indexOf(state.filter) + by + n) % n]);
};
const setDots = (on) => { state.dots = !!on; worn(); return state.dots; };

// ---- wind: drawn at any time, no mode -----------------------------------------------------------
let wind = []; // the drawn strokes, cleaned and normalized
const windCopy = () => wind.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop }));
// (from the draw control: a stroke drawn, undone or cleared)
const blown = (list) => {
  wind = cleanStrokes(list, ASPECT);
  scene.setStrokes(windCopy());
  fresh(); // (shown at once, also while paused)
  ui && ui.sync();
};
const setStrokes = (raw) => {
  blown(raw);
  if (control) control.setStrokes(wind);
  return windCopy();
};
// (one path through the canopy and a loop over the right cluster; only ever while nothing is drawn)
const SAMPLE = [
  { points: [[.12, .30], [.25, .19], [.39, .29], [.51, .38], [.62, .4], [.72, .54], [.79, .64], [.96, .67]], loop: false },
  { points: Array.from({ length: 48 }, (_, i) => { const a = i * 2 * Math.PI / 47; return [.395 + .062 * Math.cos(a), .31 + .083 * Math.sin(a)]; }), loop: true },
];
const tryWind = () => (wind.length ? windCopy() : setStrokes(SAMPLE));

const togglePlay = () => {
  state.playing = !state.playing;
  state.dirty = true;
  if (control) control.refresh();
  ui && ui.wake();
};

window.study = {
  render(seconds) {
    state.playing = false;
    state.time = Math.max(0, num(seconds, 0));
    state.dirty = false;
    draw(state.time);
    if (control) control.refresh();
    return state.time;
  },
  get time() { return state.time; },
  scene,
  filters: FILTER_KEYS.slice(),
  setFilter,
  get filter() { return state.filter; },
  setStrokes,
  get strokes() { return windCopy(); },
  tryWind,
  setDots,
  get dots() { return state.dots; },
};

if (q.has('wind')) tryWind();
draw(0);
state.dirty = false;

if (!capture) {
  control = drawControl(canvas, {
    strokes: wind, aspect: ASPECT,
    onChange: blown,
    // (the toolbar refreshes itself after this)
    onPause: () => { state.playing = !state.playing; state.dirty = true; ui && ui.wake(); },
    isPaused: () => !state.playing,
  });
  ui = controls();
  state.playing = true;
  control.refresh();
  let prev = null;
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : clamp((now - prev) / 1000, 0, 0.05);
    prev = now;
    if (!state.playing && !state.dirty) return;
    if (state.playing) state.time += dt * state.speed;
    state.dirty = false;
    draw(state.time);
  };
  requestAnimationFrame(loop);
}

// ---- the controls ---------------------------------------------------------------------------
function controls() {
  const css = `
  :root{--gold:#c9a45c;--ink:rgba(26,25,24,.62);--type:#f3ecdf;--dim:rgba(243,236,223,.56);--line:rgba(243,236,223,.16)}
  body canvas:not(.lp-ink){cursor:crosshair}
  body canvas.lp-ink{position:fixed;top:0;left:0;right:auto;bottom:auto;margin:0;max-width:none;max-height:none;transform:none;pointer-events:none;z-index:1}
  body .lp-bar{top:max(10px,env(safe-area-inset-top));bottom:auto;box-sizing:border-box;max-width:calc(100vw - 16px);transition:opacity .6s}
  body .lp-bar button{flex:none}
  body .lp-hint{flex:0 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis}
  .rv{font:500 12px/1 ui-sans-serif,-apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;color:var(--type);letter-spacing:.03em;-webkit-font-smoothing:antialiased;user-select:none;-webkit-user-select:none}
  .rv-bar{position:fixed;left:50%;bottom:max(12px,env(safe-area-inset-bottom));transform:translateX(-50%);z-index:3;box-sizing:border-box;width:max-content;max-width:calc(100vw - 16px);display:flex;align-items:center;justify-content:center;gap:5px;padding:5px 7px;border-radius:16px;background:var(--ink);border:1px solid var(--line);-webkit-backdrop-filter:blur(12px);backdrop-filter:blur(12px);transition:opacity .6s,transform .6s}
  .rv-pick{display:flex;align-items:center;gap:3px;flex:0 1 auto;min-width:0}
  .rv button{all:unset;box-sizing:border-box;flex:none;display:inline-grid;place-items:center;height:32px;min-width:32px;border-radius:9px;color:var(--type);cursor:pointer;white-space:nowrap;-webkit-tap-highlight-color:transparent;transition:color .2s,border-color .2s,background .2s}
  .rv button:hover{color:var(--gold)}
  .rv button:active{background:rgba(243,236,223,.08)}
  .rv button:disabled{opacity:.32;cursor:default;color:var(--type);background:none}
  .rv button:focus-visible,.rv select:focus-visible{outline:1px solid var(--gold);outline-offset:1px}
  .rv .rv-text{padding:0 11px;border:1px solid var(--line);border-radius:999px}
  .rv .rv-text[aria-pressed=true]{border-color:var(--gold);color:var(--gold)}
  .rv .rv-step{color:var(--dim)}
  .rv svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.4;stroke-linecap:round;stroke-linejoin:round}
  .rv select{all:unset;-webkit-appearance:none;appearance:none;box-sizing:border-box;display:block;height:32px;padding:0 10px;border:1px solid var(--line);border-radius:9px;font:inherit;line-height:30px;color:var(--type);background:rgba(243,236,223,.04);cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;transition:color .2s,border-color .2s}
  .rv select option,.rv select optgroup{background:#1a1918;color:#f3ecdf}
  .rv .rv-filter{flex:0 1 150px;width:150px;min-width:0;border-color:rgba(201,164,92,.5)}
  .rv .rv-off .rv-filter{color:var(--dim);border-color:var(--line)}
  .rv .rv-speed{flex:none;width:58px;padding:0 6px;text-align:center;text-align-last:center;font-variant-numeric:tabular-nums}
  @media (pointer:coarse){.rv button,.rv select{height:38px}.rv button{min-width:38px}.rv select{line-height:36px}}
  @media (max-width:440px){.rv-bar{flex-wrap:wrap;width:min(332px,calc(100vw - 16px));row-gap:5px}.rv-pick{order:-1;flex:1 1 100%}.rv .rv-filter{flex:1 1 0;width:auto}.rv .rv-text{padding:0 10px}}
  body.rv-idle .rv-bar,body.rv-hid .rv-bar{opacity:0;pointer-events:none}
  body.rv-idle .rv-bar{transform:translateX(-50%) translateY(6px)}
  body.rv-idle .lp-bar,body.rv-hid .lp-bar{opacity:0;pointer-events:none}
  body.rv-idle canvas:not(.lp-ink),body.rv-hid canvas:not(.lp-ink){cursor:none}`;
  document.head.appendChild(Object.assign(document.createElement('style'), { textContent: css }));
  const icon = (d) => `<svg viewBox="0 0 20 20" aria-hidden="true">${d}</svg>`;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const filterOptions = FILTER_GROUPS.map((g) => `<optgroup label="${esc(g.label)}">${
    g.keys.map((k) => `<option value="${esc(k)}">${esc(FILTERS[k].label)}</option>`).join('')}</optgroup>`).join('');
  const root = document.createElement('div');
  root.className = 'rv';
  root.innerHTML = `
  <div class="rv-bar" role="toolbar" aria-label="River wind">
    <button class="rv-text" data-a="wind" title="Add a sample wind (X clears it)">Try wind</button>
    <div class="rv-pick" data-o="pick" role="group" aria-label="Brushwork filter">
      <button class="rv-step" data-a="prev" aria-label="Previous filter ([)" title="Previous filter ([)">${icon('<path d="M12 5l-5 5 5 5"/>')}</button>
      <select class="rv-filter" data-a="filter" aria-label="Brushwork filter" title="Brushwork filter: [ and ] step through">${filterOptions}</select>
      <button class="rv-step" data-a="next" aria-label="Next filter (])" title="Next filter (])">${icon('<path d="M8 5l5 5-5 5"/>')}</button>
    </div>
    <button class="rv-text" data-a="dots" aria-pressed="false" title="Raw dots (B)">Dots</button>
    <select class="rv-speed" data-a="speed" aria-label="Speed" title="Speed">${SPEEDS.map((s) => `<option value="${s}">${s}×</option>`).join('')}</select>
  </div>`;
  document.body.appendChild(root);
  const el = (a) => root.querySelector(`[data-a="${a}"]`);
  const body = document.body.classList;
  const pick = root.querySelector('[data-o="pick"]');

  const sync = () => {
    el('wind').disabled = wind.length > 0;
    el('dots').setAttribute('aria-pressed', String(state.dots));
    pick.classList.toggle('rv-off', state.dots);
    if (el('filter').value !== state.filter) el('filter').value = state.filter;
    if (+el('speed').value !== state.speed) el('speed').value = String(state.speed);
  };

  // (the controls go after a quiet while and come back with any pointer, touch or key)
  const hovers = window.matchMedia && matchMedia('(hover:hover)').matches;
  let quiet = 0;
  const wake = () => {
    body.remove('rv-idle');
    clearTimeout(quiet);
    quiet = setTimeout(() => {
      const held = root.contains(document.activeElement) && document.activeElement.tagName === 'SELECT';
      if (held || (hovers && document.querySelector('.rv-bar:hover,.lp-bar:hover'))) wake();
      else body.add('rv-idle');
    }, IDLE);
  };
  for (const type of ['pointermove', 'pointerdown', 'touchstart', 'keydown', 'focusin']) addEventListener(type, wake, { passive: true });
  wake();

  // (pressed by a pointer, a button takes no focus: Space stays pause)
  for (const b of root.querySelectorAll('button')) b.addEventListener('pointerdown', (e) => e.preventDefault());
  el('wind').onclick = () => { tryWind(); };
  el('prev').onclick = () => { stepFilter(-1); };
  el('next').onclick = () => { stepFilter(1); };
  el('dots').onclick = () => { setDots(!state.dots); };
  el('filter').onchange = (e) => { setFilter(e.target.value); e.target.blur(); };
  el('speed').onchange = (e) => {
    const s = num(e.target.value, 1);
    state.speed = SPEEDS.includes(s) ? s : 1;
    e.target.blur(); sync();
  };

  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tag = e.target && e.target.tagName, k = e.key.toLowerCase();
    if (e.code === 'Space') {
      if (tag === 'BUTTON' || tag === 'SELECT') return; // (theirs to act on)
      e.preventDefault();
      if (!e.repeat) togglePlay();
    } else if (k === 'escape') { if (tag === 'SELECT') e.target.blur(); }
    else if (tag === 'SELECT' || tag === 'INPUT' || tag === 'TEXTAREA') return;
    else if (k === '[' || k === ']') { e.preventDefault(); stepFilter(k === '[' ? -1 : 1); }
    else if (k === 'b') { if (!e.repeat) setDots(!state.dots); }
    else if (k === 'h') { if (!e.repeat) body.toggle('rv-hid'); }
    // (G paths, Z undo and X clear are the draw control's own)
  });

  sync();
  return { sync, wake };
}
