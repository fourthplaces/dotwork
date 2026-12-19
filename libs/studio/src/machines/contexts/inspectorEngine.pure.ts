// Pure state transitions and UI projection for `inspectorEngine.machine`.

import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
} from '@dotwork/stage-protocol';
import {
  defineInspectorEnginePure,
  type InspectorEngineFlowData,
  type InspOptionView,
  type InspRowView,
  type InspTokenOptView,
  type InspUiView,
} from './inspectorEngine.gen.ts';

function slugify(label: string): string {
  return (
    label
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'group'
  );
}

function isSectionCollapsed(d: InspectorEngineFlowData, sec: InspectorSection): boolean {
  if (d.collapsedIds.includes(sec.id)) return true;
  if (d.expandedIds.includes(sec.id)) return false;
  return Boolean(sec.defaultCollapsed);
}

function findControl(
  sections: readonly InspectorSection[],
  targetId: string | null,
  controlId: string,
): InspectorControlSpec | null {
  for (const sec of sections) {
    if ((sec.targetId ?? null) !== (targetId ?? null)) continue;
    for (const ctl of sec.controls) {
      if (ctl.id === controlId) return ctl;
    }
  }
  for (const sec of sections) {
    for (const ctl of sec.controls) {
      if (ctl.id === controlId) return ctl;
    }
  }
  return null;
}

function clearEmits(d: InspectorEngineFlowData): void {
  d.emitTargetId = null;
  d.emitControlId = '';
  d.emitValue = null;
  d.emitCoalesceKey = null;
  d.emitNextLocked = false;
  d.emitDragging = false;
  d.emitSourcePath = '';
  d.emitSourceComponent = null;
}

function parseNumberOrTokenValue(raw: string): number | string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^-?(?:\d+\.?\d*|\.\d+)$/.test(trimmed)) {
    const n = Number(trimmed);
    if (Number.isFinite(n)) return n;
  }
  return trimmed;
}

function isQuadUniform(v: { top?: number | string; right?: number | string; bottom?: number | string; left?: number | string }): boolean {
  const t = String(v.top ?? '');
  const r = String(v.right ?? '');
  const b = String(v.bottom ?? '');
  const l = String(v.left ?? '');
  return t === r && r === b && b === l;
}

type MutableInspRow = { -readonly [K in keyof InspRowView]: InspRowView[K] };

function makeBaseRow(
  id: string,
  rowKind: InspRowView['rowKind'],
  sectionId: string,
  targetId: string | null,
  ctl: InspectorControlSpec | null,
  d: InspectorEngineFlowData,
  tokenListId: string,
): MutableInspRow {
  const prov: InspectorControlProvenance | undefined =
    ctl && 'provenance' in ctl ? ctl.provenance : undefined;
  const locked = Boolean(ctl && 'locked' in ctl && ctl.locked);
  const lockable = Boolean(ctl && 'lockable' in ctl && ctl.lockable);
  const activeSourceLayer = prov?.layers?.find((l) => l.status === 'active' && l.sourcePath);
  const diag = ctl?.diagnostic;

  return {
    id,
    rowKind,
    sectionId,
    targetId,
    controlId: ctl?.id ?? '',
    optionalControlId: '',
    disclosureKey: '',
    rowTestId: ctl ? `inspector-control-${ctl.id}` : '',
    inputTestId: '',
    label: ctl?.label ?? '',
    labelTitle: ctl
      ? prov?.label
        ? `${prov.label}${prov.resettable ? ' (Alt-click to reset)' : ''}`
        : ctl.label
      : '',
    valueText: '',
    sourceTitle: activeSourceLayer?.sourcePath
      ? `Jump to ${activeSourceLayer.sourceFile ?? activeSourceLayer.sourcePath}`
      : '',
    sourcePath: activeSourceLayer?.sourcePath ?? '',
    sourceComponent: activeSourceLayer?.sourceComponent ?? null,
    resetTestId: ctl ? `reset-control-${ctl.id}` : '',
    lockTitle: locked ? 'Unlock field' : 'Lock field',
    diagMessage: diag?.message ?? '',
    isOverride: prov?.kind === 'override' || prov?.kind === 'variant',
    isToken: prov?.kind === 'token',
    hasSourceJump: Boolean(activeSourceLayer?.sourcePath && d.canJumpToSource),
    canReset: Boolean(prov?.resettable && d.canReset),
    showLock: Boolean(lockable && d.canToggleLock),
    isLocked: locked,
    hasDiag: Boolean(diag?.message),
    diagError: diag?.severity === 'error',
    expandedAria: 'true',
    firstSection: false,
    collapsed: false,
    canRemoveOptional: false,
    disclosureOpen: false,
    minStr: '',
    maxStr: '',
    stepStr: '1',
    valueStr: '',
    prefix: '',
    hasPrefix: false,
    placeholder: '',
    listId: tokenListId,
    inputReadOnly: false,
    controlId1: '',
    label0: '',
    prefix0: '',
    value0Str: '',
    input0TestId: '',
    isOverride0: false,
    isToken0: false,
    label1: '',
    prefix1: '',
    value1Str: '',
    input1TestId: '',
    isOverride1: false,
    isToken1: false,
    axis0Label: 'X',
    axis1Label: 'Y',
    val0Str: '0',
    val1Str: '0',
    isLinkable: false,
    isLinked: false,
    allStr: '',
    topStr: '',
    rightStr: '',
    bottomStr: '',
    leftStr: '',
    checked: false,
    checkedAria: 'false',
    hasImage: false,
    hasSamples: false,
    activeLabel: 'Custom',
    filterQuery: '',
    createDraft: '',
    createPlaceholder: 'New style name…',
    hasActivePreset: false,
    menuOpen: false,
    allowCreate: false,
    actionDisabled: false,
    isAccent: false,
    isActive: false,
    isBusy: false,
    options: [],
    colorData: null,
    a00: false,
    a10: false,
    a20: false,
    a01: false,
    a11: false,
    a21: false,
    a02: false,
    a12: false,
    a22: false,
  };
}

function projectControl(
  ctl: InspectorControlSpec,
  secId: string,
  targetId: string | null,
  d: InspectorEngineFlowData,
  tokenListId: string,
  rows: InspRowView[],
): void {
  const rowId = `ctl:${secId}:${ctl.id}`;
  switch (ctl.kind) {
    case 'slider': {
      const unit = ctl.unit ?? '';
      const liveVal =
        d.draggingControlId === ctl.id && d.draggingNumValue !== null
          ? d.draggingNumValue
          : ctl.value;
      const r = makeBaseRow(rowId, { kind: 'slider' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-slider-${ctl.id}`;
      r.minStr = String(ctl.min);
      r.maxStr = String(ctl.max);
      r.stepStr = String(ctl.step ?? 0.01);
      r.valueStr = String(liveVal);
      r.valueText = `${Number(liveVal.toFixed(2))}${unit}`;
      rows.push(r);
      break;
    }
    case 'number': {
      const r = makeBaseRow(rowId, { kind: 'number' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-number-${ctl.id}`;
      r.prefix = ctl.prefix ?? '';
      r.hasPrefix = Boolean(ctl.prefix);
      r.placeholder = ctl.placeholder ?? '';
      r.valueStr = String(ctl.value);
      rows.push(r);
      break;
    }
    case 'vec2': {
      const r = makeBaseRow(rowId, { kind: 'vec2' }, secId, targetId, ctl, d, tokenListId);
      r.stepStr = String(ctl.step ?? 1);
      r.axis0Label = ctl.labels?.[0] ?? 'X';
      r.axis1Label = ctl.labels?.[1] ?? 'Y';
      r.val0Str = String(ctl.value[0]);
      r.val1Str = String(ctl.value[1]);
      r.isLinkable = Boolean(ctl.linkable);
      r.isLinked = Boolean(ctl.linkable && d.linkedVec2s.includes(ctl.id));
      rows.push(r);
      break;
    }
    case 'quad': {
      const r = makeBaseRow(rowId, { kind: 'quad' }, secId, targetId, ctl, d, tokenListId);
      const uniform = isQuadUniform(ctl.value);
      const linked = !d.unlinkedQuads.includes(ctl.id) && uniform;
      r.isLinked = linked;
      r.allStr = String(ctl.value.top ?? '');
      r.topStr = String(ctl.value.top ?? '');
      r.rightStr = String(ctl.value.right ?? '');
      r.bottomStr = String(ctl.value.bottom ?? '');
      r.leftStr = String(ctl.value.left ?? '');
      rows.push(r);
      break;
    }
    case 'angle': {
      const r = makeBaseRow(rowId, { kind: 'angle' }, secId, targetId, ctl, d, tokenListId);
      r.valueStr = String(Math.round(ctl.value));
      r.valueText = `${Math.round(ctl.value)}°`;
      rows.push(r);
      break;
    }
    case 'color': {
      const r = makeBaseRow(rowId, { kind: 'color' }, secId, targetId, ctl, d, tokenListId);
      r.colorData = { targetId, control: ctl };
      rows.push(r);
      break;
    }
    case 'segmented': {
      const r = makeBaseRow(rowId, { kind: 'segmented' }, secId, targetId, ctl, d, tokenListId);
      r.options = ctl.options.map(
        (opt): InspOptionView => ({
          id: `seg:${ctl.id}:${opt.value}`,
          targetId,
          controlId: ctl.id,
          value: opt.value,
          label: opt.label,
          summary: '',
          title: opt.title ?? opt.label,
          testId: `insp-seg-${ctl.id}-${opt.value}`,
          active: ctl.value === opt.value,
          hasSummary: false,
          clearOnActive: false,
        }),
      );
      rows.push(r);
      break;
    }
    case 'select': {
      const r = makeBaseRow(rowId, { kind: 'select' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-select-${ctl.id}`;
      r.valueStr = ctl.value;
      r.options = ctl.options.map(
        (opt): InspOptionView => ({
          id: `sel:${ctl.id}:${opt.value}`,
          targetId,
          controlId: ctl.id,
          value: opt.value,
          label: opt.label,
          summary: '',
          title: opt.label,
          testId: '',
          active: ctl.value === opt.value,
          hasSummary: false,
          clearOnActive: false,
        }),
      );
      rows.push(r);
      break;
    }
    case 'toggle': {
      const curVal = Boolean(ctl.value);
      const r = makeBaseRow(rowId, { kind: 'toggle' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-toggle-${ctl.id}`;
      r.checked = curVal;
      r.checkedAria = String(curVal);
      rows.push(r);
      break;
    }
    case 'text': {
      const r = makeBaseRow(rowId, { kind: 'text' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-text-${ctl.id}`;
      r.placeholder = ctl.placeholder ?? '';
      r.valueStr = ctl.value;
      r.inputReadOnly = Boolean(ctl.readOnly);
      rows.push(r);
      break;
    }
    case 'image': {
      const r = makeBaseRow(rowId, { kind: 'image' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-image-${ctl.id}`;
      r.valueStr = ctl.value;
      r.hasImage = Boolean(ctl.value);
      const samples = ctl.samples ?? [];
      r.hasSamples = samples.length > 0;
      r.options = samples.map(
        (smp): InspOptionView => ({
          id: `img:${ctl.id}:${smp.id}`,
          targetId,
          controlId: ctl.id,
          value: smp.id,
          label: smp.label,
          summary: '',
          title: smp.label,
          testId: '',
          active: ctl.value === smp.id,
          hasSummary: false,
          clearOnActive: false,
        }),
      );
      rows.push(r);
      break;
    }
    case 'seed': {
      const r = makeBaseRow(rowId, { kind: 'seed' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-seed-${ctl.id}`;
      r.valueStr = String(ctl.value);
      rows.push(r);
      break;
    }
    case 'pills': {
      // P0 FIX: `ctl.value` is a string (`"impasto"`), NOT an array — never wrap in `new Set(ctl.value)`!
      const r = makeBaseRow(rowId, { kind: 'pills' }, secId, targetId, ctl, d, tokenListId);
      r.options = ctl.options.map(
        (opt): InspOptionView => ({
          id: `pill:${ctl.id}:${opt.value}`,
          targetId,
          controlId: ctl.id,
          value: opt.value,
          label: opt.label,
          summary: '',
          title: opt.label,
          testId: '',
          active: ctl.value === opt.value,
          hasSummary: false,
          clearOnActive: false,
        }),
      );
      rows.push(r);
      break;
    }
    case 'stylePreset': {
      const r = makeBaseRow(rowId, { kind: 'stylePreset' }, secId, targetId, ctl, d, tokenListId);
      const activePreset = ctl.presets.find((p) => p.value === ctl.value);
      const isOpen = d.openPresetId === ctl.id;
      const q = isOpen ? d.presetFilter.trim().toLowerCase() : '';
      r.hasActivePreset = Boolean(ctl.value);
      r.activeLabel = activePreset?.label ?? (ctl.value || 'Custom');
      r.menuOpen = isOpen;
      r.filterQuery = isOpen ? d.presetFilter : '';
      r.allowCreate = Boolean(ctl.allowCreate);
      r.createDraft = isOpen ? d.presetCreateDraft : '';
      r.createPlaceholder = ctl.createPlaceholder ?? 'New style name…';
      r.options = ctl.presets
        .filter((opt) => {
          if (!q) return true;
          return (
            opt.label.toLowerCase().includes(q) ||
            (opt.summary ?? '').toLowerCase().includes(q)
          );
        })
        .map(
          (opt): InspOptionView => ({
            id: `preset:${ctl.id}:${opt.value}`,
            targetId,
            controlId: ctl.id,
            value: opt.value,
            label: opt.label,
            summary: opt.summary ?? '',
            title: opt.summary ?? opt.label,
            testId: '',
            active: ctl.value === opt.value,
            hasSummary: Boolean(opt.summary),
            clearOnActive: true,
          }),
        );
      rows.push(r);
      break;
    }
    case 'alignMatrix': {
      const r = makeBaseRow(rowId, { kind: 'alignMatrix' }, secId, targetId, ctl, d, tokenListId);
      const v = ctl.value;
      r.a00 = v === 'start:start';
      r.a10 = v === 'center:start';
      r.a20 = v === 'end:start';
      r.a01 = v === 'start:center';
      r.a11 = v === 'center:center';
      r.a21 = v === 'end:center';
      r.a02 = v === 'start:end';
      r.a12 = v === 'center:end';
      r.a22 = v === 'end:end';
      rows.push(r);
      break;
    }
    case 'action': {
      const r = makeBaseRow(rowId, { kind: 'action' }, secId, targetId, ctl, d, tokenListId);
      r.inputTestId = `insp-action-${ctl.id}`;
      r.actionDisabled = Boolean(ctl.disabled || ctl.busy);
      r.isAccent = Boolean(ctl.accent);
      r.isActive = Boolean(ctl.active);
      r.isBusy = Boolean(ctl.busy);
      rows.push(r);
      break;
    }
  }
}

function projectControlList(
  controls: readonly InspectorControlSpec[],
  secId: string,
  targetId: string | null,
  d: InspectorEngineFlowData,
  tokenListId: string,
  rows: InspRowView[],
): void {
  let i = 0;
  while (i < controls.length) {
    const cur = controls[i]!;
    const next = controls[i + 1];
    // Pair consecutive `number` controls sharing the same `rowGroup` into a crisp 2-col row!
    if (
      cur.kind === 'number' &&
      next &&
      next.kind === 'number' &&
      cur.rowGroup &&
      cur.rowGroup === next.rowGroup &&
      !cur.diagnostic &&
      !next.diagnostic
    ) {
      const r = makeBaseRow(
        `pair:${secId}:${cur.id}:${next.id}`,
        { kind: 'numberPair' },
        secId,
        targetId,
        cur,
        d,
        tokenListId,
      );
      r.rowTestId = `inspector-pair-${cur.rowGroup}`;
      r.controlId = cur.id;
      r.controlId1 = next.id;
      r.label0 = cur.label;
      r.prefix0 = cur.prefix || cur.label.slice(0, 3);
      r.value0Str = String(cur.value);
      r.input0TestId = `insp-number-${cur.id}`;
      r.isOverride0 = cur.provenance?.kind === 'override' || cur.provenance?.kind === 'variant';
      r.isToken0 = cur.provenance?.kind === 'token';
      r.label1 = next.label;
      r.prefix1 = next.prefix || next.label.slice(0, 3);
      r.value1Str = String(next.value);
      r.input1TestId = `insp-number-${next.id}`;
      r.isOverride1 = next.provenance?.kind === 'override' || next.provenance?.kind === 'variant';
      r.isToken1 = next.provenance?.kind === 'token';
      rows.push(r);
      i += 2;
      continue;
    }
    projectControl(cur, secId, targetId, d, tokenListId, rows);
    i += 1;
  }
}

export const inspectorEnginePure = defineInspectorEnginePure({
  flow: {
    ready: {
      synced(_st, p, d) {
        d.sections = p.sections;
        d.canReset = p.canReset;
        d.canToggleLock = p.canToggleLock;
        d.canJumpToSource = p.canJumpToSource;
      },

      sectionToggled(_st, p, d) {
        const sec = d.sections.find((s) => s.id === p.sectionId);
        const curCollapsed = sec
          ? isSectionCollapsed(d, sec)
          : d.collapsedIds.includes(p.sectionId);
        if (curCollapsed) {
          d.collapsedIds = d.collapsedIds.filter((x) => x !== p.sectionId);
          if (!d.expandedIds.includes(p.sectionId)) {
            d.expandedIds = [...d.expandedIds, p.sectionId];
          }
        } else {
          d.expandedIds = d.expandedIds.filter((x) => x !== p.sectionId);
          if (!d.collapsedIds.includes(p.sectionId)) {
            d.collapsedIds = [...d.collapsedIds, p.sectionId];
          }
        }
      },

      optionalAdded(_st, p, next, d) {
        clearEmits(d);
        if (p.controlId) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = true;
        }
        return next.stay();
      },

      optionalRemoved(_st, p, next, d) {
        clearEmits(d);
        if (p.controlId) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = false;
        }
        return next.stay();
      },

      disclosureToggled(_st, p, d) {
        if (d.openDisclosures.includes(p.key)) {
          d.openDisclosures = d.openDisclosures.filter((x) => x !== p.key);
        } else {
          d.openDisclosures = [...d.openDisclosures, p.key];
        }
      },

      labelAltClicked(_st, p, next, d) {
        clearEmits(d);
        if (p.altKey && p.canReset && p.controlId) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
        }
        return next.stay();
      },

      sourceJumpClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitSourcePath = p.sourcePath;
        d.emitSourceComponent = p.sourceComponent;
        return next.stay();
      },

      resetClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        return next.stay();
      },

      lockClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitNextLocked = !p.locked;
        return next.stay();
      },

      sliderInput(_st, p, next, d) {
        clearEmits(d);
        const n = Number(p.value);
        if (Number.isFinite(n)) {
          if (d.draggingControlId === p.controlId) {
            d.draggingNumValue = n;
          }
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = n;
          d.emitCoalesceKey = `${p.targetId ?? 'scene'}:${p.controlId}`;
        }
        return next.stay();
      },

      sliderDragStarted(_st, p, next, d) {
        clearEmits(d);
        d.draggingControlId = p.controlId;
        d.draggingNumValue = null;
        d.emitControlId = p.controlId;
        d.emitDragging = true;
        return next.stay();
      },

      sliderDragEnded(_st, p, next, d) {
        clearEmits(d);
        if (d.draggingControlId === p.controlId) {
          d.draggingControlId = null;
          d.draggingNumValue = null;
          d.emitControlId = p.controlId;
          d.emitDragging = false;
        }
        return next.stay();
      },

      numberCommitted(_st, p, next, d) {
        clearEmits(d);
        const parsed = parseNumberOrTokenValue(p.value);
        if (parsed !== null) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = parsed;
        }
        return next.stay();
      },

      vec2LinkToggled(_st, p, d) {
        if (d.linkedVec2s.includes(p.controlId)) {
          d.linkedVec2s = d.linkedVec2s.filter((x) => x !== p.controlId);
        } else {
          d.linkedVec2s = [...d.linkedVec2s, p.controlId];
        }
      },

      vec2Axis0Committed(_st, p, next, d) {
        clearEmits(d);
        const n = Number(p.value);
        const ctl = findControl(d.sections, p.targetId, p.controlId);
        if (Number.isFinite(n) && ctl?.kind === 'vec2') {
          const linked = Boolean(ctl.linkable && d.linkedVec2s.includes(p.controlId));
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = linked ? [n, n] : [n, ctl.value[1]];
        }
        return next.stay();
      },

      vec2Axis1Committed(_st, p, next, d) {
        clearEmits(d);
        const n = Number(p.value);
        const ctl = findControl(d.sections, p.targetId, p.controlId);
        if (Number.isFinite(n) && ctl?.kind === 'vec2') {
          const linked = Boolean(ctl.linkable && d.linkedVec2s.includes(p.controlId));
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = linked ? [n, n] : [ctl.value[0], n];
        }
        return next.stay();
      },

      quadLinkToggled(_st, p, d) {
        if (d.unlinkedQuads.includes(p.controlId)) {
          d.unlinkedQuads = d.unlinkedQuads.filter((x) => x !== p.controlId);
        } else {
          d.unlinkedQuads = [...d.unlinkedQuads, p.controlId];
        }
      },

      quadAllCommitted(_st, p, next, d) {
        clearEmits(d);
        const ctl = findControl(d.sections, p.targetId, p.controlId);
        if (ctl?.kind === 'quad') {
          const parsed = parseNumberOrTokenValue(p.value) ?? '';
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = { top: parsed, right: parsed, bottom: parsed, left: parsed };
        }
        return next.stay();
      },

      quadSideCommitted(_st, p, next, d) {
        clearEmits(d);
        const ctl = findControl(d.sections, p.targetId, p.controlId);
        if (ctl?.kind === 'quad') {
          const parsed = parseNumberOrTokenValue(p.value) ?? '';
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = { ...ctl.value, [p.side]: parsed };
        }
        return next.stay();
      },

      angleInput(_st, p, next, d) {
        clearEmits(d);
        const n = Number(p.value);
        if (Number.isFinite(n)) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = n;
          d.emitCoalesceKey = `${p.targetId ?? 'scene'}:${p.controlId}`;
        }
        return next.stay();
      },

      optionPicked(_st, p, next, d) {
        clearEmits(d);
        if (d.openPresetId === p.controlId) {
          d.openPresetId = null;
          d.presetFilter = '';
        }
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = p.clearOnActive && p.active ? '' : p.value;
        return next.stay();
      },

      selectChanged(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = p.value;
        return next.stay();
      },

      toggleClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = !p.current;
        return next.stay();
      },

      textCommitted(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = p.value;
        return next.stay();
      },

      imageCleared(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = '';
        return next.stay();
      },

      presetMenuToggled(_st, p, d) {
        if (d.openPresetId === p.controlId) {
          d.openPresetId = null;
          d.presetFilter = '';
        } else {
          d.openPresetId = p.controlId;
          d.presetFilter = '';
          d.presetCreateDraft = '';
        }
      },

      presetDetached(_st, p, next, d) {
        clearEmits(d);
        d.openPresetId = null;
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = '';
        return next.stay();
      },

      presetFilterChanged(_st, p, d) {
        d.presetFilter = p.value;
      },

      presetCreateDraftChanged(_st, p, d) {
        d.presetCreateDraft = p.value;
      },

      presetCreateSubmitted(_st, p, next, d) {
        clearEmits(d);
        const clean = d.presetCreateDraft.trim();
        if (clean) {
          d.presetCreateDraft = '';
          d.openPresetId = null;
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = { kind: 'createStyle', name: clean };
        }
        return next.stay();
      },

      seedCommitted(_st, p, next, d) {
        clearEmits(d);
        const s = p.value.trim();
        if (s) {
          d.emitTargetId = p.targetId;
          d.emitControlId = p.controlId;
          d.emitValue = s;
        }
        return next.stay();
      },

      seedRandomized(_st, p, next, d) {
        clearEmits(d);
        // P0 FIX: Emit canonical `'__reroll__'` sentinel expected by engine adapters!
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = '__reroll__';
        return next.stay();
      },

      alignPicked(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = p.encoded;
        return next.stay();
      },

      actionClicked(_st, p, next, d) {
        clearEmits(d);
        d.emitTargetId = p.targetId;
        d.emitControlId = p.controlId;
        d.emitValue = true;
        return next.stay();
      },
    },
  },

  views: {
    ui(_st, d): InspUiView {
      const tokenSet = new Set<string>();
      for (const sec of d.sections) {
        for (const ctl of sec.controls) {
          if ('tokenChips' in ctl && ctl.tokenChips) {
            for (const tc of ctl.tokenChips) {
              if (tc.ref) tokenSet.add(tc.ref);
            }
          }
        }
      }
      const tokenOpts: InspTokenOptView[] = Array.from(tokenSet)
        .slice(0, 120)
        .map((v, i) => ({ id: `itok:${i}:${v}`, value: v }));
      const tokenListId = tokenOpts.length > 0 ? 'dw-insp-tokens' : '';

      const rows: InspRowView[] = [];
      for (let si = 0; si < d.sections.length; si++) {
        const sec = d.sections[si]!;
        const targetId = sec.targetId ?? null;

        // Framer-style optional section (`+ Border`, `+ Effects`) when inactive
        if (sec.optional && !sec.optional.active) {
          const addRow = makeBaseRow(
            `opt:${sec.id}`,
            { kind: 'optionalAdd' },
            sec.id,
            targetId,
            null,
            d,
            tokenListId,
          );
          addRow.label = sec.optional.addLabel ?? sec.title;
          addRow.optionalControlId = sec.optional.controlId;
          addRow.rowTestId = `inspector-optional-add-${slugify(sec.title)}`;
          addRow.firstSection = si === 0;
          rows.push(addRow);
          continue;
        }

        const collapsed = isSectionCollapsed(d, sec);
        const hdr = makeBaseRow(
          `sec:${sec.id}`,
          { kind: 'sectionHeader' },
          sec.id,
          targetId,
          null,
          d,
          tokenListId,
        );
        hdr.label = sec.title;
        hdr.rowTestId = `inspector-section-${slugify(sec.title)}`;
        hdr.expandedAria = String(!collapsed);
        hdr.firstSection = si === 0;
        hdr.collapsed = collapsed;
        hdr.canRemoveOptional = Boolean(sec.optional?.active);
        hdr.optionalControlId = sec.optional?.controlId ?? '';
        rows.push(hdr);

        if (collapsed) continue;

        const primaryControls = sec.controls.filter((c) => !c.disclosureGroup);
        projectControlList(primaryControls, sec.id, targetId, d, tokenListId, rows);

        // Group progressive disclosure controls under collapsible trays
        const disclosureMap = new Map<string, InspectorControlSpec[]>();
        for (const ctl of sec.controls) {
          if (!ctl.disclosureGroup) continue;
          const list = disclosureMap.get(ctl.disclosureGroup) ?? [];
          list.push(ctl);
          disclosureMap.set(ctl.disclosureGroup, list);
        }
        for (const [grpName, grpControls] of disclosureMap) {
          const discKey = `${sec.id}::${grpName}`;
          const isOpen = d.openDisclosures.includes(discKey);
          const discRow = makeBaseRow(
            `disc:${discKey}`,
            { kind: 'disclosure' },
            sec.id,
            targetId,
            null,
            d,
            tokenListId,
          );
          discRow.label = grpName;
          discRow.disclosureKey = discKey;
          discRow.disclosureOpen = isOpen;
          rows.push(discRow);
          if (isOpen) {
            projectControlList(grpControls, sec.id, targetId, d, tokenListId, rows);
          }
        }
      }

      return {
        tokenListId,
        isEmpty: d.sections.length === 0,
        tokenOpts,
        rows,
      };
    },
  },
});
