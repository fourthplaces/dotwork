import { useReducer, useRef } from 'react';
import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection as InspectorSectionSpec,
} from '@dotwork/stage-protocol';
import {
  InspectorActionBtn,
  InspectorColorChip,
  InspectorEmptyState,
  InspectorLabel,
  InspectorLockBtn,
  InspectorMicroBtn,
  InspectorPanelRoot,
  InspectorPill,
  InspectorPillGroup,
  InspectorProvenanceChip,
  InspectorRow,
  InspectorRowHeader,
  InspectorSection,
  InspectorSeedRow,
  InspectorSelect,
  InspectorSlider,
  InspectorSwatchBtn,
  InspectorSwatchGrid,
  InspectorTextInput,
  InspectorToggle,
  InspectorValue,
} from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';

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
};

function mapProvenanceKind(
  kind: InspectorControlProvenance['kind'],
): 'local' | 'inherited' | 'override' | 'token' {
  if (kind === 'override' || kind === 'token') return kind;
  if (kind === 'mixin' || kind === 'variant') return 'inherited';
  return 'local';
}

function ProvenanceChip(props: {
  provenance?: InspectorControlProvenance;
  targetId: string | null;
  controlId: string;
  onReset?: InspectorViewProps['onReset'];
}) {
  const { provenance, targetId, controlId, onReset } = props;
  if (!provenance) return null;
  return (
    <InspectorProvenanceChip
      kind={mapProvenanceKind(provenance.kind)}
      root={{
        title: provenance.label,
        'data-testid': `inspector-provenance-${controlId}`,
      }}
      label={<span>{provenance.label}</span>}
      action={
        provenance.resettable && onReset ? (
          <button
            type="button"
            title="Reset to inherited value"
            aria-label={`Reset ${controlId}`}
            data-testid={`inspector-reset-${controlId}`}
            onClick={(e) => {
              e.stopPropagation();
              onReset(targetId, controlId);
            }}
            style={{
              border: 'none',
              background: 'transparent',
              color: 'inherit',
              padding: 0,
              cursor: 'pointer',
              fontSize: '11px',
              lineHeight: 1,
            }}
          >
            ↺
          </button>
        ) : null
      }
    />
  );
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
            <InspectorLabel
              scrub
              locked={Boolean(control.locked)}
              root={{
                htmlFor: `dw-ctl-${control.id}`,
                title: 'Drag left/right to scrub (Shift for fine control) · Double-click to reset',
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
            <ProvenanceChip
              provenance={control.provenance}
              targetId={targetId}
              controlId={control.id}
              onReset={onReset}
            />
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
            background: `linear-gradient(to right, var(--theme-ink, rgba(242, 241, 236, 0.72)) 0%, var(--theme-ink, rgba(242, 241, 236, 0.72)) ${pct}%, var(--theme-borderStrong, rgba(255, 255, 255, 0.14)) ${pct}%, var(--theme-borderStrong, rgba(255, 255, 255, 0.14)) 100%)`,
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
        <InspectorLabel
          locked={Boolean(control.locked)}
          root={{ htmlFor: `dw-ctl-${control.id}` }}
        >
          {control.label}
        </InspectorLabel>
        <ProvenanceChip
          provenance={control.provenance}
          targetId={targetId}
          controlId={control.id}
          onReset={onReset}
        />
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
}) {
  const { targetId, control, onChange, onReset, onToggleLock } = props;
  const pickSeqRef = useRef(0);
  const currentHex = control.value.toLowerCase();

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
            <InspectorLabel locked={Boolean(control.locked)} root={{ as: 'span' }}>
              {control.label}
            </InspectorLabel>
            <ProvenanceChip
              provenance={control.provenance}
              targetId={targetId}
              controlId={control.id}
              onReset={onReset}
            />
          </>
        }
        right={
          <InspectorColorChip
            root={{ title: 'Choose color' }}
            dot={{ style: { background: control.value } }}
            hex={control.value.toUpperCase()}
            nativeInput={
              <input
                type="color"
                value={control.value}
                style={{
                  position: 'absolute',
                  inset: 0,
                  opacity: 0,
                  width: '100%',
                  height: '100%',
                  cursor: 'pointer',
                }}
                onClick={() => {
                  pickSeqRef.current += 1;
                }}
                onChange={(e) => {
                  onChange(
                    targetId,
                    control.id,
                    e.target.value,
                    `${targetId ?? 'scene'}:${control.id}:${pickSeqRef.current}`,
                  );
                }}
              />
            }
          />
        }
      />
      {control.tokenSwatches && control.tokenSwatches.length > 0 ? (
        <InspectorSwatchGrid root={{ 'data-testid': `inspector-token-swatches-${control.id}` }}>
          {control.tokenSwatches.map((tok) => {
            const active = tok.value.toLowerCase() === currentHex;
            return (
              <InspectorSwatchBtn
                key={tok.ref}
                active={active}
                root={{
                  style: { background: tok.value },
                  title: `${tok.name} · ${tok.value.toUpperCase()}`,
                  'aria-label': `${control.label} token ${tok.name}`,
                  'aria-pressed': active,
                  onClick: () =>
                    onChange(
                      targetId,
                      control.id,
                      control.id.startsWith('pc.') ? tok.ref : tok.value,
                    ),
                }}
              />
            );
          })}
        </InspectorSwatchGrid>
      ) : control.swatches && control.swatches.length > 0 ? (
        <InspectorSwatchGrid>
          {control.swatches.map((hex) => {
            const active = hex.toLowerCase() === currentHex;
            return (
              <InspectorSwatchBtn
                key={hex}
                active={active}
                root={{
                  style: { background: hex },
                  title: hex.toUpperCase(),
                  'aria-label': `${control.label} ${hex}`,
                  'aria-pressed': active,
                  onClick: () => onChange(targetId, control.id, hex),
                }}
              />
            );
          })}
        </InspectorSwatchGrid>
      ) : null}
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
        <InspectorLabel locked={Boolean(control.locked)} root={{ as: 'span' }}>
          {control.label}
        </InspectorLabel>
        <ProvenanceChip
          provenance={control.provenance}
          targetId={targetId}
          controlId={control.id}
          onReset={onReset}
        />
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
            <InspectorLabel root={{ htmlFor: `dw-ctl-${control.id}` }}>
              {control.label}
            </InspectorLabel>
            <ProvenanceChip
              provenance={control.provenance}
              targetId={targetId}
              controlId={control.id}
              onReset={onReset}
            />
          </>
        }
      />
      <InspectorTextInput
        root={{
          id: `dw-ctl-${control.id}`,
          value: control.value,
          placeholder: control.placeholder ?? '',
          'data-testid': `inspector-text-${control.id}`,
          onChange: (e) => onChange(targetId, control.id, e.target.value),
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

export function InspectorView(props: InspectorViewProps) {
  const [collapsedById, toggleSectionCollapsed] = useReducer(
    (prev: Record<string, boolean>, sectionId: string) => ({
      ...prev,
      [sectionId]: !prev[sectionId],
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

  return (
    <InspectorPanelRoot
      root={{
        className: 'dw-insp',
        'data-testid': 'design-inspector',
      }}
    >
      {props.sections.map((section) => {
        const isCollapsed = Boolean(collapsedById[section.id]);
        return (
          <InspectorSection
            key={section.id}
            collapsed={isCollapsed}
            root={{ 'data-testid': `inspector-section-${section.id}` }}
            head={{
              'aria-expanded': !isCollapsed,
              onClick: () => toggleSectionCollapsed(section.id),
            }}
            chevron={<span>▾</span>}
            title={section.title}
            meta={section.controls.length > 0 ? <span>{section.controls.length}</span> : null}
          >
            {section.controls.map((control) => {
              const targetId = section.targetId ?? null;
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
            })}
          </InspectorSection>
        );
      })}
    </InspectorPanelRoot>
  );
}
