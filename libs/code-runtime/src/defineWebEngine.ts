// Ergonomic `defineWebEngine()` builder for vibe-coded custom rendering engines.
// Compiles a ~40-line declarative spec into a full, fault-isolated `RenderEnginePlugin` with:
// - Automatic `.pc` scene node extraction (`scene.nodes`, `scene.byTag(...)`, `scene.tokens`)
// - DPR-aware `<canvas>` lifecycle + guarded `requestAnimationFrame` loop
// - Single write-back channel (`ctx.mutate(ops: PcMutationOp[])`)
// - Inferred `EngineCapabilities` + auto-synthesized `aiManifest` + schema-driven Inspector
// - Hot-reload state preservation via `snapshot()` / `restore(state)`!

import {
  createStageGeometryChannel,
  type AuthoringHost,
  type Box,
  type CanvasToolSpec,
  type ClockModel,
  type ComputedNodeState,
  type DropActionSpec,
  type DropSourceKind,
  type EngineAiManifest,
  type EngineCapabilities,
  type EngineExportFormat,
  type EngineExportResult,
  type EngineSelectionManipulator,
  type GizmoSpec,
  type HitCandidate,
  type HitTestRequest,
  type HitTestResult,
  type InspectorControlValue,
  type InspectorSection,
  type LayerNode,
  type NodeRect,
  type PcLayerNode,
  type PcMutationOp,
  type PlaytestStateSnapshot,
  type RenderEngineHostContext,
  type RenderEnginePlugin,
  type RendererCommand,
  type RendererFact,
  type SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
  SignalBus,
  StageHost,
  StageInteractionHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import {
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  getSchemaTargetId,
  synthesizeAiManifest,
  type EngineTargetSchema,
} from './schemaKit.ts';

export interface WebEngineNode {
  id: string;
  sourceId: string;
  tag: string;
  name?: string;
  args: Record<string, unknown>;
  styles: Record<string, unknown>;
  text?: string;
  children: WebEngineNode[];
}

export interface WebEngineScriptRef {
  src: string;
  target?: string;
  name?: string;
  args: Record<string, unknown>;
}

export interface WebEngineScene {
  /** Flattened root nodes from the compiled `.pc` payload. */
  nodes: WebEngineNode[];
  /** Live design tokens resolved from the `.pc` graph. */
  tokens: Record<string, unknown>;
  /** Current driver values (from `setDriver` commands or `SignalBus`). */
  drivers: Record<string, number>;
  /** Active variant states. */
  variants: Record<string, boolean | string>;
  /** Mount params passed from a parent component (if mounted cross-target). */
  params: Record<string, unknown>;
  /** Script declarations attached to compiled `.pc` components (if any). */
  scripts: WebEngineScriptRef[];
  /** Helper: find all nodes with a given tag recursively in document order. */
  byTag: (tag: string) => WebEngineNode[];
  /** Helper: find the first node with a given tag recursively. */
  firstTag: (tag: string) => WebEngineNode | undefined;
}

export type WebEngineMode = 'design' | 'preview';

export interface WebEngineViewport {
  /** Surface logical CSS pixel width. */
  width: number;
  /** Surface logical CSS pixel height. */
  height: number;
  dpr: number;
  /** Current Studio canvas zoom factor (1.0 at 100%, provided during transform gestures). */
  zoom?: number;
}

export interface WebEngineInput {
  /** Currently held keyboard `KeyboardEvent.code`s (only populated in Preview mode). */
  readonly keys: ReadonlySet<string>;
  /** Keys pressed since the previous frame (latched on keydown, drained each tick — never misses quick taps). */
  readonly justPressed: ReadonlySet<string>;
}

/**
 * Strictly decoupled Preview-only controller contract for `defineWebEngine()`.
 * Never instantiated, stepped, or given keyboard listeners in Design mode (`mode === 'design'`),
 * and cleanly torn down on exit from Preview or `resetSim`.
 */
export interface WebEngineController<TState, TRuntime> {
  /** Create fresh runtime state when entering Preview (or on Reset). Never called in Design mode. */
  create: (scene: WebEngineScene, state: TState) => TRuntime;
  /** Optional L1 hot-sync when `.pc` edits arrive while Preview is running. */
  onSceneUpdate?: (runtime: TRuntime, scene: WebEngineScene, state: TState) => void;
  /** Step one simulation frame with host-managed Preview input (never called in Design mode). */
  step: (
    runtime: TRuntime,
    scene: WebEngineScene,
    state: TState,
    dt: number,
    input: WebEngineInput,
    viewport: WebEngineViewport,
  ) => void;
  /** Clean up runtime resources (e.g. AudioContext) when leaving Preview or resetting. */
  dispose?: (runtime: TRuntime) => void;
}

export interface WebEngineFrameContext<TState, TRuntime = unknown> {
  canvas: HTMLCanvasElement;
  ctx2d: CanvasRenderingContext2D | null;
  width: number;
  height: number;
  dpr: number;
  time: number;
  dt: number;
  /** True when rendering an explicit `seek` or `captureFrames` timestamp (deterministic scrub frame). */
  isScrubbed?: boolean;
  /** Current Studio stage mode (`'design'` for scene editing, `'preview'` for interactive playback). */
  mode: WebEngineMode;
  scene: WebEngineScene;
  state: TState;
  /** Active Preview controller runtime (`null` in Design mode!). */
  runtime: TRuntime | null;
  signals?: SignalBus;
  /** Single canonical write-back channel: emit Paperclip AST mutations to the active `.pc` file. */
  mutate: (ops: PcMutationOp[], label?: string) => void;
  /** Request a coalesced repaint + bounds refresh (useful after async asset/font/image loads in static or Design mode). */
  invalidate: () => void;
}

export interface WebEngineDropSource {
  id?: string;
  kind?: DropSourceKind;
  filename?: string;
  url?: string;
  dataUrl?: string;
  text?: string;
  bytes?: Uint8Array;
  mimeType?: string;
  palette?: string[];
}

export interface WebEnginePointerEvent {
  toolId: string;
  phase: 'down' | 'move' | 'up';
  x: number;
  y: number;
  shiftKey?: boolean;
  altKey?: boolean;
}

export interface WebEngineSpec<TState = Record<string, unknown>, TRuntime = unknown> {
  /** Target ID declared in `.pc` (e.g. `"custom/watercolor"`). Optional if `schema.id` is provided. */
  targetId?: string;
  /** Human-readable label shown in Studio. Optional if `schema.label` is provided. */
  label?: string;
  /** Optional `schema.json` object — auto-wires Inspector controls and `aiManifest`! */
  schema?: EngineTargetSchema;
  /** Clock model (`"simulation"` if `animate: true`, otherwise `"static"`). */
  clockModel?: ClockModel;
  /** Whether to run a continuous `requestAnimationFrame` simulation loop (default: `true`). */
  animate?: boolean;
  /** Optional canvas tools contributed to Studio's toolbar. */
  tools?: readonly CanvasToolSpec[];
  /** Optional drop actions when media is dropped onto the canvas. */
  dropActions?: (kind: DropSourceKind) => DropActionSpec[];
  /** Optional production export & code preview formats surfaced in Studio's Code/Export drawer. */
  exportFormats?: readonly EngineExportFormat[];
  /** Optional explicit AI manifest (auto-synthesized from `schema` if omitted). */
  aiManifest?: EngineAiManifest;
  /** Initialize mutable visual state (called once per host instance, or hydrated via `restore`). */
  init?: (scene: WebEngineScene) => TState;
  /**
   * Optional decoupled Preview-only controller. Never created or ticked in Design mode;
   * automatically receives scoped Preview keyboard input and tears down cleanly on exit/reset.
   */
  controller?: WebEngineController<TState, TRuntime>;
  /** Called whenever the `.pc` scene, tokens, drivers, or params change. */
  onSceneUpdate?: (scene: WebEngineScene, state: TState) => void;
  /** Called whenever Studio toggles between Design (`'design'`) and interactive Preview (`'preview'`) mode. */
  onModeChange?: (mode: WebEngineMode, scene: WebEngineScene, state: TState) => void;
  /** Called whenever Studio or the Motion Filmstrip scrubs to a specific timestamp in seconds. */
  onSeek?: (timeSeconds: number, scene: WebEngineScene, state: TState) => void;
  /** Render one frame to the managed `<canvas>` (pure visual rendering). */
  render: (frame: WebEngineFrameContext<TState, TRuntime>) => void;
  /**
   * Return surface-local logical CSS pixel bounding boxes keyed by `node.sourceId` (or `node.id`).
   * Automatically synthesizes a universal `StageInteractionHost` (canvas hover, click-to-select,
   * selection outlines, and Layers-to-canvas sync) with zero Studio special cases.
   */
  getNodeBounds?: (
    scene: WebEngineScene,
    state: TState,
    viewport: WebEngineViewport,
  ) => Record<string, Box>;
  /** Declare whether a selected scene node supports direct canvas move/resize/scale/rotate in Design mode. */
  describeNodeTransform?: (
    node: WebEngineNode,
    scene: WebEngineScene,
    state: TState,
  ) => {
    canMove?: boolean;
    canResizeBox?: boolean;
    canScale?: boolean;
    canRotate?: boolean;
    rotationDeg?: number;
  };
  /** Translate a direct canvas drag/resize/nudge gesture on a selected node into canonical `.pc` mutations. */
  planNodeTransform?: (
    gesture: SelectionTransformGesture,
    node: WebEngineNode,
    scene: WebEngineScene,
    state: TState,
    viewport: WebEngineViewport,
  ) => SelectionTransformPlan | null;
  /** Handle canvas tool pointer interactions (optional). */
  onPointer?: (
    ev: WebEnginePointerEvent,
    scene: WebEngineScene,
    state: TState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => void;
  /** Return canvas gizmos for the selected node (optional). */
  getGizmos?: (nodeId: string, scene: WebEngineScene, state: TState) => GizmoSpec[];
  /**
   * Optional dynamic sub-layers inside an asset-backed node (e.g. imported Lottie, Rive, SVG, or
   * 3D scene layers). Studio merges these beneath their `parentId` in the Layers panel, makes them
   * clickable on canvas, and forwards their metadata into AI `focus`.
   */
  getLayers?: (
    scene: WebEngineScene,
    state: TState,
    viewport: WebEngineViewport,
  ) => LayerNode[];
  /** Handle visibility toggle on a virtual sub-layer (may lazily emit `.pc` mutations). */
  onToggleLayer?: (
    layerId: string,
    scene: WebEngineScene,
    state: TState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => void;
  /** Return curated Lego Inspector sections when a virtual sub-layer is selected. */
  onInspectLayer?: (
    layerId: string,
    scene: WebEngineScene,
    state: TState,
  ) => InspectorSection[];
  /** Handle an Inspector control edit on a virtual sub-layer (may lazily emit `.pc` mutations). */
  onLayerControl?: (
    layerId: string,
    controlId: string,
    value: InspectorControlValue,
    scene: WebEngineScene,
    state: TState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => boolean | void;
  /**
   * Handle universal on-canvas direct manipulation (move, scale, resize, arrow nudge) on a
   * virtual sub-layer whose `LayerNode.transformCaps` enables the gesture.
   */
  onLayerTransform?: (
    layerId: string,
    gesture: SelectionTransformGesture,
    scene: WebEngineScene,
    state: TState,
    viewport: WebEngineViewport,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => SelectionTransformPlan | null | void;
  /**
   * Optional live arg overrides merged into the primary schema element's Inspector controls so
   * Top Bar cues and live state changes stay 100% in sync with the Right Inspector on the same frame.
   */
  getPrimaryInspectorArgs?: (
    scene: WebEngineScene,
    state: TState,
  ) => Record<string, unknown>;
  /** Optional live computed properties keyed by selected node/virt ID in this engine's native schema units. */
  getComputedProperties?: (
    nodeIds: readonly string[],
    scene: WebEngineScene,
    state: TState,
  ) => Record<string, ComputedNodeState>;
  /** Optional playtest snapshot exposing interactive cues, states, or markers as stage pills. */
  getPlaytestState?: (
    scene: WebEngineScene,
    state: TState,
  ) => PlaytestStateSnapshot | null;
  /** Handle a stage playtest cue click (e.g. jump to a marker, camera bookmark, or state trigger). */
  onFireCue?: (
    cueId: string,
    scene: WebEngineScene,
    state: TState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => void;
  /** Handle a dropped media or asset action (optional; sync or async). */
  onDropAction?: (
    actionId: string,
    source: WebEngineDropSource,
    scene: WebEngineScene,
    state: TState,
    mutate: (ops: PcMutationOp[], label?: string) => void,
  ) => void | Promise<void>;
  /** Export a compiled production artifact or code preview for a declared `exportFormat`. */
  onExportArtifact?: (
    formatId: string,
    scene: WebEngineScene,
    state: TState,
  ) => EngineExportResult | Promise<EngineExportResult | null> | null;
  /** Serialize live simulation state before hot-reload disposal. */
  snapshot?: (state: TState) => unknown;
  /** Restore live simulation state into the newly reloaded engine instance. */
  restore?: (saved: unknown, state: TState) => TState | void;
  /** Optional cleanup hook when the surface is unmounted/disposed. */
  dispose?: (state: TState) => void;
}

/** Optional HMR snapshot hook attached to a StageHost created by `defineWebEngine`. */
export interface SnapshotCapableHost extends StageHost {
  snapshot?: () => unknown;
  restore?: (saved: unknown) => void;
}

// Module-level Preview keyboard focus coordinator so multiple mounted controller
// instances on the same page never collide on global key events (single active
// host receives keys immediately without requiring a click; with 2+ hosts,
// clicking or focusing a canvas routes keys exclusively to that instance).
const activePreviewControllerHosts = new Map<symbol, () => void>();
let focusedPreviewControllerHost: symbol | null = null;

function claimPreviewControllerFocus(id: symbol): void {
  if (!activePreviewControllerHosts.has(id)) return;
  if (focusedPreviewControllerHost === id) return;
  const prev = focusedPreviewControllerHost;
  focusedPreviewControllerHost = id;
  if (prev !== null) {
    activePreviewControllerHosts.get(prev)?.();
  }
}

function asRecord(v: unknown): Record<string, unknown> {
  return v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
}

function normalizeNode(raw: unknown, idx: number): WebEngineNode | null {
  const obj = asRecord(raw);
  const tag =
    (typeof obj.tag === 'string' && obj.tag) ||
    (typeof obj.kind === 'string' && obj.kind) ||
    (typeof obj.type === 'string' && obj.type) ||
    '';
  if (!tag) return null;
  const id =
    (typeof obj.id === 'string' && obj.id) ||
    (typeof obj.sourceId === 'string' && obj.sourceId) ||
    `node-${idx}`;
  const sourceId = (typeof obj.sourceId === 'string' && obj.sourceId) || id;
  const name = typeof obj.name === 'string' ? obj.name : undefined;
  const args = asRecord(obj.args ?? obj.props ?? obj.attrs);
  const styles = asRecord(obj.styles ?? obj.style);
  const text = typeof obj.text === 'string' ? obj.text : typeof obj.value === 'string' ? obj.value : undefined;
  const rawChildren = Array.isArray(obj.children) ? obj.children : [];
  const children: WebEngineNode[] = [];
  rawChildren.forEach((child, cIdx) => {
    const parsed = normalizeNode(child, cIdx);
    if (parsed) children.push(parsed);
  });
  return { id, sourceId, tag, name, args, styles, text, children };
}

function extractNodesFromPayload(payload: unknown): WebEngineNode[] {
  if (!payload || typeof payload !== 'object') return [];
  const p = payload as Record<string, unknown>;
  // 1. Direct `nodes` array or `root` object (GenericTargetPayload)
  if (Array.isArray(p.nodes)) {
    return p.nodes
      .map((n, i) => normalizeNode(n, i))
      .filter((n): n is WebEngineNode => n !== null);
  }
  if (p.root && typeof p.root === 'object') {
    const root = normalizeNode(p.root, 0);
    return root ? [root] : [];
  }
  // 2. Compiled `components` array (`[{ name, root }]`)
  if (Array.isArray(p.components)) {
    const out: WebEngineNode[] = [];
    p.components.forEach((comp, i) => {
      const c = asRecord(comp);
      const parsed = normalizeNode(c.root ?? c, i);
      if (parsed) out.push(parsed);
    });
    return out;
  }
  // 3. Single root element directly
  const single = normalizeNode(p, 0);
  return single ? [single] : [];
}

function collectByTag(nodes: WebEngineNode[], tag: string, out: WebEngineNode[]): void {
  for (const n of nodes) {
    if (n.tag === tag) out.push(n);
    if (n.children.length > 0) collectByTag(n.children, tag, out);
  }
}

function extractScriptsFromPayload(payload: unknown): WebEngineScriptRef[] {
  if (!payload || typeof payload !== 'object') return [];
  const p = payload as Record<string, unknown>;
  const out: WebEngineScriptRef[] = [];
  if (Array.isArray(p.components)) {
    for (const comp of p.components) {
      const c = asRecord(comp);
      if (Array.isArray(c.scripts)) {
        for (const sc of c.scripts) {
          const s = asRecord(sc);
          if (typeof s.src === 'string' && s.src.trim().length > 0) {
            out.push({
              src: s.src,
              target: typeof s.target === 'string' ? s.target : undefined,
              name: typeof s.name === 'string' ? s.name : undefined,
              args: asRecord(s.args),
            });
          }
        }
      }
    }
  }
  return out;
}

export function buildWebEngineScene(
  payload: unknown,
  drivers: Record<string, number>,
  variants: Record<string, boolean | string>,
  params: Record<string, unknown>,
): WebEngineScene {
  const p = asRecord(payload);
  const nodes = extractNodesFromPayload(payload);
  const scripts = extractScriptsFromPayload(payload);
  const tokens = asRecord(p.tokens);
  const mergedParams = { ...asRecord(p.params), ...params };
  const byTag = (tag: string): WebEngineNode[] => {
    const res: WebEngineNode[] = [];
    collectByTag(nodes, tag, res);
    return res;
  };
  return {
    nodes,
    tokens,
    drivers: { ...drivers },
    variants: { ...variants },
    params: mergedParams,
    scripts,
    byTag,
    firstTag: (tag: string) => byTag(tag)[0],
  };
}

function findWebEngineNode(nodes: WebEngineNode[], id: string): WebEngineNode | null {
  for (const n of nodes) {
    if (n.sourceId === id || n.id === id) return n;
    if (n.children.length > 0) {
      const hit = findWebEngineNode(n.children, id);
      if (hit) return hit;
    }
  }
  return null;
}

function findPcLayerNodeSourceId(nodes: readonly PcLayerNode[] | undefined, targetId: string): string | null {
  if (!nodes) return null;
  for (const n of nodes) {
    if (n.virtId === targetId || n.sourceId === targetId) {
      return n.sourceId ?? null;
    }
    if (n.children?.length) {
      const hit = findPcLayerNodeSourceId(n.children, targetId);
      if (hit) return hit;
    }
  }
  return null;
}

function resolveNodeForManipulator(
  scene: WebEngineScene,
  ctx: SelectionManipulatorContext,
): WebEngineNode | null {
  const direct = findWebEngineNode(scene.nodes, ctx.entityId);
  if (direct) return direct;
  const sourceId = findPcLayerNodeSourceId(ctx.pcTree?.nodes, ctx.entityId);
  if (sourceId) return findWebEngineNode(scene.nodes, sourceId);
  return null;
}

function boxArea(box: Box): number {
  return Math.max(0, box.width) * Math.max(0, box.height);
}

function boxContains(box: Box, x: number, y: number): boolean {
  return x >= box.x && x <= box.x + box.width && y >= box.y && y <= box.y + box.height;
}

/**
 * Define a custom web rendering engine with minimal boilerplate.
 * Automatically infers capabilities, manages DPR canvas + rAF, extracts `.pc` scene nodes,
 * wires `schema.json` Inspector + AI manifest, synthesizes universal `StageInteractionHost`
 * & `selectionManipulator` when `getNodeBounds` / `planNodeTransform` are provided,
 * and supports `snapshot()`/`restore()` across HMR.
 */
export function defineWebEngine<TState = Record<string, unknown>, TRuntime = unknown>(
  spec: WebEngineSpec<TState, TRuntime>,
): RenderEnginePlugin {
  const targetId = spec.targetId ?? (spec.schema ? getSchemaTargetId(spec.schema) : '');
  if (!targetId) {
    throw new Error('defineWebEngine() requires either `targetId` or `schema.id`.');
  }
  const label = spec.label ?? spec.schema?.label ?? targetId;
  const animate = spec.animate ?? true;
  const clockModel: ClockModel = spec.clockModel ?? (animate ? 'simulation' : 'static');
  const hasNodeBounds = typeof spec.getNodeBounds === 'function';
  const hiddenLayerTags = (spec.schema?.elements ?? [])
    .filter((el) => el.hiddenInLayers === true)
    .map((el) => (el.tag ?? el.name ?? '').trim())
    .filter(Boolean);

  const capabilities: EngineCapabilities = {
    targetId,
    label,
    surfaceKind: 'canvas',
    ...(hiddenLayerTags.length > 0 ? { hiddenLayerTags } : {}),
    ...(hasNodeBounds
      ? {
          rectSpace: 'world-px' as const,
          interaction: {
            hitTest: true,
            drillIn: false,
            geometryCadence: 'on-layout' as const,
            measurements: [],
            dropPlacements: [],
          },
        }
      : {}),
    clockModel,
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: animate || clockModel === 'scrubbable',
    supportsScenes: false,
    supportsDrivers: true,
    supportsCues: true,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: false,
    supportsBundleExport: false,
  };

  const aiManifest: EngineAiManifest | undefined =
    spec.aiManifest ?? (spec.schema ? synthesizeAiManifest(spec.schema) : undefined);

  const pcStyleSchema = spec.schema ? createSchemaPcStyleSchema(spec.schema) : undefined;

  type HostAccessor = {
    getScene: () => WebEngineScene;
    getState: () => TState;
    getViewport: () => WebEngineViewport;
    getLayers: () => LayerNode[];
    renderAndSync: () => void;
    mutate: (ops: PcMutationOp[], label?: string) => void;
  };
  const hostAccessors: HostAccessor[] = [];
  const getActiveHostAccessor = (): HostAccessor | null =>
    hostAccessors.length > 0 ? hostAccessors[hostAccessors.length - 1]! : null;

  const selectionManipulator: EngineSelectionManipulator | undefined =
    spec.planNodeTransform || spec.onLayerTransform
      ? {
          describeSelection(ctx) {
            const activeHostAccessor = getActiveHostAccessor();
            if (!activeHostAccessor) {
              return { canMove: false, canResizeBox: false, canScale: false, canRotate: false };
            }
            const scene = activeHostAccessor.getScene();
            const state = activeHostAccessor.getState();
            const node = resolveNodeForManipulator(scene, ctx);
            if (node && spec.planNodeTransform) {
              if (spec.describeNodeTransform) {
                const caps = spec.describeNodeTransform(node, scene, state);
                return {
                  canMove: Boolean(caps.canMove),
                  canResizeBox: Boolean(caps.canResizeBox),
                  canScale: Boolean(caps.canScale),
                  canRotate: Boolean(caps.canRotate),
                  ...(typeof caps.rotationDeg === 'number' && Number.isFinite(caps.rotationDeg)
                    ? { rotationDeg: caps.rotationDeg }
                    : {}),
                };
              }
              return { canMove: true, canResizeBox: false, canScale: false, canRotate: false };
            }
            if (spec.onLayerTransform) {
              const vLayer = activeHostAccessor.getLayers().find((l) => l.id === ctx.entityId);
              if (vLayer?.transformCaps) {
                return {
                  canMove: Boolean(vLayer.transformCaps.canMove),
                  canResizeBox: Boolean(vLayer.transformCaps.canResizeBox),
                  canScale: Boolean(vLayer.transformCaps.canScale),
                  canRotate: Boolean(vLayer.transformCaps.canRotate),
                  ...(typeof vLayer.rotationDeg === 'number' && Number.isFinite(vLayer.rotationDeg)
                    ? { rotationDeg: vLayer.rotationDeg }
                    : {}),
                };
              }
            }
            return { canMove: false, canResizeBox: false, canScale: false, canRotate: false };
          },
          planTransform(gesture, ctx) {
            const activeHostAccessor = getActiveHostAccessor();
            if (!activeHostAccessor) return null;
            const scene = activeHostAccessor.getScene();
            const state = activeHostAccessor.getState();
            const viewport = { ...activeHostAccessor.getViewport(), zoom: ctx.zoom || 1 };
            const node = resolveNodeForManipulator(scene, ctx);
            if (node && spec.planNodeTransform) {
              return spec.planNodeTransform(gesture, node, scene, state, viewport);
            }
            if (spec.onLayerTransform) {
              const vLayer = activeHostAccessor.getLayers().find((l) => l.id === ctx.entityId);
              if (vLayer) {
                const plan = spec.onLayerTransform(
                  vLayer.id,
                  gesture,
                  scene,
                  state,
                  viewport,
                  activeHostAccessor.mutate,
                );
                activeHostAccessor.renderAndSync();
                return plan ?? null;
              }
            }
            return null;
          },
        }
      : undefined;

  return {
    targetId,
    capabilities,
    canvasTools: spec.tools,
    dropActions: spec.dropActions,
    exportFormats: spec.exportFormats,
    aiManifest,
    pcStyleSchema,
    selectionManipulator,
    createHost(ctx: RenderEngineHostContext): SnapshotCapableHost {
      const listeners = new Set<(fact: RendererFact) => void>();
      const drivers: Record<string, number> = {};
      const variants: Record<string, boolean | string> = {
        ...(ctx.mount?.variants ?? {}),
      };
      const params: Record<string, unknown> = {
        ...(ctx.mount?.params ?? {}),
      };
      let payload: unknown = ctx.mount?.compiledPayload ?? ctx.initialPayload ?? null;
      let scene = buildWebEngineScene(payload, drivers, variants, params);
      let state: TState = spec.init ? spec.init(scene) : ({} as TState);
      let runtime: TRuntime | null = null;
      let canvas: HTMLCanvasElement | null = null;
      let rafId = 0;
      let invalidateRafId = 0;
      let disposed = false;
      let startTime = 0;
      let lastTime = 0;
      let scrubTimeSeconds: number | null = null;
      let playing = true;
      let mode: WebEngineMode = 'design';
      let revision = 0;
      let cssWidth = 640;
      let cssHeight = 400;
      let currentDpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;

      const controllerFocusId = Symbol('dw-preview-controller');
      const keys = new Set<string>();
      const justPressed = new Set<string>();
      let keysAttached = false;
      let detachCanvasFocusListeners: (() => void) | null = null;
      const CONTROLLER_PREVENT_KEYS = new Set([
        'ArrowUp',
        'ArrowDown',
        'ArrowLeft',
        'ArrowRight',
        'Space',
      ]);

      const clearKeys = () => {
        keys.clear();
        justPressed.clear();
      };

      const hasControllerFocus = (): boolean =>
        activePreviewControllerHosts.size <= 1 || focusedPreviewControllerHost === controllerFocusId;

      const isEditableTarget = (target: EventTarget | null): boolean => {
        if (!target || typeof target !== 'object') return false;
        const el = target as { tagName?: string; isContentEditable?: boolean };
        const tag = typeof el.tagName === 'string' ? el.tagName.toUpperCase() : '';
        return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable === true;
      };

      const onKeyDown = (e: KeyboardEvent) => {
        if (disposed || mode !== 'preview' || isEditableTarget(e.target) || !hasControllerFocus()) return;
        if (!e.repeat) justPressed.add(e.code);
        keys.add(e.code);
        if (CONTROLLER_PREVENT_KEYS.has(e.code)) {
          e.preventDefault();
        }
      };

      const onKeyUp = (e: KeyboardEvent) => {
        keys.delete(e.code);
      };

      const onWindowBlur = () => {
        clearKeys();
      };

      const attachPreviewKeys = () => {
        if (!spec.controller || keysAttached || typeof window === 'undefined') return;
        activePreviewControllerHosts.set(controllerFocusId, clearKeys);
        if (focusedPreviewControllerHost === null) {
          focusedPreviewControllerHost = controllerFocusId;
        }
        window.addEventListener('keydown', onKeyDown);
        window.addEventListener('keyup', onKeyUp);
        window.addEventListener('blur', onWindowBlur);
        keysAttached = true;
      };

      const detachPreviewKeys = () => {
        activePreviewControllerHosts.delete(controllerFocusId);
        if (focusedPreviewControllerHost === controllerFocusId) {
          focusedPreviewControllerHost = activePreviewControllerHosts.keys().next().value ?? null;
        }
        if (keysAttached && typeof window !== 'undefined') {
          window.removeEventListener('keydown', onKeyDown);
          window.removeEventListener('keyup', onKeyUp);
          window.removeEventListener('blur', onWindowBlur);
        }
        keysAttached = false;
        clearKeys();
      };

      const enterPreviewController = () => {
        if (!spec.controller) return;
        attachPreviewKeys();
        if (runtime === null) {
          try {
            runtime = spec.controller.create(scene, state);
          } catch (err) {
            detachPreviewKeys();
            throw err;
          }
        }
      };

      const exitPreviewController = () => {
        detachPreviewKeys();
        if (runtime !== null) {
          const prev = runtime;
          runtime = null;
          spec.controller?.dispose?.(prev);
        }
      };

      const resetPreviewController = () => {
        keys.clear();
        justPressed.clear();
        if (runtime !== null) {
          const prev = runtime;
          runtime = null;
          spec.controller?.dispose?.(prev);
        }
        if (mode === 'preview' && spec.controller) {
          runtime = spec.controller.create(scene, state);
        }
      };

      const shouldAnimateNow = (): boolean =>
        spec.controller ? animate && playing && mode === 'preview' : animate && playing;

      const stopRaf = () => {
        if (rafId && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        if (invalidateRafId && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(invalidateRafId);
          invalidateRafId = 0;
        }
      };

      const invalidate = () => {
        if (disposed || !canvas || rafId || invalidateRafId) return;
        if (typeof requestAnimationFrame === 'function') {
          invalidateRafId = requestAnimationFrame((nowMs) => {
            invalidateRafId = 0;
            if (disposed || !canvas) return;
            renderOneFrame(nowMs);
            emitRects();
          });
        } else {
          renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
          emitRects();
        }
      };

      const getViewport = (): WebEngineViewport => ({
        width: cssWidth,
        height: cssHeight,
        dpr: currentDpr,
      });

      const hostAccessor: HostAccessor = {
        getScene: () => scene,
        getState: () => state,
        getViewport,
        getLayers: () =>
          cachedLayers.length > 0
            ? cachedLayers
            : spec.getLayers
              ? spec.getLayers(scene, state, getViewport())
              : [],
        renderAndSync: () => {
          renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
          emitRects();
          emitInspectorForSelection(true);
        },
        mutate: (ops, label) => mutate(ops, label),
      };
      hostAccessors.push(hostAccessor);

      const emit = (fact: RendererFact) => {
        for (const l of listeners) l(fact);
      };

      let selectedLayerId: string | null = null;
      let lastLayersSig = '';
      let cachedLayers: LayerNode[] = [];
      let lastInspectorSig = '';
      let lastPlaytestSig = '';

      const emitPlaytest = (force = false) => {
        if (!spec.getPlaytestState || disposed) return;
        const playtest = spec.getPlaytestState(scene, state);
        if (!playtest) return;
        let sig = '';
        try {
          sig = JSON.stringify(playtest);
        } catch {
          sig = String(playtest.cues?.length ?? 0);
        }
        if (!force && sig === lastPlaytestSig) return;
        lastPlaytestSig = sig;
        emit({ kind: 'playtestSynced', playtest });
      };

      const emitLayers = (force = false) => {
        if (!spec.getLayers || disposed) return;
        const layers = spec.getLayers(scene, state, getViewport());
        cachedLayers = layers;
        let sig = '';
        try {
          sig = JSON.stringify(layers);
        } catch {
          sig = String(layers.length);
        }
        if (!force && sig === lastLayersSig) return;
        lastLayersSig = sig;
        emit({ kind: 'layersSynced', surfaceId: 'main', layers });
      };

      const findPrimarySchemaNode = (): WebEngineNode | null => {
        if (!spec.schema?.elements?.length || scene.nodes.length === 0) return null;
        const schemaTags = new Set(
          spec.schema.elements
            .map((e) => e.tag ?? e.name ?? '')
            .filter(Boolean),
        );
        const walk = (nodes: readonly WebEngineNode[]): WebEngineNode | null => {
          for (const n of nodes) {
            if (schemaTags.has(n.tag)) return n;
            if (n.children.length > 0) {
              const hit = walk(n.children);
              if (hit) return hit;
            }
          }
          return null;
        };
        return walk(scene.nodes);
      };

      const buildInspectorSectionsForCurrentSelection = (): InspectorSection[] => {
        if (selectedLayerId && spec.onInspectLayer) {
          const virtualSections = spec.onInspectLayer(selectedLayerId, scene, state);
          if (virtualSections.length > 0) return virtualSections;
        }
        if (!selectedLayerId && spec.schema) {
          const primary = findPrimarySchemaNode();
          if (primary) {
            const liveArgs = spec.getPrimaryInspectorArgs
              ? { ...primary.args, ...spec.getPrimaryInspectorArgs(scene, state) }
              : primary.args;
            return compileSchemaToControls(spec.schema, primary.tag, liveArgs);
          }
        }
        return [];
      };

      const emitInspectorForSelection = (force = false) => {
        if ((!spec.onInspectLayer && !spec.schema) || disposed) return;
        const sections = buildInspectorSectionsForCurrentSelection();
        let sig = '';
        try {
          sig = JSON.stringify(sections);
        } catch {
          sig = `${selectedLayerId ?? ''}:${sections.length}`;
        }
        if (!force && sig === lastInspectorSig) return;
        lastInspectorSig = sig;
        emit({ kind: 'inspectorUpdated', sections });
      };

      let geomRevision = 0;
      const geometry = createStageGeometryChannel({
        targetId,
        space: 'world-px',
        emit,
      });

      const commitBoundsToGeometry = (liveOnly: boolean) => {
        if (disposed) return;
        const vp = getViewport();
        const nodes: NodeRect[] = [];
        let z = 0;
        if (spec.getNodeBounds) {
          const raw = spec.getNodeBounds(scene, state, vp);
          for (const [id, box] of Object.entries(raw)) {
            const node = findWebEngineNode(scene.nodes, id);
            const virtualLayer =
              !node && cachedLayers.length > 0
                ? cachedLayers.find((l) => l.id === id) ?? null
                : null;
            const displayLabel = node?.name
              ? `${node.tag} ${node.name}`
              : (node?.tag ?? virtualLayer?.name ?? id);
            nodes.push({
              nodeId: id,
              sourceId: node?.sourceId ?? id,
              label: displayLabel,
              role: 'object',
              bounds: box,
              zOrder: z++,
            });
          }
        } else if (vp.width > 0 && vp.height > 0) {
          const primary = scene.nodes[0];
          const surfId = primary?.sourceId ?? targetId;
          nodes.push({
            nodeId: surfId,
            sourceId: surfId,
            label: primary?.name ?? spec.label ?? targetId,
            role: 'surface',
            bounds: { x: 0, y: 0, width: vp.width, height: vp.height },
            zOrder: 0,
          });
        }
        geometry.commit({
          revision: ++geomRevision,
          epoch: geometry.getEpoch(),
          nodes,
          liveOnly,
        });
      };

      const emitRects = () => {
        if (disposed) return;
        commitBoundsToGeometry(false);
        emitLayers();
        emitPlaytest();
        emitInspectorForSelection();
      };

      const mutate = (ops: PcMutationOp[], label?: string) => {
        if (ops.length === 0) return;
        emit({
          kind: 'pcMutationRequested',
          ops,
          ...(label ? { label } : {}),
        });
      };

      const unsubSignals = ctx.signals?.subscribe('*', () => {
        const snap = ctx.signals?.snapshot() ?? {};
        let changed = false;
        for (const [k, v] of Object.entries(snap)) {
          if (typeof v === 'number' && drivers[k] !== v) {
            drivers[k] = v;
            changed = true;
          }
        }
        if (changed) {
          scene = buildWebEngineScene(payload, drivers, variants, params);
          spec.onSceneUpdate?.(scene, state);
          if (runtime !== null) {
            spec.controller?.onSceneUpdate?.(runtime, scene, state);
          }
          renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
          emitRects();
        }
      });

      const renderOneFrame = (
        nowMs: number,
        explicitTimeSeconds?: number,
        allowControllerStep = false,
      ) => {
        if (disposed || !canvas) return;
        const isExplicitSeek = typeof explicitTimeSeconds === 'number' && Number.isFinite(explicitTimeSeconds);
        let dt = 0;
        let resolvedTime = 0;
        let isScrubbed = false;
        if (isExplicitSeek) {
          resolvedTime = Math.max(0, explicitTimeSeconds);
          isScrubbed = true;
        } else if (scrubTimeSeconds !== null && !playing) {
          resolvedTime = scrubTimeSeconds;
          isScrubbed = true;
        } else {
          if (startTime === 0) startTime = nowMs;
          if (allowControllerStep) {
            dt = lastTime === 0 ? 1 / 60 : Math.min(0.1, Math.max(0, (nowMs - lastTime) / 1000));
            lastTime = nowMs;
          }
          resolvedTime = Math.max(0, (nowMs - startTime) / 1000);
          if (allowControllerStep && mode === 'preview' && spec.controller && runtime !== null && playing) {
            spec.controller.step(runtime, scene, state, dt, { keys, justPressed }, getViewport());
            justPressed.clear();
          }
        }
        const dpr = currentDpr;
        const ctx2d = canvas.getContext('2d');
        spec.render({
          canvas,
          ctx2d,
          width: canvas.width,
          height: canvas.height,
          dpr,
          time: resolvedTime,
          dt,
          isScrubbed,
          mode,
          scene,
          state,
          runtime,
          signals: ctx.signals,
          mutate,
          invalidate,
        });
      };

      const scheduleFrame = () => {
        if (disposed || !canvas || !shouldAnimateNow()) return;
        if (typeof requestAnimationFrame !== 'function') return;
        rafId = requestAnimationFrame((nowMs) => {
          rafId = 0;
          if (disposed || !canvas) return;
          renderOneFrame(nowMs, undefined, true);
          if (spec.getNodeBounds && geometry.hasObservers()) {
            commitBoundsToGeometry(true);
          }
          scheduleFrame();
        });
      };

      let ownedCanvas = false;

      const mountTargetCanvas = (el: HTMLCanvasElement, w?: number, h?: number) => {
        detachCanvasFocusListeners?.();
        detachCanvasFocusListeners = null;
        currentDpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;
        const rect = el.getBoundingClientRect?.();
        cssWidth = Math.max(240, Math.round(w || rect?.width || el.clientWidth || 640));
        cssHeight = Math.max(180, Math.round(h || rect?.height || el.clientHeight || 400));
        el.width = Math.round(cssWidth * currentDpr);
        el.height = Math.round(cssHeight * currentDpr);
        canvas = el;
        if (spec.controller && typeof el.addEventListener === 'function') {
          if (typeof el.tabIndex === 'number' && el.tabIndex < 0) {
            el.tabIndex = 0;
          }
          const onClaimFocus = () => {
            if (!disposed && mode === 'preview') {
              claimPreviewControllerFocus(controllerFocusId);
            }
          };
          el.addEventListener('pointerdown', onClaimFocus);
          el.addEventListener('focus', onClaimFocus);
          detachCanvasFocusListeners = () => {
            el.removeEventListener('pointerdown', onClaimFocus);
            el.removeEventListener('focus', onClaimFocus);
          };
        }
        lastTime = 0;
        renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
        emitRects();
        scheduleFrame();
      };

      const interaction: StageInteractionHost = {
        async hitTest(request: HitTestRequest): Promise<HitTestResult> {
          if (spec.getNodeBounds) {
            commitBoundsToGeometry(true);
          }
          const res = geometry.hitTest(request);
          return { ...res, revision };
        },
        observeSelection(refs, listener) {
          return geometry.observeSelection(refs, listener);
        },
      };

      const authoring: AuthoringHost = {
        attachCanvasElement(_canvasId: SurfaceId, el: HTMLCanvasElement | null) {
          stopRaf();
          detachCanvasFocusListeners?.();
          detachCanvasFocusListeners = null;
          if (ownedCanvas) canvas?.remove();
          ownedCanvas = false;
          canvas = null;
          if (!el || disposed) return;
          mountTargetCanvas(el);
        },
        attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
          stopRaf();
          detachCanvasFocusListeners?.();
          detachCanvasFocusListeners = null;
          if (ownedCanvas) canvas?.remove();
          ownedCanvas = false;
          canvas = null;
          if (!container || disposed) return;
          if (typeof HTMLCanvasElement !== 'undefined' && container instanceof HTMLCanvasElement) {
            mountTargetCanvas(container);
            return;
          }
          container.textContent = '';
          const el = container.ownerDocument.createElement('canvas');
          el.style.width = '100%';
          el.style.height = '100%';
          el.style.display = 'block';
          const rect = container.getBoundingClientRect?.();
          container.appendChild(el);
          ownedCanvas = true;
          mountTargetCanvas(el, rect?.width, rect?.height);
        },
        toggleCanvasLayer: spec.onToggleLayer
          ? (_canvasId: string, layerId: string) => {
              spec.onToggleLayer!(layerId, scene, state, mutate);
              renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
              emitRects();
            }
          : undefined,
        setControl:
          spec.onLayerControl || spec.schema
            ? (controlId: string, value: InspectorControlValue, targetEntityId?: string | null) => {
                const target = targetEntityId ?? selectedLayerId;
                if (target && spec.onLayerControl) {
                  const handled = spec.onLayerControl(target, controlId, value, scene, state, mutate);
                  if (handled !== false) {
                    renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
                    emitRects();
                    emitInspectorForSelection(true);
                    return;
                  }
                }
                if (controlId.startsWith('schemaArg.') && pcStyleSchema) {
                  const primary = findPrimarySchemaNode();
                  if (primary?.sourceId) {
                    const argName = controlId.slice('schemaArg.'.length);
                    const ops = pcStyleSchema.buildMutations(controlId, value, {
                      elementId: primary.sourceId,
                    });
                    if (ops.length > 0) {
                      mutate(ops, `Set ${argName}`);
                    }
                    renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
                    emitRects();
                    emitInspectorForSelection(true);
                  }
                }
              }
            : undefined,
        getGizmos: spec.getGizmos
          ? (nodeId: string) => spec.getGizmos!(nodeId, scene, state)
          : undefined,
        onToolPointer: spec.onPointer
          ? (ev) => {
              spec.onPointer!(ev, scene, state, mutate);
              if (!shouldAnimateNow()) renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            }
          : undefined,
        exportArtifact: spec.onExportArtifact
          ? (formatId: string) => spec.onExportArtifact!(formatId, scene, state)
          : undefined,
        onDropAction: spec.onDropAction
          ? async (actionId, source) => {
              await spec.onDropAction!(actionId, source, scene, state, mutate);
              renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
              emitRects();
              emitInspectorForSelection(true);
            }
          : undefined,
      };

      const host: SnapshotCapableHost = {
        send(command: RendererCommand) {
          const resolveSafeDpr = (raw: unknown): number => {
            if (typeof raw === 'number' && Number.isFinite(raw) && raw > 0) {
              return Math.min(4, raw);
            }
            return typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;
          };
          if (command.kind === 'mount') {
            currentDpr = resolveSafeDpr(command.dpr);
            if (
              typeof command.width === 'number' &&
              Number.isFinite(command.width) &&
              command.width > 0 &&
              typeof command.height === 'number' &&
              Number.isFinite(command.height) &&
              command.height > 0
            ) {
              cssWidth = Math.max(1, command.width);
              cssHeight = Math.max(1, command.height);
              if (canvas) {
                canvas.width = Math.max(1, Math.round(cssWidth * currentDpr));
                canvas.height = Math.max(1, Math.round(cssHeight * currentDpr));
              }
            }
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'setMode') {
            scrubTimeSeconds = null;
            if (mode !== command.mode) {
              mode = command.mode;
              if (mode === 'preview') {
                playing = true;
                enterPreviewController();
                lastTime = 0;
              } else {
                exitPreviewController();
                if (!shouldAnimateNow()) stopRaf();
              }
              spec.onModeChange?.(mode, scene, state);
            }
            renderOneFrame(
              typeof performance !== 'undefined' ? performance.now() : 0,
              undefined,
              mode === 'preview',
            );
            emitRects();
            if (shouldAnimateNow() && !rafId) {
              lastTime = 0;
              scheduleFrame();
            }
          } else if (command.kind === 'resetSim') {
            resetPreviewController();
            startTime = 0;
            lastTime = 0;
            scrubTimeSeconds = null;
            if (mode === 'preview') playing = true;
            renderOneFrame(
              typeof performance !== 'undefined' ? performance.now() : 0,
              undefined,
              mode === 'preview',
            );
            emitRects();
            if (shouldAnimateNow() && !rafId) {
              scheduleFrame();
            }
          } else if (command.kind === 'setDriver' && typeof command.value === 'number') {
            drivers[command.driver] = command.value;
            scene = buildWebEngineScene(payload, drivers, variants, params);
            spec.onSceneUpdate?.(scene, state);
            if (runtime !== null) {
              spec.controller?.onSceneUpdate?.(runtime, scene, state);
            }
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'applyPayload') {
            revision += 1;
            payload = command.payload;
            // Reset transient beat overrides back to mount-provided base params so History Mode
            // scrubbing never bleeds stale per-beat controls across revisions.
            for (const k of Object.keys(params)) {
              if (!ctx.mount?.params || !(k in ctx.mount.params)) {
                delete params[k];
              }
            }
            scene = buildWebEngineScene(payload, drivers, variants, params);
            spec.onSceneUpdate?.(scene, state);
            if (runtime !== null) {
              spec.controller?.onSceneUpdate?.(runtime, scene, state);
            }
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'resize' && canvas) {
            currentDpr = resolveSafeDpr(command.dpr);
            if (typeof command.width === 'number' && Number.isFinite(command.width) && command.width > 0) {
              cssWidth = Math.max(1, command.width);
            }
            if (typeof command.height === 'number' && Number.isFinite(command.height) && command.height > 0) {
              cssHeight = Math.max(1, command.height);
            }
            canvas.width = Math.max(1, Math.round(cssWidth * currentDpr));
            canvas.height = Math.max(1, Math.round(cssHeight * currentDpr));
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'setPlaying') {
            const nextPlaying = Boolean(command.playing);
            const nowMs = typeof performance !== 'undefined' ? performance.now() : 0;
            if (!nextPlaying && playing) {
              // Capture elapsed playback time so resuming does not jump across the paused interval.
              if (scrubTimeSeconds === null && startTime !== 0) {
                scrubTimeSeconds = Math.max(0, (nowMs - startTime) / 1000);
              }
            } else if (nextPlaying && scrubTimeSeconds !== null) {
              startTime = nowMs - scrubTimeSeconds * 1000;
              scrubTimeSeconds = null;
            }
            playing = nextPlaying;
            if (shouldAnimateNow() && !rafId) {
              lastTime = 0;
              scheduleFrame();
            } else if (!shouldAnimateNow()) {
              stopRaf();
            }
          } else if (command.kind === 'seek') {
            const raw = Number(command.timeSeconds);
            const targetTime = Number.isFinite(raw) ? Math.max(0, raw) : 0;
            const nowMs = typeof performance !== 'undefined' ? performance.now() : 0;
            scrubTimeSeconds = targetTime;
            if (playing) {
              startTime = nowMs - targetTime * 1000;
              lastTime = nowMs;
            }
            spec.onSeek?.(targetTime, scene, state);
            renderOneFrame(nowMs, targetTime);
            emitRects();
            emitPlaytest(true);
          } else if (command.kind === 'inspectNode' || command.kind === 'inspectNodes') {
            if (spec.getComputedProperties) {
              const ids =
                command.kind === 'inspectNodes'
                  ? command.nodeIds
                  : command.nodeId
                    ? [command.nodeId]
                    : [];
              const byNodeId =
                ids.length > 0 ? spec.getComputedProperties(ids, scene, state) : {};
              emit({
                kind: 'computedBatchUpdated',
                byNodeId,
                selectionRev: command.selectionRev,
              });
            }
          } else if (command.kind === 'captureFrames') {
            const frames: string[] = [];
            const prevScrub = scrubTimeSeconds;
            const nowMs = typeof performance !== 'undefined' ? performance.now() : 0;
            const restoreTime =
              prevScrub !== null
                ? prevScrub
                : startTime !== 0
                  ? Math.max(0, (nowMs - startTime) / 1000)
                  : 0;
            const times = Array.isArray(command.times) ? command.times.slice(0, 120) : [];
            if (canvas && canvas.width > 0 && canvas.height > 0) {
              try {
                for (const t of times) {
                  const raw = Number(t);
                  const clamped = Number.isFinite(raw) ? Math.max(0, raw) : 0;
                  spec.onSeek?.(clamped, scene, state);
                  renderOneFrame(nowMs, clamped);
                  frames.push(canvas.toDataURL('image/png'));
                }
              } finally {
                try {
                  spec.onSeek?.(restoreTime, scene, state);
                  if (prevScrub !== null) {
                    renderOneFrame(nowMs, prevScrub);
                  } else {
                    renderOneFrame(nowMs);
                  }
                } catch {
                  // Ensure framesCaptured still emits even if restore throws
                }
              }
            }
            emit({ kind: 'framesCaptured', requestId: command.requestId, frames });
          } else if (command.kind === 'fireCue') {
            if (spec.onFireCue) {
              spec.onFireCue(command.cueId, scene, state, mutate);
              emit({ kind: 'cueFired', cueId: command.cueId, source: 'manual' });
              renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
              emitRects();
              emitPlaytest(true);
              emitInspectorForSelection(true);
            }
          } else if (command.kind === 'setHighlight') {
            selectedLayerId = command.entityIds?.[0] ?? null;
            emitInspectorForSelection();
          } else if (command.kind === 'setVariants') {
            for (const key of Object.keys(variants)) {
              delete variants[key];
            }
            Object.assign(variants, command.variants);
            scene = buildWebEngineScene(payload, drivers, variants, params);
            spec.onSceneUpdate?.(scene, state);
            if (runtime !== null) {
              spec.controller?.onSceneUpdate?.(runtime, scene, state);
            }
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          }
        },
        subscribe(listener) {
          listeners.add(listener);
          // Immediately replay current dynamic layers & playtest state to late subscribers
          // (e.g. Studio stageEngine attaching after initial mountTargetCanvas / applyPayload).
          if (!disposed && (scene.nodes.length > 0 || lastLayersSig || lastPlaytestSig)) {
            if (spec.getLayers) {
              const layers = spec.getLayers(scene, state, getViewport());
              cachedLayers = layers;
              listener({ kind: 'layersSynced', surfaceId: 'main', layers });
            }
            if (spec.getPlaytestState) {
              const playtest = spec.getPlaytestState(scene, state);
              if (playtest) {
                listener({ kind: 'playtestSynced', playtest });
              }
            }
            if (spec.onInspectLayer || spec.schema) {
              const sections = buildInspectorSectionsForCurrentSelection();
              if (sections.length > 0) {
                listener({ kind: 'inspectorUpdated', sections });
              }
            }
          }
          return () => listeners.delete(listener);
        },
        async captureFrame() {
          if (!canvas || canvas.width === 0 || canvas.height === 0) return null;
          return {
            dataUrl: canvas.toDataURL('image/png'),
            width: canvas.width,
            height: canvas.height,
            format: 'png',
          };
        },
        snapshot: spec.snapshot ? () => spec.snapshot!(state) : undefined,
        restore: spec.restore
          ? (saved: unknown) => {
              const next = spec.restore!(saved, state);
              if (next !== undefined) state = next;
              if (canvas) renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
              emitRects();
            }
          : undefined,
        dispose() {
          disposed = true;
          geometry.dispose();
          const idx = hostAccessors.indexOf(hostAccessor);
          if (idx >= 0) hostAccessors.splice(idx, 1);
          try {
            unsubSignals?.();
          } finally {
            stopRaf();
            try {
              exitPreviewController();
            } finally {
              try {
                spec.dispose?.(state);
              } finally {
                if (ownedCanvas) canvas?.remove();
                detachCanvasFocusListeners?.();
                detachCanvasFocusListeners = null;
                ownedCanvas = false;
                canvas = null;
                listeners.clear();
              }
            }
          }
        },
        authoring,
        ...(interaction ? { interaction } : {}),
      };

      return host;
    },
  };
}
