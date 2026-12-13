// The layer editor: the served native book, painted live by the revised Rust engine with WebGPU.
// Edits are previewed with engine overrides and committed as ops on the book (layer-edits.js);
// a commit rebuilds the engine at the same clock. History is kept per exact source in localStorage.
import { instanceLimit } from '/budget.js';
import { createBrushworkSurface } from '/surface.js';
import * as L from '/layer-edits.js';

const W = 960, H = 720, UNIT = Math.min(W, H * 4 / 3); // page units -> canvas px
const BUILD = '/rust-after/';
const WORKS = {
  hillside: { url: '/rust-before/hillside.json', name: 'Hillside' },
  voyage: { url: '/voyage.json', name: 'Voyage', missing: 'Voyage has not been built: dist/brushwork-comparison/voyage.json is absent. Build the Voyage book, then restart serve.mjs.' },
};
const place = L.parseLocation(location.search, WORKS, 'hillside');
const WORK = WORKS[place.work];
const API = ['pickEntity', 'entityBoundsJson', 'setEntityOverride', 'clearAllEntityOverrides'];
const $ = (id) => document.getElementById(id);

let Engine = null, engine = null, surface = null;
let source = null, version = '', book = null, history = L.emptyHistory();
let selection = null, draft = { scale: 1, dx: 0, dy: 0 }, hoverId = null;
let time = 0, playing = !matchMedia('(prefers-reduced-motion: reduce)').matches, last = null, frame = null;
let scene = 0, turn = null; // scene: shown, edited and asked for; turn: the direct change under way (L.startTurn), or null
let budget = 'full', drag = null, bounds = [];
let requested = { count: 0, limit: 0 }, broken = false, savedOk = true;
// transition: query-held config; seed is new per turn from rest, kept for replays and redirects; departure is where
// the leg into the shown scene left from; refused: a style this build's engine does not have (it keeps its previous)
// directApi: the engine turns any pair directly (stepBetween); without it a turn rides the old storyboard
const asked = L.parseTransition(location.search);
let transition = asked.config, seed = L.newSeed(), departure = null, transitionApi = false, directApi = false, refused = null;
// swirl previews by L.swirlKey (runtime form + arrow): live only in the current engine, never in the book
let swirlApi = false;
const swirls = new Map();
const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

const pending = () => selection && !L.isIdentity(draft);
const moving = () => turn !== null;
const authored = () => transition.mode === 'paperclip' && typeof engine?.transitionDuration === 'function';
// seconds for the turn from -> to: the book's own in Paperclip mode, else the manual duration
const legSeconds = (from, to) => L.turnSeconds(transition, from, to,
  { authored: authored() ? (a, b) => engine.transitionDuration(a, b) : null, direct: directApi });
const holds = () => book.scenes[scene].holds;
const say = (text) => { $('notice').textContent = text; };

function fail(message) {
  broken = true;
  $('stage').dataset.state = 'error';
  $('status').textContent = message;
  stop();
}

/* Engine */

function loadEngine() {
  const old = engine;
  engine = null;
  old?.free();
  // room for the two busiest scenes together, as any pair may turn directly, so a change thins nothing
  const count = L.drawCapacity(book);
  const limit = instanceLimit(count, budget === 'export');
  engine = new Engine(JSON.stringify(book), limit);
  requested = { count, limit };
  swirls.clear(); // a new engine starts from the source
  renderSwirls();
  applyTransition();
  applyPreview();
}

// Set once per change (never per frame); an engine without the API keeps its built-in change.
function applyTransition() {
  if (!transitionApi || !engine) return;
  const args = L.engineTransition(transition, seed);
  refused = engine.setTransition(...args) ? null : args[0];
  if (refused) console.warn(`setTransition refused ${refused}`);
}

// What the engine actually drew: under a cap it thins by a whole stride, so often below the limit.
function showMarks(emitted) {
  const { limit } = requested;
  const count = L.markCount(book, scene);
  // mid-change both scenes paint, so the shown scene's count is no total: say only what is live
  const capped = limit < requested.count ? ` (export limit ${limit.toLocaleString()})` : '';
  const text = moving() ? `${emitted.toLocaleString()} marks in motion${capped}`
    : limit < requested.count
    ? `${emitted.toLocaleString()} of ${count.toLocaleString()} marks drawn (export limit ${limit.toLocaleString()})`
    : `${emitted.toLocaleString()} of ${count.toLocaleString()} marks drawn`;
  if ($('marks').textContent !== text) $('marks').textContent = text;
}

function applyPreview() {
  if (!engine) return;
  engine.clearAllEntityOverrides();
  if (pending() && !moving()) for (const o of L.previewOverrides(book, selection, draft))
    engine.setEntityOverride(o.id, o.scale, o.alpha, o.dx, o.dy);
  schedule();
}

function draw(dt) {
  if (!engine || !surface) return;
  try {
    const n = book.scenes.length;
    showMarks(turn && directApi
      ? engine.stepBetween(time, dt, W, H, turn.from, turn.to, turn.at, false)
      : engine.step(time, dt, W, H, undefined, L.storyboardOf(turn ? L.boardOf(turn) : scene, n), false));
    surface.paint(engine.instanceBytes(), engine.paramsF32(), time, dt);
    bounds = JSON.parse(engine.entityBoundsJson());
  } catch (error) {
    console.error(error);
    return fail(`The painting stopped: ${error.message ?? error}`);
  }
  drawOverlay();
}

/* Clock */

function schedule() {
  if (frame === null && engine && surface && !broken && !document.hidden) frame = requestAnimationFrame(tick);
}
function stop() {
  if (frame !== null) cancelAnimationFrame(frame);
  frame = null;
  last = null;
}
function tick(stamp) {
  frame = null;
  let dt = 0;
  const wall = last === null ? 0 : Math.min(Math.max(stamp - last, 0) / 1000, 0.1);
  if (moving()) { // the turn runs on wall time, so it finishes even while motion is paused
    const g = L.advance(turn, wall, legSeconds);
    turn = g.turn;
    if (g.leg) renderTransition(); // steered to an end, now straight on to the asked scene
    else if (!turn) { applyPreview(); render(); }
  }
  if (playing) {
    dt = wall;
    time += dt;
    $('clock').textContent = `${time.toFixed(1)} s`;
  }
  last = playing || moving() ? stamp : null;
  draw(dt);
  if (playing || moving()) schedule();
}

/* Overlay */

function boxOf(ids) {
  const set = new Set(ids);
  let box = null;
  for (const b of bounds) {
    if (!set.has(b.id) || !b.visible) continue;
    box = box
      ? { minX: Math.min(box.minX, b.minX), minY: Math.min(box.minY, b.minY), maxX: Math.max(box.maxX, b.maxX), maxY: Math.max(box.maxY, b.maxY) }
      : { ...b };
  }
  return box;
}

// (SVG elements have no `hidden` property: the attribute is set directly)
function rect(el, box) {
  el.toggleAttribute('hidden', !box);
  if (!box) return;
  const pad = 2;
  el.setAttribute('x', box.minX - pad);
  el.setAttribute('y', box.minY - pad);
  el.setAttribute('width', Math.max(0, box.maxX - box.minX + pad * 2));
  el.setAttribute('height', Math.max(0, box.maxY - box.minY + pad * 2));
}

function drawOverlay() {
  const selected = selection ? boxOf(selection.ids) : null;
  rect($('sel-box'), selected);
  rect($('hover-box'), hoverId && !selection?.ids.includes(hoverId) ? boxOf([hoverId]) : null);
  const pivot = $('pivot');
  const showPivot = Boolean(selected) && (selection.ids.length > 1 || pending());
  pivot.toggleAttribute('hidden', !showPivot);
  if (showPivot) {
    const at = holds()[selection.pivot].at ?? [0, 0];
    pivot.setAttribute('transform', `translate(${W / 2 + (at[0] + draft.dx) * UNIT} ${H / 2 + (at[1] + draft.dy) * UNIT})`);
  }
  $('stage').classList.toggle('previewing', Boolean(pending()));
}

/* Selection and panel */

const label = (id) => id.replace(/[-_]/g, ' ');

function renderLayers() {
  const rows = L.layersOf(book, scene).map((layer) => {
    const li = document.createElement('li');
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.id = layer.id;
    const member = layer.group && layer.group !== layer.id;
    button.className = member ? 'member' : '';
    button.classList.toggle('in-selection', Boolean(selection?.ids.includes(layer.id)));
    button.setAttribute('aria-pressed', String(selection?.id === layer.id));
    const name = document.createElement('span');
    name.textContent = label(layer.id);
    if (layer.of !== layer.id) {
      const alias = document.createElement('span');
      alias.className = 'quiet alias';
      alias.textContent = ` · ${label(layer.of)}`;
      name.append(alias);
    }
    const tag = document.createElement('span');
    tag.className = 'tag quiet';
    tag.textContent = layer.root ? `group of ${L.membersOf(book, layer.id, scene).length}` : member ? `in ${label(layer.group)}` : '';
    button.append(name, tag);
    button.addEventListener('click', () => choose(layer.id, layer.root ? 'group' : 'layer'));
    button.addEventListener('mouseenter', () => { hoverId = layer.id; drawOverlay(); });
    button.addEventListener('mouseleave', () => { hoverId = null; drawOverlay(); });
    li.append(button);
    return li;
  });
  $('layers').replaceChildren(...rows);
}

function renderInspector() {
  $('empty').hidden = Boolean(selection);
  $('edit').hidden = !selection;
  $('sel-name').textContent = selection
    ? selection.scope === 'group' ? `${label(selection.pivot)} group` : label(selection.id)
    : 'Nothing selected';
  if (selection) {
    const groupSize = L.selectionOf(book, selection.id, 'group', scene).ids.length;
    const grouped = groupSize > 1;
    $('scope').hidden = !grouped;
    $('scope-group').textContent = grouped ? `Group (${groupSize})` : 'Group';
    for (const r of document.querySelectorAll('input[name="scope"]')) {
      r.checked = r.value === selection.scope;
      r.disabled = Boolean(pending()) || moving();
    }
    const seen = L.appearances(book, selection.id);
    $('all-row').hidden = seen.length < 2;
    $('all').checked = selection.all;
    $('all').disabled = Boolean(pending()) || moving();
    $('all-label').textContent = `All appearances (${seen.length} scenes)`;
    $('scope-note').textContent = selection.all
      ? `Edits change ${label(selection.id)} in all ${seen.length} scenes, each about its own place and size.`
      : book.scenes.length > 1 ? `Edits change ${label(sceneLabel(scene))} only.` : '';
    $('scale').value = draft.scale;
    $('scale-out').textContent = `${draft.scale.toFixed(2)}×`;
    // (a field being typed in is left alone, so '-' or '1.' survive until they parse)
    for (const name of ['dx', 'dy'])
      if (document.activeElement !== $(name)) $(name).value = Math.round(draft[name] * UNIT);
    $('pending').hidden = !pending();
    $('duplicate').disabled = Boolean(pending()) || moving();
  }
  $('undo').disabled = Boolean(pending()) || moving() || history.cursor === 0;
  $('redo').disabled = Boolean(pending()) || moving() || history.cursor === history.ops.length;
  $('download').disabled = !book || Boolean(pending());
  $('saved').textContent = !savedOk ? 'Not saved in this browser' : history.cursor ?`${history.cursor} edit${history.cursor > 1 ? 's' : ''} saved in this browser` : '';
  renderTransition(); // replay availability follows the pending preview
}

const sceneLabel = (i) => L.sceneNames(book)[i];

function renderScenes() {
  const names = L.sceneNames(book);
  $('scenes').hidden = names.length < 2;
  if (names.length < 2) return;
  $('scenes').replaceChildren(...names.map((name, i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = label(name);
    b.setAttribute('aria-current', String(i === scene));
    b.classList.toggle('moving', i === scene && moving());
    b.addEventListener('click', () => goScene(i));
    return b;
  }));
}

function renderTransition() {
  const count = book.scenes.length;
  $('transition').hidden = count < 2;
  if (count < 2) return;
  const { mode, duration, strength, fade } = transition;
  const on = L.transitionControls(mode);
  // a build without setTransition keeps its built-in change: only Replay and a rebuild hint show
  for (const id of ['tr-mode', 'tr-controls', 'tr-seed']) $(id).hidden = !transitionApi;
  $('tr-legacy').hidden = transitionApi;
  $('tr-mode').value = mode;
  const from = L.replayOrigin(scene, count, departure);
  // Paperclip shows the book's own duration for the leg in view, read-only
  const leg = turn ? [turn.from, turn.to] : [from, scene];
  const shown = on.duration ? duration : legSeconds(...leg);
  $('tr-duration').value = shown;
  $('tr-duration').disabled = !on.duration;
  $('tr-duration-row').classList.toggle('off', !on.duration);
  $('tr-duration-row').title = on.duration ? '' : 'Set by the book';
  $('tr-duration-out').textContent = `${on.duration ? shown : +shown.toFixed(2)} s`;
  $('tr-strength').value = strength;
  $('tr-strength-out').textContent = strength.toFixed(2);
  $('tr-fade').value = fade;
  $('tr-fade-out').textContent = fade.toFixed(2);
  for (const [name, row] of [['strength', 'tr-strength-row'], ['fade', 'tr-fade-row']]) {
    $(`tr-${name}`).disabled = !on[name];
    $(row).classList.toggle('off', !on[name]);
  }
  $('tr-seed').disabled = !on.seed || Boolean(pending());
  $('tr-replay').disabled = Boolean(pending());
  const route = turn
    ? [...(turn.aim ? [turn.from, turn.to] : [turn.to, turn.from]), turn.next].filter((s) => s !== null)
      .map((s) => label(sceneLabel(s))).join(' → ')
    : `${label(sceneLabel(from))} → ${label(sceneLabel(scene))}`;
  $('tr-note').classList.toggle('warn', Boolean(refused));
  $('tr-note').textContent = refused
    ? `This build cannot play ${L.transitionLabel(refused)} yet; it keeps its previous style. Run build.sh again once the engine has it.`
    : pending() ? 'Apply or cancel the preview to replay.'
    : moving() ? `Playing ${route}…` : `Replay ${route}${on.seed && transitionApi ? ` · gust ${seed.toString(16).padStart(8, '0').slice(0, 4)}` : ''}`;
}

/* Swirls (preview only) */

const fixed = (v, digits) => (v === 0 ? 0 : v).toFixed(digits); // no '-0.0000'

function renderSwirls() {
  const controls = swirlApi ? L.swirlControls(book, scene) : [];
  $('swirls').hidden = !controls.length;
  $('sw-reset').disabled = !swirls.size;
  $('sw-rows').replaceChildren(...controls.map((c) => {
    const key = L.swirlKey(book, scene, c);
    // unset values are the source's, so changing only speed keeps the source width (and vice versa)
    const current = () => swirls.get(key) ?? { speed: c.speed, width: c.width };
    const head = document.createElement('p');
    head.className = 'sw-arrow';
    head.append(`${label(c.id)} · ${c.place} `);
    const index = document.createElement('span');
    index.className = 'quiet';
    index.textContent = `arrow ${c.index}`;
    head.append(index);
    const rows = document.createElement('div');
    rows.className = 'tr-rows';
    for (const [name, text, range, digits] of [['speed', 'Speed', L.SWIRL_SPEED, 4], ['width', 'Width', L.SWIRL_WIDTH, 2]]) {
      const field = document.createElement('label');
      field.className = 'field';
      const input = Object.assign(document.createElement('input'), { type: 'range', min: range.min, max: range.max, step: range.step });
      input.setAttribute('aria-label', `${text} of ${label(c.id)} ${c.place} swirl (${c.form}, arrow ${c.index})`);
      input.value = current()[name];
      const out = Object.assign(document.createElement('output'), { className: 'tabular', textContent: fixed(current()[name], digits) });
      input.addEventListener('input', () => {
        const next = { ...current(), [name]: Number(input.value) };
        if (!setSwirl(scene, c, next)) return void (input.value = current()[name]);
        swirls.set(key, { speed: next.speed, width: next.width, scene, id: c.id, index: c.index, source: { speed: c.speed, width: c.width } });
        out.textContent = fixed(next[name], digits);
        $('sw-reset').disabled = false;
      });
      field.append(text, input, out);
      rows.append(field);
    }
    const item = document.createElement('div');
    item.append(head, rows);
    return item;
  }));
}

// Absolute values at the current layer clock, so the phase carries on; paused, the schedule paints it.
function setSwirl(at, c, { speed, width }) {
  if (!engine || !swirlApi) return false;
  const ok = engine.setSwirl(at, c.id, c.index, speed, width, time);
  if (!ok) say(`This build refused the ${label(c.id)} swirl preview.`);
  schedule();
  return ok;
}

// Restores each arrow's source speed and width at the current clock: time itself is never reset.
function resetSwirls() {
  for (const p of swirls.values()) setSwirl(p.scene, p, p.source);
  swirls.clear();
  renderSwirls();
}

function render() {
  renderScenes();
  renderSwirls();
  renderLayers();
  renderInspector();
  drawOverlay();
}

// A pending preview is never dropped by a click elsewhere: it must be applied or cancelled.
function guard() {
  if (moving()) {
    say('Wait for the scene change to finish.');
    return true;
  }
  if (!pending()) return false;
  const bar = $('pending');
  bar.classList.remove('nudge');
  void bar.offsetWidth;
  bar.classList.add('nudge');
  say('Apply or cancel the preview first.');
  return true;
}

function choose(id, scope) {
  if (id === selection?.id && scope === selection?.scope) return;
  if (guard()) return;
  selection = id ? L.selectionOf(book, id, scope, scene, selection?.id === id && selection.all) : null;
  hoverId = null;
  $('stage').classList.remove('hovering');
  say('');
  render();
}

/* Edits */

function setDraft(next) {
  if (!selection || moving()) return;
  draft = { ...draft, ...next };
  draft.scale = Math.min(3, Math.max(0.25, draft.scale));
  applyPreview();
  renderInspector();
  drawOverlay();
}

function cancel() {
  say('');
  hoverId = null;
  draft = { scale: 1, dx: 0, dy: 0 };
  applyPreview();
  render();
}

function persist() {
  try {
    if (history.ops.length) localStorage.setItem(L.storageKey(version), L.serialize(history));
    else localStorage.removeItem(L.storageKey(version));
    savedOk = true;
  } catch {
    savedOk = false;
    say('Edits could not be saved in this browser; they last until the page closes.');
  }
}

function settle(nextHistory, nextSelection) {
  const result = L.bookAt(source, nextHistory);
  if (result.error) return say(`That edit no longer fits: ${result.error}`);
  history = nextHistory;
  book = result.book;
  draft = { scale: 1, dx: 0, dy: 0 };
  selection = L.resolveSelection(book, nextSelection);
  persist();
  try {
    loadEngine(); // same clock: time is untouched
  } catch (error) {
    return fail(`The edited book could not be loaded: ${error.message ?? error}`);
  }
  render();
}

function apply() {
  if (!pending()) return;
  settle(L.commit(history, L.placeOp(book, selection, draft)), selection);
  say('Applied.');
}

function duplicate() {
  if (!selection || guard()) return;
  const op = L.duplicateOp(book, selection);
  const root = op.pairs.find(([from]) => from === selection.pivot)?.[1] ?? op.pairs[0][1];
  const next = L.commit(history, op);
  const copy = L.selectionOf(L.bookAt(source, next).book, root, selection.scope, scene);
  settle(next, copy);
  say(`Duplicated as ${op.pairs.map(([, to]) => to).join(', ')}.`);
}

function step(to) {
  if (guard() || to.cursor === history.cursor) return;
  say('');
  settle(to, selection);
}

// The shown scene changes at once (so edits name it); the paint turns straight there, unbroken.
// Mid-turn it redirects from where it is (L.steer), keeping seed, engine, time and paint (a reversal brakes).
function goScene(i) {
  if (i === scene || i < 0 || i >= book.scenes.length || (pending() && guard())) return;
  const r = L.steer(turn, scene, i, legSeconds);
  turn = r.turn;
  scene = i;
  if (r.fresh) {
    seed = L.newSeed(); // a new gust per turn from rest; replays and redirects keep it
    applyTransition();
  }
  departure = turn ? L.originOf(turn) : departure;
  const carried = L.carrySelection(book, selection, scene);
  selection = carried.selection;
  hoverId = null;
  say(carried.narrowed ? `${label(selection.id)} is grouped differently in ${label(sceneLabel(scene))}; only it is selected.` : '');
  writeLocation();
  applyPreview();
  render();
  schedule();
}

// `from` keeps the link a replay of the same turn
const writeLocation = () => window.history.replaceState(null, '', L.locationFor(location.href, { work: place.work, scene, transition, from: departure }));

// Replays the last departure straight into the shown scene with the same gust; restarts cleanly mid-turn (one clock).
function replay() {
  if (!book || book.scenes.length < 2) return;
  if (pending()) return void guard();
  departure = L.replayOrigin(scene, book.scenes.length, departure);
  turn = L.startTurn(departure, scene, legSeconds(departure, scene));
  last = null;
  hoverId = null;
  applyPreview();
  render();
}

// Live config: duration rescales the turn's speed from where it is; style changes reach the engine at once.
function setTransition(next) {
  const before = transition, was = turn && legSeconds(turn.from, turn.to);
  transition = L.normalizeTransition({ ...transition, ...next });
  if (turn) turn = { ...turn, v: (turn.v * was) / legSeconds(turn.from, turn.to) };
  if (['mode', 'strength', 'fade'].some((k) => before[k] !== transition[k])) applyTransition();
  writeLocation();
  renderTransition();
}

function download() {
  const blob = new Blob([JSON.stringify(book, null, 1)], { type: 'application/json' });
  const a = Object.assign(document.createElement('a'), {
    href: URL.createObjectURL(blob),
    download: `${(book.name ?? 'book').toLowerCase().replace(/\W+/g, '-')}-edited.json`,
  });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

/* Pointer */

function canvasPoint(event) {
  const r = $('paint').getBoundingClientRect();
  return [((event.clientX - r.left) / r.width) * W, ((event.clientY - r.top) / r.height) * H];
}

// picks are hold keys; nothing is picked mid-change, nor a key the shown scene does not hold
const pick = ([x, y]) => {
  const id = engine && !moving() ? engine.pickEntity(x, y, 4) ?? null : null;
  return id && Object.hasOwn(holds(), id) ? id : null;
};

$('paint').addEventListener('pointerdown', (event) => {
  if (!engine || event.button !== 0 || moving()) return;
  const at = canvasPoint(event);
  const id = pick(at);
  // A press on the selection may become a drag of it all; released unmoved, it is a click.
  const grab = Boolean(selection && id && selection.ids.includes(id));
  drag = { click: id, from: at, dx: draft.dx, dy: draft.dy, moved: false, grab };
  if (grab) $('paint').setPointerCapture(event.pointerId);
});
$('paint').addEventListener('pointermove', (event) => {
  const at = canvasPoint(event);
  if (drag?.grab) {
    $('stage').classList.add('dragging');
    const dx = (at[0] - drag.from[0]) / UNIT, dy = (at[1] - drag.from[1]) / UNIT;
    if (Math.hypot(at[0] - drag.from[0], at[1] - drag.from[1]) > 2) drag.moved = true;
    if (drag.moved) setDraft({ dx: drag.dx + dx, dy: drag.dy + dy });
    return;
  }
  const id = pick(at);
  if (id !== hoverId) {
    hoverId = id;
    $('stage').classList.toggle('hovering', Boolean(id));
    drawOverlay();
  }
});
function endDrag(event) {
  if (!drag) return;
  const was = drag;
  drag = null;
  $('stage').classList.remove('dragging');
  if (event.type === 'pointerup' && !was.moved) {
    const root = was.click && L.rootOf(book, was.click, scene);
    choose(was.click, was.click && (root === was.click || L.membersOf(book, was.click, scene).length > 1) ? 'group' : 'layer');
  }
}
addEventListener('pointerup', endDrag);
addEventListener('pointercancel', endDrag);
$('paint').addEventListener('pointerleave', () => { hoverId = null; drawOverlay(); });

/* Controls */

$('play').addEventListener('click', () => {
  playing = !playing;
  $('play').textContent = playing ? 'Pause' : 'Play';
  last = null;
  schedule();
});
for (const r of document.querySelectorAll('input[name="budget"]'))
  r.addEventListener('change', () => {
    budget = r.value;
    try { loadEngine(); } catch (error) { fail(String(error.message ?? error)); }
  });
for (const r of document.querySelectorAll('input[name="scope"]'))
  r.addEventListener('change', () => choose(selection.id, r.value));
$('all').addEventListener('change', () => {
  if (selection && !guard()) selection = L.selectionOf(book, selection.id, selection.scope, scene, $('all').checked);
  render();
});
$('work').addEventListener('change', () => {
  if (guard()) return void ($('work').value = place.work);
  location.href = L.locationFor(location.href, { work: $('work').value, scene: 0, transition, from: null }); // a from is this work's
});
// the style selector comes from the same list that checks the query
$('tr-mode').replaceChildren(...L.TRANSITION_GROUPS.map((g) => {
  const group = document.createElement('optgroup');
  group.label = g.label;
  group.append(...g.modes.map((m) => new Option(m.label, m.id)));
  return group;
}));
$('tr-mode').addEventListener('change', () => {
  setTransition({ mode: $('tr-mode').value });
  // a settled pick previews itself (not mid-change, over a pending edit, or under reduced motion)
  if (!moving() && !pending() && !reducedMotion()) replay();
});
for (const name of ['duration', 'strength', 'fade'])
  $(`tr-${name}`).addEventListener('input', () => setTransition({ [name]: Number($(`tr-${name}`).value) }));
$('tr-replay').addEventListener('click', replay);
$('sw-reset').addEventListener('click', resetSwirls);
$('tr-seed').addEventListener('click', () => {
  if (pending()) return void guard();
  seed = L.newSeed();
  applyTransition();
  replay();
});
$('scale').addEventListener('input', () => setDraft({ scale: Number($('scale').value) }));
for (const name of ['dx', 'dy']) {
  const field = $(name);
  // live while it parses; a half-typed value ('-', '') changes nothing
  field.addEventListener('input', () => {
    if (field.value.trim() && Number.isFinite(field.valueAsNumber)) setDraft({ [name]: field.valueAsNumber / UNIT });
  });
  field.addEventListener('change', () => {
    if (field.value.trim() && Number.isFinite(field.valueAsNumber)) setDraft({ [name]: field.valueAsNumber / UNIT });
    field.value = Math.round(draft[name] * UNIT);
  });
}
$('apply').addEventListener('click', apply);
$('cancel').addEventListener('click', cancel);
$('duplicate').addEventListener('click', duplicate);
$('undo').addEventListener('click', () => step(L.undo(history)));
$('redo').addEventListener('click', () => step(L.redo(history)));
$('download').addEventListener('click', download);

addEventListener('keydown', (event) => {
  if (!book || event.defaultPrevented) return;
  const typing = event.target.matches('input[type="number"], input[type="search"], textarea');
  const mod = event.metaKey || event.ctrlKey;
  if (mod && event.key.toLowerCase() === 'z') {
    event.preventDefault();
    step(event.shiftKey ? L.redo(history) : L.undo(history));
  } else if (event.key === 'Enter' && pending() && !event.target.matches('button')) {
    event.preventDefault();
    apply();
  } else if (event.key === 'Escape' && pending()) {
    cancel();
  } else if (!mod && !typing && book.scenes.length > 1 && (event.key === '[' || event.key === ']')) {
    goScene(scene + (event.key === ']' ? 1 : -1));
  } else if (selection && !typing && !mod && event.key.startsWith('Arrow') && !event.target.matches('input[type="range"], select')) {
    event.preventDefault();
    const by = (event.shiftKey ? 10 : 1) / UNIT;
    const [x, y] = { ArrowLeft: [-by, 0], ArrowRight: [by, 0], ArrowUp: [0, -by], ArrowDown: [0, by] }[event.key];
    setDraft({ dx: draft.dx + x, dy: draft.dy + y });
  }
});
addEventListener('beforeunload', (event) => { if (pending()) event.preventDefault(); });
document.addEventListener('visibilitychange', () => (document.hidden ? stop() : schedule()));

/* Start */

async function digest(text) {
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)));
  return Array.from(hash, (b) => b.toString(16).padStart(2, '0')).join('');
}

async function start() {
  $('play').textContent = playing ? 'Pause' : 'Play';
  $('work').value = place.work;
  if (!navigator.gpu) return fail('This browser is not offering WebGPU, so the painting cannot be drawn. Try a current browser on localhost.');
  try {
    const got = await fetch(WORK.url, { cache: 'no-store' });
    if (got.status === 404 && WORK.missing) return fail(WORK.missing);
    if (!got.ok) return fail(`The book could not be loaded (HTTP ${got.status}).`);
    const text = await got.text();
    source = JSON.parse(text);
    version = await digest(text);
  } catch (error) {
    return fail(`The book could not be read: ${error.message ?? error}`);
  }
  const why = L.unsupported(source);
  if (why) return fail(why);
  try {
    const url = `${BUILD}brushwork.js`;
    const module = await import(url);
    await module.default();
    Engine = module.WasmBrushworkEngine;
  } catch (error) {
    return fail(`The revised Rust build could not be loaded. Run build.sh. (${error.message ?? error})`);
  }
  const missing = API.filter((name) => typeof Engine?.prototype?.[name] !== 'function');
  if (missing.length) return fail(`This Rust build has no layer API (${missing.join(', ')}). Run build.sh again.`);
  transitionApi = typeof Engine.prototype.setTransition === 'function';
  directApi = typeof Engine.prototype.stepBetween === 'function';
  // with no ?transition an authored book follows its own changes, if this build can
  const canFollow = transitionApi && directApi && typeof Engine.prototype.transitionDuration === 'function';
  transition = L.normalizeTransition({ ...transition, mode: L.initialMode(asked, source, canFollow) });
  swirlApi = typeof Engine.prototype.setSwirl === 'function'; // without it the Swirls section stays hidden

  let saved = null;
  try { saved = localStorage.getItem(L.storageKey(version)); } catch { /* storage off: edits last the session */ }
  const restored = L.restore(source, saved);
  history = restored.history;
  book = L.bookAt(source, history).book;
  if (restored.error) say(restored.error);
  else if (history.ops.length) say(`Reopened with ${history.cursor} saved edit${history.cursor === 1 ? '' : 's'}.`);

  scene = Math.min(place.scene, source.scenes.length - 1);
  departure = L.validFrom(place.from, scene, source.scenes.length); // ?from=0&scene=2&preview=1 plays that turn
  document.title =`${source.name ?? 'Book'} · Layers`;
  $('title').textContent = `${source.name ?? 'Book'} · Layers`;
  $('paint').setAttribute('aria-label', `${source.name ?? 'The book'}, painted live`);
  try {
    loadEngine();
    surface = await createBrushworkSurface($('paint'), BUILD);
  } catch (error) {
    console.error(error);
    return fail(`The painting could not be drawn: ${error.message ?? error}`);
  }
  $('stage').dataset.state = 'ready';
  $('status').textContent = '';
  if (place.from !== departure) writeLocation(); // drops a from that does not fit this book
  render();
  schedule();
  if (asked.preview) { // ?preview=1 plays one entry on load, once: a reload does not replay
    if (!reducedMotion()) replay();
    window.history.replaceState(null, '', L.withoutPreview(location.href));
  }
}

start();
