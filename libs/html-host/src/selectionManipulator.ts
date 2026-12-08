// HTML engine-owned direct manipulation & `@frame` artboard header provider.
// Keeps all HTML `@frame` target resolution (`frame:N`) and `setFrameBounds` mutation planning
// inside `@dotwork/html-host` so Studio's `Stage` stays 100% engine-agnostic.

import type {
  EngineFrameHeader,
  EngineSelectionManipulator,
  InspectorSection,
  PcGraphInterface,
  PcLayerNode,
  PcLayerTree,
  SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
} from '@dotwork/stage-protocol';

const CSS_ROTATE_RE = /rotate\(\s*(-?\d+(?:\.\d+)?)deg\s*\)/i;

function wrapAngle180(deg: number): number {
  const wrapped = ((((deg + 180) % 360) + 360) % 360) - 180;
  return Math.round(wrapped * 10) / 10;
}

function findEditableHtmlElementNode(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): PcLayerNode | null {
  if (!entityId || !pcTree?.nodes?.length) return null;
  const walk = (nodes: readonly PcLayerNode[]): PcLayerNode | null => {
    for (const n of nodes) {
      if (n.virtId === entityId || n.sourceId === entityId) {
        if (
          !n.isFallbackPreview &&
          n.sourceId &&
          (n.kind === 'element' || n.kind === 'instance')
        ) {
          return n;
        }
        return null;
      }
      if (n.children?.length) {
        const hit = walk(n.children);
        if (hit) return hit;
      }
    }
    return null;
  };
  return walk(pcTree.nodes);
}

function readHtmlTransformState(inspectorSections: readonly InspectorSection[]): {
  rotationDeg: number;
  rawTransform: string;
} {
  let rotationDeg = 0;
  let rawTransform = '';
  for (const section of inspectorSections) {
    for (const ctrl of section.controls) {
      if (ctrl.id === 'pc.html.transform.rotate' && 'value' in ctrl && typeof ctrl.value === 'number' && Number.isFinite(ctrl.value)) {
        rotationDeg = ctrl.value;
      } else if (ctrl.id === 'pc.html.transform' && 'value' in ctrl && typeof ctrl.value === 'string') {
        rawTransform = ctrl.value.trim();
        const m = CSS_ROTATE_RE.exec(rawTransform);
        if (m) {
          const parsed = Number.parseFloat(m[1]!);
          if (Number.isFinite(parsed)) rotationDeg = parsed;
        }
      }
    }
  }
  return { rotationDeg, rawTransform };
}

function buildUpdatedCssTransform(rawTransform: string, nextDeg: number): string | null {
  const withoutRotate = rawTransform.replace(CSS_ROTATE_RE, '').replace(/\s+/g, ' ').trim();
  if (Math.abs(nextDeg) < 0.05) {
    return withoutRotate.length > 0 ? withoutRotate : null;
  }
  const rotPart = `rotate(${nextDeg}deg)`;
  return withoutRotate.length > 0 ? `${withoutRotate} ${rotPart}` : rotPart;
}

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
    if (targetId) {
      return {
        canMove: true,
        canResizeBox: true,
        canScale: true,
        canRotate: false,
      };
    }
    const elNode = findEditableHtmlElementNode(ctx.entityId, ctx.pcTree);
    if (elNode) {
      const { rotationDeg } = readHtmlTransformState(ctx.inspectorSections);
      return {
        canMove: false,
        canResizeBox: false,
        canScale: false,
        canRotate: true,
        rotationDeg,
      };
    }
    return {
      canMove: false,
      canResizeBox: false,
      canScale: false,
      canRotate: false,
    };
  },

  planTransform(
    gesture: SelectionTransformGesture,
    ctx: SelectionManipulatorContext,
  ): SelectionTransformPlan | null {
    const targetId = resolveHtmlFrameTargetId(ctx.entityId, ctx.pcInterface, ctx.pcTree);
    if (!targetId) {
      if (gesture.kind === 'rotate') {
        if (gesture.phase !== 'end') return null;
        const elNode = findEditableHtmlElementNode(ctx.entityId, ctx.pcTree);
        if (!elNode?.sourceId) return null;
        const { rotationDeg, rawTransform } = readHtmlTransformState(ctx.inspectorSections);
        const nextDeg = wrapAngle180(
          rotationDeg + (Number.isFinite(gesture.deltaDeg) ? gesture.deltaDeg : 0),
        );
        const nextTransform = buildUpdatedCssTransform(rawTransform, nextDeg);
        return {
          kind: 'pcMutate',
          label: `Rotate ${ctx.entityLabel}`,
          ops: [
            nextTransform === null
              ? {
                  op: 'removeElementStyleDecl',
                  elementId: elNode.sourceId,
                  property: 'transform',
                }
              : {
                  op: 'setElementStyleDecl',
                  elementId: elNode.sourceId,
                  property: 'transform',
                  value: { kind: 'raw', value: nextTransform },
                },
          ],
        };
      }
      return null;
    }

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
