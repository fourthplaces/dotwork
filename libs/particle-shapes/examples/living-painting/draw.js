// Draw-a-current control for the living-painting viewer: Pointer Events (mouse, pen, touch) over
// the painting canvas, a transient warm overlay of the stroke being drawn (with an arrowhead for its
// direction, fading after release), and a small ink toolbar. No dependencies, no external assets.
//
// Strokes are { points: [[x, y], ...], loop } with x, y normalized to the canvas, top-left 0..1.
// loop is true for a near-closed stroke (either direction) that encloses enough area.
// The pure helpers (strokeLoop, simplifyStroke, cleanStrokes) need no DOM.

export const MAX_STROKES = 8;
export const MAX_POINTS = 96;

const clamp01 = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
const copy = (s) => ({ points: s.points.map((p) => p.slice()), loop: s.loop });

/** true when a stroke is a near-circle: its end returns near its start and it encloses real area.
 * `aspect` is the canvas width / height, so a circle on screen reads as a circle. */
export function strokeLoop(points, aspect = 1) {
  if (!Array.isArray(points) || points.length < 8) return false;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, len = 0, area = 0;
  for (let i = 0; i < points.length; i++) {
    const x = points[i][0] * aspect, y = points[i][1];
    if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    if (i) {
      const px = points[i - 1][0] * aspect, py = points[i - 1][1];
      len += Math.hypot(x - px, y - py);
      area += px * y - x * py;
    }
  }
  const w = x1 - x0, h = y1 - y0, span = Math.max(w, h);
  if (!(span > 0.04)) return false; // too small to mean anything
  const a = points[0], b = points[points.length - 1];
  const gap = Math.hypot((a[0] - b[0]) * aspect, a[1] - b[1]);
  area = Math.abs(area + (b[0] * aspect) * a[1] - (a[0] * aspect) * b[1]) / 2; // closed shoelace
  return gap <= 0.25 * span && Math.min(w, h) >= 0.35 * span && len >= 2.2 * span && area >= 0.3 * w * h;
}

/** at most `max` points, evenly spaced by arc length, endpoints kept; coordinates clamped 0..1 */
export function simplifyStroke(points, max = MAX_POINTS) {
  const pts = [];
  for (const p of Array.isArray(points) ? points : []) {
    const x = Number(p?.[0]), y = Number(p?.[1]);
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    const q = [clamp01(x), clamp01(y)], l = pts[pts.length - 1];
    if (!l || l[0] !== q[0] || l[1] !== q[1]) pts.push(q);
  }
  const n = Math.max(2, Math.floor(max));
  if (pts.length <= n) return pts;
  const acc = [0];
  for (let i = 1; i < pts.length; i++) acc.push(acc[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const total = acc[acc.length - 1], outPts = [];
  for (let k = 0, i = 1; k < n; k++) {
    const d = (total * k) / (n - 1);
    while (i < pts.length - 1 && acc[i] < d) i++;
    const s = acc[i] - acc[i - 1] ? (d - acc[i - 1]) / (acc[i] - acc[i - 1]) : 0, a = pts[i - 1], b = pts[i];
    outPts.push(k === n - 1 ? pts[pts.length - 1].slice() : [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
  }
  return outPts;
}

/** sanitize strokes from anywhere (study.setStrokes, direction JSON): the latest MAX_STROKES valid
 * strokes, <= MAX_POINTS points each; a boolean loop is kept, otherwise it is detected */
export function cleanStrokes(strokes, aspect = 1) {
  const out = [];
  for (const s of Array.isArray(strokes) ? strokes : []) {
    const points = simplifyStroke(Array.isArray(s) ? s : s?.points);
    if (points.length < 2) continue;
    out.push({ points, loop: typeof s?.loop === 'boolean' ? s.loop : strokeLoop(points, aspect) });
  }
  return out.slice(-MAX_STROKES);
}

const ICON = {
  paths: '<path d="M2 12.5c2.5-6 5.5 1 8.5-6.5"/><path d="M8.4 5.6 10.5 6l.6-2"/>',
  undo: '<path d="M5 3.5 2.5 6 5 8.5"/><path d="M2.5 6H10a3.25 3.25 0 0 1 0 6.5H7"/>',
  clear: '<path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>',
  pause: '<path d="M6 4v8M10 4v8"/>',
  play: '<path d="M5.5 3.8v8.4L12 8z"/>',
  save: '<path d="M8 2.5v8M4.8 7.4 8 10.6l3.2-3.2M3 13.5h10"/>',
};
const svg = (d) => `<svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
const CSS = `.lp-ink{position:fixed;inset:0;pointer-events:none;z-index:1}
.lp-bar{position:fixed;left:50%;bottom:max(12px,env(safe-area-inset-bottom));transform:translateX(-50%);z-index:2;display:flex;align-items:center;gap:1px;padding:3px 5px;border-radius:999px;background:rgba(16,12,10,.55);border:1px solid rgba(255,236,204,.1);-webkit-backdrop-filter:blur(8px);backdrop-filter:blur(8px);color:#f2e8d5;font:500 11px/1 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;letter-spacing:.03em;user-select:none;-webkit-user-select:none;opacity:.78;transition:opacity .25s}
.lp-bar:hover,.lp-bar:focus-within{opacity:1}
.lp-bar button{all:unset;box-sizing:border-box;display:grid;place-items:center;width:28px;height:28px;border-radius:50%;color:inherit;cursor:pointer;transition:background .15s,color .15s}
.lp-bar button:hover{background:rgba(255,236,204,.1)}
.lp-bar button:focus-visible{outline:1px solid rgba(255,206,140,.75)}
.lp-bar button[aria-pressed="true"]{color:#ffc978}
.lp-bar button:disabled{opacity:.32;cursor:default;background:none}
.lp-hint{padding:0 8px 0 9px;white-space:nowrap;color:rgba(242,232,213,.82)}
.lp-hint[hidden]{display:none}
.lp-sep{width:1px;height:13px;margin:0 3px;background:rgba(255,236,204,.16)}
@media (pointer:coarse){.lp-bar button{width:36px;height:36px}}
@media (max-width:420px){.lp-hint{font-size:10px;padding:0 5px}}`;

const INK = [255, 214, 150]; // warm ivory-gold
const FADE = 1.4; // s after release
const MOVE = 6; // css px before a press counts as drawing (a plain tap still replays)

/**
 * Mount the control over `canvas`. options:
 *   strokes   initial strokes (normalized), aspect (canvas width / height, default from canvas)
 *   onChange(strokes, { drawn })   called after a stroke is drawn, undone or cleared
 *   onPause()  toggle pause;  isPaused() -> bool (for the pause icon)
 * Returns { strokes, setStrokes(strokes), refresh(), destroy() }.
 */
export function drawControl(canvas, options = {}) {
  const aspect = Number(options.aspect) || (canvas.width && canvas.height ? canvas.width / canvas.height : 4 / 3);
  let strokes = cleanStrokes(options.strokes, aspect);
  let guides = false;
  const onChange = typeof options.onChange === 'function' ? options.onChange : () => {};
  const isPaused = typeof options.isPaused === 'function' ? options.isPaused : () => false;

  const style = document.createElement('style');
  style.textContent = CSS;
  document.head.appendChild(style);
  const ink = document.createElement('canvas');
  ink.className = 'lp-ink';
  document.body.appendChild(ink);
  const ctx = ink.getContext('2d');

  // ---- toolbar -----------------------------------------------------------------------------
  const bar = document.createElement('div');
  bar.className = 'lp-bar';
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', 'Currents');
  const hint = document.createElement('span');
  hint.className = 'lp-hint';
  hint.textContent = 'Draw a current · Circle to swirl';
  hint.hidden = strokes.length > 0;
  const sep = document.createElement('span');
  sep.className = 'lp-sep';
  sep.hidden = hint.hidden;
  const button = (icon, label, run) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.innerHTML = svg(ICON[icon]);
    b.title = label;
    b.setAttribute('aria-label', label);
    b.addEventListener('pointerdown', (e) => e.preventDefault()); // keep focus off (Space stays pause)
    b.addEventListener('click', (e) => { e.stopPropagation(); run(); });
    bar.appendChild(b);
    return b;
  };
  bar.append(hint, sep);
  const bPaths = button('paths', 'Show paths (G)', () => setGuides(!guides));
  const bUndo = button('undo', 'Undo (Z)', () => undo());
  const bClear = button('clear', 'Clear (X)', () => clear());
  const bPause = button('pause', 'Pause (Space)', () => { options.onPause?.(); refresh(); });
  const bSave = button('save', 'Download strokes JSON', () => save());
  document.body.appendChild(bar);

  function refresh() {
    bPaths.setAttribute('aria-pressed', String(guides));
    bPaths.title = `${guides ? 'Hide' : 'Show'} paths (G)`;
    bUndo.disabled = bClear.disabled = bSave.disabled = strokes.length === 0;
    const p = isPaused();
    bPause.innerHTML = svg(p ? ICON.play : ICON.pause);
    bPause.title = p ? 'Play (Space)' : 'Pause (Space)';
    bPause.setAttribute('aria-label', bPause.title);
    if (strokes.length) hint.hidden = sep.hidden = true;
    schedule();
  }
  const commit = (next, drawn) => { strokes = next; refresh(); onChange(strokes.map(copy), { drawn }); };
  const undo = () => { if (strokes.length) commit(strokes.slice(0, -1), false); };
  const clear = () => { if (strokes.length) commit([], false); };
  const setGuides = (on) => { guides = !!on; refresh(); };
  function save() {
    if (!strokes.length) return;
    const blob = new Blob([JSON.stringify({ strokes }, null, 1)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = 'living-painting-strokes.json';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  // ---- pointer drawing ----------------------------------------------------------------------
  let live = null; // { id, raw, x0, y0, drawing }
  const fading = []; // { points, born }
  let swallowUntil = 0;
  const norm = (e) => {
    const r = canvas.getBoundingClientRect();
    return [clamp01((e.clientX - r.left) / (r.width || 1)), clamp01((e.clientY - r.top) / (r.height || 1))];
  };
  const add = (e) => {
    const r = canvas.getBoundingClientRect(), minD = 1.5 / Math.max(1, r.width);
    for (const ev of e.getCoalescedEvents?.() ?? [e]) {
      const p = norm(ev), l = live.raw[live.raw.length - 1];
      if (Math.hypot((p[0] - l[0]) * aspect, p[1] - l[1]) >= minD * aspect && live.raw.length < 4000) live.raw.push(p);
    }
    if (!live.drawing && Math.hypot(e.clientX - live.x0, e.clientY - live.y0) >= MOVE) {
      live.drawing = true;
      hint.hidden = sep.hidden = true;
    }
  };
  const end = (e, keep) => {
    if (!live || e.pointerId !== live.id) return;
    const s = live;
    live = null;
    try { canvas.releasePointerCapture(s.id); } catch { /* already released */ }
    if (!s.drawing) { schedule(); return; } // a plain tap: let the click through
    swallowUntil = performance.now() + 600; // the click after a stroke must not replay
    if (!keep) { schedule(); return; }
    const points = simplifyStroke(s.raw);
    if (points.length < 2) { schedule(); return; }
    const stroke = { points, loop: strokeLoop(points, aspect) };
    fading.push({ points, born: performance.now() });
    commit([...strokes, stroke].slice(-MAX_STROKES), true);
  };
  const down = (e) => {
    if (live || !e.isPrimary || (e.pointerType === 'mouse' && e.button !== 0)) return;
    live = { id: e.pointerId, raw: [norm(e)], x0: e.clientX, y0: e.clientY, drawing: false };
    try { canvas.setPointerCapture(e.pointerId); } catch { /* not capturable */ }
  };
  const move = (e) => { if (live && e.pointerId === live.id) { add(e); schedule(); } };
  const up = (e) => { if (live && e.pointerId === live.id) { add(e); end(e, true); } };
  const cancel = (e) => end(e, false);
  const swallow = (e) => { if (performance.now() < swallowUntil) { swallowUntil = 0; e.stopImmediatePropagation(); e.preventDefault(); } };
  canvas.addEventListener('pointerdown', down);
  canvas.addEventListener('pointermove', move);
  canvas.addEventListener('pointerup', up);
  canvas.addEventListener('pointercancel', cancel);
  canvas.addEventListener('lostpointercapture', cancel);
  canvas.addEventListener('click', swallow, true);

  const keydown = (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target?.tagName ?? '')) return;
    const k = e.key.toLowerCase();
    if (k === 'g') setGuides(!guides);
    else if (k === 'z') undo();
    else if (k === 'x') clear();
    else if (e.key === 'Escape' && live) { swallowUntil = performance.now() + 600; live = null; schedule(); }
  };
  addEventListener('keydown', keydown);

  // ---- the overlay: live stroke + arrowhead, fading after release, optional faint guides -------
  let dpr = 1;
  const size = () => {
    dpr = Math.min(2, devicePixelRatio || 1);
    ink.width = Math.round(innerWidth * dpr); ink.height = Math.round(innerHeight * dpr);
    ink.style.width = `${innerWidth}px`; ink.style.height = `${innerHeight}px`;
    schedule();
  };
  const trace = (pts, alpha, width, dashed) => {
    if (pts.length < 2 || alpha <= 0.01) return;
    const r = canvas.getBoundingClientRect();
    const P = pts.map(([x, y]) => [(r.left + x * r.width) * dpr, (r.top + y * r.height) * dpr]);
    ctx.save();
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    ctx.strokeStyle = `rgba(${INK[0]},${INK[1]},${INK[2]},${alpha})`;
    ctx.lineWidth = width * dpr;
    ctx.shadowColor = `rgba(255,160,70,${0.55 * alpha})`;
    ctx.shadowBlur = 6 * dpr;
    ctx.setLineDash(dashed ? [3 * dpr, 5 * dpr] : []);
    ctx.beginPath();
    ctx.moveTo(P[0][0], P[0][1]);
    for (let i = 1; i < P.length - 1; i++) {
      ctx.quadraticCurveTo(P[i][0], P[i][1], (P[i][0] + P[i + 1][0]) / 2, (P[i][1] + P[i + 1][1]) / 2);
    }
    ctx.lineTo(P[P.length - 1][0], P[P.length - 1][1]);
    ctx.stroke();
    // arrowhead: the heading over the last ~12 px
    const [ex, ey] = P[P.length - 1];
    let k = P.length - 2;
    while (k > 0 && Math.hypot(ex - P[k][0], ey - P[k][1]) < 12 * dpr) k--;
    const a = Math.atan2(ey - P[k][1], ex - P[k][0]), L = 8 * dpr;
    if (Math.hypot(ex - P[k][0], ey - P[k][1]) > 2 * dpr) {
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(ex - L * Math.cos(a - 0.45), ey - L * Math.sin(a - 0.45));
      ctx.lineTo(ex, ey);
      ctx.lineTo(ex - L * Math.cos(a + 0.45), ey - L * Math.sin(a + 0.45));
      ctx.stroke();
    }
    ctx.restore();
  };
  let queued = false;
  function schedule() { if (!queued) { queued = true; requestAnimationFrame(paint); } }
  function paint() {
    queued = false;
    ctx.clearRect(0, 0, ink.width, ink.height);
    if (guides) for (const s of strokes) trace(s.points, 0.45, 1, true);
    const now = performance.now();
    for (let i = fading.length - 1; i >= 0; i--) {
      const u = (now - fading[i].born) / 1000 / FADE;
      if (u >= 1) { fading.splice(i, 1); continue; }
      trace(fading[i].points, 0.95 * (1 - u) * (1 - u), 1.6, false);
    }
    if (live?.drawing) trace(live.raw, 0.95, 1.6, false);
    if (fading.length) schedule();
  }
  addEventListener('resize', size);
  size();
  refresh();

  return {
    get strokes() { return strokes.map(copy); },
    /** replace the strokes (already-clean strokes are kept as they are); no onChange */
    setStrokes(next) { strokes = cleanStrokes(next, aspect); refresh(); return strokes.map(copy); },
    refresh,
    destroy() {
      for (const [k, f] of [['pointerdown', down], ['pointermove', move], ['pointerup', up], ['pointercancel', cancel], ['lostpointercapture', cancel]]) canvas.removeEventListener(k, f);
      canvas.removeEventListener('click', swallow, true);
      removeEventListener('keydown', keydown);
      removeEventListener('resize', size);
      ink.remove(); bar.remove(); style.remove();
    },
  };
}
