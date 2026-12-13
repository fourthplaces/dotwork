// The Bend viewer: the tracing pipeline (sketch, illustration, peeled layers, Brushwork) on one
// 4:3 picture, with the controls under it. With ?capture there is no UI and no animation loop: a
// caller awaits window.ready, then drives window.bend.render(t, look, controls). Times are seconds.
import { strokePainter, STYLES } from '../../../src/index.js';
import { FILTERS } from '../filters.js';
import { makeBend } from './scene.js';

const WIDTH = 1200, HEIGHT = 900, ART_W = 960, ART_H = 720;
const DURATION = 18, STEP = 1 / 30, SPREAD = 0.65;
const GROUND = '#12100d';
const STAGES = ['Sketch', 'Illustration', 'Layers', 'Brushwork'];
const LOOKS = ['Oil', 'Filament', 'Maple', 'Dots', 'Gouache'];
// Back to front: [makeBend key, name].
const LAYERS = [['sky', 'Sky'], ['clouds', 'Clouds'], ['valley', 'Valley'], ['boat', 'Boat'], ['reeds', 'Reeds']];
// [key, name, max, help]; each runs from 0 and starts at 1.
const RANGES = [
  ['depth', 'Depth', 1.6,'Parallax between the layers; 0 is flat'],
  ['motion', 'Motion', 1.6, 'How much the picture moves; 0 is still'],
  ['stroke', 'Stroke', 1.6, 'How long the strokes are; 0 leaves dabs'],
  ['wind', 'Wind', 1.6,'How hard the wind blows'],
  ['vibration', 'Vibration', 2, 'How much each thread quivers; 0 is none'], // Filament only
];

const CSS = `
*{box-sizing:border-box}
html,body{margin:0;height:100%;background:${GROUND};color:#eadfc8;font:13px/1.3 system-ui,-apple-system,"Segoe UI",sans-serif}
[hidden]{display:none!important}
.bend{display:flex;flex-direction:column;height:100vh;height:100dvh;overflow:auto}
.stage{flex:1 0 auto;min-height:min(75vw,55vh);position:relative}
.stage canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain}
.panel{display:flex;flex-direction:column;gap:8px;padding:10px 14px calc(10px + env(safe-area-inset-bottom));border-top:1px solid #2b261e}
.row{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:8px 12px}
.row h1{margin:0 8px 0 0;font:italic 400 18px/1 Georgia,"Times New Roman",serif;letter-spacing:.04em}
.group{display:flex;flex-wrap:wrap;justify-content:center;gap:4px}
button,select{font:inherit;color:inherit;background:transparent;border:1px solid #453d2f;border-radius:4px;min-height:32px;padding:0 11px;cursor:pointer}
select{background:${GROUND}}
button:hover,select:hover{border-color:#a9853f}
button[aria-pressed=true]{background:#c99a45;border-color:#c99a45;color:#16120b}
:focus-visible{outline:2px solid #e8bd6a;outline-offset:2px}
input[type=range]{accent-color:#c99a45;min-width:0}
label{display:flex;align-items:center;gap:6px;color:#b9ac92}
label input{width:96px}
.time{flex:1 1 240px;max-width:640px;display:flex;align-items:center;gap:8px}
.time input{flex:1}
output{font-variant-numeric:tabular-nums;color:#b9ac92;min-width:7ch;text-align:right}
@media (max-width:560px){
.panel{padding-left:8px;padding-right:8px}
.row{gap:6px}
.row h1{width:100%;text-align:center;margin:0}
button{padding:0 8px;min-height:36px}
.sliders{display:grid;grid-template-columns:1fr 1fr}
.sliders label{justify-content:space-between}
.sliders label input{width:100%;max-width:110px}
.time{flex-basis:180px}
}
`;

function surface(width, height) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

async function load(id) {
  const source = document.getElementById(`bend-${id}`).textContent;
  const bytes = Uint8Array.from(atob(source.slice(source.indexOf(',') + 1)), (c) => c.charCodeAt(0));
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
  const art = surface(ART_W, ART_H);
  art.getContext('2d', { willReadFrequently: true }).drawImage(bitmap, 0, 0, ART_W, ART_H);
  bitmap.close();
  return art;
}

const pixels = (art) => art.getContext('2d').getImageData(0, 0, ART_W, ART_H).data;

// The paint looks' ground: the illustration's mean colour, a little darkened.
function mean(data) {
  const sum = [0, 0, 0];
  let count = 0;
  for (let p = 0; p + 3 < data.length; p += 4 * 37, count++) {
    for (let j = 0; j < 3; j++) sum[j] += data[p + j];
  }
  return sum.map((v) => Math.round((v / Math.max(1, count)) * 0.82));
}

const number = (value, fallback, min, max) => {
  const n = Number(value ?? fallback);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback;
};

// Missing controls take their defaults; show is one flag a layer.
function complete(controls = {}) {
  const full = { show: LAYERS.map((_, i) => controls.show?.[i] !== false) };
  for (const [key, , max] of RANGES) full[key] = number(controls[key], 1, 0, max);
  full.spread = number(controls.spread, SPREAD, 0, 1);
  // Filament's held scene time; null is not held.
  const { hold } = controls;
  full.hold = typeof hold === 'number' && !Number.isNaN(hold) ? Math.min(DURATION, Math.max(0, hold)) : null;
  return full;
}

async function make() {
  const [sketch, hero, ...layers] = await Promise.all(['sketch', 'hero', ...LAYERS.map(([key]) => key)].map(load));
  const scene = makeBend(Object.fromEntries(LAYERS.map(([key], i) => [key, pixels(layers[i])])));

  const paintCanvas = surface(WIDTH, HEIGHT);
  // The painter sizes a canvas by its place on screen when it has one: hold the backing fixed.
  Object.defineProperties(paintCanvas, { clientWidth: { value: 0 }, clientHeight: { value: 0 } });
  const painter = strokePainter(paintCanvas);
  // No trails or time-varying grain in any look: a frame depends only on its time.
  const still = { trail: 0, twinkle: 0, accumulate: 0 };
  const ground = scene.ground ?? mean(pixels(hero));
  const maple = { ...FILTERS.maple.wear, ...still, ground };
  const oil = { ...maple, painterly: 0, relief: 0.3, paper: 0.08, vary: 0.2, wideBy: 1.1, strength: 1.15 };
  const wears = {
    Oil: oil,
    // Oil as finer threads: narrower, fuller along their length, their bristles showing.
    Filament: {
      ...oil, wideBy: 0.85, longest: 22, bristles: 11, grain: 0.9, dry: 0.45, dab: 0.45, bend: 0.08,
      vivid: 1.22, strength: 1.3,
    },
    Maple: maple,
    Dots: { ...STYLES.painted, ...still, ground: scene.dotsGround ?? [8, 17, 38] },
    Gouache: {
      ...STYLES.brushed, big: 1, strength: 1.3, dab: 0.7, bristles: 6,
      vivid: 1.08, dry: 0.45, longest: 7, grain: 0.45, ...still, ground,
    },
  };
  let worn = null;
  const paint = (t, look, controls) => {
    if (look !== worn) {
      painter.wear(wears[look]);
      worn = look;
    }
    // Resets the painterly history, so a jump in time leaves no ghost of the last frame.
    painter.setTransparent(false);
    painter.setClock(t);
    painter.paint(scene.frame(t, look, controls));
  };

  // The inputs and the planes, flat: everything that is not paint.
  const flatCanvas = surface(WIDTH, HEIGHT);
  const context = flatCanvas.getContext('2d');
  const clear = () => {
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.fillStyle = GROUND;
    context.fillRect(0, 0, WIDTH, HEIGHT);
  };
  const picture = (art) => {
    clear();
    context.drawImage(art, 0, 0, WIDTH, HEIGHT);
  };
  // The planes fanned obliquely, back to front; at spread 0 they recombine into the picture.
  const fan = ({ show, spread }) => {
    clear();
    const sx = 1 - 0.5 * spread, sy = 1 - 0.38 * spread, shear = -0.14 * spread;
    layers.forEach((art, i) => {
      if (!show[i]) return;
      const d = (i - 2) * spread;
      context.setTransform(sx, shear, 0, sy,
        (WIDTH / 2) * (1 - sx) + d * 135,
        (HEIGHT / 2) * (1 - sy) - (shear * WIDTH) / 2 + d * 38);
      context.drawImage(art, 0, 0, WIDTH, HEIGHT);
      if (spread > 0.01) {
        context.lineWidth = 2;
        context.strokeStyle = `rgba(234,223,200,${0.3 * Math.min(1, spread * 4)})`;
        context.strokeRect(0, 0, WIDTH, HEIGHT);
      }
    });
  };

  // Draws one picture and returns the canvas that holds it.
  const draw = (t, look, controls) => {
    if (look === 'Sketch') picture(sketch);
    else if (look === 'Illustration') picture(hero);
    else if (look === 'Layers') fan(controls);
    else {
      paint(t, Object.hasOwn(wears, look) ? look : 'Oil', controls);
      return paintCanvas;
    }
    return flatCanvas;
  };
  return { draw, paintCanvas, flatCanvas, counts: scene.counts };
}

function show({ draw, paintCanvas, flatCanvas }) {
  const style = document.createElement('style');
  style.textContent = CSS;
  document.head.append(style);

  const button = (text, attributes = '') => `<button type="button" ${attributes}>${text}</button>`;
  const root = document.createElement('main');
  root.className = 'bend';
  root.innerHTML = `<div class="stage"></div>
<div class="panel">
<div class="row"><h1>The Bend</h1>
<div class="group" role="group" aria-label="Stage">${STAGES.map((name) => button(name, `data-stage="${name}"`)).join('')}</div>
<select data-look aria-label="Paint look">${LOOKS.map((name) => `<option>${name}</option>`).join('')}</select></div>
<div class="row" data-only="Brushwork">${button('Pause', 'data-play')}
<span class="time"><input type="range" data-time aria-label="Time" min="0" max="${DURATION}" step="0.01" value="0"><output></output></span></div>
<div class="row" data-only="Layers Brushwork">
<div class="group" role="group" aria-label="Layers">${LAYERS.map(([, name], i) => button(name, `data-layer="${i}" title="Show or hide; shift-click to isolate"`)).join('')}</div>
${button('Reset all', 'data-reset')}</div>
<div class="row" data-only="Layers"><label>Spread<input type="range" data-control="spread" min="0" max="1" step="0.01"></label></div>
<div class="row sliders" data-only="Brushwork">${RANGES.map(([key, name, max, help]) => `<label title="${help}">${name}<input type="range" data-control="${key}" min="0" max="${max}" step="0.01"></label>`).join('')}${button('Hold scene', 'data-hold aria-pressed="false" title="Stop everything but the threads\' quiver"')}</div>
</div>`;
  const stageBox = root.querySelector('.stage');
  for (const canvas of [paintCanvas, flatCanvas]) canvas.setAttribute('role', 'img');
  stageBox.append(paintCanvas, flatCanvas);
  document.body.append(root);

  const $ = (selector) => root.querySelector(selector);
  const $$ = (selector) => [...root.querySelectorAll(selector)];
  const play = $('[data-play]'), slider = $('[data-time]'), time = $('output'), lookSelect = $('[data-look]');
  const controls = complete();
  const asked = new URLSearchParams(location.search).get('look');
  let stage = 'Brushwork', look = LOOKS.includes(asked) ? asked : 'Oil', t = 0, playing = true, last = null, dirty = true;
  lookSelect.value = look;

  const ended = () => t >= DURATION;
  const label = () => { play.textContent = playing ? 'Pause' : ended() ? 'Replay' : 'Play'; };
  const clock = () => {
    slider.value = String(t);
    slider.setAttribute('aria-valuetext', `${t.toFixed(1)} of ${DURATION} seconds`);
    time.textContent = `${t.toFixed(1)} s`;
  };
  const seek = (to) => {
    t = Math.min(DURATION, Math.max(0, to));
    dirty = true;
    clock();
    label();
  };
  const toggle = () => {
    if (!playing && ended()) seek(0);
    playing = !playing;
    label();
  };
  const sync = () => {
    for (const b of $$('[data-stage]')) b.setAttribute('aria-pressed', String(b.dataset.stage === stage));
    for (const b of $$('[data-layer]')) b.setAttribute('aria-pressed', String(controls.show[b.dataset.layer]));
    for (const row of $$('[data-only]')) row.hidden = !row.dataset.only.split(' ').includes(stage);
    for (const input of $$('[data-control]')) input.value = String(controls[input.dataset.control]);
    $('[data-control="vibration"]').parentElement.hidden = look !== 'Filament';
    $('[data-hold]').hidden = look !== 'Filament';
    $('[data-hold]').setAttribute('aria-pressed', String(controls.hold !== null));
    lookSelect.hidden = stage !== 'Brushwork';
    paintCanvas.hidden = stage !== 'Brushwork';
    flatCanvas.hidden = stage === 'Brushwork';
    paintCanvas.setAttribute('aria-label', `The Bend, painted in ${look}: a boat on a river bend`);
    flatCanvas.setAttribute('aria-label', `The Bend: ${stage.toLowerCase()}`);
    dirty = true;
  };

  for (const b of $$('[data-stage]')) b.onclick = () => { stage = b.dataset.stage; sync(); };
  for (const b of $$('[data-layer]')) {
    b.onclick = (event) => {
      const at = Number(b.dataset.layer);
      if (event.shiftKey) {
        // Shift-click shows this layer alone; again, and they all come back.
        const alone = controls.show.every((on, i) => on === (i === at));
        controls.show = controls.show.map((_, i) => alone || i === at);
      } else controls.show = controls.show.map((on, i) => (i === at ? !on : on));
      sync();
    };
  }
  for (const input of $$('[data-control]')) {
    input.oninput = () => {
      controls[input.dataset.control] = Number(input.value);
      dirty = true;
    };
  }
  $('[data-reset]').onclick = () => { Object.assign(controls, complete()); sync(); };
  lookSelect.onchange = () => {
    look = lookSelect.value;
    if (look !== 'Filament') controls.hold = null;
    sync();
  };
  $('[data-hold]').onclick = () => { controls.hold = controls.hold === null ? t : null; sync(); };
  play.onclick = toggle;
  slider.oninput = () => seek(Number(slider.value));

  addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey || stage !== 'Brushwork') return;
    // Controls keep their own keys.
    if (event.target.closest?.('button,input,select')) return;
    if (event.key === ' ') {
      if (!event.repeat) toggle();
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      playing = false;
      seek(t + (event.key === 'ArrowLeft' ? -STEP : STEP));
    } else return;
    event.preventDefault();
  });

  const tick = (now) => {
    // (time runs only while the painting is shown; a tab that was away resumes where it was)
    if (playing && stage === 'Brushwork' && last !== null) {
      t = Math.min(DURATION, t + Math.min(0.1, Math.max(0, now - last) / 1000));
      if (ended()) {
        playing = false;
        label();
      }
      clock();
      dirty = true;
    }
    last = now;
    if (dirty) {
      dirty = false;
      draw(t, stage === 'Brushwork' ? look : stage, controls);
    }
    requestAnimationFrame(tick);
  };
  sync();
  clock();
  label();
  requestAnimationFrame(tick);
}

async function open() {
  const made = await make();
  window.bend = {
    duration: DURATION,
    counts: made.counts,
    render(t, look = 'Oil', controls = {}) {
      return made.draw(number(t, 0, 0, DURATION), look, complete(controls)).toDataURL('image/jpeg', 0.97);
    },
  };
  if (!new URLSearchParams(location.search).has('capture')) show(made);
}

window.ready = open();
window.ready.catch((error) => {
  const message = document.createElement('p');
  message.setAttribute('role', 'alert');
  message.style.cssText = 'color:#eadfc8;font:14px system-ui,sans-serif;padding:24px';
  message.textContent = `The painting could not be shown: ${error.message}`;
  document.body.append(message);
});
