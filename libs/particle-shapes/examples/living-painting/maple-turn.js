// The maple (scene 1) turns to the galaxy (scene 10) of the-gull.json: 4s maple, 10s turn, 6s galaxy.
// Bundled into one offline page by build-maple-turn.mjs (which sets window.__JOB and window.__KEPT).
// Painted only by PS.createStrokes(...).at(thing, tick) -> PS.strokePainter(canvas).paint(frame).
import * as PS from '../../src/index.js';
import { pageTurn } from '../../src/turn.js';
import { LOOKS, DEFAULT_FILTER, FILTERS, FILTER_GROUPS, FILTER_KEYS } from './filters.js';
import { attract } from './attraction.js';
import { drawControl, cleanStrokes } from './draw.js';
import { leafCurrents } from './leaf-currents.js';

const JOB = window.__JOB, KEPT = window.__KEPT || {};
const RATE = 60, DURATION = 20, TAP = 4 * RATE, TURN = 10;
// (while wind is drawn the maple is held just before the tap; only the gesture clock goes on)
const PIN = (TAP - 1) / RATE, ASPECT = 4 / 3;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const num = (v, d) => (v === null || v === '' || !Number.isFinite(+v) ? d : +v);
const q = new URLSearchParams(location.search);
const capture = q.has('capture');

const ROUTES = {
  windings: { label: 'Twin Rivers', told: { river: 'windings' } },
  whirl: { label: 'Whirl', told: { river: 'whirl', whirl: { turns: 0.85 } } },
  swirl: { label: 'Swirl', told: { river: 'swirl' } },
  wind: { label: 'Wind', told: { apart: { mode: 'starry' }, drift: 0, shows: 1 } },
};
// (LOOKS and the Brushwork filters, FILTER_*, are in ./filters.js, shared with river-viewer.js)

// ---- the book, its two scenes, the painter -------------------------------------------------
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
document.body.appendChild(canvas);

const budget = Math.round(clamp(num(q.get('budget'), 25000), 1000, 48000));
const built = PS.bookOf({ book: JOB.book, paintingNamed }, { rate: RATE, budget });
const maple = built.picture(JOB.from);
// (the drawn wind moves the maple's leaves only; changing strokes bakes nothing again)
const currents = leafCurrents(maple, new Set(['maple_left', 'maple_right', 'maple_top', 'leaf_1', 'leaf_2', 'leaf_3', 'leaf_4', 'leaf_5'].map((n) => built.entityId(n))));
let wind = []; // the drawn strokes, cleaned and normalized; kept across drawing sessions
// (offset: seconds the gesture clock has run on past the pinned maple; 0 after a replay, scrub or render)
const drawing = { on: false, offset: 0, control: null, touch: '' };
let galaxy = null;
const far = () => galaxy || (galaxy = built.picture(JOB.to));
// (after the transfer and every stroke's tail, the galaxy is asked itself)
const END = TAP + TURN * RATE + Math.ceil(built.comes * RATE) + Math.ceil(0.072 * RATE) + LOOKS.paint.tail;

const painter = PS.strokePainter(canvas);
const strokes = { paint: PS.createStrokes({ tail: LOOKS.paint.tail }), dots: PS.createStrokes({ tail: LOOKS.dots.tail }) };

const state = {
  route: Object.hasOwn(ROUTES, q.get('route')) ? q.get('route') : 'swirl',
  look: Object.hasOwn(LOOKS, q.get('look')) ? q.get('look') : 'paint',
  // (the Brushwork filter the brush wears; kept while Dots is looked at, and across routes and replays)
  filter: Object.hasOwn(FILTERS, q.get('filter')) ? q.get('filter') : DEFAULT_FILTER,
  pull: 1, spin: 1, comparing: false, speed: 1, time: 0, playing: false, dirty: true,
  // (how far paint in free flight goes out of sight: 0 full sight, 1 unseen. the-gull.json shows .04)
  fade: clamp(num(q.get('fade'), 0.96), 0, 1), original: false,
};
// (F compares the viewer's original 28% fade with the chosen one)
const ORIGINAL_FADE = 0.28;
const fadeNow = () => (state.original ? ORIGINAL_FADE : state.fade);
const wearNow = () => (state.look === 'dots' ? LOOKS.dots.wear : FILTERS[state.filter].wear);
painter.wear(wearNow());

// ---- one change and its adapter at a time ---------------------------------------------------
let turn = null;
const forced = () => {
  if (turn && turn.thing.setForces) turn.thing.setForces(state.comparing ? 0 : state.pull, state.comparing ? 0 : state.spin);
};
// (only how much is seen: nothing is paired, timed or baked again. Wind shows all, always)
const faded = (change, route) => { if (route !== 'wind') change.set('shows', clamp(1 - fadeNow(), 0, 1)); };
const ready = () => !!turn && turn.route === state.route;
const ensure = () => {
  if (ready()) return turn;
  turn = null;
  const change = pageTurn(maple, far(), {
    rate: RATE, comes: built.comes, duration: TURN, chance: 7, river: 'windings', keeps: 1, shows: 0.04, drift: 0.18,
    stroke: 0.072, ease: { lifts: 0.3, settles: 0.4 },
    paces: { least: 0.55, most: 0.84, far: 2.3, uneven: 0.23, gusts: 0.38 },
    ...ROUTES[state.route].told,
  }, TAP).change;
  // (made showing .04, so each dot's rests at its two ends are kept whatever fade is chosen)
  faded(change, state.route);
  // (Wind keeps each dot with its owner: nothing is attracted)
  const thing = state.route === 'wind' ? change : attract(change, { rate: RATE, radius: 0.082 });
  turn = { route: state.route, change, thing };
  forced();
  // (live only: the attraction adapter is lazy; warm it now so playback does not stall when the turn begins)
  if (!capture && state.route !== 'wind') thing.at(TAP + RATE * 4);
  return turn;
};

// ---- painting a moment ----------------------------------------------------------------------
const tickOf = (t) => Math.round(t * RATE);
const inTurn = (tick) => tick >= TAP && tick < END;
let lastT = null;
const draw = (t) => {
  const tick = drawing.on ? Math.min(tickOf(t), TAP - 1) : tickOf(t);
  const made = inTurn(tick) ? ensure() : null;
  const thing = made ? made.thing : tick < TAP ? maple : far();
  const clock = t + drawing.offset;
  if (lastT === null || clock < lastT || clock - lastT > 0.12) painter.setTransparent(false);
  lastT = clock;
  painter.setClock(clock);
  const frame = strokes[state.look].at(thing, tick);
  // (from END on the rows are the galaxy's own: the maple's leaf currents have nothing to move there)
  painter.paint(tick >= END ? frame : currents.apply(frame, clock, made ? made.change : null, tick));
};
const fresh = () => { lastT = null; state.dirty = true; };
// (only the painter's wear changes: the scenes, the change and the time are as they were)
const worn = () => { painter.wear(wearNow()); fresh(); };

let ui = null;
const setForces = (pull = 1, spin = 1) => {
  state.pull = clamp(num(pull, 1), 0, 2);
  state.spin = clamp(num(spin, 1), -2, 2);
  forced(); fresh(); ui && ui.sync();
};
const refade = () => { if (turn) faded(turn.change, turn.route); fresh(); ui && ui.sync(); };
const setFade = (fade) => {
  state.fade = clamp(num(fade, 0.96), 0, 1);
  state.original = false;
  refade();
  return state.fade;
};
const toggleOriginal = () => { state.original = !state.original; refade(); };
const setLook = (name) => {
  if (!Object.hasOwn(LOOKS, name)) return state.look;
  state.look = name;
  worn(); ui && ui.sync();
  return state.look;
};
// (choosing a filter is choosing the brush: Dots stays the unfiltered comparison)
const setFilter = (name) => {
  if (!Object.hasOwn(FILTERS, name)) return state.filter;
  state.filter = name;
  state.look = 'paint';
  worn(); ui && ui.sync();
  return state.filter;
};
const stepFilter = (by) => {
  const n = FILTER_KEYS.length;
  return setFilter(FILTER_KEYS[(FILTER_KEYS.indexOf(state.filter) + by + n) % n]);
};
const setRoute = (name) => {
  if (!Object.hasOwn(ROUTES, name)) return state.route;
  if (name !== state.route) { state.route = name; turn = null; }
  fresh(); ui && ui.sync();
  return state.route;
};
const compare = (on) => {
  if (state.comparing === on) return;
  state.comparing = on;
  forced(); fresh(); ui && ui.sync();
};
const seek = (seconds) => {
  state.time = clamp(num(seconds, 0), 0, DURATION);
  state.dirty = true;
};
// ---- drawing wind -----------------------------------------------------------------------------
const windCopy = () => wind.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop }));
// ('Try a swirl' is offered only while drawing with nothing drawn yet)
const bare = () => { if (!capture) document.body.classList.toggle('mt-bare', drawing.on && wind.length === 0); };
// (edit, from the draw control: {drawn:true} one stroke was appended, the oldest dropped past 8;
//  {drawn:false} an undo or clear cut the list short. Told nothing, every stroke is timeless)
const blown = (list, edit) => {
  const before = wind;
  wind = cleanStrokes(list, ASPECT);
  const drawn = !!edit && edit.drawn === true, cut = !!edit && edit.drawn === false;
  // (a stroke cleaned away leaves no sure pairing with the strokes before: all are timeless then)
  const paired = (drawn || cut) && Array.isArray(list) && wind.length === list.length;
  const last = wind.length - 1, shift = drawn ? Math.max(0, before.length + 1 - wind.length) : 0;
  wind.forEach((s, i) => {
    let start;
    if (paired && drawn && i === last) start = state.playing ? state.time + drawing.offset : undefined;
    else if (paired) start = before[i + shift] ? before[i + shift].start : undefined;
    if (start === undefined) delete s.start; else s.start = start;
  });
  currents.setStrokes(wind);
  bare();
  fresh(); // (shown at once, also while paused; no trails of the strokes before are left)
};
// (whenever the gesture clock begins again, strokes begun late in it are timeless: none is lost on a replay)
const timeless = () => {
  if (!wind.some((s) => s.start !== undefined)) return;
  for (const s of wind) delete s.start;
  currents.setStrokes(wind);
};
const setStrokes = (raw, edit) => {
  blown(raw, edit);
  if (drawing.control) drawing.control.setStrokes(wind);
  return windCopy();
};
// (the overlay reads the canvas's place when it paints: again once a layout change has settled)
let reguiding = 0;
const reguide = () => {
  if (!drawing.control) return;
  drawing.control.refresh();
  clearTimeout(reguiding);
  reguiding = setTimeout(() => drawing.control && drawing.control.refresh(), 320);
};
const setDrawing = (on) => {
  on = !!on;
  if (on === drawing.on) return on;
  drawing.on = on;
  if (on) {
    // (a new session: the time and the gesture clock begin again, the strokes stay)
    state.time = 0; drawing.offset = 0; lastT = null; timeless();
    if (!capture) state.playing = true;
  }
  state.dirty = true;
  if (!capture) {
    const body = document.body.classList;
    body.toggle('mt-drawing', on);
    if (on) {
      body.remove('mt-idle');
      drawing.touch = canvas.style.touchAction;
      canvas.style.touchAction = 'none';
      drawing.control = drawControl(canvas, {
        strokes: wind, aspect: ASPECT,
        onChange: blown,
        onPause: () => { state.playing = !state.playing; state.dirty = true; ui && ui.sync(); },
        isPaused: () => !state.playing,
      });
    } else if (drawing.control) {
      clearTimeout(reguiding);
      drawing.control.destroy(); // (its listeners, overlay, toolbar and style)
      drawing.control = null;
      canvas.style.touchAction = drawing.touch;
    }
  }
  ui && ui.sync();
  return on;
};
// (on from the tree as it stands, through the turn: the strokes, the filter and the gesture clock are kept)
const toGalaxy = () => { setDrawing(false); state.playing = true; state.dirty = true; ui && ui.sync(); };

window.study = {
  // (in drawing mode the maple stays pinned and the seconds past it are the gesture clock)
  render(seconds) {
    state.playing = false;
    const s = Math.max(0, num(seconds, 0));
    timeless();
    if (drawing.on) { state.time = Math.min(s, PIN); drawing.offset = s - state.time; }
    else { seek(s); drawing.offset = 0; }
    state.dirty = false; draw(state.time); ui && ui.sync();
    return state.time + drawing.offset;
  },
  setForces, setLook, setRoute, setFade, setFilter, setStrokes, setDrawing,
  get strokes() { return windCopy(); },
  get drawing() { return drawing.on; },
  get leafCount() { return currents.count; },
  get offset() { return drawing.offset; },
  get filter() { return state.filter; },
  filters: FILTER_KEYS.slice(),
  get fade() { return state.fade; },
  get change() { return ensure().change; },
  get thing() { return ensure().thing; },
  get time() { return state.time; },
  duration: DURATION,
};

draw(0); // the maple, before anything expensive
state.dirty = false;

if (!capture) {
  ui = controls();
  state.playing = true;
  let prev = null, making = 0;
  const make = () => {
    if (making || ready()) return;
    document.body.classList.add('mt-busy');
    making = setTimeout(() => { ensure(); making = 0; document.body.classList.remove('mt-busy'); state.dirty = true; }, 30);
  };
  make();
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : clamp((now - prev) / 1000, 0, 0.05);
    prev = now;
    if (!state.playing && !state.dirty) return;
    // (the clock waits while a change is being made: the last frame stays up)
    if (!ready()) { make(); if (inTurn(tickOf(state.time))) return; }
    if (state.playing && drawing.on) {
      // (the maple plays up to the pin; from there only the gesture clock goes on, for as long as wanted)
      const step = dt * state.speed, base = Math.min(step, Math.max(0, PIN - state.time));
      state.time += base;
      drawing.offset += step - base;
    } else if (state.playing) {
      state.time = Math.min(DURATION, state.time + dt * state.speed);
      if (state.time >= DURATION) { state.playing = false; document.body.classList.remove('mt-idle'); }
    }
    state.dirty = false;
    draw(state.time);
    ui.sync();
  };
  requestAnimationFrame(loop);
  if (window.__DRAW === true || q.has('draw')) setDrawing(true);
}

// ---- the controls ---------------------------------------------------------------------------
function controls() {
  const css = `
  :root{--gold:#c9a45c;--ink:rgba(26,25,24,.72);--type:#f3ecdf;--dim:rgba(243,236,223,.56);--line:rgba(243,236,223,.16)}
  .mt{font:500 12px/1 ui-sans-serif,-apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;color:var(--type);letter-spacing:.02em;-webkit-font-smoothing:antialiased;user-select:none;-webkit-user-select:none}
  .mt-bar{position:fixed;left:0;right:0;bottom:0;display:flex;align-items:center;gap:6px;padding:8px max(12px,env(safe-area-inset-left)) calc(8px + env(safe-area-inset-bottom)) max(12px,env(safe-area-inset-right));background:linear-gradient(rgba(26,25,24,0),var(--ink) 55%);transition:opacity .45s,transform .45s}
  .mt-panel{position:fixed;right:max(12px,env(safe-area-inset-right));bottom:calc(60px + env(safe-area-inset-bottom));width:min(280px,calc(100vw - 24px));max-height:calc(100dvh - 84px);overflow-y:auto;box-sizing:border-box;padding:14px 16px 16px;background:var(--ink);border:1px solid var(--line);border-radius:10px;backdrop-filter:blur(14px);-webkit-backdrop-filter:blur(14px);display:none;gap:13px;flex-direction:column;transition:opacity .3s}
  @media(max-aspect-ratio: 3/4){body.mt-open:not(.mt-hid) canvas:not(.lp-ink){top:max(10px,env(safe-area-inset-top));bottom:auto;margin:0 auto}.mt-open .mt-panel{max-height:calc(100dvh - 75vw - 92px - env(safe-area-inset-bottom) - env(safe-area-inset-top));width:min(460px,calc(100vw - 24px));left:0;right:0;margin:auto;overflow-y:auto}}.mt-open .mt-panel{display:flex}
  .mt-idle .mt-bar{opacity:0;transform:translateY(8px);pointer-events:none}
  .mt-hid .mt-bar,.mt-hid .mt-panel{opacity:0;pointer-events:none}
  .mt-idle,.mt-hid{cursor:none}
  .mt button{all:unset;box-sizing:border-box;display:inline-grid;place-items:center;min-width:40px;height:40px;border-radius:8px;color:var(--type);cursor:pointer;-webkit-tap-highlight-color:transparent;transition:color .2s,background .2s}
  .mt button:hover{color:var(--gold)}
  .mt button:focus-visible,.mt select:focus-visible,.mt input:focus-visible{outline:1px solid var(--gold);outline-offset:2px}
  .mt button:disabled,.mt input:disabled{opacity:.3;cursor:default}
  .mt svg{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:1.4;stroke-linecap:round;stroke-linejoin:round}
  .mt-open .mt-set,.mt-busy .mt-set{color:var(--gold)}
  .mt-time{font-variant-numeric:tabular-nums;color:var(--dim);padding:0 6px;white-space:nowrap}
  .mt input[type=range]{-webkit-appearance:none;appearance:none;flex:1;min-width:0;height:28px;margin:0;background:none;cursor:pointer;touch-action:none}
  .mt input[type=range]::-webkit-slider-runnable-track{height:2px;border-radius:2px;background:var(--track,var(--line))}
  .mt input[type=range]::-moz-range-track{height:2px;border-radius:2px;background:var(--track,var(--line))}
  .mt input[type=range]::-webkit-slider-thumb{-webkit-appearance:none;width:12px;height:12px;margin-top:-5px;border-radius:50%;background:var(--type);border:0;box-shadow:0 0 0 1px rgba(0,0,0,.25)}
  .mt input[type=range]::-moz-range-thumb{width:12px;height:12px;border-radius:50%;background:var(--type);border:0}
  .mt-scrub{--track:linear-gradient(90deg,var(--gold) var(--p,0%),transparent 0),linear-gradient(90deg,var(--line) 20%,rgba(243,236,223,.34) 0 70%,var(--line) 0)}
  .mt-row{display:grid;grid-template-columns:1fr auto;align-items:center;row-gap:2px;color:var(--dim)}
  .mt-row output{color:var(--type);font-variant-numeric:tabular-nums}
  .mt-row input,.mt-row select,.mt-row .mt-seg{grid-column:1/-1}
  .mt select{all:unset;-webkit-appearance:none;appearance:none;display:block;box-sizing:border-box;width:100%;min-width:0;height:34px;padding:0 10px;text-align:left;white-space:nowrap;font:inherit;line-height:32px;margin-top:6px;border:1px solid var(--line);border-radius:7px;color:var(--type);cursor:pointer;background:rgba(243,236,223,.04)}
  .mt select option{background:#1a1918;color:#f3ecdf}
  .mt-seg{display:grid;grid-template-columns:1fr 1fr;gap:6px;margin-top:6px}
  .mt .mt-pill{height:34px;min-height:34px;border:1px solid var(--line);font:inherit;letter-spacing:.04em;padding:0 10px}
  .mt .mt-pill[aria-pressed=true]{border-color:var(--gold);color:var(--gold)}
  .mt-head{display:flex;justify-content:space-between;align-items:center;margin:-6px -8px -8px 0;color:var(--dim);letter-spacing:.12em;text-transform:uppercase;font-size:10px}
  .mt .mt-panel>*{flex:0 0 auto}
  .mt-row label{cursor:pointer}
  .mt-pick{grid-column:1/-1;display:grid;grid-template-columns:36px minmax(0,1fr) 36px;gap:6px;margin-top:6px}
  .mt .mt-pick select{grid-column:auto;margin-top:0;height:36px;line-height:34px;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;transition:color .2s,border-color .2s}
  .mt .mt-pick:not(.mt-off) select{border-color:rgba(201,164,92,.55)}
  .mt .mt-pick.mt-off select{color:var(--dim)}
  .mt .mt-step{min-width:36px;width:36px;height:36px;border:1px solid var(--line);border-radius:7px;color:var(--dim)}
  .mt .mt-step:hover{color:var(--gold);border-color:var(--gold)}
  .mt .mt-step:active{background:rgba(243,236,223,.08)}
  .mt .mt-step svg{width:16px;height:16px}
  @media (max-width:520px){.mt-time .mt-of{display:none}.mt-bar{gap:2px}}
  .mt-bar,.mt-panel{z-index:3}
  .mt .mt-text{flex:0 1 auto;min-width:0;overflow:hidden;height:36px;padding:0 12px;border:1px solid var(--line);border-radius:999px;font:inherit;letter-spacing:.04em;white-space:nowrap}
  .mt .mt-text[aria-pressed=true]{border-color:var(--gold);color:var(--gold)}
  .mt .mt-go,.mt .mt-go:hover{background:var(--gold);border-color:var(--gold);color:#1a1918}
  .mt-gap{flex:1;min-width:0;display:none}
  .mt-bar{box-sizing:border-box;max-width:100vw}
  .mt-bar>button:not(.mt-text){flex:none}
  .mt-bar [data-a=go],.mt-bar [data-a=swirl],.mt-drawing .mt-bar [data-a=draw]{display:none}
  .mt-drawing .mt-bar [data-a=go],.mt-drawing.mt-bare .mt-bar [data-a=swirl]{display:inline-grid}
  @media (max-width:380px){.mt .mt-text{padding:0 9px;letter-spacing:.02em}.mt-bar .mt-time{padding:0 3px}.mt-drawing .mt-bar{gap:4px}
    body.mt-drawing .lp-bar{flex-wrap:wrap;justify-content:center;row-gap:4px;max-height:calc(100dvh - 76px - env(safe-area-inset-bottom));overflow:hidden}}
  .mt-drawing .mt-gap{display:block}
  .mt-drawing .mt-bar [data-a=replay],.mt-drawing .mt-bar [data-a=play],.mt-drawing .mt-bar .mt-scrub,.mt-drawing .mt-bar .mt-time{display:none}
  .mt-drawing .mt-bar{gap:6px}
  .mt-sr{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}
  body.mt-drawing:not(.mt-hid) canvas{cursor:crosshair}
  body canvas.lp-ink{position:fixed;top:0;left:0;right:auto;bottom:auto;margin:0;max-width:none;max-height:none;transform:none;pointer-events:none;z-index:1}
  body.mt-drawing .lp-bar{top:max(10px,env(safe-area-inset-top));bottom:auto;box-sizing:border-box;max-width:calc(100vw - 16px)}
  body.mt-drawing .lp-bar button{flex:none}
  body.mt-drawing .lp-hint{flex:0 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis}
  body.mt-hid .lp-bar{opacity:0;pointer-events:none}`;
  document.head.appendChild(Object.assign(document.createElement('style'), { textContent: css }));
  const icon = (d) => `<svg viewBox="0 0 20 20" aria-hidden="true">${d}</svg>`;
  const I = {
    replay: icon('<path d="M4.2 10a5.8 5.8 0 1 0 1.9-4.3"/><path d="M3.6 3.4v3h3"/>'),
    play: icon('<path d="M7 4.6v10.8l8.4-5.4z"/>'),
    pause: icon('<path d="M7 4.8v10.4M13 4.8v10.4"/>'),
    set: icon('<path d="M3 6h8M15 6h2M3 14h2M9 14h8"/><circle cx="13" cy="6" r="1.9"/><circle cx="7" cy="14" r="1.9"/>'),
    close: icon('<path d="M5.5 5.5l9 9M14.5 5.5l-9 9"/>'),
    prev: icon('<path d="M12 5l-5 5 5 5"/>'),
    next: icon('<path d="M8 5l5 5-5 5"/>'),
  };
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const filterOptions = FILTER_GROUPS.map((g) => `<optgroup label="${esc(g.label)}">${
    g.keys.map((k) => `<option value="${esc(k)}">${esc(FILTERS[k].label)}</option>`).join('')}</optgroup>`).join('');
  const root = document.createElement('div');
  root.className = 'mt';
  root.innerHTML = `
  <div class="mt-panel" role="dialog" aria-label="Settings">
    <div class="mt-head"><span>Settings</span><button data-a="close" aria-label="Close settings">${I.close}</button></div>
    <div class="mt-row" role="group" aria-label="Brushwork filter">
      <label for="mt-filter">Brushwork filter</label><output data-o="filter" for="mt-filter"></output>
      <div class="mt-pick" data-o="pick">
        <button class="mt-step" data-a="prev" aria-label="Previous filter ([)" title="Previous filter ([)">${I.prev}</button>
        <select id="mt-filter" data-a="filter" title="Brushwork filter: [ and ] step through">${filterOptions}</select>
        <button class="mt-step" data-a="next" aria-label="Next filter (])" title="Next filter (])">${I.next}</button>
      </div>
      <div class="mt-seg" role="group" aria-label="Look"><button class="mt-pill" data-a="paint" title="Filtered brush (B)">Brush</button><button class="mt-pill" data-a="dots" title="Unfiltered dots (B)">Dots</button></div>
    </div>
    <label class="mt-row"><span>Route</span><select data-a="route">${Object.entries(ROUTES).map(([k, r]) => `<option value="${k}">${r.label}</option>`).join('')}</select></label>
    <label class="mt-row"><span>Pull</span><output data-o="pull"></output><input data-a="pull" type="range" min="0" max="2" step="0.01"></label>
    <label class="mt-row"><span>Spin</span><output data-o="spin"></output><input data-a="spin" type="range" min="-2" max="2" step="0.01"></label>
    <button class="mt-pill" data-a="compare" aria-pressed="false" title="Hold (A)">Hold to compare</button>
    <label class="mt-row" title="F: original 28%"><span>Flight fade</span><output data-o="fade"></output><input data-a="fade" type="range" min="0" max="100" step="1"></label>
    <label class="mt-row"><span>Speed</span><output data-o="speed"></output><input data-a="speed" type="range" min="0.35" max="1.5" step="0.01"></label>
  </div>
  <div class="mt-bar">
    <button data-a="replay" aria-label="Replay (R)">${I.replay}</button>
    <button data-a="play" aria-label="Play or pause (Space)"></button>
    <input class="mt-scrub" data-a="scrub" type="range" min="0" max="${DURATION}" step="0.01" value="0" aria-label="Time">
    <span class="mt-time"><span data-o="time"></span><span class="mt-of"> / ${clockOf(DURATION)}</span></span>
    <span class="mt-gap"></span>
    <button class="mt-text" data-a="draw" aria-pressed="false" title="Draw wind on the maple (D)">Draw wind</button>
    <button class="mt-text" data-a="swirl" title="Add a swirl of wind to begin with">Try a swirl</button>
    <button class="mt-text mt-go" data-a="go" title="Play on to the galaxy, keeping your wind">To galaxy →</button>
    <button class="mt-set" data-a="set" aria-label="Settings">${I.set}</button>
    <span class="mt-sr" role="status" aria-live="polite" data-o="status"></span>
  </div>`;
  document.body.appendChild(root);
  const el = (a) => root.querySelector(`[data-a="${a}"]`), out = (o) => root.querySelector(`[data-o="${o}"]`);
  const body = document.body.classList;
  function clockOf(s) { const w = Math.floor(s + 1e-6); return Math.floor(w / 60) + ':' + String(w % 60).padStart(2, '0'); }

  // (a replay or a scrub is of the time alone: the gesture clock begins again with it)
  const replay = () => { seek(0); drawing.offset = 0; timeless(); lastT = null; state.playing = true; };
  const toggle = () => {
    if (!state.playing && state.time >= DURATION) return replay();
    state.playing = !state.playing;
    state.dirty = true;
  };
  const setOpen = (on) => { body.toggle('mt-open', on); reguide(); };
  let shown = null, shownDrawing = null;
  const sync = () => {
    const playing = state.playing;
    if (!playing || drawing.on) body.remove('mt-idle');
    bare();
    if (playing !== shown) {
      shown = playing; el('play').innerHTML = playing ? I.pause : I.play;
      if (drawing.control) drawing.control.refresh();
    }
    if (drawing.on !== shownDrawing) {
      const first = shownDrawing === null, b = el('draw');
      shownDrawing = drawing.on;
      b.textContent = drawing.on ? 'Exit drawing' : 'Draw wind';
      b.title = drawing.on ? 'Leave drawing and play on (D)' : 'Draw wind on the maple (D)';
      b.setAttribute('aria-pressed', String(drawing.on));
      if (!first) out('status').textContent = drawing.on ? 'Drawing wind: draw on the maple. Circle to swirl.' : 'Drawing off. Playing on with your wind.';
    }
    const scrub = el('scrub');
    if (document.activeElement !== scrub || playing) scrub.value = state.time;
    scrub.style.setProperty('--p', (state.time / DURATION) * 100 + '%');
    out('time').textContent = clockOf(state.time);
    const wind = state.route === 'wind';
    el('route').value = state.route;
    for (const a of ['pull', 'spin', 'compare', 'fade']) el(a).disabled = wind;
    const fade = Math.round(fadeNow() * 100);
    el('fade').value = fade; out('fade').textContent = wind ? '–' : fade + '%';
    el('pull').value = state.pull; out('pull').textContent = wind ? '–' : state.pull.toFixed(2);
    el('spin').value = state.spin; out('spin').textContent = wind ? '–' : (state.spin > 0 ? '+' : '') + state.spin.toFixed(2);
    el('speed').value = state.speed; out('speed').textContent = state.speed.toFixed(2) + '×';
    el('compare').setAttribute('aria-pressed', String(state.comparing));
    el('paint').setAttribute('aria-pressed', String(state.look === 'paint'));
    el('dots').setAttribute('aria-pressed', String(state.look === 'dots'));
    const dots = state.look === 'dots', pick = el('filter');
    if (pick.value !== state.filter) pick.value = state.filter;
    out('pick').classList.toggle('mt-off', dots);
    out('filter').textContent = dots ? 'Dots' : (FILTER_KEYS.indexOf(state.filter) + 1) + ' / ' + FILTER_KEYS.length;
  };

  // autohide: the bar goes after a quiet while of playing; the panel stays until it is closed
  let quiet = 0;
  const wake = () => {
    body.remove('mt-idle');
    clearTimeout(quiet);
    quiet = setTimeout(() => {
      if (state.playing && !drawing.on && !body.contains('mt-open') && !root.querySelector('.mt-bar:hover')) body.add('mt-idle');
      else wake();
    }, 2800);
  };
  for (const type of ['pointermove', 'pointerdown', 'keydown', 'focusin']) addEventListener(type, wake, { passive: true });
  wake();

  el('replay').onclick = replay;
  el('play').onclick = toggle;
  el('set').onclick = () => setOpen();
  el('close').onclick = () => setOpen(false);
  // (pressed by a pointer, the focus is let go so Space stays pause; by the keyboard, it stays on Draw wind)
  el('draw').onclick = (e) => { setDrawing(!drawing.on); if (e.detail) e.currentTarget.blur(); };
  // (only while nothing is drawn: a drawn path is never replaced. Playback goes on as it was)
  el('swirl').onclick = (e) => {
    if (drawing.on && wind.length === 0) {
      setStrokes([{ points: Array.from({ length: 48 }, (_, i) => { const a = i * 2 * Math.PI / 47; return [.803 + .077 * Math.cos(a), .357 + .103 * Math.sin(a)]; }), loop: true }], { drawn: true });
    }
    e.currentTarget.blur();
  };
  el('go').onclick = (e) => { toGalaxy(); if (e.detail) e.currentTarget.blur(); else el('draw').focus({ preventScroll: true }); };
  el('scrub').oninput = (e) => { state.playing = false; drawing.offset = 0; timeless(); seek(e.target.value); sync(); };
  el('route').onchange = (e) => { setRoute(e.target.value); e.target.blur(); };
  el('pull').oninput = (e) => setForces(e.target.value, state.spin);
  el('spin').oninput = (e) => setForces(state.pull, e.target.value);
  el('fade').oninput = (e) => setFade(num(e.target.value, 96) / 100);
  el('speed').oninput = (e) => { state.speed = clamp(num(e.target.value, 1), 0.35, 1.5); sync(); };
  el('filter').onchange = (e) => { setFilter(e.target.value); e.target.blur(); };
  el('prev').onclick = () => stepFilter(-1);
  el('next').onclick = () => stepFilter(1);
  el('paint').onclick = () => setLook('paint');
  el('dots').onclick = () => setLook('dots');
  const hold = el('compare');
  hold.onpointerdown = (e) => { e.preventDefault(); if (!hold.disabled) compare(true); };
  addEventListener('resize', reguide);
  for (const type of ['pointerup', 'pointercancel', 'pointerleave']) hold.addEventListener(type, () => compare(false));
  hold.oncontextmenu = (e) => e.preventDefault();
  addEventListener('blur', () => compare(false));

  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tag = e.target && e.target.tagName, k = e.key.toLowerCase();
    if (e.code === 'Space') {
      if (tag === 'BUTTON' || tag === 'SELECT') return;
      e.preventDefault(); toggle();
    } else if (k === '[' || k === ']') { e.preventDefault(); stepFilter(k === '[' ? -1 : 1); }
    else if (tag === 'SELECT') return;
    else if (k === 'r') replay();
    else if (k === 'b') setLook(state.look === 'paint' ? 'dots' : 'paint');
    else if (k === 'a') { if (!e.repeat && state.route !== 'wind') compare(true); }
    else if (k === 'f') { if (!e.repeat && state.route !== 'wind') toggleOriginal(); }
    else if (k === 'h') { body.toggle('mt-hid'); reguide(); }
    else if (k === 'd') { if (!e.repeat) setDrawing(!drawing.on); }
    else if (k === 'escape') setOpen(false);
    else return;
    sync();
  });
  addEventListener('keyup', (e) => { if (e.key.toLowerCase() === 'a') compare(false); });

  sync();
  return { sync };
}
