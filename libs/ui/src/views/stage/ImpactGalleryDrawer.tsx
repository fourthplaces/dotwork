export type ImpactGraftStrategy =
  | { kind: 'detach'; preserveHeadProps: boolean }
  | { kind: 'fork'; componentName?: string }
  | { kind: 'upstream'; includeSharedTokens: boolean };

export interface ImpactGalleryCardItem {
  targetId?: string;
  changeKind?: 'modified' | 'added' | 'removed';
  file: string;
  componentName: string;
  hopDepth: number;
  affectedInstanceIds: string[];
  reasons: string[];
  visuallyChanged: boolean;
  diffSummary?: string | null;
  beforeImageUrl: string | null;
  afterImageUrl: string | null;
}

export interface ImpactGateBanner {
  status: 'autoPass' | 'requireReview';
  summary?: string;
  surpriseReason?: string;
  affectedComponents: number;
  maxHopDepth?: number;
  touchedSharedTokens?: string[];
  recommendedResolutions?: string[];
}

export interface ImpactGalleryDrawerProps {
  open: boolean;
  beatLabel: string;
  compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
  changedPaths: string[];
  affectedComponentCount: number;
  elementScopeLabel?: string | null;
  strategy: ImpactGraftStrategy;
  onChangeStrategy?: (strategy: ImpactGraftStrategy) => void;
  gateVerdict?: ImpactGateBanner | null;
  cards: ImpactGalleryCardItem[];
  lockedConflicts: string[];
  compositionConflicts: Array<{ path: string; reason: string }>;
  missingDependencyPaths: string[];
  diagnostics: Array<{ message: string; file?: string }>;
  preparing: boolean;
  applying: boolean;
  error?: string | null;
  onCommit: (allowWarnings?: boolean) => void;
  onCancel: () => void;
  onSelectCard?: (card: ImpactGalleryCardItem) => void;
}

function strategyKey(s: ImpactGraftStrategy): string {
  if (s.kind === 'detach') return 'detach';
  if (s.kind === 'fork') return 'fork';
  return s.includeSharedTokens ? 'upstream-tokens' : 'upstream';
}

const STRATEGY_OPTIONS: ReadonlyArray<{
  key: string;
  label: string;
  hint: string;
  value: ImpactGraftStrategy;
}> = [
  {
    key: 'detach',
    label: 'Detach',
    hint: 'Isolate changes onto this instance only (zero blast radius)',
    value: { kind: 'detach', preserveHeadProps: true },
  },
  {
    key: 'fork',
    label: 'Fork Component',
    hint: 'Create a sibling variant component and swap only this instance',
    value: { kind: 'fork' },
  },
  {
    key: 'upstream',
    label: 'Upstream',
    hint: 'Update the shared component definition for all callers',
    value: { kind: 'upstream', includeSharedTokens: false },
  },
  {
    key: 'upstream-tokens',
    label: 'Upstream + Tokens',
    hint: 'Update the shared component and its referenced design tokens',
    value: { kind: 'upstream', includeSharedTokens: true },
  },
];

/**
 * Isolated Blast-Radius Impact Gallery & Two-Phase Commit review drawer.
 * Strictly zero-clock, target-agnostic presentation component (`<img>` previews work identically
 * for HTML SVG snapshots, Skin/Brushwork/Custom frames, and SwiftUI/Compose captures).
 */
export function ImpactGalleryDrawer(props: ImpactGalleryDrawerProps) {
  if (!props.open) return null;

  const isHardBlocked =
    props.compatibility === 'blockedByLock' || props.compatibility === 'hasConflicts';
  const hasSoftWarnings =
    props.compatibility === 'needsDependencies' || props.compatibility === 'hasDiagnostics';
  const activeStratKey = strategyKey(props.strategy);

  const compatLabel: Record<ImpactGalleryDrawerProps['compatibility'], string> = {
    clean: 'Clean',
    needsDependencies: 'Needs Dependencies',
    blockedByLock: 'Blocked by Lock',
    hasConflicts: 'Symbol Conflicts',
    hasDiagnostics: 'Validation Warnings',
  };

  return (
    <div
      className="dw-impact-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Prepare history commit"
      data-testid="impact-gallery-drawer"
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div className="dw-impact-drawer">
        <div className="dw-impact-head">
          <div className="dw-impact-title-group">
            <h3 className="dw-impact-title">
              {props.elementScopeLabel
                ? `Prepare Commit · ${props.elementScopeLabel}`
                : `Prepare Commit · ${props.beatLabel}`}
            </h3>
            <div className="dw-impact-subtitle">
              <span>
                {props.changedPaths.length} {props.changedPaths.length === 1 ? 'file' : 'files'}
              </span>
              <span>·</span>
              <span>
                {props.affectedComponentCount}{' '}
                {props.affectedComponentCount === 1 ? 'component' : 'components'} in blast radius
              </span>
            </div>
          </div>
          <div className="dw-impact-head-right">
            <span
              className={`dw-impact-status dw-impact-status--${props.compatibility}`}
              data-testid="impact-compat-badge"
            >
              {compatLabel[props.compatibility]}
            </span>
            <button
              type="button"
              className="dw-impact-close"
              aria-label="Close prepare commit drawer"
              onClick={props.onCancel}
            >
              ×
            </button>
          </div>
        </div>

        {props.elementScopeLabel && props.onChangeStrategy ? (
          <div className="dw-impact-strategy-bar" role="radiogroup" aria-label="Graft strategy">
            {STRATEGY_OPTIONS.map((opt) => {
              const selected = activeStratKey === opt.key;
              return (
                <button
                  key={opt.key}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  disabled={props.preparing || props.applying}
                  title={opt.hint}
                  data-testid={`impact-strategy-${opt.key}`}
                  className={`dw-impact-strategy-btn${selected ? ' dw-impact-strategy-btn--active' : ''}`}
                  onClick={() => props.onChangeStrategy?.(opt.value)}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        ) : null}

        {props.gateVerdict?.status === 'requireReview' ? (
          <div className="dw-impact-gate-banner" data-testid="impact-gate-banner">
            <strong>Refactor Radar:</strong>{' '}
            {props.gateVerdict.surpriseReason || 'This edit reaches beyond the local scope.'}
            {props.gateVerdict.touchedSharedTokens &&
            props.gateVerdict.touchedSharedTokens.length > 0 ? (
              <span className="dw-impact-gate-meta">
                {' '}
                Shared tokens: {props.gateVerdict.touchedSharedTokens.join(', ')}
              </span>
            ) : null}
          </div>
        ) : null}

        {props.error ? (
          <div className="dw-impact-alert dw-impact-alert--error" role="alert">
            {props.error}
          </div>
        ) : null}

        {props.lockedConflicts.length > 0 ? (
          <div className="dw-impact-alert dw-impact-alert--error">
            Active FieldLock(s) prevent modifying: {props.lockedConflicts.join(', ')}
          </div>
        ) : null}

        {props.compositionConflicts.length > 0 ? (
          <div className="dw-impact-alert dw-impact-alert--error">
            {props.compositionConflicts.map((c, idx) => (
              <div key={`${c.path}-${idx}`}>
                <strong>{c.path}:</strong> {c.reason}
              </div>
            ))}
          </div>
        ) : null}

        {props.missingDependencyPaths.length > 0 ? (
          <div className="dw-impact-alert dw-impact-alert--warn">
            Missing dependencies: {props.missingDependencyPaths.join(', ')}
          </div>
        ) : null}

        {props.diagnostics.length > 0 ? (
          <div className="dw-impact-alert dw-impact-alert--warn">
            {props.diagnostics.slice(0, 4).map((d, idx) => (
              <div key={idx}>
                {d.file ? <strong>{d.file}: </strong> : null}
                {d.message}
              </div>
            ))}
          </div>
        ) : null}

        <div className="dw-impact-body">
          {props.preparing ? (
            <div className="dw-impact-empty">Computing isolated blast-radius previews…</div>
          ) : props.cards.length === 0 ? (
            <div className="dw-impact-empty">
              {props.changedPaths.length > 0 ? (
                <div>
                  <div className="dw-impact-empty-title">Files to update on Live</div>
                  <ul className="dw-impact-file-list">
                    {props.changedPaths.map((p) => (
                      <li key={p}>{p}</li>
                    ))}
                  </ul>
                </div>
              ) : (
                'No changes differ from the live committed graph.'
              )}
            </div>
          ) : (
            <div className="dw-impact-grid" data-testid="impact-gallery-grid">
              {props.cards.map((card) => {
                const hasVisualPair = Boolean(card.beforeImageUrl || card.afterImageUrl);
                return (
                  <div
                    key={`${card.targetId ?? 'default'}::${card.file}::${card.componentName}`}
                    className={`dw-impact-card${card.visuallyChanged ? ' dw-impact-card--changed' : ''}`}
                    style={props.onSelectCard ? { cursor: 'pointer' } : undefined}
                    onClick={props.onSelectCard ? () => props.onSelectCard?.(card) : undefined}
                  >
                    <div className="dw-impact-card-head">
                      <div className="dw-impact-card-name">
                        <strong>{card.componentName}</strong>
                        <span className="dw-impact-card-file">{card.file}</span>
                      </div>
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                        {card.changeKind === 'added' ? (
                          <span className="dw-impact-change-badge dw-impact-change-badge--added">New</span>
                        ) : card.changeKind === 'removed' ? (
                          <span className="dw-impact-change-badge dw-impact-change-badge--removed">Removed</span>
                        ) : null}
                        {card.targetId ? (
                          <span className="dw-impact-target-badge">{card.targetId}</span>
                        ) : null}
                        <span className="dw-impact-hop-badge">
                          {card.hopDepth === 0 ? 'Direct' : `Hop ${card.hopDepth}`}
                        </span>
                      </div>
                    </div>
                    {hasVisualPair ? (
                      <div className="dw-impact-compare">
                        <figure className="dw-impact-thumb">
                          <figcaption>Before (Live)</figcaption>
                          {card.beforeImageUrl ? (
                            <img
                              src={card.beforeImageUrl}
                              alt={`${card.componentName} before`}
                              className="dw-impact-thumb-img"
                            />
                          ) : (
                            <div className="dw-impact-thumb-placeholder">
                              {card.changeKind === 'added' ? 'Not in Live' : 'No preview'}
                            </div>
                          )}
                        </figure>
                        <figure className="dw-impact-thumb dw-impact-thumb--after">
                          <figcaption>After (Draft)</figcaption>
                          {card.afterImageUrl ? (
                            <img
                              src={card.afterImageUrl}
                              alt={`${card.componentName} after`}
                              className="dw-impact-thumb-img"
                            />
                          ) : (
                            <div className="dw-impact-thumb-placeholder">
                              {card.changeKind === 'removed' ? 'Removed in Draft' : 'No preview'}
                            </div>
                          )}
                        </figure>
                      </div>
                    ) : card.diffSummary ? (
                      <div className="dw-impact-diff-summary">{card.diffSummary}</div>
                    ) : null}
                    {card.reasons.length > 0 ? (
                      <div className="dw-impact-reasons">
                        {card.reasons.slice(0, 3).map((r, i) => (
                          <span key={i} className="dw-impact-reason-chip">
                            {r}
                          </span>
                        ))}
                      </div>
                    ) : null}
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="dw-impact-foot">
          <span className="dw-impact-foot-hint">
            Applies atomically onto Live as a single forward beat (1× Undo).
          </span>
          <div className="dw-impact-foot-actions">
            <button
              type="button"
              className="dw-history-chip-btn"
              disabled={props.applying}
              onClick={props.onCancel}
            >
              Cancel
            </button>
            <button
              type="button"
              className="dw-history-commit-btn"
              data-testid="impact-commit-btn"
              disabled={props.preparing || props.applying || isHardBlocked}
              onClick={() => props.onCommit(hasSoftWarnings)}
            >
              {props.applying
                ? 'Committing…'
                : hasSoftWarnings
                  ? 'Commit with Warnings'
                  : 'Commit to Live'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
