/* ============================================================
   THE EASE, TO BE ADJUSTED: a panel for a page

   Craig: "I would like to be able to adjust the easing functions too".

   An ease is four numbers: where the two handles of its curve are. The panel draws the curve in a box (across is how
   far through, up is how far along), with two handles to drag, the usual eases to tap by name or by the keys 1 to 8,
   and the four numbers. A small dot on the curve shows where the change is now.

   It is a page's tool, and not the engine's: it lives with the pages. It decides nothing about the ease. It is given
   the page's ease to show, and tells the page when it is changed:
       easePanel(element, { ease: () => four numbers,  change(four numbers),  through: () => 0 to 1 })
   and it gives back { draw(), pick(name), names, named() }.

   HOW IT LOOKS is its own, all of it (LOOK, below). Where it sits on the page is the page's.
   ============================================================ */
import { EASES, easeOf } from '/engine/index.js';
// HOW IT LOOKS: put into the page once, however many panels it has. ("picks": a row of things to
// pick one of. A page that has a panel may give that look to a row of its own.)
const LOOK = `
  .ease-panel { display: flex; gap: 10px; align-items: flex-end; }
  .ease-panel .curve { background: #111318; border: 1px solid #2a2c33; border-radius: 6px;
    touch-action: none; cursor: grab; }
  .ease-panel .names { display: flex; flex-direction: column; gap: 3px; }
  .ease-panel .four { color: #a3a3ab; margin-bottom: 6px; min-width: 15em; }
  .picks button { font: inherit; text-align: left; color: #a3a3ab; background: #0b0c0fb0;
    border: 1px solid transparent; border-radius: 4px; padding: 1px 7px; cursor: pointer; }
  .picks button.is { color: #ecebe6; border-color: #4a4d57; }`;

function easePanel(root, page) {
  if (!document.getElementById('ease-panel-look')) {
    const look = document.createElement('style');
    look.id = 'ease-panel-look';
    look.textContent = LOOK;
    document.head.appendChild(look);
  }
  root.classList.add('ease-panel');
  const SIDE = 190,
    EDGE = 18,
    SPAN = SIDE - 2 * EDGE,
    NAMES = Object.keys(EASES);
  root.innerHTML =
    '<canvas class="curve"></canvas><div><div class="four"></div><div class="names picks"></div></div>';
  const box = root.querySelector('.curve'),
    pen = box.getContext('2d'),
    four = root.querySelector('.four'),
    names = root.querySelector('.names');
  box.style.width = box.style.height = SIDE + 'px';
  // (which of the usual eases the page's ease is; nothing: it has been adjusted by hand)
  let named = null;
  const bx = x => EDGE + x * SPAN,
    by = y => SIDE - EDGE - y * SPAN;
  const mark = () => {
    for (const b of names.children) b.className = b.dataset.name === named ? 'is' : '';
  };
  // Take one of the usual ones.
  function pick(name) {
    named = name;
    page.change([...EASES[name]]);
    mark();
  }
  NAMES.forEach((name, n) => {
    const b = document.createElement('button');
    b.textContent = n + 1 + '  ' + name;
    b.dataset.name = name;
    b.onclick = () => pick(name);
    names.appendChild(b);
  });
  // Which of the usual ones the page's ease is, if it is one.
  {
    const now = page.ease();
    named = NAMES.find(name => EASES[name].every((v, k) => Math.abs(v - now[k]) < 1e-6)) || null;
    mark();
  }
  function draw() {
    const dpr = window.devicePixelRatio || 1;
    if (box.width !== SIDE * dpr) box.width = box.height = SIDE * dpr;
    pen.setTransform(dpr, 0, 0, dpr, 0, 0);
    pen.clearRect(0, 0, SIDE, SIDE);
    const ease = page.ease(),
      [x1, y1, x2, y2] = ease;
    pen.lineWidth = 1;
    pen.strokeStyle = '#2a2c33';
    pen.strokeRect(bx(0), by(1), SPAN, SPAN);
    pen.strokeStyle = '#6b6d76';
    pen.beginPath();
    pen.moveTo(bx(0), by(0));
    pen.lineTo(bx(x1), by(y1));
    pen.moveTo(bx(1), by(1));
    pen.lineTo(bx(x2), by(y2));
    pen.stroke();
    pen.lineWidth = 2;
    pen.strokeStyle = '#ecebe6';
    pen.beginPath();
    pen.moveTo(bx(0), by(0));
    pen.bezierCurveTo(bx(x1), by(y1), bx(x2), by(y2), bx(1), by(1));
    pen.stroke();
    pen.fillStyle = '#ecebe6';
    for (const [x, y] of [
      [x1, y1],
      [x2, y2]
    ]) {
      pen.beginPath();
      pen.arc(bx(x), by(y), 6, 0, 6.2832);
      pen.fill();
    }
    // Where the transition is now, on its curve.
    const through = Math.max(0, Math.min(1, page.through()));
    pen.fillStyle = '#f2a03c';
    pen.beginPath();
    pen.arc(bx(through), by(easeOf(ease)(through)), 4, 0, 6.2832);
    pen.fill();
    four.textContent = (named || 'adjusted') + '   ' + ease.map(v => v.toFixed(2)).join('  ');
  }
  // MOVE A HANDLE: the nearer one is taken, and it stays in its box.
  // ("taken": which handle is held, as its place among the four numbers; -1: none)
  let taken = -1;
  const spot = ev => {
    const r = box.getBoundingClientRect(),
      within = v => Math.min(1, Math.max(0, v));
    return [
      within((ev.clientX - r.left - EDGE) / SPAN),
      within((r.bottom - ev.clientY - EDGE) / SPAN)
    ];
  };
  const drag = ev => {
    if (taken < 0) return;
    const [x, y] = spot(ev),
      ease = [...page.ease()];
    ease[taken] = x;
    ease[taken + 1] = y;
    named = null;
    page.change(ease);
    mark();
  };
  box.addEventListener('pointerdown', ev => {
    const [x, y] = spot(ev),
      e = page.ease();
    taken = Math.hypot(x - e[0], y - e[1]) <= Math.hypot(x - e[2], y - e[3]) ? 0 : 2;
    box.setPointerCapture(ev.pointerId);
    drag(ev);
  });
  box.addEventListener('pointermove', drag);
  box.addEventListener('pointerup', () => {
    taken = -1;
  });
  box.addEventListener('pointercancel', () => {
    taken = -1;
  });
  // The keys 1 to 8 take the usual eases, in their order.
  addEventListener('keydown', ev => {
    const n = Number(ev.key);
    if (n >= 1 && n <= NAMES.length) pick(NAMES[n - 1]);
  });
  return { draw, pick, names: NAMES, named: () => named };
}

export { easePanel };
