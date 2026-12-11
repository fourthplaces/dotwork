import type { LayerNode } from '@dotwork/stage-protocol';
import {
  IconBox,
  IconComponent,
  IconDiamond,
  IconFrame,
  IconImage,
  IconLayers,
  IconSliders,
  IconSlot,
  IconType,
} from '../../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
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
        <IconFrame size="xs" />
      </span>
    );
  }
  switch (props.kind) {
    case 'component':
      return (
        <span className="dw-layer-icon dw-layer-icon--component" aria-hidden="true">
          <IconComponent size="xs" />
        </span>
      );
    case 'instance':
      return (
        <span className="dw-layer-icon dw-layer-icon--instance" aria-hidden="true">
          <IconDiamond size="xs" />
        </span>
      );
    case 'slot':
      return (
        <span className="dw-layer-icon dw-layer-icon--slot" aria-hidden="true">
          <IconSlot size="xs" />
        </span>
      );
    case 'insert':
      return (
        <span className="dw-layer-icon dw-layer-icon--insert" aria-hidden="true">
          <IconSlot size="xs" />
        </span>
      );
    case 'scene':
      return (
        <span
          className={`dw-layer-icon dw-layer-icon--scene${props.isActiveScene ? ' dw-layer-icon--scene-active' : ''}`}
          aria-hidden="true"
        >
          <IconFrame size="xs" />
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
            <IconImage size="xs" />
          </span>
        );
      }
      return (
        <span className="dw-layer-icon dw-layer-icon--element" aria-hidden="true">
          <IconBox size="xs" />
        </span>
      );
    }
    case 'text':
      return (
        <span className="dw-layer-icon dw-layer-icon--text" aria-hidden="true">
          <IconType size="xs" />
        </span>
      );
    case 'plane':
      return (
        <span className="dw-layer-icon dw-layer-icon--plane" aria-hidden="true">
          <IconImage size="xs" />
        </span>
      );
    case 'state':
      return (
        <span className="dw-layer-icon dw-layer-icon--state" aria-hidden="true">
          <IconDiamond size="xs" />
        </span>
      );
    case 'pass':
      return (
        <span className="dw-layer-icon dw-layer-icon--pass" aria-hidden="true">
          <IconLayers size="xs" />
        </span>
      );
    case 'input':
    case 'mask':
      return (
        <span className="dw-layer-icon dw-layer-icon--mask" aria-hidden="true">
          <IconSliders size="xs" />
        </span>
      );
    default:
      return (
        <span className="dw-layer-icon dw-layer-icon--entity" aria-hidden="true">
          <span
            className="dw-entity-swatch"
            style={{ background: props.color || 'var(--dw-warn, #d8b577)' }}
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

