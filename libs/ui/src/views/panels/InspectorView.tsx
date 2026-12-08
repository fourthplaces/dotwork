import { useReducer, useRef, useState } from 'react';
import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorSection as InspectorSectionSpec,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import {
  TokenAutocompleteMenu,
  filterTokenSuggestions,
} from '../../primitives/TokenAutocompleteMenu.tsx';
import {
  InspectorActionBtn,
  InspectorAngleField,
  InspectorEmptyState,
  InspectorInlineDiagnostic,
  InspectorLabel,
  InspectorLinkToggle,
  InspectorLockBtn,
  InspectorMicroBtn,
  InspectorNumberBox,
  InspectorOptionalAddRow,
  InspectorPairedGrid,
  InspectorPanelRoot,
  InspectorPill,
  InspectorPillGroup,
  InspectorRow,
  InspectorRowHeader,
  InspectorSection,
  InspectorSeedRow,
  InspectorSegmented,
  InspectorSegmentedOption,
  InspectorSelect,
  InspectorSlider,
  InspectorTextInput,
  InspectorToggle,
  InspectorValue,
} from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  ColorPickerControl,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from './ColorPickerControl.tsx';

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
};

type LabelOrigin = 'none' | 'local' | 'override' | 'token' | 'inherited';

function mapLabelOrigin(provenance?: InspectorControlProvenance): LabelOrigin {
  if (!provenance) return 'none';
  switch (provenance.kind) {
    case 'override':
    case 'variant':
      return 'override';
    case 'token':
      return 'token';
    case 'mixin':
      return 'inherited';
    default:
      return 'none';
  }
}

function buildLabelProvenanceAttrs(
  provenance: InspectorControlProvenance | undefined,
  targetId: string | null,
  controlId: string,
  onReset?: InspectorViewProps['onReset'],
  baseTitle?: string,
) {
  const origin = mapLabelOrigin(provenance);
  const resettable = Boolean(provenance?.resettable && onReset);
  const parts: string[] = [];
  if (provenance?.label && origin !== 'none') parts.push(provenance.label);
  if (baseTitle) parts.push(baseTitle);
  if (resettable) parts.push('Alt-click to reset');
  return {
    origin,
    resettable,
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

function formatSliderValue(value: number, step: number, unit?: string): string {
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

function LockButton(props: {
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

type SliderDragState = { dragging: boolean; value: number };
type SliderDragAction =
  | { type: 'start'; value: number }
  | { type: 'move'; value: number }
  | { type: 'end' };

function sliderDragReducer(state: SliderDragState, action: SliderDragAction): SliderDragState {
  switch (action.type) {
    case 'start':
      return { dragging: true, value: action.value };
    case 'move':
      return { dragging: true, value: action.value };
    case 'end':
      return state.dragging ? { dragging: false, value: state.value } : state;
  }
}

function SliderControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'slider' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock, onControlDragStateChange } = props;
  const [drag, dispatchDrag] = useReducer(sliderDragReducer, {
    dragging: false,
    value: control.value,
  });
  const localValue = drag.dragging ? drag.value : control.value;
  const dragSeqRef = useRef(0);
  const activeKeyRef = useRef<string | undefined>(undefined);
  const pendingValueRef = useRef<number>(control.value);
  const initialValueRef = useRef<number>(control.defaultValue ?? control.value);
  const scrubRef = useRef<{
    pointerId: number;
    startX: number;
    startVal: number;
    moved: boolean;
  } | null>(null);
  const livePreview = Boolean(control.livePreview);

  const span = control.max > control.min ? control.max - control.min : 1;
  const pct =
    control.max > control.min
      ? Math.max(0, Math.min(100, ((localValue - control.min) / span) * 100))
      : 0;

  let sweetLeftPct: number | null = null;
  let sweetWidthPct: number | null = null;
  if (control.sweetRange && control.max > control.min) {
    const lo = Math.max(0, Math.min(100, ((control.sweetRange[0] - control.min) / span) * 100));
    const hi = Math.max(lo, Math.min(100, ((control.sweetRange[1] - control.min) / span) * 100));
    sweetLeftPct = lo;
    sweetWidthPct = Math.max(2, hi - lo);
  }

  const quantize = (raw: number): number => {
    const clamped = Math.max(control.min, Math.min(control.max, raw));
    const step = control.step > 0 ? control.step : 0.01;
    const snapped = Math.round((clamped - control.min) / step) * step + control.min;
    return Number(Math.max(control.min, Math.min(control.max, snapped)).toFixed(6));
  };

  const resetToDefault = () => {
    const targetVal = quantize(control.defaultValue ?? initialValueRef.current);
    pendingValueRef.current = targetVal;
    dispatchDrag({ type: 'end' });
    dragSeqRef.current += 1;
    onChange(
      targetId,
      control.id,
      targetVal,
      `${targetId ?? 'scene'}:${control.id}:reset:${dragSeqRef.current}`,
    );
  };

  const handleLabelPointerDown = (e: React.PointerEvent<HTMLLabelElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    dragSeqRef.current += 1;
    activeKeyRef.current = `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`;
    pendingValueRef.current = localValue;
    scrubRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startVal: localValue,
      moved: false,
    };
    dispatchDrag({ type: 'start', value: localValue });
    onControlDragStateChange?.(control.id, true);
  };

  const handleLabelPointerMove = (e: React.PointerEvent<HTMLLabelElement>) => {
    const s = scrubRef.current;
    if (!s || s.pointerId !== e.pointerId) return;
    const dx = e.clientX - s.startX;
    if (Math.abs(dx) > 2) s.moved = true;
    if (!s.moved) return;
    const sensitivity = e.shiftKey ? 900 : 180;
    const next = quantize(s.startVal + (dx / sensitivity) * span);
    pendingValueRef.current = next;
    dispatchDrag({ type: 'move', value: next });
    if (livePreview) {
      onChange(targetId, control.id, next, activeKeyRef.current);
    }
  };

  const finishLabelScrub = (e: React.PointerEvent<HTMLLabelElement>, commit: boolean) => {
    const s = scrubRef.current;
    if (!s || s.pointerId !== e.pointerId) return;
    scrubRef.current = null;
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
      e.currentTarget.releasePointerCapture?.(e.pointerId);
    }
    dispatchDrag({ type: 'end' });
    onControlDragStateChange?.(control.id, false);
    if (commit && s.moved && !livePreview && pendingValueRef.current !== control.value) {
      onChange(targetId, control.id, pendingValueRef.current, activeKeyRef.current);
    }
    activeKeyRef.current = undefined;
  };

  return (
    <InspectorRow
      layout="stack"
      overridden={control.provenance?.kind === 'override'}
      tokenized={control.provenance?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock ? (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            ) : null}
            {(() => {
              const lp = buildLabelProvenanceAttrs(
                control.provenance,
                targetId,
                control.id,
                onReset,
                'Drag left/right to scrub (Shift for fine control) · Double-click to reset',
              );
              return (
                <InspectorLabel
                  scrub
                  locked={Boolean(control.locked)}
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{
                    htmlFor: `dw-ctl-${control.id}`,
                    title: lp.title,
                    onClick: lp.onClick,
                    onPointerDown: handleLabelPointerDown,
                    onPointerMove: handleLabelPointerMove,
                    onPointerUp: (e) => finishLabelScrub(e, true),
                    onPointerCancel: (e) => finishLabelScrub(e, false),
                    onLostPointerCapture: (e) => finishLabelScrub(e, false),
                    onDoubleClick: (e) => {
                      e.preventDefault();
                      resetToDefault();
                    },
                  }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
        right={
          <InspectorValue
            resettable
            root={{
              title: 'Double-click to reset to default',
              onDoubleClick: resetToDefault,
            }}
          >
            {formatSliderValue(localValue, control.step, control.unit)}
          </InspectorValue>
        }
      />
      <InspectorSlider
        sweetBand={
          sweetLeftPct !== null && sweetWidthPct !== null
            ? {
                'data-testid': `inspector-sweet-${control.id}`,
                title: `Sweet zone: ${control.sweetRange![0]} – ${control.sweetRange![1]}`,
                style: { left: `${sweetLeftPct}%`, width: `${sweetWidthPct}%` },
                'aria-hidden': true,
              }
            : { style: { display: 'none' }, 'aria-hidden': true }
        }
        range={{
          id: `dw-ctl-${control.id}`,
          min: control.min,
          max: control.max,
          step: control.step,
          value: localValue,
          style: {
            background: `linear-gradient(to right, var(--dw-ink, rgba(242, 241, 236, 0.72)) 0%, var(--dw-ink, rgba(242, 241, 236, 0.72)) ${pct}%, var(--dw-borderStrong, rgba(255, 255, 255, 0.14)) ${pct}%, var(--dw-borderStrong, rgba(255, 255, 255, 0.14)) 100%)`,
          },
          onPointerDown: () => {
            dragSeqRef.current += 1;
            activeKeyRef.current = `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`;
            pendingValueRef.current = localValue;
            dispatchDrag({ type: 'start', value: localValue });
            onControlDragStateChange?.(control.id, true);
          },
          onChange: (e) => {
            const next = Number(e.target.value);
            if (!Number.isFinite(next)) return;
            pendingValueRef.current = next;
            dispatchDrag({ type: 'move', value: next });
            if (livePreview) {
              onChange(targetId, control.id, next, activeKeyRef.current);
            }
          },
          onPointerUp: () => {
            dispatchDrag({ type: 'end' });
            onControlDragStateChange?.(control.id, false);
            if (!livePreview && pendingValueRef.current !== control.value) {
              onChange(targetId, control.id, pendingValueRef.current, activeKeyRef.current);
            }
            activeKeyRef.current = undefined;
          },
          onPointerCancel: () => {
            dispatchDrag({ type: 'end' });
            onControlDragStateChange?.(control.id, false);
            activeKeyRef.current = undefined;
          },
          onKeyUp: (e) => {
            if (
              e.key === 'ArrowLeft' ||
              e.key === 'ArrowRight' ||
              e.key === 'ArrowUp' ||
              e.key === 'ArrowDown' ||
              e.key === 'Home' ||
              e.key === 'End' ||
              e.key === 'PageUp' ||
              e.key === 'PageDown' ||
              e.key === 'Enter'
            ) {
              if (!livePreview && pendingValueRef.current !== control.value) {
                dragSeqRef.current += 1;
                onChange(
                  targetId,
                  control.id,
                  pendingValueRef.current,
                  `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`,
                );
              }
            }
          },
        }}
      />
    </InspectorRow>
  );
}

function SelectControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'select' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock } = props;
  return (
    <InspectorRow
      layout="inline"
      overridden={control.provenance?.kind === 'override'}
      tokenized={control.provenance?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
        {control.lockable && onToggleLock ? (
          <LockButton
            controlId={control.id}
            label={control.label}
            locked={Boolean(control.locked)}
            onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
          />
        ) : null}
        {(() => {
          const lp = buildLabelProvenanceAttrs(control.provenance, targetId, control.id, onReset);
          return (
            <InspectorLabel
              locked={Boolean(control.locked)}
              origin={lp.origin}
              resettable={lp.resettable}
              root={{ htmlFor: `dw-ctl-${control.id}`, title: lp.title, onClick: lp.onClick }}
            >
              {control.label}
            </InspectorLabel>
          );
        })()}
      </span>
      <InspectorSelect
        root={{
          id: `dw-ctl-${control.id}`,
          value: control.value,
          onChange: (e) => onChange(targetId, control.id, e.target.value),
        }}
      >
        {control.options.map((opt) => (
          <option key={opt.value} value={opt.value}>
            {opt.label}
          </option>
        ))}
      </InspectorSelect>
    </InspectorRow>
  );
}

function ColorControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'color' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
  onSaveColorToken?: InspectorViewProps['onSaveColorToken'];
  colorTokenTargetLabel?: string | null;
}) {
  const {
    targetId,
    control,
    onChange,
    onReset,
    onToggleLock,
    onControlDragStateChange,
    onSaveColorToken,
    colorTokenTargetLabel,
  } = props;

  return (
    <InspectorRow
      layout="stack"
      overridden={control.provenance?.kind === 'override'}
      tokenized={control.provenance?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock ? (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            ) : null}
            {(() => {
              const lp = buildLabelProvenanceAttrs(
                control.provenance,
                targetId,
                control.id,
                onReset,
              );
              return (
                <InspectorLabel
                  locked={Boolean(control.locked)}
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ as: 'span', title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
      />
      <ColorPickerControl
        targetId={targetId}
        control={control}
        onChange={onChange}
        onControlDragStateChange={onControlDragStateChange}
        onSaveColorToken={onSaveColorToken}
        colorTokenTargetLabel={colorTokenTargetLabel}
      />
    </InspectorRow>
  );
}

function ToggleControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'toggle' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock } = props;
  return (
    <InspectorRow
      layout="inline"
      overridden={control.provenance?.kind === 'override'}
      tokenized={control.provenance?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
        {control.lockable && onToggleLock ? (
          <LockButton
            controlId={control.id}
            label={control.label}
            locked={Boolean(control.locked)}
            onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
          />
        ) : null}
        {(() => {
          const lp = buildLabelProvenanceAttrs(control.provenance, targetId, control.id, onReset);
          return (
            <InspectorLabel
              locked={Boolean(control.locked)}
              origin={lp.origin}
              resettable={lp.resettable}
              root={{ as: 'span', title: lp.title, onClick: lp.onClick }}
            >
              {control.label}
            </InspectorLabel>
          );
        })()}
      </span>
      <InspectorToggle
        on={control.value}
        root={{
          role: 'switch',
          'aria-checked': control.value,
          onClick: () => onChange(targetId, control.id, !control.value),
        }}
      />
    </InspectorRow>
  );
}

function SeedControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'seed' }>;
  onChange: InspectorViewProps['onChange'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
}) {
  const { targetId, control, onChange, onToggleLock } = props;
  const [draft, dispatchDraft] = useReducer(
    (_prev: string | null, next: string | null) => next,
    null,
  );
  const shown = draft ?? control.value;

  return (
    <InspectorRow
      layout="stack"
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock ? (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            ) : null}
            <InspectorLabel
              locked={Boolean(control.locked)}
              root={{ htmlFor: `dw-ctl-${control.id}` }}
            >
              {control.label}
            </InspectorLabel>
          </>
        }
      />
      <InspectorSeedRow
        input={
          <InspectorTextInput
            mono
            root={{
              id: `dw-ctl-${control.id}`,
              value: shown,
              placeholder: 'seed',
              'data-testid': `inspector-seed-${control.id}`,
              onChange: (e) => {
                const next = e.target.value;
                if (next.trim()) {
                  dispatchDraft(null);
                  onChange(targetId, control.id, next);
                } else {
                  dispatchDraft(next);
                }
              },
              onBlur: () => dispatchDraft(null),
            }}
          />
        }
        reroll={
          <InspectorMicroBtn
            square
            root={{
              title: 'Re-roll seed',
              'aria-label': 'Re-roll seed',
              'data-testid': `inspector-reroll-${control.id}`,
              onClick: () => {
                dispatchDraft(null);
                onChange(targetId, control.id, '__reroll__');
              },
            }}
          >
            ↻
          </InspectorMicroBtn>
        }
      />
    </InspectorRow>
  );
}

function TextControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'text' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const tokens = control.tokenChips ?? [];
  const inputRef = useRef<HTMLElement | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [anchorEl, setAnchorEl] = useState<HTMLElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(-1);

  const filtered = menuOpen && tokens.length > 0 ? filterTokenSuggestions(tokens, control.value) : [];
  const clampedIdx = activeIndex >= filtered.length ? (filtered.length > 0 ? 0 : -1) : activeIndex;

  const pickToken = (tok: InspectorTokenSwatch) => {
    onChange(targetId, control.id, tok.ref);
    setMenuOpen(false);
    setActiveIndex(-1);
  };

  return (
    <InspectorRow
      layout="stack"
      overridden={control.provenance?.kind === 'override'}
      tokenized={control.provenance?.kind === 'token'}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {(() => {
              const lp = buildLabelProvenanceAttrs(control.provenance, targetId, control.id, onReset);
              return (
                <InspectorLabel
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ htmlFor: `dw-ctl-${control.id}`, title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
      />
      <InspectorTextInput
        ref={inputRef}
        root={{
          id: `dw-ctl-${control.id}`,
          value: control.value,
          placeholder: control.placeholder ?? '',
          readOnly: Boolean(control.readOnly),
          disabled: Boolean(control.readOnly),
          title: control.readOnly
            ? 'Bound to a prop or token — edit the binding in Properties or source'
            : undefined,
          'data-testid': `inspector-text-${control.id}`,
          autoComplete: 'off',
          onFocus: (e) => {
            if (control.readOnly) return;
            if (tokens.length > 0) {
              setAnchorEl(e.currentTarget);
              setMenuOpen(true);
              setActiveIndex(-1);
            }
          },
          onBlur: () => {
            setMenuOpen(false);
            setActiveIndex(-1);
          },
          onChange: (e) => {
            if (control.readOnly) return;
            const nextVal = e.target.value;
            onChange(targetId, control.id, nextVal);
            if (tokens.length > 0) {
              setAnchorEl(e.currentTarget);
              setMenuOpen(true);
              setActiveIndex(nextVal.trim() ? 0 : -1);
            }
          },
          onKeyDown: (e) => {
            if (!menuOpen || filtered.length === 0) return;
            if (e.key === 'ArrowDown') {
              e.preventDefault();
              setActiveIndex((cur) => (cur + 1) % filtered.length);
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              setActiveIndex((cur) => (cur <= 0 ? filtered.length - 1 : cur - 1));
            } else if ((e.key === 'Enter' || e.key === 'Tab') && clampedIdx >= 0) {
              const chosen = filtered[clampedIdx];
              if (chosen) {
                e.preventDefault();
                pickToken(chosen);
              }
            } else if (e.key === 'Escape') {
              e.stopPropagation();
              setMenuOpen(false);
              setActiveIndex(-1);
            }
          },
        }}
      />
      <TokenAutocompleteMenu
        open={menuOpen && filtered.length > 0}
        anchorEl={anchorEl ?? inputRef.current}
        items={filtered}
        activeIndex={clampedIdx}
        currentValue={control.value}
        controlId={control.id}
        onHoverIndex={setActiveIndex}
        onSelect={pickToken}
        onClose={() => {
          setMenuOpen(false);
          setActiveIndex(-1);
        }}
      />
    </InspectorRow>
  );
}

function PillsControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'pills' }>;
  onChange: InspectorViewProps['onChange'];
}) {
  const { targetId, control, onChange } = props;
  return (
    <InspectorRow layout="stack" root={{ 'data-testid': `inspector-control-${control.id}` }}>
      <InspectorLabel root={{ as: 'span' }}>{control.label}</InspectorLabel>
      <InspectorPillGroup root={{ role: 'group', 'aria-label': control.label }}>
        {control.options.map((opt) => {
          const active = opt.value === control.value;
          return (
            <InspectorPill
              key={opt.value}
              active={active}
              root={{
                'aria-pressed': active,
                'data-testid': `inspector-pill-${control.id}-${opt.value}`,
                onClick: () => onChange(targetId, control.id, opt.value),
              }}
            >
              {opt.label}
            </InspectorPill>
          );
        })}
      </InspectorPillGroup>
    </InspectorRow>
  );
}

function ImageControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'image' }>;
  onChange: InspectorViewProps['onChange'];
}) {
  const { targetId, control, onChange } = props;
  const fileRef = useRef<HTMLInputElement | null>(null);

  return (
    <InspectorRow layout="stack" root={{ 'data-testid': `inspector-control-${control.id}` }}>
      <InspectorRowHeader
        left={<InspectorLabel root={{ as: 'span' }}>{control.label}</InspectorLabel>}
        right={
          <>
            <InspectorMicroBtn
              root={{
                'data-testid': `inspector-upload-${control.id}`,
                onClick: () => fileRef.current?.click(),
              }}
            >
              Upload…
            </InspectorMicroBtn>
            <input
              ref={fileRef}
              type="file"
              accept="image/*"
              className="dw-sr-only"
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = '';
                if (!file) return;
                const reader = new FileReader();
                reader.onload = () => {
                  if (typeof reader.result === 'string') {
                    onChange(targetId, control.id, reader.result);
                  }
                };
                reader.readAsDataURL(file);
              }}
            />
          </>
        }
      />
      {control.samples && control.samples.length > 0 ? (
        <InspectorPillGroup root={{ role: 'group', 'aria-label': 'Demo samples' }}>
          {control.samples.map((s) => {
            const active = control.value === s.id;
            return (
              <InspectorPill
                key={s.id}
                active={active}
                root={{
                  'aria-pressed': active,
                  'data-testid': `inspector-sample-${s.id}`,
                  onClick: () => onChange(targetId, control.id, `sample:${s.id}`),
                }}
              >
                {s.label}
              </InspectorPill>
            );
          })}
        </InspectorPillGroup>
      ) : null}
    </InspectorRow>
  );
}

function AlignMatrixControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'alignMatrix' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const slots = ['start', 'center', 'end'] as const;
  return (
    <InspectorRow
      layout="inline"
      overridden={control.provenance?.kind === 'override'}
      root={{ 'data-testid': `inspector-control-${control.id}` }}
    >
      <InspectorLabel
        {...buildLabelProvenanceAttrs(
          control.provenance,
          targetId,
          control.id,
          onReset,
          'Click any of the 9 alignment dots to position flex children',
        )}
      >
        {control.label}
      </InspectorLabel>
      <div
        role="radiogroup"
        aria-label={control.label}
        data-testid={`inspector-align-matrix-${control.id}`}
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(3, 20px)',
          gridTemplateRows: 'repeat(3, 18px)',
          gap: 2,
          padding: 4,
          borderRadius: 7,
          border: '1px solid var(--dw-border, var(--dw-border))',
          background: 'var(--dw-surface, var(--dw-surface))',
        }}
      >
        {slots.map((v) =>
          slots.map((h) => {
            const key = `${h}:${v}`;
            const active = control.value === key;
            return (
              <button
                key={key}
                type="button"
                role="radio"
                aria-checked={active}
                aria-label={`Align ${h} ${v}`}
                data-testid={`inspector-align-cell-${h}-${v}`}
                onClick={() => onChange(targetId, control.id, key)}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  border: 'none',
                  borderRadius: 4,
                  padding: 0,
                  cursor: 'pointer',
                  background: active
                    ? 'var(--dw-accentSoft, rgba(129, 140, 248, 0.22))'
                    : 'transparent',
                }}
              >
                <span
                  style={{
                    width: active ? 7 : 4,
                    height: active ? 7 : 4,
                    borderRadius: 999,
                    background: active
                      ? 'var(--dw-accent, #818cf8)'
                      : 'var(--dw-muted, rgba(148, 163, 184, 0.55))',
                    transition: 'width 100ms ease, height 100ms ease, background 100ms ease',
                  }}
                />
              </button>
            );
          }),
        )}
      </div>
    </InspectorRow>
  );
}

function ActionControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'action' }>;
  onChange: InspectorViewProps['onChange'];
}) {
  const { targetId, control, onChange } = props;
  return (
    <InspectorRow layout="stack" root={{ 'data-testid': `inspector-control-${control.id}` }}>
      <InspectorActionBtn
        accent={Boolean(control.accent)}
        active={Boolean(control.active)}
        root={{
          disabled: control.disabled || control.busy,
          'data-testid': `inspector-action-${control.id}`,
          onClick: () => onChange(targetId, control.id, true),
        }}
      >
        {control.label}
      </InspectorActionBtn>
    </InspectorRow>
  );
}

function parseNumericWithUnit(raw: number | string, fallbackUnit?: string): {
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

function roundToPrecision(val: number, step: number): number {
  const digits = step < 0.01 ? 3 : step < 0.1 ? 2 : step < 1 ? 1 : 0;
  const f = Math.pow(10, digits);
  return Math.round(val * f) / f;
}

function clampOptional(val: number, min?: number, max?: number): number {
  let out = val;
  if (typeof min === 'number') out = Math.max(min, out);
  if (typeof max === 'number') out = Math.min(max, out);
  return out;
}

type ScrubNumberInputProps = {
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
  onCommit: (next: number | string, coalesceKey?: string) => void;
  onDragStateChange?: (dragging: boolean) => void;
};

function ScrubNumberInput(props: ScrubNumberInputProps) {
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
    onCommit,
    onDragStateChange,
  } = props;
  const parsed = parseNumericWithUnit(value, unit);
  const [draft, setDraft] = useReducer(
    (_prev: string | null, next: string | null) => next,
    null,
  );
  const [menuOpen, setMenuOpen] = useState(false);
  const [anchorEl, setAnchorEl] = useState<HTMLElement | null>(null);
  const [activeIndex, setActiveIndex] = useState(-1);
  const boxRef = useRef<HTMLElement | null>(null);
  const dragRef = useRef<{ startX: number; startNum: number; activeUnit: string } | null>(null);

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

  return (
    <>
      <InspectorNumberBox
        ref={boxRef}
        focused={draft !== null}
        root={{ 'data-testid': `inspector-numbox-${id}` }}
        prefix={
          prefix ? (
            <span
              title="Drag horizontally to scrub (Shift 10×, Alt 0.1×)"
              data-testid={`inspector-scrub-${id}`}
              onPointerDown={(e) => {
                e.preventDefault();
                e.currentTarget.setPointerCapture(e.pointerId);
                setMenuOpen(false);
                dragRef.current = {
                  startX: e.clientX,
                  startNum: parsed.num ?? 0,
                  activeUnit: parsed.unit || unit || '',
                };
                onDragStateChange?.(true);
              }}
              onPointerMove={(e) => {
                const d = dragRef.current;
                if (!d) return;
                const mult = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
                const dx = e.clientX - d.startX;
                const nextNum = d.startNum + Math.round(dx / 2) * step * mult;
                emitNumeric(nextNum, d.activeUnit, coalesceKey ?? `scrub:${id}`);
              }}
              onPointerUp={(e) => {
                if (!dragRef.current) return;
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

function NumberControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'number' }>;
  compact?: boolean;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
}) {
  const { targetId, control, compact = false, onChange, onReset, onToggleLock, onControlDragStateChange } = props;
  const prov = control.provenance;

  return (
    <InspectorRow
      layout="stack"
      overridden={prov?.kind === 'override'}
      tokenized={prov?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-row-${control.id}` }}
    >
      {!compact && (
        <InspectorRowHeader
          left={
            <>
              {control.lockable && onToggleLock && (
                <LockButton
                  controlId={control.id}
                  label={control.label}
                  locked={Boolean(control.locked)}
                  onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
                />
              )}
              {(() => {
                const lp = buildLabelProvenanceAttrs(prov, targetId, control.id, onReset);
                return (
                  <InspectorLabel
                    origin={lp.origin}
                    resettable={lp.resettable}
                    root={{ title: lp.title, onClick: lp.onClick }}
                  >
                    {control.label}
                  </InspectorLabel>
                );
              })()}
            </>
          }
          right={null}
        />
      )}
      <ScrubNumberInput
        id={control.id}
        prefix={control.prefix ?? (compact ? control.label.slice(0, 1).toUpperCase() : undefined)}
        value={control.value}
        min={control.min}
        max={control.max}
        step={control.step}
        unit={control.unit}
        units={control.units}
        placeholder={control.placeholder}
        tokens={control.tokenChips}
        coalesceKey={`num:${control.id}`}
        onCommit={(next, ck) => onChange(targetId, control.id, next, ck)}
        onDragStateChange={(dragging) => onControlDragStateChange?.(control.id, dragging)}
      />
    </InspectorRow>
  );
}

function SegmentedControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'segmented' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock } = props;
  const prov = control.provenance;

  return (
    <InspectorRow
      layout="stack"
      overridden={prov?.kind === 'override'}
      tokenized={prov?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-row-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock && (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            )}
            {(() => {
              const lp = buildLabelProvenanceAttrs(prov, targetId, control.id, onReset);
              return (
                <InspectorLabel
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
        right={null}
      />
      <InspectorSegmented
        root={{
          role: 'radiogroup',
          'aria-label': control.label,
          'data-testid': `inspector-segmented-${control.id}`,
        }}
      >
        {control.options.map((opt) => {
          const isActive = opt.value === control.value;
          return (
            <InspectorSegmentedOption
              key={opt.value}
              active={isActive}
              root={{
                role: 'radio',
                'aria-checked': isActive,
                title: opt.title ?? opt.label,
                'data-testid': `inspector-segmented-${control.id}-${opt.value}`,
                onClick: () => onChange(targetId, control.id, opt.value),
              }}
            >
              {opt.label}
            </InspectorSegmentedOption>
          );
        })}
      </InspectorSegmented>
    </InspectorRow>
  );
}

function Vec2ControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'vec2' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock, onControlDragStateChange } = props;
  const prov = control.provenance;
  const [linked, toggleLinked] = useReducer((v: boolean) => !v, false);
  const [labelX, labelY] = control.labels ?? ['X', 'Y'];
  const [vx, vy] = control.value;

  const commitAxis = (axis: 0 | 1, raw: number | string, ck?: string) => {
    const n = typeof raw === 'number' ? raw : Number(raw);
    if (!Number.isFinite(n)) return;
    if (linked) {
      onChange(targetId, control.id, [n, n], ck);
    } else if (axis === 0) {
      onChange(targetId, control.id, [n, vy], ck);
    } else {
      onChange(targetId, control.id, [vx, n], ck);
    }
  };

  return (
    <InspectorRow
      layout="stack"
      overridden={prov?.kind === 'override'}
      tokenized={prov?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-row-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock && (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            )}
            {(() => {
              const lp = buildLabelProvenanceAttrs(prov, targetId, control.id, onReset);
              return (
                <InspectorLabel
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
        right={
          control.linkable ? (
            <InspectorLinkToggle
              active={linked}
              root={{
                title: linked ? 'Unlink axes' : 'Link axes',
                'aria-pressed': linked,
                'data-testid': `inspector-vec2-link-${control.id}`,
                onClick: () => toggleLinked(),
              }}
            >
              {linked ? '⊞' : '◫'}
            </InspectorLinkToggle>
          ) : null
        }
      />
      <InspectorPairedGrid columns="two" root={{ 'data-testid': `inspector-vec2-${control.id}` }}>
        <ScrubNumberInput
          id={`${control.id}.x`}
          prefix={labelX}
          value={vx}
          min={control.min}
          max={control.max}
          step={control.step ?? 1}
          unit={control.unit}
          numericOnly
          coalesceKey={`vec2:${control.id}`}
          onCommit={(next, ck) => commitAxis(0, next, ck)}
          onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
        />
        <ScrubNumberInput
          id={`${control.id}.y`}
          prefix={labelY}
          value={vy}
          min={control.min}
          max={control.max}
          step={control.step ?? 1}
          unit={control.unit}
          numericOnly
          coalesceKey={`vec2:${control.id}`}
          onCommit={(next, ck) => commitAxis(1, next, ck)}
          onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
        />
      </InspectorPairedGrid>
    </InspectorRow>
  );
}

function QuadControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'quad' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock, onControlDragStateChange } = props;
  const prov = control.provenance;
  const q = control.value;
  const allEqual =
    String(q.top) === String(q.right) &&
    String(q.right) === String(q.bottom) &&
    String(q.bottom) === String(q.left);
  const [splitOverride, setSplitOverride] = useReducer(
    (_prev: boolean | null, next: boolean) => next,
    null,
  );
  const isSplit = splitOverride ?? !allEqual;

  const commitAll = (next: number | string, ck?: string) => {
    const quad: InspectorQuadValue = { top: next, right: next, bottom: next, left: next };
    onChange(targetId, control.id, quad, ck);
  };

  const commitSide = (side: keyof InspectorQuadValue, next: number | string, ck?: string) => {
    onChange(targetId, control.id, { ...q, [side]: next }, ck);
  };

  return (
    <InspectorRow
      layout="stack"
      overridden={prov?.kind === 'override'}
      tokenized={prov?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-row-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock && (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            )}
            {(() => {
              const lp = buildLabelProvenanceAttrs(prov, targetId, control.id, onReset);
              return (
                <InspectorLabel
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
        right={
          <InspectorLinkToggle
            active={isSplit}
            root={{
              title: isSplit ? 'Link all 4 sides' : 'Edit each side independently',
              'aria-pressed': isSplit,
              'data-testid': `inspector-quad-split-${control.id}`,
              onClick: () => setSplitOverride(!isSplit),
            }}
          >
            {isSplit ? '◫' : '⊞'}
          </InspectorLinkToggle>
        }
      />
      {!isSplit ? (
        <ScrubNumberInput
          id={`${control.id}.all`}
          prefix="All"
          value={q.top}
          min={control.min}
          max={control.max}
          step={control.step ?? 1}
          unit={control.unit ?? 'px'}
          tokens={control.tokenChips}
          coalesceKey={`quad:${control.id}`}
          onCommit={(next, ck) => commitAll(next, ck)}
          onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
        />
      ) : (
        <div
          data-testid={`inspector-quad-${control.id}`}
          style={{
            display: 'grid',
            gridTemplateColumns: '1fr 1fr',
            gap: 6,
            padding: 6,
            borderRadius: 8,
            border: '1px dashed var(--dw-borderStrong, var(--dw-border))',
            background: 'var(--dw-surface, rgba(128, 128, 128, 0.05))',
          }}
        >
          <div style={{ gridColumn: '1 / -1', display: 'flex', justifyContent: 'center' }}>
            <div style={{ width: '62%' }}>
              <ScrubNumberInput
                id={`${control.id}.top`}
                prefix="T"
                value={q.top}
                min={control.min}
                max={control.max}
                step={control.step ?? 1}
                unit={control.unit ?? 'px'}
                tokens={control.tokenChips}
                coalesceKey={`quad:${control.id}.top`}
                onCommit={(next, ck) => commitSide('top', next, ck)}
                onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
              />
            </div>
          </div>
          <ScrubNumberInput
            id={`${control.id}.left`}
            prefix="L"
            value={q.left}
            min={control.min}
            max={control.max}
            step={control.step ?? 1}
            unit={control.unit ?? 'px'}
            tokens={control.tokenChips}
            coalesceKey={`quad:${control.id}.left`}
            onCommit={(next, ck) => commitSide('left', next, ck)}
            onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
          />
          <ScrubNumberInput
            id={`${control.id}.right`}
            prefix="R"
            value={q.right}
            min={control.min}
            max={control.max}
            step={control.step ?? 1}
            unit={control.unit ?? 'px'}
            tokens={control.tokenChips}
            coalesceKey={`quad:${control.id}.right`}
            onCommit={(next, ck) => commitSide('right', next, ck)}
            onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
          />
          <div style={{ gridColumn: '1 / -1', display: 'flex', justifyContent: 'center' }}>
            <div style={{ width: '62%' }}>
              <ScrubNumberInput
                id={`${control.id}.bottom`}
                prefix="B"
                value={q.bottom}
                min={control.min}
                max={control.max}
                step={control.step ?? 1}
                unit={control.unit ?? 'px'}
                tokens={control.tokenChips}
                coalesceKey={`quad:${control.id}.bottom`}
                onCommit={(next, ck) => commitSide('bottom', next, ck)}
                onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
              />
            </div>
          </div>
        </div>
      )}
    </InspectorRow>
  );
}

function AngleControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'angle' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
  onControlDragStateChange?: InspectorViewProps['onControlDragStateChange'];
}) {
  const { targetId, control, onChange, onReset, onToggleLock, onControlDragStateChange } = props;
  const prov = control.provenance;
  const draggingRef = useRef(false);
  const step = control.step ?? 1;

  const updateAngleFromPointer = (el: HTMLElement, clientX: number, clientY: number, snap15: boolean) => {
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const rad = Math.atan2(clientY - cy, clientX - cx);
    let deg = (rad * 180) / Math.PI + 90;
    if (deg < 0) deg += 360;
    const snapStep = snap15 ? 15 : step;
    const snapped = Math.round(deg / snapStep) * snapStep;
    const normalized = ((snapped % 360) + 360) % 360;
    onChange(targetId, control.id, normalized, `angle:${control.id}`);
  };

  return (
    <InspectorRow
      layout="stack"
      overridden={prov?.kind === 'override'}
      tokenized={prov?.kind === 'token'}
      locked={Boolean(control.locked)}
      root={{ 'data-testid': `inspector-row-${control.id}` }}
    >
      <InspectorRowHeader
        left={
          <>
            {control.lockable && onToggleLock && (
              <LockButton
                controlId={control.id}
                label={control.label}
                locked={Boolean(control.locked)}
                onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
              />
            )}
            {(() => {
              const lp = buildLabelProvenanceAttrs(prov, targetId, control.id, onReset);
              return (
                <InspectorLabel
                  origin={lp.origin}
                  resettable={lp.resettable}
                  root={{ title: lp.title, onClick: lp.onClick }}
                >
                  {control.label}
                </InspectorLabel>
              );
            })()}
          </>
        }
        right={null}
      />
      <InspectorAngleField
        root={{ 'data-testid': `inspector-angle-${control.id}` }}
        dial={{
          title: 'Drag to rotate (hold Shift for 15° snap)',
          'data-testid': `inspector-angle-dial-${control.id}`,
          onPointerDown: (e) => {
            e.preventDefault();
            e.currentTarget.setPointerCapture(e.pointerId);
            draggingRef.current = true;
            onControlDragStateChange?.(control.id, true);
            updateAngleFromPointer(e.currentTarget, e.clientX, e.clientY, e.shiftKey);
          },
          onPointerMove: (e) => {
            if (!draggingRef.current) return;
            updateAngleFromPointer(e.currentTarget, e.clientX, e.clientY, e.shiftKey);
          },
          onPointerUp: (e) => {
            if (!draggingRef.current) return;
            draggingRef.current = false;
            try {
              e.currentTarget.releasePointerCapture(e.pointerId);
            } catch {
              // ignore
            }
            onControlDragStateChange?.(control.id, false);
          },
          onPointerCancel: () => {
            if (!draggingRef.current) return;
            draggingRef.current = false;
            onControlDragStateChange?.(control.id, false);
          },
        }}
        needle={{
          style: {
            transform: `rotate(${control.value}deg) translateY(-4px)`,
          },
        }}
        input={
          <ScrubNumberInput
            id={control.id}
            prefix="°"
            value={control.value}
            step={step}
            unit="deg"
            numericOnly
            coalesceKey={`angle:${control.id}`}
            onCommit={(next, ck) => {
              const n = typeof next === 'number' ? next : Number(next);
              if (Number.isFinite(n)) onChange(targetId, control.id, n, ck);
            }}
            onDragStateChange={(d) => onControlDragStateChange?.(control.id, d)}
          />
        }
      />
    </InspectorRow>
  );
}

// Mirrors `sanitizeStyleMixinName` in `@dotwork/stage-protocol` (Wall 4: `@dotwork/ui` uses type-only protocol imports).
function sanitizeStyleMixinName(raw: string): string {
  const words = raw
    .trim()
    .split(/[^a-zA-Z0-9]+/)
    .filter(Boolean);
  if (words.length === 0) return '';
  const pascal = words.map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join('');
  return /^[0-9]/.test(pascal) ? `Style${pascal}` : pascal;
}

function slugifyTestId(label: string): string {
  return label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

function StylePresetControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'stylePreset' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const [open, setOpen] = useState(false);
  const [draftName, setDraftName] = useState('');
  const activePreset = control.presets.find((p) => p.value === control.value);
  const hasActive = Boolean(control.value);

  const candidateId = sanitizeStyleMixinName(draftName);
  const existingLower = new Set((control.existingNames ?? []).map((n) => n.toLowerCase()));
  const isDuplicateName = Boolean(candidateId && existingLower.has(candidateId.toLowerCase()));

  const commitCreate = () => {
    const trimmed = draftName.trim();
    if (!trimmed || !candidateId || isDuplicateName) return;
    onChange(targetId, control.id, { kind: 'createStyle', name: trimmed });
    setDraftName('');
    setOpen(false);
  };

  return (
    <InspectorRow>
      <InspectorRowHeader>
        <InspectorLabel
          {...buildLabelProvenanceAttrs(
            control.provenance,
            targetId,
            control.id,
            onReset,
            control.label,
          )}
        >
          {control.label}
        </InspectorLabel>
      </InspectorRowHeader>
      {open ? (
        <div
          aria-hidden="true"
          style={{ position: 'fixed', inset: 0, zIndex: 35 }}
          onPointerDown={() => setOpen(false)}
        />
      ) : null}
      <div
        style={{
          position: 'relative',
          zIndex: open ? 36 : undefined,
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && open) {
            e.preventDefault();
            e.stopPropagation();
            setOpen(false);
          }
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 4,
            minHeight: 28,
            padding: '2px 4px',
            borderRadius: 6,
            border: hasActive
              ? '1px solid var(--dw-accentBorder, var(--dw-accent-border))'
              : '1px solid var(--dw-border, var(--dw-border))',
            background: hasActive
              ? 'var(--dw-accentSoft, var(--dw-accent-soft))'
              : 'var(--dw-surface, var(--dw-surface))',
          }}
        >
          <button
            type="button"
            data-testid={`inspector-style-preset-${control.id}`}
            aria-haspopup="listbox"
            aria-expanded={open}
            onClick={() => setOpen((v) => !v)}
            style={{
              flex: 1,
              minWidth: 0,
              display: 'flex',
              alignItems: 'center',
              gap: 7,
              background: 'transparent',
              border: 'none',
              padding: '2px 4px',
              color: 'inherit',
              cursor: 'pointer',
              textAlign: 'left',
              fontSize: 11.5,
            }}
          >
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 22,
                height: 18,
                borderRadius: 4,
                fontSize: 10.5,
                fontWeight: 600,
                background: hasActive
                  ? 'var(--dw-accentSoftHover, rgba(129, 140, 248, 0.22))'
                  : 'var(--dw-panelStrong, rgba(128, 128, 128, 0.14))',
                color: hasActive ? 'var(--dw-accent, #818cf8)' : 'var(--dw-muted, var(--dw-muted))',
                flexShrink: 0,
                ...(activePreset?.previewStyle
                  ? {
                      fontFamily: activePreset.previewStyle.fontFamily,
                      fontWeight: activePreset.previewStyle.fontWeight,
                      fontStyle: activePreset.previewStyle.fontStyle,
                    }
                  : {}),
              }}
            >
              {activePreset?.previewText ?? 'Aa'}
            </span>
            <span
              style={{
                flex: 1,
                minWidth: 0,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                fontWeight: hasActive ? 560 : 450,
                color: hasActive ? 'var(--dw-ink, var(--dw-ink))' : 'var(--dw-muted, var(--dw-muted))',
              }}
            >
              {activePreset ? activePreset.label : hasActive ? control.value : 'Custom / None'}
            </span>
            <svg
              width="10"
              height="10"
              viewBox="0 0 12 12"
              fill="none"
              aria-hidden="true"
              style={{
                flexShrink: 0,
                opacity: 0.72,
                transform: open ? 'rotate(180deg)' : 'rotate(0deg)',
                transition: 'transform 120ms ease',
              }}
            >
              <path
                d="M3 4.5L6 7.5L9 4.5"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </button>
          {hasActive ? (
            <button
              type="button"
              data-testid={`inspector-style-preset-detach-${control.id}`}
              title="Detach text style"
              aria-label="Detach text style"
              onClick={() => {
                onChange(targetId, control.id, '');
                setOpen(false);
              }}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 20,
                height: 20,
                borderRadius: 4,
                border: 'none',
                background: 'transparent',
                color: 'var(--dw-muted, var(--dw-muted))',
                cursor: 'pointer',
                fontSize: 12,
                lineHeight: 1,
                flexShrink: 0,
              }}
            >
              ×
            </button>
          ) : null}
        </div>

        {open ? (
          <div
            role="listbox"
            aria-label={control.label}
            data-testid={`inspector-style-preset-menu-${control.id}`}
            style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 4,
              padding: 6,
              borderRadius: 8,
              border: '1px solid var(--dw-borderStrong, var(--dw-border))',
              background: 'var(--dw-panel, var(--dw-panel-bg, var(--dw-surface)))',
            }}
          >
            {control.presets.length > 0 ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 2, maxHeight: 196, overflowY: 'auto' }}>
                {control.presets.map((preset) => {
                  const isSelected = preset.value === control.value;
                  return (
                    <button
                      key={preset.value}
                      type="button"
                      role="option"
                      aria-selected={isSelected}
                      data-testid={`inspector-style-preset-opt-${preset.value}`}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => {
                        onChange(targetId, control.id, preset.value);
                        setOpen(false);
                      }}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 8,
                        padding: '5px 6px',
                        borderRadius: 6,
                        border: isSelected
                          ? '1px solid var(--dw-accentBorder, var(--dw-accent-border))'
                          : '1px solid transparent',
                        background: isSelected
                          ? 'var(--dw-accentSoft, var(--dw-accent-soft))'
                          : 'transparent',
                        color: 'inherit',
                        cursor: 'pointer',
                        textAlign: 'left',
                      }}
                    >
                      <span
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          width: 28,
                          height: 24,
                          borderRadius: 5,
                          background: 'var(--dw-surface, rgba(128, 128, 128, 0.1))',
                          color: 'var(--dw-ink, var(--dw-ink))',
                          fontSize: preset.previewStyle?.fontSize ?? '12px',
                          fontFamily: preset.previewStyle?.fontFamily,
                          fontWeight: preset.previewStyle?.fontWeight ?? 600,
                          fontStyle: preset.previewStyle?.fontStyle,
                          flexShrink: 0,
                          overflow: 'hidden',
                        }}
                      >
                        {preset.previewText ?? 'Aa'}
                      </span>
                      <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 1 }}>
                        <span
                          style={{
                            fontSize: 11.5,
                            fontWeight: 550,
                            color: 'var(--dw-ink, var(--dw-ink))',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {preset.label}
                        </span>
                        {preset.summary ? (
                          <span
                            style={{
                              fontSize: 10,
                              color: 'var(--dw-muted, var(--dw-muted))',
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                            }}
                          >
                            {preset.summary}
                          </span>
                        ) : null}
                      </span>
                      {isSelected ? (
                        <span style={{ fontSize: 11, color: 'var(--dw-accent, #818cf8)', flexShrink: 0 }}>✓</span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            ) : (
              <div
                style={{
                  fontSize: 10.5,
                  color: 'var(--dw-muted, var(--dw-muted))',
                  padding: '4px 6px',
                }}
              >
                No reusable text styles yet. Save current styling below.
              </div>
            )}

            {control.allowCreate ? (
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                  paddingTop: 5,
                  marginTop: 2,
                  borderTop: '1px solid var(--dw-border, var(--dw-border))',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                  <input
                    type="text"
                    data-testid={`inspector-style-preset-create-input-${control.id}`}
                    aria-invalid={isDuplicateName}
                    value={draftName}
                    placeholder={control.createPlaceholder ?? 'Style name…'}
                    onChange={(e) => setDraftName(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        commitCreate();
                      }
                    }}
                    style={{
                      flex: 1,
                      minWidth: 0,
                      height: 26,
                      padding: '0 8px',
                      borderRadius: 5,
                      border: isDuplicateName
                        ? '1px solid var(--dw-dangerInk, #fca5a5)'
                        : '1px solid var(--dw-border, var(--dw-border))',
                      background: 'var(--dw-surface, var(--dw-surface))',
                      color: 'var(--dw-ink, var(--dw-ink))',
                      fontSize: 11,
                      outline: 'none',
                    }}
                  />
                  <button
                    type="button"
                    data-testid={`inspector-style-preset-create-btn-${control.id}`}
                    disabled={!candidateId || isDuplicateName}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={commitCreate}
                    style={{
                      height: 26,
                      padding: '0 8px',
                      borderRadius: 5,
                      border: '1px solid var(--dw-accentBorder, var(--dw-accent-border))',
                      background: 'var(--dw-accentSoft, var(--dw-accent-soft))',
                      color: 'var(--dw-accent, #818cf8)',
                      fontSize: 11,
                      fontWeight: 560,
                      cursor: candidateId && !isDuplicateName ? 'pointer' : 'not-allowed',
                      opacity: candidateId && !isDuplicateName ? 1 : 0.45,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    + Style
                  </button>
                </div>
                {isDuplicateName ? (
                  <span
                    role="alert"
                    style={{ fontSize: 10, color: 'var(--dw-dangerInk, #fca5a5)', paddingLeft: 2 }}
                  >
                    Style “{candidateId}” already exists.
                  </span>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    </InspectorRow>
  );
}

type ControlRenderCluster =
  | { kind: 'single'; control: InspectorControlSpec }
  | { kind: 'rowGroup'; groupKey: string; controls: InspectorControlSpec[] };

function clusterControlsByRowGroup(controls: InspectorControlSpec[]): ControlRenderCluster[] {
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

export function InspectorView(props: InspectorViewProps) {
  const [collapsedById, setCollapsedAction] = useReducer(
    (
      prev: Record<string, boolean>,
      action: { sectionId: string; current: boolean },
    ) => ({
      ...prev,
      [action.sectionId]: !action.current,
    }),
    {},
  );
  const [disclosureCollapsedById, toggleDisclosureAction] = useReducer(
    (prev: Record<string, boolean>, action: { trayKey: string; current: boolean }) => ({
      ...prev,
      [action.trayKey]: !action.current,
    }),
    {},
  );

  if (props.sections.length === 0) {
    return (
      <InspectorEmptyState root={{ 'data-testid': 'design-inspector-empty' }}>
        <svg
          width="22"
          height="22"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          style={{ opacity: 0.48, marginBottom: 4 }}
          aria-hidden="true"
        >
          <rect x="3" y="3" width="7" height="7" rx="1.5" />
          <rect x="14" y="3" width="7" height="7" rx="1.5" />
          <rect x="3" y="14" width="7" height="7" rx="1.5" />
          <path d="M14 17.5h7M17.5 14v7" />
        </svg>
        <span style={{ fontWeight: 560, color: 'var(--dw-prose)' }}>Nothing selected</span>
        <span style={{ fontSize: 11, opacity: 0.72, maxWidth: 200, lineHeight: 1.45 }}>
          Select a layer or artboard on the canvas to inspect and edit its properties.
        </span>
      </InspectorEmptyState>
    );
  }

  const renderControlInner = (
    control: InspectorControlSpec,
    targetId: string | null,
    compact = false,
  ) => {
    const rowKey = `${targetId ?? 'scene'}:${control.id}`;
    switch (control.kind) {
      case 'slider':
        return (
          <SliderControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
          />
        );
      case 'number':
        return (
          <NumberControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            compact={compact}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
          />
        );
      case 'segmented':
        return (
          <SegmentedControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
          />
        );
      case 'vec2':
        return (
          <Vec2ControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
          />
        );
      case 'quad':
        return (
          <QuadControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
          />
        );
      case 'angle':
        return (
          <AngleControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
          />
        );
      case 'select':
        return (
          <SelectControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
          />
        );
      case 'color':
        return (
          <ColorControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
            onControlDragStateChange={props.onControlDragStateChange}
            onSaveColorToken={props.onSaveColorToken}
            colorTokenTargetLabel={props.colorTokenTargetLabel}
          />
        );
      case 'toggle':
        return (
          <ToggleControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
            onToggleLock={props.onToggleLock}
          />
        );
      case 'seed':
        return (
          <SeedControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onToggleLock={props.onToggleLock}
          />
        );
      case 'text':
        return (
          <TextControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
          />
        );
      case 'pills':
        return (
          <PillsControlRow
            key={control.id}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
          />
        );
      case 'image':
        return (
          <ImageControlRow
            key={control.id}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
          />
        );
      case 'stylePreset':
        return (
          <StylePresetControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
          />
        );
      case 'alignMatrix':
        return (
          <AlignMatrixControlRow
            key={rowKey}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
            onReset={props.onReset}
          />
        );
      case 'action':
        return (
          <ActionControlRow
            key={control.id}
            targetId={targetId}
            control={control}
            onChange={props.onChange}
          />
        );
    }
  };

  const renderControl = (
    control: InspectorControlSpec,
    targetId: string | null,
    compactNumber: boolean,
  ) => {
    const inner = renderControlInner(control, targetId, compactNumber);
    const diag = control.diagnostic;
    if (!diag) return inner;
    const diagKey = `${targetId ?? 'scene'}:${control.id}:diag`;
    return (
      <div
        key={diagKey}
        data-testid={`inspector-diagnostic-row-${control.id}`}
        data-diagnostic-severity={diag.severity}
        style={{
          display: 'flex',
          flexDirection: 'column',
          gap: 4,
          padding: 4,
          borderRadius: 6,
          border:
            diag.severity === 'error'
              ? '1px solid var(--dw-dangerInk, rgba(244, 63, 94, 0.5))'
              : '1px solid rgba(245, 158, 11, 0.45)',
          background:
            diag.severity === 'error'
              ? 'var(--dw-dangerBg, rgba(244, 63, 94, 0.08))'
              : 'rgba(245, 158, 11, 0.08)',
        }}
      >
        {inner}
        <InspectorInlineDiagnostic
          tone={diag.severity}
          root={{ 'data-testid': `inspector-inline-diagnostic-${control.id}` }}
          hint={diag.hint ?? undefined}
        >
          {diag.message}
        </InspectorInlineDiagnostic>
      </div>
    );
  };

  return (
    <InspectorPanelRoot
      root={{
        className: 'dw-insp',
        'data-testid': 'design-inspector',
      }}
    >
      {props.sections.map((section) => {
        const targetId = section.targetId ?? null;

        // Framer-style progressive optional section: 1 quiet `+ Section` row until activated
        if (section.optional && !section.optional.active) {
          return (
            <InspectorOptionalAddRow
              key={section.id}
              root={{
                'data-testid': `inspector-optional-add-${section.id}`,
                onClick: () => props.onChange(targetId, section.optional!.controlId, true),
              }}
              label={section.optional.addLabel ?? section.title}
            />
          );
        }

        const hasDiagError = section.controls.some((c) => c.diagnostic?.severity === 'error');
        const hasDiagWarn = section.controls.some((c) => c.diagnostic?.severity === 'warning');
        const isCollapsed =
          collapsedById[section.id] ?? (hasDiagError ? false : Boolean(section.defaultCollapsed));

        const primaryControls = section.controls.filter((c) => !c.disclosureGroup);
        const disclosureBuckets: Array<{ label: string; controls: InspectorControlSpec[] }> = [];
        const bucketMap = new Map<string, InspectorControlSpec[]>();
        for (const c of section.controls) {
          if (!c.disclosureGroup) continue;
          let list = bucketMap.get(c.disclosureGroup);
          if (!list) {
            list = [];
            bucketMap.set(c.disclosureGroup, list);
            disclosureBuckets.push({ label: c.disclosureGroup, controls: list });
          }
          list.push(c);
        }

        const renderClusters = (list: InspectorControlSpec[]) =>
          clusterControlsByRowGroup(list).map((cluster) => {
            if (cluster.kind === 'single') {
              return renderControl(cluster.control, targetId, false);
            }
            const cols =
              cluster.controls.length >= 4
                ? 'four'
                : cluster.controls.length === 3
                  ? 'three'
                  : 'two';
            return (
              <InspectorPairedGrid
                key={`${targetId ?? 'scene'}:rg:${cluster.groupKey}`}
                columns={cols}
                root={{ 'data-testid': `inspector-rowgroup-${cluster.groupKey}` }}
              >
                {cluster.controls.map((c) => renderControl(c, targetId, c.kind === 'number'))}
              </InspectorPairedGrid>
            );
          });

        return (
          <InspectorSection
            key={section.id}
            collapsed={isCollapsed}
            root={{ 'data-testid': `inspector-section-${section.id}` }}
            head={{
              'aria-expanded': !isCollapsed,
              onClick: () => setCollapsedAction({ sectionId: section.id, current: isCollapsed }),
            }}
            chevron={<span>▾</span>}
            title={section.title}
            meta={
              <>
                {hasDiagError || hasDiagWarn ? (
                  <span
                    role="img"
                    aria-label={hasDiagError ? 'Section contains errors' : 'Section contains warnings'}
                    data-testid={`inspector-section-diag-dot-${section.id}`}
                    title={hasDiagError ? 'Section contains errors' : 'Section contains warnings'}
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: 999,
                      background: hasDiagError
                        ? 'var(--dw-dangerInk, #f43f5e)'
                        : 'var(--dw-warnInk, #f59e0b)',
                      display: 'inline-block',
                    }}
                  />
                ) : null}
                {section.controls.length > 0 ? <span>{section.controls.length}</span> : null}
                {section.optional?.active ? (
                  <span
                    role="button"
                    tabIndex={0}
                    title={`Remove ${section.title}`}
                    aria-label={`Remove ${section.title}`}
                    data-testid={`inspector-optional-remove-${section.id}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      props.onChange(targetId, section.optional!.controlId, false);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        e.stopPropagation();
                        props.onChange(targetId, section.optional!.controlId, false);
                      }
                    }}
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      width: 16,
                      height: 16,
                      borderRadius: 4,
                      fontSize: 12,
                      lineHeight: 1,
                      cursor: 'pointer',
                    }}
                  >
                    ×
                  </span>
                ) : null}
              </>
            }
          >
            {renderClusters(primaryControls)}
            {disclosureBuckets.map((bucket) => {
              const trayKey = `${targetId ?? 'scene'}:${section.id}:${bucket.label}`;
              const hasTrayError = bucket.controls.some((c) => c.diagnostic?.severity === 'error');
              const hasLocalOrDiag = bucket.controls.some((c) => {
                if (c.diagnostic) return true;
                if ('provenance' in c && c.provenance) {
                  return (
                    c.provenance.kind === 'override' ||
                    c.provenance.kind === 'variant' ||
                    c.provenance.kind === 'token'
                  );
                }
                return false;
              });
              const trayCollapsed = hasTrayError
                ? false
                : (disclosureCollapsedById[trayKey] ?? !hasLocalOrDiag);
              return (
                <div
                  key={trayKey}
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 8,
                    paddingTop: 4,
                    marginTop: 2,
                    borderTop: '1px solid var(--dw-border, var(--dw-border))',
                  }}
                >
                  <button
                    type="button"
                    data-testid={`inspector-disclosure-${section.id}-${slugifyTestId(bucket.label)}`}
                    aria-expanded={!trayCollapsed}
                    title={hasTrayError ? 'Expanded while errors are present in this group' : undefined}
                    onClick={() => {
                      if (hasTrayError) return;
                      toggleDisclosureAction({ trayKey, current: trayCollapsed });
                    }}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 6,
                      padding: '3px 2px',
                      border: 'none',
                      background: 'transparent',
                      color: 'var(--dw-muted, var(--dw-muted))',
                      fontSize: 11,
                      fontWeight: 520,
                      cursor: 'pointer',
                      textAlign: 'left',
                    }}
                  >
                    <svg
                      width="10"
                      height="10"
                      viewBox="0 0 12 12"
                      fill="none"
                      aria-hidden="true"
                      style={{
                        flexShrink: 0,
                        opacity: 0.72,
                        transform: trayCollapsed ? 'rotate(-90deg)' : 'rotate(0deg)',
                        transition: 'transform 120ms ease',
                      }}
                    >
                      <path
                        d="M3 4.5L6 7.5L9 4.5"
                        stroke="currentColor"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    </svg>
                    <span style={{ flex: 1 }}>{bucket.label}</span>
                    {hasLocalOrDiag ? (
                      <span
                        role="img"
                        aria-label="Contains active overrides"
                        style={{
                          width: 5,
                          height: 5,
                          borderRadius: 999,
                          background: hasTrayError
                            ? 'var(--dw-dangerInk, #f43f5e)'
                            : 'var(--dw-accent, #818cf8)',
                          display: 'inline-block',
                        }}
                      />
                    ) : null}
                  </button>
                  {!trayCollapsed ? renderClusters(bucket.controls) : null}
                </div>
              );
            })}
          </InspectorSection>
        );
      })}
    </InspectorPanelRoot>
  );
}
