// Ergonomic `defineGpuEngine()` builder for `portable-gpu` custom engines that execute
// identically on Apple Metal (MSL 2.4 + JavaScriptCore, zero WKWebView), WebGPU, and WebGL2.
//
// Design invariants:
// - Zero DOM globals inside `update(state, doc, dt, ctx)` (strict JSC no-JIT compatibility).
// - Zero per-frame GC allocation on the hot path: `update` writes directly into preallocated
//   `ctx.instances` (`Float32Array` + `DataView`) or `ctx.triangles` and returns instance/index count.
// - Fixed timestep + deterministic seeded Mulberry32 PRNG (`ctx.rng()`, matching `libs/spices/js/rng.js`).
// - Coalesced pointer/stylus ring buffer (`ctx.pointerSamples`) populated by `StageHost.pushPointerSamples`.
// - Shared single write-back channel (`PcMutationOp[]`), inferred capabilities, and `snapshot`/`restore` HMR.

import {
  createStageGeometryChannel,
  type Box,
  type DropActionSpec,
  type GizmoSpec,
  type HitTestRequest,
  type HitTestResult,
  type NodeRect,
  type PointerSample,
  type RenderEnginePlugin,
  type StageHost,
  type StageInteractionHost,
} from '@dotwork/stage-protocol';
import {
  buildWebEngineScene,
  type SnapshotCapableHost,
  type WebEngineScene,
} from './defineWebEngine.ts';
import {
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  getSchemaTargetId,
  type EngineTargetSchema,
} from './schemaKit.ts';

export type GpuInstanceFormat = 'f32' | 'f32x2' | 'f32x3' | 'f32x4' | 'unorm8x4' | 'u32';

export interface GpuInstanceFieldSpec {
  name: string;
  format: GpuInstanceFormat;
}

export type GpuBlendMode = 'none' | 'premultiplied-alpha' | 'additive' | 'multiply';
export type GpuLoadOp = 'clear' | 'load';
export type GpuResizePolicy = 'clear' | 'rescale';

export interface GpuPassManifest {
  id: string;
  wgsl: string;
  /** Optional compiled outputs attached by `dotwork-compiler` for bundled/native execution. */
  compiled?: {
    metalMsl?: string;
    glslEs300Vs?: string;
    glslEs300Fs?: string;
    glslVertexUboBlocks?: string[];
    glslFragmentUboBlocks?: string[];
    glslUsesFirstInstanceUniform?: boolean;
  };
  blend?: GpuBlendMode;
  /** Offscreen passes only (`load` preserves previous frames across draws & compatible HMR). */
  loadOp?: GpuLoadOp;
  /** Size expression such as `"canvas"` or `"canvas*0.5"`. */
  size?: string;
  onResize?: GpuResizePolicy;
  /** Strictly `"rgba16float"` when ping-pong feedback is enabled. */
  feedback?: 'rgba16float';
  /** True for the explicit final sRGB swapchain present copy pass. */
  isFinalPresent?: boolean;
  /** Optional geometry draw mode (`instanced-quads` default, or `indexed-triangles`). */
  drawMode?: 'instanced-quads' | 'indexed-triangles';
}

export interface GpuAssetTextureManifest {
  id: string;
  path: string;
  colorSpace?: 'srgb' | 'linear';
  filter?: 'linear' | 'nearest';
  wrap?: 'clamp' | 'repeat';
}

export interface GpuInstanceWriter {
  readonly capacity: number;
  readonly strideBytes: number;
  readonly buffer: ArrayBuffer;
  readonly f32: Float32Array;
  readonly u32: Uint32Array;
  readonly u8: Uint8Array;
  readonly view: DataView;
}

export interface GpuTriangleWriter {
  readonly maxVertices: number;
  readonly maxIndices: number;
  readonly vertices: Float32Array;
  readonly indices: Uint16Array;
  vertexCount: number;
  indexCount: number;
}

export interface GpuFrameContext {
  readonly width: number;
  readonly height: number;
  readonly dpr: number;
  readonly time: number;
  readonly frame: number;
  readonly dt: number;
  /** Current Studio stage mode (`'design'` vs `'preview'`). */
  readonly mode?: 'design' | 'preview';
  /** Deterministic seeded PRNG matching `libs/spices/js/rng.js` (0 <= x < 1). */
  readonly rng: () => number;
  /** Coalesced pointer/stylus samples captured since the previous fixed tick. */
  readonly pointerSamples: readonly PointerSample[];
  /** Preallocated zero-alloc per-instance vertex buffer view. */
  readonly instances: GpuInstanceWriter;
  /** Preallocated dynamic 2D indexed triangle buffer (for ribbons, vector paths, Lottie subsets). */
  readonly triangles: GpuTriangleWriter;
  /** Write std140 uniform floats for the current frame (offset in floats). */
  readonly setUniforms: (values: ArrayLike<number>) => void;
}

export interface PortableGpuWebGL2RunnerHandle {
  draw: (
    width: number,
    height: number,
    input: {
      frameUniformBytes: Uint8Array;
      paramsUniformBytes: Uint8Array;
      instanceBytes: Uint8Array;
      instanceCount: number;
    },
  ) => void;
  clearOffscreen?: () => void;
  dispose: () => void;
}

export type PortableGpuWebGL2RunnerFactory = (
  gl: WebGL2RenderingContext,
  passes: readonly GpuPassManifest[],
  layout: readonly GpuInstanceFieldSpec[],
  strideBytes: number,
) => PortableGpuWebGL2RunnerHandle;

/**
 * Register a default WebGL2 runner factory (e.g. `@dotwork/render-host/gpu`'s `PortableGpuWebGL2Runner`)
 * on `globalThis` so `oxc`-bundled `defineGpuEngine()` custom engines run their real compiled WGSL→GLSL ES 300
 * shaders inside Studio without coupling `@dotwork/code-runtime` directly to WebGL2.
 */
export function registerPortableGpuWebGL2RunnerFactory(
  factory: PortableGpuWebGL2RunnerFactory | null,
): void {
  const g = globalThis as Record<string, unknown>;
  g.__dotworkPortableGpuWebGL2RunnerFactory = factory;
}

export function getPortableGpuWebGL2RunnerFactory(): PortableGpuWebGL2RunnerFactory | null {
  const g = globalThis as Record<string, unknown>;
  const fn = g.__dotworkPortableGpuWebGL2RunnerFactory;
  return typeof fn === 'function' ? (fn as PortableGpuWebGL2RunnerFactory) : null;
}

export interface GpuEngineSpec<TState = Record<string, unknown>> {
  schema: EngineTargetSchema;
  instanceLayout?: GpuInstanceFieldSpec[];
  maxInstances?: number;
  maxTriangles?: number;
  fixedStepSecs?: number;
  seed?: number;
  passes: GpuPassManifest[];
  assets?: GpuAssetTextureManifest[];
  init?: (seed: number) => TState;
  /**
   * Pure zero-DOM simulation tick. Writes instances into `ctx.instances` (or triangles into
   * `ctx.triangles`) and returns the number of instances to draw this frame.
   */
  update: (state: TState, doc: WebEngineScene, dt: number, ctx: GpuFrameContext) => number;
  /** Optional custom GPU runner factory (e.g. `@dotwork/render-host/gpu`'s `PortableGpuWebGL2Runner`) for compiled passes. */
  createWebGL2Runner?: PortableGpuWebGL2RunnerFactory;
  /** Optional fallback 2D preview painter used when running in headless DOM/test environments without WebGL2/Metal. */
  fallbackPaint2d?: (
    ctx2d: CanvasRenderingContext2D,
    state: TState,
    doc: WebEngineScene,
    frame: GpuFrameContext,
    instanceCount: number,
  ) => void;
  bounds?: (doc: WebEngineScene, width: number, height: number) => Record<string, Box>;
  hitTest?: (x: number, y: number, doc: WebEngineScene, width: number, height: number) => string | null;
  getGizmos?: (selectedId: string | null, doc: WebEngineScene, width: number, height: number) => GizmoSpec[];
  dropActions?: DropActionSpec[];
  snapshot?: (state: TState) => unknown;
  restore?: (state: TState, saved: unknown) => void;
  dispose?: (state: TState) => void;
}

export interface PortableGpuDescriptor {
  runtime: 'portable-gpu';
  targetId: string;
  fixedStepSecs: number;
  seed: number;
  maxInstances: number;
  strideBytes: number;
  instanceLayout: GpuInstanceFieldSpec[];
  passes: GpuPassManifest[];
  assets: GpuAssetTextureManifest[];
  passLayoutSignature: string;
}

/** Deterministic Mulberry32 PRNG matching `libs/spices/js/rng.js` and Swift `DotworkGpuScriptHost`. */
export function createDeterministicRng(seed: number): () => number {
  let a = (seed >>> 0) || 0x9e3779b9;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function formatByteSize(fmt: GpuInstanceFormat): number {
  switch (fmt) {
    case 'f32':
    case 'unorm8x4':
    case 'u32':
      return 4;
    case 'f32x2':
      return 8;
    case 'f32x3':
      return 12;
    case 'f32x4':
      return 16;
  }
}

export function computeInstanceStride(layout: readonly GpuInstanceFieldSpec[]): number {
  let stride = 0;
  for (const field of layout) {
    stride += formatByteSize(field.format);
  }
  return stride;
}

export function computePassLayoutSignature(passes: readonly GpuPassManifest[]): string {
  return passes
    .map(
      (p) =>
        `${p.id}:${p.size ?? 'canvas'}:${p.feedback ?? 'none'}:${p.loadOp ?? 'clear'}:${p.blend ?? 'none'}:${p.isFinalPresent ? 'present' : 'offscreen'}`,
    )
    .join('|');
}

/**
 * Pure headless stepper for `defineGpuEngine` specs — usable both inside browsers,
 * inside macOS `JSC_useJIT=false jsc` benchmarks, and in Node unit tests (zero DOM!).
 */
export function createPortableGpuStepper<TState>(spec: GpuEngineSpec<TState>): {
  readonly descriptor: PortableGpuDescriptor;
  readonly state: TState;
  readonly instances: GpuInstanceWriter;
  readonly triangles: GpuTriangleWriter;
  readonly uniforms: Float32Array;
  pushPointerSamples: (samples: readonly PointerSample[]) => void;
  step: (
    doc: WebEngineScene,
    dt: number,
    width: number,
    height: number,
    dpr?: number,
  ) => { instanceCount: number; triangleIndexCount: number; frame: number; time: number };
  snapshot: () => unknown;
  restore: (saved: unknown) => void;
  dispose: () => void;
} {
  const layout = spec.instanceLayout ?? [];
  const strideBytes = Math.max(4, computeInstanceStride(layout));
  const maxInstances = Math.max(1, spec.maxInstances ?? 4096);
  const maxTriangles = Math.max(1, spec.maxTriangles ?? 2048);
  const fixedStepSecs = spec.fixedStepSecs ?? 1 / 60;
  const seed = spec.seed ?? 0x1337c0de;

  const instBuffer = new ArrayBuffer(maxInstances * strideBytes);
  const instances: GpuInstanceWriter = {
    capacity: maxInstances,
    strideBytes,
    buffer: instBuffer,
    f32: new Float32Array(instBuffer),
    u32: new Uint32Array(instBuffer),
    u8: new Uint8Array(instBuffer),
    view: new DataView(instBuffer),
  };

  const triangles: GpuTriangleWriter = {
    maxVertices: maxTriangles * 3,
    maxIndices: maxTriangles * 3,
    vertices: new Float32Array(maxTriangles * 3 * 4),
    indices: new Uint16Array(maxTriangles * 3),
    vertexCount: 0,
    indexCount: 0,
  };

  const uniforms = new Float32Array(64);
  const rng = createDeterministicRng(seed);
  const state = (spec.init ? spec.init(seed) : ({} as TState));
  const pendingSamples: PointerSample[] = [];
  let frame = 0;
  let time = 0;

  const descriptor: PortableGpuDescriptor = {
    runtime: 'portable-gpu',
    targetId: getSchemaTargetId(spec.schema),
    fixedStepSecs,
    seed,
    maxInstances,
    strideBytes,
    instanceLayout: layout,
    passes: spec.passes,
    assets: spec.assets ?? [],
    passLayoutSignature: computePassLayoutSignature(spec.passes),
  };

  return {
    descriptor,
    state,
    instances,
    triangles,
    uniforms,
    pushPointerSamples(samples) {
      for (const s of samples) {
        if (pendingSamples.length < 512) pendingSamples.push(s);
      }
    },
    step(doc, dt, width, height, dpr = 1) {
      const clampedDt = dt > 0 ? Math.min(dt, 0.25) : fixedStepSecs;
      time += clampedDt;
      frame += 1;
      triangles.vertexCount = 0;
      triangles.indexCount = 0;
      const batch = pendingSamples.length > 0 ? pendingSamples.splice(0, pendingSamples.length) : [];
      const ctx: GpuFrameContext = {
        width,
        height,
        dpr,
        time,
        frame,
        dt: clampedDt,
        rng,
        pointerSamples: batch,
        instances,
        triangles,
        setUniforms(values) {
          const n = Math.min(values.length, uniforms.length);
          for (let i = 0; i < n; i += 1) {
            uniforms[i] = values[i] ?? 0;
          }
        },
      };
      const rawCount = spec.update(state, doc, clampedDt, ctx);
      const instanceCount = Math.max(0, Math.min(maxInstances, Math.floor(rawCount || 0)));
      return {
        instanceCount,
        triangleIndexCount: triangles.indexCount,
        frame,
        time,
      };
    },
    snapshot() {
      return spec.snapshot ? spec.snapshot(state) : undefined;
    },
    restore(saved) {
      if (saved !== undefined) {
        spec.restore?.(state, saved);
      }
    },
    dispose() {
      spec.dispose?.(state);
    },
  };
}

/**
 * Author a `portable-gpu` custom rendering engine that runs natively on Apple Metal (via JSC),
 * WebGPU, and WebGL2, and plugs directly into Dotwork Studio's `RenderEngineRegistry`.
 */
export function defineGpuEngine<TState = Record<string, unknown>>(
  spec: GpuEngineSpec<TState>,
): RenderEnginePlugin & { readonly portableGpu: PortableGpuDescriptor } {
  const targetId = getSchemaTargetId(spec.schema);
  const label = spec.schema.label ?? targetId;
  const pcStyleSchema = createSchemaPcStyleSchema(spec.schema);
  const precompiledMap = (
    globalThis as {
      __dotworkPortableGpuPasses?: Record<string, Record<string, GpuPassManifest['compiled']>>;
    }
  ).__dotworkPortableGpuPasses?.[targetId];
  const resolvedPasses: GpuPassManifest[] = spec.passes.map((p) => {
    if (p.compiled?.glslEs300Vs && p.compiled?.glslEs300Fs) return p;
    const hit = precompiledMap?.[p.wgsl] ?? precompiledMap?.[p.id];
    return hit ? { ...p, compiled: hit } : p;
  });
  const descriptor: PortableGpuDescriptor = {
    runtime: 'portable-gpu',
    targetId,
    fixedStepSecs: spec.fixedStepSecs ?? 1 / 60,
    seed: spec.seed ?? 0x1337c0de,
    maxInstances: Math.max(1, spec.maxInstances ?? 4096),
    strideBytes: Math.max(4, computeInstanceStride(spec.instanceLayout ?? [])),
    instanceLayout: spec.instanceLayout ?? [],
    passes: resolvedPasses,
    assets: spec.assets ?? [],
    passLayoutSignature: computePassLayoutSignature(resolvedPasses),
  };

  const plugin: RenderEnginePlugin & { readonly portableGpu: PortableGpuDescriptor } = {
    targetId,
    portableGpu: descriptor,
    capabilities: {
      targetId,
      label,
      categoryLabel: 'Portable GPU Engine',
      surfaceKind: 'canvas',
      rectSpace: 'world-px',
      clockModel: 'simulation',
      ...(spec.bounds
        ? {
            interaction: {
              hitTest: true,
              drillIn: false,
              geometryCadence: 'on-layout' as const,
              measurements: [],
              dropPlacements: [],
            },
          }
        : {}),
      defaultEntryFile: 'scene.pc',
      supportsNodeRects: Boolean(spec.bounds),
      supportsComputedProps: false,
      supportsVariants: false,
      supportsTimeline: true,
      supportsScenes: false,
      supportsDrivers: true,
      supportsCues: false,
      supportsRollSweep: false,
      supportsCutout: false,
      supportsMultiSurface: false,
      supportsChildMounts: false,
      supportsBundleExport: true,
    },
    pcStyleSchema,
    createHost(): StageHost & SnapshotCapableHost {
      const stepper = createPortableGpuStepper(spec);
      let canvas: HTMLCanvasElement | null = null;
      let ownedCanvas: HTMLCanvasElement | null = null;
      let ownedContainer: HTMLElement | null = null;
      let ctx2d: CanvasRenderingContext2D | null = null;
      let glRunner: PortableGpuWebGL2RunnerHandle | null = null;
      const frameUniformScratch = new Float32Array(4);
      let width = 640;
      let height = 420;
      let dpr = 1;
      let playing = true;
      let mode: 'design' | 'preview' = 'design';
      let viewportZoom = 1;
      const syncCanvasPixelRendering = () => {
        if (!canvas) return;
        canvas.style.imageRendering = mode === 'design' && viewportZoom >= 1.5 ? 'pixelated' : '';
      };
      let revision = 0;
      let rafId: number | null = null;
      let disposed = false;
      let scene: WebEngineScene = buildWebEngineScene({}, {}, {}, {});
      const listeners = new Set<(fact: import('@dotwork/stage-protocol').RendererFact) => void>();

      const emit = (fact: import('@dotwork/stage-protocol').RendererFact) => {
        for (const fn of listeners) fn(fact);
      };

      const renderFrame = (dt: number) => {
        if (disposed) return;
        const stepRes = stepper.step(scene, dt, width, height, dpr);
        if (glRunner) {
          const pw = Math.max(1, Math.round(width * dpr));
          const ph = Math.max(1, Math.round(height * dpr));
          frameUniformScratch[0] = width;
          frameUniformScratch[1] = height;
          frameUniformScratch[2] = stepRes.time;
          frameUniformScratch[3] = dt > 0 ? dt : descriptor.fixedStepSecs;
          const byteLen = stepRes.instanceCount * stepper.instances.strideBytes;
          glRunner.draw(pw, ph, {
            frameUniformBytes: new Uint8Array(
              frameUniformScratch.buffer,
              frameUniformScratch.byteOffset,
              frameUniformScratch.byteLength,
            ),
            paramsUniformBytes: new Uint8Array(
              stepper.uniforms.buffer,
              stepper.uniforms.byteOffset,
              stepper.uniforms.byteLength,
            ),
            instanceBytes: stepper.instances.u8.subarray(0, byteLen),
            instanceCount: stepRes.instanceCount,
          });
        } else if (ctx2d && spec.fallbackPaint2d) {
          ctx2d.save();
          ctx2d.setTransform(dpr, 0, 0, dpr, 0, 0);
          spec.fallbackPaint2d(
            ctx2d,
            stepper.state,
            scene,
            {
              width,
              height,
              dpr,
              time: stepRes.time,
              frame: stepRes.frame,
              dt,
              mode,
              rng: createDeterministicRng(descriptor.seed + stepRes.frame),
              pointerSamples: [],
              instances: stepper.instances,
              triangles: stepper.triangles,
              setUniforms: () => {},
            },
            stepRes.instanceCount,
          );
          ctx2d.restore();
        }
        emit({
          kind: 'statsSampled',
          fps: Math.round(1 / Math.max(dt, 1 / 240)),
          instanceCount: stepRes.instanceCount,
        });
      };

      let geomRevision = 0;
      const geometry = createStageGeometryChannel({
        targetId,
        space: 'world-px',
        emit,
      });

      const commitGpuBounds = (liveOnly: boolean) => {
        if (disposed) return;
        const nodes: NodeRect[] = [];
        let z = 0;
        if (spec.bounds) {
          const raw = spec.bounds(scene, width, height);
          for (const [id, box] of Object.entries(raw)) {
            nodes.push({
              nodeId: id,
              sourceId: id,
              label: id,
              role: 'object',
              bounds: box,
              zOrder: z++,
            });
          }
        } else if (width > 0 && height > 0) {
          const primary = scene.nodes[0];
          const surfId = primary?.sourceId ?? targetId;
          nodes.push({
            nodeId: surfId,
            sourceId: surfId,
            label: primary?.name ?? spec.schema?.label ?? targetId,
            role: 'surface',
            bounds: { x: 0, y: 0, width, height },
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

      const isDocHidden = () => typeof document !== 'undefined' && Boolean(document.hidden);

      const scheduleTick = () => {
        if (
          disposed ||
          !playing ||
          isDocHidden() ||
          rafId !== null ||
          typeof requestAnimationFrame !== 'function'
        ) {
          return;
        }
        rafId = requestAnimationFrame(() => {
          rafId = null;
          if (disposed || !playing || isDocHidden()) return;
          renderFrame(descriptor.fixedStepSecs);
          if (spec.bounds && geometry.hasObservers()) {
            commitGpuBounds(true);
          }
          scheduleTick();
        });
      };

      const onVisibilityChange = () => {
        if (disposed) return;
        if (isDocHidden()) {
          if (rafId !== null && typeof cancelAnimationFrame === 'function') {
            cancelAnimationFrame(rafId);
            rafId = null;
          }
        } else if (playing) {
          scheduleTick();
        }
      };
      if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
        document.addEventListener('visibilitychange', onVisibilityChange);
      }

      const applyPayload = (payload: unknown) => {
        const rawTokens =
          payload && typeof payload === 'object' && 'tokens' in payload
            ? ((payload as { tokens?: Record<string, string> }).tokens ?? {})
            : {};
        scene = buildWebEngineScene(payload, {}, {}, rawTokens);
        glRunner?.clearOffscreen?.();
        const rootNode = scene.nodes[0];
        const sections = compileSchemaToControls(
          spec.schema,
          rootNode?.tag ?? null,
          rootNode?.args ?? {},
        );
        emit({ kind: 'inspectorUpdated', sections });
        commitGpuBounds(false);
        renderFrame(descriptor.fixedStepSecs);
      };

      const mountCanvas = (nextCanvas: HTMLCanvasElement, nextW?: number, nextH?: number, nextDpr?: number) => {
        canvas = nextCanvas;
        dpr = nextDpr || (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1);
        width = Math.max(1, nextW || nextCanvas.clientWidth || 640);
        height = Math.max(1, nextH || nextCanvas.clientHeight || 420);
        nextCanvas.width = Math.round(width * dpr);
        nextCanvas.height = Math.round(height * dpr);
        glRunner?.dispose();
        glRunner = null;
        ctx2d = null;
        const hasCompiledGlsl =
          resolvedPasses.length > 0 &&
          resolvedPasses.every((p) => Boolean(p.compiled?.glslEs300Vs && p.compiled?.glslEs300Fs));
        const runnerFactory = spec.createWebGL2Runner ?? getPortableGpuWebGL2RunnerFactory();
        if (hasCompiledGlsl && runnerFactory) {
          try {
            const gl = nextCanvas.getContext('webgl2', { preserveDrawingBuffer: true });
            if (gl) {
              glRunner = runnerFactory(
                gl,
                resolvedPasses,
                descriptor.instanceLayout,
                descriptor.strideBytes,
              );
            }
          } catch (err) {
            console.warn(`[dotwork] portable-gpu WebGL2 init failed for ${targetId}, falling back to 2D:`, err);
            glRunner = null;
          }
        }
        if (!glRunner) {
          ctx2d = nextCanvas.getContext('2d');
        }
        emit({ kind: 'ready', scenes: [], sceneIndex: 0 } as unknown as import('@dotwork/stage-protocol').RendererFact);
        syncCanvasPixelRendering();
        renderFrame(descriptor.fixedStepSecs);
        commitGpuBounds(false);
        scheduleTick();
      };

      const interaction: StageInteractionHost = {
        async hitTest(request: HitTestRequest): Promise<HitTestResult> {
          return geometry.hitTest(request);
        },
        async hitTestBox(request) {
          return geometry.hitTestBox(request);
        },
        observeSelection(refs, listener) {
          return geometry.observeSelection(refs, listener);
        },
      };

      const host: StageHost & SnapshotCapableHost = {
        send(cmd) {
          switch (cmd.kind) {
            case 'mount': {
              dpr = typeof cmd.dpr === 'number' && Number.isFinite(cmd.dpr) && cmd.dpr > 0 ? Math.min(4, cmd.dpr) : 1;
              width = typeof cmd.width === 'number' && Number.isFinite(cmd.width) && cmd.width > 0 ? Math.max(1, cmd.width) : 640;
              height = typeof cmd.height === 'number' && Number.isFinite(cmd.height) && cmd.height > 0 ? Math.max(1, cmd.height) : 420;
              if (canvas) {
                canvas.width = Math.max(1, Math.round(width * dpr));
                canvas.height = Math.max(1, Math.round(height * dpr));
              }
              renderFrame(descriptor.fixedStepSecs);
              commitGpuBounds(false);
              scheduleTick();
              return;
            }
            case 'resize': {
              if (typeof cmd.width === 'number' && Number.isFinite(cmd.width) && cmd.width > 0) {
                width = Math.max(1, cmd.width);
              }
              if (typeof cmd.height === 'number' && Number.isFinite(cmd.height) && cmd.height > 0) {
                height = Math.max(1, cmd.height);
              }
              if (typeof cmd.dpr === 'number' && Number.isFinite(cmd.dpr) && cmd.dpr > 0) {
                dpr = Math.min(4, cmd.dpr);
              }
              if (canvas) {
                canvas.width = Math.max(1, Math.round(width * dpr));
                canvas.height = Math.max(1, Math.round(height * dpr));
              }
              renderFrame(0);
              commitGpuBounds(false);
              return;
            }
            case 'applyPayload': {
              revision += 1;
              applyPayload(cmd.payload);
              return;
            }
            case 'setMode': {
              mode = cmd.mode;
              syncCanvasPixelRendering();
              renderFrame(0);
              commitGpuBounds(false);
              return;
            }
            case 'setViewport': {
              if (
                typeof cmd.zoom === 'number' &&
                Number.isFinite(cmd.zoom) &&
                cmd.zoom > 0
              ) {
                viewportZoom = cmd.zoom;
                syncCanvasPixelRendering();
              }
              return;
            }
            case 'setPlaying': {
              playing = cmd.playing;
              if (playing && rafId === null) scheduleTick();
              return;
            }
            case 'setControl': {
              const rootNode = scene.nodes[0];
              if (rootNode) {
                rootNode.args[cmd.controlId] = cmd.value;
                renderFrame(0);
              }
              return;
            }
            default:
              return;
          }
        },
        authoring: {
          attachCanvasElement(_canvasId, el) {
            if (!el) return;
            mountCanvas(el);
          },
          attachSurfaceElement(_surfaceId, el) {
            if (ownedCanvas && ownedContainer && ownedCanvas.parentElement === ownedContainer) {
              ownedCanvas.remove();
            }
            ownedCanvas = null;
            ownedContainer = null;
            if (!el) return;
            if (typeof HTMLCanvasElement !== 'undefined' && el instanceof HTMLCanvasElement) {
              mountCanvas(el);
            } else if (typeof document !== 'undefined') {
              const doc = el.ownerDocument ?? document;
              const c = doc.createElement('canvas');
              c.style.width = '100%';
              c.style.height = '100%';
              c.style.display = 'block';
              el.appendChild(c);
              ownedCanvas = c;
              ownedContainer = el;
              mountCanvas(c, el.clientWidth || 640, el.clientHeight || 420);
            }
          },
          setControl(controlId, value) {
            const rootNode = scene.nodes[0];
            if (rootNode) {
              rootNode.args[controlId] = value;
              renderFrame(0);
            }
          },
        },
        applyDocument(doc) {
          applyPayload(doc);
        },
        setControl(controlId, value) {
          const rootNode = scene.nodes[0];
          if (rootNode) {
            rootNode.args[controlId] = value;
            renderFrame(0);
          }
        },
        pushPointerSamples(samples) {
          stepper.pushPointerSamples(samples);
        },
        subscribe(fn) {
          listeners.add(fn);
          return () => listeners.delete(fn);
        },
        async captureFrame() {
          if (!canvas || typeof canvas.toDataURL !== 'function') return null;
          return {
            format: 'png',
            mimeType: 'image/png',
            dataUrl: canvas.toDataURL('image/png'),
            width: canvas.width,
            height: canvas.height,
          };
        },
        snapshot() {
          return stepper.snapshot();
        },
        restore(saved) {
          stepper.restore(saved);
          renderFrame(0);
        },
        dispose() {
          disposed = true;
          if (typeof document !== 'undefined' && typeof document.removeEventListener === 'function') {
            document.removeEventListener('visibilitychange', onVisibilityChange);
          }
          if (rafId !== null && typeof cancelAnimationFrame === 'function') {
            cancelAnimationFrame(rafId);
            rafId = null;
          }
          glRunner?.dispose();
          glRunner = null;
          if (ownedCanvas && ownedContainer && ownedCanvas.parentElement === ownedContainer) {
            ownedCanvas.remove();
          }
          ownedCanvas = null;
          ownedContainer = null;
          stepper.dispose();
          geometry.dispose();
          listeners.clear();
        },
        interaction,
      };

      return host;
    },
  };

  return plugin;
}
