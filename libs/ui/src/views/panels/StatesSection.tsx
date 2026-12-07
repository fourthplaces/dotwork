import { useReducer } from 'react';
import type { VariantComboItem, VariantItem } from '@dotwork/stage-protocol';
import { IconCheck, IconPlus, IconTrash } from '../../primitives/Icons.tsx';
import {
  SegmentedPillBtn,
  SegmentedPillGroup,
} from '../../studio-ui.dotproj/pc/right-panel.pc.tsx';

export type EntityStateOption = {
  value: string;
  label: string;
};

export type EntityStatesScope = {
  /** Engine-supplied label for the lifted primary selector (e.g. "Form", "Pose", "Mode"). */
  title?: string;
  scopeLabel: string;
  activeValue: string;
  options: EntityStateOption[];
  onSelect: (value: string) => void;
};

export type StatesSectionProps = {
  /** True when the Design panel is scoped to a selected or focused entity (never leak Canvas scenes). */
  isEntityScope?: boolean;
  /** When an entity with multi-form states (e.g. Perched / Gliding / Lifting) is selected, show its Form switcher. */
  entityStates?: EntityStatesScope | null;
  /** Canvas-level permanent States & Variants (built-in scenes live in Left Sidebar; style variants & groups live here). */
  variants: VariantItem[];
  /** Defined multi-variant combinations (e.g. `Hover + Dark`) carrying combo-specific overrides. */
  variantCombos?: VariantComboItem[];
  supportsExplore?: boolean;
  supportsSave?: boolean;
  supportsMultiSurface?: boolean;
  activePopover: 'explore' | 'transition' | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  /** Toggle a composable flag/saved variant or select a value within a named exclusive group. */
  onToggleVariant?: (variantId: string, active: boolean, group?: string | null) => void;
  /** Select a single variant or defined multi-variant combination in one click. */
  onSelectVariantCombo?: (variantIds: string[]) => void;
  /** Remove a defined combination's custom overrides. */
  onRemoveVariantCombo?: (comboId: string) => void;
  /** Reset all active composable variants back to Base. */
  onResetVariants?: () => void;
  onSaveCurrentVariant: (label?: string) => void;
  onRenameVariant?: (variantId: string, label: string) => void;
  onRemoveVariant: (variantId: string) => void;
  onOpenVariantAsCanvas: (variantId: string) => void;
};

function ChevronDown({ open }: { open: boolean }) {
  return (
    <svg
      width="11"
      height="11"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{
        transform: open ? 'rotate(180deg)' : 'rotate(0deg)',
        transition: 'transform 120ms ease',
        flexShrink: 0,
      }}
    >
      <path d="M4 6.2L8 10.2L12 6.2" />
    </svg>
  );
}

function DuplicateIcon() {
  return (
    <svg
      width="11"
      height="11"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.6" />
      <path d="M10.5 5.5V3.9A1.4 1.4 0 0 0 9.1 2.5H3.9A1.4 1.4 0 0 0 2.5 3.9v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
    </svg>
  );
}

type StatesUiState = {
  menuOpen: boolean;
  adding: boolean;
  draftName: string;
  renamingId: string | null;
  renameDraft: string;
};

type StatesUiAction =
  | { type: 'toggleMenu' }
  | { type: 'closeMenu' }
  | { type: 'toggleAdding' }
  | { type: 'setDraftName'; value: string }
  | { type: 'closeAdding' }
  | { type: 'startRename'; id: string; label: string }
  | { type: 'setRenameDraft'; value: string }
  | { type: 'cancelRename' };

const INITIAL_STATES_UI: StatesUiState = {
  menuOpen: false,
  adding: false,
  draftName: '',
  renamingId: null,
  renameDraft: '',
};

function statesUiReducer(state: StatesUiState, action: StatesUiAction): StatesUiState {
  switch (action.type) {
    case 'toggleMenu':
      return { ...state, menuOpen: !state.menuOpen };
    case 'closeMenu':
      return state.menuOpen ? { ...state, menuOpen: false } : state;
    case 'toggleAdding':
      return { ...state, adding: !state.adding, draftName: '' };
    case 'setDraftName':
      return { ...state, draftName: action.value };
    case 'closeAdding':
      return { ...state, adding: false, draftName: '' };
    case 'startRename':
      return { ...state, renamingId: action.id, renameDraft: action.label };
    case 'setRenameDraft':
      return { ...state, renameDraft: action.value };
    case 'cancelRename':
      return { ...state, renamingId: null, renameDraft: '' };
  }
}

export function StatesSection(props: StatesSectionProps) {
  const [ui, dispatch] = useReducer(statesUiReducer, INITIAL_STATES_UI);
  const activeRenamingId =
    ui.renamingId && props.variants.some((v) => v.id === ui.renamingId) ? ui.renamingId : null;

  // 1. Entity-scoped Form switcher (segmented pills for <=3 options, sleek dropdown for 4+)
  if (props.isEntityScope || (props.entityStates && props.entityStates.options.length > 0)) {
    const hasForms = Boolean(props.entityStates && props.entityStates.options.length > 0);
    if (!hasForms || !props.entityStates) return null;

    const { title, options, activeValue, scopeLabel, onSelect } = props.entityStates;
    const current = options.find((o) => o.value === activeValue) ?? options[0];

    return (
      <section className="dw-insp-section dw-states-section" data-testid="states-section">
        <div className="dw-insp-section-head">
          <span className="dw-insp-section-title">{title || 'State'}</span>
          <span className="dw-states-scope-tag">{scopeLabel}</span>
        </div>

        {options.length <= 3 ? (
          <SegmentedPillGroup
            root={{
              role: 'radiogroup',
              'aria-label': `${scopeLabel} form`,
              'data-testid': 'entity-states-list',
            }}
          >
            {options.map((opt) => {
              const active = opt.value === activeValue;
              return (
                <SegmentedPillBtn
                  key={opt.value}
                  active={active}
                  root={{
                    role: 'radio',
                    'aria-checked': active,
                    'data-testid': `entity-state-${opt.value}`,
                    onClick: () => onSelect(opt.value),
                  }}
                >
                  {opt.label}
                </SegmentedPillBtn>
              );
            })}
          </SegmentedPillGroup>
        ) : (
          <div
            className="dw-states-dropdown"
            onKeyDown={(e) => {
              if (e.key === 'Escape' && ui.menuOpen) {
                e.stopPropagation();
                dispatch({ type: 'closeMenu' });
              }
            }}
          >
            {ui.menuOpen ? (
              <div
                aria-hidden="true"
                onMouseDown={() => dispatch({ type: 'closeMenu' })}
                style={{ position: 'fixed', inset: 0, zIndex: 18 }}
              />
            ) : null}
            <button
              type="button"
              className={`dw-states-trigger${ui.menuOpen ? ' dw-states-trigger--open' : ''}`}
              aria-haspopup="listbox"
              aria-expanded={ui.menuOpen}
              data-testid="states-dropdown-trigger"
              onClick={() => dispatch({ type: 'toggleMenu' })}
            >
              <span className="dw-states-trigger-left">
                <span className="dw-variant-dot" />
                <span className="dw-states-trigger-label">{current?.label ?? 'Default'}</span>
              </span>
              <ChevronDown open={ui.menuOpen} />
            </button>

            {ui.menuOpen ? (
              <div
                className="dw-states-menu"
                role="listbox"
                aria-label={`${scopeLabel} forms`}
                data-testid="entity-states-list"
                style={{ position: 'relative', zIndex: 19 }}
              >
                {options.map((opt) => {
                  const active = opt.value === activeValue;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      role="option"
                      aria-selected={active}
                      className={`dw-states-menu-item${active ? ' dw-states-menu-item--active' : ''}`}
                      data-testid={`entity-state-${opt.value}`}
                      onClick={() => {
                        onSelect(opt.value);
                        dispatch({ type: 'closeMenu' });
                      }}
                    >
                      <span className="dw-states-menu-item-main">
                        <span className="dw-variant-dot" />
                        <span className="dw-variant-label">{opt.label}</span>
                      </span>
                      {active ? (
                        <span className="dw-states-menu-check">
                          <IconCheck />
                        </span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            ) : null}
          </div>
        )}
      </section>
    );
  }

  // 2. Canvas-scoped Variants (Scenes live cleanly in the Left Sidebar; only style variants & groups live here)
  const permanentVariants = props.variants.filter((v) => v.lifecycle !== 'ephemeral');
  const checkableVariants = permanentVariants.filter(
    (v) => v.kind === 'flag' || (v.lifecycle === 'saved' && !v.group),
  );
  const groupedVariants = new Map<string, VariantItem[]>();
  for (const v of permanentVariants) {
    if (v.kind !== 'flag' && v.group) {
      const list = groupedVariants.get(v.group) ?? [];
      list.push(v);
      groupedVariants.set(v.group, list);
    }
  }

  if (
    checkableVariants.length === 0 &&
    groupedVariants.size === 0 &&
    !props.supportsSave &&
    !props.supportsExplore
  ) {
    return null;
  }

  const activeGroupIds: string[] = [];
  const activeComposableLabels: string[] = [];
  for (const [, items] of groupedVariants) {
    const activeInGroup = items.find((i) => i.active);
    if (activeInGroup && activeInGroup.id !== items[0]?.id) {
      activeGroupIds.push(activeInGroup.id);
      activeComposableLabels.push(activeInGroup.label);
    }
  }
  const activeCheckedVariants = checkableVariants.filter((v) => v.active);
  for (const f of activeCheckedVariants) {
    activeComposableLabels.push(f.label);
  }

  const isBaseActive = activeCheckedVariants.length === 0;
  const isComboActive = activeComposableLabels.length >= 2;
  const variantCombos = props.variantCombos ?? [];
  const activeComboRecord = variantCombos.find((c) => c.active) ?? null;

  const commitAdd = () => {
    props.onSaveCurrentVariant(ui.draftName.trim() || undefined);
    dispatch({ type: 'closeAdding' });
  };

  const commitRename = (variantId: string) => {
    const clean = ui.renameDraft.trim();
    dispatch({ type: 'cancelRename' });
    if (clean && props.onRenameVariant) {
      props.onRenameVariant(variantId, clean);
    }
  };

  const handleVariantClick = (variant: VariantItem, stack: boolean) => {
    const active = Boolean(variant.active);
    if (stack) {
      props.onToggleVariant?.(variant.id, !active, null);
      return;
    }
    // Single-click = select ONLY this variant (preserving any active exclusive group selection)
    if (active && activeCheckedVariants.length === 1) {
      // Clicking the sole active variant again returns cleanly to Base
      props.onResetVariants?.();
      return;
    }
    if (props.onSelectVariantCombo) {
      props.onSelectVariantCombo([...activeGroupIds, variant.id]);
    } else {
      props.onToggleVariant?.(variant.id, !active, null);
    }
  };

  return (
    <section className="dw-insp-section dw-states-section" data-testid="states-section">
      <div className="dw-insp-section-head">
        <span className="dw-insp-section-title">Variants</span>
        <div className="dw-states-head-actions">
          {props.supportsSave ? (
            <button
              type="button"
              className={`dw-states-icon-btn${ui.adding ? ' dw-states-icon-btn--active' : ''}`}
              title="Add variant"
              aria-label="Add variant"
              aria-pressed={ui.adding}
              data-testid="save-current-variant"
              onClick={() => dispatch({ type: 'toggleAdding' })}
            >
              <IconPlus />
            </button>
          ) : null}
          {props.supportsExplore ? (
            <button
              type="button"
              className={`dw-states-icon-btn${props.activePopover === 'explore' ? ' dw-states-icon-btn--active' : ''}`}
              title="Explore variations (Roll, Sweep, Morph)"
              aria-label="Explore variations"
              aria-pressed={props.activePopover === 'explore'}
              data-testid="toggle-explore-popover"
              onClick={() => props.onTogglePopover('explore')}
            >
              ✦
            </button>
          ) : null}
        </div>
      </div>

      {ui.adding && props.supportsSave ? (
        <div className="dw-states-menu-add-form" data-testid="save-variant-form">
          <input
            type="text"
            className="dw-insp-text"
            value={ui.draftName}
            placeholder="Variant name (e.g. Dusk, Storm)…"
            data-testid="save-variant-input"
            autoFocus
            onChange={(e) => dispatch({ type: 'setDraftName', value: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                commitAdd();
              } else if (e.key === 'Escape') {
                e.stopPropagation();
                dispatch({ type: 'closeAdding' });
              }
            }}
          />
          <button
            type="button"
            className="dw-wb-mini dw-wb-mini--active"
            data-testid="save-variant-confirm"
            onClick={commitAdd}
          >
            Add
          </button>
        </div>
      ) : null}

      {groupedVariants.size > 0 ? (
        <div className="dw-variant-groups" data-testid="variant-groups">
          {Array.from(groupedVariants.entries()).map(([groupName, items]) => (
            <div key={groupName} className="dw-variant-group-row" data-testid={`variant-group-${groupName}`}>
              <span className="dw-variant-group-label">{groupName}</span>
              <SegmentedPillGroup root={{ role: 'radiogroup', 'aria-label': groupName }}>
                {items.map((item) => {
                  const active = Boolean(item.active);
                  return (
                    <SegmentedPillBtn
                      key={item.id}
                      active={active}
                      root={{
                        role: 'radio',
                        'aria-checked': active,
                        'data-testid': `variant-group-option-${item.id}`,
                        onClick: () => props.onToggleVariant?.(item.id, true, groupName),
                      }}
                    >
                      {item.label}
                    </SegmentedPillBtn>
                  );
                })}
              </SegmentedPillGroup>
            </div>
          ))}
        </div>
      ) : null}

      {checkableVariants.length > 0 ? (
        <div
          className="dw-variant-list"
          role="listbox"
          aria-label="Variants"
          data-testid="variant-flags-list"
        >
          <button
            type="button"
            role="option"
            aria-selected={isBaseActive}
            className={`dw-var-row${isBaseActive ? ' dw-var-row--active' : ''}`}
            data-testid="variant-base-row"
            onClick={() => props.onResetVariants?.()}
          >
            <span className={`dw-var-dot${isBaseActive ? ' dw-var-dot--active' : ''}`} />
            <span className="dw-var-label">Base</span>
          </button>

          {checkableVariants.map((variant) => {
            const active = Boolean(variant.active);
            const isSaved = variant.lifecycle === 'saved';
            const isRenaming = activeRenamingId === variant.id;
            const triggerBadge = variant.triggers?.[0] ?? null;

            return (
              <div
                key={variant.id}
                className={`dw-var-row${active ? ' dw-var-row--active' : ''}`}
                data-testid={`variant-row-${variant.id}`}
              >
                {isRenaming ? (
                  <input
                    type="text"
                    className="dw-variant-rename-input"
                    value={ui.renameDraft}
                    autoFocus
                    data-testid={`variant-rename-input-${variant.id}`}
                    onChange={(e) => dispatch({ type: 'setRenameDraft', value: e.target.value })}
                    onBlur={() => commitRename(variant.id)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        commitRename(variant.id);
                      } else if (e.key === 'Escape') {
                        e.stopPropagation();
                        dispatch({ type: 'cancelRename' });
                      }
                    }}
                  />
                ) : (
                  <button
                    type="button"
                    role="option"
                    aria-selected={active}
                    className="dw-var-select-btn"
                    title={
                      isSaved
                        ? `${variant.label} · Click to edit · ⌘-click to combine · Double-click to rename`
                        : `${variant.label} · Click to edit · ⌘-click to combine`
                    }
                    data-testid={`variant-flag-${variant.id}`}
                    onClick={(e) => handleVariantClick(variant, e.metaKey || e.ctrlKey || e.shiftKey)}
                    onDoubleClick={(e) => {
                      if (isSaved && props.onRenameVariant) {
                        e.stopPropagation();
                        dispatch({ type: 'startRename', id: variant.id, label: variant.label });
                      }
                    }}
                  >
                    <span className={`dw-var-dot${active ? ' dw-var-dot--active' : ''}`} />
                    <span className="dw-var-label">{variant.label}</span>
                    {variant.modified ? (
                      <span className="dw-variant-modified-dot" title="Has custom overrides" />
                    ) : null}
                    {triggerBadge ? (
                      <span className="dw-variant-chip-trigger">{triggerBadge}</span>
                    ) : null}
                  </button>
                )}

                <div className="dw-var-actions">
                  {checkableVariants.length > 1 ? (
                    <button
                      type="button"
                      className={`dw-var-mini${active && isComboActive ? ' dw-var-mini--on' : ''}`}
                      title={active ? `Unstack ${variant.label}` : `Combine with ${variant.label}`}
                      aria-label={active ? `Unstack ${variant.label}` : `Combine with ${variant.label}`}
                      data-testid={`variant-stack-${variant.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onToggleVariant?.(variant.id, !active, null);
                      }}
                    >
                      {active ? <IconCheck /> : <IconPlus />}
                    </button>
                  ) : null}
                  {props.supportsMultiSurface ? (
                    <button
                      type="button"
                      className="dw-var-mini"
                      title={`Open "${variant.label}" side-by-side`}
                      aria-label={`Open ${variant.label} as canvas`}
                      data-testid={`variant-spawn-${variant.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onOpenVariantAsCanvas(variant.id);
                      }}
                    >
                      <DuplicateIcon />
                    </button>
                  ) : null}
                  {isSaved ? (
                    <button
                      type="button"
                      className="dw-var-mini dw-var-mini--danger"
                      title={`Delete ${variant.label}`}
                      aria-label={`Remove ${variant.label}`}
                      data-testid={`variant-remove-${variant.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onRemoveVariant(variant.id);
                      }}
                    >
                      <IconTrash />
                    </button>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      ) : null}

      {isComboActive ? (
        <div className="dw-var-combo-active" data-testid="variants-combo-badge">
          <span className="dw-var-combo-active-text">
            {activeComposableLabels.join(' + ')}
            {activeComboRecord ? ` · ${activeComboRecord.overrideCount}` : ''}
          </span>
          {props.onResetVariants ? (
            <button
              type="button"
              className="dw-var-combo-clear"
              title="Back to Base"
              aria-label="Reset combination back to Base"
              data-testid="variants-reset-btn"
              onClick={props.onResetVariants}
            >
              ×
            </button>
          ) : null}
        </div>
      ) : null}

      {variantCombos.length > 0 ? (
        <div className="dw-variant-combos" data-testid="variant-combos-list">
          <span className="dw-variant-group-label">Saved combinations</span>
          <div className="dw-variant-chip-list">
            {variantCombos.map((combo) => (
              <div
                key={combo.id}
                className={`dw-variant-combo-pill${combo.active ? ' dw-variant-combo-pill--active' : ''}`}
                data-testid={`variant-combo-${combo.id}`}
              >
                <button
                  type="button"
                  className="dw-variant-combo-select"
                  title={`Activate ${combo.label} (${combo.overrideCount} override${combo.overrideCount === 1 ? '' : 's'})`}
                  onClick={() => props.onSelectVariantCombo?.(combo.variantIds)}
                >
                  <span>{combo.label}</span>
                  <span className="dw-variant-combo-count">{combo.overrideCount}</span>
                </button>
                {props.onRemoveVariantCombo ? (
                  <button
                    type="button"
                    className="dw-variant-combo-remove"
                    title={`Clear overrides for ${combo.label}`}
                    aria-label={`Clear ${combo.label} overrides`}
                    data-testid={`variant-combo-remove-${combo.id}`}
                    onClick={() => props.onRemoveVariantCombo?.(combo.id)}
                  >
                    ×
                  </button>
                ) : null}
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </section>
  );
}
