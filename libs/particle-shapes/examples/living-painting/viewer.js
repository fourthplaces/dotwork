// Offline WebGL2 living-painting viewer: book.json (+ direction) -> interpret() -> strokePainter.
// Query: ?mix=0..1 ?scale=N ?wind=N (override direction only when present), ?solo=t|c|l|a,
// ?capture (frozen; window.study.render(seconds) paints an isolated still), ?capture&continuous
// (render() calls at contiguous times, steps <= 0.12 s, keep painter history across the loop;
// study.seek(t) forces a cut), ?camera=0 (camera held still;
// marks are still painted far to near by depth), ?fireflies=0 (no fireflies; full scene only),
// ?waves=0 (the old performance without the slow rolling waves; waves are on by default here),
// ?currents=0 (no currents: the prior mode; currents are on by default here),
// ?look=fine|flowing|impasto|living (paint-studies.js; default: start()'s paintLook, else the oil look below).
// Keys: click replays (and resumes), Space pauses, 1/2 = mix 0/1, T/C/L/A = solo tree/character/
// landscape/all, P = camera moving/still, F = fireflies on/off, W = waves on/off (Waves vs Breeze),
// E = currents on/off. Drawing on the painting (draw.js; not under ?capture) adds a current;
// G = show/hide paths, Z = undo, X = clear.
import * as PS from '../../src/index.js';
import { interpret } from './interpret.js';
import { camera } from './camera.js';
import { withFireflies } from './fireflies.js';
import { drawControl, cleanStrokes } from './draw.js';
import { PAINT_STUDIES } from './paint-studies.js';

// Solo groups over book.layeredManifest.layers. Role first, then id/label words as a fallback.
const TREE_ROLES = new Set(['tree', 'foliage', 'trunk']);
const CHARACTER_ROLES = new Set(['character', 'subject']);
const TREE_WORDS = /\b(tree|oak|canopy|foliage|trunk)\b/i;
const CHARACTER_WORDS = /\b(character|subject|traveler|traveller|person|figure|wanderer|hiker)\b/i;
const layerText = (l) => `${l?.id ?? ''} ${l?.label ?? ''}`.replace(/[_-]+/g, ' ');
const isTree = (l) => TREE_ROLES.has(String(l?.role ?? '').toLowerCase()) || TREE_WORDS.test(layerText(l));
const isCharacter = (l) =>
  !isTree(l) && (CHARACTER_ROLES.has(String(l?.role ?? '').toLowerCase()) || CHARACTER_WORDS.test(layerText(l)));
const SOLO = {
  a: { name: 'all', keep: () => true },
  t: { name: 'tree', keep: isTree },
  c: { name: 'character', keep: isCharacter },
  l: { name: 'landscape', keep: (l) => !isTree(l) && !isCharacter(l) },
};

// Shallow copy of the book with only the solo group's manifest layers; null when none match.
function soloBook(book, key) {
  const layers = book?.layeredManifest?.layers;
  if (key === 'a') return book;
  if (!Array.isArray(layers)) return null;
  const kept = layers.filter(SOLO[key].keep);
  if (kept.length === 0) return null;
  return { ...book, layeredManifest: { ...book.layeredManifest, layers: kept } };
}

export function start(book, direction = {}, paintLook = null) {
  const bw = Number(book?.width) || 0, bh = Number(book?.height) || 0;
  const W = 960;
  const H = bw > 0 && bh > 0 ? Math.max(1, Math.round((W * bh) / bw)) : 720;
  const q = new URLSearchParams(location.search);
  const num = (k) => {
    if (!q.has(k)) return undefined;
    const v = Number(q.get(k));
    return Number.isFinite(v) ? v : undefined;
  };
  const capture = q.has('capture'), continuous = capture && q.has('continuous');
  const over = {};
  for (const k of ['scale', 'wind']) if (num(k) !== undefined) over[k] = num(k);
  let mix = num('mix') ?? (Number.isFinite(direction?.mix) ? direction.mix : 1);
  mix = Math.min(1, Math.max(0, mix));

  const css = document.createElement('style');
  css.textContent = `html,body{margin:0;height:100%;overflow:hidden;background:#000}
canvas.lp-art{position:fixed;left:50%;top:50%;width:${W}px;height:${H}px;transform-origin:50% 50%;cursor:${capture ? 'pointer' : 'crosshair'};touch-action:${capture ? 'manipulation' : 'none'}}`;
  document.head.appendChild(css);
  const canvas = document.createElement('canvas');
  canvas.className = 'lp-art';
  canvas.width = W; canvas.height = H;
  document.body.appendChild(canvas);
  const fit = () => {
    const s = Math.min(innerWidth / W, innerHeight / H);
    canvas.style.transform = `translate(-50%,-50%) scale(${s})`; // layout (clientWidth) stays W
  };
  fit();
  addEventListener('resize', fit);

  const painter = PS.strokePainter(canvas);
  // a valid ?look wins, then the build's PAINT_LOOK default (build.mjs), else the oil look below
  const asked = q.get('look');
  const look = asked !== null && Object.hasOwn(PAINT_STUDIES, asked) ? asked
    : typeof paintLook === 'string' && Object.hasOwn(PAINT_STUDIES, paintLook) ? paintLook : null;
  if (look !== null) {
    painter.wear(PAINT_STUDIES[look]); // opt-in paint study; the default look below is untouched
  } else {
    painter.wear({ ...PS.STYLES['oil painting'], accumulate: 0 });
    painter.set?.('darkFrom', -0.15);
    painter.set?.('darkOver', 1.6);
    painter.set?.('darker', 0.32);
    painter.set?.('smaller', 0);
  }

  // The oil look's painterly pass blends in a share of the previous frame even at accumulate 0, so
  // after a cut it would ghost the old scene. setTransparent(false) keeps the opaque ground while
  // marking the painter fresh and resetting its painterly history (painter.js). Only
  // discontinuities call this, so continuous playback keeps its smoothing.
  let lastT = null;
  const restart = () => { painter.setTransparent(false); lastT = null; };

  let scene = null, cam = null;
  let solo = 'a';
  let moving = q.get('camera') !== '0';
  let fireflies = q.get('fireflies') !== '0';
  let waves = q.has('waves') ? q.get('waves') !== '0' : direction?.waves !== false;
  let currents = q.has('currents') ? q.get('currents') !== '0' : direction?.currents !== false;
  // drawn currents (normalized, top-left 0..1): kept across every rebuild, solo and toggle
  let strokes = cleanStrokes(direction?.strokes, W / H);
  const build = () => {
    restart(); // new mix or solo group is a different scene: drop the old one's history
    const sz = PS.sizedTo(canvas);
    const opts = {
      ...direction, ...over, mix, waves, currents, strokes,
      frameWidth: sz.w / sz.unit, frameHeight: sz.h / sz.unit,
    };
    scene = interpret(soloBook(book, solo) ?? book, opts);
    // fireflies join the full scene only (solo views stay isolated), before the camera depth sorts
    if (fireflies && solo === 'a') {
      scene = withFireflies(scene, { mix, frameWidth: opts.frameWidth, frameHeight: opts.frameHeight });
    }
    // one camera per scene; its transform depends only on depth, so solo views match the full one.
    // Its parallax keeps a 12 s period even when the currents' scene runs 60 s (5 camera loops).
    cam = camera({ frameWidth: opts.frameWidth, frameHeight: opts.frameHeight, duration: 12, moving });
  };
  // Switch solo group; unknown keys or groups with no matching layers keep the current view.
  const setSolo = (key) => {
    const k = String(key ?? '').toLowerCase();
    if (!Object.hasOwn(SOLO, k)) { console.warn(`living-painting: unknown solo "${key}" (use t, c, l or a)`); return solo; }
    if (k !== 'a' && !soloBook(book, k)) {
      console.warn(`living-painting: no ${SOLO[k].name} layers in layeredManifest; staying on ${SOLO[solo].name}`);
      return solo;
    }
    const prev = solo;
    solo = k;
    try { build(); } catch (err) {
      console.warn(`living-painting: solo ${SOLO[k].name} failed to interpret`, err);
      solo = prev;
      build();
    }
    return solo;
  };
  build();
  if (q.has('solo')) setSolo(q.get('solo'));

  const duration = () => Number(scene?.duration) || 12;
  // `seconds` is a continuous (unwrapped, may be negative) timeline; only the scene/shader phase
  // wraps, so the natural loop at `duration` is contiguous motion, never a cut. A backward or
  // > SEEK jump is a discontinuous seek and restarts. Plain ?capture frames are isolated stills.
  const SEEK = 0.12;
  const render = (seconds) => {
    const t = Number(seconds) || 0;
    if ((capture && !continuous) || lastT === null || t < lastT || t - lastT > SEEK) restart();
    lastT = t;
    const d = duration(), p = ((t % d) + d) % d;
    painter.setClock?.(p);
    painter.paint(cam.project(scene.frame(p), p));
    return t;
  };
  const seek = (seconds) => { restart(); return render(seconds); };
  // still and moving are different pictures: a cut (fresh painter history), not motion to smooth
  const setCamera = (on) => { moving = !!on; cam.moving = moving; restart(); return moving; };
  const setMix = (m) => { mix = Math.min(1, Math.max(0, Number(m) || 0)); build(); return mix; };
  const setFireflies = (on) => { fireflies = !!on; build(); return fireflies; };
  const setWaves = (on) => { waves = !!on; build(); return waves; };
  // live playback hooks (set below unless ?capture): repaint when paused, keep the toolbar in step
  let changed = () => {}, ui = null;
  const setCurrents = (on) => { currents = !!on; build(); changed(); return currents; };
  // replaces every stroke; any strokes turn the currents on (an empty list leaves them as they are)
  const setStrokes = (next) => {
    strokes = cleanStrokes(next, W / H);
    if (strokes.length) currents = true;
    ui?.setStrokes(strokes);
    build();
    changed();
    return strokes.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop }));
  };
  window.study = {
    render, seek, setMix, setSolo, setCamera, setFireflies, setWaves, setCurrents, setStrokes,
    get duration() { return duration(); }, get mix() { return mix; }, get solo() { return solo; },
    get camera() { return moving; }, get fireflies() { return fireflies; }, get waves() { return waves; },
    get currents() { return currents; },
    get strokes() { return strokes.map((s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop })); },
  };

  if (capture) { render(0); return window.study; }

  // Local playback clock: advances by the frame's dt, bounded so a stall or a return from a
  // background tab resumes smoothly (no jump, no cut). Paused, it holds and repaints only on change.
  const MAX_DT = 0.05; // < SEEK
  let clock = 0, prev = null, paused = false, dirty = true;
  const togglePause = () => { paused = !paused; dirty = true; ui?.refresh(); };
  changed = () => { dirty = true; ui?.refresh(); };
  // drawing: mounted before the replay click below, so a finished stroke's click never replays
  ui = drawControl(canvas, {
    strokes, aspect: W / H,
    onChange: (next, { drawn }) => {
      strokes = cleanStrokes(next, W / H);
      if (drawn) currents = true; // every drawn gesture turns the currents on
      build();
      dirty = true;
    },
    onPause: togglePause,
    isPaused: () => paused,
  });
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = prev === null ? 0 : Math.min(Math.max(0, (now - prev) / 1000), MAX_DT);
    prev = now;
    if (paused && !dirty) return;
    if (!paused) clock += dt;
    dirty = false;
    render(clock);
  };
  canvas.addEventListener('click', () => { clock = 0; paused = false; dirty = true; restart(); ui?.refresh(); });
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (e.code === 'Space') {
      e.preventDefault();
      togglePause();
    } else if (key === 'e') {
      setCurrents(!currents);
    } else if (e.key === '1' || e.key === '2') {
      setMix(e.key === '1' ? 0 : 1);
      dirty = true;
    } else if (key === 'p') {
      setCamera(!moving);
      dirty = true;
    } else if (key === 'f') {
      setFireflies(!fireflies);
      dirty = true;
    } else if (key === 'w') {
      setWaves(!waves);
      dirty = true;
    } else if (Object.hasOwn(SOLO, key)) {
      setSolo(key);
      dirty = true;
    }
  });
  requestAnimationFrame(loop);
  return window.study;
}
