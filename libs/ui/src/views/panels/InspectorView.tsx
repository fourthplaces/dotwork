import { memo, useCallback, useMemo, useReducer, useState } from 'react';
import type {
  InspectorControlProvenance,
  InspectorControlSpec,
  InspectorControlValue,
} from '@dotwork/stage-protocol';
import {
  InspectorEmptyState,
  InspectorInlineDiagnostic,
  InspectorMicroBtn,
  InspectorOptionalAddRow,
  InspectorPairedGrid,
  InspectorPanelRoot,
  InspectorSection,
} from '../../studio-ui.dotproj/pc/inspector-controls.pc.tsx';
import {
  ActionControlRow,
  AlignMatrixControlRow,
  ColorControlRow,
  ImageControlRow,
  PillsControlRow,
  SeedControlRow,
  SelectControlRow,
  SliderControlRow,
  TextControlRow,
  ToggleControlRow,
} from './inspector/basicControls.tsx';
import {
  AngleControlRow,
  NumberControlRow,
  QuadControlRow,
  SegmentedControlRow,
  StylePresetControlRow,
  Vec2ControlRow,
} from './inspector/compoundControls.tsx';
import {
  ProvenanceInspectContext,
  ProvenancePopover,
  hasInspectableProvenance,
  type ProvenanceOpenRequest,
} from './inspector/ProvenancePopover.tsx';
import {
  clusterControlsByRowGroup,
  slugifyTestId,
  type InspectorViewProps,
} from './inspector/shared.tsx';

export type { InspectorViewProps };


function InspectorViewInner(props: InspectorViewProps) {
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
  const [activePopover, setActivePopover] = useState<ProvenanceOpenRequest | null>(null);

  // Live-resolve the currently inspected control's provenance from `props.sections` so
  // clicking a variant chip or Reset inside the popover updates the stack immediately.
  const livePopover: {
    anchorEl: HTMLElement;
    targetId: string | null;
    controlId: string;
    label: string;
    provenance: InspectorControlProvenance;
  } | null = (() => {
    if (!activePopover) return null;
    for (const sec of props.sections) {
      const secTarget = sec.targetId ?? null;
      if (secTarget !== activePopover.targetId) continue;
      for (const ctl of sec.controls) {
        if (ctl.id === activePopover.controlId) {
          const prov = 'provenance' in ctl ? ctl.provenance : undefined;
          if (prov && hasInspectableProvenance(prov)) {
            return {
              anchorEl: activePopover.anchorEl,
              targetId: activePopover.targetId,
              controlId: activePopover.controlId,
              label: ctl.label,
              provenance: prov,
            };
          }
          return null;
        }
      }
    }
    return null;
  })();

  const activePopoverKey = livePopover
    ? `${livePopover.targetId ?? 'scene'}:${livePopover.controlId}`
    : null;

  const openProvenance = useCallback((req: ProvenanceOpenRequest) => {
    const nextKey = `${req.targetId ?? 'scene'}:${req.controlId}`;
    setActivePopover((prev) => {
      if (prev && `${prev.targetId ?? 'scene'}:${prev.controlId}` === nextKey) {
        return null;
      }
      return req;
    });
  }, []);

  const provenanceCtxValue = useMemo(
    () => ({
      activeKey: activePopoverKey,
      openProvenance,
    }),
    [activePopoverKey, openProvenance],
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
        <span style={{ fontSize: 'var(--dw-textSmall, 12px)', opacity: 0.72, maxWidth: 200, lineHeight: 1.45 }}>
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
    <ProvenanceInspectContext.Provider value={provenanceCtxValue}>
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
                      fontSize: 'var(--dw-textCaption, 13px)',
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
                      fontSize: 'var(--dw-textSmall, 12px)',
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
      <ProvenancePopover
        open={Boolean(livePopover)}
        anchorEl={livePopover?.anchorEl ?? null}
        label={livePopover?.label ?? ''}
        provenance={livePopover?.provenance ?? null}
        onClose={() => setActivePopover(null)}
        onReset={
          livePopover && props.onReset
            ? () => {
                props.onReset?.(livePopover.targetId, livePopover.controlId);
              }
            : undefined
        }
        onActivateVariant={props.onActivateVariant}
        onJumpToSource={props.onJumpToSource}
      />
    </ProvenanceInspectContext.Provider>
  );
}

export const InspectorView = memo(InspectorViewInner);
