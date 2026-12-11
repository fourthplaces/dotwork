import { createContext, useContext, useState } from 'react';
import type {
  ComputedFidelity,
  InspectorControlProvenance,
  InspectorProvenanceInactiveSummary,
  InspectorProvenanceLayerSummary,
} from '@dotwork/stage-protocol';
import { AnchoredPopover } from '../../../primitives/AnchoredPopover.tsx';

export type ProvenanceOpenRequest = {
  anchorEl: HTMLElement;
  targetId: string | null;
  controlId: string;
  label: string;
  provenance: InspectorControlProvenance;
};

export type ProvenanceInspectContextValue = {
  activeKey: string | null;
  openProvenance: (req: ProvenanceOpenRequest) => void;
};

export const ProvenanceInspectContext = createContext<ProvenanceInspectContextValue | null>(null);

export function useProvenanceInspect(): ProvenanceInspectContextValue | null {
  return useContext(ProvenanceInspectContext);
}

/**
 * Returns true when a provenance payload carries enough structured information to
 * justify opening the Provenance Popover on label click.
 */
export function hasInspectableProvenance(
  provenance?: InspectorControlProvenance | null,
): boolean {
  if (!provenance) return false;
  if (provenance.layers && provenance.layers.length > 0) return true;
  if (provenance.inactive && provenance.inactive.length > 0) return true;
  if (provenance.clamped || provenance.ineffective) return true;
  if (provenance.renderedValue) return true;
  if (provenance.kind !== 'default' && Boolean(provenance.label)) return true;
  return false;
}

function formatFidelityBadge(fidelity?: ComputedFidelity | 'authored'): {
  label: string;
  tone: 'live' | 'baseline' | 'authored';
} | null {
  switch (fidelity) {
    case 'live-dom':
      return { label: 'Live · DOM', tone: 'live' };
    case 'live-simulator':
      return { label: 'Live · Sim', tone: 'live' };
    case 'live-device':
      return { label: 'Live · Device', tone: 'live' };
    case 'live-gpu':
      return { label: 'Live · GPU', tone: 'live' };
    case 'baseline':
      return { label: 'Baseline', tone: 'baseline' };
    case 'authored':
      return { label: 'Authored', tone: 'authored' };
    default:
      return null;
  }
}

function originDotColor(kind: InspectorProvenanceLayerSummary['originKind']): string {
  switch (kind) {
    case 'override':
    case 'runtimeHostOverride':
    case 'variantStyle':
    case 'runtimeAnimated':
    case 'mixin':
    case 'inheritedComponentStyle':
      return 'var(--dw-prop, #c2ade0)';
    case 'ancestorInherited':
    case 'slotAmbient':
      return 'var(--dw-accent, #85aed1)';
    case 'baseStyle':
      return 'var(--dw-inkPrimary, var(--dw-ink, #eef2f6))';
    case 'platformDefault':
    default:
      return 'var(--dw-inkMuted, var(--dw-muted, #84909e))';
  }
}

function looksLikeColor(value: string): boolean {
  const trimmed = value.trim();
  if (/^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(trimmed)) return true;
  if (/^(rgba?|hsla?|oklch|oklab|color)\(/i.test(trimmed)) return true;
  return false;
}

/**
 * Whisper-quiet inline micro-cues placed beside an inspector label when a property has
 * hidden/dormant assignments (`+N`), a clamped/ineffective warning, or an additive Wrap modifier.
 */
export function ProvenanceIndicators(props: {
  provenance?: InspectorControlProvenance | null;
}) {
  const { provenance } = props;
  if (!provenance) return null;

  const inactiveCount = provenance.inactive?.length ?? 0;
  const hasWarning = Boolean(provenance.clamped || provenance.ineffective);
  const activeLayer =
    provenance.layers && provenance.layers.length > 0
      ? provenance.layers[provenance.layers.length - 1]
      : null;
  const isWrap = activeLayer?.layerMode === 'wrap';

  if (inactiveCount === 0 && !hasWarning && !isWrap) return null;

  const warningTitle = provenance.clamped
    ? `Clamped to ${provenance.clamped.rendered} by ${provenance.clamped.byProp}`
    : provenance.ineffective?.message;

  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 3,
        marginLeft: 4,
        verticalAlign: 'middle',
        flexShrink: 0,
      }}
    >
      {hasWarning ? (
        <span
          title={warningTitle}
          data-testid={`provenance-warn-${provenance.propKey ?? 'prop'}`}
          style={{
            display: 'inline-block',
            width: 5,
            height: 5,
            borderRadius: '50%',
            background: 'var(--dw-warn, #d8b577)',
            boxShadow: '0 0 0 1.5px var(--dw-warnSoft, rgba(216, 181, 119, 0.24))',
          }}
        />
      ) : null}
      {isWrap ? (
        <span
          title="Stacked additive wrapper modifier"
          style={{
            fontSize: 'var(--dw-textMicro, 11px)',
            lineHeight: '12px',
            padding: '0 3px',
            borderRadius: 3,
            fontFamily: 'var(--dw-fontMono, ui-monospace, SFMono-Regular, monospace)',
            background: 'var(--dw-propSoft, rgba(194, 173, 224, 0.14))',
            color: 'var(--dw-prop, #c2ade0)',
            letterSpacing: '0.01em',
          }}
        >
          wrap
        </span>
      ) : null}
      {inactiveCount > 0 ? (
        <span
          title={`Also set in ${inactiveCount} inactive state${inactiveCount === 1 ? '' : 's'} — click label to inspect`}
          data-testid={`provenance-inactive-count-${provenance.propKey ?? 'prop'}`}
          style={{
            fontSize: 'var(--dw-textMicro, 11px)',
            lineHeight: '13px',
            padding: '0 4px',
            borderRadius: 999,
            fontFamily: 'ui-monospace, SFMono-Regular, monospace',
            background: 'var(--dw-chip-bg, rgba(255, 255, 255, 0.08))',
            color: 'var(--dw-muted, rgba(255, 255, 255, 0.58))',
            fontWeight: 500,
          }}
        >
          +{inactiveCount}
        </span>
      ) : null}
    </span>
  );
}

export type ProvenanceStackBodyProps = {
  label: string;
  provenance: InspectorControlProvenance;
  /** Compact mode embeds seamlessly inside `PcPropertiesPanel` expanded declaration rows. */
  compact?: boolean;
  onReset?: () => void;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
};

/**
 * Full provenance cascade & dormant-state breakdown.
 * Reusable in both the floating `ProvenancePopover` and inline `PcPropertiesPanel` origin cards.
 */
export function ProvenanceStackBody(props: ProvenanceStackBodyProps) {
  const { label, provenance, compact = false, onReset, onActivateVariant, onJumpToSource } = props;
  const [hoverReset, setHoverReset] = useState(false);

  const layers = provenance.layers ?? [];
  // Display highest-precedence (active winner) at the top, down to Platform Baseline at bottom.
  const orderedLayers = [...layers].reverse();
  const inactive = provenance.inactive ?? [];
  const fidelityBadge = formatFidelityBadge(provenance.fidelity);
  const canReset = Boolean(provenance.resettable && onReset);
  const activeLayer = orderedLayers.find((l) => l.status === 'active') ?? orderedLayers[0] ?? null;

  // Identify the fallback layer that becomes active if the top winning layer is reset.
  const fallbackIndex = canReset && orderedLayers.length >= 2 ? 1 : -1;

  const showRenderedRow =
    Boolean(provenance.renderedValue) &&
    provenance.renderedValue !== activeLayer?.value;

  return (
    <div
      data-testid={`provenance-stack-${provenance.propKey ?? label}`}
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: compact ? 6 : 8,
        fontSize: 'var(--dw-textSmall, 12px)',
        color: 'var(--dw-ink, var(--dw-prose, #e4e4e7))',
      }}
    >
      {/* Header metadata bar (rendered value + fidelity pill) */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 6,
        }}
      >
        <span
          style={{
            fontFamily: 'ui-monospace, SFMono-Regular, monospace',
            fontSize: 'var(--dw-textSmall, 12px)',
            fontWeight: 600,
            color: 'var(--dw-ink, var(--dw-prose, #f4f4f5))',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {provenance.propKey ?? label}
        </span>
        {fidelityBadge ? (
          <span
            data-testid="provenance-fidelity-badge"
            style={{
              fontSize: 'var(--dw-textMicro, 11px)',
              lineHeight: '15px',
              padding: '0 5px',
              borderRadius: 999,
              fontWeight: 550,
              letterSpacing: '0.01em',
              flexShrink: 0,
              background:
                fidelityBadge.tone === 'live'
                  ? 'var(--dw-liveSoft, rgba(110, 196, 156, 0.14))'
                  : fidelityBadge.tone === 'baseline'
                    ? 'var(--dw-bgWell, rgba(255, 255, 255, 0.045))'
                    : 'var(--dw-accentSoft, rgba(133, 174, 209, 0.14))',
              color:
                fidelityBadge.tone === 'live'
                  ? 'var(--dw-live, #6ec49c)'
                  : fidelityBadge.tone === 'baseline'
                    ? 'var(--dw-inkMuted, var(--dw-muted))'
                    : 'var(--dw-accent, #85aed1)',
              border:
                fidelityBadge.tone === 'live'
                  ? '1px solid var(--dw-liveSoft, rgba(110, 196, 156, 0.28))'
                  : '1px solid transparent',
            }}
          >
            {fidelityBadge.label}
          </span>
        ) : null}
      </div>

      {/* Computed / Rendered readout when distinct from authored value */}
      {showRenderedRow ? (
        <div
          data-testid="provenance-rendered-row"
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            padding: '4px 7px',
            borderRadius: 6,
            background: 'var(--dw-surface-2, rgba(255, 255, 255, 0.04))',
            border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
            fontSize: 'var(--dw-textMicro, 11px)',
          }}
        >
          <span style={{ color: 'var(--dw-muted, rgba(255, 255, 255, 0.56))' }}>Rendered</span>
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              fontFamily: 'ui-monospace, SFMono-Regular, monospace',
              fontWeight: 550,
            }}
          >
            {provenance.renderedValue && looksLikeColor(provenance.renderedValue) ? (
              <span
                style={{
                  width: 9,
                  height: 9,
                  borderRadius: 2,
                  background: provenance.renderedValue,
                  border: '1px solid rgba(255, 255, 255, 0.22)',
                  flexShrink: 0,
                }}
              />
            ) : null}
            {provenance.renderedValue}
          </span>
        </div>
      ) : null}

      {/* Clamped constraint notice */}
      {provenance.clamped ? (
        <div
          data-testid="provenance-clamped-notice"
          style={{
            padding: '5px 7px',
            borderRadius: 6,
            background: 'var(--dw-warnSoft, rgba(216, 181, 119, 0.14))',
            border: '1px solid var(--dw-warnBorder, rgba(216, 181, 119, 0.34))',
            color: 'var(--dw-warn, #d8b577)',
            fontSize: 'var(--dw-textMicro, 11px)',
            lineHeight: 1.4,
          }}
        >
          Clamped to{' '}
          <strong style={{ fontFamily: 'ui-monospace, monospace' }}>
            {provenance.clamped.rendered}
          </strong>{' '}
          by{' '}
          <code style={{ fontFamily: 'ui-monospace, monospace' }}>{provenance.clamped.byProp}</code>{' '}
          <span style={{ opacity: 0.78 }}>(authored {provenance.clamped.authored})</span>
        </div>
      ) : null}

      {/* Ineffective layout no-op notice */}
      {provenance.ineffective ? (
        <div
          data-testid="provenance-ineffective-notice"
          style={{
            padding: '5px 7px',
            borderRadius: 6,
            background: 'var(--dw-warnSoft, rgba(216, 181, 119, 0.14))',
            border: '1px solid var(--dw-warnBorder, rgba(216, 181, 119, 0.34))',
            color: 'var(--dw-warn, #d8b577)',
            fontSize: 'var(--dw-textMicro, 11px)',
            lineHeight: 1.4,
            display: 'flex',
            flexDirection: 'column',
            gap: 2,
          }}
        >
          <span>{provenance.ineffective.message}</span>
          {provenance.ineffective.suggestedFix ? (
            <span style={{ opacity: 0.8, fontSize: 'var(--dw-textMicro, 11px)' }}>
              Fix: {provenance.ineffective.suggestedFix}
            </span>
          ) : null}
        </div>
      ) : null}

      {/* Ordered cascade & override provenance stack */}
      {orderedLayers.length > 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {orderedLayers.map((layer, idx) => {
            const isTopWinner = idx === 0 && layer.status === 'active';
            const isShadowed = layer.status === 'shadowed';
            const isWillRemove = hoverReset && isTopWinner;
            const isFallbackNext = hoverReset && idx === fallbackIndex;
            const dotColor = originDotColor(layer.originKind);
            const showSwatch = looksLikeColor(layer.value);

            return (
              <div
                key={`${idx}:${layer.originKind}:${layer.originLabel}:${layer.value}`}
                data-testid={`provenance-layer-${idx}`}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 2,
                  padding: '5px 7px',
                  borderRadius: 6,
                  border: isFallbackNext
                    ? '1px solid rgba(59, 130, 246, 0.6)'
                    : isTopWinner && !isWillRemove
                      ? '1px solid var(--dw-border-strong, rgba(255, 255, 255, 0.14))'
                      : '1px solid var(--dw-border, rgba(255, 255, 255, 0.06))',
                  background: isFallbackNext
                    ? 'rgba(59, 130, 246, 0.1)'
                    : isTopWinner && !isWillRemove
                      ? 'var(--dw-surface-2, rgba(255, 255, 255, 0.05))'
                      : 'transparent',
                  opacity: isWillRemove ? 0.45 : isShadowed && !isFallbackNext ? 0.64 : 1,
                  transition: 'opacity 120ms ease, border-color 120ms ease, background 120ms ease',
                }}
              >
                {/* Origin path + file basename */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    minWidth: 0,
                  }}
                >
                  <span
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: '50%',
                      background: dotColor,
                      flexShrink: 0,
                    }}
                  />
                  <span
                    title={layer.originLabel}
                    style={{
                      flex: 1,
                      minWidth: 0,
                      fontSize: 'var(--dw-textMicro, 11px)',
                      fontWeight: isTopWinner ? 580 : 480,
                      color: isTopWinner
                        ? 'var(--dw-ink, var(--dw-prose, #f4f4f5))'
                        : 'var(--dw-muted, rgba(255, 255, 255, 0.7))',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {layer.originLabel}
                  </span>
                  {layer.sourceFile ? (
                    layer.sourcePath && onJumpToSource ? (
                      <button
                        type="button"
                        data-testid={`provenance-jump-${idx}`}
                        title={`Open ${layer.sourcePath}${layer.sourceComponent ? ` (${layer.sourceComponent})` : ''}`}
                        onClick={() => onJumpToSource(layer.sourcePath!, layer.sourceComponent ?? null)}
                        style={{
                          fontSize: 'var(--dw-textMicro, 11px)',
                          color: 'var(--dw-accent, #60a5fa)',
                          fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                          flexShrink: 0,
                          maxWidth: 108,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                          background: 'transparent',
                          border: 'none',
                          padding: '0 2px',
                          cursor: 'pointer',
                          textDecoration: 'none',
                        }}
                      >
                        {layer.sourceFile} ↗
                      </button>
                    ) : (
                      <span
                        title={layer.sourcePath ?? layer.sourceFile}
                        style={{
                          fontSize: 'var(--dw-textMicro, 11px)',
                          color: 'var(--dw-muted, rgba(255, 255, 255, 0.44))',
                          fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                          flexShrink: 0,
                          maxWidth: 92,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {layer.sourceFile}
                      </span>
                    )
                  ) : null}
                </div>

                {/* Value + status/token/mode pills */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: 5,
                    paddingLeft: 12,
                  }}
                >
                  {showSwatch ? (
                    <span
                      style={{
                        width: 9,
                        height: 9,
                        borderRadius: 2,
                        background: layer.value,
                        border: '1px solid rgba(255, 255, 255, 0.22)',
                        flexShrink: 0,
                      }}
                    />
                  ) : null}
                  <span
                    style={{
                      fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                      fontSize: 'var(--dw-textSmall, 12px)',
                      textDecoration: isShadowed || isWillRemove ? 'line-through' : 'none',
                      color: isTopWinner
                        ? 'var(--dw-ink, var(--dw-prose, #fafafa))'
                        : 'var(--dw-prose, rgba(255, 255, 255, 0.78))',
                      wordBreak: 'break-word',
                    }}
                  >
                    {layer.value}
                  </span>
                  {layer.tokenRef ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        background: 'rgba(168, 85, 247, 0.14)',
                        color: '#d8b4fe',
                      }}
                    >
                      {layer.tokenRef}
                      {layer.tokenMode ? ` · ${layer.tokenMode}` : ''}
                    </span>
                  ) : null}
                  {layer.important ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        background: 'rgba(244, 63, 94, 0.16)',
                        color: '#fda4af',
                      }}
                    >
                      !important
                    </span>
                  ) : null}
                  {layer.layerMode === 'wrap' ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        background: 'rgba(168, 85, 247, 0.16)',
                        color: '#c084fc',
                      }}
                    >
                      wrap
                    </span>
                  ) : null}
                  {layer.status === 'partiallyShadowed' ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        background: 'rgba(245, 158, 11, 0.14)',
                        color: '#fcd34d',
                      }}
                    >
                      partial
                    </span>
                  ) : null}
                  {layer.status === 'bridgedInherit' ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        background: 'rgba(20, 184, 166, 0.14)',
                        color: '#5eead4',
                      }}
                    >
                      inherit
                    </span>
                  ) : null}
                  {isFallbackNext ? (
                    <span
                      style={{
                        fontSize: 'var(--dw-textMicro, 11px)',
                        lineHeight: '14px',
                        padding: '0 4px',
                        borderRadius: 4,
                        background: 'rgba(59, 130, 246, 0.2)',
                        color: '#93c5fd',
                        fontWeight: 580,
                      }}
                    >
                      next active
                    </span>
                  ) : null}
                </div>

                {/* Shadowed reason or Variant-flip causality */}
                {layer.shadowedReason && (isShadowed || layer.status === 'partiallyShadowed') ? (
                  <div
                    style={{
                      paddingLeft: 12,
                      fontSize: 'var(--dw-textMicro, 11px)',
                      color: 'var(--dw-muted, rgba(255, 255, 255, 0.48))',
                    }}
                  >
                    {layer.shadowedReason}
                  </div>
                ) : null}
                {layer.causedByLabel ? (
                  <div
                    data-testid={`provenance-cause-${idx}`}
                    style={{
                      paddingLeft: 12,
                      fontSize: 'var(--dw-textMicro, 11px)',
                      color: '#fbbf24',
                      opacity: 0.9,
                    }}
                  >
                    ↳ Enabled by {layer.causedByLabel}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : provenance.label ? (
        <div
          style={{
            padding: '5px 7px',
            borderRadius: 6,
            background: 'var(--dw-surface-2, rgba(255, 255, 255, 0.04))',
            border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.07))',
            fontSize: 'var(--dw-textMicro, 11px)',
            color: 'var(--dw-muted, rgba(255, 255, 255, 0.72))',
          }}
        >
          {provenance.label}
        </div>
      ) : null}

      {/* Dormant / inactive assignments (variants, modes, select(platform), pseudo-states) */}
      {inactive.length > 0 ? (
        <div
          data-testid="provenance-inactive-section"
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 4,
            paddingTop: 4,
            borderTop: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
          }}
        >
          <span
            style={{
              fontSize: 'var(--dw-textMicro, 11px)',
              fontWeight: 600,
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              color: 'var(--dw-muted, rgba(255, 255, 255, 0.5))',
            }}
          >
            Also set in ({inactive.length})
          </span>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            {inactive.map((entry: InspectorProvenanceInactiveSummary, idx: number) => {
              const canPreview = Boolean(
                onActivateVariant && entry.variantNames && entry.variantNames.length > 0,
              );
              const showSwatch = looksLikeColor(entry.value);
              const rowContent = (
                <>
                  <span
                    style={{
                      fontSize: 'var(--dw-textMicro, 11px)',
                      color: 'var(--dw-muted, rgba(255, 255, 255, 0.65))',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {entry.conditionLabel}
                  </span>
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                      fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                      fontSize: 'var(--dw-textMicro, 11px)',
                      color: 'var(--dw-ink, var(--dw-prose, #e4e4e7))',
                      flexShrink: 0,
                      maxWidth: '56%',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {showSwatch ? (
                      <span
                        style={{
                          width: 8,
                          height: 8,
                          borderRadius: 2,
                          background: entry.value,
                          border: '1px solid rgba(255, 255, 255, 0.22)',
                          flexShrink: 0,
                        }}
                      />
                    ) : null}
                    {entry.value}
                    {canPreview ? (
                      <span
                        style={{
                          fontSize: 'var(--dw-textMicro, 11px)',
                          color: 'var(--dw-accent, #60a5fa)',
                          marginLeft: 2,
                        }}
                      >
                        ↗
                      </span>
                    ) : null}
                  </span>
                </>
              );

              if (canPreview) {
                return (
                  <button
                    key={`${idx}:${entry.conditionLabel}:${entry.value}`}
                    type="button"
                    data-testid={`provenance-inactive-btn-${idx}`}
                    title={`Preview ${entry.conditionLabel}`}
                    onClick={() => onActivateVariant?.(entry.variantNames!)}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      width: '100%',
                      padding: '4px 6px',
                      borderRadius: 5,
                      border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
                      background: 'var(--dw-surface-2, rgba(255, 255, 255, 0.03))',
                      color: 'inherit',
                      cursor: 'pointer',
                      textAlign: 'left',
                    }}
                  >
                    {rowContent}
                  </button>
                );
              }

              return (
                <div
                  key={`${idx}:${entry.conditionLabel}:${entry.value}`}
                  data-testid={`provenance-inactive-row-${idx}`}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '3px 6px',
                    borderRadius: 5,
                    background: 'rgba(255, 255, 255, 0.02)',
                    border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.05))',
                  }}
                >
                  {rowContent}
                </div>
              );
            })}
          </div>
        </div>
      ) : null}

      {/* Reset footer with hover fallback preview */}
      {canReset ? (
        <button
          type="button"
          data-testid="provenance-reset-btn"
          onMouseEnter={() => setHoverReset(true)}
          onMouseLeave={() => setHoverReset(false)}
          onClick={() => {
            setHoverReset(false);
            onReset?.();
          }}
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            width: '100%',
            padding: '5px 8px',
            marginTop: 2,
            borderRadius: 6,
            border: '1px solid var(--dw-border, rgba(255, 255, 255, 0.12))',
            background: hoverReset
              ? 'rgba(59, 130, 246, 0.14)'
              : 'var(--dw-surface-2, rgba(255, 255, 255, 0.04))',
            color: 'var(--dw-ink, var(--dw-prose, #f4f4f5))',
            fontSize: 'var(--dw-textMicro, 11px)',
            fontWeight: 540,
            cursor: 'pointer',
          }}
        >
          <span>Reset</span>
          <span
            style={{
              fontFamily: 'ui-monospace, SFMono-Regular, monospace',
              fontSize: 'var(--dw-textMicro, 11px)',
              color: 'var(--dw-muted, rgba(255, 255, 255, 0.65))',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
              maxWidth: 165,
            }}
          >
            {provenance.resetPreviewValue ? `→ ${provenance.resetPreviewValue}` : 'to default'}
          </span>
        </button>
      ) : null}
    </div>
  );
}

export type ProvenancePopoverProps = {
  open: boolean;
  anchorEl: HTMLElement | null;
  label: string;
  provenance: InspectorControlProvenance | null;
  onClose: () => void;
  onReset?: () => void;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
};

/**
 * Anchored floating popover displaying the full computed property provenance stack,
 * multi-hop override chain, inactive states, and hover-preview Reset action.
 */
export function ProvenancePopover(props: ProvenancePopoverProps) {
  const {
    open,
    anchorEl,
    label,
    provenance,
    onClose,
    onReset,
    onActivateVariant,
    onJumpToSource,
  } = props;
  if (!open || !anchorEl || !provenance) return null;

  return (
    <AnchoredPopover
      open={open}
      anchorEl={anchorEl}
      onClose={onClose}
      placement="left-of-sidebar"
      gap={10}
      ariaLabel={`Property provenance for ${provenance.propKey ?? label}`}
      testId="inspector-provenance-popover"
    >
      <div
        style={{
          width: 288,
          maxHeight: 'min(460px, 75vh)',
          overflowY: 'auto',
          padding: 10,
          borderRadius: 10,
          background: 'var(--dw-panel, var(--dw-surface, #18181b))',
          border: '1px solid var(--dw-border-strong, rgba(255, 255, 255, 0.14))',
          boxShadow: '0 14px 36px rgba(0, 0, 0, 0.42), 0 2px 8px rgba(0, 0, 0, 0.24)',
          backdropFilter: 'blur(16px)',
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            paddingBottom: 4,
            borderBottom: '1px solid var(--dw-border, rgba(255, 255, 255, 0.08))',
          }}
        >
          <span
            style={{
              fontSize: 'var(--dw-textMicro, 11px)',
              fontWeight: 600,
              textTransform: 'uppercase',
              letterSpacing: '0.05em',
              color: 'var(--dw-muted, rgba(255, 255, 255, 0.54))',
            }}
          >
            Provenance · {label}
          </span>
          <button
            type="button"
            aria-label="Close provenance popover"
            data-testid="provenance-popover-close"
            onClick={onClose}
            style={{
              width: 18,
              height: 18,
              borderRadius: 4,
              border: 'none',
              background: 'transparent',
              color: 'var(--dw-muted, rgba(255, 255, 255, 0.6))',
              cursor: 'pointer',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: 'var(--dw-textBody, 14px)',
              lineHeight: 1,
            }}
          >
            ×
          </button>
        </div>

        <ProvenanceStackBody
          label={label}
          provenance={provenance}
          onReset={onReset}
          onActivateVariant={onActivateVariant}
          onJumpToSource={
            onJumpToSource
              ? (file, component) => {
                  onJumpToSource(file, component);
                  onClose();
                }
              : undefined
          }
        />
      </div>
    </AnchoredPopover>
  );
}
