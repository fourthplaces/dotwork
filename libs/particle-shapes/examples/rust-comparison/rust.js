// The Rust comparison page. It chooses a work and keeps time, and /rust-player.js does the painting.

const $ = (id) => document.getElementById(id);

const KINDS = new Set(['album', 'living', 'field', 'chaos', 'image']);
// An original Rust book rather than a catalog work: parity check only.
const NATIVE = { kind: 'native', id: 'native-hillside', title: 'Hillside' };
const MODE_NOTES = {
  same: 'Same book. Both start from one shared opening pose, and Revised Rust adds living paint.',
  live: 'Live poses. The authored JavaScript scene supplies motion to Revised Rust only, while Original Rust holds its opening pose.',
  control: 'Parity check. The original and revised engines get no new stroke data, and their raw instances are compared. Paint controls are off.',
};
const NATIVE_NOTE = 'Parity check only. Both engines run this native book’s own motion from the same untouched JSON. JavaScript is not used to paint or move it.';
const DURATION = 36;
const LOAD_TIMEOUT = 30000;
const SPEEDS = [0.25, 0.5, 1, 1.5, 2];
// A copied link carries these besides the work, mode, reference and budget.
const POSE_KEYS = ['t', 'speed', 'life', 'length', 'size'];

const params = new URLSearchParams(location.search);
let mode = Object.hasOwn(MODE_NOTES, params.get('mode')) ? params.get('mode') : 'same';
let reference = params.get('ref') === '1';
let budget = params.get('budget') === 'export' ? 'export' : 'full';
const fromShortlist = params.has('shortlist') || referredFromShortlist();
// A link with a time opens paused, and keeps its pose in the address until the pose is changed.
let linked = params.has('t');
let openingTime = bounded('t', 0, 0, DURATION);

let config = null; // from /comparison.json
let works = [];
let byId = new Map();
let matches = [];
let current = null;

let comparison = null;
let wanted = null;
let generation = 0;
let loading = false;
let modulePromise = null;

let time = 0;
let speed = SPEEDS.includes(Number(params.get('speed'))) ? Number(params.get('speed')) : 1;
let playing = !linked && !matchMedia('(prefers-reduced-motion: reduce)').matches;
const paint = {
  life: bounded('life', 1, 0, 2),
  length: bounded('length', 1, 0.15, 2),
  size: bounded('size', 1, 0.4, 2),
};
let frame = null;
let lastStamp = null;
let firstDifference = null;
let lastResult = null;
let digested = null; // the comparison whose book digest is in the run details
let copyTimer = null;

// A number from the address, or the fallback when it is missing, not a number or out of bounds.
function bounded(key, fallback, min, max) {
  const text = params.get(key);
  const value = text?.trim() ? Number(text) : NaN;
  return value >= min && value <= max ? value : fallback;
}

/* Loading */

function referredFromShortlist() {
  try {
    const from = new URL(document.referrer);
    return from.origin === location.origin && from.searchParams.has('shortlist');
  } catch {
    return false;
  }
}

function loadModule() {
  modulePromise ??= import('/rust-player.js');
  return modulePromise;
}

function dispose(target) {
  try {
    target?.dispose?.();
  } catch (error) {
    console.error(error);
  }
}

// A comparison that arrives after the deadline is released at once.
function within(promise) {
  return new Promise((resolve, reject) => {
    let late = false;
    const timer = setTimeout(() => {
      late = true;
      reject(new Error('The paintings took too long to load'));
    }, LOAD_TIMEOUT);
    Promise.resolve(promise).then(
      (value) => {
        clearTimeout(timer);
        if (late) dispose(value);
        else resolve(value);
      },
      (error) => {
        clearTimeout(timer);
        reject(error);
      },
    );
  });
}

function release() {
  generation += 1;
  wanted = null;
  stop();
  dispose(comparison);
  comparison = null;
  lastResult = null;
  digested = null;
  $('run-book').textContent = '—';
  $('budget-note').hidden = true;
  // Fresh canvases for every work, so a slow earlier load can never paint over a newer one.
  for (const name of ['before', 'after', 'reference']) $(`${name}-stage`).replaceChildren();
  $('before-count').textContent = '';
  $('after-count').textContent = '';
  showVersions(null);
}

// Which builds are on screen, as a title on each engine's name.
function showVersions(made) {
  for (const [name, version] of [['before', made?.beforeVersion], ['after', made?.afterVersion]]) {
    const label = $(`${name}-stage`).parentElement.querySelector('.name');
    if (version) label.title = `brushwork_bg.wasm SHA-256 ${version}`;
    else label.removeAttribute('title');
  }
}

function mountCanvases(entry) {
  return [['before', 'Original Rust'], ['after', 'Revised Rust'], ['reference', 'JavaScript reference']].map(([name, label]) => {
    const canvas = document.createElement('canvas');
    canvas.width = 960;
    canvas.height = 720;
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', `${label} painting of ${entry.title}`);
    $(`${name}-stage`).replaceChildren(canvas);
    return canvas;
  });
}

function request(entry) {
  release();
  wanted = entry;
  setState('loading', `Loading ${entry.title}…`);
  pump();
}

// One load runs at a time and the latest choice wins.
async function pump() {
  if (loading) return;
  loading = true;
  while (wanted) {
    const entry = wanted;
    const run = generation;
    wanted = null;
    try {
      const { createComparison } = await within(loadModule());
      if (run !== generation) continue;
      const next = await within(createComparison(...mountCanvases(entry), entry, options()));
      if (run !== generation) {
        dispose(next);
        continue;
      }
      comparison = next;
      showVersions(comparison);
      setState('ready', '');
      render(0);
      schedule();
    } catch (error) {
      if (run === generation) fail(error);
    }
  }
  loading = false;
}

function setState(state, message) {
  $('paintings').dataset.state = state;
  $('paintings').setAttribute('aria-busy', String(state === 'loading'));
  $('status').textContent = message;
  $('retry').hidden = state !== 'error';
  if (state !== 'ready') $('parity').hidden = true;
  renderDetails();
}

function fail(error) {
  console.error(error);
  release();
  const detail = String(error?.message ?? error ?? '').replace(/\s*[:;]+\s*/g, ', ').slice(0, 300);
  const cause = navigator.gpu
    ? 'These paintings could not be drawn.'
    : 'This browser is not offering WebGPU, so the paintings could not be drawn. Try a current browser on localhost or https.';
  setState('error', detail ? `${cause} ${detail}` : cause);
}

/* Time and drawing */

const isNative = () => current?.kind === 'native';

// The chosen mode and reference are kept while a native book is open, and come back with the next work.
const activeMode = () => (isNative() ? 'control' : mode);
const referenceShown = () => reference && !isNative();

function options() {
  const control = activeMode() === 'control';
  return {
    life: control ? 1 : paint.life,
    length: control ? 1 : paint.length,
    size: control ? 1 : paint.size,
    live: activeMode() === 'live',
    control,
    reference: referenceShown(),
    exportLimit: budget === 'export',
  };
}

function render(dt) {
  if (!comparison) return;
  try {
    report(comparison.draw(time, dt, options()));
  } catch (error) {
    fail(error);
  }
}

function setText(element, text) {
  if (element.textContent !== text) element.textContent = text;
}

function renderBudgetNote() {
  const note = $('budget-note');
  note.hidden = budget !== 'export' || !comparison || !lastResult;
  if (note.hidden) return;
  const count = comparison.count.toLocaleString();
  if (lastResult.limit >= comparison.count) {
    setText(note, `This book’s ${count} marks are within the export limit, so nothing is reduced.`);
    return;
  }
  const full = isNative() ? '' : ' The JavaScript reference stays at full density.';
  setText(note, `Export limit: each Rust view is capped at ${lastResult.limit.toLocaleString()} of this book’s ${count} marks.${full}`);
}

function poseSource() {
  if (isNative()) return 'The native book’s own motion, run by both engines.';
  if (activeMode() === 'control') return 'The book with its stroke data removed, moved by each engine.';
  if (activeMode() === 'live') return 'Original: JavaScript pose at time 0. Revised: live JavaScript poses.';
  return 'Both: JavaScript pose at time 0. Revised adds living paint.';
}

// Nothing is written while the details are closed.
function renderDetails() {
  if (!$('details').open) return;
  const made = comparison;
  const settings = options();
  const count = (value) => (Number.isFinite(value) ? value.toLocaleString() : '—');
  setText($('run-work'), current ? `${current.title} (${current.id})` : '—');
  setText($('run-baseline'), config?.baseline || '—');
  setText($('run-builds'), made
    ? `Original ${made.beforeVersion} · Revised ${made.afterVersion} (brushwork_bg.wasm SHA-256, first 12)`
    : '—');
  setText($('run-pose'), current ? poseSource() : '—');
  setText($('run-time'), `${time.toFixed(2)} s of ${DURATION} s, ${playing ? 'playing' : 'paused'}`);
  setText($('run-controls'), settings.control
    ? `Speed ${speed}×. Paint controls off.`
    : `Speed ${speed}×. Revised only: life ${settings.life.toFixed(2)}×, length ${settings.length.toFixed(2)}×, size ${settings.size.toFixed(2)}×.`);
  setText($('run-budget'), budget === 'export'
    ? `Export limit (65,536)${lastResult ? `, each Rust view loaded for up to ${count(lastResult.limit)}` : ''}`
    : 'Full density');
  setText($('run-emitted'), `Original ${count(lastResult?.before)} · Revised ${count(lastResult?.after)}`);

  if (made === digested) return;
  digested = made;
  setText($('run-book'), made ? 'Reading…' : '—');
  made?.bookDigest().then((digest) => {
    if (digested === made)
      setText($('run-book'), `SHA-256 ${digest} (first 12) · ${count(made.count)} marks`);
  });
}

function report(result) {
  lastResult = result;
  renderBudgetNote();
  renderDetails();
  for (const name of ['before', 'after']) {
    const count = result?.[name];
    setText($(`${name}-count`), Number.isFinite(count) ? `${count.toLocaleString()} marks emitted` : '');
  }
  const parity = $('parity');
  parity.hidden = activeMode() !== 'control';
  if (parity.hidden) return;
  const identical = result?.identical;
  if (identical === false) firstDifference ??= time;
  if (identical === true) {
    parity.dataset.result = 'match';
    setText(parity, firstDifference === null
      ? 'Match. Raw instances are identical at this frame.'
      : `Match at this frame. A difference appeared earlier, first at ${firstDifference.toFixed(1)} s.`);
  } else if (identical === false) {
    parity.dataset.result = 'difference';
    setText(parity, 'Difference. Raw instances are not identical at this frame.');
  } else {
    parity.dataset.result = 'none';
    setText(parity, 'No parity result for this frame.');
  }
}

function showTime() {
  const label = `${time.toFixed(1)} s`;
  $('time').value = time;
  $('time').setAttribute('aria-valuetext', label);
  setText($('clock'), label);
}

// Draws one frame soon, and keeps going while playing.
function schedule() {
  if (frame === null && comparison && !document.hidden) frame = requestAnimationFrame(tick);
}

function stop() {
  if (frame !== null) cancelAnimationFrame(frame);
  frame = null;
  lastStamp = null;
}

function tick(stamp) {
  frame = null;
  let dt = 0;
  if (playing) {
    if (lastStamp !== null) dt = Math.min(Math.max(stamp - lastStamp, 0) / 1000, 0.1) * speed;
    lastStamp = stamp;
    time += dt;
    if (time > DURATION) {
      time %= DURATION;
      dt = 0;
    }
    showTime();
  } else {
    lastStamp = null;
  }
  render(dt);
  if (playing) schedule();
}

function setPlaying(next) {
  playing = next;
  lastStamp = null;
  $('play').textContent = playing ? 'Pause' : 'Play';
  schedule();
}

/* Works */

function idFromHash() {
  if (!location.hash.startsWith('#w=')) return null;
  try {
    return decodeURIComponent(location.hash.slice(3));
  } catch {
    return '';
  }
}

function viewQuery() {
  const query = new URLSearchParams(location.search);
  for (const key of ['mode', 'ref', 'budget', 'shortlist']) query.delete(key);
  if (fromShortlist) query.set('shortlist', '1');
  if (mode !== 'same') query.set('mode', mode);
  if (reference) query.set('ref', '1');
  if (budget === 'export') query.set('budget', 'export');
  return query;
}

function writeAddress() {
  const query = viewQuery();
  if (!linked) for (const key of POSE_KEYS) query.delete(key);
  const search = query.toString();
  const hash = current ? `#w=${encodeURIComponent(current.id)}` : location.hash;
  history.replaceState(history.state, '', `${location.pathname}${search ? `?${search}` : ''}${hash}`);
}

// The pose has been changed by hand, so the address no longer describes it.
function unpin() {
  if (!linked) return;
  linked = false;
  writeAddress();
}

function comparisonLink() {
  const query = viewQuery();
  query.set('t', String(Number(time.toFixed(4))));
  query.set('speed', String(speed));
  for (const [name, value] of Object.entries(paint)) query.set(name, String(value));
  return `${location.origin}${location.pathname}?${query}#w=${encodeURIComponent(current.id)}`;
}

async function copyLink() {
  if (!current) return;
  const link = comparisonLink();
  let said = 'Link copied';
  try {
    await navigator.clipboard.writeText(link);
  } catch (error) {
    console.warn(error);
    linked = true;
    history.replaceState(history.state, '', link);
    said = 'Copy it from the address bar';
  }
  clearTimeout(copyTimer);
  $('copy').textContent = said;
  copyTimer = setTimeout(() => { $('copy').textContent = 'Copy comparison link'; }, 2000);
}

function backHref(id) {
  if (id === NATIVE.id) return '/'; // the gallery has no such work to return to
  const gallery = fromShortlist ? '/?shortlist' : '/';
  return id ? `${gallery}#w=${encodeURIComponent(id)}` : gallery;
}

function optionLabel(entry) {
  if (entry === NATIVE) return entry.title;
  const detail = entry.kind === 'album' ? entry.group : entry.edition ?? entry.group ?? entry.kind;
  return detail && detail !== entry.title ? `${entry.title} · ${detail}` : entry.title;
}

function renderPicker() {
  const words = $('search').value.toLowerCase().split(/\s+/).filter(Boolean);
  matches = works.filter((entry) => {
    const text = [entry.title, entry.group, entry.kind, entry.edition, entry.id].filter(Boolean).join(' ').toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const choices = matches.map((entry) => new Option(optionLabel(entry), entry.id));
  const listed = current && matches.includes(current);
  if (!listed) {
    const prompt = matches.length ? `Choose from ${matches.length.toLocaleString()} works` : 'No works match';
    choices.unshift(new Option(prompt, ''));
  }
  $('works').replaceChildren(...choices);
  $('works').value = listed ? current.id : '';
  $('works').disabled = !works.length;
  renderSteps();
}

// Previous and next walk the search results when the open work is among them.
function sequence() {
  return current && matches.includes(current) ? matches : works;
}

function renderSteps() {
  const list = sequence();
  const index = list.indexOf(current);
  $('prev').disabled = index <= 0;
  $('next').disabled = !list.length || index === list.length - 1;
}

function step(delta) {
  const list = sequence();
  const next = list[list.indexOf(current) + delta];
  if (next) show(next);
}

function renderShortcuts() {
  for (const button of $('shortcuts').children) {
    button.disabled = !byId.has(button.value);
    button.setAttribute('aria-current', String(button.value === current?.id));
  }
}

function show(entry) {
  if (entry === current) return;
  if (current) linked = false; // a linked pose belongs to the work it opened
  current = entry;
  time = openingTime;
  openingTime = 0;
  firstDifference = null;
  $('copy').disabled = false;
  showTime();
  writeAddress();
  document.title = `${entry.title} · Rust comparison`;
  $('title').textContent = entry.title;
  $('back').href = backHref(entry.id);
  renderMode();
  renderReference();
  renderPicker();
  renderShortcuts();
  request(entry);
}

function route() {
  const id = idFromHash();
  const entry = id === null ? byId.get(config.defaultId) ?? NATIVE : byId.get(id);
  if (entry) return show(entry);
  current = null;
  linked = false;
  openingTime = 0;
  $('copy').disabled = true;
  release();
  document.title = 'Rust comparison · Brushwork';
  $('title').textContent = 'Work not found';
  $('back').href = backHref();
  renderMode();
  renderReference();
  renderPicker();
  renderShortcuts();
  setState('error', 'That work is not available for comparison. Choose another above.');
  $('retry').hidden = true;
}

/* Controls */

// Only a standalone comparison that serves the layer editor links to it, and only from the native book.
function renderLayersLink() {
  const link = $('edit-layers');
  link.hidden = !(config?.standalone && config.layers && isNative());
  if (!link.hidden) link.href = config.layers;
}

function renderMode() {
  renderLayersLink();
  for (const radio of document.querySelectorAll('input[name="mode"]')) {
    radio.checked = radio.value === activeMode();
    radio.disabled = isNative() && radio.value !== 'control';
    radio.parentElement.hidden = radio.disabled;
  }
  document.querySelector('.caption').textContent = isNative()
    ? 'The same native book, side by side.'
    : 'The same opening pose, side by side.';
  $('mode-note').textContent = isNative() ? NATIVE_NOTE : MODE_NOTES[mode];
  $('knobs').disabled = activeMode() === 'control';
}

function renderReference() {
  const shown = referenceShown();
  $('reference').checked = shown;
  $('reference').disabled = isNative();
  $('reference').parentElement.hidden = isNative();
  $('reference-view').hidden = !shown;
  $('paintings').classList.toggle('with-reference', shown);
}

function renderKnobs() {
  for (const input of $('knobs').querySelectorAll('input')) {
    input.value = paint[input.name];
    input.nextElementSibling.textContent = `${paint[input.name].toFixed(2)}×`;
  }
}

function enlarge(view) {
  const change = document.fullscreenElement === view ? document.exitFullscreen() : view.requestFullscreen();
  change.catch((error) => console.error(error));
}

function makeShortcuts() {
  $('shortcuts').replaceChildren(...config.shortcuts.map(([id, label]) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.value = id;
    button.textContent = label;
    button.disabled = true;
    button.addEventListener('click', () => show(byId.get(id)));
    return button;
  }));
}

for (const view of document.querySelectorAll('.view')) {
  const button = view.querySelector('.enlarge');
  if (!document.fullscreenEnabled) {
    button.hidden = true;
    continue;
  }
  button.addEventListener('click', () => enlarge(view));
  view.querySelector('.stage').addEventListener('dblclick', () => enlarge(view));
}

addEventListener('fullscreenchange', () => {
  for (const view of document.querySelectorAll('.view')) {
    const button = view.querySelector('.enlarge');
    const open = document.fullscreenElement === view;
    button.textContent = open ? 'Close' : 'Enlarge';
    button.setAttribute('aria-label', `${button.textContent} ${view.querySelector('.name').textContent}`);
  }
  schedule();
});

$('search').addEventListener('input', renderPicker);
$('search').addEventListener('keydown', (event) => {
  if (event.key !== 'Enter' || !matches.length) return;
  event.preventDefault();
  show(matches[0]);
  renderPicker();
});
$('works').addEventListener('change', () => {
  const entry = byId.get($('works').value);
  if (entry) show(entry);
});
$('prev').addEventListener('click', () => step(-1));
$('next').addEventListener('click', () => step(1));
$('retry').addEventListener('click', () => location.reload());

function togglePlaying() {
  unpin();
  setPlaying(!playing);
}

$('play').addEventListener('click', togglePlaying);
$('time').addEventListener('input', () => {
  unpin();
  time = Number($('time').value);
  // A scrub is a jump, so no time has passed for the next frame.
  lastStamp = null;
  showTime();
  schedule();
});
$('speed').addEventListener('change', () => {
  unpin();
  speed = Number($('speed').value);
  renderDetails();
});
$('reset').addEventListener('click', () => {
  unpin();
  time = 0;
  speed = 1;
  lastStamp = null;
  firstDifference = null;
  Object.assign(paint, { life: 1, length: 1, size: 1 });
  $('speed').value = '1';
  renderKnobs();
  showTime();
  schedule();
});

for (const radio of document.querySelectorAll('input[name="mode"]')) {
  radio.addEventListener('change', () => {
    mode = radio.value;
    firstDifference = null;
    lastStamp = null;
    $('parity').hidden = true;
    renderMode();
    writeAddress();
    schedule();
  });
}

for (const radio of document.querySelectorAll('input[name="budget"]')) {
  // Restored from the address. Time and playback carry on; the next frame reloads the engines.
  radio.checked = radio.value === budget;
  radio.addEventListener('change', () => {
    budget = radio.value;
    firstDifference = null;
    lastStamp = null;
    lastResult = null;
    $('parity').hidden = true;
    $('budget-note').hidden = true;
    writeAddress();
    renderDetails();
    schedule();
  });
}

$('copy').addEventListener('click', copyLink);
$('details').addEventListener('toggle', renderDetails);

$('knobs').addEventListener('input', (event) => {
  unpin();
  paint[event.target.name] = Number(event.target.value);
  renderKnobs();
  schedule();
});

$('reference').addEventListener('change', () => {
  reference = $('reference').checked;
  renderReference();
  writeAddress();
  schedule();
});

addEventListener('keydown', (event) => {
  if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
  if (event.target.matches('input, select, textarea')) return;
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    if (current) step(event.key === 'ArrowLeft' ? -1 : 1);
  } else if (event.key === ' ' && !event.target.matches('a, button, summary')) {
    event.preventDefault();
    if (!event.repeat) togglePlaying();
  }
});

document.addEventListener('visibilitychange', () => {
  if (document.hidden) stop();
  else schedule();
});

new ResizeObserver(schedule).observe($('paintings'));
addEventListener('hashchange', () => { if (works.length) route(); });
addEventListener('pagehide', release);
addEventListener('pageshow', (event) => { if (event.persisted && current) request(current); });

/* Start */

async function fetchJson(url) {
  const response = await fetch(url, { cache: 'no-store' });
  if (!response.ok) throw new Error(`${url} failed with ${response.status}`);
  return response.json();
}

async function loadConfig() {
  const value = await fetchJson('/comparison.json');
  const { defaultId, shortcuts, standalone, baseline } = value ?? {};
  if (typeof defaultId !== 'string' || !Array.isArray(shortcuts))
    throw new Error('The comparison settings are incomplete');
  return {
    defaultId,
    shortcuts: shortcuts.filter((pair) => Array.isArray(pair) && pair.every((part) => typeof part === 'string')),
    standalone: standalone === true,
    baseline: typeof baseline === 'string' ? baseline : '',
    layers: typeof value.layers === 'string' && value.layers.startsWith('/') ? value.layers : '',
  };
}

// A standalone comparison has no gallery to return to, and names its baseline instead.
function applyConfig() {
  $('back').hidden = config.standalone;
  $('back').href = backHref(idFromHash() || config.defaultId);
  $('baseline').hidden = !config.standalone || !config.baseline;
  $('baseline').textContent = config.baseline ? `Baseline ${config.baseline}` : '';
  makeShortcuts();
}

async function start() {
  renderMode();
  renderReference();
  renderKnobs();
  $('speed').value = String(speed);
  time = openingTime;
  showTime();
  setPlaying(playing);
  setState('loading', 'Opening the catalog…');
  try {
    config = await loadConfig();
    applyConfig();
    const catalog = await fetchJson('/catalog.json');
    if (!Array.isArray(catalog)) throw new Error('The catalog is not a list of works');
    works = [NATIVE, ...catalog.filter((entry) =>
      KINDS.has(entry?.kind) && typeof entry.id === 'string' && entry.id !== NATIVE.id)];
  } catch (error) {
    console.error(error);
    setState('error', 'The catalog could not be opened.');
    return;
  }
  byId = new Map(works.map((entry) => [entry.id, entry]));
  route();
}

start();
