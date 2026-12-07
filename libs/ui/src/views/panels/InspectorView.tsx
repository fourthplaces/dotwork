import { useEffect, useRef, useState } from 'react';
import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
  InspectorSection,
} from '@dotwork/stage-protocol';
import { InspectorSwatchChip } from '../../studio-ui.dotproj/pc/inspector-board.pc.tsx';
import { InspectorEmptyState } from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';

export type InspectorViewProps = {
  sections: InspectorSection[];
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

function ProvenanceChip(props: {
  provenance?: InspectorControlProvenance;
  targetId: string | null;
  controlId: string;
  onReset?: InspectorViewProps['onReset'];
}) {
  const { provenance, targetId, controlId, onReset } = props;
  if (!provenance) return null;
  return (
    <InspectorSwatchChip
      active={provenance.kind === 'token' || provenance.kind === 'override'}
      root={{
        as: 'span',
        className: `dw-insp-prov dw-insp-prov--${provenance.kind}`,
        title: provenance.label,
        'data-testid': `inspector-provenance-${controlId}`,
        style: { marginLeft: '6px', cursor: 'default' },
      }}
    >
      <span>{provenance.label}</span>
      {provenance.resettable && onReset ? (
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
      ) : null}
    </InspectorSwatchChip>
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
    <button
      type="button"
      className={`dw-insp-lock${props.locked ? ' dw-insp-lock--on' : ''}`}
      aria-pressed={props.locked}
      title={props.locked ? `Unlock ${props.label}` : `Lock ${props.label} during Roll`}
      aria-label={props.locked ? `Unlock ${props.label}` : `Lock ${props.label}`}
      data-testid={`inspector-lock-${props.controlId}`}
      onClick={props.onToggle}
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
    </button>
  );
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
  const [dragging, setDragging] = useState(false);
  const [localValue, setLocalValue] = useState(control.value);
  const dragSeqRef = useRef(0);
  const activeKeyRef = useRef<string | undefined>(undefined);
  const pendingValueRef = useRef<number>(control.value);
  const initialValueRef = useRef<number>(control.defaultValue ?? control.value);
  const isDraggingRef = useRef(false);
  const cleanupScrubRef = useRef<(() => void) | null>(null);
  const dragCbRef = useRef(onControlDragStateChange);
  dragCbRef.current = onControlDragStateChange;
  const controlIdRef = useRef(control.id);
  controlIdRef.current = control.id;
  const livePreview = Boolean(control.livePreview);

  useEffect(() => {
    return () => {
      cleanupScrubRef.current?.();
      cleanupScrubRef.current = null;
      if (isDraggingRef.current) {
        isDraggingRef.current = false;
        dragCbRef.current?.(controlIdRef.current, false);
      }
    };
  }, []);

  useEffect(() => {
    if (!dragging) {
      setLocalValue(control.value);
      pendingValueRef.current = control.value;
    }
  }, [control.value, dragging]);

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
    setLocalValue(targetVal);
    pendingValueRef.current = targetVal;
    dragSeqRef.current += 1;
    onChange(targetId, control.id, targetVal, `${targetId ?? 'scene'}:${control.id}:reset:${dragSeqRef.current}`);
  };

  const handleLabelPointerDown = (e: React.PointerEvent<HTMLLabelElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const startX = e.clientX;
    const startVal = localValue;
    let moved = false;
    dragSeqRef.current += 1;
    activeKeyRef.current = `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`;
    isDraggingRef.current = true;
    setDragging(true);
    onControlDragStateChange?.(control.id, true);

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      if (Math.abs(dx) > 2) moved = true;
      if (!moved) return;
      const sensitivity = ev.shiftKey ? 900 : 180;
      const next = quantize(startVal + (dx / sensitivity) * span);
      setLocalValue(next);
      pendingValueRef.current = next;
      if (livePreview) {
        onChange(targetId, control.id, next, activeKeyRef.current);
      }
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (cleanupScrubRef.current === cleanup) {
        cleanupScrubRef.current = null;
      }
    };

    const onUp = () => {
      cleanup();
      isDraggingRef.current = false;
      setDragging(false);
      onControlDragStateChange?.(control.id, false);
      if (moved && !livePreview && pendingValueRef.current !== control.value) {
        onChange(targetId, control.id, pendingValueRef.current, activeKeyRef.current);
      }
      activeKeyRef.current = undefined;
    };

    cleanupScrubRef.current?.();
    cleanupScrubRef.current = cleanup;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  return (
    <div
      className={`dw-insp-row dw-insp-row--stack${control.locked ? ' dw-insp-row--locked' : ''}`}
      data-testid={`inspector-control-${control.id}`}
    >
      <div className="dw-insp-label-row">
        <span className="dw-insp-label-wrap">
          {control.lockable && onToggleLock ? (
            <LockButton
              controlId={control.id}
              label={control.label}
              locked={Boolean(control.locked)}
              onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
            />
          ) : null}
          <label
            className="dw-insp-label dw-insp-label--scrub"
            htmlFor={`dw-ctl-${control.id}`}
            title="Drag left/right to scrub (Shift for fine control) · Double-click to reset"
            onPointerDown={handleLabelPointerDown}
            onDoubleClick={(e) => {
              e.preventDefault();
              resetToDefault();
            }}
          >
            {control.label}
          </label>
          <ProvenanceChip
            provenance={control.provenance}
            targetId={targetId}
            controlId={control.id}
            onReset={onReset}
          />
        </span>
        <span
          className="dw-insp-val dw-insp-val--resettable"
          title="Double-click to reset to default"
          onDoubleClick={resetToDefault}
        >
          {formatSliderValue(localValue, control.step, control.unit)}
        </span>
      </div>
      <div className="dw-insp-slider-wrap">
        {sweetLeftPct !== null && sweetWidthPct !== null ? (
          <div
            className="dw-insp-sweet-band"
            data-testid={`inspector-sweet-${control.id}`}
            title={`Sweet zone: ${control.sweetRange![0]} – ${control.sweetRange![1]}`}
            style={{ left: `${sweetLeftPct}%`, width: `${sweetWidthPct}%` }}
            aria-hidden="true"
          />
        ) : null}
        <input
          id={`dw-ctl-${control.id}`}
          type="range"
          className="dw-insp-slider"
          min={control.min}
          max={control.max}
          step={control.step}
          value={localValue}
          style={{
            background: `linear-gradient(to right, rgba(242, 241, 236, 0.72) 0%, rgba(242, 241, 236, 0.72) ${pct}%, rgba(255, 255, 255, 0.12) ${pct}%, rgba(255, 255, 255, 0.12) 100%)`,
          }}
          onPointerDown={() => {
            dragSeqRef.current += 1;
            activeKeyRef.current = `${targetId ?? 'scene'}:${control.id}:${dragSeqRef.current}`;
            isDraggingRef.current = true;
            setDragging(true);
            onControlDragStateChange?.(control.id, true);
          }}
          onChange={(e) => {
            const next = Number(e.target.value);
            if (!Number.isFinite(next)) return;
            setLocalValue(next);
            pendingValueRef.current = next;
            if (livePreview) {
              onChange(targetId, control.id, next, activeKeyRef.current);
            }
          }}
          onPointerUp={() => {
            isDraggingRef.current = false;
            setDragging(false);
            onControlDragStateChange?.(control.id, false);
            if (!livePreview && pendingValueRef.current !== control.value) {
              onChange(targetId, control.id, pendingValueRef.current, activeKeyRef.current);
            }
            activeKeyRef.current = undefined;
          }}
          onPointerCancel={() => {
            isDraggingRef.current = false;
            setDragging(false);
            onControlDragStateChange?.(control.id, false);
            setLocalValue(control.value);
            activeKeyRef.current = undefined;
          }}
          onKeyUp={(e) => {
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
          }}
        />
      </div>
    </div>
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
    <div
      className={`dw-insp-row dw-insp-row--inline${control.locked ? ' dw-insp-row--locked' : ''}`}
      data-testid={`inspector-control-${control.id}`}
    >
      <span className="dw-insp-label-wrap">
        {control.lockable && onToggleLock ? (
          <LockButton
            controlId={control.id}
            label={control.label}
            locked={Boolean(control.locked)}
            onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
          />
        ) : null}
        <label className="dw-insp-label" htmlFor={`dw-ctl-${control.id}`}>
          {control.label}
        </label>
        <ProvenanceChip
          provenance={control.provenance}
          targetId={targetId}
          controlId={control.id}
          onReset={onReset}
        />
      </span>
      <select
        id={`dw-ctl-${control.id}`}
        className="dw-insp-select"
        value={control.value}
        onChange={(e) => onChange(targetId, control.id, e.target.value)}
      >
        {control.options.map((opt) => (
          <option key={opt.value} value={opt.value}>
            {opt.label}
          </option>
        ))}
      </select>
    </div>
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
    <div
      className={`dw-insp-row dw-insp-row--stack${control.locked ? ' dw-insp-row--locked' : ''}`}
      data-testid={`inspector-control-${control.id}`}
    >
      <div className="dw-insp-label-row">
        <span className="dw-insp-label-wrap">
          {control.lockable && onToggleLock ? (
            <LockButton
              controlId={control.id}
              label={control.label}
              locked={Boolean(control.locked)}
              onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
            />
          ) : null}
          <span className="dw-insp-label">{control.label}</span>
          <ProvenanceChip
            provenance={control.provenance}
            targetId={targetId}
            controlId={control.id}
            onReset={onReset}
          />
        </span>
        <label className="dw-insp-color-chip" title="Choose color">
          <span className="dw-insp-color-dot" style={{ background: control.value }} />
          <span className="dw-insp-val">{control.value.toUpperCase()}</span>
          <input
            type="color"
            className="dw-insp-color-native"
            value={control.value}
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
        </label>
      </div>
      {control.tokenSwatches && control.tokenSwatches.length > 0 ? (
        <div className="dw-insp-swatches" data-testid={`inspector-token-swatches-${control.id}`}>
          {control.tokenSwatches.map((tok) => {
            const active = tok.value.toLowerCase() === currentHex;
            return (
              <button
                key={tok.ref}
                type="button"
                className={`dw-insp-swatch${active ? ' dw-insp-swatch--active' : ''}`}
                style={{ background: tok.value }}
                title={`${tok.name} · ${tok.value.toUpperCase()}`}
                aria-label={`${control.label} token ${tok.name}`}
                aria-pressed={active}
                onClick={() =>
                  onChange(
                    targetId,
                    control.id,
                    control.id.startsWith('pc.') ? tok.ref : tok.value,
                  )
                }
              />
            );
          })}
        </div>
      ) : control.swatches && control.swatches.length > 0 ? (
        <div className="dw-insp-swatches">
          {control.swatches.map((hex) => {
            const active = hex.toLowerCase() === currentHex;
            return (
              <button
                key={hex}
                type="button"
                className={`dw-insp-swatch${active ? ' dw-insp-swatch--active' : ''}`}
                style={{ background: hex }}
                title={hex.toUpperCase()}
                aria-label={`${control.label} ${hex}`}
                aria-pressed={active}
                onClick={() => onChange(targetId, control.id, hex)}
              />
            );
          })}
        </div>
      ) : null}
    </div>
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
    <div
      className={`dw-insp-row dw-insp-row--inline${control.locked ? ' dw-insp-row--locked' : ''}`}
      data-testid={`inspector-control-${control.id}`}
    >
      <span className="dw-insp-label-wrap">
        {control.lockable && onToggleLock ? (
          <LockButton
            controlId={control.id}
            label={control.label}
            locked={Boolean(control.locked)}
            onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
          />
        ) : null}
        <span className="dw-insp-label">{control.label}</span>
        <ProvenanceChip
          provenance={control.provenance}
          targetId={targetId}
          controlId={control.id}
          onReset={onReset}
        />
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={control.value}
        className={`dw-insp-switch${control.value ? ' dw-insp-switch--on' : ''}`}
        onClick={() => onChange(targetId, control.id, !control.value)}
      >
        <span className="dw-insp-switch-thumb" />
      </button>
    </div>
  );
}

function SeedControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'seed' }>;
  onChange: InspectorViewProps['onChange'];
  onToggleLock?: InspectorViewProps['onToggleLock'];
}) {
  const { targetId, control, onChange, onToggleLock } = props;
  const [draft, setDraft] = useState(control.value);

  useEffect(() => {
    setDraft(control.value);
  }, [control.value]);

  return (
    <div
      className={`dw-insp-row dw-insp-row--stack${control.locked ? ' dw-insp-row--locked' : ''}`}
      data-testid={`inspector-control-${control.id}`}
    >
      <div className="dw-insp-label-row">
        <span className="dw-insp-label-wrap">
          {control.lockable && onToggleLock ? (
            <LockButton
              controlId={control.id}
              label={control.label}
              locked={Boolean(control.locked)}
              onToggle={() => onToggleLock(targetId, control.id, !control.locked)}
            />
          ) : null}
          <label className="dw-insp-label" htmlFor={`dw-ctl-${control.id}`}>
            {control.label}
          </label>
        </span>
      </div>
      <div className="dw-insp-seed-row">
        <input
          id={`dw-ctl-${control.id}`}
          type="text"
          className="dw-insp-text dw-insp-text--mono"
          value={draft}
          data-testid={`inspector-seed-${control.id}`}
          onChange={(e) => {
            const next = e.target.value;
            setDraft(next);
            if (next.trim()) onChange(targetId, control.id, next);
          }}
        />
        <button
          type="button"
          className="dw-insp-reroll-btn"
          title="Re-roll seed"
          aria-label="Re-roll seed"
          data-testid={`inspector-reroll-${control.id}`}
          onClick={() => onChange(targetId, control.id, '__reroll__')}
        >
          ↻
        </button>
      </div>
    </div>
  );
}

function TextControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'text' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const [draft, setDraft] = useState(control.value);

  useEffect(() => {
    setDraft(control.value);
  }, [control.value]);

  return (
    <div className="dw-insp-row dw-insp-row--stack" data-testid={`inspector-control-${control.id}`}>
      <div className="dw-insp-label-row">
        <span className="dw-insp-label-wrap">
          <label className="dw-insp-label" htmlFor={`dw-ctl-${control.id}`}>
            {control.label}
          </label>
          <ProvenanceChip
            provenance={control.provenance}
            targetId={targetId}
            controlId={control.id}
            onReset={onReset}
          />
        </span>
      </div>
      <input
        id={`dw-ctl-${control.id}`}
        type="text"
        className="dw-insp-text"
        value={draft}
        placeholder={control.placeholder}
        data-testid={`inspector-text-${control.id}`}
        onChange={(e) => {
          const next = e.target.value;
          setDraft(next);
          onChange(targetId, control.id, next);
        }}
      />
    </div>
  );
}

function PillsControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'pills' }>;
  onChange: InspectorViewProps['onChange'];
}) {
  const { targetId, control, onChange } = props;
  return (
    <div className="dw-insp-row dw-insp-row--stack" data-testid={`inspector-control-${control.id}`}>
      <span className="dw-insp-label">{control.label}</span>
      <div className="dw-insp-pills" role="group" aria-label={control.label}>
        {control.options.map((opt) => {
          const active = opt.value === control.value;
          return (
            <button
              key={opt.value}
              type="button"
              className={`dw-insp-pill${active ? ' dw-insp-pill--active' : ''}`}
              aria-pressed={active}
              data-testid={`inspector-pill-${control.id}-${opt.value}`}
              onClick={() => onChange(targetId, control.id, opt.value)}
            >
              {opt.label}
            </button>
          );
        })}
      </div>
    </div>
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
    <div className="dw-insp-row dw-insp-row--stack" data-testid={`inspector-control-${control.id}`}>
      <div className="dw-insp-label-row">
        <span className="dw-insp-label">{control.label}</span>
        <button
          type="button"
          className="dw-insp-upload-btn"
          data-testid={`inspector-upload-${control.id}`}
          onClick={() => fileRef.current?.click()}
        >
          Upload…
        </button>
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
      </div>
      {control.samples && control.samples.length > 0 ? (
        <div className="dw-insp-pills" role="group" aria-label="Demo samples">
          {control.samples.map((s) => {
            const active = control.value === s.id;
            return (
              <button
                key={s.id}
                type="button"
                className={`dw-insp-pill${active ? ' dw-insp-pill--active' : ''}`}
                aria-pressed={active}
                data-testid={`inspector-sample-${s.id}`}
                onClick={() => onChange(targetId, control.id, `sample:${s.id}`)}
              >
                {s.label}
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

function ActionControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'action' }>;
  onChange: InspectorViewProps['onChange'];
}) {
  const { targetId, control, onChange } = props;
  return (
    <div className="dw-insp-row" data-testid={`inspector-control-${control.id}`}>
      <button
        type="button"
        disabled={control.disabled || control.busy}
        className={`dw-wb-btn dw-insp-action-btn${control.accent ? ' dw-wb-btn--accent' : ''}${control.active ? ' dw-wb-btn--active' : ''}`}
        data-testid={`inspector-action-${control.id}`}
        onClick={() => onChange(targetId, control.id, true)}
      >
        {control.label}
      </button>
    </div>
  );
}

export function InspectorView(props: InspectorViewProps) {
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
    <div className="dw-insp" data-testid="design-inspector">
      {props.sections.map((section) => (
        <section
          key={section.id}
          className="dw-insp-section"
          data-testid={`inspector-section-${section.id}`}
        >
          <div className="dw-insp-section-title">{section.title}</div>
          <div className="dw-insp-controls">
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
          </div>
        </section>
      ))}
    </div>
  );
}
