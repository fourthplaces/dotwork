import type { LayerNode } from '@dotwork/stage-protocol';
import type { LeftEntityItem } from './types.ts';

export function entitiesToLayerNodes(entities: LeftEntityItem[]): LayerNode[] {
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

export function toPascalIdentifier(raw: string, fallback: string): string {
  const cleaned = raw
    .replace(/[^A-Za-z0-9]+/g, ' ')
    .trim()
    .split(/\s+/)
    .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
    .join('');
  return cleaned || fallback;
}

export function toCamelIdentifier(raw: string, fallback: string): string {
  const pascal = toPascalIdentifier(raw, fallback);
  return pascal ? pascal[0]!.toLowerCase() + pascal.slice(1) : fallback;
}

export function isDescendant(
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

export function canAcceptInsideDrop(kind: LayerNode['kind']): boolean {
  return (
    kind === 'component' ||
    kind === 'scene' ||
    kind === 'element' ||
    kind === 'entity' ||
    kind === 'slot' ||
    kind === 'insert'
  );
}

export function LayerKindIcon(props: {
  kind: LayerNode['kind'];
  color?: string | null;
  isFrame?: boolean;
  isActiveScene?: boolean;
  hasChildren?: boolean;
  tagType?: string | null;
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
    case 'element': {
      if (props.color) {
        return (
          <span className="dw-layer-icon dw-layer-icon--entity" aria-hidden="true">
            <span className="dw-entity-swatch" style={{ background: props.color }} />
          </span>
        );
      }
      const tag = (props.tagType ?? '').trim().toLowerCase();
      if (tag === 'img' || tag === 'image' || tag === 'svg' || tag === 'icon' || tag === 'video' || tag === 'canvas') {
        return (
          <span className="dw-layer-icon dw-layer-icon--element" aria-hidden="true">
            <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
              <rect x="2.4" y="2.8" width="11.2" height="10.4" rx="2" />
              <circle cx="6" cy="6.2" r="1" fill="currentColor" stroke="none" />
              <path d="M3.2 11.4l2.9-3 2.1 2 1.8-1.8 2.8 2.8" />
            </svg>
          </span>
        );
      }
      if (tag === 'spacer' || tag === 'divider' || tag === 'hr') {
        return (
          <span className="dw-layer-icon dw-layer-icon--element" aria-hidden="true">
            <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
              <path d="M2.5 8h11M5 5.6L2.5 8 5 10.4M11 5.6L13.5 8 11 10.4" />
            </svg>
          </span>
        );
      }
      if (props.hasChildren) {
        return (
          <span className="dw-layer-icon dw-layer-icon--element" aria-hidden="true">
            <svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
              <rect x="2.5" y="2.5" width="11" height="11" rx="2.2" />
              <path d="M5 6.2h6M5 9.8h4" opacity="0.65" />
            </svg>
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
    }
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

export type LayerContextMenuState = {
  x: number;
  y: number;
  frameId: string;
  layer: LayerNode;
};

export type SlotFillMenuState = {
  x: number;
  y: number;
  instanceId: string;
  slotName: string;
};

export type DropIndicatorState = {
  frameId: string;
  targetId: string;
  position: 'before' | 'inside' | 'after';
};

export type CollapseEntry = {
  collapsed: boolean;
  selectionSig: string;
};

export type OpenMenuState =
  | null
  | { kind: 'engine' }
  | { kind: 'add'; mode: 'main' | 'component' | 'slot'; compName: string; slotName: string }
  | { kind: 'context'; menu: LayerContextMenuState }
  | { kind: 'slotFill'; menu: SlotFillMenuState };

export type DraggedLayerState = {
  frameId: string;
  id: string;
  sourceId: string;
};

export type LeftEntitiesUiState = {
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

export type LeftEntitiesUiAction =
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

export const INITIAL_LEFT_ENTITIES_UI: LeftEntitiesUiState = {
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

export function leftEntitiesUiReducer(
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

