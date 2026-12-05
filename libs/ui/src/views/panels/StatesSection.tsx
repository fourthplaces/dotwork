import { useEffect, useRef, useState } from 'react';
import type { VariantItem } from '@dotwork/stage-protocol';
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
  /** Canvas-level permanent States (built-in scenes/presets + user-saved States). */
  variants: VariantItem[];
  supportsExplore?: boolean;
  supportsSave?: boolean;
  supportsMultiSurface?: boolean;
  activePopover: 'explore' | 'transition' | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  /** Toggle a composable flag variant or select a value within a named exclusive group. */
  onToggleVariant?: (variantId: string, active: boolean, group?: string | null) => void;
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
        setAdding(false);
        setRenamingId(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false);
        setAdding(false);
        setRenamingId(null);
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
  // 1. Classic ungrouped exclusive scenes/presets (Skin / Brushwork dropdown)
  // 2. Named exclusive variant groups (`variant mood = calm | storm`)
  // 3. Stackable boolean flag variants (`variant hovered`, `variant dark`)
  const presetVariants = permanentVariants.filter((v) => v.kind !== 'flag' && !v.group);
  const flagVariants = permanentVariants.filter((v) => v.kind === 'flag');
  const groupedVariants = new Map<string, VariantItem[]>();
  for (const v of permanentVariants) {
    if (v.kind !== 'flag' && v.group) {
      const list = groupedVariants.get(v.group) ?? [];
      list.push(v);
      groupedVariants.set(v.group, list);
    }
  }
  const hasComposableControls = flagVariants.length > 0 || groupedVariants.size > 0;
  const activeComposableLabels: string[] = [];
  for (const [, items] of groupedVariants) {
    const activeInGroup = items.find((i) => i.active);
    if (activeInGroup && activeInGroup.id !== items[0]?.id) {
      activeComposableLabels.push(activeInGroup.label);
    }
  }
  for (const f of flagVariants) {
    if (f.active) activeComposableLabels.push(f.label);
  }

  const activeVariant =
    presetVariants.find((v) => v.active) ?? presetVariants[0] ?? null;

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
              title="Reset active variants back to Base"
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

      {hasComposableControls ? (
        <div
          className={`dw-variants-context-bar${activeComposableLabels.length > 0 ? ' dw-variants-context-bar--active' : ''}`}
          data-testid="variants-context-bar"
        >
          <span className="dw-variants-context-label">
            {activeComposableLabels.length > 0
              ? activeComposableLabels.join(' + ')
              : 'Base'}
          </span>
        </div>
      ) : null}

      {presetVariants.length > 0 || props.supportsSave ? (
      <div className="dw-states-dropdown" ref={wrapRef}>
        <button
          type="button"
          className={`dw-states-trigger${menuOpen ? ' dw-states-trigger--open' : ''}`}
          aria-haspopup="listbox"
          aria-expanded={menuOpen}
          data-testid="states-dropdown-trigger"
          onClick={() => {
            setMenuOpen((v) => {
              if (v) {
                setAdding(false);
                setRenamingId(null);
              }
              return !v;
            });
          }}
        >
          <span className="dw-states-trigger-left">
            <span
              className={`dw-variant-dot${activeVariant?.lifecycle === 'saved' ? ' dw-variant-dot--saved' : ''}`}
            />
            <span className="dw-states-trigger-label">
              {activeVariant?.label ?? 'Base'}
            </span>
            {activeVariant?.modified ? (
              <span
                className="dw-variant-modified-dot"
                title="Edited live — open Variants menu to save as a new Variant"
                data-testid={`variant-modified-${activeVariant.id}`}
              />
            ) : null}
          </span>
          <ChevronDown open={menuOpen} />
        </button>

        {menuOpen ? (
          <div className="dw-states-menu" role="listbox" aria-label="Variants" data-testid="variants-list">
            <div className="dw-states-menu-list">
              {presetVariants.map((variant, idx) => {
                const active = Boolean(variant.active);
                const isSaved = variant.lifecycle === 'saved';
                const isRenaming = renamingId === variant.id;
                return (
                  <div
                    key={variant.id}
                    className={`dw-states-menu-row${active ? ' dw-states-menu-row--active' : ''}`}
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
                        role="option"
                        aria-selected={active}
                        className="dw-states-menu-select"
                        title={isSaved ? `${variant.label} (double-click to rename)` : variant.label}
                        data-testid={`variant-select-${variant.id}`}
                        onClick={() => {
                          props.onSelectVariant(idx, variant.id);
                          setMenuOpen(false);
                        }}
                        onDoubleClick={(e) => {
                          if (isSaved && props.onRenameVariant) {
                            e.stopPropagation();
                            setRenamingId(variant.id);
                            setRenameDraft(variant.label);
                          }
                        }}
                      >
                        <span className={`dw-variant-dot${isSaved ? ' dw-variant-dot--saved' : ''}`} />
                        <span className="dw-variant-label">{variant.label}</span>
                        {variant.modified ? (
                          <span
                            className="dw-variant-modified-dot"
                            title="Edited live"
                          />
                        ) : null}
                        {active ? (
                          <span className="dw-states-menu-check">
                            <IconCheck />
                          </span>
                        ) : null}
                      </button>
                    )}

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
                            setMenuOpen(false);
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
                  </div>
                );
              })}
            </div>

            {props.supportsSave ? (
              <div className="dw-states-menu-foot">
                {adding ? (
                  <div className="dw-states-menu-add-form" data-testid="save-variant-form">
                    <input
                      type="text"
                      className="dw-insp-text"
                      value={draftName}
                      placeholder="New variant name…"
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

      {flagVariants.length > 0 ? (
        <div className="dw-variant-chip-list dw-variant-chip-list--flags" data-testid="variant-flags-list">
          {flagVariants.map((flag) => {
            const active = Boolean(flag.active);
            const triggerBadge = flag.triggers?.[0] ?? null;
            return (
              <button
                key={flag.id}
                type="button"
                aria-pressed={active}
                title={
                  flag.triggers?.length
                    ? `${flag.label} · trigger: ${flag.triggers.join(', ')}`
                    : flag.label
                }
                className={`dw-variant-chip${active ? ' dw-variant-chip--active' : ''}`}
                data-testid={`variant-flag-${flag.id}`}
                onClick={() => props.onToggleVariant?.(flag.id, !active, null)}
              >
                <span className="dw-variant-chip-plus" aria-hidden="true">
                  {active ? '✓' : '+'}
                </span>
                <span>{flag.label}</span>
                {triggerBadge ? (
                  <span className="dw-variant-chip-trigger">{triggerBadge}</span>
                ) : null}
              </button>
            );
          })}
        </div>
      ) : null}
    </section>
  );
}
