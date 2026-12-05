import { useEffect, useRef, useState } from 'react';
import type { BoardCanvasItem, LayerNode } from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import { IconCheck, IconChevron, IconEye, IconHome, IconPanelLeft, IconPlus, IconTrash } from '../../primitives/Icons.tsx';

export type LeftEngineOption = {
  id: string;
  label: string;
};

export type LeftSidebarSectionItem = {
  id: string;
  label: string;
  index?: number;
  active: boolean;
  modified?: boolean;
};

export type LeftSidebarSection = {
  id: string;
  title: string;
  items: LeftSidebarSectionItem[];
  onSelect: (item: LeftSidebarSectionItem) => void;
  onSpawnAsCanvas?: (item: LeftSidebarSectionItem) => void;
};

export type LeftEntityItem = {
  id: string;
  name: string;
  color: string;
  dots?: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  kind?: LayerNode['kind'];
  badge?: string | null;
  bodyShape?: string | null;
  renderMode?: string;
  hidden: boolean;
  selected: boolean;
  focused: boolean;
};

export type LeftEntitiesPanelProps = {
  open: boolean;
  projectTitle: string;
  focusedEntityName: string | null;
  entities: LeftEntityItem[];
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  onSelectEngine?: (engineId: string) => void;
  /** Engine-exposed navigable sections rendered agnostically above Layers (e.g. Scenes, Presets, Cameras). */
  sections?: LeftSidebarSection[];
  canvases?: BoardCanvasItem[];
  activeCanvasId?: string | null;
  onAddCanvas?: () => void;
  onDuplicateCanvas?: (id: string) => void;
  onSelectCanvas?: (id: string) => void;
  onRemoveCanvas?: (id: string) => void;
  onToggleCanvasLayer?: (canvasId: string, layerId: string) => void;
  onActivateCanvasLayer?: (canvasId: string, layerId: string) => void;
  onToggleOpen: () => void;
  onBackHome?: () => void;
  onExitFocus: () => void;
  onSelectEntity: (id: string) => void;
  onDeselectEntity?: () => void;
  onHoverEntity: (id: string | null) => void;
  onToggleFocus: (id: string) => void;
  onToggleVisibility: (id: string) => void;
  onDeleteEntity: (id: string) => void;
};

function entitiesToLayerNodes(entities: LeftEntityItem[]): LayerNode[] {
  return entities.map((e) => ({
    id: e.id,
    parentId: e.parentId ?? null,
    name: e.name,
    kind: e.kind ?? (e.renderMode === 'plane' ? 'plane' : 'entity'),
    badge: e.badge ?? (e.renderMode === 'plane' ? 'Plane' : null),
    color: e.color,
    indent: e.indent,
    hasChildren: e.hasChildren,
    hidden: e.hidden,
    selected: e.selected,
    focused: e.focused,
    toggleable: true,
    focusable: true,
    deletable: true,
  }));
}

function LayerKindIcon(props: { kind: LayerNode['kind']; color?: string | null; isFrame?: boolean }) {
  if (props.isFrame) {
    return (
      <span className="dw-layer-icon dw-layer-icon--frame" aria-hidden="true">
        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
          <rect x="2.5" y="2.5" width="11" height="11" rx="2.5" />
          <path d="M5.5 2.5v11M2.5 6h11" opacity="0.45" />
        </svg>
      </span>
    );
  }
  switch (props.kind) {
    case 'plane':
      return (
        <span className="dw-layer-icon dw-layer-icon--plane" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.2" y="3" width="11.6" height="10" rx="2" />
            <circle cx="6" cy="6.6" r="1.1" fill="currentColor" stroke="none" />
            <path d="M3.2 11.4 6.8 8.2l2.4 2.1 1.6-1.4 2.1 2.5" />
          </svg>
        </span>
      );
    case 'state':
      return (
        <span className="dw-layer-icon dw-layer-icon--state" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <path d="M8 2.2 13.5 8 8 13.8 2.5 8 8 2.2Z" />
          </svg>
        </span>
      );
    case 'pass':
      return (
        <span className="dw-layer-icon dw-layer-icon--pass" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <path d="M2.5 6 8 3l5.5 3L8 9 2.5 6Z" />
            <path d="M2.5 9.8 8 12.8l5.5-3" opacity="0.65" />
          </svg>
        </span>
      );
    case 'input':
    case 'mask':
      return (
        <span className="dw-layer-icon dw-layer-icon--mask" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <circle cx="8" cy="8" r="5.2" />
            <path d="M8 2.8A5.2 5.2 0 0 1 8 13.2Z" fill="currentColor" opacity="0.35" stroke="none" />
          </svg>
        </span>
      );
    default:
      return (
        <span className="dw-layer-icon dw-layer-icon--entity" aria-hidden="true">
          <span
            className="dw-entity-swatch"
            style={{ background: props.color || '#e8c47a' }}
          />
        </span>
      );
  }
}

export function LeftEntitiesPanel(props: LeftEntitiesPanelProps) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [engineMenuOpen, setEngineMenuOpen] = useState(false);
  const engineMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!engineMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (engineMenuRef.current && !engineMenuRef.current.contains(e.target as Node)) {
        setEngineMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setEngineMenuOpen(false);
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [engineMenuOpen]);

  if (!props.open) {
    return (
      <div className="dw-panel-reveal dw-panel-reveal--left">
        {props.onBackHome ? (
          <IconButton title="Home" onClick={props.onBackHome}>
            <IconHome />
          </IconButton>
        ) : null}
        <IconButton title="Show layers (⌘[)" onClick={props.onToggleOpen}>
          <IconPanelLeft />
        </IconButton>
      </div>
    );
  }

  const toggleCollapse = (id: string) => {
    setCollapsed((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  // Single unified BoardFrame -> LayerNode[] tree across every engine
  const hasRealCanvases = Boolean(props.canvases && props.canvases.length > 0);
  const entityOverlay = new Map(props.entities.map((e) => [e.id, e]));

  const frames: Array<{
    id: string;
    title: string;
    isRealCanvas: boolean;
    selected: boolean;
    layers: LayerNode[];
  }> = hasRealCanvases
    ? props.canvases!.map((c) => {
        const isActive = c.id === props.activeCanvasId;
        const rawLayers = c.layers ?? [];
        const hasEntityLayers = rawLayers.some((l) => l.kind === 'entity' || l.kind === 'plane');
        const layers: LayerNode[] =
          isActive && props.entities.length > 0 && (hasEntityLayers || rawLayers.length === 0)
            ? entitiesToLayerNodes(props.entities)
            : rawLayers.map((l) => {
                const ent = entityOverlay.get(l.id);
                if (!ent) return l;
                return {
                  ...l,
                  name: ent.name,
                  color: ent.color,
                  hidden: ent.hidden,
                  selected: isActive && ent.selected,
                  focused: isActive && ent.focused,
                  deletable: true,
                };
              });
        return {
          id: c.id,
          title: c.title,
          isRealCanvas: true,
          selected: isActive,
          layers,
        };
      })
    : [
        {
          id: 'scene:root',
          title: props.projectTitle,
          isRealCanvas: false,
          selected: true,
          layers: entitiesToLayerNodes(props.entities),
        },
      ];

  return (
    <FloatingPanel side="left" ariaLabel="Layers">
      <div className="dw-panel-head">
        {props.onBackHome ? (
          <button
            type="button"
            className="dw-panel-collapse"
            title="Home"
            aria-label="Home"
            data-testid="home-btn"
            onClick={props.onBackHome}
          >
            <IconHome />
          </button>
        ) : null}
        <span className="dw-panel-title">{props.projectTitle}</span>
        <button
          type="button"
          className="dw-panel-collapse"
          title="Hide layers (⌘[)"
          data-testid="toggle-left-panel"
          onClick={props.onToggleOpen}
        >
          <IconPanelLeft />
        </button>
      </div>

      {props.engines && props.engines.length > 0 ? (
        <section className="dw-left-section dw-engine-section" data-testid="left-engine-section">
          <div className="dw-section-label">
            <span>Engine</span>
          </div>
          <div className="dw-states-dropdown" ref={engineMenuRef}>
            {(() => {
              const activeEngine =
                props.engines.find((e) => e.id === props.activeEngineId) ?? props.engines[0];
              return (
                <>
                  <button
                    type="button"
                    className={`dw-states-trigger${engineMenuOpen ? ' dw-states-trigger--open' : ''}`}
                    aria-haspopup="listbox"
                    aria-expanded={engineMenuOpen}
                    aria-label="Rendering engine"
                    data-testid="left-engine-trigger"
                    onClick={() => setEngineMenuOpen((v) => !v)}
                  >
                    <span className="dw-states-trigger-left">
                      <span className="dw-variant-dot" />
                      <span className="dw-states-trigger-label">
                        {activeEngine?.label ?? 'Engine'}
                      </span>
                    </span>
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
                        transform: engineMenuOpen ? 'rotate(180deg)' : 'rotate(0deg)',
                        transition: 'transform 120ms ease',
                        flexShrink: 0,
                      }}
                    >
                      <path d="M4 6.2L8 10.2L12 6.2" />
                    </svg>
                  </button>

                  {engineMenuOpen ? (
                    <div
                      className="dw-states-menu"
                      role="listbox"
                      aria-label="Rendering engines"
                      data-testid="left-engine-menu"
                    >
                      <div className="dw-states-menu-list">
                        {props.engines.map((eng) => {
                          const isActive = eng.id === activeEngine?.id;
                          return (
                            <button
                              key={eng.id}
                              type="button"
                              role="option"
                              aria-selected={isActive}
                              className={`dw-states-menu-item${isActive ? ' dw-states-menu-item--active' : ''}`}
                              data-testid={`left-engine-option-${eng.id}`}
                              onClick={() => {
                                setEngineMenuOpen(false);
                                if (!isActive) props.onSelectEngine?.(eng.id);
                              }}
                            >
                              <span className="dw-states-menu-item-main">
                                <span className="dw-variant-dot" />
                                <span className="dw-variant-label">{eng.label}</span>
                              </span>
                              {isActive ? (
                                <span className="dw-states-menu-check">
                                  <IconCheck />
                                </span>
                              ) : null}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}
                </>
              );
            })()}
          </div>
        </section>
      ) : null}

      {props.focusedEntityName ? (
        <div className="dw-focus-banner" title="Release I to return to the full scene">
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            Isolated: {props.focusedEntityName}
          </span>
          <button type="button" className="dw-pill-btn" onClick={props.onExitFocus}>
            Exit
          </button>
        </div>
      ) : null}

      {(props.sections ?? [])
        .filter((sec) => sec.items.length > 0)
        .map((sec) => {
          const secCollapsed = Boolean(collapsed[`sec:${sec.id}`]);
          return (
            <section
              key={sec.id}
              className="dw-left-nav-section"
              data-testid={`left-section-${sec.id}`}
              aria-label={sec.title}
            >
              <button
                type="button"
                className="dw-section-label dw-nav-section-head"
                aria-expanded={!secCollapsed}
                onClick={() => toggleCollapse(`sec:${sec.id}`)}
              >
                <span className="dw-layers-head-left">
                  <span className="dw-nav-section-chevron" aria-hidden="true">
                    <IconChevron open={!secCollapsed} />
                  </span>
                  <span>{sec.title}</span>
                  <span className="dw-layers-count">{sec.items.length}</span>
                </span>
              </button>

              {!secCollapsed ? (
                <div
                  className="dw-nav-section-list"
                  role="listbox"
                  aria-label={sec.title}
                  data-testid={`left-section-list-${sec.id}`}
                >
                  {sec.items.map((item, i) => (
                    <div
                      key={item.id}
                      role="option"
                      tabIndex={0}
                      aria-selected={item.active}
                      className={`dw-entity-row dw-nav-item-row${item.active ? ' dw-entity-row--selected dw-nav-item-row--active' : ''}`}
                      data-testid={`left-section-item-${sec.id}-${item.id}`}
                      title={item.label}
                      onClick={() => sec.onSelect(item)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          sec.onSelect(item);
                        }
                      }}
                    >
                      <span className="dw-nav-item-index">{(item.index ?? i) + 1}</span>
                      <span className="dw-entity-name">{item.label}</span>
                      {item.modified ? (
                        <span className="dw-variant-modified-dot" title="Edited live" />
                      ) : null}
                      {sec.onSpawnAsCanvas ? (
                        <span className="dw-entity-actions">
                          <button
                            type="button"
                            className="dw-entity-eye"
                            title={`Open "${item.label}" as sibling canvas`}
                            aria-label={`Open ${item.label} as canvas`}
                            data-testid={`left-section-spawn-${sec.id}-${item.id}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              sec.onSpawnAsCanvas!(item);
                            }}
                          >
                            <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                              <rect x="5.5" y="5.5" width="8" height="8" rx="1.6" />
                              <path d="M10.5 5.5V3.9A1.4 1.4 0 0 0 9.1 2.5H3.9A1.4 1.4 0 0 0 2.5 3.9v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
                            </svg>
                          </button>
                        </span>
                      ) : null}
                    </div>
                  ))}
                </div>
              ) : null}
            </section>
          );
        })}

      <div className="dw-section-label dw-section-label--action dw-layers-head">
        <span className="dw-layers-head-left">
          <span>Layers</span>
          {frames.reduce((sum, f) => sum + f.layers.length, 0) > 0 ? (
            <span className="dw-layers-count">
              {frames.reduce((sum, f) => sum + f.layers.length, 0)}
            </span>
          ) : null}
        </span>
        {hasRealCanvases && props.onAddCanvas ? (
          <button
            type="button"
            className="dw-section-add-btn"
            title="Add canvas"
            aria-label="Add canvas"
            data-testid="add-canvas-btn"
            onClick={props.onAddCanvas}
          >
            <IconPlus />
          </button>
        ) : null}
      </div>

      <div
        className="dw-entity-list"
        data-testid={hasRealCanvases ? 'canvases-list' : 'entities-list'}
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            props.onDeselectEntity?.();
          }
        }}
      >
        {frames.map((frame) => {
          const canvasExpanded = !collapsed[`canvas:${frame.id}`];
          const byId = new Map(frame.layers.map((l) => [l.id, l]));
          const hasAnyNested = frame.layers.some((l) => l.hasChildren || (l.indent ?? 0) > 0);
          const hasSelectedLayer = frame.layers.some((l) => Boolean(l.selected));
          const canvasRowSelected = frame.selected && !hasSelectedLayer;

          const isHiddenByCollapse = (layer: LayerNode): boolean => {
            let pid = layer.parentId ?? null;
            while (pid) {
              if (collapsed[`${frame.id}:${pid}`]) return true;
              pid = byId.get(pid)?.parentId ?? null;
            }
            return false;
          };

          const visibleLayers = frame.layers.filter((l) => !isHiddenByCollapse(l));

          const showCanvasWrapper = frames.length > 1 || visibleLayers.length === 0;

          return (
            <div key={frame.id} className="dw-canvas-group">
              {showCanvasWrapper ? (
                <div
                  role="button"
                  tabIndex={0}
                  className={`dw-entity-row dw-canvas-row${canvasRowSelected ? ' dw-entity-row--selected' : ''}`}
                  data-testid={frame.isRealCanvas ? `canvas-row-${frame.id}` : 'scene-canvas-root'}
                  aria-selected={canvasRowSelected}
                  onClick={() => {
                    if (frame.isRealCanvas) {
                      props.onSelectCanvas?.(frame.id);
                      props.onDeselectEntity?.();
                    } else {
                      props.onDeselectEntity?.();
                    }
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      if (frame.isRealCanvas) {
                        props.onSelectCanvas?.(frame.id);
                        props.onDeselectEntity?.();
                      } else {
                        props.onDeselectEntity?.();
                      }
                    }
                  }}
                >
                  {frame.layers.length > 0 ? (
                    <button
                      type="button"
                      className="dw-entity-chevron"
                      title={canvasExpanded ? 'Collapse canvas' : 'Expand canvas'}
                      aria-expanded={canvasExpanded}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleCollapse(`canvas:${frame.id}`);
                      }}
                    >
                      <IconChevron open={canvasExpanded} />
                    </button>
                  ) : (
                    <span className="dw-entity-chevron-spacer" aria-hidden="true" />
                  )}
                  <LayerKindIcon kind="entity" isFrame />
                  <span className="dw-entity-name dw-canvas-name">{frame.title}</span>
                  {frame.isRealCanvas && props.onDuplicateCanvas ? (
                    <button
                      type="button"
                      className="dw-entity-eye"
                      title={`Duplicate ${frame.title}`}
                      aria-label={`Duplicate ${frame.title}`}
                      data-testid={`duplicate-canvas-${frame.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onDuplicateCanvas!(frame.id);
                      }}
                    >
                      <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                        <rect x="5.5" y="5.5" width="8" height="8" rx="1.6" />
                        <path d="M10.5 5.5V3.9A1.4 1.4 0 0 0 9.1 2.5H3.9A1.4 1.4 0 0 0 2.5 3.9v5.2a1.4 1.4 0 0 0 1.4 1.4h1.6" />
                      </svg>
                    </button>
                  ) : null}
                  {frame.isRealCanvas && frames.length > 1 && props.onRemoveCanvas ? (
                    <button
                      type="button"
                      className="dw-entity-del"
                      title={`Delete ${frame.title}`}
                      aria-label={`Delete ${frame.title}`}
                      data-testid={`delete-canvas-${frame.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onRemoveCanvas!(frame.id);
                      }}
                    >
                      <IconTrash />
                    </button>
                  ) : null}
                </div>
              ) : null}

              {(canvasExpanded || !showCanvasWrapper) && visibleLayers.length > 0 ? (
                <div className={showCanvasWrapper ? 'dw-layer-children' : 'dw-layer-flat'}>
                {visibleLayers.map((layer) => {
                    const isEntityKind = layer.kind === 'entity' || layer.kind === 'plane';
                    const nestedLevel =
                      typeof layer.indent === 'number'
                        ? layer.indent
                        : layer.parentId
                          ? 1
                          : 0;
                    const layerKey = `${frame.id}:${layer.id}`;
                    const layerExpanded = !collapsed[layerKey];
                    const rowCls = [
                      'dw-entity-row',
                      'dw-layer-child-row',
                      !isEntityKind ? 'dw-layer-row' : '',
                      layer.selected ? 'dw-entity-row--selected' : '',
                      layer.hidden ? 'dw-entity-row--dim' : '',
                    ]
                      .filter(Boolean)
                      .join(' ');

                    const handleRowClick = () => {
                      if (frame.isRealCanvas && !frame.selected) {
                        props.onSelectCanvas?.(frame.id);
                      }
                      if (isEntityKind) {
                        props.onSelectEntity(layer.id);
                      } else if (layer.kind === 'state' && props.onActivateCanvasLayer) {
                        props.onActivateCanvasLayer(frame.id, layer.id);
                      } else if (frame.isRealCanvas) {
                        props.onSelectCanvas?.(frame.id);
                      }
                    };

                    return (
                      <div
                        key={layerKey}
                        role="button"
                        tabIndex={0}
                        className={rowCls}
                        style={{ paddingLeft: `${8 + nestedLevel * 14}px` }}
                        data-testid={
                          frame.isRealCanvas
                            ? `canvas-layer-${frame.id}-${layer.id}`
                            : undefined
                        }
                        data-entity-id={isEntityKind ? layer.id : undefined}
                        data-indent={isEntityKind ? (layer.indent ?? 0) : undefined}
                        data-layer-kind={layer.kind}
                        aria-selected={Boolean(layer.selected)}
                        title={
                          isEntityKind && layer.selected
                            ? `${layer.name} · Hold I to isolate`
                            : layer.name
                        }
                        onMouseEnter={isEntityKind ? () => props.onHoverEntity(layer.id) : undefined}
                        onMouseLeave={isEntityKind ? () => props.onHoverEntity(null) : undefined}
                        onClick={handleRowClick}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault();
                            handleRowClick();
                          }
                        }}
                      >
                        {isEntityKind && hasAnyNested ? (
                          layer.hasChildren ? (
                            <button
                              type="button"
                              className="dw-entity-chevron"
                              title={layerExpanded ? 'Collapse' : 'Expand'}
                              aria-expanded={layerExpanded}
                              onClick={(e) => {
                                e.stopPropagation();
                                toggleCollapse(layerKey);
                              }}
                            >
                              <IconChevron open={layerExpanded} />
                            </button>
                          ) : (
                            <span className="dw-entity-chevron-spacer" aria-hidden="true" />
                          )
                        ) : null}

                        <LayerKindIcon kind={layer.kind} color={layer.color} />

                        <span className="dw-entity-name">{layer.name}</span>

                        {layer.badge ? (
                          <span
                            className={`dw-entity-mode-pill dw-layer-badge--${layer.kind}`}
                            title={
                              layer.kind === 'state'
                                ? `Click to toggle ${layer.name} state`
                                : layer.badge
                            }
                          >
                            {layer.badge}
                          </span>
                        ) : null}

                        <span className="dw-entity-actions">
                          {layer.toggleable ? (
                            <button
                              type="button"
                              className="dw-entity-eye"
                              title={layer.hidden ? `Show ${layer.name}` : `Hide ${layer.name}`}
                              aria-label={layer.hidden ? `Show ${layer.name}` : `Hide ${layer.name}`}
                              data-testid={
                                frame.isRealCanvas
                                  ? `toggle-layer-${frame.id}-${layer.id}`
                                  : undefined
                              }
                              onClick={(e) => {
                                e.stopPropagation();
                                if (isEntityKind) {
                                  props.onToggleVisibility(layer.id);
                                } else {
                                  props.onToggleCanvasLayer?.(frame.id, layer.id);
                                }
                              }}
                            >
                              <IconEye hidden={Boolean(layer.hidden)} />
                            </button>
                          ) : null}

                          {isEntityKind && layer.deletable ? (
                            <button
                              type="button"
                              className="dw-entity-del"
                              title={`Delete ${layer.name}`}
                              aria-label={`Delete ${layer.name}`}
                              data-testid={`delete-entity-${layer.id}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                props.onDeleteEntity(layer.id);
                              }}
                            >
                              <IconTrash />
                            </button>
                          ) : null}
                        </span>
                      </div>
                    );
                  })}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </FloatingPanel>
  );
}
