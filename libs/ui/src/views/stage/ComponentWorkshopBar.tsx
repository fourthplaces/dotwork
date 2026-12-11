import { useState } from 'react';
import {
  IconArrowLeft,
  IconChevronRight,
  IconComponent,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  StageToolSep,
  StageToolbarPill,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

export type WorkshopExclusiveGroup = {
  group: string;
  states: string[];
  derived?: boolean;
};

export type WorkshopFlagVariant = {
  name: string;
  derived?: boolean;
  triggers?: string[];
};

export type ComponentWorkshopBarProps = {
  /** When true, seats inline inside the unified Top Bar (`topBar` slot) without rendering a second stacked bar or viewport frame. */
  inline?: boolean;
  rootLabel: string;
  componentName: string;
  usageCount: number;
  readOnly?: boolean;
  exclusiveGroups: WorkshopExclusiveGroup[];
  flags: WorkshopFlagVariant[];
  activeVariants: string[];
  viewMode: 'context' | 'isolated';
  supportsViewToggle: boolean;
  canAddVariant: boolean;
  onBack: () => void;
  onResetVariants: () => void;
  onToggleVariant: (
    name: string,
    options?: { stack?: boolean; exclusiveGroupStates?: string[] },
  ) => void;
  onAddVariant?: (rawLabel: string) => void;
  onChangeViewMode?: (mode: 'context' | 'isolated') => void;
};

/**
 * Floating Framer-style Component Workshop HUD bar + violet stage boundary ring.
 * Pure presentational view in `@dotwork/ui` — zero store imports, zero engine branching.
 */
export function ComponentWorkshopBar(props: ComponentWorkshopBarProps) {
  const [addingVariant, setAddingVariant] = useState(false);
  const [variantDraft, setVariantDraft] = useState('');

  const isIsolated = props.viewMode === 'isolated';
  const isBaseActive = props.activeVariants.length === 0;

  const commitNewVariant = () => {
    const trimmed = variantDraft.trim();
    if (trimmed && props.onAddVariant) {
      props.onAddVariant(trimmed);
    }
    setAddingVariant(false);
    setVariantDraft('');
  };

  return (
    <>
      {!props.inline ? (
        <div
          aria-hidden="true"
          className="dw-workshop-frame"
          data-testid="component-workshop-frame"
        />
      ) : null}
      <StageToolbarPill
        className={props.inline ? 'dw-workshop-bar dw-workshop-bar--inline' : 'dw-workshop-bar'}
        root={{
          'data-testid': 'component-workshop-bar',
          onPointerDown: (e) => e.stopPropagation(),
          onMouseDown: (e) => e.stopPropagation(),
          onClick: (e) => e.stopPropagation(),
        }}
      >
        <button
          type="button"
          className="dw-workshop-back"
          data-testid="workshop-back-btn"
          title="Return to Scene (Esc)"
          onClick={() => {
            setAddingVariant(false);
            setVariantDraft('');
            props.onBack();
          }}
        >
          <IconArrowLeft size="xs" />
          <span>{props.rootLabel}</span>
        </button>

        <span className="dw-workshop-crumb-sep" aria-hidden="true" style={{ display: 'inline-flex' }}>
          <IconChevronRight size="xs" />
        </span>

        <span className="dw-workshop-title" data-testid="workshop-component-title">
          <span className="dw-workshop-glyph" aria-hidden="true" style={{ display: 'inline-flex' }}>
            <IconComponent size="xs" />
          </span>
          <span>{props.componentName}</span>
          {props.usageCount > 0 ? (
            <span className="dw-workshop-count">{props.usageCount}×</span>
          ) : null}
        </span>

        <StageToolSep root={{ 'aria-hidden': true }} />

        <div
          role="tablist"
          aria-label={`${props.componentName} variants`}
          className="dw-workshop-variants"
          data-testid="workshop-variant-strip"
        >
          <button
            type="button"
            role="tab"
            aria-selected={isBaseActive}
            className={`dw-workshop-pill${isBaseActive ? ' dw-workshop-pill--active' : ''}`}
            data-testid="workshop-variant-base"
            onClick={props.onResetVariants}
          >
            Base
          </button>

          {props.exclusiveGroups.map((grp) => (
            <div
              key={grp.group}
              role="radiogroup"
              aria-label={`${grp.group} variants`}
              className="dw-workshop-group"
              data-testid={`workshop-variant-group-${grp.group}`}
            >
              {grp.states.map((st) => {
                const active = props.activeVariants.includes(st);
                return (
                  <button
                    key={st}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`dw-workshop-pill dw-workshop-pill--seg${active ? ' dw-workshop-pill--active' : ''}${grp.derived ? ' dw-workshop-pill--derived' : ''}`}
                    data-testid={`workshop-variant-${st}`}
                    disabled={Boolean(grp.derived)}
                    title={
                      grp.derived
                        ? `${st} (computed automatically from props)`
                        : `Switch ${grp.group} to ${st}`
                    }
                    onClick={() =>
                      props.onToggleVariant(st, { exclusiveGroupStates: grp.states })
                    }
                  >
                    {st}
                  </button>
                );
              })}
            </div>
          ))}

          {props.flags.map((v) => {
            const active = props.activeVariants.includes(v.name);
            return (
              <button
                key={v.name}
                type="button"
                role="tab"
                aria-selected={active}
                className={`dw-workshop-pill${active ? ' dw-workshop-pill--active' : ''}${v.derived ? ' dw-workshop-pill--derived' : ''}`}
                data-testid={`workshop-variant-${v.name}`}
                disabled={Boolean(v.derived)}
                title={
                  v.derived
                    ? `${v.name} (computed automatically from props)`
                    : `Click to preview ${props.componentName} · ${v.name} (⌘/Shift-click to combine)`
                }
                onClick={(e) =>
                  props.onToggleVariant(v.name, {
                    stack: e.metaKey || e.ctrlKey || e.shiftKey,
                  })
                }
              >
                <span>{v.name}</span>
                {v.derived ? <span className="dw-workshop-auto">auto</span> : null}
              </button>
            );
          })}

          {props.canAddVariant && !props.readOnly && props.onAddVariant ? (
            addingVariant ? (
              <form
                className="dw-workshop-add-form"
                onSubmit={(e) => {
                  e.preventDefault();
                  commitNewVariant();
                }}
              >
                <input
                  type="text"
                  autoFocus
                  placeholder="stormy…"
                  value={variantDraft}
                  className="dw-workshop-add-input"
                  data-testid="workshop-add-variant-input"
                  onChange={(e) => setVariantDraft(e.target.value)}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === 'Escape') {
                      e.preventDefault();
                      setAddingVariant(false);
                      setVariantDraft('');
                    }
                  }}
                />
                <button
                  type="submit"
                  className="dw-workshop-add-confirm"
                  data-testid="workshop-add-variant-confirm"
                >
                  Add
                </button>
              </form>
            ) : (
              <button
                type="button"
                className="dw-workshop-add-btn"
                data-testid="workshop-add-variant-btn"
                title={`Add a new variant to ${props.componentName}`}
                onClick={() => setAddingVariant(true)}
              >
                + Variant
              </button>
            )
          ) : null}
        </div>

        {props.supportsViewToggle && props.onChangeViewMode ? (
          <>
            <StageToolSep root={{ 'aria-hidden': true }} />
            <div
              role="radiogroup"
              aria-label="Workshop view mode"
              className="dw-workshop-mode"
              data-testid="workshop-mode-toggle"
            >
              <button
                type="button"
                role="radio"
                aria-checked={!isIsolated}
                className={`dw-workshop-mode-btn${!isIsolated ? ' dw-workshop-mode-btn--context' : ''}`}
                data-testid="workshop-mode-context"
                onClick={() => {
                  if (isIsolated) props.onChangeViewMode?.('context');
                }}
              >
                In Context
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={isIsolated}
                className={`dw-workshop-mode-btn${isIsolated ? ' dw-workshop-mode-btn--isolate' : ''}`}
                data-testid="workshop-mode-isolate"
                onClick={() => {
                  if (!isIsolated) props.onChangeViewMode?.('isolated');
                }}
              >
                Isolate
              </button>
            </div>
          </>
        ) : null}
      </StageToolbarPill>
    </>
  );
}
