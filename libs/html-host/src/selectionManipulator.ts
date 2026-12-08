// HTML engine-owned direct manipulation & `@frame` artboard header provider.
// Keeps all HTML `@frame` target resolution (`frame:N`) and `setFrameBounds` mutation planning
// inside `@dotwork/html-host` so Studio's `Stage` stays 100% engine-agnostic.

import type {
  EngineFrameHeader,
  EngineSelectionManipulator,
  PcGraphInterface,
  PcLayerTree,
  SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
} from '@dotwork/stage-protocol';

/** Resolve the Paperclip AST target ID (`@frame` owner) for a top-level HTML artboard selection. */
export function resolveHtmlFrameTargetId(
  entityId: string | null | undefined,
  pcInterface: PcGraphInterface | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): string | null {
  if (!entityId) return null;
  const ifaceMatchesTree = !pcTree?.entry || pcInterface?.entry === pcTree.entry;
  const entryComps = ifaceMatchesTree
    ? (pcInterface?.components ?? []).filter(
        (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
      )
    : [];
  const match = /^frame:(\d+)$/.exec(entityId);
  if (match) {
    const frameIdx = Number(match[1]);
    const treeNode = pcTree?.nodes?.[frameIdx];
    if (treeNode?.sourceId) return treeNode.sourceId;
    const comp = entryComps[frameIdx];
    if (comp) return comp.rootSourceId || comp.name;
    return null;
  }
  const topIdx = pcTree?.nodes?.findIndex(
    (n) => n.virtId === entityId || n.sourceId === entityId,
  );
  if (typeof topIdx === 'number' && topIdx >= 0) {
    const treeNode = pcTree?.nodes?.[topIdx];
    if (treeNode?.sourceId) return treeNode.sourceId;
    const comp = entryComps[topIdx];
    if (comp) return comp.rootSourceId || comp.name;
    return null;
  }
  return null;
}

export const htmlSelectionManipulator: EngineSelectionManipulator = {
  describeSelection(ctx: SelectionManipulatorContext) {
    const targetId = resolveHtmlFrameTargetId(ctx.entityId, ctx.pcInterface, ctx.pcTree);
    const isFrame = Boolean(targetId);
    return {
      canMove: isFrame,
      canResizeBox: isFrame,
      canScale: isFrame,
    };
  },

  planTransform(
    gesture: SelectionTransformGesture,
    ctx: SelectionManipulatorContext,
  ): SelectionTransformPlan | null {
    const targetId = resolveHtmlFrameTargetId(ctx.entityId, ctx.pcInterface, ctx.pcTree);
    if (!targetId) return null;

    switch (gesture.kind) {
      case 'move': {
        if (gesture.phase !== 'end') return null;
        const scale = Math.max(0.1, ctx.zoom || 1);
        return {
          kind: 'pcMutate',
          label: `Move frame ${ctx.entityLabel}`,
          ops: [
            {
              op: 'setFrameBounds',
              targetId,
              x: Math.round(gesture.startBox.x + gesture.dxScreen / scale),
              y: Math.round(gesture.startBox.y + gesture.dyScreen / scale),
              width: Math.max(80, Math.round(gesture.startBox.width)),
              height: Math.max(40, Math.round(gesture.startBox.height)),
            },
          ],
        };
      }
      case 'resizeBox': {
        if (gesture.phase !== 'end') return null;
        return {
          kind: 'pcMutate',
          label: `Resize frame ${ctx.entityLabel}`,
          ops: [
            {
              op: 'setFrameBounds',
              targetId,
              x: Math.round(gesture.nextBox.x),
              y: Math.round(gesture.nextBox.y),
              width: Math.max(40, Math.round(gesture.nextBox.width)),
              height: Math.max(24, Math.round(gesture.nextBox.height)),
            },
          ],
        };
      }
      case 'scale': {
        if (gesture.phase !== 'end') return null;
        return {
          kind: 'pcMutate',
          label: `Resize frame ${ctx.entityLabel}`,
          ops: [
            {
              op: 'setFrameBounds',
              targetId,
              x: Math.round(gesture.startBox.x),
              y: Math.round(gesture.startBox.y),
              width: Math.max(80, Math.round(gesture.startBox.width * gesture.scaleRatio)),
              height: Math.max(40, Math.round(gesture.startBox.height * gesture.scaleRatio)),
            },
          ],
        };
      }
      case 'nudge': {
        const dx =
          typeof gesture.dxPx === 'number'
            ? gesture.dxPx
            : Math.round(gesture.dxNorm * Math.max(1, ctx.stageSize.width));
        const dy =
          typeof gesture.dyPx === 'number'
            ? gesture.dyPx
            : Math.round(gesture.dyNorm * Math.max(1, ctx.stageSize.height));
        return {
          kind: 'pcMutate',
          label: `Nudge frame ${ctx.entityLabel}`,
          ops: [
            {
              op: 'setFrameBounds',
              targetId,
              x: Math.round(ctx.box.x + dx),
              y: Math.round(ctx.box.y + dy),
              width: Math.max(80, Math.round(ctx.box.width)),
              height: Math.max(40, Math.round(ctx.box.height)),
            },
          ],
        };
      }
      default:
        return null;
    }
  },

  buildFrameHeaders({ rects, pcInterface, pcTree, selectedEntityId }): EngineFrameHeader[] {
    const ifaceMatchesTree = !pcTree?.entry || pcInterface?.entry === pcTree.entry;
    const entryComps = ifaceMatchesTree
      ? (pcInterface?.components ?? []).filter(
          (c) => !c.file || !pcInterface?.entry || c.file === pcInterface.entry,
        )
      : [];
    const headers: EngineFrameHeader[] = [];
    for (const [id, box] of Object.entries(rects)) {
      const m = /^frame:(\d+)$/.exec(id);
      if (!m) continue;
      const idx = Number(m[1]);
      const treeNode = pcTree?.nodes?.[idx];
      const comp = entryComps[idx];
      const label = treeNode?.label ?? comp?.name ?? `Frame ${idx + 1}`;
      headers.push({
        id: treeNode?.virtId ?? id,
        label,
        box,
        selected:
          selectedEntityId === id ||
          (Boolean(treeNode?.virtId) && selectedEntityId === treeNode!.virtId),
      });
    }
    return headers;
  },

  planFrameHeaderMove({ frameId, nextBox, label, pcInterface, pcTree }): SelectionTransformPlan | null {
    const targetId = resolveHtmlFrameTargetId(frameId, pcInterface, pcTree);
    if (!targetId) return null;
    return {
      kind: 'pcMutate',
      label: `Move frame ${label}`,
      ops: [
        {
          op: 'setFrameBounds',
          targetId,
          x: nextBox.x,
          y: nextBox.y,
          width: nextBox.width,
          height: nextBox.height,
        },
      ],
    };
  },
};
