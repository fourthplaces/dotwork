import { useReducer, useRef, useState } from 'react';
import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection as InspectorSectionSpec,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import type { SaveColorTokenRequest, SaveColorTokenResult } from '../ColorPickerControl.tsx';
import {
  TokenAutocompleteMenu,
  filterTokenSuggestions,
} from '../../../primitives/TokenAutocompleteMenu.tsx';
import {
  InspectorLabel,
  InspectorLockBtn,
  InspectorNumberBox,
  type BaseInspectorLabelProps,
} from '../../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  ProvenanceIndicators,
  hasInspectableProvenance,
  useProvenanceInspect,
} from './ProvenancePopover.tsx';

export type InspectorViewProps = {
  sections: InspectorSectionSpec[];
  onChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
  onReset?: (targetId: string | null, controlId: string) => void;
  onToggleLock?: (targetId: string | null, controlId: string, locked: boolean) => void;
  /** Fires when the user starts or finishes dragging/scrubbing a dial (for human-AI politeness). */
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  /** Persist a new color/gradient token into the project's canonical token file. */
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  /** Display name of the canonical token file (e.g. `tokens.pc`, `groove-theme.pc`). */
  colorTokenTargetLabel?: string | null;
  /** Preview/toggle a dormant variant combo from a Provenance Popover inactive chip. */
  onActivateVariant?: (variantNames: string[]) => void;
  /** Jump directly to a `.pc` source file / component from a Provenance stack layer. */
  onJumpToSource?: (file: string, component?: string | null) => void;
};

export function slugifyTestId(label: string): string {
  return (
    label
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'group'
  );
}

export type LabelOrigin = 'none' | 'local' | 'override' | 'token' | 'inherited';

export function mapLabelOrigin(provenance?: InspectorControlProvenance): LabelOrigin {
  if (!provenance) return 'none';
  switch (provenance.kind) {
    case 'override':
    case 'variant':
    case 'animated':
      return 'override';
    case 'token':
      return 'token';
    case 'mixin':
    case 'inherited':
    case 'computed':
      return 'inherited';
    default:
      return 'none';
  }
}

export function buildLabelProvenanceAttrs(
  provenance: InspectorControlProvenance | undefined,
  targetId: string | null,
  controlId: string,
  onReset?: InspectorViewProps['onReset'],
  baseTitle?: string,
) {
  const origin = mapLabelOrigin(provenance);
  const resettable = Boolean(provenance?.resettable && onReset);
  const inspectable = hasInspectableProvenance(provenance);
  const parts: string[] = [];
  if (provenance?.label && origin !== 'none') parts.push(provenance.label);
  if (baseTitle) parts.push(baseTitle);
  if (inspectable) parts.push('Click for provenance');
  if (resettable) parts.push('Alt-click to reset');
  return {
    origin,
    resettable,
    inspectable,
    title: parts.length > 0 ? parts.join(' · ') : undefined,
    onClick: resettable
      ? (e: React.MouseEvent) => {
          if (e.altKey) {
            e.preventDefault();
            e.stopPropagation();
            onReset?.(targetId, controlId);
          }
        }
      : undefined,
  };
}

/**
 * Shared inspector property label that preserves `Alt`-click 1-gesture Reset while
 * opening the anchored `ProvenancePopover` on plain click and showing whisper-quiet
 * `+N` dormant-state / clamped / ineffective micro-cues.
 */
export function ProvenanceLabel(props: {
  provenance?: InspectorControlProvenance;
  targetId: string | null;
  controlId: string;
  label: string;
  onReset?: InspectorViewProps['onReset'];
  baseTitle?: string;
  scrub?: boolean;
  locked?: boolean;
  root?: BaseInspectorLabelProps['root'];
  suppressClick?: () => boolean;
}) {
  const {
    provenance,
    targetId,
    controlId,
    label,
    onReset,
    baseTitle,
    scrub,
    locked,
    root,
    suppressClick,
  } = props;
  const inspectCtx = useProvenanceInspect();
  const lp = buildLabelProvenanceAttrs(provenance, targetId, controlId, onReset, baseTitle);
  const rowKey = `${targetId ?? 'scene'}:${controlId}`;
  const isOpen = inspectCtx?.activeKey === rowKey;
  const canOpen = Boolean(inspectCtx && provenance && lp.inspectable);

  const handleClick = (e: React.MouseEvent<HTMLLabelElement>) => {
    root?.onClick?.(e);
    if (suppressClick?.()) return;
    if (e.altKey && lp.resettable) {
      e.preventDefault();
      e.stopPropagation();
      onReset?.(targetId, controlId);
      return;
    }
    if (canOpen && provenance) {
      e.preventDefault();
      e.stopPropagation();
      inspectCtx?.openProvenance({
        anchorEl: e.currentTarget as HTMLElement,
        targetId,
        controlId,
        label,
        provenance,
      });
    }
  };

  return (
    <InspectorLabel
      scrub={scrub}
      locked={locked}
      origin={lp.origin}
      resettable={lp.resettable}
      root={{
        ...root,
        title: lp.title,
        'data-provenance-inspectable': canOpen ? 'true' : undefined,
        style: {
          ...root?.style,
          ...(canOpen ? { cursor: scrub ? 'ew-resize' : 'pointer' } : null),
          ...(isOpen
            ? {
                textDecoration: 'underline',
                textUnderlineOffset: '2px',
              }
            : null),
        },
        onClick: lp.resettable || canOpen || root?.onClick ? handleClick : undefined,
      }}
    >
      {label}
      <ProvenanceIndicators provenance={provenance} />
    </InspectorLabel>
  );
}

export function formatSliderValue(value: number, step: number, unit?: string): string {
  let formatted: string;
  if (step >= 1) {
    formatted = Math.round(value).toLocaleString('en-US');
  } else if (step >= 0.1) {
    formatted = value.toFixed(1);
  } else if (step >= 0.01) {
    formatted = value.toFixed(2);
  } else if (step >= 0.001) {
    formatted = value.toFixed(3);
  } else {
    formatted = value.toFixed(4);
  }
  return unit ? `${formatted}${unit}` : formatted;
}

export function LockButton(props: {
  controlId: string;
  label: string;
  locked: boolean;
  onToggle: () => void;
}) {
  return (
    <InspectorLockBtn
      locked={props.locked}
      root={{
        'aria-pressed': props.locked,
        title: props.locked ? `Unlock ${props.label}` : `Lock ${props.label} during Roll`,
        'aria-label': props.locked ? `Unlock ${props.label}` : `Lock ${props.label}`,
        'data-testid': `inspector-lock-${props.controlId}`,
        onClick: props.onToggle,
      }}
    >
      <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        {props.locked ? (
          <path
            d="M4.5 7V5a3.5 3.5 0 0 1 7 0v2M3.5 7h9a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1Z"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        ) : (
          <path
            d="M11.5 5a3.5 3.5 0 0 0-7 0v2M3.5 7h9a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1Z"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
            opacity="0.6"
          />
        )}
      </svg>
    </InspectorLockBtn>
  );
}

export function parseNumericWithUnit(raw: number | string, fallbackUnit?: string): {
  num: number | null;
  unit: string;
  display: string;
} {
  if (typeof raw === 'number') {
    const unit = fallbackUnit ?? '';
    return {
      num: Number.isFinite(raw) ? raw : null,
      unit,
      display: Number.isFinite(raw) ? String(raw) : '',
    };
  }
  const trimmed = raw.trim();
  const match = /^(-?\d+(?:\.\d+)?)([a-z%]*)$/i.exec(trimmed);
  if (match) {
    const num = Number(match[1]);
    return {
      num: Number.isFinite(num) ? num : null,
      unit: match[2] || fallbackUnit || '',
      display: match[1],
    };
  }
  return { num: null, unit: '', display: trimmed };
}

export function roundToPrecision(val: number, step: number): number {
  const digits = step < 0.01 ? 3 : step < 0.1 ? 2 : step < 1 ? 1 : 0;
  const f = Math.pow(10, digits);
  return Math.round(val * f) / f;
}

export function clampOptional(val: number, min?: number, max?: number): number {
  let out = val;
  if (typeof min === 'number') out = Math.max(min, out);
  if (typeof max === 'number') out = Math.min(max, out);
  return out;
}

export type ScrubNumberInputProps = {
  id: string;
  prefix?: string;
  value: number | string;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  units?: string[];
  placeholder?: string;
  numericOnly?: boolean;
  coalesceKey?: string;
  /** Type-compatible project design tokens offered via inline autocomplete dropdown on focus/typing. */
  tokens?: InspectorTokenSwatch[];
  /** Optional provenance metadata for compact paired controls (`W` / `H` / `X` / `Y`). */
  provenance?: InspectorControlProvenance;
  targetId?: string | null;
  label?: string;
  onReset?: InspectorViewProps['onReset'];
  onCommit: (next: number | string, coalesceKey?: string) => void;
  onDragStateChange?: (dragging: boolean) => void;
};

export function ScrubNumberInput(props: ScrubNumberInputProps) {
  const {
    id,
    prefix,
    value,
    min,
    max,
    step = 1,
    unit,
    units,
    placeholder,
    numericOnly = false,
    coalesceKey,
    tokens,
    provenance,
    targetId = null,
    label,
    onReset,
    onCommit,
    onDragStateChange,
  } = props;
  const inspectCtx = useProvenanceInspect();
  const parsed = parseNumericWithUnit(value, unit);
  const [draft, setDraft] = useReducer(
    (_prev: string | null, next: string | null) => next,
    null,
  );
  const [menuOpen, setMenuOpen] = useState(false);
  const [anchorEl, setAnchorEl] = useState<HTMLElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(-1);
  const boxRef = useRef<HTMLElement | null>(null);
  const dragRef = useRef<{
    startX: number;
    startNum: number;
    activeUnit: string;
    moved: boolean;
  } | null>(null);
  const lastDragMovedRef = useRef(false);

  const availableTokens = !numericOnly && tokens && tokens.length > 0 ? tokens : [];
  // When just focused without editing, show all compatible tokens; as user types, filter live!
  const queryText = draft !== null && draft !== parsed.display ? draft : '';
  const filteredTokens =
    menuOpen && availableTokens.length > 0
      ? filterTokenSuggestions(availableTokens, queryText)
      : [];
  const clampedIdx =
    activeIndex >= filteredTokens.length ? (filteredTokens.length > 0 ? 0 : -1) : activeIndex;

  const emitNumeric = (nextNum: number, activeUnit: string, ck?: string) => {
    const clamped = roundToPrecision(clampOptional(nextNum, min, max), step);
    if (numericOnly || (!activeUnit && typeof value === 'number')) {
      onCommit(clamped, ck);
    } else {
      onCommit(activeUnit ? `${clamped}${activeUnit}` : clamped, ck);
    }
  };

  const commitDraftText = (rawText: string) => {
    const trimmed = rawText.trim();
    if (!trimmed) {
      setDraft(null);
      return;
    }
    const asNum = Number(trimmed);
    if (Number.isFinite(asNum)) {
      emitNumeric(asNum, parsed.unit);
      setDraft(null);
      return;
    }
    const withUnit = /^(-?\d+(?:\.\d+)?)([a-z%]+)$/i.exec(trimmed);
    if (withUnit) {
      const n = Number(withUnit[1]);
      if (Number.isFinite(n)) {
        emitNumeric(n, numericOnly ? '' : withUnit[2]);
        setDraft(null);
        return;
      }
    }
    if (!numericOnly) {
      onCommit(trimmed);
    }
    setDraft(null);
  };

  const pickToken = (tok: InspectorTokenSwatch) => {
    setDraft(null);
    setMenuOpen(false);
    setActiveIndex(-1);
    onCommit(tok.ref);
  };

  const cycleUnit = () => {
    if (!units || units.length < 2) return;
    const current = parsed.unit || units[0];
    const idx = units.indexOf(current);
    const nextUnit = units[(idx + 1) % units.length];
    if (nextUnit === 'auto') {
      onCommit('auto');
    } else {
      const baseNum = parsed.num ?? 0;
      emitNumeric(baseNum, nextUnit);
    }
  };

  const activeUnitLabel = parsed.num === null ? '' : parsed.unit || (unit ?? '');
  const prefixOrigin = mapLabelOrigin(provenance);
  const prefixInspectable = Boolean(inspectCtx && provenance && hasInspectableProvenance(provenance));
  const prefixResettable = Boolean(provenance?.resettable && onReset);
  const prefixHasWarning = Boolean(provenance?.clamped || provenance?.ineffective);
  const prefixInactiveCount = provenance?.inactive?.length ?? 0;
  const prefixColor =
    prefixOrigin === 'override'
      ? 'var(--dw-prop, #c2ade0)'
      : prefixOrigin === 'token'
        ? 'var(--dw-accent, #85aed1)'
        : prefixOrigin === 'inherited'
          ? 'var(--dw-ink-secondary, var(--dw-prose))'
          : undefined;
  const prefixTitleParts: string[] = [];
  if (provenance?.label && prefixOrigin !== 'none') prefixTitleParts.push(provenance.label);
  if (provenance?.clamped) {
    prefixTitleParts.push(
      `Clamped to ${provenance.clamped.rendered} by ${provenance.clamped.byProp}`,
    );
  }
  prefixTitleParts.push('Drag to scrub (Shift 10×, Alt 0.1×)');
  if (prefixInspectable) prefixTitleParts.push('Click for provenance');
  if (prefixResettable) prefixTitleParts.push('Alt-click to reset');

  return (
    <>
      <InspectorNumberBox
        ref={boxRef}
        focused={draft !== null}
        root={{ 'data-testid': `inspector-numbox-${id}` }}
        prefix={
          prefix ? (
            <span
              title={prefixTitleParts.join(' · ')}
              data-testid={`inspector-scrub-${id}`}
              data-provenance-inspectable={prefixInspectable ? 'true' : undefined}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 3,
                color: prefixColor,
              }}
              onClick={(e) => {
                if (lastDragMovedRef.current) {
                  lastDragMovedRef.current = false;
                  return;
                }
                if (e.altKey && prefixResettable) {
                  e.preventDefault();
                  e.stopPropagation();
                  onReset?.(targetId, id);
                  return;
                }
                if (prefixInspectable && provenance) {
                  e.preventDefault();
                  e.stopPropagation();
                  inspectCtx?.openProvenance({
                    anchorEl: e.currentTarget as HTMLElement,
                    targetId,
                    controlId: id,
                    label: label ?? prefix,
                    provenance,
                  });
                }
              }}
              onPointerDown={(e) => {
                if (e.altKey && prefixResettable) return;
                e.preventDefault();
                e.currentTarget.setPointerCapture(e.pointerId);
                setMenuOpen(false);
                dragRef.current = {
                  startX: e.clientX,
                  startNum: parsed.num ?? 0,
                  activeUnit: parsed.unit || unit || '',
                  moved: false,
                };
                onDragStateChange?.(true);
              }}
              onPointerMove={(e) => {
                const d = dragRef.current;
                if (!d) return;
                const dx = e.clientX - d.startX;
                if (Math.abs(dx) > 2) d.moved = true;
                if (!d.moved) return;
                const mult = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
                const nextNum = d.startNum + Math.round(dx / 2) * step * mult;
                emitNumeric(nextNum, d.activeUnit, coalesceKey ?? `scrub:${id}`);
              }}
              onPointerUp={(e) => {
                const d = dragRef.current;
                if (!d) return;
                lastDragMovedRef.current = d.moved;
                dragRef.current = null;
                try {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                } catch {
                  // ignore if pointer capture already released
                }
                onDragStateChange?.(false);
              }}
              onPointerCancel={() => {
                if (!dragRef.current) return;
                dragRef.current = null;
                onDragStateChange?.(false);
              }}
            >
              {prefix}
              {prefixHasWarning ? (
                <span
                  data-testid={`inspector-scrub-warn-${id}`}
                  style={{
                    width: 4.5,
                    height: 4.5,
                    borderRadius: '50%',
                    background: '#f59e0b',
                    flexShrink: 0,
                  }}
                />
              ) : null}
              {!prefixHasWarning && prefixInactiveCount > 0 ? (
                <span
                  style={{
                    fontSize: 'var(--dw-textMicro, 11px)',
                    opacity: 0.72,
                    fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                  }}
                >
                  +{prefixInactiveCount}
                </span>
              ) : null}
            </span>
          ) : null
        }
        field={{
          value: draft ?? parsed.display,
          placeholder: placeholder ?? '0',
          autoComplete: 'off',
          'aria-label': prefix ? `${id} ${prefix}` : id,
          'data-testid': `inspector-number-input-${id}`,
          onFocus: () => {
            setDraft(parsed.display);
            if (availableTokens.length > 0) {
              setAnchorEl(boxRef.current);
              setMenuOpen(true);
              setActiveIndex(-1);
            }
          },
          onChange: (e) => {
            const nextVal = e.currentTarget.value;
            setDraft(nextVal);
            if (availableTokens.length > 0) {
              setAnchorEl(boxRef.current);
              setMenuOpen(true);
              const trimmed = nextVal.trim();
              const isPlainNumber = /^-?\d*(?:\.\d*)?(?:px|rem|em|%)?$/i.test(trimmed);
              setActiveIndex(trimmed && !isPlainNumber ? 0 : -1);
            }
          },
          onBlur: (e) => {
            setMenuOpen(false);
            setActiveIndex(-1);
            commitDraftText(e.currentTarget.value);
          },
          onKeyDown: (e) => {
            if (menuOpen && filteredTokens.length > 0) {
              if (e.key === 'ArrowDown' && !e.shiftKey && !e.altKey) {
                e.preventDefault();
                setActiveIndex((cur) => (cur + 1) % filteredTokens.length);
                return;
              }
              if (e.key === 'ArrowUp' && clampedIdx >= 0 && !e.shiftKey && !e.altKey) {
                e.preventDefault();
                setActiveIndex((cur) => (cur <= 0 ? -1 : cur - 1));
                return;
              }
              if ((e.key === 'Enter' || e.key === 'Tab') && clampedIdx >= 0) {
                const chosen = filteredTokens[clampedIdx];
                if (chosen) {
                  e.preventDefault();
                  pickToken(chosen);
                  e.currentTarget.blur();
                  return;
                }
              }
              if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                setMenuOpen(false);
                setActiveIndex(-1);
                return;
              }
            }
            if (e.key === 'Enter') {
              setMenuOpen(false);
              commitDraftText(e.currentTarget.value);
              e.currentTarget.blur();
            } else if (e.key === 'Escape') {
              setDraft(null);
              setMenuOpen(false);
              e.currentTarget.blur();
            } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
              e.preventDefault();
              const mult = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
              const delta = (e.key === 'ArrowUp' ? 1 : -1) * step * mult;
              const base = parsed.num ?? 0;
              emitNumeric(base + delta, parsed.unit);
              setDraft(null);
            }
          },
        }}
        unit={
          parsed.num !== null && units && units.length > 1 ? (
            <button
              type="button"
              title="Cycle unit"
              data-testid={`inspector-unit-${id}`}
              onClick={(e) => {
                e.stopPropagation();
                cycleUnit();
              }}
              style={{
                border: 'none',
                background: 'transparent',
                color: 'inherit',
                font: 'inherit',
                padding: 0,
                cursor: 'pointer',
              }}
            >
              {activeUnitLabel || units[0]}
            </button>
          ) : activeUnitLabel ? (
            <span>{activeUnitLabel}</span>
          ) : null
        }
      />
      <TokenAutocompleteMenu
        open={menuOpen && filteredTokens.length > 0}
        anchorEl={anchorEl ?? boxRef.current}
        items={filteredTokens}
        activeIndex={clampedIdx}
        currentValue={String(value)}
        controlId={id}
        onHoverIndex={setActiveIndex}
        onSelect={pickToken}
        onClose={() => {
          setMenuOpen(false);
          setActiveIndex(-1);
        }}
      />
    </>
  );
}

export type ControlRenderCluster =
  | { kind: 'single'; control: InspectorControlSpec }
  | { kind: 'rowGroup'; groupKey: string; controls: InspectorControlSpec[] };

export function clusterControlsByRowGroup(controls: InspectorControlSpec[]): ControlRenderCluster[] {
  const clusters: ControlRenderCluster[] = [];
  let i = 0;
  while (i < controls.length) {
    const c = controls[i];
    const rg = c.rowGroup;
    if (rg) {
      const grouped: InspectorControlSpec[] = [c];
      let j = i + 1;
      while (j < controls.length && controls[j].rowGroup === rg && grouped.length < 4) {
        grouped.push(controls[j]);
        j += 1;
      }
      if (grouped.length >= 2) {
        clusters.push({ kind: 'rowGroup', groupKey: `${rg}:${i}`, controls: grouped });
        i = j;
        continue;
      }
    }
    clusters.push({ kind: 'single', control: c });
    i += 1;
  }
  return clusters;
}

