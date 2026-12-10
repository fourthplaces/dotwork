import type { Recipe } from '@fourthplaces/machine';
import {
  boxArea,
  boxIntersectsPoint,
  getScaledPoint,
  normalizedBoxToStage,
} from '@dotwork/particle-host/protocol';
import type { Point } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { EditingScope } from './state.ts';
import {
  buildSelectionNodeRef,
  resolveMarqueeSelection,
  resolveSelectAllIds,
  type MarqueeEntityCandidate,
} from './marquee.ts';
import { isDomSurfaceProject, resolveTargetSelectionBox } from '../../session/peerSelection.ts';
import { resolvePcNodeByRuntimeId } from '../../session/pcLayerTree.ts';
import { readThreadAnchorTarget } from '../../session/roomAnchors.ts';
import type { PcLayerNode, PcLayerTree } from '../../session/types.ts';

function containsPcNode(node: PcLayerNode, targetId: string): boolean {
  if (node.virtId === targetId || (node.sourceId && node.sourceId === targetId)) return true;
  return (node.children ?? []).some((ch) => containsPcNode(ch, targetId));
}

function isTargetInsideComponentScope(
  pcTree: PcLayerTree | null,
  scope: EditingScope,
  targetId: string,
): boolean {
  if (
    targetId === scope.componentVirtId ||
    targetId === scope.componentSourceId ||
    targetId === scope.instanceVirtId ||
    (scope.liveInstanceEntityId && targetId === scope.liveInstanceEntityId)
  ) {
    return true;
  }
  if (!pcTree) return true;
  const compNode = pcTree.nodes.find(
    (n) =>
      n.kind === 'component' &&
      ((scope.componentVirtId && n.virtId === scope.componentVirtId) ||
        (scope.componentSourceId && n.sourceId === scope.componentSourceId) ||
        (scope.componentName && n.label === scope.componentName)),
  );
  if (!compNode) return false;
  return containsPcNode(compNode, targetId);
}

function hitTestEntity(state: DotworkState, screenPoint: Point): { id: string; name: string } | null {
  const pid = state.workspace.openProjectId;
  const hidden = new Set(pid ? state.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
  const stagePoint = getScaledPoint(screenPoint, state.canvas.transform);

  const activeFrame =
    state.canvas.frames.length > 0
      ? state.canvas.frames.find((f) => f.id === state.canvas.activeFrameId) ?? state.canvas.frames[0]
      : null;

  const hits: Array<{ id: string; name: string; area: number; isBackdrop: boolean }> = [];
  for (const ent of state.stage.entities) {
    if (hidden.has(ent.id)) continue;
    const normRect = state.stage.rects[ent.id] ?? ent.normRect;
    if (!normRect) continue;
    const stageBox = activeFrame
      ? {
          x: activeFrame.x + normRect.x * activeFrame.width,
          y: activeFrame.y + normRect.y * activeFrame.height,
          width: normRect.width * activeFrame.width,
          height: normRect.height * activeFrame.height,
        }
      : normalizedBoxToStage(normRect, state.canvas.size);
    if (boxIntersectsPoint(stageBox, stagePoint)) {
      const normArea = Math.max(0, normRect.width) * Math.max(0, normRect.height);
      const isAmbientField =
        ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05);
      hits.push({
        id: ent.id,
        name: ent.name,
        area: boxArea(stageBox),
        isBackdrop: isAmbientField,
      });
    }
  }

  if (hits.length === 0) return null;

  // Prefer foreground entities over full-bleed backdrops; among ties pick smallest bounding area.
  hits.sort((a, b) => {
    if (a.isBackdrop !== b.isBackdrop) return a.isBackdrop ? 1 : -1;
    return a.area - b.area;
  });

  // Clicking bare backdrop should clear selection unless no foreground entity exists.
  const best = hits[0];
  if (best.isBackdrop) return null;
  return { id: best.id, name: best.name };
}

function setSingleSelection(
  sel: DotworkState['selection'],
  id: string | null,
  ref: DotworkState['selection']['selectedRef'] = null,
): void {
  sel.entityId = id;
  sel.entityIds = id ? [id] : [];
  sel.selectedRef = id ? ref : null;
}

function canonicalMatchIndex(
  ids: readonly string[],
  targetId: string,
  pcTree: PcLayerTree | null,
  sceneIndex: number,
): number {
  const exact = ids.indexOf(targetId);
  if (exact >= 0) return exact;
  if (!pcTree) return -1;
  const targetNode = resolvePcNodeByRuntimeId(pcTree, targetId, sceneIndex);
  if (!targetNode) return -1;
  return ids.findIndex((existing) => {
    if (existing === targetNode.virtId || (targetNode.sourceId && existing === targetNode.sourceId)) {
      return true;
    }
    const existingNode = resolvePcNodeByRuntimeId(pcTree, existing, sceneIndex);
    return Boolean(existingNode && existingNode.virtId === targetNode.virtId);
  });
}

function toggleSelectionId(
  sel: DotworkState['selection'],
  nextId: string | null,
  nextRef: DotworkState['selection']['selectedRef'],
  pcTree: PcLayerTree | null,
  sceneIndex: number,
): void {
  // Shift-clicking bare background preserves the active multi-selection (never wipes on a 2px slip!).
  if (!nextId) return;
  const curIds = sel.entityIds.length > 0 ? [...sel.entityIds] : sel.entityId ? [sel.entityId] : [];
  const existingIdx = canonicalMatchIndex(curIds, nextId, pcTree, sceneIndex);
  if (existingIdx >= 0) {
    curIds.splice(existingIdx, 1);
    sel.entityIds = curIds;
    sel.entityId = curIds[0] ?? null;
    if (existingIdx === 0 || curIds.length === 0) {
      sel.selectedRef = null;
    }
  } else {
    curIds.push(nextId);
    sel.entityIds = curIds;
    sel.entityId = curIds[0] ?? null;
    if (curIds.length === 1) {
      sel.selectedRef = nextRef;
    }
  }
}

function unwindOneScopeLayer(sel: DotworkState['selection']): void {
  const top = sel.scopeStack[sel.scopeStack.length - 1];
  if (sel.draftPin) {
    sel.draftPin = null;
  } else if (sel.pinId) {
    sel.pinId = null;
  } else if (top?.kind === 'component' && top.viewMode === 'isolated') {
    top.viewMode = 'context';
    sel.focusedEntityId = null;
  } else if (sel.focusedEntityId) {
    sel.focusedEntityId = null;
  } else if (sel.entityIds.length > 1) {
    // Esc from multi-selection clears cleanly back to empty selection in one press.
    setSingleSelection(sel, null);
  } else if (top?.kind === 'component') {
    if (sel.entityId && top.componentVirtId && sel.entityId !== top.componentVirtId) {
      setSingleSelection(sel, top.componentVirtId);
    } else {
      const popped = sel.scopeStack.pop();
      setSingleSelection(sel, popped?.returnEntityId ?? popped?.liveInstanceEntityId ?? null);
    }
  } else if (sel.entityId) {
    setSingleSelection(sel, null);
  } else if (sel.scopeStack.length > 1) {
    const popped = sel.scopeStack.pop();
    setSingleSelection(sel, popped?.instanceVirtId ?? null);
  }
}

function applyTargetSelection(
  draft: DotworkState,
  nextId: string | null,
  nextRef: DotworkState['selection']['selectedRef'],
  mode: 'replace' | 'toggle' = 'replace',
): void {
  const sel = draft.selection;
  const top = sel.scopeStack[sel.scopeStack.length - 1];
  if (mode === 'toggle') {
    if (!nextId) return;
    if (
      top?.kind === 'component' &&
      !isTargetInsideComponentScope(draft.session.pcTree, top, nextId)
    ) {
      // Same-scope invariant: toggling an item outside an active Component Workshop exits
      // workshop cleanly and starts fresh rather than mixing inside + outside workshop IDs.
      sel.scopeStack.pop();
      sel.focusedEntityId = null;
      setSingleSelection(sel, nextId, nextRef);
    } else {
      toggleSelectionId(sel, nextId, nextRef, draft.session.pcTree, draft.stage.sceneIndex);
    }
  } else {
    if (
      top?.kind === 'component' &&
      (!nextId || !isTargetInsideComponentScope(draft.session.pcTree, top, nextId))
    ) {
      sel.scopeStack.pop();
      sel.focusedEntityId = null;
    }
    setSingleSelection(sel, nextId, nextRef);
  }
  if (sel.focusedEntityId && sel.focusedEntityId !== sel.entityId) {
    const curTop = sel.scopeStack[sel.scopeStack.length - 1];
    if (!(curTop?.kind === 'component' && curTop.viewMode === 'isolated')) {
      sel.focusedEntityId = null;
    }
  }
  sel.pinId = null;
  sel.draftPin = null;
}

function buildFlatMarqueeEntities(draft: DotworkState): MarqueeEntityCandidate[] {
  if (draft.stage.entities.length === 0) return [];
  const pid = draft.workspace.openProjectId;
  const hidden = new Set(pid ? draft.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
  const out: MarqueeEntityCandidate[] = [];
  for (const ent of draft.stage.entities) {
    if (hidden.has(ent.id)) continue;
    const normRect = draft.stage.rects[ent.id] ?? ent.normRect;
    if (!normRect) continue;
    const normArea = Math.max(0, normRect.width) * Math.max(0, normRect.height);
    const isBackdrop = Boolean(
      ent.isBackdrop || (normArea > 0.68 && typeof ent.depth === 'number' && ent.depth > 0.05),
    );
    out.push({
      id: ent.id,
      box: normalizedBoxToStage(normRect, draft.canvas.size),
      isBackdrop,
    });
  }
  return out;
}

function resolveTargetIdForSelection(draft: DotworkState): string {
  const topScope = draft.selection.scopeStack[draft.selection.scopeStack.length - 1];
  const openProj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
  return draft.session.pcTree?.target ?? openProj?.targetId ?? topScope?.targetId ?? 'html';
}

function sameStringArray(a: readonly string[], b: readonly string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function applyBatchSelection(
  draft: DotworkState,
  hitIds: readonly string[],
  opts: {
    additive: boolean;
    baseIds?: readonly string[];
    resolvedRefsById?: ReadonlyMap<string, DotworkState['selection']['selectedRef']>;
  },
): void {
  const sel = draft.selection;
  const pcTree = draft.session.pcTree;
  const sceneIndex = draft.stage.sceneIndex;
  const top = sel.scopeStack[sel.scopeStack.length - 1];
  const baseIds = opts.additive
    ? opts.baseIds !== undefined
      ? [...opts.baseIds]
      : sel.entityIds.length > 0
        ? [...sel.entityIds]
        : sel.entityId
          ? [sel.entityId]
          : []
    : [];
  const merged: string[] = [...baseIds];
  for (const rawId of hitIds) {
    if (!rawId) continue;
    if (canonicalMatchIndex(merged, rawId, pcTree, sceneIndex) < 0) {
      merged.push(rawId);
    }
  }

  let nextRef: DotworkState['selection']['selectedRef'] = null;
  if (merged.length === 1) {
    const singleId = merged[0]!;
    const engineRef = opts.resolvedRefsById?.get(singleId) ?? null;
    if (engineRef) {
      nextRef = engineRef;
    } else {
      const pcNode = resolvePcNodeByRuntimeId(pcTree, singleId, sceneIndex);
      const rectMeta = draft.stage.nodeRects[singleId];
      nextRef = buildSelectionNodeRef({
        id: singleId,
        pcNode,
        rectMeta,
        targetId: resolveTargetIdForSelection(draft),
      });
    }
  }

  const unchanged =
    sameStringArray(sel.entityIds, merged) &&
    sel.entityId === (merged[0] ?? null) &&
    (sel.selectedRef?.runtimeId ?? null) === (nextRef?.runtimeId ?? null) &&
    sel.pinId === null &&
    sel.draftPin === null;
  if (unchanged) return;

  if (
    top?.kind === 'component' &&
    !opts.additive &&
    merged.length > 0 &&
    merged.every((id) => !isTargetInsideComponentScope(pcTree, top, id))
  ) {
    sel.scopeStack.pop();
    sel.focusedEntityId = null;
  }
  sel.entityIds = merged;
  sel.entityId = merged[0] ?? null;
  sel.selectedRef = nextRef;
  sel.pinId = null;
  sel.draftPin = null;
}

function resolveMarqueeEventHits(
  draft: DotworkState,
  event: {
    start: Point;
    current: Point;
    deep: boolean;
    resolvedHits?: ReadonlyArray<{ id: string; ref?: DotworkState['selection']['selectedRef'] }>;
  },
): {
  hitIds: string[];
  resolvedRefsById?: Map<string, DotworkState['selection']['selectedRef']>;
} {
  if (event.resolvedHits !== undefined) {
    const hitIds: string[] = [];
    const resolvedRefsById = new Map<string, DotworkState['selection']['selectedRef']>();
    for (const h of event.resolvedHits) {
      if (!h.id) continue;
      hitIds.push(h.id);
      if (h.ref) resolvedRefsById.set(h.id, h.ref);
    }
    return { hitIds, resolvedRefsById };
  }
  return {
    hitIds: resolveMarqueeSelection({
      start: event.start,
      current: event.current,
      pcTree: draft.session.pcTree,
      nodeRects: draft.stage.nodeRects,
      rects: draft.stage.rects,
      entities: draft.session.pcTree ? undefined : buildFlatMarqueeEntities(draft),
      scopeStack: draft.selection.scopeStack,
      deep: event.deep,
    }),
  };
}

export const selectionReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const sel = draft.selection;
  switch (event.type) {
    case 'ui/projectOpened':
    case 'ui/homePressed':
    case 'ui/variationPicked':
    case 'ui/newProjectSubmitted': {
      setSingleSelection(sel, null);
      sel.marqueeOrigin = null;
      sel.scopeStack = [];
      sel.focusedEntityId = null;
      sel.hoveredEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/scopePushed': {
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (
        !top ||
        top.instanceVirtId !== event.scope.instanceVirtId ||
        top.sourceFile !== event.scope.sourceFile
      ) {
        const scopeToPush: EditingScope = {
          kind: event.scope.kind ?? (event.scope.artifactKey ? 'mount' : 'document'),
          ...event.scope,
        };
        // Snapshot call-site args from the currently inspected mount node so override badges survive entityId=null
        if (
          scopeToPush.kind === 'mount' &&
          !scopeToPush.callSiteArgs &&
          draft.stage.pcInspectedNode?.args &&
          Object.keys(draft.stage.pcInspectedNode.args).length > 0
        ) {
          scopeToPush.callSiteArgs = { ...draft.stage.pcInspectedNode.args };
        }
        sel.scopeStack.push(scopeToPush);
      }
      setSingleSelection(sel, null);
      sel.focusedEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/componentScopeEntered': {
      if (sel.scopeStack.length === 0 && event.root) {
        sel.scopeStack.push({ kind: 'document', ...event.root });
      }
      const nextScope: EditingScope = {
        ...event.scope,
        kind: 'component',
        viewMode: event.scope.viewMode ?? 'context',
        activeVariants: event.scope.activeVariants ? [...event.scope.activeVariants] : [],
      };
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (top && top.kind === 'component') {
        // Switching directly between components replaces the top component workshop frame cleanly
        sel.scopeStack[sel.scopeStack.length - 1] = nextScope;
      } else {
        sel.scopeStack.push(nextScope);
      }
      setSingleSelection(sel, nextScope.componentVirtId ?? nextScope.instanceVirtId ?? null);
      sel.focusedEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/componentScopeViewModeChanged': {
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (!top || top.kind !== 'component') return;
      top.viewMode = event.viewMode;
      if (event.viewMode === 'isolated' && top.liveInstanceEntityId) {
        sel.focusedEntityId = top.liveInstanceEntityId;
      } else {
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/componentVariantToggled': {
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (!top || top.kind !== 'component') return;
      const name = event.name.trim();
      if (!name) return;
      const cur = [...(top.activeVariants ?? [])];
      if (event.exclusiveGroupStates && event.exclusiveGroupStates.length > 0) {
        const groupSet = new Set(event.exclusiveGroupStates);
        const filtered = cur.filter((v) => !groupSet.has(v));
        const wasActive = cur.includes(name);
        if (!wasActive || event.exclusiveGroupStates[0] !== name) {
          filtered.push(name);
        }
        top.activeVariants = filtered;
        return;
      }
      if (event.stack) {
        const idx = cur.indexOf(name);
        if (idx >= 0) cur.splice(idx, 1);
        else cur.push(name);
        top.activeVariants = cur;
        return;
      }
      // Single-click boolean flag: focus solely on this variant (clicking the sole active flag returns to Base)
      if (cur.length === 1 && cur[0] === name) {
        top.activeVariants = [];
      } else {
        top.activeVariants = [name];
      }
      return;
    }
    case 'ui/componentVariantsReset': {
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (!top || top.kind !== 'component') return;
      top.activeVariants = [];
      return;
    }
    case 'ui/scopePopped': {
      if (sel.scopeStack.length > 1) {
        const popped = sel.scopeStack.pop();
        if (popped?.kind === 'component') {
          setSingleSelection(sel, popped.returnEntityId ?? popped.liveInstanceEntityId ?? null);
        } else {
          setSingleSelection(sel, popped?.instanceVirtId ?? null);
        }
        sel.focusedEntityId = null;
      } else if (sel.scopeStack.length === 1 && sel.scopeStack[0]?.kind === 'component') {
        const popped = sel.scopeStack.pop();
        setSingleSelection(sel, popped?.returnEntityId ?? popped?.liveInstanceEntityId ?? null);
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/scopeReset': {
      sel.scopeStack = event.root ? [{ kind: 'document', ...event.root }] : [];
      return;
    }
    case 'session/activePcPathChanged': {
      sel.scopeStack = [];
      setSingleSelection(sel, null);
      sel.focusedEntityId = null;
      return;
    }
    case 'ui/scopeRemapped': {
      const validSet = event.validVirtIds ? new Set(event.validVirtIds) : null;
      for (let i = 0; i < sel.scopeStack.length; i++) {
        const sc = sel.scopeStack[i]!;
        if (sc.componentVirtId && event.idRemap[sc.componentVirtId]) {
          sc.componentVirtId = event.idRemap[sc.componentVirtId];
        }
        if (!sc.instanceVirtId) continue;
        const mapped = event.idRemap[sc.instanceVirtId];
        if (mapped) {
          sc.instanceVirtId = mapped;
        }
        // Auto-pop cleanly if the mounted instance or component was deleted while drilled in!
        if (
          validSet &&
          !validSet.has(sc.instanceVirtId) &&
          (!sc.componentVirtId || !validSet.has(sc.componentVirtId))
        ) {
          sel.scopeStack.splice(i);
          setSingleSelection(sel, null);
          sel.focusedEntityId = null;
          break;
        }
      }
      const remapScopedId = (id: string | null | undefined): string | null => {
        if (!id) return null;
        if (event.idRemap[id]) return event.idRemap[id]!;
        const scopeIdx = id.indexOf('::');
        const prefix = scopeIdx >= 0 ? id.slice(0, scopeIdx + 2) : '';
        const rest = scopeIdx >= 0 ? id.slice(scopeIdx + 2) : id;
        const suffixMatch = rest.match(/(@\d+)$/);
        const suffix = suffixMatch ? suffixMatch[1]! : '';
        const base = suffix ? rest.slice(0, -suffix.length) : rest;
        const mappedBase = event.idRemap[base];
        return mappedBase ? `${prefix}${mappedBase}${suffix}` : null;
      };
      const prevIds = sel.entityIds.length > 0 ? sel.entityIds : sel.entityId ? [sel.entityId] : [];
      if (prevIds.length > 0) {
        const nextIds: string[] = [];
        for (const rawId of prevIds) {
          const mapped = remapScopedId(rawId) ?? rawId;
          if (validSet && !validSet.has(mapped)) continue;
          if (!nextIds.includes(mapped)) nextIds.push(mapped);
        }
        sel.entityIds = nextIds;
        sel.entityId = nextIds[0] ?? null;
        if (!sel.entityId) sel.selectedRef = null;
      }
      const remappedFocused = remapScopedId(sel.focusedEntityId);
      if (remappedFocused) {
        sel.focusedEntityId = remappedFocused;
      }
      if (sel.selectedRef) {
        const nextRuntimeId = remapScopedId(sel.selectedRef.runtimeId) ?? sel.selectedRef.runtimeId;
        const nextVirtId = sel.selectedRef.virtId
          ? (remapScopedId(sel.selectedRef.virtId) ?? sel.selectedRef.virtId)
          : undefined;
        const nextSourceId = sel.selectedRef.sourceId
          ? (remapScopedId(sel.selectedRef.sourceId) ?? sel.selectedRef.sourceId)
          : undefined;
        if (
          nextRuntimeId !== sel.selectedRef.runtimeId ||
          nextVirtId !== sel.selectedRef.virtId ||
          nextSourceId !== sel.selectedRef.sourceId
        ) {
          sel.selectedRef = {
            ...sel.selectedRef,
            runtimeId: nextRuntimeId,
            ...(nextVirtId !== undefined ? { virtId: nextVirtId } : {}),
            ...(nextSourceId !== undefined ? { sourceId: nextSourceId } : {}),
          };
        }
      }
      return;
    }
    case 'ui/entityHovered': {
      // Hover NEVER touches selection.entityId!
      sel.hoveredEntityId = event.entityId;
      return;
    }
    case 'ui/entitySelected': {
      const resolvedId = event.entityId ?? (event.ref ? (event.ref.virtId ?? event.ref.runtimeId) : null);
      applyTargetSelection(draft, resolvedId, event.ref ?? null, event.mode ?? 'replace');
      return;
    }
    case 'ui/marqueeStarted': {
      const baseIds =
        sel.entityIds.length > 0 ? [...sel.entityIds] : sel.entityId ? [sel.entityId] : [];
      sel.marqueeOrigin = {
        entityIds: baseIds,
        selectedRef: sel.selectedRef,
      };
      const { hitIds, resolvedRefsById } = resolveMarqueeEventHits(draft, event);
      applyBatchSelection(draft, hitIds, {
        additive: event.additive,
        baseIds,
        resolvedRefsById,
      });
      return;
    }
    case 'ui/marqueeUpdated': {
      const baseIds = sel.marqueeOrigin?.entityIds ?? [];
      const { hitIds, resolvedRefsById } = resolveMarqueeEventHits(draft, event);
      applyBatchSelection(draft, hitIds, {
        additive: event.additive,
        baseIds,
        resolvedRefsById,
      });
      return;
    }
    case 'ui/marqueeCommitted': {
      const baseIds = sel.marqueeOrigin?.entityIds ?? [];
      sel.marqueeOrigin = null;
      const { hitIds, resolvedRefsById } = resolveMarqueeEventHits(draft, event);
      applyBatchSelection(draft, hitIds, {
        additive: event.additive,
        baseIds,
        resolvedRefsById,
      });
      return;
    }
    case 'ui/marqueeCancelled': {
      const origin = sel.marqueeOrigin;
      sel.marqueeOrigin = null;
      if (!origin) return;
      sel.entityIds = [...origin.entityIds];
      sel.entityId = origin.entityIds[0] ?? null;
      sel.selectedRef = origin.entityIds.length === 1 ? origin.selectedRef : null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/selectAllRequested': {
      sel.marqueeOrigin = null;
      const currentIds =
        sel.entityIds.length > 0 ? sel.entityIds : sel.entityId ? [sel.entityId] : [];
      const pid = draft.workspace.openProjectId;
      const hidden = new Set(pid ? draft.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
      const ids = resolveSelectAllIds({
        pcTree: draft.session.pcTree,
        selectedEntityIds: currentIds,
        scopeStack: sel.scopeStack,
        entities: draft.session.pcTree
          ? undefined
          : draft.stage.entities.map((e) => ({
              id: e.id,
              hidden: hidden.has(e.id),
              isBackdrop: e.isBackdrop,
            })),
      });
      if (ids.length === 0) return;
      applyBatchSelection(draft, ids, { additive: false });
      return;
    }
    case 'ui/entitySelectionRemoved': {
      const curIds = sel.entityIds.length > 0 ? [...sel.entityIds] : sel.entityId ? [sel.entityId] : [];
      const idx = canonicalMatchIndex(curIds, event.entityId, draft.session.pcTree, draft.stage.sceneIndex);
      if (idx >= 0) {
        curIds.splice(idx, 1);
        sel.entityIds = curIds;
        sel.entityId = curIds[0] ?? null;
        if (idx === 0 || curIds.length === 0) {
          sel.selectedRef = null;
        }
      }
      return;
    }
    case 'ui/canvasSelected': {
      // Selecting a canvas exits any component workshop scope and deselects individual child layers
      while (sel.scopeStack.length > 0 && sel.scopeStack[sel.scopeStack.length - 1]?.kind === 'component') {
        sel.scopeStack.pop();
      }
      setSingleSelection(sel, null);
      sel.focusedEntityId = null;
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/entityFocusToggled': {
      const next = sel.focusedEntityId === event.entityId ? null : event.entityId;
      sel.focusedEntityId = next;
      if (next && !event.preserveSelection) setSingleSelection(sel, next);
      sel.pinId = null;
      sel.draftPin = null;
      return;
    }
    case 'ui/entityFocusExited': {
      sel.focusedEntityId = null;
      return;
    }
    case 'ui/entityIsolateStarted': {
      if (sel.entityId) {
        sel.focusedEntityId = sel.entityId;
      }
      return;
    }
    case 'ui/entityIsolateEnded': {
      sel.focusedEntityId = null;
      return;
    }
    case 'ui/entityDeleted': {
      const curIds = sel.entityIds.length > 0 ? [...sel.entityIds] : sel.entityId ? [sel.entityId] : [];
      const idx = curIds.indexOf(event.entityId);
      if (idx >= 0) {
        curIds.splice(idx, 1);
        sel.entityIds = curIds;
        sel.entityId = curIds[0] ?? null;
        if (idx === 0 || curIds.length === 0) {
          sel.selectedRef = null;
        }
      } else if (sel.entityId === event.entityId) {
        setSingleSelection(sel, null);
      }
      if (sel.focusedEntityId === event.entityId) sel.focusedEntityId = null;
      if (sel.hoveredEntityId === event.entityId) sel.hoveredEntityId = null;
      const scopeIdx = sel.scopeStack.findIndex((s) => s.instanceVirtId === event.entityId);
      if (scopeIdx > 0) {
        sel.scopeStack.splice(scopeIdx);
      }
      return;
    }
    case 'ui/pinSelected': {
      sel.pinId = event.pinId;
      sel.draftPin = null;
      if (event.pinId) {
        const pin = draft.notes.items.find((n) => n.id === event.pinId);
        const targetId = pin?.entityId ?? readThreadAnchorTarget(pin?.anchor)?.entityId ?? null;
        if (targetId) {
          setSingleSelection(sel, targetId);
        }
      }
      return;
    }
    case 'ui/commentModeToggled': {
      // Exiting comment mode explicitly also clears any uncommitted draft pin.
      if (draft.canvas.placingComment) {
        sel.draftPin = null;
      }
      return;
    }
    case 'ui/previewToggled': {
      sel.draftPin = null;
      return;
    }
    case 'ui/draftPinDismissed': {
      sel.draftPin = null;
      return;
    }
    case 'ui/pinSubmitted': {
      sel.draftPin = null;
      return;
    }
    case 'ui/canvasClicked': {
      const activeTransform = draft.workspace.previewMode
        ? { x: 0, y: 0, z: 1 }
        : draft.canvas.transform;
      const stagePoint = getScaledPoint(event.point, activeTransform);
      const nx = Math.max(0.03, Math.min(0.97, stagePoint.x / Math.max(1, draft.canvas.size.width)));
      const ny = Math.max(0.08, Math.min(0.92, stagePoint.y / Math.max(1, draft.canvas.size.height)));
      const hit = hitTestEntity(draft, event.point);

      if (draft.canvas.placingComment) {
        const hitTarget = event.hitTarget ?? null;
        const selectedVirtualLayer =
          sel.entityId && draft.stage.runtimeLayers.some((l) => l.id === sel.entityId)
            ? sel.entityId
            : null;
        const entityId =
          hitTarget?.ref?.virtId ??
          hitTarget?.ref?.runtimeId ??
          hitTarget?.entityId ??
          hit?.id ??
          (event.hitTarget === undefined ? selectedVirtualLayer : null);
        const pcNode = entityId
          ? resolvePcNodeByRuntimeId(draft.session.pcTree, entityId, draft.stage.sceneIndex)
          : null;
        const entityName = entityId
          ? hitTarget?.label ??
            draft.stage.entities.find((e) => e.id === entityId)?.name ??
            draft.stage.runtimeLayers.find((l) => l.id === entityId)?.name ??
            pcNode?.label ??
            entityId
          : null;
        const sourceId = hitTarget?.ref?.sourceId ?? pcNode?.sourceId ?? null;
        const sourceFile = hitTarget?.ref?.sourceFile ?? pcNode?.sourceFile ?? null;
        const targetBox =
          hitTarget?.box ?? (entityId ? draft.stage.rects[entityId] ?? null : null);
        sel.draftPin = {
          x: nx,
          y: ny,
          worldX: stagePoint.x,
          worldY: stagePoint.y,
          entityId,
          entityName,
          sourceId,
          sourceFile,
          targetRef: hitTarget?.ref ?? null,
          targetBox,
        };
        // Immediately select the clicked element so it stays highlighted on stage while composing
        // and StudioFocus / AI observe reflect the exact element the comment is attached to.
        setSingleSelection(sel, entityId, hitTarget?.ref ?? null);
        sel.hoveredEntityId = null;
        sel.pinId = null;
        return;
      }

      if (sel.draftPin) {
        sel.draftPin = null;
        return;
      }
      if (sel.pinId) {
        sel.pinId = null;
        return;
      }
      const top = sel.scopeStack[sel.scopeStack.length - 1];
      if (hit) {
        if (event.shiftKey) {
          if (top?.kind === 'component' && !(top.liveInstanceEntityId && hit.id === top.liveInstanceEntityId)) {
            sel.scopeStack.pop();
            sel.focusedEntityId = null;
            setSingleSelection(sel, hit.id);
          } else {
            toggleSelectionId(sel, hit.id, null, draft.session.pcTree, draft.stage.sceneIndex);
          }
          if (sel.focusedEntityId && sel.focusedEntityId !== sel.entityId) {
            sel.focusedEntityId = null;
          }
          return;
        }
        if (top?.kind === 'component') {
          if (top.liveInstanceEntityId && hit.id === top.liveInstanceEntityId) {
            // Clicking the active component's live instance keeps the Component Workshop focused
            setSingleSelection(sel, top.componentVirtId ?? sel.entityId);
            return;
          }
          sel.scopeStack.pop();
          sel.focusedEntityId = null;
        }
        setSingleSelection(sel, hit.id);
        if (sel.focusedEntityId && sel.focusedEntityId !== hit.id) {
          sel.focusedEntityId = null;
        }
        return;
      }
      // Shift-clicking empty background preserves multi-selection cleanly!
      if (event.shiftKey) return;
      // Clicking empty space always exits Component Workshop, deselects the active layer & exits isolation
      if (top?.kind === 'component') {
        sel.scopeStack.pop();
      }
      setSingleSelection(sel, null);
      sel.focusedEntityId = null;
      return;
    }
    case 'canvas/targetFocused': {
      if (event.select === false) return;
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const resolved = resolveTargetSelectionBox({
        rawTarget: event.targetId,
        rects: draft.stage.rects,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine: isDomSurfaceProject(proj),
        stageSize: draft.canvas.size,
      });
      if (resolved?.entityId) {
        const top = sel.scopeStack[sel.scopeStack.length - 1];
        if (
          top?.kind === 'component' &&
          !isTargetInsideComponentScope(draft.session.pcTree, top, resolved.entityId)
        ) {
          sel.scopeStack.pop();
        }
        setSingleSelection(sel, resolved.entityId);
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/scopeBackPressed': {
      unwindOneScopeLayer(sel);
      return;
    }
    case 'ui/escapePressed': {
      if (
        draft.modals.doodle ||
        draft.modals.newProject ||
        draft.workspace.previewMode ||
        draft.canvas.placingComment ||
        draft.workspace.designPopover ||
        draft.session.doodleMode !== 'off' ||
        draft.stage.selectedTimelineItem !== null ||
        draft.stage.activeDockLens !== null
      ) {
        return;
      }
      unwindOneScopeLayer(sel);
      return;
    }
  }
};
