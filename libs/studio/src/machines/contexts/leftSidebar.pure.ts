import type { LayerNode } from '@dotwork/stage-protocol';
import type { LeftComponentDefinition, LeftEntityItem } from '@dotwork/ui/metal';
import {
  defineLeftSidebarPure,
  type LeftSidebarFlowData,
  type LsTreeRowView,
} from './leftSidebar.gen.ts';

function toPascalIdentifier(raw: string, fallback = 'Component'): string {
  const parts = raw
    .replace(/[^a-zA-Z0-9]+/g, ' ')
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (parts.length === 0) return fallback;
  const joined = parts.map((p) => p.charAt(0).toUpperCase() + p.slice(1)).join('');
  return /^[A-Za-z_]/.test(joined) ? joined : `${fallback}${joined}`;
}

function toCamelIdentifier(raw: string, fallback = 'children'): string {
  const p = toPascalIdentifier(raw, fallback);
  return p.charAt(0).toLowerCase() + p.slice(1);
}

function canAcceptInsideDrop(kind: LayerNode['kind']): boolean {
  return (
    kind === 'scene' ||
    kind === 'component' ||
    kind === 'element' ||
    kind === 'entity' ||
    kind === 'slot' ||
    kind === 'insert'
  );
}

function entitiesToLayerNodes(entities: readonly LeftEntityItem[]): LayerNode[] {
  return entities.map((e) => ({
    id: e.id,
    name: e.name,
    kind: e.kind ?? 'entity',
    color: e.color,
    indent: e.indent,
    parentId: e.parentId ?? null,
    hasChildren: e.hasChildren,
    badge: e.badge ?? null,
    hidden: e.hidden,
    selected: e.selected,
    focused: e.focused,
    toggleable: true,
    deletable: true,
  }));
}

function resolveLayerKindFlags(kind: LayerNode['kind'], color?: string | null) {
  const isColorDot = (kind === 'entity' || kind === 'plane') && Boolean(color);
  const kindScene = kind === 'scene';
  const kindComponent = kind === 'component';
  const kindInstance = kind === 'instance';
  const kindSlot = kind === 'slot' || kind === 'insert';
  const kindImage = !isColorDot && kind === 'plane';
  const kindText = kind === 'text';
  const kindState = kind === 'state';
  const kindBox =
    !isColorDot &&
    !kindScene &&
    !kindComponent &&
    !kindInstance &&
    !kindSlot &&
    !kindImage &&
    !kindText &&
    !kindState;
  return {
    swatchColor: color || '#85aed1',
    kindScene,
    kindComponent,
    kindInstance,
    kindSlot,
    kindImage,
    kindText,
    kindState,
    kindColorDot: isColorDot,
    kindBox,
  };
}

function isDescendant(byId: Map<string, LayerNode>, candidateId: string, ancestorId: string): boolean {
  let cur = byId.get(candidateId);
  let guard = 0;
  while (cur?.parentId && guard < 128) {
    if (cur.parentId === ancestorId) return true;
    cur = byId.get(cur.parentId);
    guard += 1;
  }
  return false;
}

interface DerivedFrame {
  id: string;
  title: string;
  isRealCanvas: boolean;
  selected: boolean;
  layers: readonly LayerNode[];
}

function resolveEditingComponent(data: LeftSidebarFlowData): LeftComponentDefinition | null {
  const defs = data.componentDefinitions;
  if (data.activeComponentId !== null) {
    if (!data.activeComponentId) return null;
    return (
      defs.find(
        (c) =>
          c.id === data.activeComponentId ||
          c.name === data.activeComponentId ||
          c.layers[0]?.id === data.activeComponentId,
      ) ?? null
    );
  }
  if (data.editingComponentId) {
    return defs.find((c) => c.id === data.editingComponentId) ?? null;
  }
  return null;
}

function buildFrames(data: LeftSidebarFlowData, editingComp: LeftComponentDefinition | null): DerivedFrame[] {
  if (editingComp) {
    return [
      {
        id: `comp:${editingComp.id}`,
        title: editingComp.name,
        isRealCanvas: false,
        selected: true,
        layers: editingComp.layers,
      },
    ];
  }
  const useAst = Boolean(data.astLayers && data.astLayers.length > 0);
  const hasReal = data.canvases.length > 0;
  const entityOverlay = new Map(data.entities.map((e) => [e.id, e]));
  if (useAst && (!hasReal || data.canvases.length <= 1)) {
    return [
      {
        id: 'ast:root',
        title: data.projectTitle,
        isRealCanvas: false,
        selected: true,
        layers: data.astLayers!,
      },
    ];
  }
  if (hasReal) {
    return data.canvases.map((c) => {
      const isActive = c.id === data.activeCanvasId;
      const rawLayers = c.layers ?? [];
      const hasEntityLayers = rawLayers.some((l) => l.kind === 'entity' || l.kind === 'plane');
      const layers: LayerNode[] =
        isActive && useAst
          ? [...data.astLayers!]
          : isActive && data.entities.length > 0 && (hasEntityLayers || rawLayers.length === 0)
            ? entitiesToLayerNodes(data.entities)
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
      id: 'default',
      title: data.projectTitle,
      isRealCanvas: false,
      selected: true,
      layers: entitiesToLayerNodes(data.entities),
    },
  ];
}

function findLayer(data: LeftSidebarFlowData, frameId: string, layerId: string): { frame: DerivedFrame; layer: LayerNode } | null {
  const frames = buildFrames(data, resolveEditingComponent(data));
  const frame = frames.find((f) => f.id === frameId) ?? frames[0];
  if (!frame) return null;
  const layer = frame.layers.find((l) => l.id === layerId);
  return layer ? { frame, layer } : null;
}

function resolveDefaultParents(data: LeftSidebarFlowData): {
  activeSelected: LayerNode | null;
  insertParentId: string;
  slotParentId: string;
} {
  const editing = resolveEditingComponent(data);
  const frames = buildFrames(data, editing);
  let activeSelected: LayerNode | null = null;
  for (const f of frames) {
    const hit = f.layers.find((l) => l.selected);
    if (hit) {
      activeSelected = hit;
      break;
    }
  }
  const firstFrame = frames[0];
  const firstSource = firstFrame?.layers.find((l) => l.sourceId)?.sourceId ?? '';
  const insertParentId = activeSelected?.sourceId ?? editing?.id ?? firstSource;
  const slotParentId =
    editing?.id ??
    (activeSelected?.kind === 'component' || activeSelected?.kind === 'element'
      ? activeSelected.sourceId ?? ''
      : firstSource);
  return { activeSelected, insertParentId, slotParentId };
}

function closeAllMenus(data: LeftSidebarFlowData): void {
  data.addMenuMode = 'closed';
  data.engineMenuOpen = false;
  data.slotFillInstanceId = null;
  data.slotFillName = null;
  data.ctxFrameId = null;
  data.ctxLayerId = null;
}

function emit(data: LeftSidebarFlowData, cmd: string, a = '', b = '', c = ''): void {
  data.emitCmd = cmd;
  data.emitA = a;
  data.emitB = b;
  data.emitC = c;
}

function setKeyCollapsed(data: LeftSidebarFlowData, key: string, collapsed: boolean): void {
  const col = new Set(data.collapsedKeys);
  const exp = new Set(data.expandedKeys);
  if (collapsed) {
    col.add(key);
    exp.delete(key);
  } else {
    col.delete(key);
    exp.add(key);
  }
  data.collapsedKeys = [...col];
  data.expandedKeys = [...exp];
}

export const leftSidebarPure = defineLeftSidebarPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.width = ev.width;
        data.projectTitle = ev.projectTitle;
        data.focusedEntityName = ev.focusedEntityName;
        data.entities = ev.entities;
        data.astLayers = ev.astLayers;
        data.componentDefinitions = ev.componentDefinitions;
        data.activeComponentId = ev.activeComponentId;
        data.revealedLayerId = ev.revealedLayerId;
        data.defaultCollapsedIds = ev.defaultCollapsedIds;
        data.availableComponents = ev.availableComponents;
        data.activeSceneIndex = ev.activeSceneIndex;
        data.engines = ev.engines;
        data.activeEngineId = ev.activeEngineId;
        data.sections = ev.sections;
        data.canvases = ev.canvases;
        data.activeCanvasId = ev.activeCanvasId;
        data.activePcPagePath = ev.activePcPagePath;
        data.pcPageCount = ev.pcPageCount;
        if (ev.focusFilesSearchNonce > data.seenFilesNonce) {
          data.seenFilesNonce = ev.focusFilesSearchNonce;
          data.activeTab = 'files';
        }
        data.canBackHome = ev.canBackHome;
        data.canQuickFind = ev.canQuickFind;
        data.canAddCanvas = ev.canAddCanvas;
        data.canDuplicateCanvas = ev.canDuplicateCanvas;
        data.canRemoveCanvas = ev.canRemoveCanvas;
        data.canCreateComponent = ev.canCreateComponent;
        data.canConvertToComponent = ev.canConvertToComponent;
        data.canDetachInstance = ev.canDetachInstance;
        data.canConvertToSlot = ev.canConvertToSlot;
        data.canUnwrapSlot = ev.canUnwrapSlot;
        data.canAddSlot = ev.canAddSlot;
        data.canInsertIntoSlot = ev.canInsertIntoSlot;
        data.canInsertComponent = ev.canInsertComponent;
        data.canInsertElement = ev.canInsertElement;
        data.canMoveLayerNode = ev.canMoveLayerNode;
        data.canRenameLayerNode = ev.canRenameLayerNode;
        data.canDuplicateLayerNode = ev.canDuplicateLayerNode;
        data.canDeleteLayerNode = ev.canDeleteLayerNode;
        data.canGoToMainComponent = ev.canGoToMainComponent;
        data.canCenterInCanvas = ev.canCenterInCanvas;
        data.canSelectSceneIndex = ev.canSelectSceneIndex;
        data.canPreviewCanvas = ev.canPreviewCanvas;
        data.canSelectPcPage = ev.canSelectPcPage;
        data.canLockLayer = ev.canLockLayer;
        data.lockedLayerIds = ev.lockedLayerIds;
      },
      homeClicked(_st, _ev, next, data) {
        emit(data, 'backHome');
        return next.stay();
      },
      quickFindClicked(_st, _ev, next, data) {
        emit(data, 'openQuickFind');
        return next.stay();
      },
      collapseClicked(_st, _ev, next, data) {
        emit(data, 'toggleOpen');
        return next.stay();
      },
      layersTabClicked(_st, _ev, data) {
        data.activeTab = 'layers';
      },
      filesTabClicked(_st, _ev, data) {
        closeAllMenus(data);
        data.activeTab = 'files';
      },
      exitFocusClicked(_st, _ev, next, data) {
        emit(data, 'exitFocus');
        return next.stay();
      },
      toggleAddMenuClicked(_st, _ev, data) {
        const nextOpen = data.addMenuMode === 'closed';
        closeAllMenus(data);
        if (nextOpen) {
          data.addMenuMode = 'main';
          data.addCompDraft = '';
          data.addSlotDraft = 'children';
        }
      },
      closeMenusClicked(_st, _ev, data) {
        closeAllMenus(data);
      },
      addCanvasClicked(_st, _ev, next, data) {
        closeAllMenus(data);
        emit(data, 'addCanvas');
        return next.stay();
      },
      openAddCompMode(_st, _ev, data) {
        data.addMenuMode = 'component';
        data.addCompDraft = '';
      },
      openAddSlotMode(_st, _ev, data) {
        data.addMenuMode = 'slot';
        data.addSlotDraft = 'children';
      },
      backToAddMainMode(_st, _ev, data) {
        data.addMenuMode = 'main';
      },
      addCompDraftChanged(_st, ev, data) {
        data.addCompDraft = ev.value;
      },
      addCompSubmitted(_st, ev, next, data) {
        const clean = toPascalIdentifier((ev.value || data.addCompDraft).trim(), '');
        closeAllMenus(data);
        emit(data, clean ? 'createComponent' : '', clean);
        return next.stay();
      },
      addCompConfirmClicked(_st, _ev, next, data) {
        const clean = toPascalIdentifier(data.addCompDraft.trim(), '');
        closeAllMenus(data);
        emit(data, clean ? 'createComponent' : '', clean);
        return next.stay();
      },
      addSlotDraftChanged(_st, ev, data) {
        data.addSlotDraft = ev.value;
      },
      addSlotSubmitted(_st, ev, next, data) {
        const clean = toCamelIdentifier((ev.value || data.addSlotDraft).trim(), 'children');
        const { slotParentId } = resolveDefaultParents(data);
        closeAllMenus(data);
        emit(data, slotParentId ? 'addSlot' : '', slotParentId, clean);
        return next.stay();
      },
      addSlotConfirmClicked(_st, _ev, next, data) {
        const clean = toCamelIdentifier(data.addSlotDraft.trim(), 'children');
        const { slotParentId } = resolveDefaultParents(data);
        closeAllMenus(data);
        emit(data, slotParentId ? 'addSlot' : '', slotParentId, clean);
        return next.stay();
      },
      addElementClicked(_st, _ev, next, data) {
        const { insertParentId } = resolveDefaultParents(data);
        closeAllMenus(data);
        emit(data, 'insertElement', 'Entity', insertParentId);
        return next.stay();
      },
      addMenuCompClicked(_st, ev, next, data) {
        const comp = data.availableComponents.find((c) => c.name === ev.id);
        const { activeSelected, insertParentId } = resolveDefaultParents(data);
        closeAllMenus(data);
        if (!comp) {
          emit(data, '');
          return next.stay();
        }
        if (
          activeSelected?.kind === 'insert' &&
          activeSelected.instanceId &&
          activeSelected.slotName &&
          data.canInsertIntoSlot
        ) {
          emit(data, 'insertIntoSlot', activeSelected.instanceId, activeSelected.slotName, `${comp.name}\0${comp.file ?? ''}`);
        } else {
          emit(data, 'insertComponent', comp.name, insertParentId, comp.file ?? '');
        }
        return next.stay();
      },
      drillBackClicked(_st, _ev, next, data) {
        data.editingComponentId = null;
        emit(data, 'exitComponentIsolation');
        return next.stay();
      },
      drillAddSlotClicked(_st, _ev, next, data) {
        const editing = resolveEditingComponent(data);
        emit(data, editing ? 'addSlot' : '', editing?.id ?? '', 'children');
        return next.stay();
      },
      drillUsedInClicked(_st, ev, next, data) {
        emit(data, ev.file ? 'selectPcPage' : '', ev.file);
        return next.stay();
      },
      sectionToggled(_st, ev, data) {
        const set = new Set(data.collapsedSections);
        if (set.has(ev.id)) set.delete(ev.id);
        else set.add(ev.id);
        data.collapsedSections = [...set];
      },
      sectionItemClicked(_st, ev, next, data) {
        emit(data, 'sectionSelect', ev.sectionId, ev.itemId);
        return next.stay();
      },
      sectionItemSpawned(_st, ev, next, data) {
        emit(data, 'sectionSpawn', ev.sectionId, ev.itemId);
        return next.stay();
      },
      frameSelected(_st, ev, next, data) {
        emit(data, 'selectCanvas', ev.frameId);
        return next.stay();
      },
      frameCollapseToggled(_st, ev, data) {
        const key = `frame:${ev.frameId}`;
        const col = new Set(data.collapsedKeys);
        setKeyCollapsed(data, key, !col.has(key));
      },
      frameDuplicateClicked(_st, ev, next, data) {
        emit(data, 'duplicateCanvas', ev.frameId);
        return next.stay();
      },
      frameRemoveClicked(_st, ev, next, data) {
        emit(data, 'removeCanvas', ev.frameId);
        return next.stay();
      },
      layerClicked(_st, ev, next, data) {
        const layerKey = `${ev.frameId}:${ev.layerId}`;
        if (data.renamingKey === layerKey) {
          emit(data, '');
          return next.stay();
        }
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        if (hit.layer.kind === 'scene' && typeof hit.layer.sceneIndex === 'number') {
          setKeyCollapsed(data, layerKey, false);
        }
        emit(
          data,
          'selectLayer',
          hit.frame.id,
          hit.layer.id,
          `${hit.frame.isRealCanvas ? '1' : '0'}:${hit.layer.kind}:${hit.layer.sceneIndex ?? ''}:0`,
        );
        return next.stay();
      },
      layerShiftClicked(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        emit(
          data,
          'selectLayer',
          hit.frame.id,
          hit.layer.id,
          `${hit.frame.isRealCanvas ? '1' : '0'}:${hit.layer.kind}:${hit.layer.sceneIndex ?? ''}:1`,
        );
        return next.stay();
      },
      layerDoubleClicked(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        const { frame, layer } = hit;
        if (
          (layer.kind === 'instance' || (layer.kind === 'component' && !layer.hasChildren)) &&
          layer.componentSourceId
        ) {
          const found =
            data.componentDefinitions.find((c) => c.id === layer.componentSourceId) ??
            (layer.componentRef
              ? data.componentDefinitions.find((c) => c.name === layer.componentRef)
              : undefined);
          if (found && found.scope !== 'global') {
            data.editingComponentId = found.id;
          }
          emit(
            data,
            'goToMainComponent',
            layer.componentSourceId,
            layer.componentRef ?? found?.name ?? '',
            found?.file ?? '',
          );
          return next.stay();
        }
        if (!layer.isFallbackPreview && data.canRenameLayerNode && layer.sourceId && layer.kind !== 'insert') {
          data.renamingKey = `${frame.id}:${layer.id}`;
          data.renameDraft = layer.name;
        }
        emit(data, '');
        return next.stay();
      },
      layerHovered(_st, ev, next, data) {
        data.emitHoverId = ev.layerId;
        return next.stay();
      },
      layerHoverLeft(_st, _ev, next, data) {
        data.emitHoverId = null;
        return next.stay();
      },
      layerCollapseToggled(_st, ev, data) {
        const key = `${ev.frameId}:${ev.layerId}`;
        const defaultCol = new Set(data.defaultCollapsedIds);
        const col = new Set(data.collapsedKeys);
        const exp = new Set(data.expandedKeys);
        const isCurrentlyCollapsed = col.has(key) || (defaultCol.has(ev.layerId) && !exp.has(key));
        setKeyCollapsed(data, key, !isCurrentlyCollapsed);
      },
      layerPreviewClicked(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        emit(
          data,
          hit && typeof hit.layer.sceneIndex === 'number' ? 'previewCanvas' : '',
          String(hit?.layer.sceneIndex ?? ''),
        );
        return next.stay();
      },
      layerVisibilityToggled(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        const isEntityKind =
          hit.layer.kind === 'entity' || hit.layer.kind === 'plane';
        if (isEntityKind && !hit.layer.virtual) {
          emit(data, 'toggleVisibility', hit.layer.id);
        } else {
          const canvasId = hit.frame.isRealCanvas
            ? hit.frame.id
            : (data.activeCanvasId ?? data.canvases[0]?.id ?? 'main');
          emit(data, 'toggleCanvasLayer', canvasId, hit.layer.id);
        }
        return next.stay();
      },
      layerLockToggled(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit || !data.canLockLayer) {
          emit(data, '');
          return next.stay();
        }
        emit(data, 'toggleLockLayer', hit.layer.id, hit.layer.sourceId ?? '', hit.layer.name);
        return next.stay();
      },
      layerDeleteClicked(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        if (hit.layer.sourceId && data.canDeleteLayerNode) {
          emit(data, 'deleteLayerNode', hit.layer.sourceId);
        } else {
          emit(data, 'deleteEntity', hit.layer.id);
        }
        return next.stay();
      },
      layerRenameDraftChanged(_st, ev, data) {
        data.renameDraft = ev.value;
      },
      layerRenameSubmitted(_st, ev, next, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        const nextName = (ev.value || data.renameDraft).trim();
        data.renamingKey = null;
        data.renameDraft = '';
        if (hit && hit.layer.sourceId && nextName && nextName !== hit.layer.name) {
          emit(data, 'renameLayerNode', hit.layer.sourceId, nextName);
        } else {
          emit(data, '');
        }
        return next.stay();
      },
      layerRenameBlurred(_st, ev, next, data) {
        const key = `${ev.frameId}:${ev.layerId}`;
        if (data.renamingKey !== key) {
          emit(data, '');
          return next.stay();
        }
        const hit = findLayer(data, ev.frameId, ev.layerId);
        const nextName = data.renameDraft.trim();
        data.renamingKey = null;
        data.renameDraft = '';
        if (hit && hit.layer.sourceId && nextName && nextName !== hit.layer.name) {
          emit(data, 'renameLayerNode', hit.layer.sourceId, nextName);
        } else {
          emit(data, '');
        }
        return next.stay();
      },
      layerRenameCancelled(_st, _ev, data) {
        data.renamingKey = null;
        data.renameDraft = '';
      },
      layerContextMenuOpened(_st, ev, data) {
        const hit = findLayer(data, ev.frameId, ev.layerId);
        if (!hit || (!hit.layer.sourceId && hit.layer.kind !== 'insert')) return;
        closeAllMenus(data);
        data.ctxFrameId = hit.frame.id;
        data.ctxLayerId = hit.layer.id;
        data.menuX = ev.x;
        data.menuY = ev.y;
      },
      slotFillMenuOpened(_st, ev, data) {
        closeAllMenus(data);
        data.slotFillInstanceId = ev.instanceId;
        data.slotFillName = ev.slotName;
        data.menuX = ev.x;
        data.menuY = ev.y;
      },
      slotFillOptionClicked(_st, ev, next, data) {
        const instId = data.slotFillInstanceId ?? '';
        const slotName = data.slotFillName ?? '';
        const comp = data.availableComponents.find((c) => c.name === ev.id);
        closeAllMenus(data);
        emit(
          data,
          instId && slotName && comp ? 'insertIntoSlot' : '',
          instId,
          slotName,
          comp ? `${comp.name}\0${comp.file ?? ''}` : '',
        );
        return next.stay();
      },
      layerDragStarted(_st, ev, data) {
        data.dragFrameId = ev.frameId;
        data.dragLayerId = ev.layerId;
        data.dragSourceId = ev.sourceId;
        data.dropFrameId = null;
        data.dropTargetId = null;
      },
      layerDragOver(_st, ev, data) {
        if (!data.dragLayerId || data.dragFrameId !== ev.frameId || data.dragLayerId === ev.targetId) return;
        const frames = buildFrames(data, resolveEditingComponent(data));
        const frame = frames.find((f) => f.id === ev.frameId);
        if (!frame) return;
        const byId = new Map(frame.layers.map((l) => [l.id, l]));
        const target = byId.get(ev.targetId);
        if (!target || target.virtual || isDescendant(byId, ev.targetId, data.dragLayerId)) return;
        data.dropFrameId = ev.frameId;
        data.dropTargetId = ev.targetId;
        data.dropPosition = ev.position;
      },
      layerDragLeft(_st, ev, data) {
        if (data.dropTargetId === ev.targetId) {
          data.dropFrameId = null;
          data.dropTargetId = null;
        }
      },
      layerDropped(_st, ev, next, data) {
        const srcId = data.dragSourceId;
        const dragId = data.dragLayerId;
        const pos = data.dropPosition;
        const hit = findLayer(data, ev.frameId, ev.targetId);
        data.dragFrameId = null;
        data.dragLayerId = null;
        data.dragSourceId = null;
        data.dropFrameId = null;
        data.dropTargetId = null;
        if (srcId && dragId && hit && !hit.layer.virtual && dragId !== hit.layer.id) {
          const byId = new Map(hit.frame.layers.map((l) => [l.id, l]));
          if (!isDescendant(byId, hit.layer.id, dragId)) {
            const targetRef =
              hit.layer.kind === 'insert'
                ? (hit.layer.virtId ?? hit.layer.id)
                : (hit.layer.sourceId ?? hit.layer.id);
            emit(data, 'moveLayerNode', srcId, targetRef, pos);
            return next.stay();
          }
        }
        emit(data, '');
        return next.stay();
      },
      layerDragEnded(_st, _ev, data) {
        data.dragFrameId = null;
        data.dragLayerId = null;
        data.dragSourceId = null;
        data.dropFrameId = null;
        data.dropTargetId = null;
      },
      engineTriggerClicked(_st, _ev, data) {
        const nextOpen = !data.engineMenuOpen;
        closeAllMenus(data);
        data.engineMenuOpen = nextOpen;
      },
      engineSelected(_st, ev, next, data) {
        closeAllMenus(data);
        emit(data, ev.id && ev.id !== data.activeEngineId ? 'selectEngine' : '', ev.id);
        return next.stay();
      },
      ctxCenterClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(data, hit ? 'centerInCanvas' : '', hit ? (hit.layer.sourceId ?? hit.layer.id) : '');
        return next.stay();
      },
      ctxCreateCompClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(
          data,
          hit?.layer.sourceId ? 'convertToComponent' : '',
          hit?.layer.sourceId ?? '',
          hit ? toPascalIdentifier(hit.layer.name, 'Component') : '',
        );
        return next.stay();
      },
      ctxConvertSlotClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(
          data,
          hit?.layer.sourceId ? 'convertToSlot' : '',
          hit?.layer.sourceId ?? '',
          hit ? toCamelIdentifier(hit.layer.name, 'children') : '',
        );
        return next.stay();
      },
      ctxAddSlotClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(data, hit?.layer.sourceId ? 'addSlot' : '', hit?.layer.sourceId ?? '', 'children');
        return next.stay();
      },
      ctxUnwrapSlotClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(data, hit?.layer.sourceId ? 'unwrapSlot' : '', hit?.layer.sourceId ?? '');
        return next.stay();
      },
      ctxGoToMainClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        if (hit?.layer.componentSourceId) {
          emit(data, 'goToMainComponent', hit.layer.componentSourceId, hit.layer.componentRef ?? hit.layer.name, '');
        } else {
          emit(data, '');
        }
        return next.stay();
      },
      ctxDetachClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(data, hit?.layer.sourceId ? 'detachInstance' : '', hit?.layer.sourceId ?? '');
        return next.stay();
      },
      ctxInsertCompClicked(_st, ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        const comp = data.availableComponents.find((c) => c.name === ev.id);
        closeAllMenus(data);
        if (!hit || !comp) {
          emit(data, '');
          return next.stay();
        }
        if (hit.layer.kind === 'insert' && hit.layer.instanceId && hit.layer.slotName) {
          emit(data, 'insertIntoSlot', hit.layer.instanceId, hit.layer.slotName, `${comp.name}\0${comp.file ?? ''}`);
        } else {
          emit(data, 'insertComponent', comp.name, hit.layer.sourceId ?? '', comp.file ?? '');
        }
        return next.stay();
      },
      ctxDuplicateClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        emit(data, hit?.layer.sourceId ? 'duplicateLayerNode' : '', hit?.layer.sourceId ?? '');
        return next.stay();
      },
      ctxRenameClicked(_st, _ev, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        if (hit) {
          data.renamingKey = `${hit.frame.id}:${hit.layer.id}`;
          data.renameDraft = hit.layer.name;
        }
      },
      ctxDeleteClicked(_st, _ev, next, data) {
        const hit = data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
        closeAllMenus(data);
        if (!hit) {
          emit(data, '');
          return next.stay();
        }
        if (hit.layer.sourceId && data.canDeleteLayerNode) {
          emit(data, 'deleteLayerNode', hit.layer.sourceId);
        } else {
          emit(data, 'deleteEntity', hit.layer.id);
        }
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const editingComp = resolveEditingComponent(data);
      const frames = buildFrames(data, editingComp);
      const useAst = Boolean(data.astLayers && data.astLayers.length > 0);
      const hasReal = data.canvases.length > 0;
      const defaultColSet = new Set(data.defaultCollapsedIds);
      const colSet = new Set(data.collapsedKeys);
      const expSet = new Set(data.expandedKeys);
      const colSecSet = new Set(data.collapsedSections);

      const isKeyCollapsed = (frameId: string, layerId: string): boolean => {
        const k = `${frameId}:${layerId}`;
        if (expSet.has(k)) return false;
        if (colSet.has(k)) return true;
        return defaultColSet.has(layerId);
      };

      const treeRows: LsTreeRowView[] = [];
      let selectedSig = '';

      for (const frame of frames) {
        const frameColKey = `frame:${frame.id}`;
        const frameCollapsed = colSet.has(frameColKey);
        if (frame.isRealCanvas && frames.length > 1) {
          treeRows.push({
            id: `frame::${frame.id}`,
            rowKind: { kind: 'frame' },
            frameId: frame.id,
            layerId: '',
            depth: 0,
            name: frame.title,
            titleText: frame.title,
            swatchColor: '#85aed1',
            badgeText: '',
            renameDraft: '',
            testId: `canvas-frame-${frame.id}`,
            layerIdAttr: '',
            frameIdAttr: frame.id,
            sourceIdAttr: '',
            layerKindAttr: 'scene',
            canDragAttr: 'false',
            ariaSelectedAttr: frame.selected ? 'true' : 'false',
            previewTestId: '',
            fillSlotTestId: '',
            fillSlotInstanceAttr: '',
            fillSlotNameAttr: '',
            toggleVisTestId: '',
            toggleLockTestId: '',
            lockTitle: '',
            deleteTestId: '',
            canRemoveTestId: `remove-canvas-${frame.id}`,
            selected: frame.selected,
            active: frame.selected,
            collapsed: frameCollapsed,
            canDuplicate: data.canDuplicateCanvas,
            canRemove: data.canRemoveCanvas && frames.length > 1,
            activeCanvas: frame.selected,
            emptySlot: false,
            dim: false,
            fallbackPreview: false,
            topGap: false,
            dropBefore: false,
            dropInside: false,
            lockable: false,
            lockedLayer: false,
            dropAfter: false,
            hasAnyNested: false,
            hasChildren: false,
            expanded: !frameCollapsed,
            isComponent: false,
            isSlot: false,
            kindScene: true,
            kindComponent: false,
            kindInstance: false,
            kindSlot: false,
            kindImage: false,
            kindText: false,
            kindState: false,
            kindColorDot: false,
            kindBox: false,
            hasScript: false,
            modified: false,
            hasBadge: false,
            canPreview: false,
            canFillSlot: false,
            toggleable: false,
            hiddenLayer: false,
            deletable: false,
            renaming: false,
          });
        }
        if (frame.isRealCanvas && frames.length > 1 && frameCollapsed) continue;

        const byId = new Map(frame.layers.map((l) => [l.id, l]));
        // Auto-expand ancestors of currently selected / revealed layer
        const autoExpanded = new Set<string>();
        const targetReveal = data.revealedLayerId
          ? frame.layers.find((l) => l.id === data.revealedLayerId || l.sourceId === data.revealedLayerId)
          : frame.layers.find((l) => l.selected);
        if (targetReveal) {
          selectedSig = `${frame.id}:${targetReveal.id}`;
          let cur = targetReveal.parentId ? byId.get(targetReveal.parentId) : undefined;
          let g = 0;
          while (cur && g < 64) {
            autoExpanded.add(cur.id);
            cur = cur.parentId ? byId.get(cur.parentId) : undefined;
            g += 1;
          }
        }

        const hasAnyNested = frame.layers.some((l) => l.hasChildren || (l.indent ?? 0) > 0);
        let visibleIdx = 0;

        for (const layer of frame.layers) {
          let ancestorCollapsed = false;
          let pId = layer.parentId;
          let g = 0;
          while (pId && g < 64) {
            if (!autoExpanded.has(pId) && isKeyCollapsed(frame.id, pId)) {
              ancestorCollapsed = true;
              break;
            }
            pId = byId.get(pId)?.parentId ?? null;
            g += 1;
          }
          if (ancestorCollapsed) continue;

          const rawDepth = typeof layer.indent === 'number' ? layer.indent : layer.parentId ? 1 : 0;
          const depth = Math.min(rawDepth, 7);
          const layerKey = `${frame.id}:${layer.id}`;
          const isRenaming = data.renamingKey === layerKey;
          const expanded = autoExpanded.has(layer.id) || !isKeyCollapsed(frame.id, layer.id);
          const isActiveScene =
            layer.kind === 'scene' &&
            typeof layer.sceneIndex === 'number' &&
            data.activeSceneIndex === layer.sceneIndex;
          const isEmptySlot =
            layer.kind === 'insert' &&
            (layer.slotState === 'empty' || (!layer.slotState && !layer.hasChildren));
          const isFallback = Boolean(layer.isFallbackPreview);
          const canDrag = Boolean(
            data.canMoveLayerNode &&
              layer.sourceId &&
              layer.kind !== 'insert' &&
              !isFallback &&
              !isRenaming,
          );
          const dropPos =
            data.dropFrameId === frame.id && data.dropTargetId === layer.id ? data.dropPosition : null;
          const showBadge = Boolean(
            !isActiveScene &&
              layer.badge &&
              layer.badge !== 'Active' &&
              !/^\d+\s+slots?$/i.test(layer.badge),
          );
          const canFillSlot = Boolean(
            layer.kind === 'insert' &&
              layer.instanceId &&
              layer.slotName &&
              data.canInsertIntoSlot &&
              data.availableComponents.length > 0,
          );

          const kindFlags = resolveLayerKindFlags(layer.kind, layer.color);
          const lockedSet = new Set(data.lockedLayerIds);
          const isLayerLocked =
            lockedSet.has(layer.id) || Boolean(layer.sourceId && lockedSet.has(layer.sourceId));
          const isLockable = Boolean(
            data.canLockLayer &&
              !isFallback &&
              !isEmptySlot &&
              layer.kind !== 'slot' &&
              layer.kind !== 'insert',
          );
          treeRows.push({
            id: `layer::${layerKey}`,
            rowKind: isRenaming ? { kind: 'renaming' } : { kind: 'layer' },
            frameId: frame.id,
            layerId: layer.id,
            depth,
            name: layer.name,
            titleText: isFallback
              ? `${layer.name} · Default slot content (read-only preview)`
              : isLayerLocked
                ? `${layer.name} · Locked against AI edits`
                : layer.name,
            swatchColor: kindFlags.swatchColor,
            badgeText: showBadge ? (layer.badge ?? '') : '',
            renameDraft: isRenaming ? data.renameDraft : '',
            testId: frame.isRealCanvas
              ? `canvas-layer-${frame.id}-${layer.id}`
              : useAst
                ? `ast-layer-${layer.id}`
                : '',
            layerIdAttr: layer.id,
            frameIdAttr: frame.id,
            sourceIdAttr: layer.sourceId ?? layer.id,
            layerKindAttr: layer.kind,
            canDragAttr: canDrag ? 'true' : 'false',
            ariaSelectedAttr: layer.selected ? 'true' : 'false',
            previewTestId: typeof layer.sceneIndex === 'number' ? `preview-canvas-${layer.sceneIndex}` : '',
            fillSlotTestId: `fill-slot-${layer.id}`,
            fillSlotInstanceAttr: layer.instanceId ?? '',
            fillSlotNameAttr: layer.slotName ?? '',
            toggleVisTestId: frame.isRealCanvas ? `toggle-layer-${frame.id}-${layer.id}` : '',
            toggleLockTestId: `lock-layer-${layer.id}`,
            lockTitle: isLayerLocked
              ? `Unlock ${layer.name} (currently protected from AI edits)`
              : `Lock ${layer.name} against AI edits`,
            deleteTestId: `delete-entity-${layer.id}`,
            canRemoveTestId: '',
            selected: Boolean(layer.selected),
            active: false,
            collapsed: false,
            canDuplicate: false,
            canRemove: false,
            activeCanvas: isActiveScene,
            emptySlot: isEmptySlot,
            dim: Boolean(layer.hidden),
            fallbackPreview: isFallback,
            topGap: depth === 0 && visibleIdx > 0,
            dropBefore: dropPos === 'before',
            dropInside: dropPos === 'inside',
            dropAfter: dropPos === 'after',
            hasAnyNested,
            hasChildren: Boolean(layer.hasChildren),
            expanded,
            isComponent: layer.kind === 'component' || layer.kind === 'instance',
            isSlot: layer.kind === 'slot' || layer.kind === 'insert',
            kindScene: kindFlags.kindScene,
            kindComponent: kindFlags.kindComponent,
            kindInstance: kindFlags.kindInstance,
            kindSlot: kindFlags.kindSlot,
            kindImage: kindFlags.kindImage,
            kindText: kindFlags.kindText,
            kindState: kindFlags.kindState,
            kindColorDot: kindFlags.kindColorDot,
            kindBox: kindFlags.kindBox,
            hasScript: Boolean(layer.hasScript),
            modified: Boolean(layer.modified),
            hasBadge: showBadge,
            canPreview: Boolean(layer.kind === 'scene' && typeof layer.sceneIndex === 'number' && data.canPreviewCanvas),
            canFillSlot,
            toggleable: Boolean(layer.toggleable),
            hiddenLayer: Boolean(layer.hidden),
            lockable: isLockable,
            lockedLayer: isLayerLocked,
            deletable: Boolean(layer.deletable),
            renaming: isRenaming,
          });
          visibleIdx += 1;
        }
      }

      const { activeSelected, slotParentId } = resolveDefaultParents(data);
      const hasAstAddMenu = Boolean(
        data.canCreateComponent ||
          data.canAddSlot ||
          data.canInsertElement ||
          (data.canInsertComponent && data.availableComponents.length > 0),
      );
      const showSimpleAddCanvas = !hasAstAddMenu && hasReal && data.canAddCanvas;

      const ctxHit =
        data.ctxFrameId && data.ctxLayerId ? findLayer(data, data.ctxFrameId, data.ctxLayerId) : null;
      const ctxLayer = ctxHit?.layer ?? null;
      const ctxCanInsertComps = Boolean(
        ctxLayer &&
          data.availableComponents.length > 0 &&
          canAcceptInsideDrop(ctxLayer.kind) &&
          (ctxLayer.kind === 'insert'
            ? Boolean(data.canInsertIntoSlot && ctxLayer.instanceId && ctxLayer.slotName)
            : data.canInsertComponent),
      );

      const nonStyleSections = data.sections
        .filter((s) => s.items.length > 0 && !/style/i.test(`${s.id} ${s.title}`))
        .map((sec) => ({
          id: sec.id,
          title: sec.title,
          testId: `left-section-${sec.id}`,
          listTestId: `left-section-list-${sec.id}`,
          collapsed: colSecSet.has(sec.id),
          items: sec.items.map((item, idx) => ({
            id: `${sec.id}::${item.id}`,
            sectionId: sec.id,
            itemId: item.id,
            indexLabel: String((item.index ?? idx) + 1),
            label: item.label,
            testId: `left-section-item-${sec.id}-${item.id}`,
            spawnTestId: `left-section-spawn-${sec.id}-${item.id}`,
            active: item.active,
            modified: Boolean(item.modified),
            canSpawn: sec.canSpawn,
          })),
        }));

      const activeEngine =
        data.engines.find((e) => e.id === data.activeEngineId) ?? data.engines[0] ?? null;

      return {
        panelWidth: data.width,
        projectTitle: data.projectTitle,
        focusedText: data.focusedEntityName ? `Isolated: ${data.focusedEntityName}` : '',
        drillTitle: editingComp?.name ?? '',
        drillDocText: editingComp?.docText ?? '',
        addCompDraft: data.addCompDraft,
        addSlotDraft: data.addSlotDraft,
        insertCompHeading:
          activeSelected?.kind === 'insert'
            ? `Fill ${activeSelected.slotName ?? 'slot'}`
            : 'Insert Component',
        activeEngineLabel: activeEngine?.label ?? 'Engine',
        footerPath: data.activePcPagePath
          ? data.activePcPagePath.replace(/^\/+/, '').replace(/^pc\//, '')
          : data.projectTitle,
        footerCount: data.pcPageCount > 0 ? `${data.pcPageCount} files` : '',
        slotFillHeading: data.slotFillName ? `Fill "${data.slotFillName}"` : 'Fill slot',
        menuX: data.menuX,
        menuY: data.menuY,
        ctxGoToMainLabel: ctxLayer?.componentRef
          ? `Go to Component (${ctxLayer.componentRef})`
          : 'Go to Component',
        ctxInsertHeading:
          ctxLayer?.kind === 'insert' ? `Fill ${ctxLayer.slotName ?? 'slot'}` : 'Insert Component',
        simpleAddCanvasTestId: showSimpleAddCanvas ? 'add-canvas-btn' : '',
        menuAddCanvasTestId: !showSimpleAddCanvas && hasReal && data.canAddCanvas ? 'add-canvas-btn' : '',
        selectedSig,
        filesTabActive: data.activeTab === 'files' && data.pcPageCount > 0,
        showHome: data.canBackHome,
        showQuickFind: data.canQuickFind,
        tabLayers: data.activeTab === 'layers',
        tabFiles: data.activeTab === 'files',
        hasFilesNav: data.pcPageCount > 0,
        hasFocusBanner: Boolean(data.focusedEntityName),
        showLayersHeader: hasAstAddMenu || showSimpleAddCanvas,
        hasAstAddMenu,
        showSimpleAddCanvas,
        addMenuOpen: data.addMenuMode !== 'closed',
        addModeMain: data.addMenuMode === 'main',
        addModeComponent: data.addMenuMode === 'component',
        addModeSlot: data.addMenuMode === 'slot',
        canCreateComp: data.canCreateComponent,
        canAddSlot: Boolean(data.canAddSlot && slotParentId),
        canInsertElement: data.canInsertElement,
        canAddCanvas: hasReal && data.canAddCanvas,
        hasAddInsertComps: Boolean(data.availableComponents.length > 0 && data.canInsertComponent),
        isDrilling: Boolean(editingComp),
        drillCanAddSlot: Boolean(editingComp && data.canAddSlot),
        hasDrillDocCard: Boolean(editingComp && (editingComp.docText || editingComp.usedIn?.length)),
        hasDrillDocText: Boolean(editingComp?.docText),
        hasDrillUsedIn: Boolean(editingComp?.usedIn?.length),
        hasEngines: data.engines.length > 1,
        engineMenuOpen: data.engineMenuOpen,
        hasFooterCount: data.pcPageCount > 0,
        slotFillOpen: Boolean(data.slotFillInstanceId && data.slotFillName && data.canInsertIntoSlot),
        contextMenuOpen: Boolean(ctxLayer),
        ctxCanCenter: Boolean(ctxLayer && data.canCenterInCanvas),
        ctxCanCreateComp: Boolean(
          ctxLayer?.sourceId &&
            data.canConvertToComponent &&
            (ctxLayer.kind === 'element' ||
              ctxLayer.kind === 'entity' ||
              ctxLayer.kind === 'instance' ||
              ctxLayer.kind === 'scene'),
        ),
        ctxCanConvertSlot: Boolean(
          ctxLayer?.sourceId &&
            ctxLayer.inComponent &&
            data.canConvertToSlot &&
            (ctxLayer.kind === 'element' || ctxLayer.kind === 'entity' || ctxLayer.kind === 'instance'),
        ),
        ctxCanAddSlot: Boolean(
          ctxLayer?.sourceId &&
            data.canAddSlot &&
            (ctxLayer.kind === 'component' || ctxLayer.kind === 'element' || ctxLayer.kind === 'entity'),
        ),
        ctxCanUnwrapSlot: Boolean(ctxLayer?.kind === 'slot' && ctxLayer.sourceId && data.canUnwrapSlot),
        ctxCanGoToMain: Boolean(
          ctxLayer &&
            (ctxLayer.kind === 'instance' || ctxLayer.kind === 'component') &&
            !ctxLayer.isExternal &&
            ctxLayer.componentSourceId &&
            ctxLayer.componentRef &&
            data.canGoToMainComponent,
        ),
        ctxCanDetach: Boolean(
          ctxLayer?.kind === 'instance' && !ctxLayer.isExternal && ctxLayer.sourceId && data.canDetachInstance,
        ),
        ctxHasInsertComps: ctxCanInsertComps,
        ctxCanDuplicate: Boolean(
          ctxLayer?.sourceId && ctxLayer.kind !== 'insert' && !ctxLayer.isFallbackPreview && data.canDuplicateLayerNode,
        ),
        ctxCanRename: Boolean(ctxLayer?.sourceId && ctxLayer.kind !== 'insert' && data.canRenameLayerNode),
        ctxCanDelete: Boolean(ctxLayer?.deletable),
        sections: data.activeTab === 'layers' ? nonStyleSections : [],
        addMenuComps:
          data.addMenuMode === 'main'
            ? data.availableComponents.slice(0, 8).map((c) => ({
                id: c.name,
                label: c.label,
                metaText: c.propCount > 0 ? `${c.propCount}p` : '',
                testId: `add-menu-insert-${c.name}`,
                hasMeta: c.propCount > 0,
                danger: false,
                file: c.file ?? '',
              }))
            : [],
        drillUsedIn:
          editingComp?.usedIn?.slice(0, 6).map((u, idx) => ({
            id: `${u.file}:${u.line}:${idx}`,
            label: `${u.inComponent || u.file}:${u.line}`,
            file: u.file,
          })) ?? [],
        treeRows: data.activeTab === 'layers' ? treeRows : [],
        engines: data.engineMenuOpen
          ? data.engines.map((e) => ({
              id: e.id,
              label: e.label,
              testId: `left-engine-option-${e.id}`,
              active: e.id === activeEngine?.id,
            }))
          : [],
        slotFillOptions:
          data.slotFillInstanceId && data.slotFillName
            ? data.availableComponents.slice(0, 10).map((c) => ({
                id: c.name,
                label: c.label,
                metaText: '',
                testId: '',
                hasMeta: false,
                danger: false,
                file: c.file ?? '',
              }))
            : [],
        ctxInsertComps: ctxCanInsertComps
          ? data.availableComponents.slice(0, 6).map((c) => ({
              id: c.name,
              label: c.label,
              metaText: '',
              testId: '',
              hasMeta: false,
              danger: false,
              file: c.file ?? '',
            }))
          : [],
      };
    },
  },
});
