import { useEffect, useMemo, useRef, useState } from 'react';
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

export type LeftAvailableComponent = {
  name: string;
  label: string;
  propCount: number;
  sourceId?: string;
};

export type LeftLayerTreeActions = {
  availableComponents?: LeftAvailableComponent[];
  activeSceneIndex?: number;
  onCreateComponent?: (name: string, rootTag?: string) => void;
  onConvertToComponent?: (nodeId: string, name: string) => void;
  onDetachInstance?: (instanceId: string) => void;
  onConvertToSlot?: (nodeId: string, name: string) => void;
  onAddSlot?: (parentId: string, name: string) => void;
  onInsertIntoSlot?: (instanceId: string, slotName: string, componentName: string) => void;
  onInsertComponent?: (componentName: string, targetParentId?: string) => void;
  onInsertElement?: (tag: string, targetParentId?: string) => void;
  onMoveLayerNode?: (
    nodeId: string,
    targetId: string,
    position: 'before' | 'inside' | 'after',
  ) => void;
  onRenameLayerNode?: (nodeId: string, name: string) => void;
  onDeleteLayerNode?: (nodeId: string) => void;
  onGoToMainComponent?: (componentSourceId: string, componentName: string) => void;
  onSelectSceneIndex?: (sceneIndex: number) => void;
};

export type LeftEntitiesPanelProps = {
  open: boolean;
  projectTitle: string;
  focusedEntityName: string | null;
  entities: LeftEntityItem[];
  /** Unified AST layers tree (Paperclip Components/Instances/Slots/Inserts/Scenes or scene-nested entities). */
  astLayers?: LayerNode[] | null;
  /** Optional Figma/Paperclip AST authoring callbacks (create component, slot, drag-move, rename, context menu). */
  layerActions?: LeftLayerTreeActions;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  onSelectEngine?: (engineId: string) => void;
  /** Engine-exposed navigable sections rendered agnostically above Layers. */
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

function toPascalIdentifier(raw: string, fallback: string): string {
  const cleaned = raw
    .replace(/[^A-Za-z0-9]+/g, ' ')
    .trim()
    .split(/\s+/)
    .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
    .join('');
  return cleaned || fallback;
}

function toCamelIdentifier(raw: string, fallback: string): string {
  const pascal = toPascalIdentifier(raw, fallback);
  return pascal ? pascal[0]!.toLowerCase() + pascal.slice(1) : fallback;
}

function isDescendant(
  byId: Map<string, LayerNode>,
  candidateDescendantId: string,
  ancestorId: string,
): boolean {
  if (candidateDescendantId === ancestorId) return true;
  let cur = byId.get(candidateDescendantId)?.parentId ?? null;
  const seen = new Set<string>();
  while (cur && !seen.has(cur)) {
    if (cur === ancestorId) return true;
    seen.add(cur);
    cur = byId.get(cur)?.parentId ?? null;
  }
  return false;
}

function canAcceptInsideDrop(kind: LayerNode['kind']): boolean {
  return (
    kind === 'component' ||
    kind === 'scene' ||
    kind === 'element' ||
    kind === 'entity' ||
    kind === 'slot' ||
    kind === 'insert'
  );
}

function LayerKindIcon(props: {
  kind: LayerNode['kind'];
  color?: string | null;
  isFrame?: boolean;
  isActiveScene?: boolean;
}) {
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
    case 'component':
      return (
        <span className="dw-layer-icon dw-layer-icon--component" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="currentColor">
            <path d="M8 1.4 10.6 4 8 6.6 5.4 4 8 1.4ZM12 5.4 14.6 8 12 10.6 9.4 8 12 5.4ZM8 9.4 10.6 12 8 14.6 5.4 12 8 9.4ZM4 5.4 6.6 8 4 10.6 1.4 8 4 5.4Z" />
          </svg>
        </span>
      );
    case 'instance':
      return (
        <span className="dw-layer-icon dw-layer-icon--instance" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
            <path d="M8 2.2 13.8 8 8 13.8 2.2 8 8 2.2Z" />
          </svg>
        </span>
      );
    case 'slot':
      return (
        <span className="dw-layer-icon dw-layer-icon--slot" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.5" y="2.5" width="11" height="11" rx="2.2" strokeDasharray="2.6 2.2" />
            <circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none" />
          </svg>
        </span>
      );
    case 'insert':
      return (
        <span className="dw-layer-icon dw-layer-icon--insert" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <path d="M9.5 3.2h2.8a1.2 1.2 0 0 1 1.2 1.2v7.2a1.2 1.2 0 0 1-1.2 1.2H9.5" strokeDasharray="2.2 1.8" />
            <path d="M2.5 8h7.4M7.3 5.4 9.9 8l-2.6 2.6" />
          </svg>
        </span>
      );
    case 'scene':
      return (
        <span
          className={`dw-layer-icon dw-layer-icon--scene${props.isActiveScene ? ' dw-layer-icon--scene-active' : ''}`}
          aria-hidden="true"
        >
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.2" y="3" width="11.6" height="10" rx="2.2" />
            <path d="M6.4 6.1 10.6 8l-4.2 1.9V6.1Z" fill="currentColor" stroke="none" />
          </svg>
        </span>
      );
    case 'element':
      if (props.color) {
        return (
          <span className="dw-layer-icon dw-layer-icon--entity" aria-hidden="true">
            <span className="dw-entity-swatch" style={{ background: props.color }} />
          </span>
        );
      }
      return (
        <span className="dw-layer-icon dw-layer-icon--element" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
            <rect x="3" y="3" width="10" height="10" rx="2" />
          </svg>
        </span>
      );
    case 'text':
      return (
        <span className="dw-layer-icon dw-layer-icon--text" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
            <path d="M3.5 4h9M8 4v8.5M6 12.5h4" />
          </svg>
        </span>
      );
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

type LayerContextMenuState = {
  x: number;
  y: number;
  frameId: string;
  layer: LayerNode;
};

type DropIndicatorState = {
  frameId: string;
  targetId: string;
  position: 'before' | 'inside' | 'after';
};

export function LeftEntitiesPanel(props: LeftEntitiesPanelProps) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [engineMenuOpen, setEngineMenuOpen] = useState(false);
  const [addMenuOpen, setAddMenuOpen] = useState(false);
  const [newCompName, setNewCompName] = useState('');
  const [newSlotName, setNewSlotName] = useState('');
  const [addMenuMode, setAddMenuMode] = useState<'main' | 'component' | 'slot'>('main');
  const [contextMenu, setContextMenu] = useState<LayerContextMenuState | null>(null);
  const [renamingKey, setRenamingKey] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [draggedLayer, setDraggedLayer] = useState<{ frameId: string; id: string; sourceId: string } | null>(null);
  const [dropIndicator, setDropIndicator] = useState<DropIndicatorState | null>(null);

  const engineMenuRef = useRef<HTMLDivElement | null>(null);
  const addMenuRef = useRef<HTMLDivElement | null>(null);
  const ctxMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!engineMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (engineMenuRef.current && !engineMenuRef.current.contains(e.target as Node)) {
        setEngineMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setEngineMenuOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [engineMenuOpen]);

  useEffect(() => {
    if (!addMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (addMenuRef.current && !addMenuRef.current.contains(e.target as Node)) {
        setAddMenuOpen(false);
        setAddMenuMode('main');
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setAddMenuOpen(false);
        setAddMenuMode('main');
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [addMenuOpen]);

  useEffect(() => {
    if (!contextMenu) return;
    const onPointerDown = (e: MouseEvent) => {
      if (ctxMenuRef.current && !ctxMenuRef.current.contains(e.target as Node)) {
        setContextMenu(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setContextMenu(null);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [contextMenu]);

  const useAstLayers = Boolean(props.astLayers && props.astLayers.length > 0);
  const hasRealCanvases = Boolean(props.canvases && props.canvases.length > 0);

  const frames = useMemo(() => {
    const entityOverlay = new Map(props.entities.map((e) => [e.id, e]));
    if (useAstLayers && (!hasRealCanvases || (props.canvases?.length ?? 0) <= 1)) {
      return [
        {
          id: 'ast:root',
          title: props.projectTitle,
          isRealCanvas: false,
          selected: true,
          layers: props.astLayers!,
        },
      ];
    }
    if (hasRealCanvases) {
      return props.canvases!.map((c) => {
        const isActive = c.id === props.activeCanvasId;
        const rawLayers = c.layers ?? [];
        const hasEntityLayers = rawLayers.some((l) => l.kind === 'entity' || l.kind === 'plane');
        const layers: LayerNode[] =
          isActive && useAstLayers
            ? props.astLayers!
            : isActive && props.entities.length > 0 && (hasEntityLayers || rawLayers.length === 0)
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
      });
    }
    return [
      {
        id: 'scene:root',
        title: props.projectTitle,
        isRealCanvas: false,
        selected: true,
        layers: entitiesToLayerNodes(props.entities),
      },
    ];
  }, [useAstLayers, props.astLayers, hasRealCanvases, props.canvases, props.activeCanvasId, props.entities, props.projectTitle]);

  // Auto-expand ancestor containers whenever a nested layer becomes selected (e.g. Go to Main Component)
  const selectedSignature = useMemo(() => {
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (sel) return `${f.id}:${sel.id}`;
    }
    return '';
  }, [frames]);

  useEffect(() => {
    if (!selectedSignature) return;
    setCollapsed((prev) => {
      let changed = false;
      const next = { ...prev };
      for (const f of frames) {
        const byId = new Map(f.layers.map((l) => [l.id, l]));
        const sel = f.layers.find((l) => l.selected);
        if (!sel) continue;
        let pid = sel.parentId ?? null;
        const seen = new Set<string>();
        while (pid && !seen.has(pid)) {
          seen.add(pid);
          const key = `${f.id}:${pid}`;
          if (next[key]) {
            next[key] = false;
            changed = true;
          }
          pid = byId.get(pid)?.parentId ?? null;
        }
      }
      return changed ? next : prev;
    });
  }, [selectedSignature, frames]);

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

  const actions = props.layerActions;
  const availableComponents = actions?.availableComponents ?? [];
  const hasAstAddMenu = Boolean(
    actions &&
      (actions.onCreateComponent ||
        actions.onAddSlot ||
        actions.onInsertComponent ||
        actions.onInsertElement),
  );

  // Selected layer in the active frame (for header `+` context actions)
  const activeSelectedLayer: LayerNode | null = (() => {
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (sel) return sel;
    }
    return null;
  })();

  const defaultSlotParentId = (() => {
    if (
      activeSelectedLayer?.sourceId &&
      (activeSelectedLayer.kind === 'component' ||
        activeSelectedLayer.kind === 'element' ||
        activeSelectedLayer.kind === 'entity')
    ) {
      return activeSelectedLayer.sourceId;
    }
    for (const f of frames) {
      const comp = f.layers.find((l) => l.kind === 'component' && l.sourceId);
      if (comp?.sourceId) return comp.sourceId;
    }
    return null;
  })();

  const defaultInsertParentId = (() => {
    if (activeSelectedLayer?.kind === 'insert') return undefined;
    if (
      activeSelectedLayer?.sourceId &&
      canAcceptInsideDrop(activeSelectedLayer.kind)
    ) {
      return activeSelectedLayer.sourceId;
    }
    return undefined;
  })();

  const startRename = (frameId: string, layer: LayerNode) => {
    if (!actions?.onRenameLayerNode || !layer.sourceId || layer.kind === 'insert') return;
    setRenamingKey(`${frameId}:${layer.id}`);
    setRenameDraft(layer.name);
    setContextMenu(null);
  };

  const commitRename = (layer: LayerNode) => {
    const clean = renameDraft.trim();
    setRenamingKey(null);
    setRenameDraft('');
    if (clean && clean !== layer.name && layer.sourceId && actions?.onRenameLayerNode) {
      actions.onRenameLayerNode(layer.sourceId, clean);
    }
  };

  const handleSubmitNewComponent = () => {
    const name = toPascalIdentifier(newCompName.trim(), 'Component');
    actions?.onCreateComponent?.(name);
    setNewCompName('');
    setAddMenuMode('main');
    setAddMenuOpen(false);
  };

  const handleSubmitNewSlot = () => {
    if (!defaultSlotParentId) return;
    const name = toCamelIdentifier(newSlotName.trim(), 'children');
    actions?.onAddSlot?.(defaultSlotParentId, name);
    setNewSlotName('');
    setAddMenuMode('main');
    setAddMenuOpen(false);
  };

  const handleInsertComponentFromAddMenu = (componentName: string) => {
    if (
      activeSelectedLayer?.kind === 'insert' &&
      activeSelectedLayer.instanceId &&
      activeSelectedLayer.slotName &&
      actions?.onInsertIntoSlot
    ) {
      actions.onInsertIntoSlot(
        activeSelectedLayer.instanceId,
        activeSelectedLayer.slotName,
        componentName,
      );
    } else {
      actions?.onInsertComponent?.(componentName, defaultInsertParentId);
    }
    setAddMenuOpen(false);
    setAddMenuMode('main');
  };

  const totalLayerCount = frames.reduce((sum, f) => sum + f.layers.length, 0);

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
          {totalLayerCount > 0 ? (
            <span className="dw-layers-count">{totalLayerCount}</span>
          ) : null}
        </span>

        {hasAstAddMenu ? (
          <div className="dw-layer-add-wrap" ref={addMenuRef}>
            <button
              type="button"
              className="dw-section-add-btn"
              title="Add component, slot, or element"
              aria-label="Add layer"
              aria-haspopup="menu"
              aria-expanded={addMenuOpen}
              data-testid="add-layer-btn"
              onClick={() => {
                setAddMenuOpen((v) => !v);
                setAddMenuMode('main');
              }}
            >
              <IconPlus />
            </button>

            {addMenuOpen ? (
              <div className="dw-layer-popover" role="menu" data-testid="add-layer-menu">
                {addMenuMode === 'component' ? (
                  <form
                    className="dw-layer-popover-form"
                    onSubmit={(e) => {
                      e.preventDefault();
                      handleSubmitNewComponent();
                    }}
                  >
                    <div className="dw-layer-popover-label">New Component</div>
                    <input
                      type="text"
                      className="dw-layer-popover-input"
                      placeholder="e.g. GlowOrb"
                      value={newCompName}
                      autoFocus
                      data-testid="new-component-name-input"
                      onChange={(e) => setNewCompName(e.target.value)}
                    />
                    <div className="dw-layer-popover-actions">
                      <button
                        type="button"
                        className="dw-layer-popover-btn"
                        onClick={() => setAddMenuMode('main')}
                      >
                        Back
                      </button>
                      <button
                        type="submit"
                        className="dw-layer-popover-btn dw-layer-popover-btn--primary"
                        data-testid="confirm-new-component-btn"
                      >
                        Create
                      </button>
                    </div>
                  </form>
                ) : addMenuMode === 'slot' ? (
                  <form
                    className="dw-layer-popover-form"
                    onSubmit={(e) => {
                      e.preventDefault();
                      handleSubmitNewSlot();
                    }}
                  >
                    <div className="dw-layer-popover-label">Add Slot</div>
                    <input
                      type="text"
                      className="dw-layer-popover-input"
                      placeholder="e.g. children, header"
                      value={newSlotName}
                      autoFocus
                      data-testid="new-slot-name-input"
                      onChange={(e) => setNewSlotName(e.target.value)}
                    />
                    <div className="dw-layer-popover-actions">
                      <button
                        type="button"
                        className="dw-layer-popover-btn"
                        onClick={() => setAddMenuMode('main')}
                      >
                        Back
                      </button>
                      <button
                        type="submit"
                        className="dw-layer-popover-btn dw-layer-popover-btn--primary"
                        data-testid="confirm-new-slot-btn"
                      >
                        Add
                      </button>
                    </div>
                  </form>
                ) : (
                  <>
                    {actions?.onCreateComponent ? (
                      <button
                        type="button"
                        role="menuitem"
                        className="dw-layer-menu-item"
                        data-testid="add-menu-new-component"
                        onClick={() => {
                          setNewCompName('');
                          setAddMenuMode('component');
                        }}
                      >
                        <LayerKindIcon kind="component" />
                        <span>New Component…</span>
                      </button>
                    ) : null}

                    {actions?.onAddSlot && defaultSlotParentId ? (
                      <button
                        type="button"
                        role="menuitem"
                        className="dw-layer-menu-item"
                        data-testid="add-menu-add-slot"
                        onClick={() => {
                          setNewSlotName('children');
                          setAddMenuMode('slot');
                        }}
                      >
                        <LayerKindIcon kind="slot" />
                        <span>Add Slot…</span>
                      </button>
                    ) : null}

                    {actions?.onInsertElement ? (
                      <button
                        type="button"
                        role="menuitem"
                        className="dw-layer-menu-item"
                        data-testid="add-menu-add-element"
                        onClick={() => {
                          actions.onInsertElement?.('Entity', defaultInsertParentId);
                          setAddMenuOpen(false);
                        }}
                      >
                        <LayerKindIcon kind="element" />
                        <span>Add Element</span>
                      </button>
                    ) : null}

                    {hasRealCanvases && props.onAddCanvas ? (
                      <button
                        type="button"
                        role="menuitem"
                        className="dw-layer-menu-item"
                        data-testid="add-canvas-btn"
                        onClick={() => {
                          props.onAddCanvas?.();
                          setAddMenuOpen(false);
                        }}
                      >
                        <LayerKindIcon kind="entity" isFrame />
                        <span>Add Canvas</span>
                      </button>
                    ) : null}

                    {availableComponents.length > 0 && actions?.onInsertComponent ? (
                      <>
                        <div className="dw-layer-menu-divider" />
                        <div className="dw-layer-menu-heading">
                          {activeSelectedLayer?.kind === 'insert'
                            ? `Insert into ${activeSelectedLayer.slotName ?? 'slot'}`
                            : 'Insert Component'}
                        </div>
                        {availableComponents.map((comp) => (
                          <button
                            key={comp.name}
                            type="button"
                            role="menuitem"
                            className="dw-layer-menu-item"
                            data-testid={`add-menu-insert-${comp.name}`}
                            onClick={() => handleInsertComponentFromAddMenu(comp.name)}
                          >
                            <LayerKindIcon kind="instance" />
                            <span className="dw-layer-menu-label">{comp.label}</span>
                            {comp.propCount > 0 ? (
                              <span className="dw-layer-menu-meta">{comp.propCount}p</span>
                            ) : null}
                          </button>
                        ))}
                      </>
                    ) : null}
                  </>
                )}
              </div>
            ) : null}
          </div>
        ) : hasRealCanvases && props.onAddCanvas ? (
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
        data-testid={useAstLayers ? 'ast-layers-list' : hasRealCanvases ? 'canvases-list' : 'entities-list'}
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
            const seen = new Set<string>();
            while (pid && !seen.has(pid)) {
              seen.add(pid);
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
                    const isEntityKind =
                      layer.kind === 'entity' || layer.kind === 'plane' || layer.kind === 'element';
                    const isSelectableAstKind =
                      isEntityKind ||
                      layer.kind === 'component' ||
                      layer.kind === 'instance' ||
                      layer.kind === 'slot' ||
                      layer.kind === 'insert' ||
                      layer.kind === 'scene' ||
                      layer.kind === 'text';
                    const isActiveScene =
                      layer.kind === 'scene' &&
                      (layer.badge === 'Active' ||
                        (typeof layer.sceneIndex === 'number' &&
                          typeof actions?.activeSceneIndex === 'number' &&
                          layer.sceneIndex === actions.activeSceneIndex));
                    const isEmptyInsert = layer.kind === 'insert' && !layer.hasChildren;
                    const nestedLevel =
                      typeof layer.indent === 'number'
                        ? layer.indent
                        : layer.parentId
                          ? 1
                          : 0;
                    const layerKey = `${frame.id}:${layer.id}`;
                    const layerExpanded = !collapsed[layerKey];
                    const isRenaming = renamingKey === layerKey;
                    const canDrag = Boolean(
                      actions?.onMoveLayerNode &&
                        layer.sourceId &&
                        layer.kind !== 'insert' &&
                        !isRenaming,
                    );
                    const dropPos =
                      dropIndicator &&
                      dropIndicator.frameId === frame.id &&
                      dropIndicator.targetId === layer.id
                        ? dropIndicator.position
                        : null;

                    const rowCls = [
                      'dw-entity-row',
                      'dw-layer-child-row',
                      !isEntityKind ? 'dw-layer-row' : '',
                      layer.kind === 'component' ? 'dw-entity-row--component' : '',
                      layer.kind === 'instance' ? 'dw-entity-row--instance' : '',
                      layer.kind === 'slot' ? 'dw-entity-row--slot' : '',
                      layer.kind === 'insert' ? 'dw-entity-row--insert' : '',
                      isEmptyInsert ? 'dw-entity-row--insert-empty' : '',
                      isActiveScene ? 'dw-entity-row--scene-active' : '',
                      layer.selected ? 'dw-entity-row--selected' : '',
                      layer.hidden ? 'dw-entity-row--dim' : '',
                      dropPos ? `dw-entity-row--drop-${dropPos}` : '',
                    ]
                      .filter(Boolean)
                      .join(' ');

                    const handleRowClick = () => {
                      if (isRenaming) return;
                      if (frame.isRealCanvas && !frame.selected) {
                        props.onSelectCanvas?.(frame.id);
                      }
                      if (
                        layer.kind === 'scene' &&
                        typeof layer.sceneIndex === 'number' &&
                        actions?.onSelectSceneIndex
                      ) {
                        actions.onSelectSceneIndex(layer.sceneIndex);
                      }
                      if (isSelectableAstKind) {
                        props.onSelectEntity(layer.id);
                      } else if (layer.kind === 'state' && props.onActivateCanvasLayer) {
                        props.onActivateCanvasLayer(frame.id, layer.id);
                      } else if (frame.isRealCanvas) {
                        props.onSelectCanvas?.(frame.id);
                      }
                    };

                    const handleDragOver = (e: React.DragEvent<HTMLDivElement>) => {
                      if (!draggedLayer || !actions?.onMoveLayerNode) return;
                      if (draggedLayer.frameId !== frame.id) return;
                      if (draggedLayer.id === layer.id) return;
                      if (isDescendant(byId, layer.id, draggedLayer.id)) return;
                      const targetRef =
                        layer.kind === 'insert' ? (layer.virtId ?? layer.id) : layer.sourceId;
                      if (!targetRef) return;

                      e.preventDefault();
                      e.dataTransfer.dropEffect = 'move';
                      const rect = e.currentTarget.getBoundingClientRect();
                      const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
                      let position: 'before' | 'inside' | 'after';
                      if (layer.kind === 'insert') {
                        position = 'inside';
                      } else if (relY < 0.25) {
                        position = 'before';
                      } else if (relY > 0.75) {
                        position = 'after';
                      } else if (canAcceptInsideDrop(layer.kind)) {
                        position = 'inside';
                      } else {
                        position = relY < 0.5 ? 'before' : 'after';
                      }
                      setDropIndicator((prev) =>
                        prev &&
                        prev.frameId === frame.id &&
                        prev.targetId === layer.id &&
                        prev.position === position
                          ? prev
                          : { frameId: frame.id, targetId: layer.id, position },
                      );
                    };

                    const handleDropOnRow = (e: React.DragEvent<HTMLDivElement>) => {
                      e.preventDefault();
                      if (!draggedLayer || !dropIndicator || !actions?.onMoveLayerNode) {
                        setDraggedLayer(null);
                        setDropIndicator(null);
                        return;
                      }
                      if (
                        draggedLayer.id !== layer.id &&
                        !isDescendant(byId, layer.id, draggedLayer.id)
                      ) {
                        const targetRef =
                          layer.kind === 'insert'
                            ? (layer.virtId ?? layer.id)
                            : (layer.sourceId ?? layer.id);
                        actions.onMoveLayerNode(
                          draggedLayer.sourceId,
                          targetRef,
                          dropIndicator.position,
                        );
                      }
                      setDraggedLayer(null);
                      setDropIndicator(null);
                    };

                    const handleContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
                      if (!actions || (!layer.sourceId && layer.kind !== 'insert')) return;
                      e.preventDefault();
                      e.stopPropagation();
                      const menuW = 216;
                      const menuH = 260;
                      const x = Math.max(8, Math.min(e.clientX, window.innerWidth - menuW));
                      const y = Math.max(8, Math.min(e.clientY, window.innerHeight - menuH));
                      setContextMenu({ x, y, frameId: frame.id, layer });
                    };

                    return (
                      <div
                        key={layerKey}
                        role="button"
                        tabIndex={0}
                        draggable={canDrag}
                        className={rowCls}
                        style={{ paddingLeft: `${8 + nestedLevel * 14}px` }}
                        data-testid={
                          frame.isRealCanvas
                            ? `canvas-layer-${frame.id}-${layer.id}`
                            : useAstLayers
                              ? `ast-layer-${layer.id}`
                              : undefined
                        }
                        data-entity-id={isEntityKind ? layer.id : undefined}
                        data-indent={nestedLevel}
                        data-layer-kind={layer.kind}
                        aria-selected={Boolean(layer.selected)}
                        title={
                          layer.kind === 'instance' && layer.componentRef
                            ? `${layer.name} · Instance of ${layer.componentRef}`
                            : layer.kind === 'insert'
                              ? `Slot "${layer.slotName ?? layer.name}" · Drop layers here`
                              : isEntityKind && layer.selected
                                ? `${layer.name} · Hold I to isolate`
                                : layer.name
                        }
                        onMouseEnter={layer.toggleable ? () => props.onHoverEntity(layer.id) : undefined}
                        onMouseLeave={layer.toggleable ? () => props.onHoverEntity(null) : undefined}
                        onClick={handleRowClick}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          startRename(frame.id, layer);
                        }}
                        onContextMenu={handleContextMenu}
                        onDragStart={
                          canDrag
                            ? (e) => {
                                e.dataTransfer.effectAllowed = 'move';
                                e.dataTransfer.setData('text/plain', layer.sourceId ?? layer.id);
                                setDraggedLayer({
                                  frameId: frame.id,
                                  id: layer.id,
                                  sourceId: layer.sourceId!,
                                });
                              }
                            : undefined
                        }
                        onDragOver={handleDragOver}
                        onDragLeave={() => {
                          setDropIndicator((prev) =>
                            prev && prev.targetId === layer.id ? null : prev,
                          );
                        }}
                        onDrop={handleDropOnRow}
                        onDragEnd={() => {
                          setDraggedLayer(null);
                          setDropIndicator(null);
                        }}
                        onKeyDown={(e) => {
                          if (isRenaming) return;
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault();
                            handleRowClick();
                          }
                        }}
                      >
                        {hasAnyNested ? (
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

                        <LayerKindIcon
                          kind={layer.kind}
                          color={layer.color}
                          isActiveScene={isActiveScene}
                        />

                        {isRenaming ? (
                          <input
                            type="text"
                            className="dw-layer-rename-input"
                            value={renameDraft}
                            autoFocus
                            onClick={(e) => e.stopPropagation()}
                            onChange={(e) => setRenameDraft(e.target.value)}
                            onBlur={() => commitRename(layer)}
                            onKeyDown={(e) => {
                              e.stopPropagation();
                              if (e.key === 'Enter') {
                                commitRename(layer);
                              } else if (e.key === 'Escape') {
                                setRenamingKey(null);
                                setRenameDraft('');
                              }
                            }}
                          />
                        ) : (
                          <span className="dw-entity-name">
                            {layer.name}
                            {layer.tagType &&
                            layer.tagType.toLowerCase() !== layer.name.toLowerCase() ? (
                              <span className="dw-layer-tag-type">{layer.tagType}</span>
                            ) : null}
                          </span>
                        )}

                        {layer.hasScript ? (
                          <span
                            className="dw-layer-script-badge"
                            title="Has attached script"
                            aria-label="Script attached"
                          >
                            ⚡
                          </span>
                        ) : null}

                        {layer.badge ? (
                          <span
                            className={`dw-entity-mode-pill dw-layer-badge--${layer.kind}${isActiveScene ? ' dw-layer-badge--active' : ''}`}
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

                          {layer.deletable ? (
                            <button
                              type="button"
                              className="dw-entity-del"
                              title={`Delete ${layer.name}`}
                              aria-label={`Delete ${layer.name}`}
                              data-testid={`delete-entity-${layer.id}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                if (layer.sourceId && actions?.onDeleteLayerNode) {
                                  actions.onDeleteLayerNode(layer.sourceId);
                                } else {
                                  props.onDeleteEntity(layer.id);
                                }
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

      {contextMenu && actions ? (
        <div
          ref={ctxMenuRef}
          className="dw-layer-ctx-menu"
          role="menu"
          data-testid="layer-context-menu"
          style={{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }}
        >
          {contextMenu.layer.sourceId &&
          actions.onConvertToComponent &&
          (contextMenu.layer.kind === 'element' ||
            contextMenu.layer.kind === 'entity' ||
            contextMenu.layer.kind === 'instance' ||
            contextMenu.layer.kind === 'scene') ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-create-component"
              onClick={() => {
                const name = toPascalIdentifier(contextMenu.layer.name, 'Component');
                actions.onConvertToComponent!(contextMenu.layer.sourceId!, name);
                setContextMenu(null);
              }}
            >
              <LayerKindIcon kind="component" />
              <span className="dw-layer-menu-label">Create Component</span>
              <span className="dw-layer-menu-meta">⌥⌘K</span>
            </button>
          ) : null}

          {contextMenu.layer.sourceId &&
          contextMenu.layer.inComponent &&
          actions.onConvertToSlot &&
          (contextMenu.layer.kind === 'element' ||
            contextMenu.layer.kind === 'entity' ||
            contextMenu.layer.kind === 'instance') ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-convert-to-slot"
              onClick={() => {
                const name = toCamelIdentifier(contextMenu.layer.name, 'children');
                actions.onConvertToSlot!(contextMenu.layer.sourceId!, name);
                setContextMenu(null);
              }}
            >
              <LayerKindIcon kind="slot" />
              <span className="dw-layer-menu-label">Convert to Slot</span>
            </button>
          ) : null}

          {contextMenu.layer.sourceId &&
          actions.onAddSlot &&
          (contextMenu.layer.kind === 'component' ||
            contextMenu.layer.kind === 'element' ||
            contextMenu.layer.kind === 'entity') ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-add-slot"
              onClick={() => {
                actions.onAddSlot!(contextMenu.layer.sourceId!, 'children');
                setContextMenu(null);
              }}
            >
              <LayerKindIcon kind="slot" />
              <span className="dw-layer-menu-label">Add Slot</span>
            </button>
          ) : null}

          {contextMenu.layer.kind === 'instance' &&
          contextMenu.layer.componentSourceId &&
          actions.onGoToMainComponent ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-go-to-main"
              onClick={() => {
                actions.onGoToMainComponent!(
                  contextMenu.layer.componentSourceId!,
                  contextMenu.layer.componentRef ?? contextMenu.layer.name,
                );
                setContextMenu(null);
              }}
            >
              <LayerKindIcon kind="component" />
              <span className="dw-layer-menu-label">Go to Main Component</span>
            </button>
          ) : null}

          {contextMenu.layer.kind === 'instance' &&
          contextMenu.layer.sourceId &&
          actions.onDetachInstance ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-detach-instance"
              onClick={() => {
                actions.onDetachInstance!(contextMenu.layer.sourceId!);
                setContextMenu(null);
              }}
            >
              <LayerKindIcon kind="element" />
              <span className="dw-layer-menu-label">Detach Instance</span>
            </button>
          ) : null}

          {availableComponents.length > 0 &&
          canAcceptInsideDrop(contextMenu.layer.kind) &&
          (contextMenu.layer.kind === 'insert'
            ? Boolean(actions.onInsertIntoSlot && contextMenu.layer.instanceId && contextMenu.layer.slotName)
            : Boolean(actions.onInsertComponent)) ? (
            <>
              <div className="dw-layer-menu-divider" />
              <div className="dw-layer-menu-heading">
                {contextMenu.layer.kind === 'insert'
                  ? `Insert into ${contextMenu.layer.slotName}`
                  : 'Insert Component'}
              </div>
              {availableComponents.slice(0, 6).map((comp) => (
                <button
                  key={comp.name}
                  type="button"
                  role="menuitem"
                  className="dw-layer-menu-item"
                  onClick={() => {
                    if (
                      contextMenu.layer.kind === 'insert' &&
                      contextMenu.layer.instanceId &&
                      contextMenu.layer.slotName
                    ) {
                      actions.onInsertIntoSlot?.(
                        contextMenu.layer.instanceId,
                        contextMenu.layer.slotName,
                        comp.name,
                      );
                    } else {
                      actions.onInsertComponent?.(comp.name, contextMenu.layer.sourceId);
                    }
                    setContextMenu(null);
                  }}
                >
                  <LayerKindIcon kind="instance" />
                  <span className="dw-layer-menu-label">{comp.label}</span>
                </button>
              ))}
            </>
          ) : null}

          {contextMenu.layer.sourceId &&
          contextMenu.layer.kind !== 'insert' &&
          (actions.onRenameLayerNode || contextMenu.layer.deletable) ? (
            <div className="dw-layer-menu-divider" />
          ) : null}

          {contextMenu.layer.sourceId &&
          contextMenu.layer.kind !== 'insert' &&
          actions.onRenameLayerNode ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item"
              data-testid="ctx-rename"
              onClick={() => startRename(contextMenu.frameId, contextMenu.layer)}
            >
              <span className="dw-layer-menu-label">Rename</span>
            </button>
          ) : null}

          {contextMenu.layer.deletable ? (
            <button
              type="button"
              role="menuitem"
              className="dw-layer-menu-item dw-layer-menu-item--danger"
              data-testid="ctx-delete"
              onClick={() => {
                if (contextMenu.layer.sourceId && actions.onDeleteLayerNode) {
                  actions.onDeleteLayerNode(contextMenu.layer.sourceId);
                } else {
                  props.onDeleteEntity(contextMenu.layer.id);
                }
                setContextMenu(null);
              }}
            >
              <span className="dw-layer-menu-label">Delete</span>
            </button>
          ) : null}
        </div>
      ) : null}
    </FloatingPanel>
  );
}
