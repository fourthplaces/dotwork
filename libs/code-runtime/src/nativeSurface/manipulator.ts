import type {
  Box,
  CanvasToolSpec,
  EngineFrameHeader,
  EngineSelectionManipulator,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
} from '@dotwork/stage-protocol';
import {
  DEFAULT_SURFACE_PRIMITIVES,
  EMPTY_FRAMES_VIEWPORT,
  type NativeArtboardFrame,
  type NativeFramesViewportState,
  type SurfacePrimitivesDescriptor,
} from './typesAndLayout.ts';

function stripNativeInstanceSuffix(id: string): string {
  const afterScope = id.includes('::') ? id.slice(id.indexOf('::') + 2) : id;
  const leaf = afterScope.includes('/') ? afterScope.slice(afterScope.lastIndexOf('/') + 1) : afterScope;
  return leaf.replace(/@\d+$/, '');
}

interface EditableNativeNodeContext {
  node: PcLayerNode;
  parent: PcLayerNode | null;
  siblings: readonly PcLayerNode[];
  index: number;
}

function findEditableNativeNodeContext(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): EditableNativeNodeContext | null {
  if (!entityId || !pcTree?.nodes?.length) return null;
  const baseId = stripNativeInstanceSuffix(entityId);
  const matches = (n: PcLayerNode) =>
    n.virtId === entityId ||
    n.sourceId === entityId ||
    (baseId !== entityId && (n.virtId === baseId || n.sourceId === baseId));

  const walk = (
    nodes: readonly PcLayerNode[],
    parent: PcLayerNode | null,
  ): EditableNativeNodeContext | null => {
    for (let i = 0; i < nodes.length; i += 1) {
      const n = nodes[i]!;
      if (matches(n)) {
        if (!n.isFallbackPreview && n.sourceId && (n.kind === 'element' || n.kind === 'instance')) {
          return { node: n, parent, siblings: nodes, index: i };
        }
        return null;
      }
      if (n.children?.length) {
        const hit = walk(n.children, n);
        if (hit) return hit;
      }
    }
    return null;
  };
  return walk(pcTree.nodes, null);
}

function findEditableNativeElementNode(
  entityId: string | null | undefined,
  pcTree: PcLayerTree | null | undefined,
): PcLayerNode | null {
  return findEditableNativeNodeContext(entityId, pcTree)?.node ?? null;
}

/**
 * Universal direct-manipulation & `@frame` artboard header adapter for streamed native surfaces
 * (SwiftUI, Compose, Flutter, …):
 *  - In multi-screen `Frames` mode: exposes Figma-style draggable artboard headers (`buildFrameHeaders`
 *    + `planFrameHeaderMove`), artboard move & resize (`setFrameBounds`), converting stage pixels
 *    back into logical Paperclip `@frame(x, y, width, height)` coordinates.
 *  - On child elements (in both `Frames` and single-device live modes): exposes truthful 8-handle
 *    element resizing projecting stage pixels back into logical points (`width` / `height` style
 *    declarations) AND sibling drag-to-reorder (`moveNode`) inside vertical/horizontal stacks.
 */
export function createNativeSelectionManipulator(
  getLogicalScale: () => { x: number; y: number } = () => ({ x: 1, y: 1 }),
  getFramesState: () => NativeFramesViewportState = () => EMPTY_FRAMES_VIEWPORT,
  primitives?: SurfacePrimitivesDescriptor,
): EngineSelectionManipulator {
  const findFrameForEntity = (entityId: string | null | undefined): NativeArtboardFrame | null => {
    if (!entityId) return null;
    const state = getFramesState();
    if (!state.active || state.frames.length === 0) return null;
    return (
      state.frames.find((f) => f.id === entityId || (Boolean(f.rootId) && f.rootId === entityId)) ??
      null
    );
  };

  const resolveSiblingBox = (
    sib: PcLayerNode,
    rects: Record<string, Box>,
    framePrefix: string | null,
  ): Box | null => {
    if (framePrefix) {
      if (sib.sourceId && rects[`${framePrefix}${sib.sourceId}`]) {
        return rects[`${framePrefix}${sib.sourceId}`]!;
      }
      if (sib.virtId && rects[`${framePrefix}${sib.virtId}`]) {
        return rects[`${framePrefix}${sib.virtId}`]!;
      }
    }
    if (sib.virtId && rects[sib.virtId]) return rects[sib.virtId]!;
    if (sib.sourceId && rects[sib.sourceId]) return rects[sib.sourceId]!;
    return null;
  };

  return {
    describeSelection(ctx: SelectionManipulatorContext) {
      const frame = findFrameForEntity(ctx.entityId);
      if (frame) {
        return {
          canMove: true,
          canResizeBox: true,
          canScale: false,
          canRotate: false,
        };
      }
      const editable = findEditableNativeNodeContext(ctx.entityId, ctx.pcTree);
      if (!editable) {
        return {
          canMove: false,
          canResizeBox: false,
          canScale: false,
          canRotate: false,
        };
      }
      const reorderableSiblings = editable.siblings.filter(
        (s) => !s.isFallbackPreview && Boolean(s.sourceId) && (s.kind === 'element' || s.kind === 'instance'),
      );
      return {
        canMove: Boolean(editable.parent && reorderableSiblings.length > 1),
        canResizeBox: true,
        canScale: false,
        canRotate: false,
      };
    },

    planTransform(
      gesture: SelectionTransformGesture,
      ctx: SelectionManipulatorContext,
    ): SelectionTransformPlan | null {
      const frame = findFrameForEntity(ctx.entityId);
      if (frame) {
        const state = getFramesState();
        const scale = Math.max(0.05, Number.isFinite(state.scale) && state.scale > 0 ? state.scale : 1);
        const zoom = Math.max(0.05, Number.isFinite(ctx.zoom) && ctx.zoom > 0 ? ctx.zoom : 1);
        if (gesture.kind === 'move') {
          if (gesture.phase !== 'end') return null;
          const dx = Math.round(gesture.dxScreen / zoom / scale);
          const dy = Math.round(gesture.dyScreen / zoom / scale);
          if (dx === 0 && dy === 0) return null;
          return {
            kind: 'pcMutate',
            label: `Move frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: Math.max(120, Math.round(frame.width)),
                height: Math.max(120, Math.round(frame.height)),
              },
            ],
          };
        }
        if (gesture.kind === 'nudge') {
          const dx = Math.round((gesture.dxPx ?? 0) / scale);
          const dy = Math.round((gesture.dyPx ?? 0) / scale);
          if (dx === 0 && dy === 0) return null;
          return {
            kind: 'pcMutate',
            label: `Nudge frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: Math.max(120, Math.round(frame.width)),
                height: Math.max(120, Math.round(frame.height)),
              },
            ],
          };
        }
        if (gesture.kind === 'resizeBox') {
          if (gesture.phase !== 'end') return null;
          const dx = Math.round((gesture.nextBox.x - ctx.box.x) / scale);
          const dy = Math.round((gesture.nextBox.y - ctx.box.y) / scale);
          const nextW = Math.max(160, Math.round(gesture.nextBox.width / scale));
          const nextH = Math.max(160, Math.round(gesture.nextBox.height / scale));
          if (
            dx === 0 &&
            dy === 0 &&
            nextW === Math.round(frame.width) &&
            nextH === Math.round(frame.height)
          ) {
            return null;
          }
          return {
            kind: 'pcMutate',
            label: `Resize frame ${frame.label || frame.component}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: frame.id,
                x: Math.round(frame.x + dx),
                y: Math.round(frame.y + dy),
                width: nextW,
                height: nextH,
              },
            ],
          };
        }
        return null;
      }

      const editable = findEditableNativeNodeContext(ctx.entityId, ctx.pcTree);
      const node = editable?.node ?? null;
      if (!node?.sourceId || !editable) return null;

      // Drag-to-reorder sibling elements inside vertical/horizontal native stacks.
      if (gesture.kind === 'move' && gesture.phase === 'end' && editable.parent) {
        const zoom = Math.max(0.05, Number.isFinite(ctx.zoom) && ctx.zoom > 0 ? ctx.zoom : 1);
        const dxWorld = gesture.dxScreen / zoom;
        const dyWorld = gesture.dyScreen / zoom;
        if (Math.hypot(dxWorld, dyWorld) < 6) return null;
        const framePrefix = ctx.entityId.includes('::')
          ? ctx.entityId.slice(0, ctx.entityId.indexOf('::') + 2)
          : null;
        const rowTag = (primitives?.row ?? DEFAULT_SURFACE_PRIMITIVES.row).toLowerCase();
        const parentTag = (editable.parent.tagType ?? '').toLowerCase();
        const isHorizontal = parentTag === rowTag || parentTag === 'hstack' || parentTag === 'row';
        const targetCenter = isHorizontal
          ? ctx.box.x + ctx.box.width / 2 + dxWorld
          : ctx.box.y + ctx.box.height / 2 + dyWorld;

        const rectsMap = ctx.rects ?? {};
        const others = editable.siblings
          .map((s, idx) => ({
            sib: s,
            idx,
            box: s.sourceId && s.sourceId !== node.sourceId
              ? resolveSiblingBox(s, rectsMap, framePrefix)
              : null,
          }))
          .filter(
            (entry): entry is { sib: PcLayerNode; idx: number; box: Box } =>
              Boolean(entry.box && entry.sib.sourceId && !entry.sib.isFallbackPreview),
          );
        if (others.length === 0) return null;

        // Sort siblings visually along the layout axis and pick the crossed neighbor.
        others.sort((a, b) =>
          isHorizontal
            ? a.box.x + a.box.width / 2 - (b.box.x + b.box.width / 2)
            : a.box.y + a.box.height / 2 - (b.box.y + b.box.height / 2),
        );
        const movingForward = (isHorizontal ? dxWorld : dyWorld) > 0;
        let target: { sib: PcLayerNode; idx: number; box: Box } | null = null;
        if (movingForward) {
          for (const entry of others) {
            const mid = isHorizontal
              ? entry.box.x + entry.box.width / 2
              : entry.box.y + entry.box.height / 2;
            if (entry.idx > editable.index && targetCenter > mid) {
              target = entry;
            }
          }
          if (target?.sib.sourceId) {
            return {
              kind: 'pcMutate',
              label: `Reorder ${ctx.entityLabel}`,
              ops: [
                {
                  op: 'moveNode',
                  nodeId: node.sourceId,
                  targetId: target.sib.sourceId,
                  position: 'after',
                },
              ],
            };
          }
        } else {
          for (let i = others.length - 1; i >= 0; i -= 1) {
            const entry = others[i]!;
            const mid = isHorizontal
              ? entry.box.x + entry.box.width / 2
              : entry.box.y + entry.box.height / 2;
            if (entry.idx < editable.index && targetCenter < mid) {
              target = entry;
            }
          }
          if (target?.sib.sourceId) {
            return {
              kind: 'pcMutate',
              label: `Reorder ${ctx.entityLabel}`,
              ops: [
                {
                  op: 'moveNode',
                  nodeId: node.sourceId,
                  targetId: target.sib.sourceId,
                  position: 'before',
                },
              ],
            };
          }
        }
        return null;
      }

      if (gesture.kind !== 'resizeBox' || gesture.phase !== 'end') return null;

      const framesState = getFramesState();
      const scale = framesState.active
        ? {
            x: Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1),
            y: Math.max(0.05, Number.isFinite(framesState.scale) && framesState.scale > 0 ? framesState.scale : 1),
          }
        : getLogicalScale();
      const sx = Number.isFinite(scale.x) && scale.x > 0 ? scale.x : 1;
      const sy = Number.isFinite(scale.y) && scale.y > 0 ? scale.y : 1;

      const widthChanged = Math.abs(gesture.nextBox.width - ctx.box.width) >= 1;
      const heightChanged = Math.abs(gesture.nextBox.height - ctx.box.height) >= 1;
      const ops: PcMutationOp[] = [];

      if (widthChanged) {
        const logicalW = Math.max(8, Math.round(gesture.nextBox.width / sx));
        ops.push({
          op: 'setElementStyleDecl',
          elementId: node.sourceId,
          property: 'width',
          value: { kind: 'measurement', value: { value: logicalW, unit: 'px' } },
        });
      }
      if (heightChanged) {
        const logicalH = Math.max(8, Math.round(gesture.nextBox.height / sy));
        ops.push({
          op: 'setElementStyleDecl',
          elementId: node.sourceId,
          property: 'height',
          value: { kind: 'measurement', value: { value: logicalH, unit: 'px' } },
        });
      }
      if (ops.length === 0) return null;
      return {
        kind: 'pcMutate',
        label: `Resize ${ctx.entityLabel}`,
        ops,
      };
    },

    buildFrameHeaders({ rects, selectedEntityId }): EngineFrameHeader[] {
      const state = getFramesState();
      if (!state.active || state.frames.length === 0) return [];
      const headers: EngineFrameHeader[] = [];
      for (const frame of state.frames) {
        const key = frame.rootId ?? frame.id;
        const box = rects[key] ?? state.stageBoxes[key];
        if (!box || box.width <= 0 || box.height <= 0) continue;
        const renderScale = 3;
        headers.push({
          id: key,
          label: frame.label || frame.component,
          box,
          selected: selectedEntityId === key || selectedEntityId === frame.id,
          pixelWidth: Math.max(120, Math.round(frame.width)) * renderScale,
          pixelHeight: Math.max(120, Math.round(frame.height)) * renderScale,
        });
      }
      return headers;
    },

    planFrameHeaderMove({ frameId, nextBox, label }): SelectionTransformPlan | null {
      const frame = findFrameForEntity(frameId);
      if (!frame) return null;
      const state = getFramesState();
      const key = frame.rootId ?? frame.id;
      const prevBox = state.stageBoxes[key];
      const scale = Math.max(0.05, Number.isFinite(state.scale) && state.scale > 0 ? state.scale : 1);
      const dxLogical = prevBox ? Math.round((nextBox.x - prevBox.x) / scale) : 0;
      const dyLogical = prevBox ? Math.round((nextBox.y - prevBox.y) / scale) : 0;
      if (dxLogical === 0 && dyLogical === 0) return null;
      return {
        kind: 'pcMutate',
        label: `Move frame ${label || frame.label || frame.component}`,
        ops: [
          {
            op: 'setFrameBounds',
            targetId: frame.id,
            x: Math.round(frame.x + dxLogical),
            y: Math.round(frame.y + dyLogical),
            width: Math.max(120, Math.round(frame.width)),
            height: Math.max(120, Math.round(frame.height)),
          },
        ],
      };
    },
  };
}

export const NATIVE_CANVAS_TOOLS: readonly CanvasToolSpec[] = [
  { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  { id: 'frame', label: 'Container', icon: 'box', shortcut: 'F', cursor: 'crosshair' },
  { id: 'text', label: 'Text', icon: 'text', shortcut: 'T', cursor: 'text' },
];

/**
 * Synthesize only the two universal UI primitives (`Container` + `Text`, alongside `Select`)
 * when backed by a surface's declared `primitives`. Non-UI stream surfaces (e.g. 3D/game/shader
 * viewports that omit `primitives`) get `undefined` so Studio hides UI layout tools automatically.
 */
export function buildCanvasToolsFromPrimitives(
  primitives?: SurfacePrimitivesDescriptor,
): readonly CanvasToolSpec[] | undefined {
  if (!primitives) return undefined;
  const tools: CanvasToolSpec[] = [
    { id: 'select', label: 'Select', icon: 'select', shortcut: 'V', cursor: 'default' },
  ];
  if (primitives.stack?.trim()) {
    tools.push({ id: 'frame', label: 'Container', icon: 'box', shortcut: 'F', cursor: 'crosshair' });
  }
  if (primitives.text?.trim()) {
    tools.push({ id: 'text', label: 'Text', icon: 'text', shortcut: 'T', cursor: 'text' });
  }
  return tools.length > 1 ? tools : undefined;
}
