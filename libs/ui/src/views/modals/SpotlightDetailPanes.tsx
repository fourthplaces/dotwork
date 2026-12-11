import { useState } from 'react';
import {
  KitBadge,
  KitButton,
  KitDivider,
  KitDot,
  KitKbd,
  KitSegmentBar,
  KitSegmentItem,
  KitSwitch,
  KitText,
} from '../../studio-ui.dotproj/pc/kit-atoms.pc.tsx';
import { IconSliders, IconToken } from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  AI_STANDARD_ROWS,
  filterStandardRows,
  formatStandardsToml,
  type AiStandardsConfig,
} from './aiStandardsModel.ts';
import type { QuickFindItem } from './QuickFindModal.tsx';

export type StandardsPaneScope = 'all' | 'a11y';

export interface SpotlightStandardsPaneProps {
  scope: StandardsPaneScope;
  /** Live Spotlight search query used for iOS-style filtering of matching controls. */
  filterQuery?: string;
  /** Optional specific knob ID to highlight/focus when hovering an individual command row. */
  focusedKnobKey?: string | null;
  standards: AiStandardsConfig;
  tomlSnippet?: string | null;
  saving?: boolean;
  syncedToDisk?: boolean;
  onChangeStandards: (next: AiStandardsConfig) => void;
}

const PROP_BUCKET_WORDS: ReadonlySet<string> = new Set([
  'properties',
  'property',
  'props',
  'prop',
  'inspector',
  'styles',
  'style',
  'css',
  'all',
  'browse',
  'tokens',
  'token',
]);

/**
 * Flat, live interactive AI Standards & Accessibility controls rendered directly inside
 * Spotlight's right pane — eliminating modal-hopping so every knob is editable in place.
 */
export function SpotlightStandardsPane(props: SpotlightStandardsPaneProps) {
  const {
    scope,
    filterQuery = '',
    focusedKnobKey = null,
    standards,
    tomlSnippet,
    saving = false,
    syncedToDisk = false,
    onChangeStandards,
  } = props;
  const [showToml, setShowToml] = useState(false);
  const [showAllForQuery, setShowAllForQuery] = useState<string | null>(null);

  const patch = (partial: Partial<AiStandardsConfig>) =>
    onChangeStandards({ ...standards, ...partial });

  const scopedRows =
    scope === 'a11y' ? AI_STANDARD_ROWS.filter((r) => r.isA11y) : AI_STANDARD_ROWS;

  // Derived auto-resetting "Show all" override (zero useEffect):
  // resets automatically whenever the user edits the Spotlight query.
  const showAllOverride = showAllForQuery === filterQuery;
  const filtered = showAllOverride
    ? { rows: scopedRows, isFiltered: false }
    : filterStandardRows(scopedRows, filterQuery);
  const rows = filtered.rows;
  const isFiltered = filtered.isFiltered;

  const renderedToml = tomlSnippet?.trim() || formatStandardsToml(standards);

  return (
    <div
      data-testid={`spotlight-standards-pane-${scope}`}
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 10,
        height: '100%',
        overflowY: 'auto',
        paddingRight: 2,
      }}
    >
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          <IconSliders size="sm" />
          <KitText role="body" tone="primary" weight="semibold">
            {scope === 'a11y' ? 'Accessibility (a11y)' : 'AI Standards'}
          </KitText>
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          <KitDot tone={saving ? 'warn' : 'live'} />
          <KitText role="small" tone="muted">
            {saving ? 'Saving…' : syncedToDisk ? 'dotwork.toml' : 'AI Auto'}
          </KitText>
        </span>
      </div>

      {/* Posture (shown in full AI Standards view) */}
      {scope === 'all' ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
          }}
        >
          <KitText role="small" tone="secondary" weight="medium">
            Posture
          </KitText>
          <KitSegmentBar>
            {(['freeform', 'crafted', 'strict'] as const).map((p) => (
              <KitSegmentItem
                key={p}
                active={standards.posture === p}
                root={{
                  'data-testid': `spotlight-posture-${p}`,
                  onClick: () => patch({ posture: p }),
                }}
              >
                {p === 'freeform' ? 'Freeform' : p === 'crafted' ? 'Crafted' : 'Strict'}
              </KitSegmentItem>
            ))}
          </KitSegmentBar>
        </div>
      ) : null}

      {/* Readability Dial */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
        }}
      >
        <KitText role="small" tone="secondary" weight="medium">
          Readability
        </KitText>
        <KitSegmentBar>
          {(
            [
              ['off', 'Off'],
              ['wcag-aa', 'AA'],
              ['wcag-aa+apca', 'AA+'],
              ['wcag-aaa', 'AAA'],
            ] as const
          ).map(([val, label]) => (
            <KitSegmentItem
              key={val}
              active={standards.readability === val}
              root={{
                'data-testid': `spotlight-readability-${val}`,
                onClick: () => patch({ readability: val }),
              }}
            >
              {label}
            </KitSegmentItem>
          ))}
        </KitSegmentBar>
      </div>

      <KitDivider />

      {/* Flat Switch Rows OR Inline TOML View (Clean Swap — Never Clipped Below Fold) */}
      {showToml ? (
        <pre
          data-testid="spotlight-toml-preview"
          style={{
            margin: 0,
            padding: '10px 12px',
            borderRadius: 6,
            background: 'var(--dw-bgPanel, rgba(0,0,0,0.22))',
            border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
            fontFamily: 'var(--dw-fontMono, monospace)',
            fontSize: 11,
            lineHeight: 1.5,
            color: 'var(--dw-inkSecondary, #b8c2ce)',
            overflowX: 'auto',
            flex: 1,
          }}
        >
          {renderedToml}
        </pre>
      ) : (
        <>
          {isFiltered ? (
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
              <KitText role="micro" tone="accent">
                {`MATCHING (${rows.length} OF ${scopedRows.length})`}
              </KitText>
              <KitButton
                tone="ghost"
                size="xs"
                root={{ onClick: () => setShowAllForQuery(filterQuery) }}
              >
                Show all
              </KitButton>
            </div>
          ) : null}

          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            {rows.map((row) => {
              const checked = standards[row.key];
              const isFocused = focusedKnobKey === row.key;
              return (
                <div
                  key={row.key}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 10,
                    padding: '7px 10px',
                    borderRadius: 6,
                    background: isFocused
                      ? 'var(--dw-accentSoft, rgba(133,174,209,0.14))'
                      : 'var(--dw-bgPanel, var(--dw-panel))',
                    border: isFocused
                      ? '1px solid var(--dw-accentBorder, rgba(133,174,209,0.36))'
                      : '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
                  }}
                >
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 1, minWidth: 0 }}>
                    <KitText role="small" tone="primary" weight="medium">
                      {row.title}
                    </KitText>
                    <KitText role="small" tone="muted">
                      {row.description}
                    </KitText>
                  </div>
                  <KitSwitch
                    checked={checked}
                    root={{
                      role: 'switch',
                      'aria-checked': checked,
                      'data-testid': `spotlight-switch-${row.key}`,
                      'aria-label': row.title,
                      onClick: () => patch({ [row.key]: !checked }),
                    }}
                  />
                </div>
              );
            })}
          </div>
        </>
      )}

      {/* Footer Toggle */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          marginTop: 'auto',
          paddingTop: 4,
        }}
      >
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          <KitKbd>⌘,</KitKbd>
          <KitText role="small" tone="faint">
            Enforced silently by AI
          </KitText>
        </span>
        <KitButton
          tone="ghost"
          size="xs"
          root={{ onClick: () => setShowToml((v) => !v) }}
        >
          {showToml ? 'Show Knobs' : 'View TOML'}
        </KitButton>
      </div>
    </div>
  );
}

/** Curated reference of Paperclip / Studio style property groups for browsing inside Spotlight. */
export const SPOTLIGHT_PROPERTY_GROUPS: ReadonlyArray<{
  readonly title: string;
  readonly props: readonly string[];
}> = [
  {
    title: 'Layout & Box',
    props: ['display', 'flexDirection', 'alignItems', 'justifyContent', 'gap', 'padding', 'margin', 'width', 'height', 'overflow'],
  },
  {
    title: 'Surface & Border',
    props: ['background', 'color', 'border', 'radius', 'shadow', 'opacity', 'backdropFilter'],
  },
  {
    title: 'Typography',
    props: ['font', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'textAlign'],
  },
  {
    title: 'Motion & Interaction',
    props: ['transition', 'transform', 'cursor', 'pointerEvents', 'zIndex'],
  },
];

export const ALL_SPOTLIGHT_PROPERTY_KEYWORDS: readonly string[] = SPOTLIGHT_PROPERTY_GROUPS.flatMap(
  (g) => g.props.map((p) => p.toLowerCase()),
);

export interface SpotlightPropertiesPaneProps {
  /** Live Spotlight search query for iOS-style filtering of properties and tokens. */
  filterQuery?: string;
  tokenItems: readonly QuickFindItem[];
  onSelectToken?: (item: QuickFindItem) => void;
  onOpenInspector?: () => void;
}

/**
 * Browsable, iOS-Settings-style filterable directory of available style properties and workspace
 * tokens rendered directly inside Spotlight's right pane when searching or selecting `Properties`.
 */
export function SpotlightPropertiesPane(props: SpotlightPropertiesPaneProps) {
  const { filterQuery = '', tokenItems, onSelectToken, onOpenInspector } = props;
  const filterTerms = filterQuery
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((t) => t.length >= 2 && !PROP_BUCKET_WORDS.has(t));

  const matchesTerms = (text: string) =>
    filterTerms.length === 0 || filterTerms.every((t) => text.toLowerCase().includes(t));

  const visibleGroups = SPOTLIGHT_PROPERTY_GROUPS.map((grp) => ({
    title: grp.title,
    props:
      filterTerms.length === 0 || matchesTerms(grp.title)
        ? grp.props
        : grp.props.filter((p) => matchesTerms(p)),
  })).filter((grp) => grp.props.length > 0);

  const matchingTokens = tokenItems.filter((t) =>
    matchesTerms(`${t.name} ${t.tokenValue ?? ''} ${t.path}`),
  );
  const colorTokens = matchingTokens
    .filter((t) => t.tokenValue && /^(#|rgb|hsl|oklch)/i.test(t.tokenValue.trim()))
    .slice(0, 14);
  const scaleTokens = matchingTokens
    .filter((t) => t.tokenValue && !/^(#|rgb|hsl|oklch)/i.test(t.tokenValue.trim()))
    .slice(0, 14);

  return (
    <div
      data-testid="spotlight-properties-pane"
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 10,
        height: '100%',
        overflowY: 'auto',
        paddingRight: 2,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
          <IconToken size="sm" />
          <KitText role="body" tone="primary" weight="semibold">
            Available Properties &amp; Tokens
          </KitText>
        </span>
        {onOpenInspector ? (
          <KitButton tone="subtle" size="xs" root={{ onClick: onOpenInspector }}>
            Open Inspector
          </KitButton>
        ) : null}
      </div>

      {/* Style Properties Directory */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {(visibleGroups.length > 0 ? visibleGroups : SPOTLIGHT_PROPERTY_GROUPS).map((grp) => (
          <div
            key={grp.title}
            style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 5,
              padding: '8px 10px',
              borderRadius: 6,
              background: 'var(--dw-bgPanel, var(--dw-panel))',
              border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.075))',
            }}
          >
            <KitText role="micro" tone="faint">
              {grp.title.toUpperCase()}
            </KitText>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
              {grp.props.map((propName) => (
                <KitBadge key={propName} tone="neutral">
                  {propName}
                </KitBadge>
              ))}
            </div>
          </div>
        ))}
      </div>

      {/* Live Workspace Tokens */}
      {colorTokens.length > 0 || scaleTokens.length > 0 ? (
        <>
          <KitDivider />
          <KitText role="micro" tone="faint">
            {`WORKSPACE TOKENS (${tokenItems.length})`}
          </KitText>
          {colorTokens.length > 0 ? (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
              {colorTokens.map((tok) => (
                <button
                  key={tok.id}
                  type="button"
                  onClick={() => onSelectToken?.(tok)}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 5,
                    padding: '3px 7px',
                    borderRadius: 6,
                    border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
                    background: 'var(--dw-bgPanel, var(--dw-panel))',
                    color: 'var(--dw-inkPrimary, #eef2f6)',
                    fontFamily: 'var(--dw-fontMono, monospace)',
                    fontSize: 11,
                    cursor: 'pointer',
                  }}
                >
                  <span
                    style={{
                      width: 10,
                      height: 10,
                      borderRadius: 3,
                      background: tok.tokenValue,
                      border: '1px solid var(--dw-borderStrong, rgba(255,255,255,0.18))',
                      flexShrink: 0,
                    }}
                  />
                  <span>{tok.name}</span>
                </button>
              ))}
            </div>
          ) : null}
          {scaleTokens.length > 0 ? (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
              {scaleTokens.map((tok) => (
                <button
                  key={tok.id}
                  type="button"
                  onClick={() => onSelectToken?.(tok)}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 4,
                    padding: '3px 7px',
                    borderRadius: 6,
                    border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
                    background: 'var(--dw-bgPanel, var(--dw-panel))',
                    color: 'var(--dw-inkSecondary, #b8c2ce)',
                    fontFamily: 'var(--dw-fontMono, monospace)',
                    fontSize: 11,
                    cursor: 'pointer',
                  }}
                >
                  <span>{tok.name}</span>
                  <span style={{ opacity: 0.65 }}>{tok.tokenValue}</span>
                </button>
              ))}
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
