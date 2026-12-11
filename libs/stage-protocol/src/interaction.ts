// Target-agnostic canvas interaction, overlay, drop-target, cross-target compatibility,
// and bounded component-preview protocol. Zero DOM, zero HTML/CSS, zero WebGL/WebGPU deps.

import type { Box, Point } from './geom.ts';
import type { CapturedFrameResult, RenderEngineRegistry } from './engine.ts';
import type { SurfaceId } from './protocol.ts';

/** Scoped identity for any rendered node across surfaces, repeated instances, and nested `<Mount>`s. */
export type NodeRef = {
  targetId: string;
  surfaceId: SurfaceId;
  /** Source IDs of nested `<Mount>` boundaries from root to leaf. Empty at top level. */
  mountPath: readonly string[];
  /** Unique runtime identity within the surface (disambiguates repeated instances). */
  runtimeId: string;
  /** Canonical opaque virtual ID shared with Rust DesignerTree & HTML VDOM (never parse/split). */
  virtId?: string;
  /** Optional `.pc` AST provenance (non-unique across multiple instances). */
  sourceId?: string;
  /** Optional `.pc` file path owning `sourceId`. */
  sourceFile?: string;
  /** Optional call-site chain for instance-scoped override edits. */
  instancePath?: readonly string[];
  /** Optional defining component metadata when this node is a component instance root. */
  componentRef?: { file: string; name: string };
  /** For `slot` targets: declared slot name, lifecycle state, and owning instance `virtId`. */
  slotName?: string;
  slotState?: 'filled' | 'fallback' | 'empty' | 'unrendered';
  ownerVirtId?: string;
};

/** 3D coordinate vector for spatial3d targets (Three.js, WebGPU 3D, RealityKit). */
export type Vec3 = readonly [number, number, number];

/** Engine-agnostic 2D screen-projected geometry shape in surface-local logical CSS pixels. */
export type OverlayShape =
  | { kind: 'rect'; box: Box }
  | { kind: 'quad'; points: readonly [Point, Point, Point, Point] }
  | { kind: 'polyline'; points: readonly Point[]; closed?: boolean }
  | { kind: 'point'; x: number; y: number; radius?: number }
  | { kind: 'fullSurface' };

export type OverlayTone =
  | 'selection'
  | 'hover'
  | 'component'
  | 'slot'
  | 'drop'
  | 'measurement'
  | 'padding'
  | 'margin';

/** Declarative overlay primitive rendered agnostically by `ToolsLayer`. */
export type OverlayPrimitive = {
  id: string;
  shape: OverlayShape;
  tone: OverlayTone;
  label?: string;
  dashed?: boolean;
};

export type HitIntent = 'hover' | 'select' | 'deep-select' | 'drill-in';

export type HitCandidateRole =
  | 'surface'
  | 'frame'
  | 'container'
  | 'instance'
  | 'slot'
  | 'content'
  | 'ambient'
  | 'mount'
  | 'object';

export type HitCandidate = {
  ref: NodeRef;
  label: string;
  role: HitCandidateRole;
  selectable: boolean;
  drillable: boolean;
  overlays: OverlayPrimitive[];
};

export type HitTestRequest = {
  requestId: number;
  surfaceId: SurfaceId;
  /** Surface-local logical CSS pixels (origin top-left, y-down). */
  point: Point;
  intent: HitIntent;
  /** When true (e.g., AI comment mode), bypass component-instance and `<Mount>` boundaries to hit every nested element directly. */
  deep?: boolean;
  currentSelection?: NodeRef | null;
  currentScope?: NodeRef | null;
};

export type HitTestResult = {
  requestId: number;
  revision: number;
  frameId?: number;
  /** Engine-resolved winning candidate for the requested intent (null on empty backdrop). */
  target: HitCandidate | null;
  /** Root -> deepest candidate under `point` (used for breadcrumbs, cycling, and drill-in). */
  path: HitCandidate[];
  /** True when the engine itself handled a `drill-in` gesture internally (e.g. entering live stream). */
  handled?: boolean;
};

export type HitTestBoxRequest = {
  requestId: number;
  surfaceId: SurfaceId;
  /** Drag start point in surface-local logical CSS pixels (used for enclosing-container exclusion). */
  start: Point;
  /** Current/end drag point in surface-local logical CSS pixels. */
  current: Point;
  /** When true (Cmd/Ctrl held), drill through containers & component instances to deepest leaf hits. */
  deep?: boolean;
  /** Optional active editing scope (e.g. Component Workshop root ref). */
  currentScope?: NodeRef | null;
};

export type HitTestBoxResult = {
  requestId: number;
  revision: number;
  frameId?: number;
  /** Engine-resolved winning candidates intersected by the marquee box (ordered, hierarchy-pruned). */
  targets: HitCandidate[];
};

export type DropSource = {
  kind: 'component' | 'element' | 'asset';
  id: string;
  file?: string;
  name: string;
  target: 'any' | string;
  isPublic?: boolean;
  mountable?: boolean;
  /** Required for cross-target `<Mount>` so flex/stack layouts never collapse to 0x0. */
  intrinsicSize?: { width: number; height: number } | { aspectRatio: number };
};

export type DropPlacement =
  | { kind: 'inside'; owner: NodeRef; slot?: string }
  | { kind: 'before' | 'after'; owner: NodeRef; siblingSourceId: string }
  | { kind: 'spatial'; point: Point }
  | { kind: 'spatial3d'; position: Vec3; normal?: Vec3 }
  | { kind: 'attach'; anchor: NodeRef }
  | { kind: 'port'; owner: NodeRef; portId: string };

export type DropZoneSpec = {
  id: string;
  owner: NodeRef;
  slot?: string;
  /** Target ID of the engine owning this drop zone (may differ inside `<Mount>`). */
  targetId: string;
  acceptsTargets: readonly string[];
  acceptsChildMounts: boolean;
};

export type DropTarget = {
  id: string;
  label: string;
  surfaceId: SurfaceId;
  revision: number;
  zone: DropZoneSpec;
  placement: DropPlacement;
  overlays: OverlayPrimitive[];
  acceptance:
    | {
        status: 'accepted';
        composition: 'inline' | 'mount';
        /** Opaque token bound to source, target, placement, and document revision. */
        commitToken: string;
      }
    | {
        status: 'rejected';
        reason: string;
      };
};

export type DropCommitResult =
  | { ok: true; revision: number; selected?: NodeRef }
  | { ok: false; reason: 'stale' | 'incompatible' | 'compile-failed'; message: string };

/**
 * Engine-owned canvas interaction facet. Studio sends pointer intents and renders returned
 * `OverlayPrimitive`s — never inspecting target DOM, raycasting 3D scenes, or guessing units.
 */
export interface StageInteractionHost {
  hitTest(request: HitTestRequest): Promise<HitTestResult>;

  /**
   * Optional engine-owned marquee / rubber-band box hit-test. Engines that implement `hitTestBox`
   * answer rectangular selection queries directly from their live scene/DOM/spatial index so
   * Studio stays 100% target-agnostic across HTML, 3D, WebGPU, vector, and mounted child engines.
   */
  hitTestBox?(request: HitTestBoxRequest): Promise<HitTestBoxResult>;

  /** Fast per-frame overlay channel for animated targets (Brushwork/3D) — bypasses Redux/React. */
  observeSelection?(
    refs: readonly NodeRef[],
    listener: (update: {
      surfaceId: SurfaceId;
      revision: number;
      frameId?: number;
      overlays: OverlayPrimitive[];
    }) => void,
  ): () => void;

  /** Engine-owned spacing / box-model / spatial distance overlays (e.g. while holding Option/Alt). */
  measure?(request: {
    surfaceId: SurfaceId;
    from: NodeRef;
    to?: NodeRef | null;
  }): Promise<OverlayPrimitive[]>;

  /** Engine-owned drop-zone, slot, and placement resolution during drag-and-drop. */
  resolveDropTargets?(request: {
    requestId: number;
    surfaceId: SurfaceId;
    point: Point;
    source: DropSource;
    documentRevision: number;
  }): Promise<DropTarget[]>;

  /** Optional host-side atomic drop commit bound to a revisioned `commitToken`. */
  commitDrop?(request: {
    commitToken: string;
    expectedRevision: number;
  }): Promise<DropCommitResult>;
}

// ── Bounded Virtualized Component Preview Protocol ──────────────────────────

export type ComponentPreviewPolicy = {
  poster: 'static' | 'atTime' | 'settled';
  posterTime?: number;
  settleSteps?: number;
  cost: 'cheap' | 'gpu' | 'remote';
};

export type ComponentPreviewRequest = {
  componentId: string;
  file: string;
  name: string;
  targetId: string;
  compiledRevision: number;
  /** Hash of active tokens + global variants (`light`, `compact`) + theme environment. */
  environmentKey: string;
  variants?: Record<string, boolean>;
  width: number;
  height: number;
  dpr: number;
  mode: 'thumbnail' | 'focused';
  seed?: string;
  time?: number;
};

export type ComponentPreviewFrame = CapturedFrameResult & {
  revision: number;
  environmentKey: string;
};

export interface ComponentPreviewLease {
  update(request: ComponentPreviewRequest): void;
  release(): void;
}

export interface ComponentPreviewProvider {
  acquire(
    request: ComponentPreviewRequest,
    onFrame: (frame: ComponentPreviewFrame) => void,
  ): ComponentPreviewLease;
  dispose(): void;
}

// ── Pure Directional Cross-Target Compatibility ─────────────────────────────

export type DropCompatibilityDecision =
  | { ok: true; mode: 'inline' }
  | { ok: true; mode: 'mount'; childTarget: string }
  | { ok: false; reason: string };

/**
 * Pure, directional cross-target compatibility check evaluated against the actual drop zone
 * under the cursor (respecting nested `<Mount>` target boundaries).
 */
export function evaluateDropCompatibility(
  source: Pick<DropSource, 'target' | 'isPublic' | 'mountable' | 'intrinsicSize'>,
  zone: DropZoneSpec,
  registry: Pick<RenderEngineRegistry, 'get'>,
  options?: { portableVerifiedForTarget?: boolean },
): DropCompatibilityDecision {
  // 1. Portable `target any` components require compiler verification for the destination target.
  if (source.target === 'any') {
    if (options?.portableVerifiedForTarget === false) {
      return {
        ok: false,
        reason: `Component uses target-specific features unsupported by "${zone.targetId}".`,
      };
    }
    return { ok: true, mode: 'inline' };
  }

  // 2. Same-target inline composition.
  if (source.target === zone.targetId || zone.acceptsTargets.includes(source.target)) {
    return { ok: true, mode: 'inline' };
  }

  // 3. Cross-target composition requires explicit `<Mount>` support on BOTH parent & child.
  const hostPlugin = registry.get(zone.targetId);
  const childPlugin = registry.get(source.target);
  const explicitAllowList = hostPlugin?.capabilities.composition?.acceptsChildTargets;
  const hostAccepts =
    zone.acceptsChildMounts &&
    Boolean(hostPlugin?.capabilities.supportsChildMounts) &&
    (!explicitAllowList || explicitAllowList.length === 0 || explicitAllowList.includes(source.target));
  if (!hostAccepts) {
    return {
      ok: false,
      reason: `"${zone.targetId}" cannot host "${source.target}" components here.`,
    };
  }
  if (!childPlugin) {
    return {
      ok: false,
      reason: `No registered engine for "${source.target}".`,
    };
  }
  if (source.isPublic === false) {
    return {
      ok: false,
      reason: `Private "${source.target}" components must be marked public to mount across targets.`,
    };
  }
  const childMountable =
    source.mountable ?? Boolean(childPlugin.capabilities.composition?.mountable);
  if (!childMountable) {
    return {
      ok: false,
      reason: `"${source.target}" components are not mountable as child surfaces.`,
    };
  }
  if (!source.intrinsicSize && !childPlugin.capabilities.composition?.intrinsicAspect) {
    return {
      ok: false,
      reason: `Cross-target <Mount> requires an intrinsic size or aspect ratio to prevent 0x0 collapse.`,
    };
  }
  return { ok: true, mode: 'mount', childTarget: source.target };
}

/** Stable string key for a scoped `NodeRef`. */
export function nodeRefKey(ref: NodeRef): string {
  const mp = ref.mountPath.length > 0 ? `${ref.mountPath.join('/')}:` : '';
  return `${ref.targetId}@${ref.surfaceId}#${mp}${ref.runtimeId}`;
}
