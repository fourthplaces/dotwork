import { useReducer, useRef, useState } from 'react';
import type {
  InspectorControlSpec,
  InspectorControlValue,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import {
  TokenAutocompleteMenu,
  filterTokenSuggestions,
} from '../../../primitives/TokenAutocompleteMenu.tsx';
import {
  InspectorActionBtn,
  InspectorInlineDiagnostic,
  InspectorLabel,
  InspectorMicroBtn,
  InspectorPill,
  InspectorPillGroup,
  InspectorRow,
  InspectorRowHeader,
  InspectorSeedRow,
  InspectorSelect,
  InspectorSlider,
  InspectorTextInput,
  InspectorToggle,
  InspectorValue,
} from '../../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  ColorPickerControl,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from '../ColorPickerControl.tsx';
import {
  LockButton,
  buildLabelProvenanceAttrs,
  formatSliderValue,
  mapLabelOrigin,
  type InspectorViewProps,
} from './shared.tsx';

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

export function SliderControlRow(props: {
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

export function SelectControlRow(props: {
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

export function ColorControlRow(props: {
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

export function ToggleControlRow(props: {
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

export function SeedControlRow(props: {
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

export function TextControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'text' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const tokens = control.tokenChips ?? [];
  const inputRef = useRef<HTMLInputElement | null>(null);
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

export function PillsControlRow(props: {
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

export function ImageControlRow(props: {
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

export function AlignMatrixControlRow(props: {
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

export function ActionControlRow(props: {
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
