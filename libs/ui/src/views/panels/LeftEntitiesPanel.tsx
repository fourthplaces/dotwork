import { useMemo, useReducer, useRef } from 'react';
import type {
  BoardCanvasItem,
  ComponentPreviewProvider,
  DropSource,
  LayerNode,
} from '@dotwork/stage-protocol';
import { FloatingPanel } from '../../primitives/FloatingPanel.tsx';
import { IconButton } from '../../primitives/IconButton.tsx';
import {
  IconCheck,
  IconChevron,
  IconEye,
  IconHome,
  IconPanelLeft,
  IconPlus,
  IconSearch,
  IconTrash,
} from '../../primitives/Icons.tsx';
import {
  BadgePill,
  MenuDivider,
  MenuHeading,
  MenuRow,
  PopoverSurface,
  SidebarSectionPanel,
} from '../../studio-ui.dotproj/pc/primitives.pc.tsx';
import {
  ComponentDrillBar,
  ComponentGroupHeading,
  FileNavSearch,
  LayerRow,
  RowIconAction,
} from '../../studio-ui.dotproj/pc/left-sidebar.pc.tsx';
import { ComponentPreviewTile } from './ComponentPreviewTile.tsx';
import {
  LeftFilesNavigator,
  type LeftFileDeletePolicy,
  type LeftFileRefactorPreview,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
} from './LeftFilesNavigator.tsx';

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
  slotCount?: number;
  sourceId?: string;
  file?: string;
  target?: string;
};

export type LeftComponentUsage = {
  file: string;
  inComponent?: string | null;
  line: number;
};

export type LeftComponentDefinition = {
  id: string;
  name: string;
  tagType?: string | null;
  propCount: number;
  slotNames: string[];
  usageCount: number;
  hasScript?: boolean;
  isPublic?: boolean;
  scope?: 'local' | 'global';
  targetId?: string;
  docText?: string;
  file?: string;
  usedIn?: LeftComponentUsage[];
  layers: LayerNode[];
};

export type LeftLayerTreeActions = {
  availableComponents?: LeftAvailableComponent[];
  activeSceneIndex?: number;
  onCreateComponent?: (name: string, rootTag?: string) => void;
  onConvertToComponent?: (nodeId: string, name: string) => void;
  onDetachInstance?: (instanceId: string) => void;
  onConvertToSlot?: (nodeId: string, name: string) => void;
  onUnwrapSlot?: (slotId: string) => void;
  onAddSlot?: (parentId: string, name: string) => void;
  onInsertIntoSlot?: (
    instanceId: string,
    slotName: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onInsertComponent?: (
    componentName: string,
    targetParentId?: string,
    componentFile?: string,
  ) => void;
  onInsertElement?: (tag: string, targetParentId?: string) => void;
  onMoveLayerNode?: (
    nodeId: string,
    targetId: string,
    position: 'before' | 'inside' | 'after',
  ) => void;
  onRenameLayerNode?: (nodeId: string, name: string) => void;
  onDuplicateLayerNode?: (nodeId: string) => void;
  onDeleteLayerNode?: (nodeId: string) => void;
  onGoToMainComponent?: (
    componentSourceId: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onCenterInCanvas?: (nodeId: string) => void;
  onSelectSceneIndex?: (sceneIndex: number) => void;
  onPreviewCanvas?: (sceneIndex: number) => void;
};

export type LeftEntitiesPanelProps = {
  open: boolean;
  width?: number;
  onResize?: (width: number) => void;
  projectTitle: string;
  focusedEntityName: string | null;
  entities: LeftEntityItem[];
  /** Unified AST layers tree (Canvases, Instances, Slots, Inserts, Elements, Text). */
  astLayers?: LayerNode[] | null;
  /** Reusable Component definitions for the Framer-style Components tab & drill-in view. */
  componentDefinitions?: LeftComponentDefinition[];
  /** Bounded lease-based live component thumbnail renderer. */
  previewProvider?: ComponentPreviewProvider | null;
  /** Compiled document revision key for invalidating cached component previews. */
  previewRevision?: number;
  /** Active theme/variant environment key (e.g. `light compact`) for reactive previews. */
  previewEnvironmentKey?: string;
  /** Invoked when dragging a component preview card begins/ends (coordinates with canvas drop zones). */
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
  /** Layer IDs collapsed initially (e.g. inactive Canvases, empty-slot Instances). */
  defaultCollapsedIds?: string[];
  /** Optional Figma/Framer/Paperclip AST authoring callbacks. */
  layerActions?: LeftLayerTreeActions;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  onSelectEngine?: (engineId: string) => void;
  /** Engine-exposed navigable sections rendered agnostically above Layers. */
  sections?: LeftSidebarSection[];
  /** Multi-file Paperclip Pages / Files drawer entries & symbols. */
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  focusFilesSearchNonce?: number;
  onSelectPcPage?: (path: string, focusComponent?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onPreviewRenamePcPage?: (fromFile: string, toFile: string) => Promise<LeftFileRefactorPreview | null>;
  onRenamePcPage?: (fromFile: string, toFile: string) => void | Promise<void>;
  onPreviewDeletePcPage?: (file: string) => Promise<LeftFileRefactorPreview | null>;
  onDeletePcPage?: (file: string, policy: LeftFileDeletePolicy) => void | Promise<void>;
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
        <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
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
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="currentColor">
            <path d="M8 1.4 10.6 4 8 6.6 5.4 4 8 1.4ZM12 5.4 14.6 8 12 10.6 9.4 8 12 5.4ZM8 9.4 10.6 12 8 14.6 5.4 12 8 9.4ZM4 5.4 6.6 8 4 10.6 1.4 8 4 5.4Z" />
          </svg>
        </span>
      );
    case 'instance':
      return (
        <span className="dw-layer-icon dw-layer-icon--instance" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
            <path d="M8 2.2 13.8 8 8 13.8 2.2 8 8 2.2Z" />
          </svg>
        </span>
      );
    case 'slot':
      return (
        <span className="dw-layer-icon dw-layer-icon--slot" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.5" y="2.5" width="11" height="11" rx="2.2" strokeDasharray="2.6 2.2" />
            <circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none" />
          </svg>
        </span>
      );
    case 'insert':
      return (
        <span className="dw-layer-icon dw-layer-icon--insert" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.5" y="2.5" width="11" height="11" rx="2.2" strokeDasharray="2.4 2" />
            <path d="M8 5.4v5.2M5.4 8h5.2" />
          </svg>
        </span>
      );
    case 'scene':
      // Framer / Figma Canvas Frame icon
      return (
        <span
          className={`dw-layer-icon dw-layer-icon--scene${props.isActiveScene ? ' dw-layer-icon--scene-active' : ''}`}
          aria-hidden="true"
        >
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <path d="M5 2v12M11 2v12M2 5h12M2 11h12" />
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
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.75" y="2.75" width="10.5" height="10.5" rx="2.2" />
          </svg>
        </span>
      );
    case 'text':
      return (
        <span className="dw-layer-icon dw-layer-icon--text" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
            <path d="M3.5 4h9M8 4v8.5M6 12.5h4" />
          </svg>
        </span>
      );
    case 'plane':
      return (
        <span className="dw-layer-icon dw-layer-icon--plane" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <rect x="2.2" y="3" width="11.6" height="10" rx="2" />
            <circle cx="6" cy="6.6" r="1.1" fill="currentColor" stroke="none" />
            <path d="M3.2 11.4 6.8 8.2l2.4 2.1 1.6-1.4 2.1 2.5" />
          </svg>
        </span>
      );
    case 'state':
      return (
        <span className="dw-layer-icon dw-layer-icon--state" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <path d="M8 2.2 13.5 8 8 13.8 2.5 8 8 2.2Z" />
          </svg>
        </span>
      );
    case 'pass':
      return (
        <span className="dw-layer-icon dw-layer-icon--pass" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
            <path d="M2.5 6 8 3l5.5 3L8 9 2.5 6Z" />
            <path d="M2.5 9.8 8 12.8l5.5-3" opacity="0.65" />
          </svg>
        </span>
      );
    case 'input':
    case 'mask':
      return (
        <span className="dw-layer-icon dw-layer-icon--mask" aria-hidden="true">
          <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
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

type SlotFillMenuState = {
  x: number;
  y: number;
  instanceId: string;
  slotName: string;
};

type DropIndicatorState = {
  frameId: string;
  targetId: string;
  position: 'before' | 'inside' | 'after';
};

type CollapseEntry = {
  collapsed: boolean;
  selectionSig: string;
};

type OpenMenuState =
  | null
  | { kind: 'engine' }
  | { kind: 'add'; mode: 'main' | 'component' | 'slot'; compName: string; slotName: string }
  | { kind: 'context'; menu: LayerContextMenuState }
  | { kind: 'slotFill'; menu: SlotFillMenuState };

type DraggedLayerState = {
  frameId: string;
  id: string;
  sourceId: string;
};

type LeftEntitiesUiState = {
  layersCollapsed: CollapseEntry | null;
  componentsCollapsed: boolean;
  componentSearchOpen: boolean;
  editingComponentId: string | null;
  componentSearch: string;
  userCollapsed: Record<string, CollapseEntry>;
  openMenu: OpenMenuState;
  renaming: { key: string; draft: string } | null;
  draggedLayer: DraggedLayerState | null;
  dropIndicator: DropIndicatorState | null;
};

type LeftEntitiesUiAction =
  | { type: 'toggleLayers'; currentCollapsed: boolean; selectionSig: string }
  | { type: 'expandLayers'; selectionSig: string }
  | { type: 'toggleComponents' }
  | { type: 'toggleComponentSearch' }
  | { type: 'closeComponentSearch' }
  | { type: 'setEditingComponent'; id: string | null; selectionSig?: string }
  | { type: 'setComponentSearch'; value: string }
  | { type: 'setCollapsed'; key: string; collapsed: boolean; selectionSig: string }
  | { type: 'toggleEngineMenu' }
  | { type: 'toggleAddMenu'; selectionSig: string }
  | { type: 'setAddMenuMode'; mode: 'main' | 'component' | 'slot'; preset?: string }
  | { type: 'setAddCompName'; value: string }
  | { type: 'setAddSlotName'; value: string }
  | { type: 'openContextMenu'; menu: LayerContextMenuState }
  | { type: 'openSlotFillMenu'; menu: SlotFillMenuState }
  | { type: 'closeMenu' }
  | { type: 'startRename'; key: string; draft: string }
  | { type: 'setRenameDraft'; draft: string }
  | { type: 'clearRename' }
  | { type: 'startDrag'; layer: DraggedLayerState }
  | { type: 'setDropIndicator'; indicator: DropIndicatorState | null }
  | { type: 'clearDropIfTarget'; targetId: string }
  | { type: 'endDrag' };

const INITIAL_LEFT_ENTITIES_UI: LeftEntitiesUiState = {
  layersCollapsed: null,
  componentsCollapsed: false,
  componentSearchOpen: false,
  editingComponentId: null,
  componentSearch: '',
  userCollapsed: {},
  openMenu: null,
  renaming: null,
  draggedLayer: null,
  dropIndicator: null,
};

function leftEntitiesUiReducer(
  state: LeftEntitiesUiState,
  action: LeftEntitiesUiAction,
): LeftEntitiesUiState {
  switch (action.type) {
    case 'toggleLayers':
      return {
        ...state,
        layersCollapsed: { collapsed: !action.currentCollapsed, selectionSig: action.selectionSig },
      };
    case 'expandLayers':
      return {
        ...state,
        layersCollapsed: { collapsed: false, selectionSig: action.selectionSig },
      };
    case 'toggleComponents':
      return { ...state, componentsCollapsed: !state.componentsCollapsed };
    case 'toggleComponentSearch':
      return state.componentSearchOpen
        ? { ...state, componentSearchOpen: false, componentSearch: '' }
        : { ...state, componentsCollapsed: false, componentSearchOpen: true };
    case 'closeComponentSearch':
      return state.componentSearchOpen || state.componentSearch
        ? { ...state, componentSearchOpen: false, componentSearch: '' }
        : state;
    case 'setEditingComponent':
      return {
        ...state,
        editingComponentId: action.id,
        layersCollapsed:
          action.id !== null
            ? { collapsed: false, selectionSig: action.selectionSig ?? '' }
            : state.layersCollapsed,
      };
    case 'setComponentSearch':
      return { ...state, componentSearch: action.value };
    case 'setCollapsed':
      return {
        ...state,
        userCollapsed: {
          ...state.userCollapsed,
          [action.key]: { collapsed: action.collapsed, selectionSig: action.selectionSig },
        },
      };
    case 'toggleEngineMenu':
      return {
        ...state,
        openMenu: state.openMenu?.kind === 'engine' ? null : { kind: 'engine' },
      };
    case 'toggleAddMenu':
      return {
        ...state,
        layersCollapsed: { collapsed: false, selectionSig: action.selectionSig },
        openMenu:
          state.openMenu?.kind === 'add'
            ? null
            : { kind: 'add', mode: 'main', compName: '', slotName: '' },
      };
    case 'setAddMenuMode':
      if (state.openMenu?.kind !== 'add') return state;
      return {
        ...state,
        openMenu: {
          ...state.openMenu,
          mode: action.mode,
          compName: action.mode === 'component' ? (action.preset ?? '') : state.openMenu.compName,
          slotName: action.mode === 'slot' ? (action.preset ?? '') : state.openMenu.slotName,
        },
      };
    case 'setAddCompName':
      if (state.openMenu?.kind !== 'add') return state;
      return { ...state, openMenu: { ...state.openMenu, compName: action.value } };
    case 'setAddSlotName':
      if (state.openMenu?.kind !== 'add') return state;
      return { ...state, openMenu: { ...state.openMenu, slotName: action.value } };
    case 'openContextMenu':
      return { ...state, openMenu: { kind: 'context', menu: action.menu } };
    case 'openSlotFillMenu':
      return { ...state, openMenu: { kind: 'slotFill', menu: action.menu } };
    case 'closeMenu':
      return state.openMenu === null ? state : { ...state, openMenu: null };
    case 'startRename':
      return {
        ...state,
        renaming: { key: action.key, draft: action.draft },
        openMenu: null,
      };
    case 'setRenameDraft':
      if (!state.renaming) return state;
      return { ...state, renaming: { ...state.renaming, draft: action.draft } };
    case 'clearRename':
      return state.renaming === null ? state : { ...state, renaming: null };
    case 'startDrag':
      return { ...state, draggedLayer: action.layer };
    case 'setDropIndicator': {
      const prev = state.dropIndicator;
      const next = action.indicator;
      if (
        prev &&
        next &&
        prev.frameId === next.frameId &&
        prev.targetId === next.targetId &&
        prev.position === next.position
      ) {
        return state;
      }
      if (prev === null && next === null) return state;
      return { ...state, dropIndicator: next };
    }
    case 'clearDropIfTarget':
      return state.dropIndicator && state.dropIndicator.targetId === action.targetId
        ? { ...state, dropIndicator: null }
        : state;
    case 'endDrag':
      return state.draggedLayer === null && state.dropIndicator === null
        ? state
        : { ...state, draggedLayer: null, dropIndicator: null };
  }
}

export function LeftEntitiesPanel(props: LeftEntitiesPanelProps) {
  const [ui, dispatch] = useReducer(leftEntitiesUiReducer, INITIAL_LEFT_ENTITIES_UI);
  const lastScrolledSigRef = useRef<string>('');
  const componentSearchInputRef = useRef<HTMLInputElement | null>(null);

  const componentDefs = props.componentDefinitions ?? [];
  // Pure derivation: if the isolated component was deleted, editingComponent becomes null cleanly
  const editingComponent = useMemo(
    () =>
      ui.editingComponentId
        ? componentDefs.find((c) => c.id === ui.editingComponentId) ?? null
        : null,
    [ui.editingComponentId, componentDefs],
  );

  const defaultCollapsedSet = useMemo(
    () => new Set(props.defaultCollapsedIds ?? []),
    [props.defaultCollapsedIds],
  );

  const useAstLayers = Boolean(props.astLayers && props.astLayers.length > 0);
  const hasRealCanvases = Boolean(props.canvases && props.canvases.length > 0);

  const frames = useMemo(() => {
    if (editingComponent) {
      return [
        {
          id: `comp:${editingComponent.id}`,
          title: editingComponent.name,
          isRealCanvas: false,
          selected: true,
          layers: editingComponent.layers,
        },
      ];
    }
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
  }, [
    editingComponent,
    useAstLayers,
    props.astLayers,
    hasRealCanvases,
    props.canvases,
    props.activeCanvasId,
    props.entities,
    props.projectTitle,
  ]);

  // Derive active selection signature and all ancestor keys so ancestors auto-expand purely in render
  // whenever selection changes, while still allowing the user to manually collapse an ancestor afterwards.
  const { selectedSignature, selectedAncestors } = useMemo(() => {
    let sig = '';
    const ancestors = new Set<string>();
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (!sel) continue;
      if (!sig) sig = `${f.id}:${sel.id}`;
      ancestors.add(`canvas:${f.id}`);
      const byId = new Map(f.layers.map((l) => [l.id, l]));
      let pid = sel.parentId ?? null;
      const seen = new Set<string>();
      while (pid && !seen.has(pid)) {
        seen.add(pid);
        ancestors.add(`${f.id}:${pid}`);
        pid = byId.get(pid)?.parentId ?? null;
      }
    }
    return { selectedSignature: sig, selectedAncestors: ancestors };
  }, [frames]);

  const layersCollapsed = Boolean(
    ui.layersCollapsed?.collapsed &&
      (!selectedSignature || ui.layersCollapsed.selectionSig === selectedSignature),
  );

  const isKeyCollapsed = (frameId: string, nodeId: string): boolean => {
    const key = `${frameId}:${nodeId}`;
    const entry = ui.userCollapsed[key];
    if (selectedSignature && selectedAncestors.has(key)) {
      return entry && entry.selectionSig === selectedSignature ? entry.collapsed : false;
    }
    if (entry) return entry.collapsed;
    return defaultCollapsedSet.has(nodeId);
  };

  const isSectionCollapsed = (key: string): boolean => {
    const entry = ui.userCollapsed[key];
    if (selectedSignature && selectedAncestors.has(key)) {
      return entry && entry.selectionSig === selectedSignature ? entry.collapsed : false;
    }
    return Boolean(entry?.collapsed);
  };

  const toggleCollapse = (frameId: string, nodeId: string) => {
    const key = `${frameId}:${nodeId}`;
    const cur = isKeyCollapsed(frameId, nodeId);
    dispatch({ type: 'setCollapsed', key, collapsed: !cur, selectionSig: selectedSignature });
  };

  const toggleSectionCollapse = (key: string) => {
    const cur = isSectionCollapsed(key);
    dispatch({ type: 'setCollapsed', key, collapsed: !cur, selectionSig: selectedSignature });
  };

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

  const engineMenuOpen = ui.openMenu?.kind === 'engine';
  const addMenu = ui.openMenu?.kind === 'add' ? ui.openMenu : null;
  const contextMenu = ui.openMenu?.kind === 'context' ? ui.openMenu.menu : null;
  const slotFillMenu = ui.openMenu?.kind === 'slotFill' ? ui.openMenu.menu : null;

  const actions = props.layerActions;
  const availableComponents = actions?.availableComponents ?? [];
  const hasAstAddMenu = Boolean(
    actions &&
      (actions.onCreateComponent ||
        actions.onAddSlot ||
        actions.onInsertComponent ||
        actions.onInsertElement),
  );
  const showSegmentedTabs = componentDefs.length > 0 || Boolean(actions?.onCreateComponent);

  const activeSelectedLayer: LayerNode | null = (() => {
    for (const f of frames) {
      const sel = f.layers.find((l) => l.selected);
      if (sel) return sel;
    }
    return null;
  })();

  const defaultSlotParentId = (() => {
    if (editingComponent) return editingComponent.id;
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
    return componentDefs[0]?.id ?? null;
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
    dispatch({ type: 'startRename', key: `${frameId}:${layer.id}`, draft: layer.name });
  };

  const commitRename = (layer: LayerNode) => {
    const clean = (ui.renaming?.draft ?? '').trim();
    dispatch({ type: 'clearRename' });
    if (clean && clean !== layer.name && layer.sourceId && actions?.onRenameLayerNode) {
      actions.onRenameLayerNode(layer.sourceId, clean);
    }
  };

  const handleSubmitNewComponent = () => {
    const name = toPascalIdentifier((addMenu?.compName ?? '').trim(), 'Component');
    actions?.onCreateComponent?.(name);
    dispatch({ type: 'closeMenu' });
  };

  const handleSubmitNewSlot = () => {
    if (!defaultSlotParentId) return;
    const name = toCamelIdentifier((addMenu?.slotName ?? '').trim(), 'children');
    actions?.onAddSlot?.(defaultSlotParentId, name);
    dispatch({ type: 'closeMenu' });
  };

  const handleInsertComponentFromAddMenu = (componentName: string, componentFile?: string) => {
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
        componentFile,
      );
    } else {
      actions?.onInsertComponent?.(componentName, defaultInsertParentId, componentFile);
    }
    dispatch({ type: 'closeMenu' });
  };

  const drillIntoComponent = (
    componentSourceId: string,
    componentName?: string,
    componentFile?: string,
  ) => {
    const found =
      componentDefs.find((c) => c.id === componentSourceId) ??
      (componentName
        ? componentDefs.find(
            (c) => c.name === componentName && (!componentFile || c.file === componentFile),
          )
        : undefined);
    const resolvedFile = componentFile ?? found?.file;
    if (found && found.scope !== 'global') {
      dispatch({ type: 'setEditingComponent', id: found.id, selectionSig: selectedSignature });
    }
    actions?.onGoToMainComponent?.(
      componentSourceId,
      componentName ?? found?.name ?? '',
      resolvedFile,
    );
  };

  const filteredComponents = ui.componentSearch.trim()
    ? componentDefs.filter((c) => {
        const q = ui.componentSearch.trim().toLowerCase();
        return (
          c.name.toLowerCase().includes(q) ||
          Boolean(c.docText?.toLowerCase().includes(q)) ||
          Boolean(c.file?.toLowerCase().includes(q)) ||
          c.slotNames.some((s) => s.toLowerCase().includes(q))
        );
      })
    : componentDefs;

  const localComponents = filteredComponents.filter((c) => c.scope !== 'global');
  const globalComponents = filteredComponents.filter((c) => c.scope === 'global');

  return (
    <FloatingPanel side="left" ariaLabel="Layers" width={props.width} onResize={props.onResize}>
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
          <div
            className="dw-states-dropdown"
            onKeyDown={(e) => {
              if (e.key === 'Escape' && engineMenuOpen) {
                e.stopPropagation();
                dispatch({ type: 'closeMenu' });
              }
            }}
          >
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
                    onClick={() => dispatch({ type: 'toggleEngineMenu' })}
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
                    <>
                      <div
                        aria-hidden="true"
                        style={{
                          position: 'fixed',
                          inset: 0,
                          zIndex: 'calc(var(--z-panels) + 5)' as unknown as number,
                        }}
                        onMouseDown={() => dispatch({ type: 'closeMenu' })}
                      />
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
                                  dispatch({ type: 'closeMenu' });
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
                    </>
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
          const secCollapsed = isSectionCollapsed(`sec:${sec.id}`);
          return (
            <SidebarSectionPanel
              key={sec.id}
              collapsed={secCollapsed}
              flush
              root={{
                'data-testid': `left-section-${sec.id}`,
                'aria-label': sec.title,
              }}
              toggleBtn={{
                'aria-expanded': !secCollapsed,
                onClick: () => toggleSectionCollapse(`sec:${sec.id}`),
              }}
              chevron={<IconChevron open={!secCollapsed} />}
              title={sec.title}
            >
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
            </SidebarSectionPanel>
          );
        })}

      {/* Multi-file Paperclip Pages / Files Navigator (nested folders + global fuzzy search) */}
      {props.pcPages && props.pcPages.length > 0 && props.onSelectPcPage ? (
        <LeftFilesNavigator
          entries={props.pcPages}
          activePath={props.activePcPagePath ?? null}
          symbols={props.pcSearchSymbols}
          focusSearchNonce={props.focusFilesSearchNonce}
          onSelectFile={props.onSelectPcPage}
          onCreateFile={props.onCreatePcPage}
          onPreviewRenameFile={props.onPreviewRenamePcPage}
          onRenameFile={props.onRenamePcPage}
          onPreviewDeleteFile={props.onPreviewDeletePcPage}
          onDeleteFile={props.onDeletePcPage}
        />
      ) : null}

      {/* Unified Collapsible Layers Panel */}
      <SidebarSectionPanel
        collapsed={layersCollapsed}
        fill={!layersCollapsed}
        flush
        root={{ 'data-testid': 'left-layers-section' }}
        toggleBtn={{
          'aria-expanded': !layersCollapsed,
          'data-testid': 'left-tab-layers',
          onClick: () =>
            dispatch({
              type: 'toggleLayers',
              currentCollapsed: layersCollapsed,
              selectionSig: selectedSignature,
            }),
        }}
        chevron={<IconChevron open={!layersCollapsed} />}
        title="Layers"
        actions={
          hasAstAddMenu ? (
            <div
              className="dw-layer-add-wrap"
              onKeyDown={(e) => {
                if (e.key === 'Escape' && addMenu) {
                  e.stopPropagation();
                  dispatch({ type: 'closeMenu' });
                }
              }}
            >
              <RowIconAction
                root={{
                  title: 'Add component, slot, or element',
                  'aria-label': 'Add layer',
                  'aria-haspopup': 'menu',
                  'aria-expanded': Boolean(addMenu),
                  'data-testid': 'add-layer-btn',
                  onClick: (e) => {
                    e.stopPropagation();
                    dispatch({ type: 'toggleAddMenu', selectionSig: selectedSignature });
                  },
                }}
              >
                <IconPlus />
              </RowIconAction>

                {addMenu ? (
                  <>
                    <div
                      aria-hidden="true"
                      style={{ position: 'fixed', inset: 0, zIndex: 59 }}
                      onMouseDown={() => dispatch({ type: 'closeMenu' })}
                    />
                    <PopoverSurface
                      placement="absolute"
                      root={{ role: 'menu', 'data-testid': 'add-layer-menu' }}
                    >
                      {addMenu.mode === 'component' ? (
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
                            value={addMenu.compName}
                            autoFocus
                            data-testid="new-component-name-input"
                            onChange={(e) =>
                              dispatch({ type: 'setAddCompName', value: e.target.value })
                            }
                          />
                          <div className="dw-layer-popover-actions">
                            <button
                              type="button"
                              className="dw-layer-popover-btn"
                              onClick={() => dispatch({ type: 'setAddMenuMode', mode: 'main' })}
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
                      ) : addMenu.mode === 'slot' ? (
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
                            value={addMenu.slotName}
                            autoFocus
                            data-testid="new-slot-name-input"
                            onChange={(e) =>
                              dispatch({ type: 'setAddSlotName', value: e.target.value })
                            }
                          />
                          <div className="dw-layer-popover-actions">
                            <button
                              type="button"
                              className="dw-layer-popover-btn"
                              onClick={() => dispatch({ type: 'setAddMenuMode', mode: 'main' })}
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
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-new-component',
                                onClick: () =>
                                  dispatch({
                                    type: 'setAddMenuMode',
                                    mode: 'component',
                                    preset: '',
                                  }),
                              }}
                              icon={<LayerKindIcon kind="component" />}
                            >
                              New Component…
                            </MenuRow>
                          ) : null}

                          {actions?.onAddSlot && defaultSlotParentId ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-add-slot',
                                onClick: () =>
                                  dispatch({
                                    type: 'setAddMenuMode',
                                    mode: 'slot',
                                    preset: 'children',
                                  }),
                              }}
                              icon={<LayerKindIcon kind="slot" />}
                            >
                              Add Slot…
                            </MenuRow>
                          ) : null}

                          {actions?.onInsertElement ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-menu-add-element',
                                onClick: () => {
                                  actions.onInsertElement?.('Entity', defaultInsertParentId);
                                  dispatch({ type: 'closeMenu' });
                                },
                              }}
                              icon={<LayerKindIcon kind="element" />}
                            >
                              Add Element
                            </MenuRow>
                          ) : null}

                          {hasRealCanvases && props.onAddCanvas ? (
                            <MenuRow
                              root={{
                                role: 'menuitem',
                                'data-testid': 'add-canvas-btn',
                                onClick: () => {
                                  props.onAddCanvas?.();
                                  dispatch({ type: 'closeMenu' });
                                },
                              }}
                              icon={<LayerKindIcon kind="entity" isFrame />}
                            >
                              Add Canvas
                            </MenuRow>
                          ) : null}

                          {availableComponents.length > 0 && actions?.onInsertComponent ? (
                            <>
                              <MenuDivider />
                              <MenuHeading>
                                {activeSelectedLayer?.kind === 'insert'
                                  ? `Fill ${activeSelectedLayer.slotName ?? 'slot'}`
                                  : 'Insert Component'}
                              </MenuHeading>
                              {availableComponents.slice(0, 8).map((comp) => (
                                <MenuRow
                                  key={comp.name}
                                  root={{
                                    role: 'menuitem',
                                    'data-testid': `add-menu-insert-${comp.name}`,
                                    onClick: () =>
                                      handleInsertComponentFromAddMenu(comp.name, comp.file),
                                  }}
                                  icon={<LayerKindIcon kind="instance" />}
                                  meta={
                                    comp.propCount > 0 ? (
                                      <BadgePill>{comp.propCount}p</BadgePill>
                                    ) : null
                                  }
                                >
                                  {comp.label}
                                </MenuRow>
                              ))}
                            </>
                          ) : null}
                        </>
                      )}
                    </PopoverSurface>
                  </>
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
            ) : null
          }
      >
        {/* Framer-style Component Isolation Drill-In Breadcrumb */}
        {editingComponent ? (
        <>
          <ComponentDrillBar
            root={{ 'data-testid': 'component-drill-bar' }}
            back={
              <RowIconAction
                root={{
                  title: 'Back to Canvases',
                  onClick: () => dispatch({ type: 'setEditingComponent', id: null }),
                }}
              >
                ←
              </RowIconAction>
            }
            icon={<LayerKindIcon kind="component" />}
            title={editingComponent.name}
            action={
              actions?.onAddSlot ? (
                <button
                  type="button"
                  className="dw-comp-drill-slot-btn"
                  title="Add a Slot to this Component"
                  data-testid="drill-add-slot-btn"
                  onClick={() => actions.onAddSlot!(editingComponent.id, 'children')}
                >
                  + Slot
                </button>
              ) : null
            }
          />
          {editingComponent.docText || (editingComponent.usedIn && editingComponent.usedIn.length > 0) ? (
            <div
              data-testid="component-doc-card"
              style={{
                margin: '6px 10px 8px',
                padding: '8px 10px',
                borderRadius: 8,
                border: '1px solid var(--dw-border, #24242c)',
                background: 'rgba(255, 255, 255, 0.025)',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
                fontSize: 11,
                lineHeight: 1.45,
                color: 'var(--dw-muted, #8d8c88)',
              }}
            >
              {editingComponent.docText ? (
                <div style={{ color: 'var(--dw-prose, #d4d3ce)' }}>{editingComponent.docText}</div>
              ) : null}
              {editingComponent.usedIn && editingComponent.usedIn.length > 0 ? (
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
                  <span style={{ fontSize: 10, opacity: 0.75 }}>Used in:</span>
                  {editingComponent.usedIn.slice(0, 6).map((u, idx) => (
                    <BadgePill
                      key={`${u.file}:${u.line}:${idx}`}
                      root={{ title: `${u.file}:${u.line}` }}
                    >
                      {u.inComponent || u.file}:{u.line}
                    </BadgePill>
                  ))}
                  {editingComponent.usedIn.length > 6 ? (
                    <span style={{ fontSize: 10, opacity: 0.7 }}>
                      +{editingComponent.usedIn.length - 6} more
                    </span>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}
        </>
      ) : null}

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
            const canvasExpanded = !isSectionCollapsed(`canvas:${frame.id}`);
            const byId = new Map(frame.layers.map((l) => [l.id, l]));
            const hasAnyNested = frame.layers.some((l) => l.hasChildren || (l.indent ?? 0) > 0);
            const hasSelectedLayer = frame.layers.some((l) => Boolean(l.selected));
            const canvasRowSelected = frame.selected && !hasSelectedLayer;

            const isHiddenByCollapse = (layer: LayerNode): boolean => {
              let pid = layer.parentId ?? null;
              const seen = new Set<string>();
              while (pid && !seen.has(pid)) {
                seen.add(pid);
                if (isKeyCollapsed(frame.id, pid)) return true;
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
                          toggleSectionCollapse(`canvas:${frame.id}`);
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
                    {visibleLayers.map((layer, layerIdx) => {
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
                      const isEmptyInsert =
                        layer.kind === 'insert' &&
                        (layer.slotState === 'empty' ||
                          (!layer.slotState && !layer.hasChildren));
                      const isFallbackPreview = Boolean(layer.isFallbackPreview);
                      const nestedLevel =
                        typeof layer.indent === 'number'
                          ? layer.indent
                          : layer.parentId
                            ? 1
                            : 0;
                      const layerKey = `${frame.id}:${layer.id}`;
                      const layerExpanded = !isKeyCollapsed(frame.id, layer.id);
                      const isRenaming = ui.renaming?.key === layerKey;
                      const canDrag = Boolean(
                        actions?.onMoveLayerNode &&
                          layer.sourceId &&
                          layer.kind !== 'insert' &&
                          !isFallbackPreview &&
                          !isRenaming,
                      );
                      const dropPos =
                        ui.dropIndicator &&
                        ui.dropIndicator.frameId === frame.id &&
                        ui.dropIndicator.targetId === layer.id
                          ? ui.dropIndicator.position
                          : null;

                      const pcKind = layer.kind === 'scene' ? 'canvas' : layer.kind;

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
                          // Expand the newly activated Canvas cleanly
                          dispatch({
                            type: 'setCollapsed',
                            key: layerKey,
                            collapsed: false,
                            selectionSig: selectedSignature,
                          });
                        }
                        if (isSelectableAstKind) {
                          props.onSelectEntity(layer.id);
                        } else if (layer.kind === 'state' && props.onActivateCanvasLayer) {
                          props.onActivateCanvasLayer(frame.id, layer.id);
                        } else if (frame.isRealCanvas) {
                          props.onSelectCanvas?.(frame.id);
                        }
                      };

                      const handleDragOver = (e: React.DragEvent<HTMLElement>) => {
                        if (!ui.draggedLayer || !actions?.onMoveLayerNode) return;
                        if (ui.draggedLayer.frameId !== frame.id) return;
                        if (ui.draggedLayer.id === layer.id) return;
                        if (isDescendant(byId, layer.id, ui.draggedLayer.id)) return;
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
                        dispatch({
                          type: 'setDropIndicator',
                          indicator: { frameId: frame.id, targetId: layer.id, position },
                        });
                      };

                      const handleDropOnRow = (e: React.DragEvent<HTMLElement>) => {
                        e.preventDefault();
                        if (!ui.draggedLayer || !ui.dropIndicator || !actions?.onMoveLayerNode) {
                          dispatch({ type: 'endDrag' });
                          return;
                        }
                        if (
                          ui.draggedLayer.id !== layer.id &&
                          !isDescendant(byId, layer.id, ui.draggedLayer.id)
                        ) {
                          const targetRef =
                            layer.kind === 'insert'
                              ? (layer.virtId ?? layer.id)
                              : (layer.sourceId ?? layer.id);
                          actions.onMoveLayerNode(
                            ui.draggedLayer.sourceId,
                            targetRef,
                            ui.dropIndicator.position,
                          );
                        }
                        dispatch({ type: 'endDrag' });
                      };

                      const handleContextMenu = (e: React.MouseEvent<HTMLElement>) => {
                        if (!actions || (!layer.sourceId && layer.kind !== 'insert')) return;
                        e.preventDefault();
                        e.stopPropagation();
                        const menuW = 216;
                        const menuH = 260;
                        const x = Math.max(8, Math.min(e.clientX, window.innerWidth - menuW));
                        const y = Math.max(8, Math.min(e.clientY, window.innerHeight - menuH));
                        dispatch({
                          type: 'openContextMenu',
                          menu: { x, y, frameId: frame.id, layer },
                        });
                      };

                      return (
                        <LayerRow
                          key={layerKey}
                          ref={
                            layer.selected
                              ? (el) => {
                                  if (el && lastScrolledSigRef.current !== layerKey) {
                                    lastScrolledSigRef.current = layerKey;
                                    el.scrollIntoView({
                                      block: 'nearest',
                                      behavior: 'smooth',
                                    });
                                  }
                                }
                              : undefined
                          }
                          depth={nestedLevel}
                          kind={pcKind}
                          selected={Boolean(layer.selected)}
                          activeCanvas={isActiveScene}
                          emptySlot={isEmptyInsert}
                          dim={Boolean(layer.hidden)}
                          drop={dropPos ?? 'none'}
                          root={{
                            role: 'button',
                            tabIndex: 0,
                            draggable: canDrag,
                            'data-testid': frame.isRealCanvas
                              ? `canvas-layer-${frame.id}-${layer.id}`
                              : useAstLayers
                                ? `ast-layer-${layer.id}`
                                : undefined,
                            'data-entity-id': isEntityKind ? layer.id : undefined,
                            'data-indent': nestedLevel,
                            'data-layer-kind': layer.kind,
                            'aria-selected': Boolean(layer.selected),
                            style:
                              isFallbackPreview || (nestedLevel === 0 && layerIdx > 0)
                                ? {
                                    ...(isFallbackPreview
                                      ? { opacity: 0.62, fontStyle: 'italic' as const }
                                      : {}),
                                    ...(nestedLevel === 0 && layerIdx > 0 ? { marginTop: 6 } : {}),
                                  }
                                : undefined,
                            title: isFallbackPreview
                              ? `${layer.name} · Default slot content (read-only preview)`
                              : layer.kind === 'instance' && layer.componentRef
                                ? `${layer.name} · Instance of ${layer.componentRef} (double-click to edit)`
                                : layer.kind === 'insert'
                                  ? `Slot "${layer.slotName ?? layer.name}" (${layer.slotState ?? 'slot'}) · Drop layers or click + to fill`
                                  : layer.kind === 'scene'
                                    ? `Canvas · ${layer.name}`
                                    : isEntityKind && layer.selected
                                      ? `${layer.name} · Hold I to isolate`
                                      : layer.tagType &&
                                          layer.tagType.toLowerCase() !== layer.name.toLowerCase()
                                        ? `${layer.name} (${layer.tagType})`
                                        : layer.name,
                            onMouseEnter:
                              layer.toggleable || isSelectableAstKind
                                ? () => props.onHoverEntity(layer.id)
                                : undefined,
                            onMouseLeave:
                              layer.toggleable || isSelectableAstKind
                                ? () => props.onHoverEntity(null)
                                : undefined,
                            onClick: handleRowClick,
                            onDoubleClick: (e) => {
                              e.stopPropagation();
                              if (layer.kind === 'instance' && layer.componentSourceId) {
                                drillIntoComponent(
                                  layer.componentSourceId,
                                  layer.componentRef ?? undefined,
                                );
                              } else if (!isFallbackPreview) {
                                startRename(frame.id, layer);
                              }
                            },
                            onContextMenu: handleContextMenu,
                            onDragStart: canDrag
                              ? (e) => {
                                  e.dataTransfer.effectAllowed = 'move';
                                  e.dataTransfer.setData('text/plain', layer.sourceId ?? layer.id);
                                  dispatch({
                                    type: 'startDrag',
                                    layer: {
                                      frameId: frame.id,
                                      id: layer.id,
                                      sourceId: layer.sourceId!,
                                    },
                                  });
                                }
                              : undefined,
                            onDragOver: handleDragOver,
                            onDragLeave: () => {
                              dispatch({ type: 'clearDropIfTarget', targetId: layer.id });
                            },
                            onDrop: handleDropOnRow,
                            onDragEnd: () => {
                              dispatch({ type: 'endDrag' });
                            },
                            onKeyDown: (e) => {
                              if (isRenaming) return;
                              if (e.key === 'Enter' || e.key === ' ') {
                                e.preventDefault();
                                handleRowClick();
                              }
                            },
                          }}
                          guides={null}
                          chevron={
                            hasAnyNested ? (
                              layer.hasChildren ? (
                                <button
                                  type="button"
                                  className="dw-entity-chevron"
                                  title={layerExpanded ? 'Collapse' : 'Expand'}
                                  aria-expanded={layerExpanded}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    toggleCollapse(frame.id, layer.id);
                                  }}
                                >
                                  <IconChevron open={layerExpanded} />
                                </button>
                              ) : (
                                <span className="dw-entity-chevron-spacer" aria-hidden="true" />
                              )
                            ) : null
                          }
                          icon={
                            <LayerKindIcon
                              kind={layer.kind}
                              color={layer.color}
                              isActiveScene={isActiveScene}
                            />
                          }
                          extra={
                            layer.hasScript ? (
                              <span
                                className="dw-layer-script-badge"
                                title="Has attached script"
                                aria-label="Script attached"
                              >
                                ⚡
                              </span>
                            ) : null
                          }
                          badge={
                            isActiveScene ? (
                              <span
                                className="dw-canvas-active-dot"
                                title="Active Canvas"
                                aria-label="Active Canvas"
                              />
                            ) : layer.badge &&
                              layer.badge !== 'Active' &&
                              !/^\d+\s+slots?$/i.test(layer.badge) ? (
                              <BadgePill
                                tone={
                                  layer.kind === 'slot' || layer.kind === 'insert'
                                    ? 'slot'
                                    : layer.kind === 'component'
                                      ? 'component'
                                      : 'neutral'
                                }
                                root={{
                                  title:
                                    layer.kind === 'state'
                                      ? `Click to toggle ${layer.name} state`
                                      : layer.badge,
                                }}
                              >
                                {layer.badge}
                              </BadgePill>
                            ) : null
                          }
                          actions={
                            <>
                              {/* Inline 1-click Preview button on Canvas rows */}
                              {layer.kind === 'scene' &&
                              typeof layer.sceneIndex === 'number' &&
                              actions?.onPreviewCanvas ? (
                                <RowIconAction
                                  root={{
                                    title: `Preview "${layer.name}" (⌘P)`,
                                    'aria-label': `Preview ${layer.name}`,
                                    'data-testid': `preview-canvas-${layer.sceneIndex}`,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      actions.onPreviewCanvas!(layer.sceneIndex!);
                                    },
                                  }}
                                >
                                  <svg width="10" height="10" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                                    <path d="M4.5 2.8 13 8l-8.5 5.2V2.8Z" />
                                  </svg>
                                </RowIconAction>
                              ) : null}

                              {/* Inline 1-click Fill Slot (+) button on Instance Slot rows */}
                              {layer.kind === 'insert' &&
                              layer.instanceId &&
                              layer.slotName &&
                              actions?.onInsertIntoSlot &&
                              availableComponents.length > 0 ? (
                                <RowIconAction
                                  tone="slot"
                                  root={{
                                    title: `Insert into ${layer.slotName} slot`,
                                    'aria-label': `Fill ${layer.slotName} slot`,
                                    'data-testid': `fill-slot-${layer.id}`,
                                      onClick: (e) => {
                                        e.stopPropagation();
                                        const rect = e.currentTarget.getBoundingClientRect();
                                        dispatch({
                                          type: 'openSlotFillMenu',
                                          menu: {
                                            x: Math.min(rect.right + 6, window.innerWidth - 210),
                                            y: Math.min(rect.top, window.innerHeight - 240),
                                            instanceId: layer.instanceId!,
                                            slotName: layer.slotName!,
                                          },
                                        });
                                      },
                                  }}
                                >
                                  <IconPlus />
                                </RowIconAction>
                              ) : null}

                              {layer.toggleable ? (
                                <RowIconAction
                                  root={{
                                    title: layer.hidden ? `Show ${layer.name}` : `Hide ${layer.name}`,
                                    'aria-label': layer.hidden
                                      ? `Show ${layer.name}`
                                      : `Hide ${layer.name}`,
                                    'data-testid': frame.isRealCanvas
                                      ? `toggle-layer-${frame.id}-${layer.id}`
                                      : undefined,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      if (isEntityKind) {
                                        props.onToggleVisibility(layer.id);
                                      } else {
                                        props.onToggleCanvasLayer?.(frame.id, layer.id);
                                      }
                                    },
                                  }}
                                >
                                  <IconEye hidden={Boolean(layer.hidden)} />
                                </RowIconAction>
                              ) : null}

                              {layer.deletable ? (
                                <RowIconAction
                                  tone="danger"
                                  root={{
                                    title: `Delete ${layer.name}`,
                                    'aria-label': `Delete ${layer.name}`,
                                    'data-testid': `delete-entity-${layer.id}`,
                                    onClick: (e) => {
                                      e.stopPropagation();
                                      if (layer.sourceId && actions?.onDeleteLayerNode) {
                                        actions.onDeleteLayerNode(layer.sourceId);
                                      } else {
                                        props.onDeleteEntity(layer.id);
                                      }
                                    },
                                  }}
                                >
                                  <IconTrash />
                                </RowIconAction>
                              ) : null}
                            </>
                          }
                        >
                          {isRenaming ? (
                            <input
                              type="text"
                              className="dw-layer-rename-input"
                              value={ui.renaming?.draft ?? ''}
                              autoFocus
                              onClick={(e) => e.stopPropagation()}
                              onChange={(e) =>
                                dispatch({ type: 'setRenameDraft', draft: e.target.value })
                              }
                              onBlur={() => commitRename(layer)}
                              onKeyDown={(e) => {
                                e.stopPropagation();
                                if (e.key === 'Enter') {
                                  commitRename(layer);
                                } else if (e.key === 'Escape') {
                                  dispatch({ type: 'clearRename' });
                                }
                              }}
                            />
                          ) : (
                            layer.name
                          )}
                        </LayerRow>
                      );
                    })}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
      </SidebarSectionPanel>

      {/* Unified Collapsible Components Library Panel (Live Previews & Drag-and-Drop) */}
      {showSegmentedTabs ? (
        <SidebarSectionPanel
          collapsed={ui.componentsCollapsed}
          fill={!ui.componentsCollapsed}
          flush
          root={{ 'data-testid': 'left-components-section' }}
          toggleBtn={{
            'aria-expanded': !ui.componentsCollapsed,
            'data-testid': 'left-tab-components',
            onClick: () => dispatch({ type: 'toggleComponents' }),
          }}
          chevron={<IconChevron open={!ui.componentsCollapsed} />}
          title="Components"
          actions={
            componentDefs.length > 0 ? (
              <RowIconAction
                root={{
                  title:
                    ui.componentSearchOpen || ui.componentSearch.trim().length > 0
                      ? 'Close search (Esc)'
                      : 'Search components',
                  'aria-label':
                    ui.componentSearchOpen || ui.componentSearch.trim().length > 0
                      ? 'Close component search'
                      : 'Search components',
                  'aria-pressed':
                    ui.componentSearchOpen || ui.componentSearch.trim().length > 0,
                  'data-testid': 'components-search-toggle',
                  onClick: (e) => {
                    e.stopPropagation();
                    const willOpen = !(
                      ui.componentSearchOpen || ui.componentSearch.trim().length > 0
                    );
                    dispatch({ type: 'toggleComponentSearch' });
                    if (willOpen) {
                      requestAnimationFrame(() => {
                        componentSearchInputRef.current?.focus();
                      });
                    }
                  },
                }}
              >
                <IconSearch />
              </RowIconAction>
            ) : null
          }
        >
          <div className="dw-comp-tab-body" data-testid="components-tab-list">
            {componentDefs.length > 0 &&
            (ui.componentSearchOpen || ui.componentSearch.trim().length > 0) ? (
              <div style={{ padding: '4px 12px 6px' }}>
                <FileNavSearch
                  ref={componentSearchInputRef as React.Ref<HTMLElement>}
                  root={{
                    autoFocus: ui.componentSearchOpen,
                    placeholder: 'Search components, slots, or files…',
                    value: ui.componentSearch,
                    'aria-label': 'Search components',
                    'data-testid': 'components-search-input',
                    style: { width: '100%', boxSizing: 'border-box' },
                    onChange: (e) =>
                      dispatch({ type: 'setComponentSearch', value: e.target.value }),
                    onKeyDown: (e) => {
                      if (e.key === 'Escape') {
                        dispatch({ type: 'closeComponentSearch' });
                        (e.currentTarget as HTMLInputElement).blur();
                      }
                    },
                  }}
                />
              </div>
            ) : null}

            <div
              className="dw-entity-list"
              style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: '4px 12px 10px' }}
            >
              {filteredComponents.length === 0 ? (
                <div
                  className="dw-comp-empty"
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    gap: 6,
                    padding: '24px 14px',
                    textAlign: 'center',
                  }}
                >
                  <svg width="20" height="20" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" style={{ opacity: 0.46 }} aria-hidden="true">
                    <path d="M8 1.8 14.2 8 8 14.2 1.8 8 8 1.8Z" />
                  </svg>
                  <span style={{ fontWeight: 560, fontSize: 12, color: 'var(--dw-ink, var(--dw-prose))' }}>
                    {componentDefs.length === 0 ? 'No components yet' : 'No matching components'}
                  </span>
                  <span style={{ fontSize: 11, opacity: 0.72, lineHeight: 1.4 }}>
                    {componentDefs.length === 0
                      ? 'Press + or ⌥⌘K on any layer to turn it into a reusable component.'
                      : 'Try clearing or broadening the filter above.'}
                  </span>
                </div>
              ) : (
                <>
                  {localComponents.length > 0 ? (
                    <>
                      <ComponentGroupHeading>This File</ComponentGroupHeading>
                      {localComponents.map((comp) => (
                        <ComponentPreviewTile
                          key={comp.id}
                          comp={comp}
                          defaultTargetId={props.activeEngineId ?? 'html'}
                          previewProvider={props.previewProvider}
                          previewRevision={props.previewRevision}
                          previewEnvironmentKey={props.previewEnvironmentKey}
                          onInspect={() => drillIntoComponent(comp.id, comp.name, comp.file)}
                          onQuickInsert={
                            actions?.onInsertComponent
                              ? () => {
                                  actions.onInsertComponent!(
                                    comp.name,
                                    defaultInsertParentId,
                                    comp.file,
                                  );
                                  dispatch({
                                    type: 'expandLayers',
                                    selectionSig: selectedSignature,
                                  });
                                }
                              : undefined
                          }
                          onDragStart={props.onComponentDragStart}
                          onDragEnd={props.onComponentDragEnd}
                        />
                      ))}
                    </>
                  ) : null}

                  {globalComponents.length > 0 ? (
                    <>
                      <ComponentGroupHeading>Global Components</ComponentGroupHeading>
                      {globalComponents.map((comp) => (
                        <ComponentPreviewTile
                          key={comp.id}
                          comp={comp}
                          defaultTargetId={props.activeEngineId ?? 'html'}
                          previewProvider={props.previewProvider}
                          previewRevision={props.previewRevision}
                          previewEnvironmentKey={props.previewEnvironmentKey}
                          onInspect={() => drillIntoComponent(comp.id, comp.name, comp.file)}
                          onQuickInsert={
                            actions?.onInsertComponent
                              ? () => {
                                  actions.onInsertComponent!(
                                    comp.name,
                                    defaultInsertParentId,
                                    comp.file,
                                  );
                                  dispatch({
                                    type: 'expandLayers',
                                    selectionSig: selectedSignature,
                                  });
                                }
                              : undefined
                          }
                          onDragStart={props.onComponentDragStart}
                          onDragEnd={props.onComponentDragEnd}
                        />
                      ))}
                    </>
                  ) : null}
                </>
              )}
            </div>
          </div>
        </SidebarSectionPanel>
      ) : null}

      {/* Inline 1-click Slot Fill Picker */}
      {slotFillMenu && actions?.onInsertIntoSlot ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => dispatch({ type: 'closeMenu' })}
          />
          <PopoverSurface
            ref={(el) => {
              el?.focus();
            }}
            placement="fixed"
            style={{ left: `${slotFillMenu.x}px`, top: `${slotFillMenu.y}px`, outline: 'none' }}
            root={{
              role: 'menu',
              tabIndex: -1,
              'data-testid': 'slot-fill-menu',
              onKeyDown: (e) => {
                if (e.key === 'Escape') {
                  e.stopPropagation();
                  dispatch({ type: 'closeMenu' });
                }
              },
            }}
          >
            <MenuHeading>Fill "{slotFillMenu.slotName}"</MenuHeading>
            {availableComponents.slice(0, 10).map((comp) => (
              <MenuRow
                key={comp.name}
                root={{
                  role: 'menuitem',
                  onClick: () => {
                    actions.onInsertIntoSlot!(
                      slotFillMenu.instanceId,
                      slotFillMenu.slotName,
                      comp.name,
                    );
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="instance" />}
              >
                {comp.label}
              </MenuRow>
            ))}
          </PopoverSurface>
        </>
      ) : null}

      {/* Right-click AST Context Menu */}
      {contextMenu && actions ? (
        <>
          <div
            aria-hidden="true"
            style={{ position: 'fixed', inset: 0, zIndex: 119 }}
            onMouseDown={() => dispatch({ type: 'closeMenu' })}
          />
          <PopoverSurface
            ref={(el) => {
              el?.focus();
            }}
            placement="fixed"
            style={{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px`, outline: 'none' }}
            root={{
              role: 'menu',
              tabIndex: -1,
              'data-testid': 'layer-context-menu',
              onKeyDown: (e) => {
                if (e.key === 'Escape') {
                  e.stopPropagation();
                  dispatch({ type: 'closeMenu' });
                }
              },
            }}
          >
            {actions.onCenterInCanvas ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-center-in-canvas',
                  onClick: () => {
                    actions.onCenterInCanvas!(contextMenu.layer.sourceId ?? contextMenu.layer.id);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<IconEye hidden={false} />}
              >
                Center in Canvas
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            actions.onConvertToComponent &&
            (contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity' ||
              contextMenu.layer.kind === 'instance' ||
              contextMenu.layer.kind === 'scene') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-create-component',
                  onClick: () => {
                    const name = toPascalIdentifier(contextMenu.layer.name, 'Component');
                    actions.onConvertToComponent!(contextMenu.layer.sourceId!, name);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="component" />}
                meta={<BadgePill>⌥⌘K</BadgePill>}
              >
                Create Component
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.inComponent &&
            actions.onConvertToSlot &&
            (contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity' ||
              contextMenu.layer.kind === 'instance') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-convert-to-slot',
                  onClick: () => {
                    const name = toCamelIdentifier(contextMenu.layer.name, 'children');
                    actions.onConvertToSlot!(contextMenu.layer.sourceId!, name);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Convert to Slot
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            actions.onAddSlot &&
            (contextMenu.layer.kind === 'component' ||
              contextMenu.layer.kind === 'element' ||
              contextMenu.layer.kind === 'entity') ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-add-slot',
                  onClick: () => {
                    actions.onAddSlot!(contextMenu.layer.sourceId!, 'children');
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Add Slot
              </MenuRow>
            ) : null}

            {contextMenu.layer.kind === 'slot' &&
            contextMenu.layer.sourceId &&
            actions.onUnwrapSlot ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-unwrap-slot',
                  onClick: () => {
                    actions.onUnwrapSlot!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="slot" />}
              >
                Unwrap Slot
              </MenuRow>
            ) : null}

            {contextMenu.layer.kind === 'instance' &&
            contextMenu.layer.componentSourceId ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-go-to-main',
                  onClick: () => {
                    drillIntoComponent(
                      contextMenu.layer.componentSourceId!,
                      contextMenu.layer.componentRef ?? contextMenu.layer.name,
                    );
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="component" />}
              >
                Edit Main Component
              </MenuRow>
            ) : null}

            {contextMenu.layer.kind === 'instance' &&
            contextMenu.layer.sourceId &&
            actions.onDetachInstance ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-detach-instance',
                  onClick: () => {
                    actions.onDetachInstance!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                icon={<LayerKindIcon kind="element" />}
              >
                Detach Instance
              </MenuRow>
            ) : null}

            {availableComponents.length > 0 &&
            canAcceptInsideDrop(contextMenu.layer.kind) &&
            (contextMenu.layer.kind === 'insert'
              ? Boolean(actions.onInsertIntoSlot && contextMenu.layer.instanceId && contextMenu.layer.slotName)
              : Boolean(actions.onInsertComponent)) ? (
              <>
                <MenuDivider />
                <MenuHeading>
                  {contextMenu.layer.kind === 'insert'
                    ? `Fill ${contextMenu.layer.slotName}`
                    : 'Insert Component'}
                </MenuHeading>
                {availableComponents.slice(0, 6).map((comp) => (
                  <MenuRow
                    key={comp.name}
                    root={{
                      role: 'menuitem',
                      onClick: () => {
                        if (
                          contextMenu.layer.kind === 'insert' &&
                          contextMenu.layer.instanceId &&
                          contextMenu.layer.slotName
                        ) {
                          actions.onInsertIntoSlot?.(
                            contextMenu.layer.instanceId,
                            contextMenu.layer.slotName,
                            comp.name,
                            comp.file,
                          );
                        } else {
                          actions.onInsertComponent?.(
                            comp.name,
                            contextMenu.layer.sourceId,
                            comp.file,
                          );
                        }
                        dispatch({ type: 'closeMenu' });
                      },
                    }}
                    icon={<LayerKindIcon kind="instance" />}
                  >
                    {comp.label}
                  </MenuRow>
                ))}
              </>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            (actions.onRenameLayerNode || contextMenu.layer.deletable) ? (
              <MenuDivider />
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            !contextMenu.layer.isFallbackPreview &&
            actions.onDuplicateLayerNode ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-duplicate',
                  onClick: () => {
                    actions.onDuplicateLayerNode!(contextMenu.layer.sourceId!);
                    dispatch({ type: 'closeMenu' });
                  },
                }}
                meta={<BadgePill>⌘D</BadgePill>}
              >
                Duplicate
              </MenuRow>
            ) : null}

            {contextMenu.layer.sourceId &&
            contextMenu.layer.kind !== 'insert' &&
            actions.onRenameLayerNode ? (
              <MenuRow
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-rename',
                  onClick: () => startRename(contextMenu.frameId, contextMenu.layer),
                }}
              >
                Rename
              </MenuRow>
            ) : null}

            {contextMenu.layer.deletable ? (
              <MenuRow
                danger
                root={{
                  role: 'menuitem',
                  'data-testid': 'ctx-delete',
                  onClick: () => {
                    if (contextMenu.layer.sourceId && actions.onDeleteLayerNode) {
                      actions.onDeleteLayerNode(contextMenu.layer.sourceId);
                    } else {
                      props.onDeleteEntity(contextMenu.layer.id);
                    }
                    dispatch({ type: 'closeMenu' });
                  },
                }}
              >
                Delete
              </MenuRow>
            ) : null}
          </PopoverSurface>
        </>
      ) : null}
    </FloatingPanel>
  );
}
