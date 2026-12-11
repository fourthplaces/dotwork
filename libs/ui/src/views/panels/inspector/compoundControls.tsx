import { useReducer, useRef, useState } from 'react';
import type {
  InspectorControlSpec,
  InspectorControlValue,
  InspectorQuadValue,
  InspectorTokenSwatch,
} from '@dotwork/stage-protocol';
import {
  IconAlignCenter,
  IconAlignJustify,
  IconAlignLeft,
  IconAlignRight,
  IconCheck,
  IconClose,
  IconSearch,
} from '../../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  InspectorAngleField,
  InspectorInlineDiagnostic,
  InspectorLinkToggle,
  InspectorMicroBtn,
  InspectorPairedGrid,
  InspectorRow,
  InspectorRowHeader,
  InspectorSegmented,
  InspectorSegmentedOption,
  InspectorTextInput,
  InspectorValue,
} from '../../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  LockButton,
  ProvenanceLabel,
  ScrubNumberInput,
  clampOptional,
  mapLabelOrigin,
  parseNumericWithUnit,
  roundToPrecision,
  type InspectorViewProps,
} from './shared.tsx';

export function NumberControlRow(props: {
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
              <ProvenanceLabel
                provenance={prov}
                targetId={targetId}
                controlId={control.id}
                label={control.label}
                onReset={onReset}
              />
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
        provenance={compact ? prov : undefined}
        targetId={targetId}
        label={control.label}
        onReset={onReset}
        coalesceKey={`num:${control.id}`}
        onCommit={(next, ck) => onChange(targetId, control.id, next, ck)}
        onDragStateChange={(dragging) => onControlDragStateChange?.(control.id, dragging)}
      />
    </InspectorRow>
  );
}

export function SegmentedControlRow(props: {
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
            <ProvenanceLabel
              provenance={prov}
              targetId={targetId}
              controlId={control.id}
              label={control.label}
              onReset={onReset}
            />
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
          const isTextAlign = /text[-_]?align/i.test(control.id) || /text[-_]?align/i.test(control.label);
          const alignIcon = isTextAlign
            ? opt.value === 'left' || opt.value === 'start'
              ? <IconAlignLeft size="xs" />
              : opt.value === 'center'
                ? <IconAlignCenter size="xs" />
                : opt.value === 'right' || opt.value === 'end'
                  ? <IconAlignRight size="xs" />
                  : opt.value === 'justify'
                    ? <IconAlignJustify size="xs" />
                    : null
            : null;
          return (
            <InspectorSegmentedOption
              key={opt.value}
              active={isActive}
              root={{
                role: 'radio',
                'aria-checked': isActive,
                'aria-label': opt.title ?? opt.label,
                title: opt.title ?? opt.label,
                'data-testid': `inspector-segmented-${control.id}-${opt.value}`,
                onClick: () => onChange(targetId, control.id, opt.value),
              }}
            >
              {alignIcon ?? opt.label}
            </InspectorSegmentedOption>
          );
        })}
      </InspectorSegmented>
    </InspectorRow>
  );
}

export function Vec2ControlRow(props: {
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
            <ProvenanceLabel
              provenance={prov}
              targetId={targetId}
              controlId={control.id}
              label={control.label}
              onReset={onReset}
            />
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

export function QuadControlRow(props: {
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
            <ProvenanceLabel
              provenance={prov}
              targetId={targetId}
              controlId={control.id}
              label={control.label}
              onReset={onReset}
            />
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

export function AngleControlRow(props: {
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
            <ProvenanceLabel
              provenance={prov}
              targetId={targetId}
              controlId={control.id}
              label={control.label}
              onReset={onReset}
            />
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

export function StylePresetControlRow(props: {
  targetId: string | null;
  control: Extract<InspectorControlSpec, { kind: 'stylePreset' }>;
  onChange: InspectorViewProps['onChange'];
  onReset?: InspectorViewProps['onReset'];
}) {
  const { targetId, control, onChange, onReset } = props;
  const [open, setOpen] = useState(false);
  const [styleFilter, setStyleFilter] = useState('');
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
        <ProvenanceLabel
          provenance={control.provenance}
          targetId={targetId}
          controlId={control.id}
          label={control.label}
          onReset={onReset}
          baseTitle={control.label}
        />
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
              fontSize: 'var(--dw-textSmall, 12px)',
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
                fontSize: 'var(--dw-textMicro, 11px)',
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
                fontSize: 'var(--dw-textCaption, 13px)',
                lineHeight: 1,
                flexShrink: 0,
              }}
            >
              <IconClose size="xs" />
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
            {control.presets.length >= 4 ? (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  height: 24,
                  padding: '0 7px',
                  borderRadius: 6,
                  background: 'var(--dw-bg-well, rgba(255,255,255,0.045))',
                  border: '1px solid var(--dw-border-hairline, rgba(255,255,255,0.075))',
                }}
              >
                <IconSearch size="xs" />
                <input
                  type="text"
                  value={styleFilter}
                  placeholder="Filter styles…"
                  aria-label="Filter styles"
                  data-testid={`inspector-style-filter-${control.id}`}
                  onChange={(e) => setStyleFilter(e.target.value)}
                  style={{
                    flex: 1,
                    minWidth: 0,
                    border: 'none',
                    outline: 'none',
                    background: 'transparent',
                    color: 'var(--dw-ink-primary, var(--dw-ink))',
                    fontSize: 'var(--dw-textSmall, 12px)',
                  }}
                />
              </div>
            ) : null}
            {control.presets.length > 0 ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 2, maxHeight: 196, overflowY: 'auto' }}>
                {control.presets
                  .filter((preset) => {
                    const q = styleFilter.trim().toLowerCase();
                    if (!q) return true;
                    return (
                      preset.label.toLowerCase().includes(q) ||
                      preset.value.toLowerCase().includes(q) ||
                      (preset.summary ?? '').toLowerCase().includes(q)
                    );
                  })
                  .map((preset) => {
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
                            fontSize: 'var(--dw-textSmall, 12px)',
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
                              fontSize: 'var(--dw-textMicro, 11px)',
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
                        <span style={{ color: 'var(--dw-accent, #85aed1)', flexShrink: 0, display: 'inline-flex' }}>
                          <IconCheck size="xs" />
                        </span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            ) : (
              <div
                style={{
                  fontSize: 'var(--dw-textMicro, 11px)',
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
                      fontSize: 'var(--dw-textSmall, 12px)',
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
                      fontSize: 'var(--dw-textSmall, 12px)',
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
                    style={{ fontSize: 'var(--dw-textMicro, 11px)', color: 'var(--dw-dangerInk, #fca5a5)', paddingLeft: 2 }}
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
