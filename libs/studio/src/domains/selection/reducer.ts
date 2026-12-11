import type { Stamped } from '@fourthplaces/machine';
import {
  boxArea,
  boxIntersectsPoint,
  getScaledPoint,
  normalizedBoxToStage,
} from '@dotwork/particle-host/protocol';
import type { NodeRef, Point } from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import {
  buildEscapeContext,
  decideEscapeCore,
  transitionSelectionCore,
  type CoreMarqueeHit,
  type CoreSelectionContext,
  type CoreSelectionEvent,
  type EscapeDecision,
} from '../../app/designerCore.ts';
import type { EditingScope, SelectionState } from './state.ts';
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

function collectPcSubtreeIds(node: PcLayerNode, out: string[]): void {
  out.push(node.virtId);
  if (node.sourceId && node.sourceId !== node.virtId) {
    out.push(node.sourceId);
  }
  for (const ch of node.children ?? []) {
    collectPcSubtreeIds(ch, out);
  }
}

function collectComponentScopeMembers(
  pcTree: PcLayerTree | null,
  scope: EditingScope | undefined,
): string[] | null {
  if (!scope || scope.kind !== 'component' || !pcTree) return null;
  const compNode = pcTree.nodes.find(
    (n) =>
      n.kind === 'component' &&
      ((scope.componentVirtId && n.virtId === scope.componentVirtId) ||
        (scope.componentSourceId && n.sourceId === scope.componentSourceId) ||
        (scope.componentName && n.label === scope.componentName)),
  );
  if (!compNode) return [];
  const members: string[] = [];
  collectPcSubtreeIds(compNode, members);
  return members;
}

function buildCanonicalAliases(
  state: DotworkState,
  extraIds: readonly (string | null | undefined)[],
): Record<string, string> | undefined {
  const pcTree = state.session.pcTree;
  if (!pcTree) return undefined;
  const sceneIndex = state.stage.sceneIndex;
  const aliases: Record<string, string> = {};
  let hasAny = false;
  const sel = state.selection;
  const allIds: (string | null | undefined)[] = [
    ...sel.entityIds,
    sel.entityId,
    ...(sel.marqueeOrigin?.entityIds ?? []),
    ...extraIds,
  ];
  for (const id of allIds) {
    if (!id || id in aliases) continue;
    const node = resolvePcNodeByRuntimeId(pcTree, id, sceneIndex);
    if (!node) continue;
    if (node.virtId && node.virtId !== id) {
      aliases[id] = node.virtId;
      hasAny = true;
    }
    if (node.sourceId && node.sourceId !== node.virtId && !(node.sourceId in aliases)) {
      aliases[node.sourceId] = node.virtId;
      hasAny = true;
    }
  }
  return hasAny ? aliases : undefined;
}

function collectValidEntityIds(state: DotworkState): string[] | null {
  const pcTree = state.session.pcTree;
  if (pcTree && pcTree.nodes.length > 0) {
    const ids: string[] = [];
    for (const root of pcTree.nodes) {
      collectPcSubtreeIds(root, ids);
    }
    for (const rl of state.stage.runtimeLayers) {
      ids.push(rl.id);
    }
    return ids;
  }
  if (state.stage.entities.length > 0 || state.stage.runtimeLayers.length > 0) {
    const ids = state.stage.entities.map((e) => e.id);
    for (const rl of state.stage.runtimeLayers) {
      ids.push(rl.id);
    }
    return ids;
  }
  return null;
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

function sameStringArray(a: readonly string[], b: readonly string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function applySelectionStatePatch(target: SelectionState, next: SelectionState): void {
  if (target.entityId !== next.entityId) target.entityId = next.entityId;
  if (!sameStringArray(target.entityIds, next.entityIds)) target.entityIds = next.entityIds;
  if (JSON.stringify(target.selectedRef) !== JSON.stringify(next.selectedRef)) {
    target.selectedRef = next.selectedRef;
  }
  if (JSON.stringify(target.marqueeOrigin) !== JSON.stringify(next.marqueeOrigin)) {
    target.marqueeOrigin = next.marqueeOrigin;
  }
  if (JSON.stringify(target.scopeStack) !== JSON.stringify(next.scopeStack)) {
    target.scopeStack = next.scopeStack;
  }
  if (target.focusedEntityId !== next.focusedEntityId) target.focusedEntityId = next.focusedEntityId;
  if (target.hoveredEntityId !== next.hoveredEntityId) target.hoveredEntityId = next.hoveredEntityId;
  if (target.pinId !== next.pinId) target.pinId = next.pinId;
  if (JSON.stringify(target.draftPin) !== JSON.stringify(next.draftPin)) {
    target.draftPin = next.draftPin;
  }
}

function runCoreSelection(
  draft: DotworkState,
  prev: DotworkState,
  coreEvent: CoreSelectionEvent,
  ctx?: CoreSelectionContext,
): void {
  const res = transitionSelectionCore(prev.selection, coreEvent, ctx);
  if (!res.changed) return;
  applySelectionStatePatch(draft.selection, res.state);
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

function resolveMarqueeEventHits(
  draft: DotworkState,
  event: {
    start: Point;
    current: Point;
    deep: boolean;
    resolvedHits?: ReadonlyArray<{ id: string; ref?: NodeRef | null }>;
  },
): {
  hits: CoreMarqueeHit[];
  fallbackNodeRefs?: Record<string, NodeRef>;
} {
  if (event.resolvedHits !== undefined) {
    const hits: CoreMarqueeHit[] = [];
    for (const h of event.resolvedHits) {
      if (!h.id) continue;
      hits.push(h.ref ? { id: h.id, ref: h.ref } : { id: h.id });
    }
    return { hits };
  }
  const hitIds = resolveMarqueeSelection({
    start: event.start,
    current: event.current,
    pcTree: draft.session.pcTree,
    nodeRects: draft.stage.nodeRects,
    rects: draft.stage.rects,
    entities: draft.session.pcTree ? undefined : buildFlatMarqueeEntities(draft),
    scopeStack: draft.selection.scopeStack,
    deep: event.deep,
  });
  const hits: CoreMarqueeHit[] = hitIds.map((id) => ({ id }));
  const fallbackNodeRefs: Record<string, NodeRef> = {};
  if (hitIds.length === 1) {
    const singleId = hitIds[0]!;
    const pcNode = resolvePcNodeByRuntimeId(draft.session.pcTree, singleId, draft.stage.sceneIndex);
    const rectMeta = draft.stage.nodeRects[singleId];
    fallbackNodeRefs[singleId] = buildSelectionNodeRef({
      id: singleId,
      pcNode,
      rectMeta,
      targetId: resolveTargetIdForSelection(draft),
    });
  }
  return {
    hits,
    fallbackNodeRefs: Object.keys(fallbackNodeRefs).length > 0 ? fallbackNodeRefs : undefined,
  };
}

function buildBatchFallbackRefs(
  draft: DotworkState,
  hits: readonly CoreMarqueeHit[],
  baseIds: readonly string[],
): Record<string, NodeRef> | undefined {
  const candidates = new Set<string>([...baseIds, ...hits.map((h) => h.id)]);
  if (candidates.size !== 1) return undefined;
  const singleId = [...candidates][0]!;
  if (hits.some((h) => h.id === singleId && h.ref)) return undefined;
  const pcNode = resolvePcNodeByRuntimeId(draft.session.pcTree, singleId, draft.stage.sceneIndex);
  const rectMeta = draft.stage.nodeRects[singleId];
  return {
    [singleId]: buildSelectionNodeRef({
      id: singleId,
      pcNode,
      rectMeta,
      targetId: resolveTargetIdForSelection(draft),
    }),
  };
}

export const selectionReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  prev: DotworkState = draft,
  escapeDecision?: EscapeDecision,
): void => {
  const sel = draft.selection;
  const top = prev.selection.scopeStack[prev.selection.scopeStack.length - 1];

  switch (event.type) {
    case 'ui/projectOpened':
    case 'ui/homePressed':
    case 'ui/variationPicked':
    case 'ui/newProjectSubmitted': {
      runCoreSelection(draft, prev, { type: 'resetAll' });
      return;
    }
    case 'ui/scopePushed': {
      const inspectedArgs =
        draft.stage.pcInspectedNode?.args &&
        Object.keys(draft.stage.pcInspectedNode.args).length > 0
          ? { ...draft.stage.pcInspectedNode.args }
          : undefined;
      runCoreSelection(
        draft,
        prev,
        { type: 'scopePushed', scope: event.scope },
        inspectedArgs ? { inspectedMountArgs: inspectedArgs } : undefined,
      );
      return;
    }
    case 'ui/componentScopeEntered': {
      runCoreSelection(draft, prev, {
        type: 'componentScopeEntered',
        root: event.root ?? null,
        scope: event.scope,
      });
      return;
    }
    case 'ui/componentScopeViewModeChanged': {
      runCoreSelection(draft, prev, {
        type: 'componentScopeViewModeChanged',
        viewMode: event.viewMode,
      });
      return;
    }
    case 'ui/componentVariantToggled': {
      runCoreSelection(draft, prev, {
        type: 'componentVariantToggled',
        name: event.name,
        exclusiveGroupStates: event.exclusiveGroupStates,
        stack: event.stack,
      });
      return;
    }
    case 'ui/componentVariantsReset': {
      runCoreSelection(draft, prev, { type: 'componentVariantsReset' });
      return;
    }
    case 'ui/scopePopped': {
      runCoreSelection(draft, prev, { type: 'scopePopped' });
      return;
    }
    case 'ui/scopeReset': {
      runCoreSelection(draft, prev, { type: 'scopeReset', root: event.root ?? null });
      return;
    }
    case 'session/activePcPathChanged': {
      runCoreSelection(draft, prev, { type: 'resetActivePath' });
      return;
    }
    case 'ui/scopeRemapped': {
      runCoreSelection(draft, prev, {
        type: 'scopeRemapped',
        idRemap: event.idRemap,
        validVirtIds: event.validVirtIds ?? null,
      });
      return;
    }
    case 'ui/entityHovered': {
      // Hover NEVER touches selection.entityId!
      runCoreSelection(draft, prev, { type: 'entityHovered', entityId: event.entityId });
      return;
    }
    case 'ui/entitySelected': {
      const resolvedId = event.entityId ?? (event.ref ? (event.ref.virtId ?? event.ref.runtimeId) : null);
      const canonicalAliases = buildCanonicalAliases(prev, [resolvedId]);
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
      runCoreSelection(
        draft,
        prev,
        {
          type: 'entitySelected',
          entityId: resolvedId,
          ref: event.ref ?? null,
          mode: event.mode ?? 'replace',
        },
        canonicalAliases || componentScopeMembers !== null
          ? { canonicalAliases, componentScopeMembers }
          : undefined,
      );
      return;
    }
    case 'ui/marqueeStarted': {
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(draft, event);
      const baseIds =
        prev.selection.entityIds.length > 0
          ? prev.selection.entityIds
          : prev.selection.entityId
            ? [prev.selection.entityId]
            : [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(draft, hits, event.additive ? baseIds : []);
      const canonicalAliases = buildCanonicalAliases(prev, hits.map((h) => h.id));
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
      runCoreSelection(
        draft,
        prev,
        { type: 'marqueeStarted', additive: event.additive, hits },
        {
          canonicalAliases,
          componentScopeMembers,
          fallbackNodeRefs: mergedFallback,
        },
      );
      return;
    }
    case 'ui/marqueeUpdated': {
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(draft, event);
      const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(draft, hits, event.additive ? baseIds : []);
      const canonicalAliases = buildCanonicalAliases(prev, hits.map((h) => h.id));
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
      runCoreSelection(
        draft,
        prev,
        { type: 'marqueeUpdated', additive: event.additive, hits },
        {
          canonicalAliases,
          componentScopeMembers,
          fallbackNodeRefs: mergedFallback,
        },
      );
      return;
    }
    case 'ui/marqueeCommitted': {
      const { hits, fallbackNodeRefs } = resolveMarqueeEventHits(draft, event);
      const baseIds = prev.selection.marqueeOrigin?.entityIds ?? [];
      const mergedFallback =
        fallbackNodeRefs ?? buildBatchFallbackRefs(draft, hits, event.additive ? baseIds : []);
      const canonicalAliases = buildCanonicalAliases(prev, hits.map((h) => h.id));
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
      runCoreSelection(
        draft,
        prev,
        { type: 'marqueeCommitted', additive: event.additive, hits },
        {
          canonicalAliases,
          componentScopeMembers,
          fallbackNodeRefs: mergedFallback,
        },
      );
      return;
    }
    case 'ui/marqueeCancelled': {
      const validEntityIds = collectValidEntityIds(prev);
      runCoreSelection(
        draft,
        prev,
        { type: 'marqueeCancelled' },
        validEntityIds ? { validEntityIds } : undefined,
      );
      return;
    }
    case 'ui/selectAllRequested': {
      const currentIds =
        prev.selection.entityIds.length > 0
          ? prev.selection.entityIds
          : prev.selection.entityId
            ? [prev.selection.entityId]
            : [];
      const pid = draft.workspace.openProjectId;
      const hidden = new Set(pid ? draft.stage.overridesByProject[pid]?.hiddenEntityIds ?? [] : []);
      const ids = resolveSelectAllIds({
        pcTree: draft.session.pcTree,
        selectedEntityIds: currentIds,
        scopeStack: prev.selection.scopeStack,
        entities: draft.session.pcTree
          ? undefined
          : draft.stage.entities.map((e) => ({
              id: e.id,
              hidden: hidden.has(e.id),
              isBackdrop: e.isBackdrop,
            })),
      });
      if (ids.length === 0) {
        if (sel.marqueeOrigin !== null) sel.marqueeOrigin = null;
        return;
      }
      const hits: CoreMarqueeHit[] = ids.map((id) => ({ id }));
      const fallbackNodeRefs = buildBatchFallbackRefs(draft, hits, []);
      const canonicalAliases = buildCanonicalAliases(prev, ids);
      const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
      runCoreSelection(
        draft,
        prev,
        { type: 'batchSelected', additive: false, hits },
        { canonicalAliases, componentScopeMembers, fallbackNodeRefs },
      );
      return;
    }
    case 'ui/entitySelectionRemoved': {
      const canonicalAliases = buildCanonicalAliases(prev, [event.entityId]);
      runCoreSelection(
        draft,
        prev,
        { type: 'entitySelectionRemoved', entityId: event.entityId },
        canonicalAliases ? { canonicalAliases } : undefined,
      );
      return;
    }
    case 'ui/canvasSelected': {
      runCoreSelection(draft, prev, { type: 'canvasSelected' });
      return;
    }
    case 'ui/entityFocusToggled': {
      runCoreSelection(draft, prev, {
        type: 'entityFocusToggled',
        entityId: event.entityId,
        preserveSelection: event.preserveSelection,
      });
      return;
    }
    case 'ui/entityFocusExited': {
      runCoreSelection(draft, prev, { type: 'entityFocusExited' });
      return;
    }
    case 'ui/entityIsolateStarted': {
      runCoreSelection(draft, prev, { type: 'entityIsolateStarted' });
      return;
    }
    case 'ui/entityIsolateEnded': {
      runCoreSelection(draft, prev, { type: 'entityIsolateEnded' });
      return;
    }
    case 'ui/entityDeleted': {
      const canonicalAliases = buildCanonicalAliases(prev, [event.entityId]);
      runCoreSelection(
        draft,
        prev,
        { type: 'entityDeleted', entityId: event.entityId },
        canonicalAliases ? { canonicalAliases } : undefined,
      );
      return;
    }
    case 'ui/pinSelected': {
      sel.pinId = event.pinId;
      sel.draftPin = null;
      if (event.pinId) {
        const pin = draft.notes.items.find((n) => n.id === event.pinId);
        const targetId = pin?.entityId ?? readThreadAnchorTarget(pin?.anchor)?.entityId ?? null;
        if (targetId) {
          sel.entityId = targetId;
          sel.entityIds = [targetId];
          sel.selectedRef = null;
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
    case 'ui/previewToggled':
    case 'ui/draftPinDismissed':
    case 'ui/pinSubmitted': {
      runCoreSelection(draft, prev, { type: 'draftPinDismissed' });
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
        sel.entityId = entityId;
        sel.entityIds = entityId ? [entityId] : [];
        sel.selectedRef = entityId ? (hitTarget?.ref ?? null) : null;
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

      if (hit) {
        if (event.shiftKey) {
          const canonicalAliases = buildCanonicalAliases(prev, [hit.id]);
          const componentScopeMembers =
            top?.kind === 'component'
              ? top.liveInstanceEntityId
                ? [top.liveInstanceEntityId]
                : []
              : null;
          runCoreSelection(
            draft,
            prev,
            { type: 'entitySelected', entityId: hit.id, mode: 'toggle' },
            { canonicalAliases, componentScopeMembers },
          );
          return;
        }
        if (top?.kind === 'component' && top.liveInstanceEntityId && hit.id === top.liveInstanceEntityId) {
          // Clicking the active component's live instance keeps the Component Workshop focused
          const nextId = top.componentVirtId ?? sel.entityId;
          sel.entityId = nextId;
          sel.entityIds = nextId ? [nextId] : [];
          sel.selectedRef = null;
          return;
        }
        const componentScopeMembers =
          top?.kind === 'component'
            ? top.liveInstanceEntityId
              ? [top.liveInstanceEntityId]
              : []
            : null;
        runCoreSelection(
          draft,
          prev,
          { type: 'entitySelected', entityId: hit.id, mode: 'replace' },
          componentScopeMembers !== null ? { componentScopeMembers } : undefined,
        );
        return;
      }

      // Shift-clicking empty background preserves multi-selection cleanly!
      if (event.shiftKey) return;
      runCoreSelection(draft, prev, { type: 'entitySelected', entityId: null, mode: 'replace' });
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
        const componentScopeMembers = collectComponentScopeMembers(prev.session.pcTree, top);
        runCoreSelection(
          draft,
          prev,
          { type: 'entitySelected', entityId: resolved.entityId, mode: 'replace' },
          componentScopeMembers !== null ? { componentScopeMembers } : undefined,
        );
        sel.focusedEntityId = null;
      }
      return;
    }
    case 'ui/scopeBackPressed': {
      runCoreSelection(draft, prev, { type: 'unwindOneLayer' });
      return;
    }
    case 'ui/escapePressed': {
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(prev));
      if (decision.kind === 'unwindSelection') {
        runCoreSelection(draft, prev, { type: 'unwindOneLayer' });
      }
      return;
    }
  }
};
