import type {
  Box,
  EngineSelectionManipulator,
  InspectorSection,
  NodeRect,
  PcGraphInterface,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  Point,
  SelectionManipulatorContext,
  SelectionTransformPlan,
  Size,
} from '@dotwork/stage-protocol';
import type { EditingScope } from './state.ts';

export interface MarqueeEntityCandidate {
  id: string;
  box: Box;
  isBackdrop?: boolean;
}

export interface MarqueeSelectionInput {
  /** Drag start point in surface/world coordinates. */
  start: Point;
  /** Current/end drag point in surface/world coordinates. */
  current: Point;
  /** Optional Paperclip layer tree for hierarchy-aware selection. */
  pcTree?: PcLayerTree | null;
  /** Measured DOM/stage node rects indexed by virtId / nodeId / sourceId. */
  nodeRects?: Readonly<Record<string, NodeRect>>;
  /** Fallback bounds map indexed by virtId / entityId / sourceId. */
  rects?: Readonly<Record<string, Box>>;
  /** Optional flat entity candidates for non-Paperclip engines (e.g. Brushwork / Skin). */
  entities?: readonly MarqueeEntityCandidate[];
  /** Active editing scope stack (used to scope marquee hits inside Component Workshop). */
  scopeStack?: readonly EditingScope[];
  /** When true (Cmd/Ctrl held), skip containers that have intersecting children and pick leaf hits. */
  deep?: boolean;
}

export function normalizeMarqueeBox(start: Point, current: Point): Box {
  const x = Math.min(start.x, current.x);
  const y = Math.min(start.y, current.y);
  return {
    x,
    y,
    width: Math.abs(current.x - start.x),
    height: Math.abs(current.y - start.y),
  };
}

export function boxesIntersect(a: Box, b: Box): boolean {
  if (a.width <= 0 || a.height <= 0 || b.width <= 0 || b.height <= 0) return false;
  return (
    a.x <= b.x + b.width &&
    a.x + a.width >= b.x &&
    a.y <= b.y + b.height &&
    a.y + a.height >= b.y
  );
}

export function pointInBox(pt: Point, box: Box): boolean {
  return (
    box.width > 0 &&
    box.height > 0 &&
    pt.x >= box.x &&
    pt.x <= box.x + box.width &&
    pt.y >= box.y &&
    pt.y <= box.y + box.height
  );
}

function lookupPcNodeBox(
  node: PcLayerNode,
  nodeRects: Readonly<Record<string, NodeRect>>,
  rects: Readonly<Record<string, Box>>,
): Box | null {
  const b =
    nodeRects[node.virtId]?.bounds ??
    rects[node.virtId] ??
    (node.sourceId ? (nodeRects[node.sourceId]?.bounds ?? rects[node.sourceId]) : undefined);
  if (!b || !Number.isFinite(b.x) || !Number.isFinite(b.y) || b.width <= 0 || b.height <= 0) {
    return null;
  }
  return b;
}

function findNodeById(nodes: readonly PcLayerNode[], targetId: string): PcLayerNode | null {
  for (const n of nodes) {
    if (n.virtId === targetId || (n.sourceId && n.sourceId === targetId)) return n;
    if (n.children && n.children.length > 0) {
      const found = findNodeById(n.children, targetId);
      if (found) return found;
    }
  }
  return null;
}

/**
 * Resolve Figma-grade hierarchy-aware marquee selection IDs for a world-space drag box:
 * - Any ancestor container whose box contains `start` is treated as an enclosing container so
 *   dragging *inside* an artboard/container selects its children rather than the container itself.
 * - Dragging from empty canvas across artboards/frames selects the top-level intersected frames
 *   without redundant nested children.
 * - Normal drag stops at component instance boundaries; holding `Cmd`/`Ctrl` (`deep: true`)
 *   descends into containers & instances to select the deepest intersecting elements.
 */
export function resolveMarqueeSelection(input: MarqueeSelectionInput): string[] {
  const marquee = normalizeMarqueeBox(input.start, input.current);
  if (marquee.width < 1 && marquee.height < 1) return [];

  const nodeRects = input.nodeRects ?? {};
  const rects = input.rects ?? {};
  const deep = Boolean(input.deep);

  const pcTree = input.pcTree;
  if (pcTree && pcTree.nodes.length > 0) {
    const topScope =
      input.scopeStack && input.scopeStack.length > 0
        ? input.scopeStack[input.scopeStack.length - 1]
        : null;
    let roots: readonly PcLayerNode[] = pcTree.nodes;
    if (topScope?.kind === 'component' && topScope.componentVirtId) {
      const scoped = findNodeById(pcTree.nodes, topScope.componentVirtId);
      if (scoped) {
        roots = [scoped];
      }
    }

    const hits: string[] = [];
    const seen = new Set<string>();
    const pushHit = (id: string) => {
      if (!seen.has(id)) {
        seen.add(id);
        hits.push(id);
      }
    };

    const collect = (nodes: readonly PcLayerNode[]): boolean => {
      let matchedAny = false;
      for (const node of nodes) {
        const box = lookupPcNodeBox(node, nodeRects, rects);
        const kids = node.children ?? [];
        const isInstance = node.kind === 'instance';

        if (!box) {
          // Virtual wrapper (e.g., document/scene/slot container without own rect): descend.
          if (kids.length > 0 && collect(kids)) {
            matchedAny = true;
          }
          continue;
        }

        if (!boxesIntersect(marquee, box)) {
          // Even if a container clips or has overflow children outside its own box, still check
          // children for frames/groups? Standard layout boxes contain children; skip when disjoint.
          continue;
        }

        const startInside = pointInBox(input.start, box);
        const canDescend = kids.length > 0 && (!isInstance || deep);

        if (startInside && canDescend) {
          // Started dragging inside a container: descend into its children so dragging inside a
          // frame or flex container selects the children inside it instead of the enclosing frame.
          // Leaf elements (or non-deep component instances) that happen to sit under `start` are
          // NOT skipped — they remain selectable when the marquee drags across them.
          if (collect(kids)) {
            matchedAny = true;
          }
          continue;
        }

        if (deep && canDescend) {
          const beforeLen = hits.length;
          const childMatched = collect(kids);
          if (childMatched || hits.length > beforeLen) {
            matchedAny = true;
            continue;
          }
        }

        // Select this node and prune its descendants to prevent noisy parent+child duplicates.
        pushHit(node.virtId);
        matchedAny = true;
      }
      return matchedAny;
    };

    collect(roots);
    return hits;
  }

  // Fallback for flat entity-based engines (e.g. Brushwork / Skin / custom canvas engines)
  if (input.entities && input.entities.length > 0) {
    const hits: string[] = [];
    const seen = new Set<string>();
    for (const ent of input.entities) {
      if (ent.isBackdrop) continue;
      if (boxesIntersect(marquee, ent.box) && !seen.has(ent.id)) {
        seen.add(ent.id);
        hits.push(ent.id);
      }
    }
    return hits;
  }

  return [];
}

export interface MultiSelectMoveItem {
  id: string;
  label: string;
  box: Box;
}

export interface MultiSelectMoveContext {
  manipulator: EngineSelectionManipulator | null;
  items: readonly MultiSelectMoveItem[];
  stageSize: Size;
  zoom: number;
  inspectorSections: readonly InspectorSection[];
  pcInterface?: PcGraphInterface | null;
  pcTree?: PcLayerTree | null;
  rects?: Readonly<Record<string, Box>>;
}

function buildItemCtx(
  item: MultiSelectMoveItem,
  ctx: MultiSelectMoveContext,
): SelectionManipulatorContext {
  return {
    entityId: item.id,
    entityLabel: item.label,
    box: item.box,
    stageSize: ctx.stageSize,
    zoom: ctx.zoom || 1,
    inspectorSections: ctx.inspectorSections,
    pcInterface: ctx.pcInterface,
    pcTree: ctx.pcTree,
    rects: ctx.rects as Record<string, Box> | undefined,
  };
}

/**
 * Returns true when at least one item in a multi-selection supports direct Move
 * (e.g., multiple marquee-selected artboards or positioned canvas entities).
 */
export function canMoveSelectedGroup(ctx: MultiSelectMoveContext): boolean {
  if (!ctx.manipulator || ctx.items.length < 2) return false;
  return ctx.items.some((item) => ctx.manipulator!.describeSelection(buildItemCtx(item, ctx)).canMove);
}

/**
 * Plan an atomic group move or arrow-key nudge across all movable items in a multi-selection.
 * Merges Paperclip `pcMutate` ops into a single transaction so Undo/Redo reverts the entire group
 * move in one step, and collects any engine control updates cleanly.
 */
export function planMultiSelectionMove(
  ctx: MultiSelectMoveContext,
  args: {
    dxWorld: number;
    dyWorld: number;
    mode: 'move' | 'nudge';
    coalesceKey?: string;
  },
): SelectionTransformPlan[] {
  if (!ctx.manipulator || ctx.items.length === 0) return [];
  if (Math.abs(args.dxWorld) < 1e-4 && Math.abs(args.dyWorld) < 1e-4) return [];

  const scale = Math.max(0.1, ctx.zoom || 1);
  const pcOps: PcMutationOp[] = [];
  const controlUpdates: Array<Extract<SelectionTransformPlan, { kind: 'controls' }>['updates'][number]> = [];
  let movedCount = 0;

  for (const item of ctx.items) {
    const itemCtx = buildItemCtx(item, ctx);
    const caps = ctx.manipulator.describeSelection(itemCtx);
    if (!caps.canMove) continue;

    const plan =
      args.mode === 'nudge'
        ? ctx.manipulator.planTransform(
            {
              kind: 'nudge',
              dxPx: args.dxWorld,
              dyPx: args.dyWorld,
              dxNorm: args.dxWorld / Math.max(1, ctx.stageSize.width),
              dyNorm: args.dyWorld / Math.max(1, ctx.stageSize.height),
            },
            itemCtx,
          )
        : ctx.manipulator.planTransform(
            {
              kind: 'move',
              dxScreen: args.dxWorld * scale,
              dyScreen: args.dyWorld * scale,
              phase: 'end',
              startBox: item.box,
              coalesceKey: args.coalesceKey ?? `group-move:${item.id}`,
            },
            itemCtx,
          );

    if (!plan) continue;
    movedCount += 1;
    if (plan.kind === 'pcMutate') {
      pcOps.push(...plan.ops);
    } else if (plan.kind === 'controls') {
      controlUpdates.push(...plan.updates);
    }
  }

  const plans: SelectionTransformPlan[] = [];
  if (pcOps.length > 0) {
    const verb = args.mode === 'nudge' ? 'Nudge' : 'Move';
    plans.push({
      kind: 'pcMutate',
      label: `${verb} ${movedCount} ${movedCount === 1 ? 'item' : 'items'}`,
      ops: pcOps,
    });
  }
  if (controlUpdates.length > 0) {
    plans.push({
      kind: 'controls',
      updates: controlUpdates,
    });
  }
  return plans;
}
