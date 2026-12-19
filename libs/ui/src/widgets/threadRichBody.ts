// Pure, zero-React Wall-25b DOM widget for Room MessageBlocks (`attachment`, `prompt`, `gallery`,
// `filmstrip`, `doodle`, `reactions`) and native file-upload trigger.
// Zero React, zero `.machine` imports, zero Studio state sidecars.

import type {
  ThreadBlockActionCallbacks,
  ThreadRichBodyData,
  ThreadViewBlobRef,
  ThreadViewBlock,
} from '../models.ts';
import '../studio-ui.dotproj/pc/chat-room.pc.css';

const SVG_NS = 'http://www.w3.org/2000/svg';
const QUICK_EMOJIS = ['👍', '🔥', '👀'] as const;

function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (styles) Object.assign(node.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  }
  return node;
}

function renderAttachmentChip(
  blob: ThreadViewBlobRef,
  intent: string | null | undefined,
  resolveBlobUrl?: (sha256: string) => string,
): HTMLElement {
  const chip = el(
    'div',
    {
      display: 'inline-flex',
      alignItems: 'center',
      gap: '6px',
      padding: '4px 7px',
      borderRadius: '7px',
      border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.1))',
      background: 'var(--dw-bgWell, rgba(255,255,255,0.04))',
      maxWidth: '100%',
    },
    { 'data-testid': `thread-attachment-${blob.sha256.slice(0, 8)}` },
  );
  const url = resolveBlobUrl ? resolveBlobUrl(blob.sha256) : '';
  if (blob.mediaType.startsWith('image/') && url) {
    const img = el('img', {
      width: '28px',
      height: '28px',
      borderRadius: '5px',
      objectFit: 'cover',
      flexShrink: '0',
    });
    img.src = url;
    img.alt = blob.name;
    chip.appendChild(img);
  } else {
    const icon = el('span', { fontSize: 'var(--dw-textSmall, 12px)', color: 'var(--dw-muted, #94a3b8)' });
    icon.textContent = '📎';
    chip.appendChild(icon);
  }
  const meta = el('div', { display: 'flex', flexDirection: 'column', minWidth: '0' });
  const nameEl = el('span', {
    fontSize: 'var(--dw-textSmall, 12px)',
    fontWeight: '550',
    color: 'var(--dw-inkPrimary, var(--dw-ink))',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  });
  nameEl.textContent = blob.name;
  const detEl = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
  detEl.textContent = `${intent ? `${intent} · ` : ''}${formatByteSize(blob.size)}`;
  meta.append(nameEl, detEl);
  chip.appendChild(meta);
  return chip;
}

function renderPromptBlock(
  entryId: string,
  block: Extract<ThreadViewBlock, { type: 'prompt' }>,
  cbs: ThreadBlockActionCallbacks,
  promptState: Map<string, { selectedIds: string[]; sliderValue: number; customNote: string }>,
  rerender: () => void,
): HTMLElement {
  const isMulti = Boolean(block.multiSelect || block.kind === 'multiSelect');
  const isSlider = Boolean(block.kind === 'slider' || block.slider);
  const answered = Boolean(block.answer);
  const locked = answered || Boolean(block.superseded);
  const options = block.options ?? [];

  let local = promptState.get(block.promptId);
  if (!local) {
    local = {
      selectedIds: [...(block.defaultIds ?? [])],
      sliderValue: block.slider?.defaultValue ?? block.slider?.min ?? 0,
      customNote: '',
    };
    promptState.set(block.promptId, local);
  }

  const submitAnswer = (payload: { selectedIds?: string[]; value?: number | null; note?: string | null }) => {
    if (locked || !cbs.onAnswerPrompt) return;
    cbs.onAnswerPrompt(entryId, block.promptId, payload);
  };

  const card = el(
    'div',
    {
      marginTop: '6px',
      padding: '8px 9px',
      borderRadius: '8px',
      border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.1))',
      background: 'var(--dw-bgPanelSubtle, rgba(255,255,255,0.035))',
      display: 'flex',
      flexDirection: 'column',
      gap: '6px',
      opacity: block.superseded && !answered ? '0.62' : '1',
    },
    { 'data-testid': `thread-prompt-${block.promptId}` },
  );

  const head = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '6px' });
  const q = el('div', { fontSize: 'var(--dw-textSmall, 12px)', fontWeight: '600', color: 'var(--dw-inkPrimary, var(--dw-ink))' });
  q.textContent = block.question;
  head.appendChild(q);
  if (block.superseded && !answered) {
    const meta = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
    meta.textContent = 'Superseded';
    head.appendChild(meta);
  }
  card.appendChild(head);

  if (block.subtitle) {
    const sub = el('div', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
    sub.textContent = block.subtitle;
    card.appendChild(sub);
  }

  if (answered && block.answer) {
    const parts: string[] = [];
    if (block.answer.selectedIds?.length) {
      parts.push(block.answer.selectedIds.map((id) => options.find((o) => o.id === id)?.label ?? id).join(', '));
    }
    if (block.answer.value != null) parts.push(String(block.answer.value));
    if (block.answer.note) parts.push(block.answer.note);
    const banner = el(
      'div',
      {
        padding: '5px 8px',
        borderRadius: '6px',
        background: 'var(--dw-accentSoft, rgba(133,174,209,0.14))',
        color: 'var(--dw-accent, #85aed1)',
        fontSize: 'var(--dw-textSmall, 12px)',
        fontWeight: '550',
      },
      { 'data-testid': `thread-prompt-answered-${block.promptId}` },
    );
    banner.textContent = `✓ ${block.answer.actorName}: ${parts.join(' · ') || 'Submitted'}`;
    card.appendChild(banner);
    return card;
  }

  if (!locked && options.length > 0) {
    const list = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
    for (const opt of options) {
      const isSelected = local.selectedIds.includes(opt.id);
      const btn = el(
        'button',
        {
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: '7px',
          width: '100%',
          padding: '6px 8px',
          borderRadius: '7px',
          border: `1px solid ${isSelected ? 'var(--dw-accentBorder, rgba(133,174,209,0.5))' : 'var(--dw-borderHairline, rgba(255,255,255,0.1))'}`,
          background: isSelected ? 'var(--dw-accentSoft, rgba(133,174,209,0.14))' : 'var(--dw-bgWell, rgba(255,255,255,0.04))',
          color: 'var(--dw-inkPrimary, var(--dw-ink))',
          fontSize: 'var(--dw-textSmall, 12px)',
          cursor: cbs.onAnswerPrompt ? 'pointer' : 'default',
          textAlign: 'left',
        },
        { type: 'button', 'data-testid': `thread-prompt-opt-${block.promptId}-${opt.id}` },
      );
      btn.disabled = !cbs.onAnswerPrompt;

      const left = el('div', { display: 'flex', alignItems: 'center', gap: '6px', minWidth: '0', flex: '1' });
      const imgUrl = opt.blob && cbs.resolveBlobUrl ? cbs.resolveBlobUrl(opt.blob.sha256) : '';
      if (opt.swatch || opt.palette?.length || imgUrl) {
        const media = el('span', { display: 'inline-flex', alignItems: 'center', gap: '3px', flexShrink: '0' });
        if (opt.swatch) {
          media.appendChild(
            el('span', {
              width: '14px',
              height: '14px',
              borderRadius: '4px',
              background: opt.swatch,
              border: '1px solid rgba(255,255,255,0.28)',
            }),
          );
        }
        for (const hex of (opt.palette ?? []).slice(0, 5)) {
          media.appendChild(
            el('span', {
              width: '10px',
              height: '14px',
              borderRadius: '3px',
              background: hex,
              border: '1px solid rgba(255,255,255,0.2)',
            }),
          );
        }
        if (imgUrl) {
          const img = el('img', { width: '24px', height: '24px', borderRadius: '4px', objectFit: 'cover' });
          img.src = imgUrl;
          img.alt = opt.label;
          media.appendChild(img);
        }
        left.appendChild(media);
      }
      const txtWrap = el('div', { display: 'flex', flexDirection: 'column', minWidth: '0' });
      const lbl = el('span', { fontWeight: '550' });
      lbl.textContent = opt.label;
      txtWrap.appendChild(lbl);
      if (opt.detail) {
        const det = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
        det.textContent = opt.detail;
        txtWrap.appendChild(det);
      }
      left.appendChild(txtWrap);
      btn.appendChild(left);

      if (isMulti) {
        const chk = el('span', { fontSize: 'var(--dw-textSmall, 12px)', color: isSelected ? '#6ee7b7' : '#64748b' });
        chk.textContent = isSelected ? '☑' : '☐';
        btn.appendChild(chk);
      }
      btn.addEventListener('click', () => {
        if (!isMulti) {
          submitAnswer({ selectedIds: [opt.id] });
          return;
        }
        local!.selectedIds = local!.selectedIds.includes(opt.id)
          ? local!.selectedIds.filter((id) => id !== opt.id)
          : [...local!.selectedIds, opt.id];
        rerender();
      });
      list.appendChild(btn);
    }
    card.appendChild(list);
  }

  if (!locked && isSlider && block.slider) {
    const wrap = el('div', { display: 'flex', flexDirection: 'column', gap: '5px' });
    const row = el('div', { display: 'flex', alignItems: 'center', gap: '8px' });
    const range = el('input', { flex: '1', minWidth: '0' }, { type: 'range' });
    range.min = String(block.slider.min);
    range.max = String(block.slider.max);
    range.step = String(block.slider.step ?? 1);
    range.value = String(local.sliderValue);
    const readout = el('span', { fontSize: 'var(--dw-textSmall, 12px)', fontWeight: '600', minWidth: '34px', textAlign: 'right' });
    readout.textContent = String(local.sliderValue);
    const applyBtn = el(
      'button',
      {
        height: '24px',
        padding: '0 9px',
        borderRadius: '999px',
        border: 'none',
        background: 'var(--dw-accent, #85aed1)',
        color: 'var(--dw-ivoryInk, #0b0d11)',
        fontSize: 'var(--dw-textMicro, 11px)',
        fontWeight: '600',
        cursor: 'pointer',
      },
      { type: 'button' },
    );
    applyBtn.textContent = `Apply (${local.sliderValue})`;
    range.addEventListener('input', () => {
      local!.sliderValue = Number(range.value);
      readout.textContent = String(local!.sliderValue);
      applyBtn.textContent = `Apply (${local!.sliderValue})`;
    });
    row.append(range, readout);
    wrap.appendChild(row);
    if (block.slider.minLabel || block.slider.maxLabel) {
      const ends = el('div', { display: 'flex', justifyContent: 'space-between', fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
      const s1 = el('span');
      s1.textContent = block.slider.minLabel ?? '';
      const s2 = el('span');
      s2.textContent = block.slider.maxLabel ?? '';
      ends.append(s1, s2);
      wrap.appendChild(ends);
    }
    if (cbs.onAnswerPrompt) {
      const foot = el('div', { display: 'flex', justifyContent: 'flex-end' });
      applyBtn.addEventListener('click', () => submitAnswer({ value: local!.sliderValue }));
      foot.appendChild(applyBtn);
      wrap.appendChild(foot);
    }
    card.appendChild(wrap);
  }

  if (!locked && isMulti && options.length > 0 && cbs.onAnswerPrompt) {
    const foot = el('div', { display: 'flex', justifyContent: 'flex-end' });
    const submitBtn = el(
      'button',
      {
        height: '24px',
        padding: '0 9px',
        borderRadius: '999px',
        border: 'none',
        background: local.selectedIds.length > 0 ? 'var(--dw-accent, #85aed1)' : 'var(--dw-bgWell)',
        color: local.selectedIds.length > 0 ? 'var(--dw-ivoryInk, #0b0d11)' : 'var(--dw-muted)',
        fontSize: 'var(--dw-textMicro, 11px)',
        fontWeight: '600',
        cursor: local.selectedIds.length > 0 ? 'pointer' : 'default',
      },
      { type: 'button' },
    );
    submitBtn.disabled = local.selectedIds.length === 0;
    submitBtn.textContent = `Submit (${local.selectedIds.length})`;
    submitBtn.addEventListener('click', () => submitAnswer({ selectedIds: [...local!.selectedIds] }));
    foot.appendChild(submitBtn);
    card.appendChild(foot);
  }

  if (!locked && block.allowCustom && cbs.onAnswerPrompt) {
    const row = el('div', { display: 'flex', alignItems: 'center', gap: '5px' });
    const inp = el(
      'input',
      {
        flex: '1',
        minWidth: '0',
        height: '24px',
        padding: '0 7px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border-strong, rgba(255,255,255,0.14))',
        background: 'rgba(0,0,0,0.24)',
        color: 'var(--dw-ink, #f8fafc)',
        fontSize: 'var(--dw-textSmall, 12px)',
        outline: 'none',
      },
      { type: 'text', placeholder: 'Or describe your own…' },
    );
    inp.value = local.customNote;
    const sendBtn = el(
      'button',
      {
        height: '24px',
        padding: '0 8px',
        borderRadius: '999px',
        border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.14))',
        background: 'transparent',
        color: 'var(--dw-inkPrimary, var(--dw-ink))',
        fontSize: 'var(--dw-textMicro, 11px)',
        cursor: 'pointer',
      },
      { type: 'button' },
    );
    sendBtn.textContent = 'Send';
    sendBtn.disabled = !local.customNote.trim();
    const doSend = () => {
      const clean = local!.customNote.trim();
      if (!clean) return;
      local!.customNote = '';
      inp.value = '';
      sendBtn.disabled = true;
      submitAnswer({ note: clean });
    };
    inp.addEventListener('input', () => {
      local!.customNote = inp.value;
      sendBtn.disabled = !local!.customNote.trim();
    });
    inp.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter' && local!.customNote.trim()) {
        e.preventDefault();
        doSend();
      }
    });
    sendBtn.addEventListener('click', doSend);
    row.append(inp, sendBtn);
    card.appendChild(row);
  }

  if (!locked && block.defaultIds?.length && cbs.onAnswerPrompt) {
    const foot = el('div', { display: 'flex', justifyContent: 'flex-end' });
    const defBtn = el(
      'button',
      {
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-muted, #94a3b8)',
        fontSize: 'var(--dw-textMicro, 11px)',
        cursor: 'pointer',
        padding: '1px 2px',
        textDecoration: 'underline',
      },
      { type: 'button' },
    );
    defBtn.textContent = 'Use defaults';
    defBtn.addEventListener('click', () => submitAnswer({ selectedIds: block.defaultIds }));
    foot.appendChild(defBtn);
    card.appendChild(foot);
  }

  return card;
}

function renderGalleryBlock(
  entryId: string,
  block: Extract<ThreadViewBlock, { type: 'gallery' }>,
  cbs: ThreadBlockActionCallbacks,
): HTMLElement {
  const selectable = block.selectable !== false && Boolean(cbs.onSelectGallery);
  const wrap = el(
    'div',
    { marginTop: '6px', display: 'flex', flexDirection: 'column', gap: '5px' },
    { 'data-testid': `thread-gallery-${block.galleryId}` },
  );
  if (block.title) {
    const t = el('div', { fontSize: 'var(--dw-textSmall, 12px)', fontWeight: '600', color: 'var(--dw-muted, #94a3b8)' });
    t.textContent = block.title;
    wrap.appendChild(t);
  }
  const grid = el('div', { display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: '6px' });
  for (const item of block.items) {
    const selected = block.selectedId === item.id;
    const imgUrl = item.url ?? (item.blob && cbs.resolveBlobUrl ? cbs.resolveBlobUrl(item.blob.sha256) : '');
    const btn = el(
      'button',
      {
        display: 'flex',
        flexDirection: 'column',
        gap: '4px',
        padding: '6px',
        borderRadius: '7px',
        border: `1px solid ${selected ? 'var(--dw-accentBorder, rgba(133,174,209,0.5))' : 'var(--dw-borderHairline, rgba(255,255,255,0.1))'}`,
        background: selected ? 'var(--dw-accentSoft, rgba(133,174,209,0.14))' : 'var(--dw-bgWell, rgba(255,255,255,0.04))',
        color: 'var(--dw-inkPrimary, var(--dw-ink))',
        textAlign: 'left',
        cursor: selectable ? 'pointer' : 'default',
      },
      { type: 'button', 'data-testid': `thread-gallery-item-${block.galleryId}-${item.id}` },
    );
    btn.disabled = !selectable;
    if (imgUrl) {
      const img = el('img', {
        width: '100%',
        height: '64px',
        borderRadius: '5px',
        objectFit: 'cover',
        background: 'rgba(0,0,0,0.2)',
      });
      img.src = imgUrl;
      img.alt = item.label;
      btn.appendChild(img);
    }
    const row = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '4px' });
    const lbl = el('span', { fontSize: 'var(--dw-textSmall, 12px)', fontWeight: '550' });
    lbl.textContent = item.label;
    row.appendChild(lbl);
    if (selected) {
      const chk = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: '#6ee7b7' });
      chk.textContent = '✓';
      row.appendChild(chk);
    }
    btn.appendChild(row);
    if (item.detail) {
      const det = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
      det.textContent = item.detail;
      btn.appendChild(det);
    }
    btn.addEventListener('click', () => cbs.onSelectGallery?.(entryId, block.galleryId, item.id));
    grid.appendChild(btn);
  }
  wrap.appendChild(grid);
  return wrap;
}

function renderDoodleBlock(
  block: Extract<ThreadViewBlock, { type: 'doodle' }>,
  cbs: ThreadBlockActionCallbacks,
): HTMLElement {
  const allPts = block.strokes.flatMap((s) => s.points);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const [px, py] of allPts) {
    if (px < minX) minX = px;
    if (py < minY) minY = py;
    if (px > maxX) maxX = px;
    if (py > maxY) maxY = py;
  }
  const pad = 16;
  const vbX = Number.isFinite(minX) ? minX - pad : 0;
  const vbY = Number.isFinite(minY) ? minY - pad : 0;
  const vbW = Number.isFinite(maxX) ? Math.max(80, maxX - minX + pad * 2) : 200;
  const vbH = Number.isFinite(maxY) ? Math.max(54, maxY - minY + pad * 2) : 100;
  const arrowCount = block.strokes.filter((s) => s.kind === 'arrow').length;
  const strokeCount = block.strokes.length - arrowCount;
  const blobUrl = block.blob && cbs.resolveBlobUrl ? cbs.resolveBlobUrl(block.blob.sha256) : '';
  const metaText = [strokeCount > 0 ? `${strokeCount} sketch` : '', arrowCount > 0 ? `${arrowCount} motion` : '']
    .filter(Boolean)
    .join(' · ');

  const card = el(
    'div',
    {
      marginTop: '6px',
      padding: '7px 9px',
      borderRadius: '8px',
      border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.1))',
      background: 'var(--dw-bgWell, rgba(255,255,255,0.04))',
      display: 'flex',
      flexDirection: 'column',
      gap: '5px',
    },
    { 'data-testid': `thread-doodle-${block.doodleId}` },
  );
  const head = el('div', { display: 'flex', justifyContent: 'space-between', alignItems: 'center' });
  const title = el('span', { fontSize: 'var(--dw-textSmall, 12px)', fontWeight: '600' });
  title.textContent = block.title || 'Canvas Doodle';
  head.appendChild(title);
  if (metaText) {
    const meta = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
    meta.textContent = metaText;
    head.appendChild(meta);
  }
  card.appendChild(head);

  if (blobUrl) {
    const img = el('img', { width: '100%', maxHeight: '120px', display: 'block', objectFit: 'contain' });
    img.src = blobUrl;
    img.alt = block.title || 'Canvas doodle';
    card.appendChild(img);
  } else if (block.strokes.length > 0) {
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('viewBox', `${vbX} ${vbY} ${vbW} ${vbH}`);
    svg.style.width = '100%';
    svg.style.height = '92px';
    svg.style.display = 'block';
    for (const st of block.strokes) {
      if (st.points.length === 0) continue;
      const g = document.createElementNS(SVG_NS, 'g');
      const poly = document.createElementNS(SVG_NS, 'polyline');
      poly.setAttribute('points', st.points.map(([x, y]) => `${x},${y}`).join(' '));
      poly.setAttribute('fill', 'none');
      poly.setAttribute('stroke', st.color);
      poly.setAttribute('stroke-width', String(Math.max(2, st.width)));
      poly.setAttribute('stroke-linecap', 'round');
      poly.setAttribute('stroke-linejoin', 'round');
      if (st.kind === 'arrow') poly.setAttribute('stroke-dasharray', '8 5');
      g.appendChild(poly);
      if (st.kind === 'arrow' && st.points.length >= 2) {
        const last = st.points[st.points.length - 1]!;
        const prev = st.points[Math.max(0, st.points.length - 2)]!;
        const angle = Math.atan2(last[1] - prev[1], last[0] - prev[0]);
        const headSz = Math.max(8, st.width * 3.2);
        const ax1 = last[0] - headSz * Math.cos(angle - Math.PI / 6);
        const ay1 = last[1] - headSz * Math.sin(angle - Math.PI / 6);
        const ax2 = last[0] - headSz * Math.cos(angle + Math.PI / 6);
        const ay2 = last[1] - headSz * Math.sin(angle + Math.PI / 6);
        const tri = document.createElementNS(SVG_NS, 'polygon');
        tri.setAttribute('points', `${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`);
        tri.setAttribute('fill', st.color);
        g.appendChild(tri);
      }
      svg.appendChild(g);
    }
    card.appendChild(svg);
  }
  return card;
}

export function createThreadRichBodyExtern(getCallbacks: () => ThreadBlockActionCallbacks) {
  return (initialData: unknown) => {
    const root = el('div', { display: 'contents' });
    const promptState = new Map<string, { selectedIds: string[]; sliderValue: number; customNote: string }>();
    let current: ThreadRichBodyData | null = null;
    let lastSig = '';

    const render = (force = false) => {
      const data = current;
      if (!data) {
        if (root.childNodes.length > 0) root.replaceChildren();
        return;
      }
      const cbs = getCallbacks();
      const sig = JSON.stringify([data.entryId, data.attachments ?? null, data.blocks ?? null, data.reactions ?? null, Boolean(cbs.onReact), Boolean(cbs.onAnswerPrompt), Boolean(cbs.onSelectGallery)]);
      if (!force && sig === lastSig) return;
      lastSig = sig;

      const frag = document.createDocumentFragment();
      const reactionEntries = data.reactions
        ? Object.entries(data.reactions).filter(([, list]) => list.length > 0)
        : [];
      const hasAttachments = Boolean(data.attachments?.length);
      const hasBlocks = Boolean(data.blocks?.length);

      if (hasAttachments) {
        const row = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px', marginTop: '5px' });
        for (const blob of data.attachments!) {
          row.appendChild(renderAttachmentChip(blob, null, cbs.resolveBlobUrl));
        }
        frag.appendChild(row);
      }

      if (hasBlocks) {
        data.blocks!.forEach((block, idx) => {
          if (block.type === 'attachment') {
            const w = el('div', { marginTop: '5px' });
            w.appendChild(renderAttachmentChip(block.blob, block.intent, cbs.resolveBlobUrl));
            frag.appendChild(w);
          } else if (block.type === 'prompt') {
            frag.appendChild(renderPromptBlock(data.entryId, block, cbs, promptState, () => render(true)));
          } else if (block.type === 'gallery') {
            frag.appendChild(renderGalleryBlock(data.entryId, block, cbs));
          } else if (block.type === 'filmstrip') {
            const w = el(
              'div',
              { marginTop: '6px', display: 'flex', flexDirection: 'column', gap: '4px' },
              { 'data-testid': `thread-filmstrip-${data.entryId}-${idx}` },
            );
            if (block.title) {
              const t = el('span', { fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-muted, #94a3b8)' });
              t.textContent = block.title;
              w.appendChild(t);
            }
            const strip = el('div', { display: 'flex', gap: '4px', overflowX: 'auto' });
            for (const frame of block.frames) {
              const url = cbs.resolveBlobUrl ? cbs.resolveBlobUrl(frame.sha256) : '';
              if (url) {
                const img = el('img', {
                  width: '56px',
                  height: '40px',
                  borderRadius: '5px',
                  objectFit: 'cover',
                  flexShrink: '0',
                  border: '1px solid rgba(255,255,255,0.12)',
                });
                img.src = url;
                img.alt = frame.name;
                strip.appendChild(img);
              } else {
                strip.appendChild(renderAttachmentChip(frame, null, cbs.resolveBlobUrl));
              }
            }
            w.appendChild(strip);
            frag.appendChild(w);
          } else if (block.type === 'doodle') {
            frag.appendChild(renderDoodleBlock(block, cbs));
          }
        });
      }

      if (reactionEntries.length > 0 || cbs.onReact) {
        const rxRow = el(
          'div',
          { display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '4px', marginTop: '5px' },
          { 'data-testid': `thread-reactions-${data.entryId}` },
        );
        for (const [emoji, principals] of reactionEntries) {
          const pill = el(
            'button',
            {
              display: 'inline-flex',
              alignItems: 'center',
              gap: '3px',
              padding: '1px 6px',
              borderRadius: '999px',
              border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.12))',
              background: 'var(--dw-bgWell, rgba(255,255,255,0.05))',
              color: 'var(--dw-inkPrimary, var(--dw-ink))',
              fontSize: 'var(--dw-textMicro, 11px)',
              cursor: cbs.onReact ? 'pointer' : 'default',
            },
            { type: 'button' },
          );
          pill.disabled = !cbs.onReact;
          pill.textContent = `${emoji} ${principals.length}`;
          pill.addEventListener('click', () => cbs.onReact?.(data.entryId, emoji));
          rxRow.appendChild(pill);
        }
        if (cbs.onReact) {
          for (const emoji of QUICK_EMOJIS) {
            if (reactionEntries.some(([existing]) => existing === emoji)) continue;
            const btn = el(
              'button',
              {
                border: '1px solid transparent',
                background: 'transparent',
                padding: '0 4px',
                borderRadius: '999px',
                fontSize: 'var(--dw-textMicro, 11px)',
                opacity: '0.45',
                cursor: 'pointer',
              },
              { type: 'button', 'data-testid': `thread-quick-react-${data.entryId}-${emoji}`, title: `React with ${emoji}` },
            );
            btn.textContent = emoji;
            btn.addEventListener('click', () => cbs.onReact?.(data.entryId, emoji));
            rxRow.appendChild(btn);
          }
        }
        frag.appendChild(rxRow);
      }

      root.replaceChildren(frag);
    };

    current = (initialData ?? null) as ThreadRichBodyData | null;
    render(true);

    return {
      root,
      update(nextData: unknown) {
        current = (nextData ?? null) as ThreadRichBodyData | null;
        render(false);
      },
      destroy() {
        promptState.clear();
        root.replaceChildren();
        root.remove();
      },
    };
  };
}

export function createThreadFileAttachExtern(getOnUploadFile: () => ((file: File) => void) | undefined) {
  return (initialEnabled: unknown) => {
    const label = el(
      'label',
      {
        display: initialEnabled ? 'inline-flex' : 'none',
        alignItems: 'center',
        justifyContent: 'center',
        width: '26px',
        height: '26px',
        borderRadius: '6px',
        border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
        background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
        color: 'var(--dw-inkMuted, var(--dw-muted))',
        cursor: 'pointer',
        flexShrink: '0',
        fontSize: '12px',
      },
      { title: 'Attach image or file', 'data-testid': 'thread-attach-file-btn' },
    );
    const glyph = el('span');
    glyph.textContent = '📎';
    const inp = el('input', { display: 'none' }, {
      type: 'file',
      accept: 'image/png,image/jpeg,image/webp,image/gif,application/pdf,text/plain,text/markdown,application/json',
    });
    const onChange = () => {
      const f = inp.files?.[0];
      if (f) getOnUploadFile()?.(f);
      inp.value = '';
    };
    inp.addEventListener('change', onChange);
    label.append(glyph, inp);

    return {
      root: label,
      update(enabled: unknown) {
        label.style.display = enabled ? 'inline-flex' : 'none';
      },
      destroy() {
        inp.removeEventListener('change', onChange);
        label.remove();
      },
    };
  };
}

export interface ThreadRichBodyStandaloneCtx {
  getData(): ThreadRichBodyData;
  getCallbacks(): ThreadBlockActionCallbacks;
  subscribe(fn: () => void): () => void;
}

export function mountThreadRichBodyStandalone(
  rootEl: Element,
  ctx: ThreadRichBodyStandaloneCtx,
): { destroy(): void } {
  const factory = createThreadRichBodyExtern(() => ctx.getCallbacks());
  const handle = factory(ctx.getData());
  rootEl.appendChild(handle.root);
  const unsub = ctx.subscribe(() => handle.update(ctx.getData()));
  return {
    destroy() {
      unsub();
      handle.destroy();
    },
  };
}
