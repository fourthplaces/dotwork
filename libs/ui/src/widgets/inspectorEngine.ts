// Pure, zero-React Wall-25b DOM Schema-Driven Inspector Renderer (`@dotwork/ui/InspectorEngine`).
// Renders arbitrary custom-engine `InspectorSection[]` specs (all 16 control kinds + disclosure
// trays + paired row groups + provenance badges/popovers + inline diagnostics + lock/reset).
// Zero React, zero `.machine` imports, zero Studio state sidecars.

import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorSection,
} from '@dotwork/stage-protocol';
import type { InspectorViewCallbacks } from '../models.ts';
import { createColorPickerWidget } from './colorPicker.ts';
import '../studio-ui.dotproj/pc/inspector-controls.pc.css';

export interface InspectorEngineData {
  sections: readonly InspectorSection[];
}

function slugify(label: string): string {
  return (
    label
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'group'
  );
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  }
  return n;
}

function buildLabelRow(
  targetId: string | null,
  ctl: InspectorControlSpec,
  cbs: InspectorViewCallbacks,
  valueText?: string,
): HTMLElement {
  const prov: InspectorControlProvenance | undefined =
    'provenance' in ctl ? ctl.provenance : undefined;
  const locked = Boolean('locked' in ctl && ctl.locked);

  const head = el('div', {
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: '6px',
    minHeight: '18px',
  });

  const left = el('div', { display: 'inline-flex', alignItems: 'center', gap: '4px', minWidth: '0' });
  const lbl = el(
    'span',
    {
      fontSize: 'var(--dw-textMicro, 11px)',
      fontWeight: prov?.kind === 'override' || prov?.kind === 'variant' ? '600' : '500',
      color:
        prov?.kind === 'override' || prov?.kind === 'variant'
          ? 'var(--dw-accent, #85aed1)'
          : prov?.kind === 'token'
            ? 'var(--dw-live, #6ee7b7)'
            : 'var(--dw-inkMuted, #94a3b8)',
      overflow: 'hidden',
      textOverflow: 'ellipsis',
      whiteSpace: 'nowrap',
      cursor: prov?.resettable && cbs.onReset ? 'pointer' : 'default',
    },
    {
      title: prov?.label
        ? `${prov.label}${prov.resettable ? ' (Alt-click to reset)' : ''}`
        : ctl.label,
    },
  );
  lbl.textContent = ctl.label;
  if (prov?.resettable && cbs.onReset) {
    lbl.addEventListener('click', (e) => {
      if (e.altKey) {
        e.preventDefault();
        cbs.onReset?.(targetId, ctl.id);
      }
    });
  }
  left.appendChild(lbl);

  const activeSourceLayer = prov?.layers?.find((l) => l.status === 'active' && l.sourcePath);
  if (activeSourceLayer?.sourcePath && cbs.onJumpToSource) {
    const srcBtn = el(
      'button',
      {
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        fontSize: '10px',
        cursor: 'pointer',
        padding: '0 2px',
      },
      { type: 'button', title: `Jump to ${activeSourceLayer.sourceFile ?? activeSourceLayer.sourcePath}` },
    );
    srcBtn.textContent = '↗';
    srcBtn.addEventListener('click', () =>
      cbs.onJumpToSource?.(activeSourceLayer.sourcePath!, activeSourceLayer.sourceComponent ?? null),
    );
    left.appendChild(srcBtn);
  }
  head.appendChild(left);

  const right = el('div', { display: 'inline-flex', alignItems: 'center', gap: '4px', flexShrink: '0' });
  if (valueText !== undefined) {
    const valEl = el('span', {
      fontFamily: 'var(--dw-fontMono, monospace)',
      fontSize: 'var(--dw-textMicro, 11px)',
      color: 'var(--dw-inkPrimary, #f4f4f6)',
    });
    valEl.textContent = valueText;
    right.appendChild(valEl);
  }
  if (prov?.resettable && cbs.onReset) {
    const rst = el(
      'button',
      {
        border: 'none',
        background: 'transparent',
        color: 'var(--dw-inkMuted)',
        fontSize: '10px',
        cursor: 'pointer',
        padding: '0 2px',
      },
      { type: 'button', title: 'Reset override', 'data-testid': `reset-control-${ctl.id}` },
    );
    rst.textContent = '↺';
    rst.addEventListener('click', () => cbs.onReset?.(targetId, ctl.id));
    right.appendChild(rst);
  }
  if (cbs.onToggleLock && 'locked' in ctl) {
    const lck = el(
      'button',
      {
        border: 'none',
        background: 'transparent',
        color: locked ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
        fontSize: '10px',
        cursor: 'pointer',
        padding: '0 2px',
        opacity: locked ? '1' : '0.45',
      },
      { type: 'button', title: locked ? 'Unlock field' : 'Lock field' },
    );
    lck.textContent = locked ? '🔒' : '🔓';
    lck.addEventListener('click', () => cbs.onToggleLock?.(targetId, ctl.id, !locked));
    right.appendChild(lck);
  }
  head.appendChild(right);
  return head;
}

function renderControl(
  targetId: string | null,
  ctl: InspectorControlSpec,
  cbs: InspectorViewCallbacks,
  cleanups: Array<() => void>,
): HTMLElement {
  const row = el(
    'div',
    { display: 'flex', flexDirection: 'column', gap: '4px', minWidth: '0' },
    { 'data-testid': `inspector-control-${ctl.id}` },
  );

  switch (ctl.kind) {
    case 'slider': {
      const unit = ctl.unit ?? '';
      const fmt = (v: number) => `${Number(v.toFixed(2))}${unit}`;
      const head = buildLabelRow(targetId, ctl, cbs, fmt(ctl.value));
      const valSpan = head.querySelector('span:last-child');
      const range = el(
        'input',
        { width: '100%', margin: '0' },
        {
          type: 'range',
          min: String(ctl.min),
          max: String(ctl.max),
          step: String(ctl.step ?? 0.01),
          'aria-label': ctl.label,
          'data-testid': `insp-slider-${ctl.id}`,
        },
      );
      range.value = String(ctl.value);
      range.addEventListener('pointerdown', () => cbs.onControlDragStateChange?.(ctl.id, true));
      range.addEventListener('pointerup', () => cbs.onControlDragStateChange?.(ctl.id, false));
      range.addEventListener('input', () => {
        const n = Number(range.value);
        if (valSpan) valSpan.textContent = fmt(n);
        cbs.onChange(targetId, ctl.id, n, `${targetId ?? 'scene'}:${ctl.id}`);
      });
      row.append(head, range);
      break;
    }

    case 'number': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const inp = el(
        'input',
        {
          width: '100%',
          height: '26px',
          padding: '0 7px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontFamily: 'var(--dw-fontMono, monospace)',
          fontSize: '12px',
          boxSizing: 'border-box',
        },
        {
          type: 'number',
          step: String(ctl.step ?? 1),
          'aria-label': ctl.label,
          'data-testid': `insp-number-${ctl.id}`,
        },
      );
      if (ctl.min != null) inp.min = String(ctl.min);
      if (ctl.max != null) inp.max = String(ctl.max);
      inp.value = String(ctl.value);
      inp.addEventListener('change', () => {
        const n = Number(inp.value);
        if (Number.isFinite(n)) cbs.onChange(targetId, ctl.id, n);
      });
      row.appendChild(inp);
      break;
    }

    case 'vec2': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const grid = el('div', { display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: '4px' });
      const labels = ctl.labels ?? ['X', 'Y'];
      const vals = [ctl.value[0], ctl.value[1]];
      vals.forEach((v, idx) => {
        const box = el('label', {
          display: 'flex',
          alignItems: 'center',
          gap: '4px',
          height: '26px',
          padding: '0 6px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
        });
        const ax = el('span', { fontSize: '10px', color: 'var(--dw-inkMuted)' });
        ax.textContent = labels[idx] ?? (idx === 0 ? 'X' : 'Y');
        const inp = el(
          'input',
          {
            flex: '1',
            minWidth: '0',
            border: 'none',
            background: 'transparent',
            color: 'var(--dw-inkPrimary)',
            fontFamily: 'var(--dw-fontMono, monospace)',
            fontSize: '11px',
            outline: 'none',
          },
          { type: 'number', step: String(ctl.step ?? 1) },
        );
        inp.value = String(v);
        inp.addEventListener('change', () => {
          const n = Number(inp.value);
          if (!Number.isFinite(n)) return;
          const next: [number, number] = idx === 0 ? [n, ctl.value[1]] : [ctl.value[0], n];
          cbs.onChange(targetId, ctl.id, next);
        });
        box.append(ax, inp);
        grid.appendChild(box);
      });
      row.appendChild(grid);
      break;
    }

    case 'quad': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const grid = el('div', { display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: '3px' });
      const keys = ['top', 'right', 'bottom', 'left'] as const;
      const labels = ['T', 'R', 'B', 'L'] as const;
      keys.forEach((sideKey, idx) => {
        const inp = el(
          'input',
          {
            width: '100%',
            height: '24px',
            padding: '0 4px',
            borderRadius: '5px',
            border: '1px solid var(--dw-border)',
            background: 'var(--dw-bgWell)',
            color: 'var(--dw-inkPrimary)',
            fontFamily: 'var(--dw-fontMono, monospace)',
            fontSize: '11px',
            boxSizing: 'border-box',
          },
          { type: 'text', title: labels[idx] },
        );
        inp.value = String(ctl.value[sideKey] ?? '');
        inp.addEventListener('change', () => {
          const raw = inp.value.trim();
          const num = Number(raw);
          const parsed: number | string = raw !== '' && Number.isFinite(num) ? num : raw;
          cbs.onChange(targetId, ctl.id, { ...ctl.value, [sideKey]: parsed });
        });
        grid.appendChild(inp);
      });
      row.appendChild(grid);
      break;
    }

    case 'angle': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs, `${Math.round(ctl.value)}°`));
      const range = el(
        'input',
        { width: '100%', margin: '0' },
        { type: 'range', min: '0', max: '360', step: '1', 'aria-label': ctl.label },
      );
      range.value = String(ctl.value);
      range.addEventListener('input', () => {
        cbs.onChange(targetId, ctl.id, Number(range.value), `${targetId ?? 'scene'}:${ctl.id}`);
      });
      row.appendChild(range);
      break;
    }

    case 'color': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const picker = createColorPickerWidget({
        targetId,
        control: ctl,
        onChange: cbs.onChange,
        onControlDragStateChange: cbs.onControlDragStateChange,
        onSaveColorToken: cbs.onSaveColorToken,
        colorTokenTargetLabel: cbs.colorTokenTargetLabel,
      });
      cleanups.push(() => picker.destroy());
      row.appendChild(picker.root);
      break;
    }

    case 'segmented': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const bar = el('div', {
        display: 'flex',
        gap: '2px',
        padding: '2px',
        borderRadius: '7px',
        background: 'var(--dw-bgWell)',
        border: '1px solid var(--dw-border)',
      });
      for (const opt of ctl.options) {
        const active = ctl.value === opt.value;
        const btn = el(
          'button',
          {
            flex: '1',
            height: '22px',
            borderRadius: '5px',
            border: 'none',
            background: active ? 'var(--dw-bgWellActive, rgba(255,255,255,0.12))' : 'transparent',
            color: active ? 'var(--dw-inkPrimary)' : 'var(--dw-inkMuted)',
            fontSize: '11px',
            fontWeight: active ? '600' : '500',
            cursor: 'pointer',
          },
          { type: 'button', title: opt.label, 'data-testid': `insp-seg-${ctl.id}-${opt.value}` },
        );
        btn.textContent = opt.label;
        btn.addEventListener('click', () => cbs.onChange(targetId, ctl.id, opt.value));
        bar.appendChild(btn);
      }
      row.appendChild(bar);
      break;
    }

    case 'select': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const sel = el(
        'select',
        {
          width: '100%',
          height: '26px',
          padding: '0 6px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '12px',
        },
        { 'aria-label': ctl.label, 'data-testid': `insp-select-${ctl.id}` },
      );
      for (const opt of ctl.options) {
        const o = document.createElement('option');
        o.value = opt.value;
        o.textContent = opt.label;
        if (ctl.value === opt.value) o.selected = true;
        sel.appendChild(o);
      }
      sel.addEventListener('change', () => cbs.onChange(targetId, ctl.id, sel.value));
      row.appendChild(sel);
      break;
    }

    case 'toggle': {
      const line = el('div', {
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '8px',
      });
      const lbl = el('span', { fontSize: 'var(--dw-textXs, 12px)', color: 'var(--dw-inkPrimary)' });
      lbl.textContent = ctl.label;
      const btn = el(
        'button',
        {
          width: '32px',
          height: '18px',
          borderRadius: '999px',
          border: 'none',
          background: ctl.value ? 'var(--dw-accent, #85aed1)' : 'var(--dw-bgWell)',
          position: 'relative',
          cursor: 'pointer',
          padding: '0',
        },
        { type: 'button', role: 'switch', 'aria-checked': String(Boolean(ctl.value)), 'data-testid': `insp-toggle-${ctl.id}` },
      );
      const knob = el('span', {
        position: 'absolute',
        top: '2px',
        left: ctl.value ? '16px' : '2px',
        width: '14px',
        height: '14px',
        borderRadius: '999px',
        background: '#fff',
      });
      btn.appendChild(knob);
      btn.addEventListener('click', () => cbs.onChange(targetId, ctl.id, !ctl.value));
      line.append(lbl, btn);
      row.appendChild(line);
      break;
    }

    case 'text': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const inp = el(
        'input',
        {
          width: '100%',
          height: '26px',
          padding: '0 7px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '12px',
          boxSizing: 'border-box',
        },
        { type: 'text', placeholder: ctl.placeholder ?? '', 'data-testid': `insp-text-${ctl.id}` },
      );
      inp.value = ctl.value;
      inp.addEventListener('keydown', (e) => {
        e.stopPropagation();
        if (e.key === 'Enter') cbs.onChange(targetId, ctl.id, inp.value);
      });
      inp.addEventListener('change', () => cbs.onChange(targetId, ctl.id, inp.value));
      row.appendChild(inp);
      break;
    }

    case 'seed': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const box = el('div', { display: 'flex', gap: '4px' });
      const inp = el(
        'input',
        {
          flex: '1',
          minWidth: '0',
          height: '26px',
          padding: '0 7px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontFamily: 'var(--dw-fontMono, monospace)',
          fontSize: '12px',
        },
        { type: 'number' },
      );
      inp.value = String(ctl.value);
      inp.addEventListener('change', () => {
        const n = Number(inp.value);
        if (Number.isFinite(n)) cbs.onChange(targetId, ctl.id, n);
      });
      const roll = el(
        'button',
        {
          height: '26px',
          padding: '0 8px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '11px',
          cursor: 'pointer',
        },
        { type: 'button', title: 'Randomize seed' },
      );
      roll.textContent = '🎲';
      roll.addEventListener('click', () => {
        const cur = Math.max(1, Math.trunc(Number(inp.value) || Number(ctl.value) || 1));
        const nextSeed = (Math.imul(cur, 1664525) + 1013904223) >>> 0;
        cbs.onChange(targetId, ctl.id, (nextSeed % 99991) + 1);
      });
      box.append(inp, roll);
      row.appendChild(box);
      break;
    }

    case 'pills': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const wrap = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px' });
      const activeSet = new Set(ctl.value);
      for (const opt of ctl.options) {
        const active = activeSet.has(opt.value);
        const btn = el(
          'button',
          {
            height: '22px',
            padding: '0 8px',
            borderRadius: '999px',
            border: `1px solid ${active ? 'var(--dw-accentBorder)' : 'var(--dw-border)'}`,
            background: active ? 'var(--dw-accentSoft)' : 'transparent',
            color: active ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
            fontSize: '11px',
            cursor: 'pointer',
          },
          { type: 'button' },
        );
        btn.textContent = opt.label;
        btn.addEventListener('click', () => {
          cbs.onChange(targetId, ctl.id, opt.value);
        });
        wrap.appendChild(btn);
      }
      row.appendChild(wrap);
      break;
    }

    case 'alignMatrix': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const grid = el('div', {
        display: 'grid',
        gridTemplateColumns: 'repeat(3, 24px)',
        gap: '3px',
        padding: '4px',
        borderRadius: '7px',
        background: 'var(--dw-bgWell)',
        border: '1px solid var(--dw-border)',
        width: 'fit-content',
      });
      const vals = ['start', 'center', 'end'] as const;
      for (const y of vals) {
        for (const x of vals) {
          const encoded = `${x}:${y}`;
          const active = ctl.value === encoded;
          const dotBtn = el(
            'button',
            {
              width: '24px',
              height: '20px',
              borderRadius: '4px',
              border: 'none',
              background: active ? 'var(--dw-accentSoft)' : 'transparent',
              color: active ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
              cursor: 'pointer',
              fontSize: '10px',
            },
            { type: 'button', title: `${x} / ${y}` },
          );
          dotBtn.textContent = active ? '●' : '·';
          dotBtn.addEventListener('click', () => cbs.onChange(targetId, ctl.id, encoded));
          grid.appendChild(dotBtn);
        }
      }
      row.appendChild(grid);
      break;
    }

    case 'stylePreset': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const wrap = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px' });
      for (const opt of ctl.presets) {
        const active = ctl.value === opt.value;
        const btn = el(
          'button',
          {
            height: '22px',
            padding: '0 8px',
            borderRadius: '999px',
            border: `1px solid ${active ? 'var(--dw-accentBorder)' : 'var(--dw-border)'}`,
            background: active ? 'var(--dw-accentSoft)' : 'transparent',
            color: active ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
            fontSize: '11px',
            cursor: 'pointer',
          },
          { type: 'button', title: opt.summary ?? opt.label },
        );
        btn.textContent = opt.label;
        btn.addEventListener('click', () => {
          cbs.onChange(targetId, ctl.id, active ? '' : opt.value);
        });
        wrap.appendChild(btn);
      }
      row.appendChild(wrap);
      break;
    }

    case 'image': {
      row.appendChild(buildLabelRow(targetId, ctl, cbs));
      const inp = el(
        'input',
        {
          width: '100%',
          height: '26px',
          padding: '0 7px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '11px',
          boxSizing: 'border-box',
        },
        { type: 'text', placeholder: 'Image URL…' },
      );
      inp.value = ctl.value;
      inp.addEventListener('change', () => cbs.onChange(targetId, ctl.id, inp.value));
      row.appendChild(inp);
      break;
    }

    case 'action': {
      const btn = el(
        'button',
        {
          width: '100%',
          height: '28px',
          borderRadius: '7px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '12px',
          fontWeight: '500',
          cursor: 'pointer',
        },
        { type: 'button', 'data-testid': `insp-action-${ctl.id}` },
      );
      btn.textContent = ctl.label;
      btn.addEventListener('click', () => cbs.onChange(targetId, ctl.id, true));
      row.appendChild(btn);
      break;
    }
  }

  return row;
}

export function createInspectorEngineExtern(getCallbacks: () => InspectorViewCallbacks) {
  return (initialData: unknown) => {
    const root = el('div', { display: 'flex', flexDirection: 'column', gap: '8px', minWidth: '0' });
    const collapsedById = new Map<string, boolean>();
    let cleanups: Array<() => void> = [];
    let currentSections: readonly InspectorSection[] = [];

    const clearCleanups = () => {
      for (const fn of cleanups) fn();
      cleanups = [];
    };

    const render = () => {
      clearCleanups();
      const cbs = getCallbacks();
      const frag = document.createDocumentFragment();

      if (currentSections.length === 0) {
        const empty = el(
          'div',
          {
            padding: '24px 12px',
            textAlign: 'center',
            fontSize: 'var(--dw-textXs, 12px)',
            color: 'var(--dw-inkMuted, #94a3b8)',
          },
          { 'data-testid': 'design-inspector-empty' },
        );
        empty.textContent = 'Select a layer to inspect its properties.';
        frag.appendChild(empty);
        root.replaceChildren(frag);
        return;
      }

      for (const sec of currentSections) {
        const isCollapsed = collapsedById.get(sec.id) ?? Boolean(sec.defaultCollapsed);
        const secEl = el(
          'section',
          {
            display: 'flex',
            flexDirection: 'column',
            borderBottom: '1px solid var(--dw-border, rgba(255,255,255,0.08))',
            paddingBottom: isCollapsed ? '0' : '8px',
          },
          { 'data-testid': `inspector-section-${slugify(sec.title)}` },
        );

        const headBtn = el(
          'button',
          {
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            width: '100%',
            height: '30px',
            padding: '0 4px',
            border: 'none',
            background: 'transparent',
            color: 'var(--dw-inkMuted)',
            fontSize: '11px',
            fontWeight: '600',
            textTransform: 'uppercase',
            cursor: 'pointer',
          },
          { type: 'button', 'aria-expanded': String(!isCollapsed) },
        );
        const titleSpan = el('span');
        titleSpan.textContent = sec.title;
        const chev = el('span');
        chev.textContent = isCollapsed ? '▸' : '▾';
        headBtn.append(titleSpan, chev);
        headBtn.addEventListener('click', () => {
          collapsedById.set(sec.id, !isCollapsed);
          render();
        });
        secEl.appendChild(headBtn);

        if (!isCollapsed) {
          const body = el('div', {
            display: 'flex',
            flexDirection: 'column',
            gap: '8px',
            padding: '2px 4px 4px',
          });
          const targetId = sec.targetId ?? null;
          for (const ctl of sec.controls) {
            body.appendChild(renderControl(targetId, ctl, cbs, cleanups));
          }
          secEl.appendChild(body);
        }
        frag.appendChild(secEl);
      }

      root.replaceChildren(frag);
    };

    const extractSections = (raw: unknown): readonly InspectorSection[] => {
      if (Array.isArray(raw)) return raw as readonly InspectorSection[];
      if (raw && typeof raw === 'object' && 'sections' in raw) {
        return ((raw as InspectorEngineData).sections ?? []) as readonly InspectorSection[];
      }
      return [];
    };

    currentSections = extractSections(initialData);
    render();

    return {
      root,
      update(nextData: unknown) {
        currentSections = extractSections(nextData);
        render();
      },
      destroy() {
        clearCleanups();
        root.replaceChildren();
        root.remove();
      },
    };
  };
}

export interface InspectorEngineStandaloneCtx {
  getSections(): readonly InspectorSection[];
  getCallbacks(): InspectorViewCallbacks;
  subscribe(fn: () => void): () => void;
}

export function mountInspectorEngineStandalone(
  rootEl: Element,
  ctx: InspectorEngineStandaloneCtx,
): { destroy(): void } {
  const factory = createInspectorEngineExtern(() => ctx.getCallbacks());
  const handle = factory(ctx.getSections());
  rootEl.appendChild(handle.root);
  const unsub = ctx.subscribe(() => handle.update(ctx.getSections()));
  return {
    destroy() {
      unsub();
      handle.destroy();
    },
  };
}
