// Ergonomic `defineWebEngine()` builder for vibe-coded custom rendering engines.
// Compiles a ~40-line declarative spec into a full, fault-isolated `RenderEnginePlugin` with:
// - Automatic `.pc` scene node extraction (`scene.nodes`, `scene.byTag(...)`, `scene.tokens`)
// - DPR-aware `<canvas>` lifecycle + guarded `requestAnimationFrame` loop
// - Single write-back channel (`ctx.mutate(ops: PcMutationOp[])`)
// - Inferred `EngineCapabilities` + auto-synthesized `aiManifest` + schema-driven Inspector
// - Hot-reload state preservation via `snapshot()` / `restore(state)`!

import type {
  AuthoringHost,
  Box,
  CanvasToolSpec,
  ClockModel,
  DropActionSpec,
  DropSourceKind,
  EngineAiManifest,
  EngineCapabilities,
  EngineSelectionManipulator,
  GizmoSpec,
  HitCandidate,
  HitTestRequest,
  HitTestResult,
  PcLayerNode,
  PcMutationOp,
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  RendererFact,
  SelectionManipulatorContext,
  SelectionTransformGesture,
  SelectionTransformPlan,
  SignalBus,
  StageHost,
  StageInteractionHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import {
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

export interface WebEngineFrameContext<TState> {
  canvas: HTMLCanvasElement;
  ctx2d: CanvasRenderingContext2D | null;
  width: number;
  height: number;
  dpr: number;
  time: number;
  dt: number;
  /** Current Studio stage mode (`'design'` for scene editing, `'preview'` for interactive playback). */
  mode: WebEngineMode;
  scene: WebEngineScene;
  state: TState;
  signals?: SignalBus;
  /** Single canonical write-back channel: emit Paperclip AST mutations to the active `.pc` file. */
  mutate: (ops: PcMutationOp[]) => void;
}

export interface WebEnginePointerEvent {
  toolId: string;
  phase: 'down' | 'move' | 'up';
  x: number;
  y: number;
  shiftKey?: boolean;
  altKey?: boolean;
}

export interface WebEngineSpec<TState = Record<string, unknown>> {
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
  /** Optional explicit AI manifest (auto-synthesized from `schema` if omitted). */
  aiManifest?: EngineAiManifest;
  /** Initialize mutable engine state (called once per host instance, or hydrated via `restore`). */
  init?: (scene: WebEngineScene) => TState;
  /** Called whenever the `.pc` scene, tokens, drivers, or params change. */
  onSceneUpdate?: (scene: WebEngineScene, state: TState) => void;
  /** Called whenever Studio toggles between Design (`'design'`) and interactive Preview (`'preview'`) mode. */
  onModeChange?: (mode: WebEngineMode, scene: WebEngineScene, state: TState) => void;
  /** Render one frame to the managed `<canvas>`. */
  render: (frame: WebEngineFrameContext<TState>) => void;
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
  /** Declare whether a selected scene node supports direct canvas move/resize/scale in Design mode. */
  describeNodeTransform?: (
    node: WebEngineNode,
    scene: WebEngineScene,
    state: TState,
  ) => { canMove?: boolean; canResizeBox?: boolean; canScale?: boolean };
  /** Translate a direct canvas drag/resize/nudge gesture on a selected node into canonical `.pc` mutations. */
  planNodeTransform?: (
    gesture: SelectionTransformGesture,
    node: WebEngineNode,
    scene: WebEngineScene,
    state: TState,
    viewport: WebEngineViewport,
  ) => SelectionTransformPlan | null;
  /** Handle canvas tool pointer interactions (optional). */
  onPointer?: (ev: WebEnginePointerEvent, scene: WebEngineScene, state: TState, mutate: (ops: PcMutationOp[]) => void) => void;
  /** Return canvas gizmos for the selected node (optional). */
  getGizmos?: (nodeId: string, scene: WebEngineScene, state: TState) => GizmoSpec[];
  /** Handle a dropped media action (optional). */
  onDropAction?: (actionId: string, source: { palette?: string[]; filename?: string; dataUrl?: string }, scene: WebEngineScene, state: TState) => void;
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

export function buildWebEngineScene(
  payload: unknown,
  drivers: Record<string, number>,
  variants: Record<string, boolean | string>,
  params: Record<string, unknown>,
): WebEngineScene {
  const p = asRecord(payload);
  const nodes = extractNodesFromPayload(payload);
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
export function defineWebEngine<TState = Record<string, unknown>>(
  spec: WebEngineSpec<TState>,
): RenderEnginePlugin {
  const targetId = spec.targetId ?? (spec.schema ? getSchemaTargetId(spec.schema) : '');
  if (!targetId) {
    throw new Error('defineWebEngine() requires either `targetId` or `schema.id`.');
  }
  const label = spec.label ?? spec.schema?.label ?? targetId;
  const animate = spec.animate ?? true;
  const clockModel: ClockModel = spec.clockModel ?? (animate ? 'simulation' : 'static');
  const hasNodeBounds = typeof spec.getNodeBounds === 'function';

  const capabilities: EngineCapabilities = {
    targetId,
    label,
    surfaceKind: 'canvas',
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
    supportsTimeline: animate,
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

  let activeHostAccessor: {
    getScene: () => WebEngineScene;
    getState: () => TState;
    getViewport: () => WebEngineViewport;
  } | null = null;

  const selectionManipulator: EngineSelectionManipulator | undefined = spec.planNodeTransform
    ? {
        describeSelection(ctx) {
          if (!activeHostAccessor) {
            return { canMove: false, canResizeBox: false, canScale: false };
          }
          const scene = activeHostAccessor.getScene();
          const state = activeHostAccessor.getState();
          const node = resolveNodeForManipulator(scene, ctx);
          if (!node) {
            return { canMove: false, canResizeBox: false, canScale: false };
          }
          if (spec.describeNodeTransform) {
            const caps = spec.describeNodeTransform(node, scene, state);
            return {
              canMove: Boolean(caps.canMove),
              canResizeBox: Boolean(caps.canResizeBox),
              canScale: Boolean(caps.canScale),
            };
          }
          return { canMove: true, canResizeBox: false, canScale: false };
        },
        planTransform(gesture, ctx) {
          if (!activeHostAccessor) return null;
          const scene = activeHostAccessor.getScene();
          const state = activeHostAccessor.getState();
          const viewport = { ...activeHostAccessor.getViewport(), zoom: ctx.zoom || 1 };
          const node = resolveNodeForManipulator(scene, ctx);
          if (!node) return null;
          return spec.planNodeTransform!(gesture, node, scene, state, viewport);
        },
      }
    : undefined;

  return {
    targetId,
    capabilities,
    canvasTools: spec.tools,
    dropActions: spec.dropActions,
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
      let canvas: HTMLCanvasElement | null = null;
      let rafId = 0;
      let disposed = false;
      let startTime = 0;
      let lastTime = 0;
      let playing = true;
      let mode: WebEngineMode = 'design';
      let revision = 0;
      let cssWidth = 640;
      let cssHeight = 400;
      let currentDpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;

      const getViewport = (): WebEngineViewport => ({
        width: cssWidth,
        height: cssHeight,
        dpr: currentDpr,
      });

      const hostAccessor = {
        getScene: () => scene,
        getState: () => state,
        getViewport,
      };
      activeHostAccessor = hostAccessor;

      const emit = (fact: RendererFact) => {
        for (const l of listeners) l(fact);
      };

      const emitRects = () => {
        if (!spec.getNodeBounds || disposed) return;
        const rects = spec.getNodeBounds(scene, state, getViewport());
        emit({ kind: 'rectsUpdated', rects });
      };

      const mutate = (ops: PcMutationOp[]) => {
        if (ops.length === 0) return;
        emit({
          kind: 'pcMutationRequested',
          ops,
        } as unknown as RendererFact);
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
          renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
          emitRects();
        }
      });

      const renderOneFrame = (nowMs: number) => {
        if (disposed || !canvas) return;
        if (startTime === 0) startTime = nowMs;
        const dt = lastTime === 0 ? 1 / 60 : Math.min(0.1, Math.max(0, (nowMs - lastTime) / 1000));
        lastTime = nowMs;
        const dpr = currentDpr;
        const ctx2d = canvas.getContext('2d');
        spec.render({
          canvas,
          ctx2d,
          width: canvas.width,
          height: canvas.height,
          dpr,
          time: (nowMs - startTime) / 1000,
          dt,
          mode,
          scene,
          state,
          signals: ctx.signals,
          mutate,
        });
      };

      const scheduleFrame = () => {
        if (disposed || !canvas || !animate || !playing) return;
        if (typeof requestAnimationFrame !== 'function') return;
        rafId = requestAnimationFrame((nowMs) => {
          rafId = 0;
          if (disposed || !canvas) return;
          renderOneFrame(nowMs);
          scheduleFrame();
        });
      };

      let ownedCanvas = false;

      const mountTargetCanvas = (el: HTMLCanvasElement, w?: number, h?: number) => {
        currentDpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;
        const rect = el.getBoundingClientRect?.();
        cssWidth = Math.max(240, Math.round(w || rect?.width || el.clientWidth || 640));
        cssHeight = Math.max(180, Math.round(h || rect?.height || el.clientHeight || 400));
        el.width = Math.round(cssWidth * currentDpr);
        el.height = Math.round(cssHeight * currentDpr);
        canvas = el;
        lastTime = 0;
        emit({ kind: 'ready', scenes: [], sceneIndex: 0 } as unknown as RendererFact);
        renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
        emitRects();
        scheduleFrame();
      };

      const interaction: StageInteractionHost | undefined = spec.getNodeBounds
        ? {
            async hitTest(request: HitTestRequest): Promise<HitTestResult> {
              const bounds = spec.getNodeBounds!(scene, state, getViewport());
              const hits: Array<{ id: string; box: Box; area: number }> = [];
              for (const [id, box] of Object.entries(bounds)) {
                if (box.width <= 0 || box.height <= 0) continue;
                if (boxContains(box, request.point.x, request.point.y)) {
                  hits.push({ id, box, area: boxArea(box) });
                }
              }
              // Root -> deepest (largest -> smallest area)
              hits.sort((a, b) => b.area - a.area);
              const path: HitCandidate[] = hits.map(({ id, box }) => {
                const node = findWebEngineNode(scene.nodes, id);
                const displayLabel = node?.name
                  ? `${node.tag} ${node.name}`
                  : (node?.tag ?? id);
                return {
                  ref: {
                    targetId,
                    surfaceId: request.surfaceId,
                    mountPath: [],
                    runtimeId: id,
                    virtId: id,
                    sourceId: node?.sourceId ?? id,
                  },
                  label: displayLabel,
                  role: 'object',
                  selectable: true,
                  drillable: false,
                  overlays: [
                    {
                      id: `hit:${id}`,
                      shape: { kind: 'rect', box },
                      tone: request.intent === 'hover' ? 'hover' : 'selection',
                      label: displayLabel,
                    },
                  ],
                };
              });
              const target = path.length > 0 ? path[path.length - 1]! : null;
              return {
                requestId: request.requestId,
                revision,
                target,
                path,
              };
            },
          }
        : undefined;

      const authoring: AuthoringHost = {
        attachCanvasElement(_canvasId: SurfaceId, el: HTMLCanvasElement | null) {
          if (rafId && typeof cancelAnimationFrame === 'function') {
            cancelAnimationFrame(rafId);
            rafId = 0;
          }
          if (ownedCanvas) canvas?.remove();
          ownedCanvas = false;
          canvas = null;
          if (!el || disposed) return;
          mountTargetCanvas(el);
        },
        attachSurfaceElement(_surfaceId: SurfaceId, container: HTMLElement | null) {
          if (rafId && typeof cancelAnimationFrame === 'function') {
            cancelAnimationFrame(rafId);
            rafId = 0;
          }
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
        getGizmos: spec.getGizmos
          ? (nodeId: string) => spec.getGizmos!(nodeId, scene, state)
          : undefined,
        onToolPointer: spec.onPointer
          ? (ev) => {
              spec.onPointer!(ev, scene, state, mutate);
              if (!animate) renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            }
          : undefined,
        onDropAction: spec.onDropAction
          ? (actionId, source) => {
              spec.onDropAction!(
                actionId,
                source as { palette?: string[]; filename?: string; dataUrl?: string },
                scene,
                state,
              );
              if (!animate) renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            }
          : undefined,
      };

      const host: SnapshotCapableHost = {
        send(command: RendererCommand) {
          if (command.kind === 'mount') {
            currentDpr =
              command.dpr || (typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1);
            if (command.width > 0 && command.height > 0) {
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
            if (mode !== command.mode) {
              mode = command.mode;
              spec.onModeChange?.(mode, scene, state);
            }
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'setDriver' && typeof command.value === 'number') {
            drivers[command.driver] = command.value;
            scene = buildWebEngineScene(payload, drivers, variants, params);
            spec.onSceneUpdate?.(scene, state);
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'applyPayload') {
            revision += 1;
            payload = command.payload;
            scene = buildWebEngineScene(payload, drivers, variants, params);
            spec.onSceneUpdate?.(scene, state);
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'resize' && canvas) {
            currentDpr =
              command.dpr || (typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1);
            cssWidth = Math.max(1, command.width);
            cssHeight = Math.max(1, command.height);
            canvas.width = Math.max(1, Math.round(cssWidth * currentDpr));
            canvas.height = Math.max(1, Math.round(cssHeight * currentDpr));
            renderOneFrame(typeof performance !== 'undefined' ? performance.now() : 0);
            emitRects();
          } else if (command.kind === 'setPlaying') {
            playing = Boolean(command.playing);
            if (playing && animate && !rafId) {
              lastTime = 0;
              scheduleFrame();
            } else if (!playing && rafId && typeof cancelAnimationFrame === 'function') {
              cancelAnimationFrame(rafId);
              rafId = 0;
            }
          }
        },
        subscribe(listener) {
          listeners.add(listener);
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
          if (activeHostAccessor === hostAccessor) {
            activeHostAccessor = null;
          }
          unsubSignals?.();
          if (rafId && typeof cancelAnimationFrame === 'function') {
            cancelAnimationFrame(rafId);
            rafId = 0;
          }
          spec.dispose?.(state);
          if (ownedCanvas) canvas?.remove();
          ownedCanvas = false;
          canvas = null;
          listeners.clear();
        },
        authoring,
        ...(interaction ? { interaction } : {}),
      };

      return host;
    },
  };
}
