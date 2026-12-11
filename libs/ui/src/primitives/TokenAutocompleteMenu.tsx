import type { InspectorTokenSwatch } from '@dotwork/stage-protocol';
import { AnchoredPopover } from './AnchoredPopover.tsx';
import { MenuRow, PopoverSurface } from '../studio-ui.dotproj/pc/primitives.pc.tsx';

export type TokenAutocompleteMenuProps = {
  open: boolean;
  anchorEl: HTMLElement | null;
  items: readonly InspectorTokenSwatch[];
  activeIndex: number;
  currentValue?: string;
  controlId: string;
  onSelect: (item: InspectorTokenSwatch) => void;
  onHoverIndex?: (index: number) => void;
  onClose: () => void;
};

/**
 * Filter & rank compatible token suggestions as the user types in any text/number input.
 * Matches token name, `var(...)` path, resolved value (`8px`, `12px`), and source filename.
 */
export function filterTokenSuggestions(
  options: readonly InspectorTokenSwatch[],
  rawQuery: string,
): InspectorTokenSwatch[] {
  if (options.length === 0) return [];
  const cleaned = rawQuery
    .trim()
    .toLowerCase()
    .replace(/^var\(\s*/, '')
    .replace(/\s*\)$/, '')
    .trim();

  if (!cleaned) return [...options];

  const ranked: Array<{ item: InspectorTokenSwatch; rank: number }> = [];
  for (const item of options) {
    const name = item.name.toLowerCase();
    const shortName = name.includes('.') ? name.slice(name.lastIndexOf('.') + 1) : name;
    const val = item.value.toLowerCase();
    const ref = item.ref.toLowerCase();
    const src = (item.sourceFile ?? '').toLowerCase();

    if (shortName === cleaned || name === cleaned || val === cleaned) {
      ranked.push({ item, rank: 0 });
    } else if (shortName.startsWith(cleaned) || name.startsWith(cleaned) || val.startsWith(cleaned)) {
      ranked.push({ item, rank: 1 });
    } else if (
      name.includes(cleaned) ||
      val.includes(cleaned) ||
      ref.includes(cleaned) ||
      src.includes(cleaned)
    ) {
      ranked.push({ item, rank: 2 });
    }
  }

  ranked.sort((a, b) => a.rank - b.rank);
  return ranked.map((r) => r.item);
}

const COLOR_PREVIEW_RE = /^(#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgba?|hsla?|oklch|linear-gradient|radial-gradient|conic-gradient)\()/i;

function normalizeTokenKey(raw: string): string {
  return raw
    .trim()
    .replace(/^var\(\s*/, '')
    .replace(/\s*\)$/, '')
    .replace(/^--/, '')
    .replace(/-/g, '.');
}

function formatTokenShortName(name: string): { prefix: string | null; leaf: string } {
  const dot = name.lastIndexOf('.');
  if (dot > 0) {
    return { prefix: name.slice(0, dot), leaf: name.slice(dot + 1) };
  }
  const dash = name.indexOf('-');
  if (dash > 0) {
    return { prefix: name.slice(0, dash), leaf: name.slice(dash + 1) };
  }
  return { prefix: null, leaf: name };
}

/**
 * Reusable Paperclip-inspired Token Autocomplete dropdown built on `AnchoredPopover` +
 * self-hosted `PopoverSurface` / `MenuRow`. Renders type-compatible project tokens on
 * focus/typing without cluttering the Design panel with inline token chip walls.
 */
export function TokenAutocompleteMenu(props: TokenAutocompleteMenuProps) {
  const {
    open,
    anchorEl,
    items,
    activeIndex,
    currentValue = '',
    controlId,
    onSelect,
    onHoverIndex,
    onClose,
  } = props;

  if (!open || !anchorEl || items.length === 0) return null;

  const curNorm = currentValue ? normalizeTokenKey(currentValue) : '';
  const anchorW = anchorEl.getBoundingClientRect().width;
  const menuW = Math.max(216, Math.min(280, Math.round(anchorW)));

  return (
    <AnchoredPopover
      open={open}
      anchorEl={anchorEl}
      onClose={onClose}
      placement="bottom"
      gap={4}
      viewportPadding={10}
      zIndex={1250}
      ariaLabel="Design token suggestions"
      testId={`token-autocomplete-${controlId}`}
    >
      <PopoverSurface
        root={{
          role: 'listbox',
          style: {
            width: menuW,
            maxHeight: 224,
            overflowY: 'auto',
            padding: 4,
            gap: 2,
          },
        }}
      >
        <div
          style={{
            padding: '3px 8px 4px',
            fontSize: 'var(--dw-textMicro, 11px)',
            fontWeight: 650,
            letterSpacing: '0.07em',
            textTransform: 'uppercase',
            color: 'var(--dw-faint, rgba(236,235,230,0.42))',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <span>Tokens</span>
          <span style={{ fontFamily: 'ui-monospace, SFMono-Regular, monospace', fontWeight: 500 }}>
            {items.length}
          </span>
        </div>

        {items.map((item, idx) => {
          const isHighlighted = idx === activeIndex;
          const isBound =
            currentValue === item.ref ||
            (curNorm !== '' && curNorm === normalizeTokenKey(item.name));
          const isColor = item.valueType === 'color' || COLOR_PREVIEW_RE.test(item.value);
          const { prefix, leaf } = formatTokenShortName(item.name);

          return (
            <MenuRow
              key={item.ref}
              active={isHighlighted}
              root={{
                role: 'option',
                'aria-selected': isHighlighted,
                'data-testid': `token-option-${controlId}-${leaf}`,
                title: `${item.name} = ${item.value}${item.sourceFile ? ` (${item.sourceFile})` : ''}`,
                style: {
                  height: 26,
                  padding: '0 8px',
                  background: isHighlighted ? 'var(--dw-accentSoft, rgba(96,149,255,0.16))' : undefined,
                  color: isHighlighted ? 'var(--dw-ink, #ecebe6)' : undefined,
                },
                onMouseEnter: () => onHoverIndex?.(idx),
                onMouseDown: (e) => {
                  // Prevent input blur from firing before token selection commits
                  e.preventDefault();
                  onSelect(item);
                },
              }}
              icon={
                isColor ? (
                  <span
                    style={{
                      width: 11,
                      height: 11,
                      borderRadius: 3,
                      background: item.value,
                      border: '1px solid rgba(255,255,255,0.22)',
                      flexShrink: 0,
                    }}
                  />
                ) : null
              }
              meta={
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 5,
                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                    fontSize: 'var(--dw-textMicro, 11px)',
                    color: 'var(--dw-muted, rgba(236,235,230,0.62))',
                    maxWidth: 88,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  <span>{item.value}</span>
                  {isBound ? <span style={{ color: 'var(--dw-componentInk, #6ee7b7)' }}>✓</span> : null}
                </span>
              }
            >
              <span
                style={{
                  fontSize: 'var(--dw-textSmall, 12px)',
                  fontWeight: isBound ? 600 : 500,
                  color: isBound ? 'var(--dw-componentInk, #6ee7b7)' : 'inherit',
                }}
              >
                {prefix ? <span style={{ opacity: 0.5 }}>{prefix}.</span> : null}
                {leaf}
              </span>
            </MenuRow>
          );
        })}
      </PopoverSurface>
    </AnchoredPopover>
  );
}
