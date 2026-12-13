// Undertow viewer: the Brushwork painter over the surf, with a slim control bar under the art.
// With ?capture there is no UI and no animation loop: a caller awaits window.ready, then drives
// window.shoal.render(t, look, controls). Scene times are physical seconds.
// start(source, impact, title) with an impact factory (see tide.js) shows the Rockfall study
// instead, or the study named by title. A recorded ocean plays once and holds, with Replay.
// A scene with editions adds a row of them under the picture (keys 1..n, ?edition=0..n-1), and Repeat.
// One that can orbit (Crest) adds the Angle slider and starts with Repeat on.
// A scene with a single edition (Current) has no row: it gets an Original button to hold instead, and
// time stands still while comparing. One that breaks (Undercurrent) adds the Break slider and a Peak
// button, which pauses at the original's pose. A suspended one (Suspended) starts with Repeat on,
// its time wrapping without a pause at the seam. A directional one has the Stroke slider in place of
// Foam.
import { strokePainter, STYLES } from '../../../src/index.js';
import { FILTERS } from '../filters.js';
import { tide } from './tide.js';

const WIDTH = 1200, HEIGHT = 900, ART_W = 960, ART_H = 720;
const DURATION = 12, STEP = 1 / 30, PEAK = 4;
const LOOKS = ['Original', 'Dots', 'Gouache', 'Oil'];
const SLIDERS = [['height', 'Height', 0.6, 1.08], ['peel', 'Peel', 0, 1.4], ['foam', 'Foam', 0.3, 1.4]];
// Camera positions for a study that has one: [name, yaw, elevation] in degrees. The first is home.
const CAMERAS = [['Headland', -29, 15], ['Head on', 0, 15], ['Far point', 30, 18], ['Low rocks', -38, 10]];

const CSS = `
*{box-sizing:border-box}
html,body{margin:0;height:100%;background:#0a1220;color:#c9d6e8;font:13px/1.2 system-ui,-apple-system,"Segoe UI",sans-serif}
.undertow{display:flex;flex-direction:column;height:100vh;height:100dvh}
.stage{flex:1;min-height:0;position:relative}
.stage>*{position:absolute;inset:0;width:100%;height:100%;object-fit:contain}
.stage>[hidden]{display:none}
.bar{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:8px 12px;padding:8px 14px calc(8px + env(safe-area-inset-bottom));background:#0e192b;border-top:1px solid #1d2d48}
.bar b{font-weight:500;letter-spacing:.18em;text-transform:uppercase;font-size:12px;color:#f0e6d6}
.bar button,.bar select{font:inherit;color:inherit;background:#132139;border:1px solid #263a5a;border-radius:6px;height:32px;padding:0 10px;cursor:pointer}
.bar button:hover,.bar select:hover{border-color:#4a6590}
.bar :focus-visible{outline:2px solid #e3a46b;outline-offset:1px}
.bar input{accent-color:#e3955a;min-width:0}
.bar .time{flex:1 1 220px;display:flex;align-items:center;gap:8px}
.bar .time input{flex:1}
.bar output{font-variant-numeric:tabular-nums;color:#8fa3c2;min-width:6ch;text-align:right}
.bar label{display:flex;align-items:center;gap:6px;color:#8fa3c2}
.bar label input{width:84px}
`;

// Added only for a scene with editions.
const EDITION_CSS = `
.editions{display:flex;flex-wrap:wrap;justify-content:center;gap:6px;padding:7px 10px;background:#0b1526;border-top:1px solid #1d2d48}
.editions button{font:inherit;color:#aebdd6;background:transparent;border:1px solid #263a5a;border-radius:999px;min-height:32px;padding:0 14px;cursor:pointer}
.editions button span{font-variant-numeric:tabular-nums;font-size:11px;opacity:.6;margin-right:7px}
.editions button:hover{border-color:#8d7a4e;color:#f0e6d6}
.editions button[aria-pressed=true]{background:#d9bd7a;border-color:#d9bd7a;color:#14100a}
.editions :focus-visible{outline:2px solid #e3a46b;outline-offset:2px}
.bar [data-repeat][aria-pressed=true]{border-color:#d9bd7a;color:#d9bd7a}
@media (max-width:560px){
.editions{display:grid;grid-template-columns:repeat(3,1fr);gap:5px;padding:6px 8px}
.editions button{padding:0 4px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.editions button span{margin-right:4px}
.bar{gap:6px;padding-left:8px;padding-right:8px}
.bar b{display:none}
.bar .time{flex-basis:160px}
.bar label input{width:64px}
}
`;
// What each edition is, for its button's tip.
const TIPS = {
  Curls: 'Waves that roll over into curls', Swell: 'The long body of the sea', Salt: 'Spray and grain',
  Ribbons: 'Flowing bands of current', Still: 'A quiet reading of the water', Constellation: 'Points of light on the tide',
  Crest: 'The wave rising and curling over along your gesture', Paths: 'The paths the water travels',
  Sunset: 'The wave in evening light',
};

// The edition asked for in the address (?edition=0..n-1), else the last: Curls, or Crest.
function asked(count) {
  const value = new URLSearchParams(location.search).get('edition');
  return /^\d+$/.test(value ?? '') && Number(value) < count ? Number(value) : count - 1;
}

async function load(source) {
  const bytes = Uint8Array.from(atob(source.slice(source.indexOf(',') + 1)), (c) => c.charCodeAt(0));
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
  const art = document.createElement('canvas');
  art.width = ART_W;
  art.height = ART_H;
  const context = art.getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0, ART_W, ART_H);
  bitmap.close();
  return art;
}

function make(art, impact) {
  const scene = tide(art.getContext('2d').getImageData(0, 0, ART_W, ART_H).data, impact);
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  // The painter sizes a canvas by its place on screen when it has one: hold the backing fixed.
  Object.defineProperties(canvas, { clientWidth: { value: 0 }, clientHeight: { value: 0 } });
  const painter = strokePainter(canvas);
  // No trails or time-varying grain in any look: a frame depends only on its time.
  const still = { trail: 0, twinkle: 0, accumulate: 0 };
  const looks = {
    Dots: { ...STYLES.painted, ...still, ground: scene.dotsGround },
    Gouache: {
      ...STYLES.brushed, big: 1, strength: 1.3, dab: 0.7, bristles: 6,
      vivid: 1.08, dry: 0.45, longest: 7, grain: 0.45, ...still, ground: scene.ground,
    },
    Oil: { ...FILTERS.maple.wear, ...still, ground: scene.ground },
  };
  // Editions differ by their particles: no repainting pass over them, and less evening of size and
  // strength, so dots stay dots and ribbons stay ribbons.
  // The sea studies also keep the maple brush as it was, as a look of its own to compare against.
  if (scene.editions) {
    looks.Maple = { ...looks.Oil };
    Object.assign(looks.Oil, { painterly: 0, relief: 0.3, paper: 0.08, vary: 0.2, wideBy: 1.1, strength: 1.15 });
  }
  // Veil's soft ribbon takes a slightly gentler bristle.
  if (scene.editions?.[0] === 'Veil') Object.assign(looks.Oil, { grain: 0.53, dry: 0.52 });
  // A directed painting's Oil takes its paint relief from the control `impasto` (0..1): the Oil's
  // relief and paper in proportion, both off at 0. Veil starts flat.
  const impasto = scene.directional ? (scene.editions?.[0] === 'Veil' ? 0 : looks.Oil.relief) : null;
  let worn = null;
  const paint = (t, look = 'Oil', controls = {}) => {
    const name = Object.hasOwn(looks, look) ? look : 'Oil';
    let wear = looks[name], key = name;
    if (impasto !== null && name === 'Oil') {
      const asked = Number(controls.impasto ?? impasto);
      const amount = Number.isFinite(asked) ? Math.min(1, Math.max(0, asked)) : impasto;
      wear = { ...wear, relief: amount, paper: wear.paper * (amount / wear.relief) };
      key = `${name} ${amount}`;
    }
    if (key !== worn) {
      painter.wear(wear);
      worn = key;
    }
    // Resets the painterly history, so a jump in time leaves no ghost of the last frame.
    painter.setTransparent(false);
    painter.setClock(t);
    painter.paint(scene.frame(t, name, controls));
  };
  return { canvas, paint, depth: scene.depth, ocean: scene.ocean, camera: scene.camera, editions: scene.editions, orbit: scene.orbit, breaking: scene.breaking, suspended: scene.suspended, relief: scene.relief, directional: scene.directional, impasto };
}

// Studies loop; a recording holds at its ends.
const within = (t, ocean) => (ocean ? Math.min(DURATION, Math.max(0, t)) : ((t % DURATION) + DURATION) % DURATION);

// The reference itself, at the size of the painted frames.
function original(art) {
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  canvas.getContext('2d').drawImage(art, 0, 0, WIDTH, HEIGHT);
  return canvas;
}

function show({ canvas, paint, depth, ocean, camera, editions, orbit, breaking, suspended, relief, directional, impasto }, source, impact, title) {
  const slow = impact && !ocean;
  const pace = slow ? 0.75 : 1;
  const speeds = slow ? [0.5, 0.75, 1, 1.5] : [0.5, 1, 1.5];
  // [key, name, min, max, help, default = 1]
  const ranges = ocean ? SLIDERS.filter(([key]) => key === 'foam')
    : impact ? [...SLIDERS, ['impact', 'Impact', 0, 1.4, '0 lets the wave pass through the rocks']] : [...SLIDERS];
  if (directional) ranges.splice(ranges.findIndex(([key]) => key === 'foam'), 1, ['stroke', 'Stroke', 0, 1.6, 'How long the strokes are; 0 leaves dabs']);
  if (editions) ranges.unshift(['motion', 'Motion', 0, 1.6, 'How far the particles move']);
  if (orbit) ranges.push(['angle', 'Angle', -38, 38, 'Turn the wave about its upright axis, in degrees', 0]);
  if (breaking) ranges.push(['break', 'Break', 0, 1.3, '0 keeps only the currents within the original pose']);
  if (relief) ranges.push(['relief', 'Depth', 0, 1.6, 'How depth affects the color, size and travel of the paint']);
  if (directional) ranges.push(['impasto', 'Paint relief', 0, 1, 'Raised paint and paper grain, in the Oil look only; 0 is flat', impasto]);
  // Displayed order: the last edition (Curls, or Crest) first. The number keys follow it.
  const order = editions ? [editions.length - 1, ...editions.slice(0, -1).keys()] : [];
  if (depth) ranges.push(['view', 'View', -1, 1, 'Move across the cove to see depth', 0]);
  if (camera) {
    const [, yaw, elevation] = CAMERAS[0];
    ranges.push(['yaw', 'Angle', -42, 42, 'Swing the camera around the cove', yaw],
      ['elevation', 'Height', 10, 24, 'Raise or lower the camera', elevation]);
  }
  const looks = editions ? [...LOOKS, 'Maple'] : LOOKS;
  let t = 0, look = 'Oil', painted = 'Oil', held = null, rate = pace;
  let playing = true, last = null, dirty = true;
  const defaults = Object.fromEntries(ranges.map(([key, , , , , value = 1]) => [key, value]));
  const controls = { ...defaults };
  if (editions) controls.edition = asked(editions.length);
  let repeat = Boolean(orbit || suspended);

  const style = document.createElement('style');
  style.textContent = editions ? CSS + EDITION_CSS : CSS;
  document.head.append(style);
  const root = document.createElement('main');
  root.className = 'undertow';
  const stage = document.createElement('div');
  stage.className = 'stage';
  const image = new Image();
  image.src = source;
  image.alt = 'Original reference';
  image.hidden = true;
  image.style.objectFit = 'contain';
  stage.append(canvas, image);

  const bar = document.createElement('div');
  bar.className = 'bar';
  bar.innerHTML = `<b></b>
<button type="button" data-play></button>
<span class="time"><input type="range" data-time aria-label="Time" min="0" max="${DURATION}" step="any"><output></output></span>
<select data-look aria-label="Look (B toggles dots, hold O for original)">${looks.map((name) => `<option${name === look ? ' selected' : ''}>${name}</option>`).join('')}</select>
<select data-speed aria-label="Speed">${speeds.map((v) => `<option value="${v}"${v === pace ? ' selected' : ''}>${v}×</option>`).join('')}</select>
${camera ? `<select data-camera aria-label="Camera position">${CAMERAS.map(([name], i) => `<option value="${i}">${name}</option>`).join('')}<option value="" hidden>Custom</option></select>\n` : ''}${ranges.map(([key, name, min, max, help]) =>`<label${help ? ` title="${help}"` : ''}>${name}<input type="range" data-control="${key}" min="${min}" max="${max}" step="0.01" value="${defaults[key]}"></label>`).join('')}
<button type="button" data-reset title="Reset (R)">Reset</button>`;
  bar.querySelector('b').textContent = title ?? (impact ? 'Rockfall' : 'Undertow');
  root.append(stage, bar);
  document.body.append(root);

  let choose = () => {};
  const single = editions?.length === 1;
  if (editions && !single) {
    const row = document.createElement('nav');
    row.className = 'editions';
    row.setAttribute('aria-label', 'Edition');
    const buttons = order.map((edition, i) => {
      const button = document.createElement('button');
      const number = document.createElement('span');
      const name = editions[edition];
      button.type = 'button';
      number.textContent = String(i + 1);
      button.append(number, name);
      button.title = `${TIPS[name] ?? name} (${i + 1})`;
      button.setAttribute('aria-pressed', String(edition === controls.edition));
      button.onclick = () => { choose(edition); button.blur(); };
      return button;
    });
    // Only the picture changes: time and playing are left as they are.
    choose = (edition) => {
      controls.edition = edition;
      buttons.forEach((button, i) => button.setAttribute('aria-pressed', String(order[i] === edition)));
      dirty = true;
    };
    row.append(...buttons);
    root.insertBefore(row, bar);
  }
  if (editions) {
    const loop = document.createElement('button');
    loop.type = 'button';
    loop.dataset.repeat = '';
    loop.textContent = 'Repeat';
    loop.title = 'Replay from the start, again and again';
    loop.setAttribute('aria-pressed', String(repeat));
    loop.onclick = () => {
      repeat = !repeat;
      loop.setAttribute('aria-pressed', String(repeat));
      if (repeat && !playing && t >= DURATION) toggle();
      loop.blur();
    };
    bar.querySelector('[data-play]').after(loop);
  }

  const $ = (selector) => bar.querySelector(selector);
  const play = $('[data-play]'), slider = $('[data-time]'), time = $('output');
  const lookSelect = $('[data-look]'), speed = $('[data-speed]');
  const sliders = [...bar.querySelectorAll('[data-control]')];
  const preset = $('[data-camera]');
  const place = (key, value) => {
    $(`[data-control="${key}"]`).value = String(value);
    controls[key] = value;
    dirty = true;
  };

  const ended = () => ocean && t >= DURATION;
  const label = () => { play.textContent = playing ? 'Pause' : ended() ? 'Replay' : 'Play'; };
  const seek = (to) => { t = within(to, ocean); dirty = true; label(); };
  const toggle = () => {
    if (!playing && ended()) seek(0);
    playing = !playing;
    label();
  };
  const wear = (name) => {
    if (name !== 'Dots' && name !== 'Original') painted = name;
    look = lookSelect.value = name;
    const impastoSlider = $('[data-control="impasto"]');
    if (impastoSlider) impastoSlider.disabled = name !== 'Oil';
    dirty = true;
  };
  const reset = () => {
    for (const input of sliders) {
      input.value = String(defaults[input.dataset.control]);
      controls[input.dataset.control] = defaults[input.dataset.control];
    }
    if (preset) preset.value = '0';
    rate = pace;
    speed.value = String(pace);
    playing = true;
    label();
    wear('Oil');
    seek(0);
  };
  const compare = () => {
    if (held !== null) return;
    held = look;
    wear('Original');
  };
  const release = () => {
    if (held === null) return;
    const back = held;
    held = null;
    wear(back);
  };

  if (single) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = 'Original';
    button.title = 'Hold to see the original (O)';
    // A long press must not select text or open a menu, nor a drag scroll the page.
    Object.assign(button.style, { touchAction: 'none', userSelect: 'none', webkitUserSelect: 'none', webkitTouchCallout: 'none' });
    button.onpointerdown = (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      button.setPointerCapture(event.pointerId);
      compare();
    };
    button.onpointerup = button.onpointercancel = button.onlostpointercapture = button.onblur = release;
    button.oncontextmenu = (event) => event.preventDefault();
    // Held from the keyboard too: Space here compares, and does not also pause.
    button.onkeydown = (event) => {
      if (event.key !== ' ' && event.key !== 'Enter') return;
      event.preventDefault();
      event.stopPropagation();
      compare();
    };
    button.onkeyup = (event) => {
      if (event.key === ' ' || event.key === 'Enter') release();
    };
    $('[data-repeat]').after(button);

    if (breaking) {
      const peak = document.createElement('button');
      peak.type = 'button';
      peak.textContent = 'Peak';
      peak.title = 'Pause at the peak, to compare with the original';
      peak.onclick = () => {
        playing = false;
        seek(PEAK);
        peak.blur();
      };
      button.after(peak);
    }
  }

  play.onclick = () => { toggle(); play.blur(); };
  $('[data-reset]').onclick = (event) => { reset(); event.currentTarget.blur(); };
  slider.oninput = () => seek(ocean ? Number(slider.value) : Math.min(DURATION - 1e-4, Number(slider.value)));
  lookSelect.onchange = () => { held = null; wear(lookSelect.value); lookSelect.blur(); };
  speed.onchange = () => { rate = Number(speed.value); speed.blur(); };
  for (const input of sliders) {
    input.oninput = () => {
      const key = input.dataset.control;
      controls[key] = Number(input.value);
      if (preset && (key === 'yaw' || key === 'elevation')) preset.value = '';
      dirty = true;
    };
  }
  if (preset) {
    preset.onchange = () => {
      const [, yaw, elevation] = CAMERAS[Number(preset.value)];
      place('yaw', yaw);
      place('elevation', elevation);
      preset.blur();
    };
  }

  addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key === ' ') { if (!event.repeat) toggle(); }
    else if (key === 'b') { if (held === null) wear(look === 'Dots' ? painted : 'Dots'); }
    else if (key === 'o') compare();
    else if (key === 'r') reset();
    else if (editions && /^[1-9]$/.test(key) && Number(key) <= order.length) choose(order[Number(key) - 1]);
    else if (key === 'arrowleft' || key === 'arrowright') {
      // (the other sliders keep their own arrow keys)
      if (event.target.dataset?.control) return;
      playing = false;
      label();
      seek(t + (key === 'arrowleft' ? -STEP : STEP));
    } else return;
    event.preventDefault();
  });
  addEventListener('keyup', (event) => {
    if (event.key.toLowerCase() === 'o') release();
    else if (event.key === ' ') event.preventDefault();
  });
  addEventListener('blur', release);

  const tick = (now) => {
    // (a tab that was away resumes where it was)
    // A single study stands still while compared; playing is left set, and no time is owed after.
    if (playing && last !== null && !(single && held !== null)) {
      const next = t + Math.min(0.1, Math.max(0, now - last) / 1000) * rate;
      // A seamless loop carries the remainder over the seam.
      t = suspended && repeat ? next % DURATION : within(next, ocean);
      if (repeat && ended()) {
        t = 0;
        dirty = true;
      }
      if (ended()) {
        playing = false;
        label();
      }
      if (look !== 'Original') dirty = true;
      slider.value = String(t);
      time.textContent = `${t.toFixed(2)} s`;
    }
    last = now;
    if (dirty) {
      dirty = false;
      image.hidden = look !== 'Original';
      canvas.hidden = look === 'Original';
      if (look !== 'Original') paint(t, look, controls);
      slider.value = String(t);
      time.textContent = `${t.toFixed(2)} s`;
    }
    requestAnimationFrame(tick);
  };
  label();
  requestAnimationFrame(tick);
}

async function open(source, impact, title) {
  const art = await load(source);
  const made = make(art, impact);
  const { canvas, paint } = made;
  const reference = original(art);
  window.shoal = {
    duration: DURATION,
    render(t, look = 'Oil', controls = {}) {
      if (look === 'Original') return reference.toDataURL('image/jpeg', 0.97);
      paint(within(t, made.ocean), look, controls);
      return canvas.toDataURL('image/jpeg', 0.97);
    },
  };
  if (new URLSearchParams(location.search).has('capture')) document.body.append(canvas);
  else show(made, source, Boolean(impact), title);
}

export function start(source, impact = null, title) {
  window.ready = open(source, impact, title);
}
