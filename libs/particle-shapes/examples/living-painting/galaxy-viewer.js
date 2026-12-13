// Standalone "Tidal" galaxy viewer: the-gull's galaxy arrows -> galaxy.js scene -> strokePainter.
// Query: ?look=brushed|oil|pollen|tide|orchard|moon|drift|fine|flowing|impasto|living|filament (default: start()'s paintLook, else drift), ?size=N (scales wideBy),
// ?capture (no autoplay, no UI; window.study.render(seconds) paints continuously like viewer.js:
// contiguous steps <= 0.12 s keep the painter history, a backward or larger jump is a cut).
// render(seconds) is always in SCENE seconds; speed applies to autoplay only.
// ?tilt=0..80 lays the disc on a fixed plane inclined that many degrees (default 64, camera still);
// ?tilt=original restores the original rocking view.
// Keys: 1..7 = brushed / oil / pollen / tide / orchard / moon / drift, 8 / 9 / 0 / - = the paint studies
// fine / flowing / impasto / living (paint-studies.js, over Drift's particles and trails), Left / Right = previous / next look,
// P = camera moving / still (rebuilds the scene), Space = pause, Up / Down = tilt steeper / flatter
// by 4 degrees. A look may carry its own ground, trailScale (galaxy.js) and role remaps.
// Drawing on the painting (draw.js) adds a current through the galaxy (gestures.js).
// The filament page (build default or first ?look is filament): gravity-guided current, tilt 60,
// speed 0.5, a control strip in the top margin (H hides the controls). The filament look draws each
// stroke as a vibrating thread (bend/filament.js).
import * as PS from '../../src/index.js';
import { galaxy } from './galaxy.js';
import { drawControl, cleanStrokes } from './draw.js';
import { gestureField } from './gestures.js';
import { PAINT_STUDIES, STUDY_SCENE } from './paint-studies.js';
import { makeFilament } from './bend/filament.js';

const GROUND = [8, 14, 26];
const LOOP = { trail: 0, accumulate: 0, twinkle: 0 }; // no history carried between frames: an exact loop
const rgb = (s) => { const n = parseInt(s.slice(1), 16); return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255]; };
const LOOKS = {
  brushed: { base: 'brushed', fat: 1.45, wideBy: 1, big: 1, dab: 0.36, grain: 0.45, longest: 6.2, vivid: 1.04 },
  oil: { base: 'oil painting', wideBy: 1.15, fat: 1.55, big: 1.14, glow: 0.06 },
  // broken pointillist clusters: short bristled dabs, barely trailed
  pollen: { base: 'fine gouache', mark: 'brush', wideBy: 0.84, big: 1.05, fat: 1.1, vary: 0.48, dab: 0.72, dry: 0.45, grain: 0.65,
    bristles: 4, strength: 1.32, vivid: 1.24, longest: 1.65, glow: 0.1, glowWide: 3, ground: [7, 12, 19], trailScale: 0.21, ...LOOP },
  // fine long silk lines along the real curved currents, bright short dabs among them
  tide: { base: 'brushed', wideBy: 0.46, fat: 1.15, big: 1.42, grain: 0.8, dry: 0.9, bristles: 5, vary: 0.72, dab: 0.9, vivid: 1.24,
    longest: 26, strength: 0.94, ground: [4, 13, 26], trailScale: 4.3, ...LOOP },
  // chunky dry impasto: warm vermilion / apricot and cool jade clusters
  orchard: { base: 'impasto', wideBy: 1.42, fat: 2.0, big: 1.18, vary: 0.7, dry: 0.82, bristles: 8, grain: 1, relief: 0.6, paper: 0.16,
    dab: 0.72, strength: 1.07, vivid: 1.04, longest: 5.5, ground: [12, 15, 21], trailScale: 1.54, ...LOOP,
    remap: [['#2f5fd0', '#087774'], ['#5ccfe0', '#5ecda3'], ['#a4e4e6', '#a8e4bd'], ['#d2a44a', '#ef4824'],
      ['#e59c44', '#ff7751'], ['#f1e3bf', '#ffc080'], ['#fbe8c8', '#ffe4aa']] },
  // icy silver grain and cool blue glitter in atmospheric moonlight on ink plum
  moon: { base: 'fine gouache', wideBy: 1.04, vary: 0.64, vivid: 1.25, tone: 0.83, low: [49, 56, 133], high: [190, 239, 255], strength: 1.21,
    glow: 0.39, glowWide: 5, longest: 4.1, ground: [10, 7, 24], trailScale: 0.83, ...LOOP },
  // scattered pollen dots among tide's longer brushed currents (galaxy.js flecks)
  drift: { base: 'brushed', wideBy: 0.92, fat: 1.35, big: 1.22, vary: 0.54, dab: 0.79, dry: 0.8, grain: 0.78, bristles: 6,
    strength: 1.25, vivid: 1.18, longest: 14, glow: 0.07, glowWide: 3, ground: [7, 12, 20], trailScale: 3.6, ...LOOP, flecks: true },
  // the paint studies: worn whole (their own accumulate kept), over Drift's identical scene
  ...Object.fromEntries(Object.entries(PAINT_STUDIES).map(([k, style]) => [k, { style, ...STUDY_SCENE }])),
  // calm luminous oil threads: golden, ultramarine and teal on ink, slight relief
  filament: { base: 'brushed', mark: 'brush', wideBy: 0.8, fat: 1.45, big: 1.1, grain: 0.88, bristles: 8, vary: 0.55, dab: 0.55,
    longest: 22, strength: 1.2, vivid: 1.16, relief: 0.3, paper: 0.1, glow: 0.07, glowWide: 3, ground: [7, 11, 21],
    trailScale: 3.8, ...LOOP, flecks: false,
    remap: [['#2f5fd0', '#2e50d6'], ['#5ccfe0', '#32b7b0'], ['#a4e4e6', '#93dccd'], ['#d2a44a', '#e8b24a'],
      ['#e59c44', '#f2a83f'], ['#f1e3bf', '#f8dfa2']] },
};
const NAMES = Object.keys(LOOKS), DEFAULT_LOOK = 'drift';
const lookOf = (name) => {
  const s = String(name ?? '').trim().toLowerCase();
  if (/^[1-9]$/.test(s) && NAMES[Number(s) - 1]) return NAMES[Number(s) - 1];
  if (s === '0') return 'impasto';
  if (s === '-') return 'living';
  return NAMES.find((k) => s.startsWith(k)) ?? DEFAULT_LOOK; // 'oil painting' -> oil
};

const PANEL_CSS = `.lp-top{position:fixed;left:50%;top:max(8px,env(safe-area-inset-top));transform:translateX(-50%);z-index:2;box-sizing:border-box;width:max-content;max-width:calc(100vw - 16px);display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:4px 14px;padding:5px 14px;border-radius:18px;background:rgba(14,18,30,.82);border:1px solid rgba(255,236,204,.12);color:#f2e8d5;font:500 11px/1 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;letter-spacing:.03em;user-select:none;-webkit-user-select:none}
.lp-top label{display:flex;align-items:center;gap:6px;min-height:26px;white-space:nowrap}
.lp-top select,.lp-top button{font:inherit;color:inherit;background:#161c2e;border:1px solid rgba(255,236,204,.16);border-radius:999px;height:24px;padding:0 9px;cursor:pointer}
.lp-top input[type=range]{width:76px;margin:0;accent-color:#e8b24a;cursor:pointer}
.lp-top output{display:inline-block;min-width:4ch;color:rgba(242,232,213,.7);font-variant-numeric:tabular-nums}
.lp-top button[aria-pressed="true"]{color:#ffc978;border-color:rgba(255,206,140,.6)}
.lp-top :focus-visible{outline:1px solid rgba(255,206,140,.85);outline-offset:2px}
.lp-top :disabled,.lp-top label.lp-off{opacity:.35;cursor:default}
.lp-hint,.lp-hint+.lp-sep{display:none}
body.lp-clean .lp-top,body.lp-clean .lp-bar{display:none}
@media (pointer:coarse){.lp-top label{min-height:36px}.lp-top select,.lp-top button{height:32px}.lp-top input[type=range]{height:32px}}
@media (max-width:420px){.lp-top{gap:2px 10px;padding:4px 10px}.lp-top input[type=range]{width:68px}}`;

export function start(arrows, paintLook = null) {
  const W = 960, H = 720;
  const q = new URLSearchParams(location.search);
  const capture = q.has('capture');
  const size = Number(q.get('size'));
  const sizeBy = q.has('size') && Number.isFinite(size) && size > 0 ? size : 1;
  // ?look wins, then the build's PAINT_LOOK default (build-galaxy.mjs), else drift
  const studyDefault = typeof paintLook === 'string' && (paintLook === 'filament' || Object.hasOwn(PAINT_STUDIES, paintLook))
    ? paintLook : DEFAULT_LOOK;
  const firstLook = lookOf(q.get('look') ?? studyDefault);
  // decided once: it keeps the same motion and controls while switching looks
  const filamentPage = paintLook === 'filament' || firstLook === 'filament';

  const css = document.createElement('style');
  css.textContent = `html,body{margin:0;height:100%;overflow:hidden;background:rgb(${GROUND})}
canvas.lp-art{position:fixed;left:50%;top:50%;width:${W}px;height:${H}px;transform-origin:50% 50%;display:block;cursor:${capture ? 'default' : 'crosshair'};touch-action:${capture ? 'manipulation' : 'none'}}`;
  document.head.appendChild(css);
  const canvas = document.createElement('canvas');
  canvas.className = 'lp-art';
  canvas.width = W; canvas.height = H;
  document.body.appendChild(canvas);
  let panel = null;
  const fit = () => {
    // with the control strip shown, the painting sits between it and the draw toolbar
    let top = 0, bottom = 0;
    if (panel && !document.body.classList.contains('lp-clean')) {
      top = panel.offsetTop + panel.offsetHeight + 6;
      const bar = document.querySelector('.lp-bar');
      bottom = bar ? innerHeight - bar.offsetTop + 6 : 0;
    }
    const room = Math.max(1, innerHeight - top - bottom);
    const s = Math.min(innerWidth / W, room / H);
    canvas.style.top = panel ? `${top + room / 2}px` : '';
    canvas.style.transform = `translate(-50%,-50%) scale(${s})`;
  };
  fit();
  addEventListener('resize', fit);

  const painter = PS.strokePainter(canvas);
  const filament = makeFilament({ period: 24 });
  let lastT = null;
  const restart = () => { painter.setTransparent?.(false); lastT = null; };

  // the look: the real painter wears it (clearing the previous remaps and history), the page takes
  // its ground, and the scene is rebuilt with its trailScale (playhead, tilt, camera, gestures kept)
  let look = DEFAULT_LOOK, trailScale = 1, flecks = false;
  const wearLook = (name) => {
    const k = lookOf(name);
    const { base, style, remap, trailScale: ts = 1, flecks: fl = false, ground: g, ...o } = LOOKS[k];
    const ground = style?.ground ?? g ?? GROUND;
    if (style) painter.wear({ ...style, wideBy: style.wideBy * sizeBy }); // its own accumulate
    else painter.wear({ ...PS.STYLES[base], ...o, wideBy: o.wideBy * sizeBy, ground, accumulate: 0 });
    painter.setRoleRemaps?.((remap ?? []).map(([a, b]) => [rgb(a), rgb(b)]));
    document.documentElement.style.background = document.body.style.background = `rgb(${ground})`;
    look = k; trailScale = ts; flecks = fl;
    return look;
  };
  wearLook(firstLook);

  // tilt: degrees of the fixed inclined plane (default 64, filament page 60), or null for the original view
  const TILT = filamentPage ? 60 : 64;
  const tiltOf = (v, fallback) => {
    if (v === null || v === undefined || String(v).trim().toLowerCase() === 'original') return null;
    const k = typeof v === 'number' ? v : String(v).trim() === '' ? NaN : Number(v);
    return Number.isFinite(k) ? Math.min(80, Math.max(0, k)) : fallback;
  };
  let tilt = q.has('tilt') ? tiltOf(q.get('tilt'), TILT) : TILT;
  let moving = tilt === null, scene = null, P = [];
  let strokes = [], field = null;
  const rebuildField = () => {
    field = strokes.length ? gestureField(P, 1.2, 0.9, strokes, { period: 24 }) : null;
    if (field && !field.strokes) field = null;
  };
  const build = () => {
    const o = tilt === null ? { moving, trailScale, flecks } : { moving, tilt, trailScale, flecks };
    // the filament threads need the gravity frame's keys, whichever page wears them
    if (filamentPage || look === 'filament') o.gravity = true;
    scene = galaxy(arrows, o);
    P = Array.from({ length: scene.n }, () => ({ kind: 'sky_base' }));
    rebuildField();
    restart();
  };
  build();

  // hold: scene seconds the pose (orbit, stars, gestures) is kept at; the threads go on vibrating
  let hold = null, vibration = 1, speed = filamentPage ? 0.5 : 1;
  let clock = 0, dirty = true;
  // filament autoplay: how far the threads' clock runs ahead of the orbit's (grows only while held)
  let lead = 0;
  const duration = () => Number(scene?.duration) || 24;
  const SEEK = 0.12;
  const render = (seconds) => {
    const t = Number(seconds) || 0;
    if (lastT === null || t < lastT || t - lastT > SEEK) restart();
    lastT = t;
    const d = duration(), wrap = (v) => ((v % d) + d) % d;
    const p = wrap(t), pose = hold === null ? p : wrap(hold);
    const own = look === 'filament' ? wrap(t + lead) : p; // lead stays 0 under ?capture
    painter.setClock?.(own);
    const data = scene.frame(pose);
    let out = field ? field(data, pose) : data;
    if (look === 'filament') {
      if (!out.keys) out.keys = data.keys;
      out = filament(out, own, vibration);
    }
    painter.paint(out);
    return t;
  };

  let sync = () => {};
  const num = (v, lo, hi, fallback) => {
    const k = v === null || v === '' ? NaN : Number(v);
    return Number.isFinite(k) ? Math.min(hi, Math.max(lo, k)) : fallback;
  };
  const setHold = (seconds) => {
    const next = seconds === null ? null : num(seconds, -Infinity, Infinity, hold);
    if (next === null && hold !== null && !capture) {
      if (look === 'filament') lead += clock - hold; // the threads carry on from their own phase
      clock = hold; // the orbit resumes where it was held
    }
    hold = next;
    restart(); dirty = true; sync();
    return hold;
  };
  const setVibration = (v) => { vibration = num(v, 0, 2, vibration); dirty = true; sync(); return vibration; };
  const setSpeed = (v) => { speed = num(v, 0.1, 1, speed); sync(); return speed; };
  const setCamera = (on) => { moving = !!on; build(); return moving; };
  let changed = () => {}, ui = null;
  const setLook = (name) => {
    if (hold !== null) setHold(null);
    wearLook(name); build(); dirty = true; sync();
    return look;
  };
  const stepLook = (by) => setLook(NAMES[(NAMES.indexOf(look) + by + NAMES.length) % NAMES.length]);
  const setTilt = (deg) => { tilt = tiltOf(deg, tilt); build(); changed(); return tilt; };
  const setStrokes = (next) => {
    strokes = cleanStrokes(next, W / H);
    ui?.setStrokes(strokes);
    rebuildField(); restart(); changed();
    return strokes.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop }));
  };
  window.study = {
    render, setCamera, setStrokes, setTilt, setHold, setVibration, setSpeed,
    setLook: (s) => { const k = setLook(s); changed(); return k; },
    get duration() { return duration(); }, get look() { return look; }, get looks() { return NAMES.slice(); },
    get trailScale() { return trailScale; }, get camera() { return moving; },
    get tilt() { return tilt; }, get hold() { return hold; }, get vibration() { return vibration; }, get speed() { return speed; },
    get strokes() { return strokes.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop })); },
  };

  if (capture) { render(0); return window.study; }

  // local clock: dt-bounded (< SEEK) so a stall or background tab resumes without a cut
  const MAX_DT = 0.05;
  let prev = null, paused = false, nextTilt = null;
  const togglePause = () => { paused = !paused; dirty = true; ui?.refresh(); };
  changed = () => { dirty = true; ui?.refresh(); sync(); };
  ui = drawControl(canvas, {
    strokes, aspect: W / H,
    onChange: (next) => { strokes = cleanStrokes(next, W / H); rebuildField(); restart(); dirty = true; },
    onPause: togglePause,
    isPaused: () => paused,
  });

  // ---- the filament page's control strip, in the margin above the painting ----------------------
  const makePanel = () => {
    const style = document.createElement('style');
    style.textContent = PANEL_CSS;
    document.head.appendChild(style);
    const el = (tag, props = {}) => Object.assign(document.createElement(tag), props);
    const root = el('div', { className: 'lp-top' });
    root.setAttribute('role', 'group');
    root.setAttribute('aria-label', 'Painting controls (H hides)');
    const row = (text, ...nodes) => {
      const label = el('label');
      label.append(el('span', { textContent: text }), ...nodes);
      root.appendChild(label);
      return label;
    };
    const select = el('select');
    for (const k of NAMES) select.add(new Option(k[0].toUpperCase() + k.slice(1), k));
    select.addEventListener('change', () => { setLook(select.value); changed(); });
    row('Look', select);
    const slider = (text, min, max, step, show, input) => {
      const range = el('input', { type: 'range', min, max, step });
      const value = el('output');
      value.setAttribute('aria-hidden', 'true');
      range.addEventListener('input', () => input(Number(range.value)));
      const label = row(text, range, value);
      return {
        label, range,
        set(v) {
          range.value = v;
          value.textContent = show(v);
          range.setAttribute('aria-valuetext', show(v));
        },
      };
    };
    // a tilt rebuilds the scene: at most once a frame
    const tiltAt = slider('Tilt', 0, 80, 1, (v) => `${Math.round(v)}°`, (v) => { nextTilt = v; tiltAt.set(v); });
    const speedAt = slider('Speed', 0.1, 1, 0.05, (v) => `${v.toFixed(2)}×`, setSpeed);
    const vibrationAt = slider('Vibration', 0, 2, 0.05, (v) => v.toFixed(2), setVibration);
    const holdButton = el('button', { type: 'button', textContent: 'Hold orbit' });
    holdButton.addEventListener('pointerdown', (e) => e.preventDefault()); // keep focus off (Space stays pause)
    holdButton.addEventListener('click', () => setHold(hold === null ? ((clock % duration()) + duration()) % duration() : null));
    root.appendChild(holdButton);
    document.body.appendChild(root);
    sync = () => {
      select.value = look;
      tiltAt.set(tilt ?? TILT);
      speedAt.set(speed);
      vibrationAt.set(vibration);
      const off = look !== 'filament';
      vibrationAt.range.disabled = holdButton.disabled = off;
      vibrationAt.label.classList.toggle('lp-off', off);
      holdButton.setAttribute('aria-pressed', String(hold !== null));
    };
    sync();
    return root;
  };
  if (filamentPage) {
    panel = makePanel();
    fit();
    if (typeof ResizeObserver === 'function') new ResizeObserver(fit).observe(panel);
  }

  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : Math.min(Math.max(0, (now - prev) / 1000), MAX_DT);
    prev = now;
    if (nextTilt !== null) { const v = nextTilt; nextTilt = null; setTilt(v); }
    if (paused && !dirty) return;
    if (!paused) {
      if (hold !== null && look === 'filament') lead += dt * speed; // orbit frozen, threads run
      else clock += dt * speed;
    }
    dirty = false;
    render(clock);
  };
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const tag = e.target?.tagName ?? '';
    if (panel && e.key.toLowerCase() === 'h' && !/^(SELECT|TEXTAREA)$/.test(tag)) {
      if (document.body.classList.toggle('lp-clean')) document.activeElement?.blur?.();
      fit(); dirty = true;
      return;
    }
    if (/^(INPUT|SELECT|TEXTAREA|BUTTON)$/.test(tag)) return; // the focused control has the keys
    if (e.code === 'Space') { e.preventDefault(); togglePause(); }
    else if (/^[0-9-]$/.test(e.key)) { setLook(e.key); dirty = true; }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); stepLook(e.key === 'ArrowRight' ? 1 : -1); dirty = true; }
    else if (e.key.toLowerCase() === 'p') { setCamera(!moving); dirty = true; }
    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault();
      setTilt((tilt ?? TILT) + (e.key === 'ArrowUp' ? 4 : -4)); // up = steeper
    }
  });
  requestAnimationFrame(loop);
  return window.study;
}
