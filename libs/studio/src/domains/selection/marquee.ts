import type {
  Box,
  NodeRect,
  NodeRef,
  PcLayerNode,
  PcLayerTree,
  Point,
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
 * - Leaf elements (or non-deep component instances) under `start` remain selectable when dragged across.
 * - Dragging from empty canvas across artboards/frames selects the top-level intersected frames
 *   without redundant nested children.
 * - Holding `Cmd`/`Ctrl` (`deep: true`) descends into containers & instances to select deepest hits.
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
          if (kids.length > 0 && collect(kids)) {
            matchedAny = true;
          }
          continue;
        }

        if (!boxesIntersect(marquee, box)) {
          continue;
        }

        const startInside = pointInBox(input.start, box);
        const canDescend = kids.length > 0 && (!isInstance || deep);

        if (startInside && canDescend) {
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

        pushHit(node.virtId);
        matchedAny = true;
      }
      return matchedAny;
    };

    collect(roots);
    return hits;
  }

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

export interface SelectAllInput {
  pcTree?: PcLayerTree | null;
  selectedEntityIds?: readonly string[];
  scopeStack?: readonly EditingScope[];
  entities?: readonly { id: string; hidden?: boolean; isBackdrop?: boolean }[];
}

/**
 * Figma-grade context-aware Select All (`Cmd+A` / `Ctrl+A`):
 * - Nothing selected (or top-level artboards selected): selects all top-level frames in the active scope.
 * - Nested element selected: selects all siblings inside its parent container.
 * - All siblings already selected: steps up one level to select the parent's siblings, expanding
 *   progressively up to all top-level frames on repeated presses.
 * - Component Workshop scope: scopes to the active component's children.
 * - Non-Paperclip flat-entity engines: selects all visible non-backdrop entities.
 */
export function resolveSelectAllIds(input: SelectAllInput): string[] {
  const pcTree = input.pcTree;
  if (pcTree && pcTree.nodes.length > 0) {
    const topScope =
      input.scopeStack && input.scopeStack.length > 0
        ? input.scopeStack[input.scopeStack.length - 1]
        : null;

    let scopeRoots: readonly PcLayerNode[] = pcTree.nodes;
    if (topScope?.kind === 'component' && topScope.componentVirtId) {
      const scoped = findNodeById(pcTree.nodes, topScope.componentVirtId);
      if (scoped) {
        scopeRoots = scoped.children && scoped.children.length > 0 ? scoped.children : [scoped];
      }
    } else if (
      pcTree.nodes.length === 1 &&
      pcTree.nodes[0]!.isDocumentRoot &&
      pcTree.nodes[0]!.children &&
      pcTree.nodes[0]!.children.length > 0
    ) {
      scopeRoots = pcTree.nodes[0]!.children;
    }

    const rootIds = scopeRoots.map((n) => n.virtId);
    const currentIds = (input.selectedEntityIds ?? []).filter(Boolean);
    if (currentIds.length === 0) {
      return rootIds;
    }

    const parentByVirtId = new Map<string, PcLayerNode | null>();
    const nodeByVirtId = new Map<string, PcLayerNode>();
    const indexNodes = (nodes: readonly PcLayerNode[], parent: PcLayerNode | null) => {
      for (const n of nodes) {
        nodeByVirtId.set(n.virtId, n);
        parentByVirtId.set(n.virtId, parent);
        if (n.children && n.children.length > 0) {
          indexNodes(n.children, n);
        }
      }
    };
    indexNodes(scopeRoots, null);

    const primaryNode = nodeByVirtId.get(currentIds[0]!);
    if (!primaryNode) {
      return rootIds;
    }

    const parent = parentByVirtId.get(primaryNode.virtId) ?? null;
    const siblingNodes = parent ? (parent.children ?? []) : scopeRoots;
    const siblingIds = siblingNodes.map((n) => n.virtId);
    const siblingSet = new Set(siblingIds);

    const allInSameParent = currentIds.every((id) => siblingSet.has(id));
    if (!allInSameParent) {
      return rootIds;
    }

    const currentSet = new Set(currentIds);
    const allSiblingsSelected = siblingIds.every((id) => currentSet.has(id));
    if (!allSiblingsSelected) {
      return siblingIds;
    }

    if (parent) {
      const grandParent = parentByVirtId.get(parent.virtId) ?? null;
      const parentSiblings = grandParent ? (grandParent.children ?? []) : scopeRoots;
      return parentSiblings.map((n) => n.virtId);
    }

    return rootIds;
  }

  if (input.entities && input.entities.length > 0) {
    const out: string[] = [];
    const seen = new Set<string>();
    for (const ent of input.entities) {
      if (ent.hidden || ent.isBackdrop) continue;
      if (!seen.has(ent.id)) {
        seen.add(ent.id);
        out.push(ent.id);
      }
    }
    return out;
  }

  return [];
}

/** Build a canonical single-selection `NodeRef` for a resolved entity/node ID. */
export function buildSelectionNodeRef(args: {
  id: string;
  pcNode?: PcLayerNode | null;
  rectMeta?: NodeRect | null;
  targetId: string;
}): NodeRef {
  return {
    targetId: args.targetId,
    surfaceId: 'main',
    mountPath: [],
    runtimeId: args.rectMeta?.nodeId ?? args.id,
    virtId: args.pcNode?.virtId ?? args.id,
    sourceId: args.pcNode?.sourceId ?? args.rectMeta?.sourceId ?? args.id,
  };
}
