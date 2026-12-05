import { useEffect, useRef, useState } from 'react';
import type { VariantComboItem, VariantItem } from '@dotwork/stage-protocol';
import { IconCheck, IconPlus, IconTrash } from '../../primitives/Icons.tsx';

export type EntityStateOption = {
  value: string;
  label: string;
};

export type EntityStatesScope = {
  scopeLabel: string;
  activeValue: string;
  options: EntityStateOption[];
  onSelect: (value: string) => void;
};

export type StatesSectionProps = {
  /** True when the Design panel is scoped to a selected or focused entity (never leak Canvas scenes). */
  isEntityScope?: boolean;
  /** When an entity with multi-form states (e.g. Her: Perched/Gliding/Skimming) is selected, show its States here. */
  entityStates?: EntityStatesScope | null;
  /** Canvas-level permanent States (built-in scenes/presets + user-saved & flag variants). */
  variants: VariantItem[];
  /** Defined multi-variant combinations (e.g. `Hover + Dark`) carrying combo-specific overrides. */
  variantCombos?: VariantComboItem[];
  supportsExplore?: boolean;
  supportsSave?: boolean;
  supportsMultiSurface?: boolean;
  activePopover: 'explore' | 'transition' | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  /** Toggle a composable flag/saved variant checkbox or select a value within a named exclusive group. */
  onToggleVariant?: (variantId: string, active: boolean, group?: string | null) => void;
  /** Select a defined multi-variant combination in one click. */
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

export function StatesSection(props: StatesSectionProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const [draftName, setDraftName] = useState('');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (renamingId && !props.variants.some((v) => v.id === renamingId)) {
      setRenamingId(null);
      setRenameDraft('');
    }
  }, [renamingId, props.variants]);

  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false);
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menuOpen]);

  // Entity-scoped dropdown: multi-form States (never leak Canvas scenes)
  if (props.isEntityScope || (props.entityStates && props.entityStates.options.length > 0)) {
    const hasForms = Boolean(props.entityStates && props.entityStates.options.length > 0);
    if (!hasForms || !props.entityStates) return null;

    const current =
      props.entityStates.options.find((o) => o.value === props.entityStates!.activeValue) ??
      props.entityStates.options[0];

    return (
      <section className="dw-insp-section dw-states-section" data-testid="states-section">
        <div className="dw-insp-section-head">
          <span className="dw-insp-section-title">Variants</span>
          <span className="dw-states-scope-tag">{props.entityStates.scopeLabel}</span>
        </div>

        <div className="dw-states-dropdown" ref={wrapRef}>
          <button
            type="button"
            className={`dw-states-trigger${menuOpen ? ' dw-states-trigger--open' : ''}`}
            aria-haspopup="listbox"
            aria-expanded={menuOpen}
            data-testid="states-dropdown-trigger"
            onClick={() => setMenuOpen((v) => !v)}
          >
            <span className="dw-states-trigger-left">
              <span className="dw-variant-dot" />
              <span className="dw-states-trigger-label">{current?.label ?? 'Default'}</span>
            </span>
            <ChevronDown open={menuOpen} />
          </button>

          {menuOpen ? (
            <div
              className="dw-states-menu"
              role="listbox"
              aria-label={`${props.entityStates.scopeLabel} states`}
              data-testid="entity-states-list"
            >
              {props.entityStates.options.map((opt) => {
                const active = opt.value === props.entityStates!.activeValue;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    role="option"
                    aria-selected={active}
                    className={`dw-states-menu-item${active ? ' dw-states-menu-item--active' : ''}`}
                    data-testid={`entity-state-${opt.value}`}
                    onClick={() => {
                      props.entityStates!.onSelect(opt.value);
                      setMenuOpen(false);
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
      </section>
    );
  }

  const permanentVariants = props.variants.filter((v) => v.lifecycle !== 'ephemeral');
  if (permanentVariants.length === 0 && !props.supportsSave && !props.supportsExplore) {
    return null;
  }

  // Partition unified variants into:
  // 1. Base built-in scenes / presets (dropdown when multiple base presets exist)
  // 2. Named exclusive variant groups (`variant mood = calm | storm`)
  // 3. Checkable combinable variants (Paperclip boolean flags + user-created variants)
  const basePresetVariants = permanentVariants.filter(
    (v) => v.kind !== 'flag' && !v.group && v.lifecycle !== 'saved',
  );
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

  const activeComposableLabels: string[] = [];
  for (const [, items] of groupedVariants) {
    const activeInGroup = items.find((i) => i.active);
    if (activeInGroup && activeInGroup.id !== items[0]?.id) {
      activeComposableLabels.push(activeInGroup.label);
    }
  }
  const activeCheckedVariants = checkableVariants.filter((v) => v.active);
  for (const f of activeCheckedVariants) {
    activeComposableLabels.push(f.label);
  }

  const isComboActive = activeComposableLabels.length >= 2;
  const variantCombos = props.variantCombos ?? [];
  const activeComboRecord = variantCombos.find((c) => c.active) ?? null;
  const showContextBar =
    checkableVariants.length > 0 || groupedVariants.size > 0 || Boolean(props.supportsSave);

  const activeBasePreset =
    basePresetVariants.find((v) => v.active) ?? basePresetVariants[0] ?? null;

  const commitAdd = () => {
    props.onSaveCurrentVariant(draftName.trim() || undefined);
    setDraftName('');
    setAdding(false);
    setMenuOpen(false);
  };

  const commitRename = (variantId: string) => {
    const clean = renameDraft.trim();
    setRenamingId(null);
    setRenameDraft('');
    if (clean && props.onRenameVariant) {
      props.onRenameVariant(variantId, clean);
    }
  };

  return (
    <section className="dw-insp-section dw-states-section" data-testid="states-section">
      <div className="dw-insp-section-head">
        <span className="dw-insp-section-title">Variants</span>
        <div className="dw-states-head-actions">
          {activeComposableLabels.length > 0 && props.onResetVariants ? (
            <button
              type="button"
              className="dw-variants-reset-btn"
              title="Uncheck all active variants back to Base"
              data-testid="variants-reset-btn"
              onClick={props.onResetVariants}
            >
              Reset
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

      {showContextBar ? (
        <div
          className={`dw-variants-context-bar${
            isComboActive
              ? ' dw-variants-context-bar--combo'
              : activeComposableLabels.length > 0
                ? ' dw-variants-context-bar--active'
                : ''
          }`}
          data-testid="variants-context-bar"
          title={
            isComboActive
              ? `Editing combination: ${activeComposableLabels.join(' + ')}`
              : activeComposableLabels.length === 1
                ? `Editing variant: ${activeComposableLabels[0]}`
                : 'Editing Base — check one or more variants below to author overrides or combinations'
          }
        >
          <span className="dw-variants-context-label">
            {activeComposableLabels.length > 0
              ? activeComposableLabels.join(' + ')
              : 'Base'}
          </span>
          {isComboActive ? (
            <span className="dw-variants-context-badge" data-testid="variants-combo-badge">
              {activeComboRecord
                ? `Combo · ${activeComboRecord.overrideCount}`
                : 'Combo'}
            </span>
          ) : activeComposableLabels.length === 1 ? (
            <span className="dw-variants-context-badge">Editing</span>
          ) : null}
        </div>
      ) : null}

      {basePresetVariants.length > 1 || (basePresetVariants.length === 1 && !showContextBar) ? (
        <div className="dw-states-dropdown" ref={wrapRef}>
          <button
            type="button"
            className={`dw-states-trigger${menuOpen ? ' dw-states-trigger--open' : ''}`}
            aria-haspopup="listbox"
            aria-expanded={menuOpen}
            data-testid="states-dropdown-trigger"
            onClick={() => setMenuOpen((v) => !v)}
          >
            <span className="dw-states-trigger-left">
              <span className="dw-variant-dot" />
              <span className="dw-states-trigger-label">
                {activeBasePreset?.label ?? 'Base'}
              </span>
              {activeBasePreset?.modified ? (
                <span
                  className="dw-variant-modified-dot"
                  title="Edited live"
                  data-testid={`variant-modified-${activeBasePreset.id}`}
                />
              ) : null}
            </span>
            <ChevronDown open={menuOpen} />
          </button>

          {menuOpen ? (
            <div className="dw-states-menu" role="listbox" aria-label="Base scenes" data-testid="variants-list">
              <div className="dw-states-menu-list">
                {basePresetVariants.map((variant, idx) => {
                  const active = Boolean(variant.active);
                  return (
                    <div
                      key={variant.id}
                      className={`dw-states-menu-row${active ? ' dw-states-menu-row--active' : ''}`}
                      data-testid={`variant-row-${variant.id}`}
                    >
                      <button
                        type="button"
                        role="option"
                        aria-selected={active}
                        className="dw-states-menu-select"
                        title={variant.label}
                        data-testid={`variant-select-${variant.id}`}
                        onClick={() => {
                          props.onSelectVariant(idx, variant.id);
                          setMenuOpen(false);
                        }}
                      >
                        <span className="dw-variant-dot" />
                        <span className="dw-variant-label">{variant.label}</span>
                        {variant.modified ? (
                          <span className="dw-variant-modified-dot" title="Edited live" />
                        ) : null}
                        {active ? (
                          <span className="dw-states-menu-check">
                            <IconCheck />
                          </span>
                        ) : null}
                      </button>

                      {props.supportsMultiSurface ? (
                        <div className="dw-variant-actions">
                          <button
                            type="button"
                            className="dw-wb-mini"
                            title={`Open "${variant.label}" as sibling canvas`}
                            aria-label={`Open ${variant.label} as canvas`}
                            data-testid={`variant-spawn-${variant.id}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              props.onOpenVariantAsCanvas(variant.id);
                              setMenuOpen(false);
                            }}
                          >
                            ⧉
                          </button>
                        </div>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            </div>
          ) : null}
        </div>
      ) : null}

      {groupedVariants.size > 0 ? (
        <div className="dw-variant-groups" data-testid="variant-groups">
          {Array.from(groupedVariants.entries()).map(([groupName, items]) => (
            <div key={groupName} className="dw-variant-group-row" data-testid={`variant-group-${groupName}`}>
              <span className="dw-variant-group-label">{groupName}</span>
              <div className="dw-variant-chip-list" role="radiogroup" aria-label={groupName}>
                {items.map((item) => {
                  const active = Boolean(item.active);
                  return (
                    <button
                      key={item.id}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      className={`dw-variant-chip${active ? ' dw-variant-chip--active' : ''}`}
                      data-testid={`variant-group-option-${item.id}`}
                      onClick={() => props.onToggleVariant?.(item.id, true, groupName)}
                    >
                      <span>{item.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      ) : null}

      {checkableVariants.length > 0 ? (
        <div
          className="dw-variant-checklist"
          role="group"
          aria-label="Combinable variants"
          data-testid="variant-flags-list"
        >
          {checkableVariants.map((variant) => {
            const active = Boolean(variant.active);
            const isSaved = variant.lifecycle === 'saved';
            const isRenaming = renamingId === variant.id;
            const triggerBadge = variant.triggers?.[0] ?? null;
            return (
              <div
                key={variant.id}
                className={`dw-variant-check-row${active ? ' dw-variant-check-row--active' : ''}`}
                data-testid={`variant-row-${variant.id}`}
              >
                {isRenaming ? (
                  <input
                    type="text"
                    className="dw-variant-rename-input"
                    value={renameDraft}
                    autoFocus
                    data-testid={`variant-rename-input-${variant.id}`}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={() => commitRename(variant.id)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        commitRename(variant.id);
                      } else if (e.key === 'Escape') {
                        e.stopPropagation();
                        setRenamingId(null);
                        setRenameDraft('');
                      }
                    }}
                  />
                ) : (
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={active}
                    className="dw-variant-check-btn"
                    title={
                      variant.triggers?.length
                        ? `${variant.label} · trigger: ${variant.triggers.join(', ')} (check multiple to combine)`
                        : isSaved
                          ? `${variant.label} (check multiple to combine · double-click to rename)`
                          : `${variant.label} (check multiple to combine)`
                    }
                    data-testid={`variant-flag-${variant.id}`}
                    onClick={() => props.onToggleVariant?.(variant.id, !active, null)}
                    onDoubleClick={(e) => {
                      if (isSaved && props.onRenameVariant) {
                        e.stopPropagation();
                        setRenamingId(variant.id);
                        setRenameDraft(variant.label);
                      }
                    }}
                  >
                    <span
                      className={`dw-variant-checkbox${active ? ' dw-variant-checkbox--checked' : ''}`}
                      aria-hidden="true"
                    >
                      {active ? <IconCheck /> : null}
                    </span>
                    <span className="dw-variant-check-label">{variant.label}</span>
                    {variant.modified ? (
                      <span
                        className="dw-variant-modified-dot"
                        title="Has custom overrides"
                      />
                    ) : null}
                    {triggerBadge ? (
                      <span className="dw-variant-chip-trigger">{triggerBadge}</span>
                    ) : null}
                  </button>
                )}

                {isSaved || props.supportsMultiSurface ? (
                  <div className="dw-variant-actions">
                    {props.supportsMultiSurface ? (
                      <button
                        type="button"
                        className="dw-wb-mini"
                        title={`Open "${variant.label}" as sibling canvas`}
                        aria-label={`Open ${variant.label} as canvas`}
                        data-testid={`variant-spawn-${variant.id}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          props.onOpenVariantAsCanvas(variant.id);
                        }}
                      >
                        ⧉
                      </button>
                    ) : null}
                    {isSaved ? (
                      <button
                        type="button"
                        className="dw-wb-mini dw-wb-mini--danger"
                        title={`Remove ${variant.label}`}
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
                ) : null}
              </div>
            );
          })}
        </div>
      ) : null}

      {variantCombos.length > 0 ? (
        <div className="dw-variant-combos" data-testid="variant-combos-list">
          <span className="dw-variant-group-label">Combinations</span>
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
                  title={`Activate ${combo.label} (${combo.overrideCount} combo override${combo.overrideCount === 1 ? '' : 's'})`}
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

      {props.supportsSave ? (
        <div className="dw-variant-add-row">
          {adding ? (
            <div className="dw-states-menu-add-form" data-testid="save-variant-form">
              <input
                type="text"
                className="dw-insp-text"
                value={draftName}
                placeholder="New variant (e.g. Dark, Hover)…"
                data-testid="save-variant-input"
                autoFocus
                onChange={(e) => setDraftName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    commitAdd();
                  } else if (e.key === 'Escape') {
                    e.stopPropagation();
                    setAdding(false);
                    setDraftName('');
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
          ) : (
            <button
              type="button"
              className="dw-states-menu-add-btn"
              data-testid="save-current-variant"
              onClick={() => setAdding(true)}
            >
              <IconPlus />
              <span>Add variant…</span>
            </button>
          )}
        </div>
      ) : null}
    </section>
  );
}
