// Field Book's Notes panel: the written review of the scene showing (scene.review, read from
// docs/brushwork-field-book.md by build-picture-book.mjs) and the reader's own notes on it, kept in
// localStorage by scene title (in memory when storage fails) and exported as Markdown. No network.
// Docked beside the painting from 680px wide, below it on tall portrait windows, else laid over it.

const KEY = 'field-book:note:';
const FIELDS = [['feedback', 'Feedback'], ['audit', 'Motion audit'], ['pipeline', 'Pipeline'], ['check', 'Check']];
const DOCK = 360; // (px)
const pad = (n) => String(n).padStart(2, '0');

const CSS = `
.fbn{position:fixed;z-index:3;top:0;right:0;bottom:0;box-sizing:border-box;width:min(${DOCK}px,100%);display:flex;flex-direction:column;background:#0c2027;color:#efe6d2;border-left:1px solid rgba(239,230,210,.14);box-shadow:-12px 0 34px rgba(0,0,0,.35);font:500 12px/1.4 ui-sans-serif,-apple-system,"Helvetica Neue",Helvetica,Arial,sans-serif;-webkit-font-smoothing:antialiased}
.fbn[hidden]{display:none}
.fbn-head{display:flex;align-items:center;gap:4px;padding:max(8px,env(safe-area-inset-top)) max(10px,env(safe-area-inset-right)) 8px 18px;border-bottom:1px solid rgba(239,230,210,.14)}
.fbn-num{flex:1;color:#c89b4c;font-variant-numeric:tabular-nums;letter-spacing:.04em}
.fbn button{all:unset;box-sizing:border-box;flex:none;display:inline-grid;place-items:center;min-width:30px;height:30px;border-radius:7px;cursor:pointer;font-size:17px}
.fbn button:hover{color:#c89b4c;background:rgba(239,230,210,.07)}
.fbn button:focus-visible,.fbn textarea:focus-visible{outline:1px solid #c89b4c;outline-offset:1px}
.fbn-body{flex:1;min-height:0;overflow:auto;overscroll-behavior:contain;padding:16px max(18px,env(safe-area-inset-right)) max(18px,env(safe-area-inset-bottom)) 18px}
.fbn h2{margin:0 0 16px;font:400 22px/1.25 "Iowan Old Style","Palatino Linotype",Palatino,Georgia,serif}
.fbn h3,.fbn label{display:block;margin:0 0 5px;color:#c89b4c;font-size:11px;font-weight:600;letter-spacing:.09em;text-transform:uppercase}
.fbn p{margin:0 0 18px;font-size:14px;line-height:1.55;overflow-wrap:break-word}
.fbn textarea{display:block;box-sizing:border-box;width:100%;min-height:140px;resize:vertical;padding:10px;border:1px solid rgba(239,230,210,.2);border-radius:8px;background:#08171c;color:inherit;font-family:inherit;font-size:14px;font-weight:400;line-height:1.5}
.fbn .fbn-status{margin:6px 0 16px;font-size:12px;color:rgba(239,230,210,.6)}
.fbn .fbn-status[data-failed]{color:#ffc978}
.fbn button.fbn-export{width:100%;height:36px;font-size:12px;border:1px solid rgba(200,155,76,.5)}
@media (pointer:coarse){.fbn button{min-width:36px;height:36px}.fbn textarea{font-size:16px}}
@media (min-width:960px){body.fbn-open .fb{right:${DOCK}px}body.fbn-open .fbn{box-shadow:none}}
@media (min-width:960px) and (max-width:1279px){body.fbn-open .fb-brand,body.fbn-open .fb-line,body.fbn-open .fb-hint{display:none}}
@media (min-width:680px) and (max-width:959.98px){
body.fbn-open .fb{right:310px}
body.fbn-open .fbn{width:310px;box-shadow:none}
body.fbn-open .fb-brand,body.fbn-open .fb-line,body.fbn-open .fb-hint{display:none}
body.fbn-open .fb-top{flex-wrap:wrap;gap:5px;padding-left:max(8px,env(safe-area-inset-left));padding-right:8px}
body.fbn-open .fb-nav{flex:1 1 100%}
body.fbn-open .fb .fb-title{flex:1 1 0;width:auto}
body.fbn-open .fb-seg{flex-wrap:wrap;justify-content:center}
body.fbn-open .fb .fb-seg button{padding:0 5px;font-size:11px;letter-spacing:0}
body.fbn-open .fb .fb-seg button:last-child{margin-left:1px}
body.fbn-open .fb .fb-text{padding:0 6px;font-size:11px;letter-spacing:0}
body.fbn-open .fb-bot{gap:6px;padding-left:max(8px,env(safe-area-inset-left));padding-right:8px}
body.fbn-open .fb .fb-filter{flex:1 1 0;width:auto}
}
@media (max-width:679.98px) and (orientation:portrait) and (min-height:600px){
body.fbn-open .fb{bottom:46%}
body.fbn-open .fb-bot{padding-bottom:6px}
body.fbn-open .fbn{top:auto;left:0;width:100%;height:46%;border-left:0;border-top:1px solid rgba(239,230,210,.14);box-shadow:none}
body.fbn-open .fbn-head{padding-top:8px;padding-left:max(18px,env(safe-area-inset-left))}
}`;

/**
 * createNotes({ scenes, onToggle(open), onNav(step), onEdit() })
 * -> { isOpen(), setOpen(open), toggle(), show(index) }
 */
export function createNotes({ scenes, onToggle, onNav, onEdit }) {
  document.head.appendChild(Object.assign(document.createElement('style'), { textContent: CSS }));
  const panel = document.createElement('aside');
  panel.className = 'fbn';
  panel.id = 'fb-notes';
  panel.hidden = true;
  panel.setAttribute('aria-label', 'Scene notes');
  panel.innerHTML = `
<div class="fbn-head">
  <span class="fbn-num"></span>
  <button type="button" data-n="prev" aria-label="Previous scene" title="Previous (←)">‹</button>
  <button type="button" data-n="next" aria-label="Next scene" title="Next (→)">›</button>
  <button type="button" data-n="close" aria-label="Close notes" title="Close (Esc)">×</button>
</div>
<div class="fbn-body">
  <h2></h2>
  ${FIELDS.map(([k, label]) => `<section data-f="${k}"><h3>${label}</h3><p></p></section>`).join('')}
  <p data-n="none">No written review for this scene yet.</p>
  <label for="fbn-mine">My notes</label>
  <textarea id="fbn-mine"></textarea>
  <p class="fbn-status" role="status"></p>
  <button type="button" class="fbn-export">Export all notes (Markdown)</button>
</div>`;
  document.body.appendChild(panel);
  const q = (s) => panel.querySelector(s);
  const area = q('textarea'), status = q('.fbn-status');

  const memory = new Map(), unsaved = new Set();
  const read = (title) => {
    if (memory.has(title)) return memory.get(title);
    try { return localStorage.getItem(KEY + title) ?? ''; } catch { return ''; }
  };
  const write = (title, text) => {
    memory.set(title, text);
    try {
      if (text) localStorage.setItem(KEY + title, text);
      else localStorage.removeItem(KEY + title);
      unsaved.delete(title);
    } catch { unsaved.add(title); }
  };
  const say = (saved) => {
    const failed = unsaved.has(shown);
    status.toggleAttribute('data-failed', failed);
    status.textContent = failed ? 'Could not save on this device. Kept until this page closes: export to keep it.'
      : saved ? 'Saved on this device.' : 'Notes save on this device as you type.';
  };

  let shown = null, returnTo = null;
  function show(index) {
    const spec = scenes[index];
    q('.fbn-num').textContent = `${pad(index + 1)} / ${pad(scenes.length)}`;
    if (spec.title === shown) return; // (the caret is left alone)
    shown = spec.title;
    q('h2').textContent = spec.title;
    const review = spec.review || {};
    let any = false;
    for (const [k] of FIELDS) {
      const section = q(`[data-f="${k}"]`), text = typeof review[k] === 'string' ? review[k] : '';
      section.hidden = !text;
      section.querySelector('p').textContent = text;
      any = any || !!text;
    }
    q('[data-n="none"]').hidden = any;
    area.value = read(shown);
    say(area.value !== '' && !unsaved.has(shown));
    q('.fbn-body').scrollTop = 0;
  }

  const isOpen = () => !panel.hidden;
  function setOpen(open) {
    if (open === isOpen()) return;
    const held = panel.contains(document.activeElement);
    if (open) returnTo = document.activeElement;
    panel.hidden = !open;
    document.body.classList.toggle('fbn-open', open);
    if (!open && held) {
      document.activeElement?.blur();
      if (returnTo && returnTo !== document.body && returnTo.isConnected) returnTo.focus();
    }
    onToggle(open);
  }

  function exportAll() {
    const parts = ['# Field Book notes'];
    scenes.forEach((spec, i) => {
      parts.push(`## ${pad(i + 1)} ${spec.title}`);
      for (const [k, label] of FIELDS) if (spec.review?.[k]) parts.push(`**${label}** ${spec.review[k]}`);
      const mine = read(spec.title).trim();
      if (mine) parts.push(`**My notes**\n\n${mine}`);
    });
    const a = document.createElement('a'), url = URL.createObjectURL(new Blob([parts.join('\n\n') + '\n'], { type: 'text/markdown' }));
    a.href = url;
    a.download = 'field-book-notes.md';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  // (pressed by a pointer, a button takes no focus: typing and Space stay where they were)
  for (const b of panel.querySelectorAll('button')) b.addEventListener('pointerdown', (e) => e.preventDefault());
  q('[data-n="prev"]').onclick = () => onNav(-1);
  q('[data-n="next"]').onclick = () => onNav(1);
  q('[data-n="close"]').onclick = () => setOpen(false);
  q('.fbn-export').onclick = exportAll;
  area.addEventListener('focus', onEdit);
  area.addEventListener('input', () => { onEdit(); write(shown, area.value); say(true); });

  return { isOpen, setOpen, toggle: () => setOpen(!isOpen()), show };
}
