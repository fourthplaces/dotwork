import { useEffect, useState } from 'react';
import type { VariantItem } from '@dotwork/stage-protocol';
import { IconPlus, IconTrash } from '../../primitives/Icons.tsx';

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
  transitionSummary?: string | null;
  onTogglePopover: (popover: 'explore' | 'transition') => void;
  onSelectVariant: (variantIndex: number, variantId: string) => void;
  onSaveCurrentVariant: (label?: string) => void;
  onRenameVariant?: (variantId: string, label: string) => void;
  onRemoveVariant: (variantId: string) => void;
  onOpenVariantAsCanvas: (variantId: string) => void;
};

export function StatesSection(props: StatesSectionProps) {
  const [adding, setAdding] = useState(false);
  const [draftName, setDraftName] = useState('');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');

  useEffect(() => {
    if (renamingId && !props.variants.some((v) => v.id === renamingId)) {
      setRenamingId(null);
      setRenameDraft('');
    }
  }, [renamingId, props.variants]);

  const isInheritedTransition = Boolean(
    props.transitionSummary && props.transitionSummary.startsWith('Inherit'),
  );
  const transitionTrigger = props.transitionSummary ? (
    <button
      type="button"
      className={`dw-transition-trigger${props.activePopover === 'transition' ? ' dw-transition-trigger--active' : ''}${isInheritedTransition ? ' dw-transition-trigger--inherited' : ''}`}
      aria-pressed={props.activePopover === 'transition'}
      data-testid="toggle-transition-popover"
      onClick={() => props.onTogglePopover('transition')}
    >
      <span className="dw-transition-trigger-label">Transition</span>
      <span className="dw-transition-trigger-val">
        {props.transitionSummary}
        <span className="dw-transition-chevron" aria-hidden="true">▸</span>
      </span>
    </button>
  ) : null;

  // Entity-scoped top block: multi-form States (when present) + entity Transition trigger (never Canvas scenes)
  if (props.isEntityScope || (props.entityStates && props.entityStates.options.length > 0)) {
    const hasForms = Boolean(props.entityStates && props.entityStates.options.length > 0);
    if (!hasForms && !transitionTrigger) return null;
    return (
      <section className="dw-insp-section dw-states-section" data-testid="states-section">
        {hasForms && props.entityStates ? (
          <>
            <div className="dw-insp-section-head">
              <span className="dw-insp-section-title">States</span>
              <span className="dw-states-scope-tag">{props.entityStates.scopeLabel}</span>
            </div>
            <div
              className="dw-states-list"
              data-testid="entity-states-list"
              role="radiogroup"
              aria-label={`${props.entityStates.scopeLabel} states`}
            >
              {props.entityStates.options.map((opt) => {
                const active = opt.value === props.entityStates!.activeValue;
                return (
                  <div
                    key={opt.value}
                    className={`dw-variant-row${active ? ' dw-variant-row--active' : ''}`}
                    data-testid={`entity-state-row-${opt.value}`}
                  >
                    <button
                      type="button"
                      role="radio"
                      aria-checked={active}
                      className="dw-variant-select"
                      data-testid={`entity-state-${opt.value}`}
                      onClick={() => props.entityStates!.onSelect(opt.value)}
                    >
                      <span className="dw-variant-dot" />
                      <span className="dw-variant-label">{opt.label}</span>
                    </button>
                  </div>
                );
              })}
            </div>
          </>
        ) : null}
        {transitionTrigger}
      </section>
    );
  }

  const permanentVariants = props.variants.filter((v) => v.lifecycle !== 'ephemeral');
  if (permanentVariants.length === 0 && !props.supportsSave && !props.supportsExplore) {
    return null;
  }

  const commitAdd = () => {
    props.onSaveCurrentVariant(draftName.trim() || undefined);
    setDraftName('');
    setAdding(false);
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
        <span className="dw-insp-section-title">States</span>
        <div className="dw-states-head-actions">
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
          {props.supportsSave ? (
            <button
              type="button"
              className={`dw-states-icon-btn${adding ? ' dw-states-icon-btn--active' : ''}`}
              title="Add State (clone current)"
              aria-label="Add State"
              data-testid="save-current-variant"
              onClick={() => {
                if (adding) commitAdd();
                else setAdding(true);
              }}
            >
              <IconPlus />
            </button>
          ) : null}
        </div>
      </div>

      {adding ? (
        <div className="dw-save-take-bar" data-testid="save-variant-form">
          <input
            type="text"
            className="dw-insp-text"
            value={draftName}
            placeholder="State name (optional)…"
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
      ) : null}

      <div
        className={`dw-states-list${permanentVariants.length > 6 ? ' dw-states-list--scroll' : ''}`}
        data-testid="variants-list"
      >
        {permanentVariants.map((variant, idx) => {
          const active = Boolean(variant.active);
          const isSaved = variant.lifecycle === 'saved';
          const isRenaming = renamingId === variant.id;
          return (
            <div
              key={variant.id}
              className={`dw-variant-row${active ? ' dw-variant-row--active' : ''}`}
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
                  className="dw-variant-select"
                  aria-pressed={active}
                  title={isSaved ? `${variant.label} (double-click to rename)` : variant.label}
                  data-testid={`variant-select-${variant.id}`}
                  onClick={() => props.onSelectVariant(idx, variant.id)}
                  onDoubleClick={() => {
                    if (isSaved && props.onRenameVariant) {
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
                      title="Edited live — click + to save as a new State"
                      data-testid={`variant-modified-${variant.id}`}
                    />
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
                    onClick={() => props.onOpenVariantAsCanvas(variant.id)}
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
                    onClick={() => props.onRemoveVariant(variant.id)}
                  >
                    <IconTrash />
                  </button>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>

      {transitionTrigger}
    </section>
  );
}
