import type React from 'react';
import { KitSlider } from '../studio-ui.dotproj/pc/kit-atoms.pc.tsx';

export interface StudioSliderProps {
  id?: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  /** Optional sweet-spot range `[min, max]` in domain units. */
  sweetRange?: [number, number] | null;
  sweetTestId?: string;
  sweetTitle?: string;
  /** Optional readout element rendered on the right (omit for track-only compact mode). */
  readout?: React.ReactNode;
  ariaLabel?: string;
  title?: string;
  testId?: string;
  className?: string;
  style?: React.CSSProperties;
  onChange: (nextValue: number) => void;
  onPointerDown?: React.PointerEventHandler<HTMLInputElement>;
  onPointerUp?: React.PointerEventHandler<HTMLInputElement>;
  onPointerCancel?: React.PointerEventHandler<HTMLInputElement>;
  onKeyUp?: React.KeyboardEventHandler<HTMLInputElement>;
  onBlur?: React.FocusEventHandler<HTMLInputElement>;
}

/**
 * Canonical interactive Studio slider built 100% on Paperclip's `KitSlider`.
 * Uses a native full-hit-area transparent `<input type="range">` overlay for crisp keyboard,
 * touch, and pointer scrubbing while rendering the exact Kit accent track & thumb.
 */
export function StudioSlider(props: StudioSliderProps) {
  const {
    id,
    value,
    min = 0,
    max = 100,
    step = 1,
    disabled = false,
    sweetRange,
    sweetTestId,
    sweetTitle,
    readout = null,
    ariaLabel,
    title,
    testId,
    className,
    style,
    onChange,
    onPointerDown,
    onPointerUp,
    onPointerCancel,
    onKeyUp,
    onBlur,
  } = props;

  const span = max > min ? max - min : 1;
  const clamped = Math.max(min, Math.min(max, Number.isFinite(value) ? value : min));
  const pct = Math.max(0, Math.min(100, ((clamped - min) / span) * 100));

  let hasSweet = false;
  let sweetLeft = 0;
  let sweetWidth = 0;
  if (sweetRange && sweetRange.length === 2) {
    const lo = Math.max(0, Math.min(100, ((sweetRange[0] - min) / span) * 100));
    const hi = Math.max(lo, Math.min(100, ((sweetRange[1] - min) / span) * 100));
    if (hi > lo) {
      hasSweet = true;
      sweetLeft = lo;
      sweetWidth = Math.max(2, hi - lo);
    }
  }

  return (
    <KitSlider
      pct={Number(pct.toFixed(2))}
      sweet={hasSweet}
      sweetLeft={Number(sweetLeft.toFixed(2))}
      sweetWidth={Number(sweetWidth.toFixed(2))}
      compact={readout == null}
      sweetBand={
        hasSweet
          ? {
              'data-testid': sweetTestId,
              title: sweetTitle,
              'aria-hidden': true,
            }
          : undefined
      }
      root={{
        className,
        style: disabled ? { opacity: 0.45, pointerEvents: 'none', ...style } : style,
        title,
      }}
      input={
        <input
          id={id}
          type="range"
          min={min}
          max={max}
          step={step}
          value={clamped}
          disabled={disabled}
          aria-label={ariaLabel}
          data-testid={testId}
          onChange={(e) => onChange(Number(e.target.value))}
          onPointerDown={onPointerDown}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerCancel}
          onKeyUp={onKeyUp}
          onBlur={onBlur}
          style={{
            position: 'absolute',
            inset: 0,
            width: '100%',
            height: '100%',
            opacity: 0,
            cursor: disabled ? 'default' : 'pointer',
            margin: 0,
          }}
        />
      }
      readout={readout}
    />
  );
}
