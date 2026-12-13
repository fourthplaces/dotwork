// Filament gallery viewer: one painting at a time, controls outside it, a strip of the rest below.
// With ?capture there is no UI and no animation loop: a caller awaits window.ready, then awaits
// window.gallery.render(id, t, look, opts). Times are seconds.
import { strokePainter } from '../../../src/index.js';
import { FILTERS, FILTER_GROUPS } from '../filters.js';
import { MAX_STEP } from './history.js';
import { PHOTOS, PHOTO_LAYERS } from './photo-list.js';
import { PHOTO_LOOKS } from './photo-looks.js';
import { IDS, PHOTO, makeScene } from './scenes.js';

const WIDTH = 960, HEIGHT = 720;
const GROUND = '#0a0f1f';
const ORIGINAL_LOOKS = ['Filament', 'Oil', 'Dots'];
const LOOKS = PHOTO ? [...ORIGINAL_LOOKS, ...PHOTO_LOOKS] : ORIGINAL_LOOKS;
// The photos edition's style list, in groups; previous and next go through it in this order.
const STYLE_MENU = [
  { label: 'Gallery', keys: ORIGINAL_LOOKS },
  ...FILTER_GROUPS.map(({ label, keys }) => ({ label, keys: keys.filter((key) => PHOTO_LOOKS.includes(key)) }))
    .filter(({ keys }) => keys.length),
];
const STYLE_ORDER = STYLE_MENU.flatMap(({ keys }) => keys);
const lookName = (look) => (ORIGINAL_LOOKS.includes(look) ? look : FILTERS[look].label);
const SPEED = 0.65, STEP = 1 / 30;
// The paintings that live on past their authored duration, and those with clouds to choose.
const LIVING = new Set(PHOTO ? IDS : ['Bend', 'Gust']);
const CLOUDY = PHOTO ? new Set(['Prairie']) : LIVING;
const CLOUDS = { air: 'Air', drift: 'Drift', off: 'Off' };
const cloudsOf = (clouds) => (Object.hasOwn(CLOUDS, clouds) ? clouds : 'air');
const TITLES = {
  Boat: 'The Little Mariner', Glass: 'Sea Glass', Gust: 'September Wheat', Falls: 'The Falls',
  Bend: 'The Bend', Lace: 'Foam Lace', Ember: 'Embers', Sound: 'Moonlit Sound', Veil: 'Northern Lights',
  ...Object.fromEntries(PHOTOS.map(([id, title]) => [id, title])),
};
const LAYER_NAMES = {
  sky: 'Sky', branches: 'Branches', leaves: 'Leaves', rocks: 'Rocks', foliage: 'Foliage',
  fall: 'Falling water', spray: 'Spray', outflow: 'Outflow', granite: 'Granite', trees: 'Trees',
  river: 'River', reflections: 'Reflections', clouds: 'Clouds', field: 'Field', blades: 'Grass blades',
};

const CSS = `
*{box-sizing:border-box}
html,body{margin:0;height:100%;background:${GROUND};color:#e9e0cc;font:13px/1.3 system-ui,-apple-system,"Segoe UI",sans-serif}
[hidden]{display:none!important}
.gallery{display:flex;flex-direction:column;gap:12px;height:100vh;height:100dvh;overflow:auto;padding:14px max(16px,env(safe-area-inset-right)) calc(12px + env(safe-area-inset-bottom)) max(16px,env(safe-area-inset-left))}
.top,.bottom,.strip{width:100%;max-width:1100px;margin:0 auto;flex:none}
.top{display:grid;grid-template-columns:1fr auto 1fr;align-items:center;gap:8px 16px}
.index{color:#7f89a6;font-variant-numeric:tabular-nums;letter-spacing:.16em;font-size:11px;white-space:nowrap}
.name{display:flex;align-items:center;gap:10px;justify-self:center}
h1{margin:0;min-width:11em;text-align:center;font:italic 400 21px/1.2 Georgia,"Times New Roman",serif;color:#f3e8ce;letter-spacing:.02em}
.looks{justify-self:end;display:flex;border:1px solid #26304c;border-radius:999px;padding:2px}
button{font:inherit;color:inherit;background:transparent;border:1px solid #26304c;border-radius:999px;min-height:32px;padding:0 13px;cursor:pointer}
button:hover{border-color:#8b7446}
button[aria-pressed=true]{background:#d9a54a;border-color:#d9a54a;color:#121524}
.looks button{border:0;min-height:28px;padding:0 12px}
.arrow{width:32px;padding:0;border-color:transparent;color:#a8b0c8;font-size:18px}
:focus-visible{outline:2px solid #f0c372;outline-offset:2px}
.stage{flex:1 0 auto;min-height:min(72vw,46vh);position:relative}
.stage canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;transition:opacity .25s}
.stage[aria-busy=true] canvas{opacity:.25}
.alert{position:absolute;inset:auto 0 0;margin:0;text-align:center;color:#f0b9a0}
.bottom{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:8px 16px;color:#8f99b5}
.transport{flex:1 1 300px;display:flex;align-items:center;gap:10px}
.transport button{min-width:76px}
.transport input{flex:1;min-width:0}
output{font-variant-numeric:tabular-nums;min-width:6ch;text-align:right}
label{display:flex;align-items:center;gap:8px}
label input{width:88px}
label output{min-width:4ch}
input[type=range]{accent-color:#d9a54a}
select{font:inherit;color:#e9e0cc;background:${GROUND};border:1px solid #26304c;border-radius:999px;min-height:32px;padding:0 10px;cursor:pointer}
select:hover{border-color:#8b7446}
.strip{display:flex;gap:8px;overflow-x:auto;padding:3px;scrollbar-width:thin;scrollbar-color:#26304c transparent}
.thumb{flex:1 0 76px;aspect-ratio:4/3;min-height:0;padding:0;border:2px solid transparent;border-radius:4px;overflow:hidden;background:#121930;opacity:.7}
.thumb:hover{opacity:1}
.thumb[aria-current=true]{border-color:#e8ad45;opacity:1}
.thumb img{display:block;width:100%;height:100%;object-fit:cover}
.thumb span{display:block;padding:4px;font:italic 11px/1.2 Georgia,serif;color:#cfc4aa}
.bare>:not(.stage){display:none!important}
.bare .stage{min-height:0}
@media (max-width:620px){
.gallery{gap:10px;padding-top:10px}
.top{grid-template-columns:auto 1fr}
.name{grid-row:2;grid-column:1/-1}
h1{min-width:0;flex:1}
.stage{flex:0 0 auto;min-height:0;aspect-ratio:4/3;margin:auto -8px}
button,select{min-height:36px}
.arrow{width:40px}
.transport{flex-basis:100%}
.strip{margin-top:auto}
.thumb{flex:0 0 82px}
}
@media (prefers-reduced-motion:reduce){.stage canvas{transition:none}}
.pair{display:flex;align-items:center;justify-content:center;gap:16px;container-type:size}
.plate{flex:none;margin:0;width:min(calc(50cqw - 8px),calc((100cqh - 28px) * 4 / 3))}
.frame{position:relative;aspect-ratio:4/3}
.frame img{display:block;width:100%;height:100%}
figcaption{height:28px;padding-top:8px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;text-align:center;font-size:11px;color:#7f89a6}
figcaption a{color:#a8b0c8;text-underline-offset:2px}
.solo .source{display:none}
.solo .plate{width:min(100cqw,calc((100cqh - 28px) * 4 / 3))}
.bare .source,.bare figcaption{display:none}
.bare .plate{width:min(100cqw,calc(100cqh * 4 / 3))}
.photos .thumb{flex:1 0 180px;aspect-ratio:auto;height:48px;display:flex;align-items:center;gap:10px;text-align:left}
.photos .thumb img{flex:none;width:60px}
.photos .thumb span{font-size:13px}
[data-layers]{font-variant-numeric:tabular-nums}
[data-layers][data-filtered]{border-color:#d9a54a;color:#f0c372}
.panel{position:fixed;z-index:2;width:min(240px,calc(100vw - 16px));overflow:auto;overscroll-behavior:contain;padding:10px 12px;background:rgba(14,20,40,.95);color:#e9e0cc;border:1px solid #26304c;border-radius:12px;box-shadow:0 8px 28px rgba(0,0,0,.5)}
.panel h2{margin:0 0 4px;font:italic 400 15px/1.2 Georgia,"Times New Roman",serif;color:#f3e8ce}
.layer{display:flex;align-items:center;gap:8px}
.layer label{flex:1;min-height:36px;cursor:pointer}
.layer label input{flex:none;width:18px;height:18px;margin:0;accent-color:#d9a54a}
.layer button{min-height:30px;font-size:12px}
.panel [data-all]{width:100%;margin-top:6px}
@media (max-width:620px){
.pair{flex-direction:column;aspect-ratio:auto;margin:auto 0;container-type:inline-size}
.pair .plate{width:100%}
}
.picker{justify-self:end;display:flex;align-items:center;min-width:0;max-width:100%;border:1px solid #26304c;border-radius:999px;padding:2px}
.picker button{flex:none;width:30px;min-height:28px;padding:0;border:0;color:#a8b0c8;font-size:18px}
.picker select{width:12em;min-width:0;min-height:28px;border:0;text-align:center;text-align-last:center;text-overflow:ellipsis}
@media (max-width:900px){
.photos .top{grid-template-columns:auto minmax(0,1fr)}
.photos .name{grid-row:2;grid-column:1/-1}
}
@media (max-width:620px){
.picker button{width:40px;min-height:36px}
.picker select{min-height:36px}
}
`;

const clamp = (value, fallback, min, max) => {
  const n = Number(value ?? fallback);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback;
};

const canvas = document.createElement('canvas');
canvas.width = WIDTH;
canvas.height = HEIGHT;
// The painter sizes a canvas by its place on screen when it has one: hold the backing fixed.
Object.defineProperties(canvas, { clientWidth: { value: 0 }, clientHeight: { value: 0 } });

// Only the scene last asked for is kept, so only one is ever held.
let kept = null;
function sceneOf(id) {
  if (kept?.id !== id) {
    const entry = { id, made: Promise.resolve().then(() => makeScene(id)) };
    // A scene that failed to be made is tried again when next asked for.
    entry.made.catch(() => { if (kept === entry) kept = null; });
    kept = entry;
  }
  return kept.made;
}

const lookOf = (look) => (LOOKS.includes(look) ? look : 'Filament');

function capture(painter) {
  // Calls are taken in turn, so each is answered with its own painting.
  let queue = Promise.resolve();
  window.gallery = {
    render(id, t, look = 'Filament', opts = {}) {
      const answer = queue.then(async () => {
        if (!IDS.includes(id)) throw new Error(`No painting called ${id}`);
        const scene = await sceneOf(id);
        const worn = lookOf(look);
        const end = scene.ambient ? Infinity : scene.duration;
        const hold = Number.isFinite(opts.hold) ? clamp(opts.hold, 0, 0, end) : null;
        const skyTrail = Number.isFinite(opts.skyTrail) ? clamp(opts.skyTrail, 0.5, 0, 1) : undefined;
        scene.paint(painter, Number.isFinite(t) ? t : 0, worn, {
          vibration: clamp(opts.vibration, 1, 0, 2), hold, skyTrail, clouds: cloudsOf(opts.clouds),
          hidden: Array.isArray(opts.hidden) ? opts.hidden : [],
          // A test of a running sequence asks for it; otherwise each capture stands alone.
          continuous: opts.continuous === true,
        });
        return canvas.toDataURL('image/jpeg', 0.97);
      });
      queue = answer.catch(() => {});
      return answer;
    },
  };
}

function show(painter) {
  const style = document.createElement('style');
  style.textContent = CSS;
  document.head.append(style);

  const root = document.createElement('main');
  root.className = PHOTO ? 'gallery photos' : 'gallery';
  root.innerHTML = `<header class="top">
<span class="index" data-index></span>
<div class="name"><button type="button" class="arrow" data-step="-1" aria-label="Previous painting">&#8249;</button>
<h1 aria-live="polite"></h1>
<button type="button" class="arrow" data-step="1" aria-label="Next painting">&#8250;</button></div>
${PHOTO ? `<div class="picker" role="group" aria-label="Style">
<button type="button" data-cycle="-1" aria-label="Previous style" title="Previous style ([)">&#8249;</button>
<select data-style aria-label="Style">${STYLE_MENU.map(({ label, keys }) => `<optgroup label="${label.replaceAll('&', '&amp;')}">${keys.map((key) => `<option value="${key}">${lookName(key)}</option>`).join('')}</optgroup>`).join('')}</select>
<button type="button" data-cycle="1" aria-label="Next style" title="Next style (])">&#8250;</button></div>`
    : `<div class="looks" role="group" aria-label="Look">${LOOKS.map((name) => `<button type="button" data-look="${name}">${name}</button>`).join('')}</div>`}
</header>
<div class="stage"></div>
<div class="bottom">
<div class="transport"><button type="button" data-play></button>
<button type="button" data-restart title="Go back to the beginning">Restart</button>
<input type="range" data-time aria-label="Time" min="0" step="0.01" value="0"><output data-clock></output></div>
<button type="button" data-hold title="Stop the scene; strokes and dots go on quivering">Hold scene</button>
${PHOTO ? '<button type="button" data-compare aria-pressed="true" title="Show the photograph beside the painting">Compare</button>' : ''}
${PHOTO ? `<div class="layers"><button type="button" data-layers aria-haspopup="dialog" aria-expanded="false" aria-controls="layer-panel">Layers</button>
<div class="panel" id="layer-panel" role="dialog" aria-labelledby="layer-title" hidden><h2 id="layer-title">Particle layers</h2>
<div data-rows></div><button type="button" data-all>Show all</button></div></div>` : ''}
<label data-vibration>Vibration<input type="range" min="0" max="2" step="0.05" value="1"><output></output></label>
<label data-clouds>Clouds<select>${Object.entries(CLOUDS).map(([value, name]) => `<option value="${value}">${name}</option>`).join('')}</select></label>
<label data-sky-trail>Sky trails<input type="range" min="0" max="1" step="0.1" value="0.5"><output></output></label>
<label data-speed>Speed<input type="range" min="0.25" max="1.25" step="0.05" value="${SPEED}"><output></output></label>
</div>
<nav class="strip" aria-label="Paintings">${IDS.map((id) => `<button type="button" class="thumb" data-id="${id}" aria-label="${TITLES[id] ?? id}" title="${TITLES[id] ?? id}"></button>`).join('')}</nav>`;

  const $ = (selector) => root.querySelector(selector);
  const $$ = (selector) => [...root.querySelectorAll(selector)];
  const stage = $('.stage'), title = $('h1'), index = $('[data-index]');
  const play = $('[data-play]'), slider = $('[data-time]'), clockText = $('[data-clock]');
  const hold = $('[data-hold]'), thumbs = $$('.thumb');
  const vibrationInput = $('[data-vibration] input'), speedInput = $('[data-speed] input');
  const skyTrailInput = $('[data-sky-trail] input');
  const restart = $('[data-restart]'), cloudsInput = $('[data-clouds] select');
  const styleInput = $('[data-style]');
  const pageTitle = document.title;
  canvas.setAttribute('role', 'img');
  const embedded = (name) => document.getElementById(name)?.textContent.trim();
  // The photos edition hangs each photograph beside its painting, at the same size.
  let photograph = null, credit = null;
  if (PHOTO) {
    stage.classList.add('pair');
    stage.innerHTML = `<figure class="plate source"><div class="frame"><img alt=""></div>
<figcaption>Photograph · <a target="_blank" rel="noreferrer"></a></figcaption></figure>
<figure class="plate"><div class="frame"></div><figcaption>Live painting</figcaption></figure>`;
    photograph = stage.querySelector('img');
    credit = stage.querySelector('a');
    const compare = $('[data-compare]');
    compare.onclick = () => compare.setAttribute('aria-pressed', String(!root.classList.toggle('solo')));
  }
  (stage.querySelector('.plate:not(.source) .frame') ?? stage).append(canvas);
  document.body.append(root);

  const picture = (button, source) => {
    const image = new Image();
    image.alt = '';
    image.src = source;
    button.replaceChildren(image);
    if (PHOTO) {
      const name = document.createElement('span');
      name.textContent = TITLES[button.dataset.id];
      button.append(name);
    }
  };
  for (const button of thumbs) {
    const source = embedded(`thumb-${button.dataset.id}`) || (PHOTO && embedded(`art-${button.dataset.id}`));
    if (source) picture(button, source);
    else {
      const name = document.createElement('span');
      name.textContent = TITLES[button.dataset.id] ?? button.dataset.id;
      button.replaceChildren(name);
    }
  }

  const params = new URLSearchParams(location.search);
  const askedLook = params.get('look');
  let id = IDS.includes(params.get('scene')) ? params.get('scene') : PHOTO ? 'Green' : IDS[0];
  let look = lookOf(askedLook), scene = null, request = 0;
  // t is the scene's time. While held it stands, and the quiver's clock (t + lead) runs on; the
  // lead is kept after release and across looks, so the quiver does not jump.
  let t = 0, lead = 0, held = false, playing = true, last = null, dirty = false;
  // A seek, however short, is a cut for the next painting.
  let cut = false;
  let vibration = 1, speed = SPEED, skyTrail = 0.5, clouds = 'air';
  // The photograph's particle layers left out, and whose checkboxes are in the panel. A new array
  // on each change. In the photos edition hidden clouds are what the Clouds list calls Off.
  let hidden = [], layersOf = null;
  const layersButton = $('[data-layers]'), panel = $('.panel');
  const cloudsNow = () => (hidden.includes('clouds') ? 'off' : clouds);
  // How far a living painting's timeline reaches: whole durations, grown as time passes them.
  let reach = 0;

  const ended = () => scene !== null && !scene.ambient && !scene.loop && t >= scene.duration;
  const label = () => {
    play.textContent = playing ? 'Pause' : ended() && !held ? 'Replay' : 'Play';
  };
  const clock = () => {
    const duration = scene?.duration ?? 0;
    if (scene?.ambient) reach = Math.max(reach, duration, Math.ceil(t / duration) * duration);
    const max = scene?.ambient ? reach : duration;
    slider.max = String(max);
    slider.value = String(t);
    slider.setAttribute('aria-valuetext', `${t.toFixed(1)} of ${max} seconds`);
    clockText.textContent = `${t.toFixed(1)} s`;
  };
  const sync = () => {
    for (const b of $$('[data-look]')) b.setAttribute('aria-pressed', String(b.dataset.look === look));
    if (styleInput) styleInput.value = look;
    hold.setAttribute('aria-pressed', String(held));
    $('[data-vibration] output').textContent = vibration.toFixed(2);
    $('[data-speed] output').textContent = `${speed.toFixed(2)}×`;
    $('[data-sky-trail]').hidden = id !== 'Boat' || look === 'Dots';
    $('[data-sky-trail] output').textContent = `${skyTrail.toFixed(1)} s`;
    restart.hidden = !LIVING.has(id);
    $('[data-clouds]').hidden = !CLOUDY.has(id);
    cloudsInput.value = cloudsNow();
    if (PHOTO) syncLayers();
    document.title = LIVING.has(id) ? `${TITLES[id]} · Living edition` : pageTitle;
    canvas.setAttribute('aria-label', `${TITLES[id] ?? id}, painted in ${lookName(look)}`);
    label();
    dirty = true;
  };

  const shown = () => PHOTO_LAYERS[id].filter((layer) => !hidden.includes(layer));
  const syncLayers = () => {
    const all = PHOTO_LAYERS[id], visible = shown();
    for (const box of panel.querySelectorAll('input')) box.checked = visible.includes(box.value);
    for (const b of panel.querySelectorAll('[data-solo]')) {
      b.setAttribute('aria-pressed', String(visible.length === 1 && visible[0] === b.dataset.solo));
    }
    layersButton.textContent = `Layers ${visible.length}/${all.length}`;
    layersButton.title = visible.length ? `Showing ${visible.map((layer) => LAYER_NAMES[layer]).join(', ')}` : 'All layers hidden';
    layersButton.toggleAttribute('data-filtered', visible.length < all.length);
  };
  const hideLayers = (next) => {
    hidden = next;
    sync();
  };
  const buildLayers = () => {
    layersOf = id;
    hidden = [];
    $('[data-rows]').innerHTML = PHOTO_LAYERS[id].map((layer) => `<div class="layer">
<label><input type="checkbox" value="${layer}">${LAYER_NAMES[layer]}</label>
<button type="button" data-solo="${layer}" aria-label="Solo ${LAYER_NAMES[layer]}">Solo</button></div>`).join('');
  };
  // Below the button where it fits, so the painting stays clear; else above. Always on screen.
  const place = () => {
    if (!panel || panel.hidden) return;
    panel.style.maxHeight = '';
    const button = layersButton.getBoundingClientRect();
    const across = document.documentElement.clientWidth;
    const down = window.visualViewport?.height ?? innerHeight;
    const { width, height } = panel.getBoundingClientRect();
    const below = down - button.bottom - 16, above = button.top - 16;
    const under = height <= below || below > above;
    const room = Math.min(down - 16, Math.max(160, under ? below : above));
    const tall = Math.min(height, room);
    const top = under ? button.bottom + 8 : button.top - 8 - tall;
    panel.style.maxHeight = `${room}px`;
    panel.style.left = `${Math.max(8, Math.min(across - width - 8, button.right - width))}px`;
    panel.style.top = `${Math.max(8, Math.min(down - tall - 8, top))}px`;
  };
  const openPanel = (on) => {
    panel.hidden = !on;
    layersButton.setAttribute('aria-expanded', String(on));
    place();
  };

  const complain = (error) => {
    $('.alert')?.remove();
    const message = document.createElement('p');
    message.className = 'alert';
    message.setAttribute('role', 'alert');
    message.textContent = `The painting could not be shown: ${error.message}`;
    stage.append(message);
    stage.removeAttribute('aria-busy');
  };
  const paint = () => {
    dirty = false;
    try {
      // The world is painted at t, held or not; only the quiver goes by t + lead.
      scene.paint(painter, t + lead, look, {
        vibration, hold: t, skyTrail, clouds: cloudsNow(), hidden, continuous: true, cut,
      });
      cut = false;
      // A thumbnail the page did not bring is taken from the painting once it has been seen.
      const button = thumbs.find((b) => b.dataset.id === id);
      if (!hidden.length && !button.querySelector('img')) {
        const small = document.createElement('canvas');
        small.width = 160;
        small.height = 120;
        small.getContext('2d').drawImage(canvas, 0, 0, 160, 120);
        picture(button, small.toDataURL('image/jpeg', 0.85));
      }
    } catch (error) {
      scene = null;
      complain(error);
    }
  };

  // Resolves when the asked painting is on the canvas, or a later ask has taken its place.
  const open = async (next) => {
    const mine = ++request;
    id = next;
    // A pause made by a one-way scene reaching its end does not carry to the next one.
    if (ended()) playing = true;
    scene = null;
    t = lead = reach = 0;
    held = false;
    last = null;
    const at = IDS.indexOf(id);
    title.textContent = TITLES[id] ?? id;
    index.textContent = `${String(at + 1).padStart(2, '0')} / ${String(IDS.length).padStart(2, '0')}`;
    for (const b of thumbs) b.setAttribute('aria-current', String(b.dataset.id === id));
    thumbs[at].scrollIntoView({ block: 'nearest', inline: 'nearest' });
    stage.setAttribute('aria-busy', 'true');
    if (PHOTO) {
      const [, name, author, page] = PHOTOS[at];
      photograph.src = embedded(`art-${id}`);
      photograph.alt = `${name}, photograph by ${author}`;
      credit.textContent = `${author}, Wikimedia Commons`;
      credit.href = page;
    }
    $('.alert')?.remove();
    if (PHOTO && layersOf !== id) buildLayers();
    sync();
    place();
    clock();
    // Let the choice show before a scene is made, and pass over those already left behind.
    await new Promise((resolve) => setTimeout(resolve, 30));
    if (mine !== request) return;
    try {
      const made = await sceneOf(id);
      if (mine !== request) return;
      scene = made;
      clock();
      label();
      paint();
      if (scene) stage.removeAttribute('aria-busy');
    } catch (error) {
      if (mine === request) complain(error);
    }
  };
  const step = (by) => open(IDS[(IDS.indexOf(id) + by + IDS.length) % IDS.length]);

  const seek = (to) => {
    if (!scene) return;
    const next = Math.min(scene.ambient ? Infinity : scene.duration, Math.max(0, to));
    // A held scene moves to the sought time and stays held; the quiver keeps its own clock.
    if (held) lead += t - next;
    t = next;
    clock();
    label();
    cut = true;
    dirty = true;
  };
  const toggle = () => {
    // While held, Play only sets the quiver going again; it does not replay.
    if (!playing && !held && ended()) {
      seek(0);
      playing = true;
    } else playing = !playing;
    sync();
  };

  for (const b of $$('[data-step]')) b.onclick = () => step(Number(b.dataset.step));
  for (const b of thumbs) b.onclick = () => { if (b.dataset.id !== id || !scene) open(b.dataset.id); };
  for (const b of $$('[data-look]')) {
    b.onclick = () => {
      look = b.dataset.look;
      sync();
    };
  }
  // A change of style leaves the time, play and hold as they are.
  const cycleStyle = (by) => {
    look = STYLE_ORDER[(STYLE_ORDER.indexOf(look) + by + STYLE_ORDER.length) % STYLE_ORDER.length];
    sync();
  };
  for (const b of $$('[data-cycle]')) b.onclick = () => cycleStyle(Number(b.dataset.cycle));
  if (styleInput) {
    styleInput.onchange = () => {
      look = lookOf(styleInput.value);
      sync();
    };
  }
  play.onclick = toggle;
  // Play or pause and hold stay as they are.
  restart.onclick = () => {
    reach = 0;
    seek(0);
  };
  cloudsInput.onchange = () => {
    const chosen = cloudsOf(cloudsInput.value);
    if (!PHOTO) clouds = chosen;
    else {
      // Off is the hidden clouds layer; Air and Drift bring it back.
      hidden = hidden.filter((layer) => layer !== 'clouds');
      if (chosen === 'off') hidden.push('clouds');
      else clouds = chosen;
    }
    sync();
  };
  // A browser may restore the choice across a reload.
  cloudsInput.value = clouds;
  if (PHOTO) {
    const holder = $('.layers');
    layersButton.onclick = () => openPanel(panel.hidden);
    panel.onchange = ({ target }) => {
      const rest = hidden.filter((layer) => layer !== target.value);
      hideLayers(target.checked ? rest : [...rest, target.value]);
    };
    panel.onclick = ({ target }) => {
      if (target.matches('[data-all]')) hideLayers([]);
      else if (target.matches('[data-solo]')) {
        // Solo again on the only layer showing brings the others back.
        const only = target.dataset.solo, visible = shown();
        const already = visible.length === 1 && visible[0] === only;
        hideLayers(already ? [] : PHOTO_LAYERS[id].filter((layer) => layer !== only));
      }
    };
    // A press or a tab elsewhere puts the panel away.
    addEventListener('pointerdown', (event) => {
      if (!panel.hidden && !holder.contains(event.target)) openPanel(false);
    });
    holder.addEventListener('focusout', ({ relatedTarget }) => {
      if (relatedTarget && !holder.contains(relatedTarget)) openPanel(false);
    });
    addEventListener('resize', place);
    root.addEventListener('scroll', place);
  }
  hold.onclick = () => {
    if (!scene) return;
    held = !held;
    sync();
  };
  slider.oninput = () => seek(Number(slider.value));
  vibrationInput.oninput = () => { vibration = Number(vibrationInput.value); sync(); };
  speedInput.oninput = () => { speed = Number(speedInput.value); sync(); };
  skyTrailInput.oninput = () => { skyTrail = Number(skyTrailInput.value); sync(); };

  addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key === 'escape' && panel && !panel.hidden) {
      openPanel(false);
      layersButton.focus();
      event.preventDefault();
      return;
    }
    if (key === 'h') {
      if (!event.repeat) {
        root.classList.toggle('bare');
        place();
      }
      event.preventDefault();
      return;
    }
    // Inside the layer panel the keys are its own.
    if (event.target.closest?.('.panel')) return;
    // Sliders and the cloud list keep their own keys, and buttons their space and enter.
    if (event.target.closest?.('input, select')) return;
    if (PHOTO && (key === '[' || key === ']')) cycleStyle(key === '[' ? -1 : 1);
    else if (key === ' ' && !event.target.closest?.('button')) {
      if (!event.repeat && scene) toggle();
    } else if (key === 'arrowleft' || key === 'arrowright') {
      const by = key === 'arrowleft' ? -1 : 1;
      if (event.shiftKey) {
        playing = false;
        seek(t + by * STEP);
        label();
      } else step(by);
    } else if (/^[1-9]$/.test(key) && IDS[key - 1]) open(IDS[key - 1]);
    else return;
    event.preventDefault();
  });

  const tick = (now) => {
    // Never a longer step than history.js takes for motion, even from a stall at the top speed.
    const passed = last === null ? 0 : Math.min(MAX_STEP, Math.min(0.1, Math.max(0, now - last) / 1000) * speed);
    last = now;
    if (scene && playing && passed > 0) {
      if (held) lead += passed;
      else if (scene.ambient) t += passed;
      else if (scene.loop) t = (t + passed) % scene.duration;
      else {
        t = Math.min(scene.duration, t + passed);
        if (ended()) {
          playing = false;
          label();
        }
      }
      clock();
      dirty = true;
    }
    if (scene && dirty) paint();
    requestAnimationFrame(tick);
  };

  requestAnimationFrame(tick);
  return open(id);
}

async function start() {
  const painter = strokePainter(canvas);
  if (new URLSearchParams(location.search).has('capture')) capture(painter);
  else await show(painter);
}

window.ready = start();
window.ready.catch((error) => {
  const message = document.createElement('p');
  message.setAttribute('role', 'alert');
  message.style.cssText = 'color:#e9e0cc;font:14px system-ui,sans-serif;padding:24px';
  message.textContent = `The gallery could not be shown: ${error.message}`;
  document.body.append(message);
});
