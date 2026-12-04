// Entrypoint for standalone `<render-canvas>` Embed Preview (`/render-embed/embed.html`).

import type { PublishedBundle } from '../runtime/types.ts';
import type { RenderCanvasElement } from './render-canvas.ts';
import './render-canvas.ts';

async function bootEmbed() {
  const el = document.getElementById('embed') as RenderCanvasElement | null;
  const controls = document.getElementById('controls');
  const ifaceOut = document.getElementById('iface-out');
  if (!el || !controls || !ifaceOut) return;

  let bundle: PublishedBundle | null = null;
  try {
    const stored =
      localStorage.getItem('dotwork.embed.bundle') ??
      localStorage.getItem('rm-v2-last-bundle') ??
      sessionStorage.getItem('rm-v2-last-bundle');
    if (stored) bundle = JSON.parse(stored) as PublishedBundle;
  } catch (err) {
    ifaceOut.textContent = `Stored bundle parse error: ${String(err)}`;
  }

  if (!bundle) {
    ifaceOut.textContent = 'No exported .rlbundle found in localStorage. Click Embed from Dotwork Studio Design tab.';
    return;
  }

  await el.loadBundle(bundle);
  const iface = el.getInterface() as {
    roles?: Array<{ role: string }>;
  } | null;
  ifaceOut.textContent = JSON.stringify(iface, null, 2);

  controls.innerHTML = '';
  for (const r of iface?.roles ?? []) {
    const lbl = document.createElement('label');
    lbl.textContent = `Role: ${r.role}`;
    const input = document.createElement('input');
    input.type = 'color';
    input.value = r.role === 'paper' ? '#f4efe4' : r.role === 'accent' ? '#e8452c' : '#1d3fbb';
    input.addEventListener('input', () => el.setRoleColor(r.role, input.value));
    lbl.appendChild(input);
    controls.appendChild(lbl);
  }

  const calmBtn = document.createElement('button');
  let calm = false;
  calmBtn.textContent = 'Calm Mode: Off';
  calmBtn.addEventListener('click', () => {
    calm = !calm;
    calmBtn.textContent = `Calm Mode: ${calm ? 'On' : 'Off'}`;
    el.setAttribute('calm', calm ? 'true' : 'false');
  });
  controls.appendChild(calmBtn);
}

void bootEmbed();
