import { useState } from 'react';
import type { BoardCanvasItem, LayerNode } from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import { IconChevron, IconEye, IconHome, IconPanelLeft, IconPlus, IconTrash } from '../../primitives/Icons.tsx';

export type LeftEntityItem = {
  id: string;
  name: string;
  color: string;
  dots: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  bodyShape: string | null;
  renderMode?: 'plane' | 'particles' | 'primitive';
  hidden: boolean;
  selected: boolean;
  focused: boolean;
};

export type LeftEntitiesPanelProps = {
  open: boolean;
  projectTitle: string;
  focusedEntityName: string | null;
  entities: LeftEntityItem[];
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
    kind: e.renderMode === 'plane' ? 'plane' : 'entity',
    badge: e.renderMode === 'plane' ? 'Plane' : null,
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

export function LeftEntitiesPanel(props: LeftEntitiesPanelProps) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});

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

      {props.focusedEntityName ? (
        <div className="dw-focus-banner">
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {props.focusedEntityName}
          </span>
          <button type="button" className="dw-pill-btn" onClick={props.onExitFocus}>
            Exit
          </button>
        </div>
      ) : null}

      <div className="dw-section-label dw-section-label--action">
        <span>Layers</span>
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

      <div className="dw-entity-list" data-testid={hasRealCanvases ? 'canvases-list' : 'entities-list'}>
        {frames.map((frame) => {
          const canvasExpanded = !collapsed[`canvas:${frame.id}`];
          const byId = new Map(frame.layers.map((l) => [l.id, l]));
          const hasAnyNested = frame.layers.some((l) => l.hasChildren || (l.indent ?? 0) > 0);

          const isHiddenByCollapse = (layer: LayerNode): boolean => {
            let pid = layer.parentId ?? null;
            while (pid) {
              if (collapsed[`${frame.id}:${pid}`]) return true;
              pid = byId.get(pid)?.parentId ?? null;
            }
            return false;
          };

          const visibleLayers = frame.layers.filter((l) => !isHiddenByCollapse(l));

          return (
            <div key={frame.id} className="dw-canvas-group">
              <div
                role="button"
                tabIndex={0}
                className={`dw-entity-row dw-canvas-row${frame.selected && frame.isRealCanvas ? ' dw-entity-row--selected' : ''}`}
                data-testid={frame.isRealCanvas ? `canvas-row-${frame.id}` : 'scene-canvas-root'}
                aria-selected={frame.selected}
                onClick={() => {
                  if (frame.isRealCanvas) props.onSelectCanvas?.(frame.id);
                  else toggleCollapse(`canvas:${frame.id}`);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    if (frame.isRealCanvas) props.onSelectCanvas?.(frame.id);
                    else toggleCollapse(`canvas:${frame.id}`);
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
                <span className="dw-canvas-glyph" aria-hidden="true" />
                <span className="dw-entity-name">{frame.title}</span>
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
                    ⧉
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

              {canvasExpanded
                ? visibleLayers.map((layer) => {
                    const isEntityKind = layer.kind === 'entity' || layer.kind === 'plane';
                    const depth =
                      typeof layer.indent === 'number'
                        ? layer.indent + 1
                        : layer.parentId
                          ? 2
                          : 1;
                    const layerKey = `${frame.id}:${layer.id}`;
                    const layerExpanded = !collapsed[layerKey];
                    const rowCls = [
                      'dw-entity-row',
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
                        style={{ paddingLeft: `${9 + depth * 14}px` }}
                        data-testid={
                          frame.isRealCanvas
                            ? `canvas-layer-${frame.id}-${layer.id}`
                            : undefined
                        }
                        data-entity-id={isEntityKind ? layer.id : undefined}
                        data-indent={isEntityKind ? (layer.indent ?? 0) : undefined}
                        data-layer-kind={layer.kind}
                        aria-selected={Boolean(layer.selected)}
                        onMouseEnter={isEntityKind ? () => props.onHoverEntity(layer.id) : undefined}
                        onMouseLeave={isEntityKind ? () => props.onHoverEntity(null) : undefined}
                        onClick={handleRowClick}
                        onDoubleClick={
                          isEntityKind && layer.focusable
                            ? () => props.onToggleFocus(layer.id)
                            : undefined
                        }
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

                        {isEntityKind ? (
                          <span
                            className="dw-entity-dot"
                            style={{ background: layer.color || '#e8c47a' }}
                          />
                        ) : (
                          <span
                            className={`dw-layer-glyph dw-layer-glyph--${layer.kind}`}
                            aria-hidden="true"
                          />
                        )}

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
                      </div>
                    );
                  })
                : null}
            </div>
          );
        })}
      </div>
    </FloatingPanel>
  );
}
