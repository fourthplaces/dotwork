// Universal, target-agnostic geometry & hit-test channel shared by all StageHost engines
// (Brushwork, GPU Skin, Native SwiftUI/Compose, HTML, Custom Web & GPU engines).
//
// Guarantees:
//  - Monotonic revision + mode epoch guard (stale async renders & cross-mode ghost boxes dropped).
//  - Viewport clipping & NaN/zero-area filtering (scrolled-off nodes never leak outside frames).
//  - Stable instance disambiguation (`nodeId` vs `sourceId` via `selectedRuntimeBySource`).
//  - Dual-cadence emission: `liveOnly: true` updates 60fps `observeSelection` overlays without
//    triggering React/Redux churn; `liveOnly: false` syncs Studio state (`rectsUpdated` + `nodeRectsUpdated`).
//  - Deterministic hit-test ranking (interactive children over outer frames/surfaces, smallest area, highest zOrder).

import type { InstanceRect, NodeRect, NodeRectRole } from './engine.ts';
import { clipBoxToViewport, type Box, type RectSpace } from './geom.ts';
import type {
  HitCandidate,
  HitCandidateRole,
  HitTestBoxRequest,
  HitTestBoxResult,
  HitTestRequest,
  HitTestResult,
  NodeRef,
  OverlayPrimitive,
} from './interaction.ts';
import type { RendererFact, SurfaceId } from './protocol.ts';

export type StageGeometryObserverUpdate = {
  surfaceId: SurfaceId;
  revision: number;
  frameId?: number;
  overlays: OverlayPrimitive[];
};

export type StageGeometryObserver = (update: StageGeometryObserverUpdate) => void;

export type StageGeometryChannelOptions = {
  targetId: string;
  space: RectSpace;
  emit: (fact: RendererFact) => void;
  /** Optional projection from the engine's declared `space` into stage CSS pixels (used by `'normalized'` engines). */
  toStageCssBox?: (box: Box) => Box;
  /** Optional surface ID default for `observeSelection` updates. */
  defaultSurfaceId?: SurfaceId;
};

export type StageGeometryCommit = {
  revision: number;
  epoch?: number;
  surfaceId?: SurfaceId;
  /** Optional stage/frame viewport to clip all committed nodes against. */
  viewport?: Box;
  nodes: readonly NodeRect[];
  instanceRects?: Record<string, InstanceRect[]>;
  /**
   * When `true`, updates the live in-memory spatial index and notifies `observeSelection`
   * subscribers at 60fps WITHOUT dispatching `rectsUpdated`/`nodeRectsUpdated` into Redux state.
   */
  liveOnly?: boolean;
  /** Whether to emit `nodeRectsUpdated` on non-live commits (defaults to `true`). */
  emitNodeRects?: boolean;
};

export type StageGeometryHitTestOptions = {
  /** Roles that should advertise `drillable: true` in `HitCandidate`. */
  drillableRoles?: readonly NodeRectRole[];
  /** Optional filter predicate (e.g. skip backdrops or locked overlays). */
  filter?: (node: NodeRect) => boolean;
};

export interface StageGeometryChannel {
  readonly targetId: string;
  readonly space: RectSpace;
  getEpoch(): number;
  getRevision(): number;
  /** Bump mode/file epoch, purge stale rects, notify `observeSelection` with empty overlays, and emit empty rects. */
  resetEpoch(surfaceId?: SurfaceId): number;
  /** Commit a fresh geometry snapshot. Returns `false` if stale (older epoch or older revision). */
  commit(snapshot: StageGeometryCommit): boolean;
  /** Pin a repeated `sourceId` to a specific rendered runtime `nodeId`. */
  selectRuntimeInstance(sourceId: string, runtimeId: string): boolean;
  /** Resolve a `NodeRect` by `nodeId` or `sourceId` (honoring pinned runtime instance). */
  getNode(id: string): NodeRect | undefined;
  /** Flat backwards-compatible `Record<string, Box>` map (keyed by both `nodeId` and pinned `sourceId`). */
  getFlatRects(): Record<string, Box>;
  /** Full structured `Record<string, NodeRect>` map keyed by unique `nodeId`. */
  getNodeRects(): Record<string, NodeRect>;
  /** Deterministic hit-test returning outermost -> tightest candidate path and `target`. */
  hitTest(request: HitTestRequest, opts?: StageGeometryHitTestOptions): HitTestResult;
  /** Deterministic marquee / rubber-band box hit-test over the live geometry spatial index. */
  hitTestBox(request: HitTestBoxRequest, opts?: StageGeometryHitTestOptions): HitTestBoxResult;
  /** Subscribe to live out-of-band selection overlays (`ToolsLayer` 60fps tracking). */
  observeSelection(refs: readonly NodeRef[], listener: StageGeometryObserver): () => void;
  /** Returns `true` when at least one `observeSelection` listener is active (lets engines skip idle 60fps measuring). */
  hasObservers(): boolean;
  /** Re-project and push overlays to `observeSelection` listeners (e.g. after resize). */
  notifyObservers(surfaceId?: SurfaceId): void;
  dispose(): void;
}

function rolePriority(role: NodeRectRole | undefined): number {
  switch (role) {
    case 'text':
      return 4;
    case 'slot':
      return 3;
    case 'object':
      return 2;
    case 'frame':
      return 1;
    case 'surface':
      return 0;
    default:
      return 2;
  }
}

export function createStageGeometryChannel(
  options: StageGeometryChannelOptions,
): StageGeometryChannel {
  const defaultSurfaceId: SurfaceId = options.defaultSurfaceId ?? 'main';
  let epoch = 0;
  let lastRevision = -1;
  let frameSeq = 0;
  let disposed = false;

  let nodesById: Record<string, NodeRect> = {};
  let flatRects: Record<string, Box> = {};
  const selectedRuntimeBySource = new Map<string, string>();
  const observers = new Set<{
    refs: readonly NodeRef[];
    listener: StageGeometryObserver;
  }>();

  const projectBox = (box: Box): Box => (options.toStageCssBox ? options.toStageCssBox(box) : box);

  const rebuildFlatRects = (): Record<string, Box> => {
    const out: Record<string, Box> = {};
    for (const [nodeId, node] of Object.entries(nodesById)) {
      out[nodeId] = node.bounds;
    }
    for (const [nodeId, node] of Object.entries(nodesById)) {
      const srcId = node.sourceId;
      if (!srcId || srcId === nodeId) continue;
      const preferred = selectedRuntimeBySource.get(srcId);
      if (preferred === nodeId || !(srcId in out)) {
        out[srcId] = node.bounds;
      }
    }
    return out;
  };

  const resolveNode = (id: string | null | undefined): NodeRect | undefined => {
    if (!id) return undefined;
    const direct = nodesById[id];
    if (direct) return direct;
    const preferredId = selectedRuntimeBySource.get(id);
    if (preferredId && nodesById[preferredId]) return nodesById[preferredId];
    for (const node of Object.values(nodesById)) {
      if (node.sourceId === id) return node;
    }
    return undefined;
  };

  const pushObservers = (surfaceId: SurfaceId = defaultSurfaceId) => {
    if (disposed || observers.size === 0) return;
    frameSeq += 1;
    for (const sub of observers) {
      const overlays: OverlayPrimitive[] = [];
      for (const ref of sub.refs) {
        const node =
          resolveNode(ref.runtimeId) ??
          resolveNode(ref.virtId) ??
          resolveNode(ref.sourceId);
        if (!node) continue;
        overlays.push({
          id: `geom-sel:${node.nodeId}`,
          tone: 'selection',
          shape: { kind: 'rect', box: projectBox(node.bounds) },
          label: node.label ?? node.sourceId,
        });
      }
      sub.listener({
        surfaceId: sub.refs[0]?.surfaceId ?? surfaceId,
        revision: Math.max(0, lastRevision),
        frameId: frameSeq,
        overlays,
      });
    }
  };

  return {
    targetId: options.targetId,
    space: options.space,

    getEpoch() {
      return epoch;
    },

    getRevision() {
      return Math.max(0, lastRevision);
    },

    resetEpoch(surfaceId = defaultSurfaceId) {
      epoch += 1;
      lastRevision = -1;
      nodesById = {};
      flatRects = {};
      selectedRuntimeBySource.clear();
      pushObservers(surfaceId);
      if (!disposed) {
        options.emit({ kind: 'rectsUpdated', rects: {} });
        options.emit({ kind: 'nodeRectsUpdated', rects: {} });
      }
      return epoch;
    },

    commit(snapshot: StageGeometryCommit): boolean {
      if (disposed) return false;
      const snapEpoch = snapshot.epoch ?? epoch;
      if (snapEpoch !== epoch) return false;
      if (snapshot.revision < lastRevision) return false;
      lastRevision = snapshot.revision;

      const nextNodes: Record<string, NodeRect> = {};
      for (const raw of snapshot.nodes) {
        if (!raw || !raw.nodeId) continue;
        const clipped = clipBoxToViewport(raw.bounds, snapshot.viewport);
        if (!clipped) continue;
        nextNodes[raw.nodeId] = {
          ...raw,
          sourceId: raw.sourceId || raw.nodeId,
          bounds: clipped,
        };
      }

      // Drop stale instance pins that no longer exist in this snapshot
      for (const [srcId, pinnedRuntimeId] of selectedRuntimeBySource.entries()) {
        if (!nextNodes[pinnedRuntimeId]) {
          selectedRuntimeBySource.delete(srcId);
        }
      }

      nodesById = nextNodes;
      flatRects = rebuildFlatRects();
      pushObservers(snapshot.surfaceId ?? defaultSurfaceId);

      if (!snapshot.liveOnly) {
        options.emit({ kind: 'rectsUpdated', rects: { ...flatRects } });
        if (snapshot.emitNodeRects !== false) {
          options.emit({ kind: 'nodeRectsUpdated', rects: { ...nodesById } });
        }
        if (snapshot.instanceRects) {
          options.emit({ kind: 'instanceRectsUpdated', instanceRects: snapshot.instanceRects });
        }
      }
      return true;
    },

    selectRuntimeInstance(sourceId: string, runtimeId: string): boolean {
      if (!sourceId || !runtimeId || !nodesById[runtimeId]) return false;
      if (selectedRuntimeBySource.get(sourceId) === runtimeId) return false;
      selectedRuntimeBySource.set(sourceId, runtimeId);
      flatRects = rebuildFlatRects();
      return true;
    },

    getNode(id: string) {
      return resolveNode(id);
    },

    getFlatRects() {
      return { ...flatRects };
    },

    getNodeRects() {
      return { ...nodesById };
    },

    hitTest(request: HitTestRequest, opts?: StageGeometryHitTestOptions): HitTestResult {
      const matches: Array<{ node: NodeRect; cssBox: Box; area: number; prio: number; z: number }> = [];
      for (const node of Object.values(nodesById)) {
        if (opts?.filter && !opts.filter(node)) continue;
        const cssBox = projectBox(node.bounds);
        if (
          cssBox.width <= 0 ||
          cssBox.height <= 0 ||
          request.point.x < cssBox.x ||
          request.point.x > cssBox.x + cssBox.width ||
          request.point.y < cssBox.y ||
          request.point.y > cssBox.y + cssBox.height
        ) {
          continue;
        }
        matches.push({
          node,
          cssBox,
          area: cssBox.width * cssBox.height,
          prio: rolePriority(node.role),
          z: node.zOrder ?? 0,
        });
      }

      // Outermost / lowest-priority first -> tightest interactive target last
      matches.sort((a, b) => {
        if (a.prio !== b.prio) return a.prio - b.prio;
        if (Math.abs(a.area - b.area) > 1) return b.area - a.area;
        const aDepth = a.node.instancePath?.length ?? 0;
        const bDepth = b.node.instancePath?.length ?? 0;
        if (aDepth !== bDepth) return aDepth - bDepth;
        if (a.z !== b.z) return a.z - b.z;
        return a.node.nodeId.localeCompare(b.node.nodeId);
      });

      const drillableSet = opts?.drillableRoles ? new Set(opts.drillableRoles) : null;
      const toHitRole = (r: NodeRectRole): HitCandidateRole =>
        r === 'text' ? 'object' : r;
      const path: HitCandidate[] = matches.map(({ node, cssBox }) => {
        const role = node.role ?? 'object';
        return {
          ref: {
            targetId: options.targetId,
            surfaceId: request.surfaceId,
            mountPath: [],
            runtimeId: node.nodeId,
            virtId: node.nodeId,
            sourceId: node.sourceId,
            ...(node.instancePath && node.instancePath.length > 0
              ? { instancePath: [...node.instancePath] }
              : {}),
          },
          label: node.label ?? node.sourceId,
          role: toHitRole(role),
          selectable: true,
          drillable: Boolean(drillableSet?.has(role)),
          overlays: [
            {
              id: `hit:${node.nodeId}`,
              shape: { kind: 'rect', box: cssBox },
              tone: request.intent === 'hover' ? 'hover' : 'selection',
              label: node.label ?? node.sourceId,
            },
          ],
        };
      });

      // Universal Figma / Paperclip instance-boundary selection contract (mirrors `html-host`):
      //  - `deep-select` (Cmd-click) or `deep: true` (e.g., AI comment mode): always pick deepest leaf candidate.
      //  - `drill-in` (double-click): step one level deeper from `currentSelection` in `path`.
      //  - `hover` / `select` (1-click): hitting internal shadow chrome of a component instance
      //    selects the outermost owning call-site instance unless `currentSelection` is already
      //    drilled inside that instance (in which case selection stays inside at `curDepth`).
      const deep = request.intent === 'deep-select' || Boolean(request.deep);
      let target = path.length > 0 ? path[path.length - 1]! : null;
      let steppedDrillIn = false;

      const normalizeRefId = (raw?: string | null): string => {
        if (!raw) return '';
        const afterScope = raw.includes('::') ? raw.slice(raw.indexOf('::') + 2) : raw;
        return afterScope.replace(/\./g, '/').replace(/@\d+(?=\/|$)/g, '');
      };

      const extractCurInstancePath = (): readonly string[] | null => {
        const sel = request.currentSelection;
        if (!sel) return null;
        if (sel.instancePath && sel.instancePath.length > 0) return sel.instancePath;
        const norm = normalizeRefId(sel.runtimeId || sel.virtId);
        if (norm.includes('/')) {
          const parts = norm.split('/').filter(Boolean);
          if (parts.length > 1) return parts.slice(0, -1);
        }
        return null;
      };

      if (request.intent === 'drill-in' && request.currentSelection && path.length > 0) {
        const curVirt = request.currentSelection.virtId;
        const curRuntime = request.currentSelection.runtimeId;
        const curSource = request.currentSelection.sourceId;
        const curNorm = normalizeRefId(curRuntime || curVirt);
        const curIdx = path.findIndex((c) => {
          if (
            (curVirt && c.ref.virtId === curVirt) ||
            c.ref.runtimeId === curRuntime ||
            (c.ref.virtId && c.ref.virtId === curRuntime)
          ) {
            return true;
          }
          if (curNorm && normalizeRefId(c.ref.runtimeId) === curNorm) return true;
          // Match sidebar selection (where runtimeId/sourceId has no `Frame::` prefix)
          if (
            (!c.ref.instancePath || c.ref.instancePath.length === 0) &&
            curSource &&
            c.ref.sourceId === curSource
          ) {
            return true;
          }
          return false;
        });
        if (curIdx >= 0 && curIdx < path.length - 1) {
          target = path[curIdx + 1]!;
          steppedDrillIn = true;
        }
      }
      if (
        !steppedDrillIn &&
        !deep &&
        target &&
        target.ref.instancePath &&
        target.ref.instancePath.length > 0
      ) {
        const deepestInstPath = target.ref.instancePath;
        const outerId = deepestInstPath[0]!;
        const scopeIdx = target.ref.runtimeId.indexOf('::');
        const scopePrefix = scopeIdx >= 0 ? target.ref.runtimeId.slice(0, scopeIdx + 2) : '';
        const outerInstance = path.find(
          (c) =>
            (!c.ref.instancePath || c.ref.instancePath.length === 0) &&
            (scopePrefix
              ? c.ref.runtimeId === `${scopePrefix}${outerId}`
              : c.ref.runtimeId === outerId || c.ref.sourceId === outerId),
        );
        if (outerInstance) {
          const curInstPath = extractCurInstancePath();
          const alreadyInsideOuter = Boolean(
            curInstPath && curInstPath.length > 0 && curInstPath[0] === outerId,
          );
          if (alreadyInsideOuter) {
            const curDepth = curInstPath!.length;
            if (deepestInstPath.length > curDepth) {
              const subCumPath = deepestInstPath.slice(0, curDepth + 1).join('/');
              const subId = deepestInstPath[curDepth]!;
              const subInstCand = path.find(
                (c) =>
                  c.ref.runtimeId === `${scopePrefix}${subCumPath}` ||
                  (c.ref.sourceId === subId && (c.ref.instancePath?.length ?? 0) === curDepth),
              );
              if (subInstCand) target = subInstCand;
            }
          } else {
            target = outerInstance;
          }
        }
      }
      if (
        (request.intent === 'select' || request.intent === 'deep-select') &&
        target?.ref.sourceId &&
        target.ref.runtimeId
      ) {
        const changed =
          selectedRuntimeBySource.get(target.ref.sourceId) !== target.ref.runtimeId;
        if (changed) {
          selectedRuntimeBySource.set(target.ref.sourceId, target.ref.runtimeId);
          flatRects = rebuildFlatRects();
          if (!disposed) {
            options.emit({ kind: 'rectsUpdated', rects: { ...flatRects } });
          }
        }
      }

      return {
        requestId: request.requestId,
        revision: Math.max(0, lastRevision),
        target,
        path,
      };
    },

    hitTestBox(
      request: HitTestBoxRequest,
      hitOpts?: StageGeometryHitTestOptions,
    ): HitTestBoxResult {
      const mx = Math.min(request.start.x, request.current.x);
      const my = Math.min(request.start.y, request.current.y);
      const mw = Math.abs(request.current.x - request.start.x);
      const mh = Math.abs(request.current.y - request.start.y);
      if (mw < 1 && mh < 1) {
        return { requestId: request.requestId, revision: Math.max(0, lastRevision), targets: [] };
      }

      const drillableSet = hitOpts?.drillableRoles ? new Set(hitOpts.drillableRoles) : null;
      const toHitRole = (r: NodeRectRole): HitCandidateRole => (r === 'text' ? 'object' : r);
      const deep = Boolean(request.deep);
      const matches: Array<{ node: NodeRect; cssBox: Box; area: number; zOrder: number }> = [];

      for (const node of Object.values(nodesById)) {
        if (node.role === 'surface') continue;
        if (hitOpts?.filter && !hitOpts.filter(node)) continue;
        if (!deep && node.instancePath && node.instancePath.length > 0) continue;
        const cssBox = projectBox(node.bounds);
        if (cssBox.width <= 0 || cssBox.height <= 0) continue;
        const intersects =
          mx <= cssBox.x + cssBox.width &&
          mx + mw >= cssBox.x &&
          my <= cssBox.y + cssBox.height &&
          my + mh >= cssBox.y;
        if (!intersects) continue;
        matches.push({
          node,
          cssBox,
          area: cssBox.width * cssBox.height,
          zOrder: node.zOrder ?? 0,
        });
      }

      // Exclude container frames that strictly enclose both `start` AND another matched item
      // so dragging inside an enclosing frame selects its children instead of the container.
      const filtered = matches.filter((m) => {
        const startInside =
          request.start.x >= m.cssBox.x &&
          request.start.x <= m.cssBox.x + m.cssBox.width &&
          request.start.y >= m.cssBox.y &&
          request.start.y <= m.cssBox.y + m.cssBox.height;
        if (!startInside) return true;
        const hasSmallerContainedMatch = matches.some(
          (other) =>
            other.node.nodeId !== m.node.nodeId &&
            other.area < m.area &&
            other.cssBox.x >= m.cssBox.x - 1 &&
            other.cssBox.y >= m.cssBox.y - 1 &&
            other.cssBox.x + other.cssBox.width <= m.cssBox.x + m.cssBox.width + 1 &&
            other.cssBox.y + other.cssBox.height <= m.cssBox.y + m.cssBox.height + 1,
        );
        return !hasSmallerContainedMatch;
      });

      // Deterministic visual order (top-left to bottom-right, then zOrder)
      filtered.sort((a, b) => a.cssBox.y - b.cssBox.y || a.cssBox.x - b.cssBox.x || a.zOrder - b.zOrder);

      const targets: HitCandidate[] = filtered.map(({ node, cssBox }) => {
        const role = node.role ?? 'object';
        return {
          ref: {
            targetId: options.targetId,
            surfaceId: request.surfaceId,
            mountPath: [],
            runtimeId: node.nodeId,
            virtId: node.nodeId,
            sourceId: node.sourceId,
            ...(node.instancePath && node.instancePath.length > 0
              ? { instancePath: [...node.instancePath] }
              : {}),
          },
          label: node.label ?? node.sourceId,
          role: toHitRole(role),
          selectable: true,
          drillable: Boolean(drillableSet?.has(role)),
          overlays: [
            {
              id: `hit:${node.nodeId}`,
              shape: { kind: 'rect', box: cssBox },
              tone: 'selection',
              label: node.label ?? node.sourceId,
            },
          ],
        };
      });

      return {
        requestId: request.requestId,
        revision: Math.max(0, lastRevision),
        targets,
      };
    },

    observeSelection(refs: readonly NodeRef[], listener: StageGeometryObserver): () => void {
      const entry = { refs, listener };
      observers.add(entry);
      pushObservers(refs[0]?.surfaceId ?? defaultSurfaceId);
      return () => {
        observers.delete(entry);
      };
    },

    hasObservers() {
      return observers.size > 0;
    },

    notifyObservers(surfaceId = defaultSurfaceId) {
      pushObservers(surfaceId);
    },

    dispose() {
      disposed = true;
      observers.clear();
      nodesById = {};
      flatRects = {};
      selectedRuntimeBySource.clear();
    },
  };
}
