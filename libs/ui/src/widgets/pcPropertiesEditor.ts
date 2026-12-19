// Pure, zero-React Wall-25b DOM Paperclip Properties, Style Mixin & Page Overview Editor.
// Handles `PcPropertiesPanelData`, `PcStyleMixinInspectorData`, and `PageOverviewData`
// with inline provenance stack inspection, token autocomplete, live mixin preview swatch,
// and exact testid parity. Zero React, zero `.machine` imports, zero Studio state sidecars.

import type { InspectorControlProvenance } from '@dotwork/stage-protocol';
import type {
  PageOverviewData,
  PcInspectorStyleItem,
  PcPropertiesPanelCallbacks,
  PcPropertiesPanelData,
  PcStyleMixinInspectorCallbacks,
  PcStyleMixinInspectorData,
} from '../models.ts';

export interface PcPropertiesSlotBundle {
  pcDesign?: PcPropertiesPanelData | null;
  pcProperties?: PcPropertiesPanelData | null;
  styleMixin?: PcStyleMixinInspectorData | null;
  pageOverview?: PageOverviewData | null;
}

export interface PcPropertiesSlotCallbacks {
  pcCallbacks?: PcPropertiesPanelCallbacks;
  mixinCallbacks?: PcStyleMixinInspectorCallbacks;
  onFitAll?: () => void;
  onSelectArtboard?: (id: string) => void;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v !== undefined) n.setAttribute(k, v);
    }
  }
  return n;
}

function renderProvenanceDetail(
  prov: InspectorControlProvenance,
  cbs?: PcPropertiesPanelCallbacks,
): HTMLElement {
  const box = el('div', {
    display: 'flex',
    flexDirection: 'column',
    gap: '4px',
    padding: '6px 8px',
    borderRadius: '6px',
    background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
    border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
    fontSize: '11px',
  });
  const head = el('div', { display: 'flex', justifyContent: 'space-between', color: 'var(--dw-inkMuted)' });
  head.textContent = prov.label || prov.kind;
  box.appendChild(head);

  if (prov.renderedValue) {
    const rv = el('div', { fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-inkPrimary)' });
    rv.textContent = `Rendered: ${prov.renderedValue}`;
    box.appendChild(rv);
  }
  if (prov.clamped) {
    const cl = el('div', { color: 'var(--dw-warnInk, #fbbf24)' });
    cl.textContent = `Clamped by ${prov.clamped.byProp}: ${prov.clamped.authored} → ${prov.clamped.rendered}`;
    box.appendChild(cl);
  }
  if (prov.ineffective) {
    const inef = el('div', { color: 'var(--dw-warnInk, #fbbf24)' });
    inef.textContent = prov.ineffective.message;
    box.appendChild(inef);
  }
  for (const layer of prov.layers ?? []) {
    const row = el('div', {
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      gap: '6px',
      opacity: layer.status === 'active' ? '1' : '0.62',
    });
    const lbl = el('span');
    lbl.textContent = `${layer.originLabel}: ${layer.value}`;
    row.appendChild(lbl);
    if (layer.sourcePath && cbs?.onJumpToSource) {
      const btn = el(
        'button',
        { border: 'none', background: 'transparent', color: 'var(--dw-accent)', cursor: 'pointer', fontSize: '10px' },
        { type: 'button' },
      );
      btn.textContent = `${layer.sourceFile ?? layer.sourcePath} ↗`;
      btn.addEventListener('click', () => cbs.onJumpToSource?.(layer.sourcePath!, layer.sourceComponent ?? null));
      row.appendChild(btn);
    }
    box.appendChild(row);
  }
  for (const inact of prov.inactive ?? []) {
    const row = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '6px', color: 'var(--dw-inkMuted)' });
    const lbl = el('span');
    lbl.textContent = `${inact.conditionLabel}: ${inact.value}`;
    row.appendChild(lbl);
    if (inact.variantNames?.length && cbs?.onActivateVariant) {
      const btn = el(
        'button',
        { border: 'none', background: 'transparent', color: 'var(--dw-accent)', cursor: 'pointer', fontSize: '10px' },
        { type: 'button' },
      );
      btn.textContent = 'Activate';
      btn.addEventListener('click', () => cbs.onActivateVariant?.(inact.variantNames!));
      row.appendChild(btn);
    }
    box.appendChild(row);
  }
  return box;
}

const COMMON_PSEUDOS = [':hover', ':focus-visible', ':focus', ':active', ':disabled', '::placeholder', '::before', '::after'];

function renderPcPropertiesPanel(
  data: PcPropertiesPanelData,
  cbs: PcPropertiesPanelCallbacks,
  uiState: {
    expandedDecl: string | null;
    collapsed: Map<string, boolean>;
    adding: 'style' | 'pseudo' | 'global' | 'attr' | null;
    showInherited: boolean;
  },
  rerender: () => void,
): HTMLElement {
  const mode = data.mode ?? 'all';
  const showDesign = mode === 'all' || mode === 'design';
  const showProps = mode === 'all' || mode === 'properties';
  const readOnly = Boolean(data.isReadOnly);
  const nodeId = data.nodeId;

  const root = el('div', { display: 'flex', flexDirection: 'column', gap: '8px', padding: '8px 10px' }, { 'data-testid': 'pc-properties-panel' });

  // Datalist for token suggestions
  const tokenListId = `dw-tok-sug-${Math.abs(hashStr(nodeId ?? data.nodeName))}`;
  if (data.tokenSuggestions && data.tokenSuggestions.length > 0) {
    const dl = el('datalist', undefined, { id: tokenListId });
    for (const sug of data.tokenSuggestions.slice(0, 120)) {
      const opt = el('option', undefined, { value: sug });
      dl.appendChild(opt);
    }
    root.appendChild(dl);
  }

  // External banner
  if (data.externalInfo) {
    const card = el(
      'div',
      {
        padding: '8px',
        borderRadius: '8px',
        background: 'var(--dw-bgWell)',
        border: '1px solid var(--dw-borderHairline)',
        fontSize: '11px',
        color: 'var(--dw-inkMuted)',
      },
      { 'data-testid': 'pc-external-banner' },
    );
    card.textContent = `External component (${data.externalInfo.source})`;
    root.appendChild(card);
  }

  // Slot banner
  if (showProps && data.slotInfo) {
    const si = data.slotInfo;
    const card = el(
      'div',
      {
        display: 'flex',
        flexDirection: 'column',
        gap: '6px',
        padding: '8px',
        borderRadius: '8px',
        background: 'var(--dw-bgWell)',
        border: '1px solid var(--dw-borderHairline)',
        fontSize: '11px',
      },
      { 'data-testid': 'pc-slot-banner' },
    );
    const title = el('div', { fontWeight: '600', color: 'var(--dw-inkPrimary)' });
    title.textContent = `slot ${si.slotName} · ${si.state}`;
    card.appendChild(title);
    const btnRow = el('div', { display: 'flex', gap: '6px' });
    if (si.canOverrideInInstance && cbs.onOverrideSlot) {
      const btn = el(
        'button',
        { height: '24px', padding: '0 8px', borderRadius: '6px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' },
        { type: 'button', 'data-testid': 'pc-override-slot-btn' },
      );
      btn.textContent = 'Override Slot';
      btn.addEventListener('click', () => cbs.onOverrideSlot?.(si.ownerInstanceSourceId, si.slotName));
      btnRow.appendChild(btn);
    }
    if (si.canClearSlot && si.explicitInsertId && cbs.onResetSlot) {
      const btn = el(
        'button',
        { height: '24px', padding: '0 8px', borderRadius: '6px', border: '1px solid var(--dw-border)', background: 'transparent', color: 'var(--dw-inkMuted)', fontSize: '11px', cursor: 'pointer' },
        { type: 'button', 'data-testid': 'pc-reset-slot-btn' },
      );
      btn.textContent = 'Reset to Fallback';
      btn.addEventListener('click', () => cbs.onResetSlot?.(si.explicitInsertId!, si.slotName));
      btnRow.appendChild(btn);
    }
    if (btnRow.childElementCount > 0) card.appendChild(btnRow);
    root.appendChild(card);
  }

  // Multi-target implements switcher
  if (showProps && data.implementsContract && data.targetSiblings && data.targetSiblings.length > 0) {
    const sw = el(
      'div',
      { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '6px' },
      { 'data-testid': 'pc-implements-switcher' },
    );
    const lbl = el('span', { fontSize: '11px', color: 'var(--dw-inkMuted)' });
    lbl.textContent = data.implementsContract;
    const pills = el('div', { display: 'inline-flex', gap: '3px' });
    for (const sib of data.targetSiblings) {
      const b = el(
        'button',
        {
          height: '22px',
          padding: '0 7px',
          borderRadius: '5px',
          border: `1px solid ${sib.active ? 'var(--dw-accent)' : 'var(--dw-border)'}`,
          background: sib.active ? 'var(--dw-accentSoft)' : 'transparent',
          color: 'var(--dw-inkPrimary)',
          fontSize: '11px',
          cursor: 'pointer',
        },
        { type: 'button', 'data-testid': `pc-target-switch-${sib.target}` },
      );
      b.textContent = sib.label;
      b.addEventListener('click', () => cbs.onSwitchTarget?.(sib.file, sib.componentName));
      pills.appendChild(b);
    }
    sw.append(lbl, pills);
    root.appendChild(sw);
  }

  // Frame modes
  if (showDesign && nodeId && (data.availableModes?.length || data.modes?.length)) {
    const mWrap = el('div', { display: 'flex', flexDirection: 'column', gap: '6px' }, { 'data-testid': 'pc-frame-modes' });
    const activeModes = data.modes ?? [];
    if (activeModes.length > 0) {
      const chipRow = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px' });
      for (const m of activeModes) {
        const chip = el(
          'button',
          {
            height: '22px',
            padding: '0 7px',
            borderRadius: '5px',
            border: '1px solid var(--dw-accent)',
            background: 'var(--dw-accentSoft)',
            color: 'var(--dw-inkPrimary)',
            fontSize: '11px',
            cursor: 'pointer',
          },
          { type: 'button', 'data-testid': `pc-active-mode-${m}` },
        );
        chip.textContent = `${m} ×`;
        if (!readOnly && cbs.onSetModes) {
          chip.addEventListener('click', () =>
            cbs.onSetModes?.(nodeId, activeModes.filter((x) => x !== m)),
          );
        }
        chipRow.appendChild(chip);
      }
      mWrap.appendChild(chipRow);
    }
    if (!readOnly && cbs.onSetModes && data.availableModes && data.availableModes.length > 0) {
      const sel = el(
        'select',
        {
          height: '24px',
          padding: '0 6px',
          borderRadius: '6px',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgWell)',
          color: 'var(--dw-inkPrimary)',
          fontSize: '11px',
        },
        { 'data-testid': 'pc-frame-mode-select' },
      );
      const placeholder = el('option', undefined, { value: '' });
      placeholder.textContent = '+ Add frame mode…';
      sel.appendChild(placeholder);
      for (const opt of data.availableModes) {
        if (activeModes.includes(opt.refPath)) continue;
        const o = el('option', undefined, { value: opt.refPath });
        o.textContent = opt.label || opt.refPath;
        sel.appendChild(o);
      }
      sel.addEventListener('change', () => {
        if (sel.value) cbs.onSetModes?.(nodeId, [...activeModes, sel.value]);
      });
      mWrap.appendChild(sel);
    }
    root.appendChild(mWrap);
  }

  // Frame bounds
  if (showDesign && data.frameBounds) {
    const fb = data.frameBounds;
    const bRow = el(
      'div',
      { display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: '4px' },
      { 'data-testid': 'pc-prop-frame-bounds' },
    );
    const fields: Array<[keyof typeof fb, string]> = [
      ['x', 'X'],
      ['y', 'Y'],
      ['width', 'W'],
      ['height', 'H'],
    ];
    for (const [key, lbl] of fields) {
      const box = el('label', { display: 'flex', alignItems: 'center', gap: '3px', padding: '0 5px', height: '24px', borderRadius: '5px', background: 'var(--dw-bgWell)', border: '1px solid var(--dw-borderHairline)' });
      const sp = el('span', { fontSize: '10px', color: 'var(--dw-inkMuted)' });
      sp.textContent = lbl;
      const inp = el(
        'input',
        { width: '100%', minWidth: '0', border: 'none', background: 'transparent', color: 'var(--dw-inkPrimary)', fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '11px', outline: 'none' },
        { type: 'number', value: String(Math.round(fb[key])) },
      );
      inp.disabled = readOnly || !nodeId || !cbs.onSetFrameBounds;
      inp.addEventListener('change', () => {
        const n = Number(inp.value);
        if (nodeId && Number.isFinite(n)) cbs.onSetFrameBounds?.(nodeId, { ...fb, [key]: n });
      });
      box.append(sp, inp);
      bRow.appendChild(box);
    }
    root.appendChild(bRow);
  }

  // Text content editor (Properties mode)
  if (showProps && data.textValue !== null && data.textValue !== undefined && nodeId) {
    const tSec = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
    const tLbl = el('span', { fontSize: '11px', fontWeight: '600', color: 'var(--dw-inkMuted)' });
    tLbl.textContent = 'Text Content';
    const ta = el(
      'textarea',
      {
        width: '100%',
        minHeight: '52px',
        padding: '6px 8px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border)',
        background: 'var(--dw-bgWell)',
        color: 'var(--dw-inkPrimary)',
        fontFamily: 'inherit',
        fontSize: '12px',
        boxSizing: 'border-box',
      },
      { 'data-testid': 'pc-text-value-input' },
    );
    ta.value = data.textValue;
    ta.disabled = readOnly || !cbs.onSetTextValue;
    ta.addEventListener('change', () => cbs.onSetTextValue?.(nodeId, ta.value));
    tSec.append(tLbl, ta);
    root.appendChild(tSec);
  }

  // Helper to build a collapsible section
  const makeSection = (
    key: string,
    title: string,
    defaultCollapsed: boolean,
    addBtnTestId?: string,
    onAddClick?: () => void,
  ) => {
    const isCollapsed = uiState.collapsed.get(key) ?? defaultCollapsed;
    const sec = el('section', { display: 'flex', flexDirection: 'column', gap: '6px', borderTop: '1px solid var(--dw-borderHairline)', paddingTop: '8px' });
    const head = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '6px' });
    const toggleBtn = el(
      'button',
      { display: 'inline-flex', alignItems: 'center', gap: '5px', border: 'none', background: 'transparent', color: 'var(--dw-inkPrimary)', fontSize: '12px', fontWeight: '600', cursor: 'pointer', padding: '0' },
      { type: 'button' },
    );
    toggleBtn.textContent = `${isCollapsed ? '▸' : '▾'} ${title}`;
    toggleBtn.addEventListener('click', () => {
      uiState.collapsed.set(key, !isCollapsed);
      rerender();
    });
    head.appendChild(toggleBtn);
    if (addBtnTestId && onAddClick && !readOnly) {
      const addBtn = el(
        'button',
        { width: '20px', height: '20px', borderRadius: '4px', border: '1px solid var(--dw-borderHairline)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', cursor: 'pointer', fontSize: '12px', lineHeight: '1' },
        { type: 'button', 'data-testid': addBtnTestId, title: `Add ${title}` },
      );
      addBtn.textContent = '+';
      addBtn.addEventListener('click', onAddClick);
      head.appendChild(addBtn);
    }
    sec.appendChild(head);
    const body = el('div', { display: isCollapsed ? 'none' : 'flex', flexDirection: 'column', gap: '4px' });
    sec.appendChild(body);
    return { sec, body };
  };

  const renderDeclRow = (
    item: PcInspectorStyleItem,
    prefix: 'decl' | 'inherited',
    onCommit?: (val: string) => void,
    onRemove?: () => void,
  ) => {
    const wrap = el('div', { display: 'flex', flexDirection: 'column', gap: '3px' }, item.diagnostic ? { 'data-testid': `pc-decl-diag-${item.property}` } : prefix === 'inherited' ? { 'data-testid': `pc-inherited-row-${item.property}` } : undefined);
    const row = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
    const pill = el(
      'button',
      {
        maxWidth: '46%',
        overflow: 'hidden',
        textOverflow: 'ellipsis',
        whiteSpace: 'nowrap',
        border: 'none',
        borderRadius: '4px',
        padding: '2px 5px',
        background: item.originKind === 'overridden' ? 'var(--dw-accentSoft)' : 'var(--dw-bgWell)',
        color: item.originKind === 'token' ? 'var(--dw-live, #6ee7b7)' : item.originKind === 'overridden' ? 'var(--dw-accent)' : 'var(--dw-inkMuted)',
        fontFamily: 'var(--dw-fontMono, monospace)',
        fontSize: '11px',
        cursor: 'pointer',
        textAlign: 'left',
      },
      { type: 'button', title: item.originSummary, 'data-testid': `pc-${prefix}-pill-${item.property}` },
    );
    pill.textContent = item.property;
    const expandKey = `${prefix}:${item.property}`;
    pill.addEventListener('click', () => {
      uiState.expandedDecl = uiState.expandedDecl === expandKey ? null : expandKey;
      rerender();
    });

    const valIn = el(
      'input',
      {
        flex: '1',
        minWidth: '0',
        height: '22px',
        padding: '0 6px',
        borderRadius: '4px',
        border: '1px solid var(--dw-borderHairline)',
        background: 'var(--dw-bgWell)',
        color: 'var(--dw-inkPrimary)',
        fontFamily: 'var(--dw-fontMono, monospace)',
        fontSize: '11px',
      },
      {
        type: 'text',
        value: item.displayValue,
        ...(data.tokenSuggestions?.length ? { list: tokenListId } : {}),
      },
    );
    valIn.disabled = readOnly || !onCommit;
    valIn.addEventListener('change', () => onCommit?.(valIn.value));
    row.append(pill, valIn);

    if (!readOnly && item.removable && onRemove) {
      const del = el(
        'button',
        { width: '18px', height: '18px', border: 'none', borderRadius: '4px', background: 'transparent', color: 'var(--dw-inkMuted)', cursor: 'pointer', fontSize: '12px' },
        { type: 'button', 'data-testid': `pc-decl-remove-${item.property}`, title: `Remove ${item.property}` },
      );
      del.textContent = '×';
      del.addEventListener('click', onRemove);
      row.appendChild(del);
    }
    wrap.appendChild(row);

    if (item.diagnostic) {
      const diagEl = el(
        'div',
        { fontSize: '10px', color: item.diagnostic.severity === 'error' ? 'var(--dw-danger)' : 'var(--dw-warnInk, #fbbf24)', paddingLeft: '4px' },
        { 'data-testid': `pc-decl-inline-diag-${item.property}` },
      );
      diagEl.textContent = item.diagnostic.message;
      wrap.appendChild(diagEl);
    }

    if (uiState.expandedDecl === expandKey) {
      const orig = item.provenanceDetail
        ? renderProvenanceDetail(item.provenanceDetail, cbs)
        : (() => {
            const c = el('div', { fontSize: '11px', color: 'var(--dw-inkMuted)', padding: '4px 6px', borderRadius: '5px', background: 'var(--dw-bgWell)' });
            c.textContent = item.originSummary;
            return c;
          })();
      orig.setAttribute('data-testid', `pc-${prefix}-origin-${item.property}`);
      wrap.appendChild(orig);
    }

    return wrap;
  };

  // Style Declarations section
  if (showDesign) {
    const styleSec = makeSection(
      'styles',
      data.styleSectionTitle || 'Style',
      Boolean(data.defaultStyleCollapsed),
      cbs.onSetStyleDecl ? 'pc-style-add-btn' : undefined,
      () => {
        uiState.collapsed.set('styles', false);
        uiState.adding = uiState.adding === 'style' ? null : 'style';
        rerender();
      },
    );

    for (const item of data.styles) {
      styleSec.body.appendChild(
        renderDeclRow(
          item,
          'decl',
          nodeId && cbs.onSetStyleDecl ? (v) => cbs.onSetStyleDecl?.(nodeId, item.property, v) : undefined,
          nodeId && cbs.onRemoveStyleDecl ? () => cbs.onRemoveStyleDecl?.(nodeId, item.property) : undefined,
        ),
      );
    }

    if (uiState.adding === 'style' && nodeId && cbs.onSetStyleDecl) {
      const form = el('div', { display: 'flex', gap: '4px', paddingTop: '4px' });
      const pIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'property', 'data-testid': 'pc-style-new-prop' });
      const vIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'value', 'data-testid': 'pc-style-new-val', ...(data.tokenSuggestions?.length ? { list: tokenListId } : {}) });
      const sub = el('button', { height: '24px', padding: '0 8px', borderRadius: '4px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'pc-style-new-submit' });
      sub.textContent = 'Add';
      const commit = () => {
        const p = pIn.value.trim();
        const v = vIn.value.trim();
        if (p && v) {
          cbs.onSetStyleDecl?.(nodeId, p, v);
          uiState.adding = null;
          rerender();
        }
      };
      sub.addEventListener('click', commit);
      vIn.addEventListener('keydown', (e) => { if (e.key === 'Enter') commit(); });
      form.append(pIn, vIn, sub);
      styleSec.body.appendChild(form);
    }

    // Inherited & inactive styles toggle
    const inherited = data.inheritedAndInactiveStyles ?? [];
    if (inherited.length > 0) {
      const inhWrap = el('div', { display: 'flex', flexDirection: 'column', gap: '4px', marginTop: '4px' }, { 'data-testid': 'pc-inherited-inactive-section' });
      const inhBtn = el('button', { border: 'none', background: 'transparent', color: 'var(--dw-inkMuted)', fontSize: '11px', textAlign: 'left', cursor: 'pointer', padding: '2px 0' }, { type: 'button', 'data-testid': 'pc-inherited-inactive-toggle' });
      inhBtn.textContent = `${uiState.showInherited ? '▾' : '▸'} Inherited & inactive (${inherited.length})`;
      inhBtn.addEventListener('click', () => {
        uiState.showInherited = !uiState.showInherited;
        rerender();
      });
      inhWrap.appendChild(inhBtn);
      if (uiState.showInherited) {
        for (const item of inherited) {
          inhWrap.appendChild(
            renderDeclRow(
              item,
              'inherited',
              nodeId && cbs.onSetStyleDecl ? (v) => cbs.onSetStyleDecl?.(nodeId, item.property, v) : undefined,
            ),
          );
        }
      }
      styleSec.body.appendChild(inhWrap);
    }
    root.appendChild(styleSec.sec);

    // Pseudo-states section
    const pseudos = data.pseudoStyles ?? [];
    if (pseudos.length > 0 || (!readOnly && cbs.onSetPseudoStyleDecl)) {
      const pSec = makeSection(
        'pseudo',
        'Pseudo States',
        pseudos.length === 0,
        cbs.onSetPseudoStyleDecl ? 'pc-pseudo-add-btn' : undefined,
        () => {
          uiState.collapsed.set('pseudo', false);
          uiState.adding = uiState.adding === 'pseudo' ? null : 'pseudo';
          rerender();
        },
      );
      for (const grp of pseudos) {
        const gEl = el('div', { display: 'flex', flexDirection: 'column', gap: '3px' }, { 'data-testid': `pc-pseudo-group-${grp.pseudo}` });
        const gHead = el('div', { fontSize: '11px', fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-accent)' });
        gHead.textContent = grp.pseudo;
        gEl.appendChild(gHead);
        for (const st of grp.styles) {
          const r = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
          const pLbl = el('span', { fontSize: '11px', fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-inkMuted)', minWidth: '72px' });
          pLbl.textContent = st.property;
          const vIn = el('input', { flex: '1', minWidth: '0', height: '22px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-borderHairline)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '11px' }, { value: st.displayValue });
          vIn.disabled = readOnly || !cbs.onSetPseudoStyleDecl;
          vIn.addEventListener('change', () => nodeId && cbs.onSetPseudoStyleDecl?.(nodeId, grp.pseudo, st.property, vIn.value));
          r.append(pLbl, vIn);
          if (!readOnly && cbs.onRemovePseudoStyleDecl && nodeId) {
            const del = el('button', { border: 'none', background: 'transparent', color: 'var(--dw-inkMuted)', cursor: 'pointer' }, { type: 'button', 'data-testid': `pc-pseudo-del-${grp.pseudo}-${st.property}` });
            del.textContent = '×';
            del.addEventListener('click', () => cbs.onRemovePseudoStyleDecl?.(nodeId, grp.pseudo, st.property));
            r.appendChild(del);
          }
          gEl.appendChild(r);
        }
        pSec.body.appendChild(gEl);
      }
      if (uiState.adding === 'pseudo' && nodeId && cbs.onSetPseudoStyleDecl) {
        const form = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
        const sel = el('select', { height: '24px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { 'data-testid': 'pc-pseudo-new-selector' });
        for (const ps of COMMON_PSEUDOS) {
          const o = el('option', undefined, { value: ps });
          o.textContent = ps;
          sel.appendChild(o);
        }
        const row2 = el('div', { display: 'flex', gap: '4px' });
        const pIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'property', 'data-testid': 'pc-pseudo-new-prop' });
        const vIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'value', 'data-testid': 'pc-pseudo-new-val' });
        const sub = el('button', { height: '24px', padding: '0 8px', borderRadius: '4px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'pc-pseudo-new-submit' });
        sub.textContent = 'Add';
        sub.addEventListener('click', () => {
          if (pIn.value.trim() && vIn.value.trim()) {
            cbs.onSetPseudoStyleDecl?.(nodeId, sel.value, pIn.value.trim(), vIn.value.trim());
            uiState.adding = null;
            rerender();
          }
        });
        row2.append(pIn, vIn, sub);
        form.append(sel, row2);
        pSec.body.appendChild(form);
      }
      root.appendChild(pSec.sec);
    }

    // Global Target Styles section
    const globals = data.globalStyles ?? [];
    if (globals.length > 0 || (!readOnly && cbs.onSetGlobalStyleDecl)) {
      const gSec = makeSection(
        'global',
        'Global Targets',
        globals.length === 0,
        cbs.onSetGlobalStyleDecl ? 'pc-global-add-btn' : undefined,
        () => {
          uiState.collapsed.set('global', false);
          uiState.adding = uiState.adding === 'global' ? null : 'global';
          rerender();
        },
      );
      for (const grp of globals) {
        const gEl = el('div', { display: 'flex', flexDirection: 'column', gap: '3px' }, { 'data-testid': `pc-global-group-${grp.target}` });
        const gHead = el('div', { fontSize: '11px', fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-warnInk, #fbbf24)' });
        gHead.textContent = `global "${grp.target}"`;
        gEl.appendChild(gHead);
        for (const st of grp.styles) {
          const r = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
          const pLbl = el('span', { fontSize: '11px', fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-inkMuted)', minWidth: '72px' });
          pLbl.textContent = st.property;
          const vIn = el('input', { flex: '1', minWidth: '0', height: '22px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-borderHairline)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '11px' }, { value: st.displayValue });
          vIn.disabled = readOnly || !cbs.onSetGlobalStyleDecl;
          vIn.addEventListener('change', () => nodeId && cbs.onSetGlobalStyleDecl?.(nodeId, grp.target, st.property, vIn.value));
          r.append(pLbl, vIn);
          if (!readOnly && cbs.onRemoveGlobalStyleDecl && nodeId) {
            const del = el('button', { border: 'none', background: 'transparent', color: 'var(--dw-inkMuted)', cursor: 'pointer' }, { type: 'button', 'data-testid': `pc-global-del-${grp.target}-${st.property}` });
            del.textContent = '×';
            del.addEventListener('click', () => cbs.onRemoveGlobalStyleDecl?.(nodeId, grp.target, st.property));
            r.appendChild(del);
          }
          gEl.appendChild(r);
        }
        gSec.body.appendChild(gEl);
      }
      if (uiState.adding === 'global' && nodeId && cbs.onSetGlobalStyleDecl) {
        const form = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
        const tIn = el('input', { height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: data.globalTargetSuggestions?.[0] ?? 'a, h1', 'data-testid': 'pc-global-new-target' });
        const row2 = el('div', { display: 'flex', gap: '4px' });
        const pIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'property', 'data-testid': 'pc-global-new-prop' });
        const vIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'value', 'data-testid': 'pc-global-new-val' });
        const sub = el('button', { height: '24px', padding: '0 8px', borderRadius: '4px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'pc-global-new-submit' });
        sub.textContent = 'Add';
        sub.addEventListener('click', () => {
          if (tIn.value.trim() && pIn.value.trim() && vIn.value.trim()) {
            cbs.onSetGlobalStyleDecl?.(nodeId, tIn.value.trim(), pIn.value.trim(), vIn.value.trim());
            uiState.adding = null;
            rerender();
          }
        });
        row2.append(pIn, vIn, sub);
        form.append(tIn, row2);
        gSec.body.appendChild(form);
      }
      root.appendChild(gSec.sec);
    }
  }

  // Attributes & UsedBy (Properties mode)
  if (showProps) {
    if (data.attributes.length > 0 || (!readOnly && cbs.onSetAttr)) {
      const aSec = makeSection(
        'attrs',
        'Attributes',
        false,
        cbs.onSetAttr ? 'pc-attr-add-btn' : undefined,
        () => {
          uiState.collapsed.set('attrs', false);
          uiState.adding = uiState.adding === 'attr' ? null : 'attr';
          rerender();
        },
      );
      for (const attr of data.attributes) {
        const r = el('div', { display: 'flex', alignItems: 'center', gap: '4px' });
        const lbl = el('span', { fontSize: '11px', fontFamily: 'var(--dw-fontMono, monospace)', color: 'var(--dw-inkMuted)', minWidth: '72px' }, { title: attr.originSummary });
        lbl.textContent = attr.name;
        const inp = el('input', { flex: '1', minWidth: '0', height: '22px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-borderHairline)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '11px' }, { value: attr.displayValue });
        inp.disabled = readOnly || !cbs.onSetAttr;
        inp.addEventListener('change', () => nodeId && cbs.onSetAttr?.(nodeId, attr.name, inp.value));
        r.append(lbl, inp);
        if (!readOnly && cbs.onRemoveAttr && nodeId) {
          const del = el('button', { border: 'none', background: 'transparent', color: 'var(--dw-inkMuted)', cursor: 'pointer' }, { type: 'button', 'data-testid': `pc-attr-del-${attr.name}` });
          del.textContent = '×';
          del.addEventListener('click', () => cbs.onRemoveAttr?.(nodeId, attr.name));
          r.appendChild(del);
        }
        aSec.body.appendChild(r);
      }
      if (uiState.adding === 'attr' && nodeId && cbs.onSetAttr) {
        const form = el('div', { display: 'flex', gap: '4px' });
        const nIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'name', 'data-testid': 'pc-attr-new-name' });
        const vIn = el('input', { flex: '1', minWidth: '0', height: '24px', padding: '0 6px', borderRadius: '4px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px' }, { placeholder: 'value', 'data-testid': 'pc-attr-new-val' });
        const sub = el('button', { height: '24px', padding: '0 8px', borderRadius: '4px', border: '1px solid var(--dw-accent)', background: 'var(--dw-accentSoft)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', 'data-testid': 'pc-attr-new-submit' });
        sub.textContent = 'Add';
        sub.addEventListener('click', () => {
          if (nIn.value.trim()) {
            cbs.onSetAttr?.(nodeId, nIn.value.trim(), vIn.value.trim());
            uiState.adding = null;
            rerender();
          }
        });
        form.append(nIn, vIn, sub);
        aSec.body.appendChild(form);
      }
      root.appendChild(aSec.sec);
    }

    if (data.usedBy.length > 0) {
      const uSec = makeSection('usedBy', `Used By (${data.usedBy.length})`, false);
      for (const item of data.usedBy) {
        const btn = el(
          'button',
          { display: 'flex', justifyContent: 'space-between', width: '100%', padding: '4px 6px', borderRadius: '5px', border: 'none', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer', textAlign: 'left' },
          { type: 'button' },
        );
        btn.textContent = item.component ? `${item.component} · ${item.file}` : item.file;
        btn.addEventListener('click', () => cbs.onJumpToUsedBy?.(item));
        uSec.body.appendChild(btn);
      }
      root.appendChild(uSec.sec);
    }
  }

  return root;
}

function renderStyleMixinInspector(
  mixin: PcStyleMixinInspectorData,
  cbs: PcStyleMixinInspectorCallbacks,
  uiState: {
    expandedDecl: string | null;
    collapsed: Map<string, boolean>;
    adding: 'style' | 'pseudo' | 'global' | 'attr' | null;
    showInherited: boolean;
    pickerOpen: boolean;
  },
  rerender: () => void,
): HTMLElement {
  const wrap = el('div', { display: 'flex', flexDirection: 'column', gap: '8px', padding: '8px 10px' }, { 'data-testid': 'pc-style-mixin-inspector' });
  const head = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '6px' });
  const title = el('span', { fontSize: '12px', fontWeight: '600', color: 'var(--dw-inkPrimary)' });
  title.textContent = mixin.name;
  const right = el('div', { display: 'inline-flex', alignItems: 'center', gap: '4px' });
  const badge = el('span', { padding: '1px 6px', borderRadius: '999px', background: 'var(--dw-bgWell)', fontSize: '10px', color: 'var(--dw-inkMuted)' });
  badge.textContent = mixin.isPublic ? 'public style' : 'style';
  const closeBtn = el('button', { width: '20px', height: '20px', border: 'none', borderRadius: '4px', background: 'transparent', color: 'var(--dw-inkMuted)', cursor: 'pointer' }, { type: 'button', 'data-testid': 'pc-style-mixin-close', title: 'Close style inspector' });
  closeBtn.textContent = '×';
  closeBtn.addEventListener('click', () => cbs.onClose());
  right.append(badge, closeBtn);
  head.append(title, right);
  wrap.appendChild(head);

  const meta = el('div', { display: 'flex', flexWrap: 'wrap', gap: '6px', fontSize: '11px', color: 'var(--dw-inkMuted)' });
  const fileEl = el('span');
  fileEl.textContent = mixin.sourceFile.split('/').pop() ?? mixin.sourceFile;
  const reuse = el('span', { padding: '1px 6px', borderRadius: '999px', background: 'var(--dw-bgWell)', fontSize: '10px' }, { 'data-testid': 'pc-style-mixin-reuse-chip' });
  const rc = mixin.reuseCount ?? 0;
  reuse.textContent = `Used by ${rc} ${rc === 1 ? 'element' : 'elements'}`;
  meta.append(fileEl, reuse);
  wrap.appendChild(meta);

  // Live swatch
  const stage = el(
    'div',
    {
      padding: '14px',
      borderRadius: '8px',
      border: '1px solid var(--dw-border)',
      background: 'repeating-conic-gradient(rgba(128,128,128,0.08) 0% 25%, transparent 0% 50%) 50% / 12px 12px',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      minHeight: '72px',
    },
    { 'data-testid': 'pc-style-mixin-preview-stage' },
  );
  const swatch = el(
    'div',
    {
      minWidth: '96px',
      minHeight: '34px',
      padding: '8px 14px',
      borderRadius: '8px',
      display: 'inline-flex',
      alignItems: 'center',
      justifyContent: 'center',
      fontSize: '13px',
    },
    { 'data-testid': 'pc-style-mixin-preview-swatch' },
  );
  for (const [k, v] of Object.entries(mixin.previewCss ?? {})) {
    (swatch.style as unknown as Record<string, string>)[k] = typeof v === 'number' ? String(v) : v;
  }
  swatch.textContent = mixin.activeVariant ? `${mixin.name} · ${mixin.activeVariant}` : mixin.name;
  stage.appendChild(swatch);
  wrap.appendChild(stage);

  // State bar
  const existingStates: string[] = [];
  const seen = new Set<string>();
  for (const combo of mixin.nestedVariants) {
    const lbl = combo.join('+');
    if (lbl && !seen.has(lbl)) {
      seen.add(lbl);
      existingStates.push(lbl);
    }
  }
  if (mixin.activeVariant && !seen.has(mixin.activeVariant)) {
    seen.add(mixin.activeVariant);
    existingStates.push(mixin.activeVariant);
  }
  const addableStates = mixin.availableStateOptions.filter((o) => !seen.has(o));

  const bar = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px', position: 'relative' }, { 'data-testid': 'pc-style-mixin-state-bar' });
  const makePill = (label: string, active: boolean, testId: string, onClick: () => void) => {
    const b = el(
      'button',
      {
        height: '22px',
        padding: '0 8px',
        borderRadius: '6px',
        border: `1px solid ${active ? 'var(--dw-accent)' : 'var(--dw-border)'}`,
        background: active ? 'var(--dw-accentSoft)' : 'transparent',
        color: 'var(--dw-inkPrimary)',
        fontSize: '11px',
        cursor: 'pointer',
      },
      { type: 'button', 'data-testid': testId },
    );
    b.textContent = label;
    b.addEventListener('click', onClick);
    return b;
  };
  bar.appendChild(
    makePill('Default', mixin.activeVariant === null, 'pc-style-mixin-state-default', () => {
      uiState.pickerOpen = false;
      cbs.onSelectVariant(null);
    }),
  );
  for (const st of existingStates) {
    bar.appendChild(
      makePill(st, mixin.activeVariant === st, `pc-style-mixin-state-${st}`, () => {
        uiState.pickerOpen = false;
        cbs.onSelectVariant(st);
      }),
    );
  }
  if (!mixin.isReadOnly && addableStates.length > 0) {
    const addBtn = makePill('+ State', false, 'pc-style-mixin-add-state-btn', () => {
      uiState.pickerOpen = !uiState.pickerOpen;
      rerender();
    });
    bar.appendChild(addBtn);
    if (uiState.pickerOpen) {
      const menu = el(
        'div',
        { position: 'absolute', top: '26px', left: '0', zIndex: '40', minWidth: '156px', padding: '4px', borderRadius: '8px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgPanel)', display: 'flex', flexDirection: 'column', gap: '2px' },
        { 'data-testid': 'pc-style-mixin-state-menu' },
      );
      for (const opt of addableStates) {
        const ob = el('button', { textAlign: 'left', padding: '4px 8px', borderRadius: '5px', border: 'none', background: 'transparent', color: 'var(--dw-inkPrimary)', fontSize: '12px', cursor: 'pointer' }, { type: 'button', 'data-testid': `pc-style-mixin-pick-${opt}` });
        ob.textContent = opt;
        ob.addEventListener('click', () => {
          uiState.pickerOpen = false;
          cbs.onSelectVariant(opt);
        });
        menu.appendChild(ob);
      }
      bar.appendChild(menu);
    }
  }
  wrap.appendChild(bar);

  // Embedded declarations editor
  wrap.appendChild(
    renderPcPropertiesPanel(
      {
        mode: 'design',
        nodeId: `style:${mixin.name}`,
        nodeName: mixin.name,
        nodeTag: 'style',
        activeVariantCombo: mixin.activeVariant ? [mixin.activeVariant] : [],
        styles: mixin.styles,
        pseudoStyles: mixin.pseudoStyles,
        globalStyles: mixin.globalStyles,
        globalTargetSuggestions: mixin.globalTargetSuggestions,
        attributes: [],
        usedBy: [],
        tokenSuggestions: mixin.tokenSuggestions,
        isReadOnly: mixin.isReadOnly,
        suppressDiagnosticsCard: true,
        styleSectionTitle: mixin.activeVariant ? `State: ${mixin.activeVariant}` : 'Declarations',
        defaultStyleCollapsed: false,
      },
      {
        onSetStyleDecl: cbs.onSetDecl ? (_id, p, v) => cbs.onSetDecl?.(p, v) : undefined,
        onRemoveStyleDecl: cbs.onRemoveDecl ? (_id, p) => cbs.onRemoveDecl?.(p) : undefined,
        onSetPseudoStyleDecl: cbs.onSetPseudoDecl
          ? (_id, ps, p, v) => cbs.onSetPseudoDecl?.(ps, p, v)
          : undefined,
        onRemovePseudoStyleDecl: cbs.onRemovePseudoDecl
          ? (_id, ps, p) => cbs.onRemovePseudoDecl?.(ps, p)
          : undefined,
        onSetGlobalStyleDecl: cbs.onSetGlobalDecl
          ? (_id, t, p, v) => cbs.onSetGlobalDecl?.(t, p, v)
          : undefined,
        onRemoveGlobalStyleDecl: cbs.onRemoveGlobalDecl
          ? (_id, t, p) => cbs.onRemoveGlobalDecl?.(t, p)
          : undefined,
      },
      uiState,
      rerender,
    ),
  );
  return wrap;
}

function renderPageOverview(
  ov: PageOverviewData,
  cbs: PcPropertiesSlotCallbacks,
): HTMLElement {
  const root = el('div', { display: 'flex', flexDirection: 'column', gap: '10px', padding: '10px' }, { 'data-testid': 'right-page-overview' });
  const head = el('div', { display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '8px' });
  const tw = el('div', { display: 'flex', flexDirection: 'column', gap: '2px' });
  const k = el('span', { fontSize: '10px', textTransform: 'uppercase', color: 'var(--dw-inkMuted)' });
  k.textContent = 'Page';
  const f = el('span', { fontSize: '12px', fontWeight: '600', color: 'var(--dw-inkPrimary)' });
  f.textContent = ov.fileLabel;
  tw.append(k, f);
  const fit = el('button', { height: '22px', padding: '0 8px', borderRadius: '5px', border: '1px solid var(--dw-border)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '11px', cursor: 'pointer' }, { type: 'button', title: 'Fit all artboards (⌘0)' });
  fit.textContent = 'Fit all';
  fit.addEventListener('click', () => cbs.onFitAll?.());
  head.append(tw, fit);
  root.appendChild(head);

  if (ov.artboards.length > 0) {
    const sec = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
    const lbl = el('div', { display: 'flex', justifyContent: 'space-between', fontSize: '11px', color: 'var(--dw-inkMuted)' });
    lbl.textContent = `Artboards (${ov.artboards.length})`;
    sec.appendChild(lbl);
    for (const art of ov.artboards) {
      const row = el('button', { display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '5px 8px', borderRadius: '6px', border: '1px solid var(--dw-borderHairline)', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', fontSize: '12px', cursor: 'pointer' }, { type: 'button' });
      const n = el('span');
      n.textContent = art.name;
      row.appendChild(n);
      if (art.width && art.height) {
        const d = el('span', { fontFamily: 'var(--dw-fontMono, monospace)', fontSize: '10px', color: 'var(--dw-inkMuted)' });
        d.textContent = `${art.width} × ${art.height}`;
        row.appendChild(d);
      }
      row.addEventListener('click', () => cbs.onSelectArtboard?.(art.id));
      sec.appendChild(row);
    }
    root.appendChild(sec);
  }

  if (ov.swatches.length > 0) {
    const sec = el('div', { display: 'flex', flexDirection: 'column', gap: '4px' });
    const lbl = el('div', { fontSize: '11px', color: 'var(--dw-inkMuted)' });
    lbl.textContent = `Palette Tokens (${ov.swatches.length})`;
    const swWrap = el('div', { display: 'flex', flexWrap: 'wrap', gap: '5px' });
    for (const tok of ov.swatches) {
      const dot = el('span', { width: '18px', height: '18px', borderRadius: '4px', border: '1px solid rgba(255,255,255,0.18)', background: tok.value }, { title: `${tok.name}: ${tok.value}` });
      swWrap.appendChild(dot);
    }
    sec.append(lbl, swWrap);
    root.appendChild(sec);
  }

  return root;
}

function hashStr(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h | 0;
}

export function createPcPropertiesExtern(
  getBundle: () => PcPropertiesSlotBundle,
  getCallbacks: () => PcPropertiesSlotCallbacks,
  slot: 'design' | 'properties',
) {
  return (_initialData: unknown) => {
    const root = el('div', { display: 'flex', flexDirection: 'column', minWidth: '0' });
    const uiState = {
      expandedDecl: null as string | null,
      collapsed: new Map<string, boolean>(),
      adding: null as 'style' | 'pseudo' | 'global' | 'attr' | null,
      showInherited: false,
      pickerOpen: false,
    };

    let lastBundleSig = '__uninit__';
    let fallbackSeq = 0;
    const computeBundleSig = (b: PcPropertiesSlotBundle): string => {
      try {
        if (slot === 'design') {
          return JSON.stringify([b.styleMixin ?? null, b.pcDesign ?? null, b.pageOverview ?? null]);
        }
        return JSON.stringify(b.pcProperties ?? null);
      } catch {
        fallbackSeq += 1;
        return `unserializable:${fallbackSeq}`;
      }
    };

    const render = (force = false) => {
      const b = getBundle();
      const sig = computeBundleSig(b);
      if (!force && sig === lastBundleSig) return;
      if (
        !force &&
        uiState.pickerOpen &&
        root.contains(document.activeElement)
      ) {
        return;
      }
      lastBundleSig = sig;
      const cbs = getCallbacks();
      const frag = document.createDocumentFragment();
      const rerender = () => render(true);
      if (slot === 'design') {
        if (b.styleMixin && cbs.mixinCallbacks) {
          frag.appendChild(renderStyleMixinInspector(b.styleMixin, cbs.mixinCallbacks, uiState, rerender));
        } else if (b.pcDesign && cbs.pcCallbacks) {
          frag.appendChild(renderPcPropertiesPanel(b.pcDesign, cbs.pcCallbacks, uiState, rerender));
        } else if (b.pageOverview) {
          frag.appendChild(renderPageOverview(b.pageOverview, cbs));
        }
      } else if (b.pcProperties && cbs.pcCallbacks) {
        frag.appendChild(renderPcPropertiesPanel(b.pcProperties, cbs.pcCallbacks, uiState, rerender));
      }
      root.replaceChildren(frag);
    };

    render(true);
    return {
      root,
      update() {
        render(false);
      },
      destroy() {
        root.replaceChildren();
        root.remove();
      },
    };
  };
}
