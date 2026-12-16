// Authoritative Rust WASM (`pkg-brushwork`) + `PortableGpu` (`WebGPU` / `WebGL2`) render backend
// plugged directly into Studio's single `createMainStageHost` surface slot.
//
// Zero duplicate `StageHost`, zero duplicate command/fact orchestration: `mainHost.ts` owns all
// Studio state (`playtestSynced`, `playbackSynced`, `layersSynced`, `inspectorUpdated`, `calm` vs
// `playing`, `captureFrames`, cues, drivers, multi-board), while this backend executes the exact
// same Rust simulation and single-source 4-pass Naga shaders that ship to exported Web/Apple/Android.

import type { Box } from '@dotwork/stage-protocol';
import type { BookDocument, BookHold } from './bookTypes.ts';
import {
  applyBrushworkPreviewPatch,
  clearBrushworkPreviewPatch,
  createBrushworkWasmEngine,
  isBrushworkWasmReady,
  loadBrushworkWasm,
  nativeBrushworkGaps,
  viewBrushworkInstances,
  viewBrushworkParams,
  type BrushworkEntityPreviewPatch,
  type BrushworkNativeGap,
  type BrushworkPreviewPatch,
  type WasmBrushworkEngine,
} from './brushworkWasm.ts';

export interface BrushworkPortableGpuDrawInput {
  frameUniformBytes: Uint8Array;
  paramsUniformBytes: Uint8Array;
  instanceBytes: Uint8Array;
  instanceCount: number;
}

/**
 * Live GPU session bound to its own dedicated fresh `<canvas>` (so WebGPU → WebGL2 fallback never
 * attempts to reuse a canvas already claimed by `getContext('webgpu')`).
 */
export interface BrushworkPortableGpuSession {
  backend: 'webgpu' | 'webgl2';
  canvas: HTMLCanvasElement;
  draw(width: number, height: number, input: BrushworkPortableGpuDrawInput): void;
  dispose(): void;
}

export type BrushworkPortableGpuRunnerFactory = (
  createFreshCanvas: () => HTMLCanvasElement,
  passes: readonly unknown[],
  options?: { onContextLost?: () => void; onContextRestored?: () => void },
) => Promise<BrushworkPortableGpuSession | null>;

export interface BrushworkNativeEligibility {
  eligible: boolean;
  gaps: BrushworkNativeGap[];
  reason: string | null;
}

let registeredRunnerFactory: BrushworkPortableGpuRunnerFactory | null = null;
let cachedPortableGpuPasses: readonly unknown[] | null = null;
let cachedMaxInstances = 65_536;
const configListeners = new Set<() => void>();

function notifyConfigListeners(): void {
  for (const listener of configListeners) {
    try {
      listener();
    } catch {
      // ignore listener errors
    }
  }
}

export function subscribeBrushworkPortableGpuConfig(listener: () => void): () => void {
  configListeners.add(listener);
  return () => configListeners.delete(listener);
}

/**
 * Registers the host GPU session factory (WebGPU on a fresh canvas preferred, WebGL2 on a separate
 * fresh canvas fallback) once at Studio startup. Keeps `@dotwork/particle-host` free of direct
 * `@dotwork/render-host` package coupling and 100% unit-testable in headless Node.
 */
export function registerBrushworkPortableGpuRunnerFactory(
  factory: BrushworkPortableGpuRunnerFactory | null,
): void {
  registeredRunnerFactory = factory;
  notifyConfigListeners();
}

export function getBrushworkPortableGpuRunnerFactory(): BrushworkPortableGpuRunnerFactory | null {
  return registeredRunnerFactory;
}

/**
 * Stores the compiled 4-pass Brushwork `portableGpu` shader spec delivered by `dotwork-server`
 * (`compile_brushwork_portable_gpu()`).
 */
export function setBrushworkPortableGpuSpec(portableGpu: unknown): void {
  if (!portableGpu || typeof portableGpu !== 'object') return;
  const pg = portableGpu as { passes?: unknown; maxInstances?: unknown };
  let changed = false;
  if (Array.isArray(pg.passes) && pg.passes.length > 0) {
    cachedPortableGpuPasses = pg.passes;
    changed = true;
  }
  if (typeof pg.maxInstances === 'number' && Number.isFinite(pg.maxInstances) && pg.maxInstances >= 1024) {
    cachedMaxInstances = Math.round(pg.maxInstances);
    changed = true;
  }
  if (changed) notifyConfigListeners();
}

export function getBrushworkPortableGpuPasses(): readonly unknown[] | null {
  return cachedPortableGpuPasses;
}

/**
 * Queries the single-source Rust `dotwork_brushwork::native_gaps` oracle via WASM to determine
 * whether `book` can execute authoritatively on the native Rust WASM + `PortableGpu` engine.
 */
export function evaluateBrushworkNativeEligibility(
  book: BookDocument | Record<string, unknown> | null,
  assets?: ReadonlyMap<string, Uint8Array> | Record<string, Uint8Array>,
): BrushworkNativeEligibility {
  if (!book || typeof book !== 'object') {
    return { eligible: false, gaps: [], reason: 'No Brushwork book loaded' };
  }
  if (!isBrushworkWasmReady()) {
    return { eligible: false, gaps: [], reason: 'Brushwork WASM not initialized yet' };
  }
  try {
    const gaps = nativeBrushworkGaps(book as Record<string, unknown>, assets);
    if (gaps.length === 0) {
      return { eligible: true, gaps: [], reason: null };
    }
    return {
      eligible: false,
      gaps,
      reason: formatNativeGapSummary(gaps),
    };
  } catch (err) {
    return {
      eligible: false,
      gaps: [],
      reason: err instanceof Error ? err.message : String(err),
    };
  }
}

/** Concise human-readable summary of Rust `native_gaps()` for Studio diagnostics & inspector. */
export function formatNativeGapSummary(gaps: readonly BrushworkNativeGap[]): string {
  if (gaps.length === 0) return 'Native GPU (WebGPU / Metal / GLES3 parity)';
  const labels = gaps.slice(0, 3).map((g) => {
    switch (g.kind) {
      case 'uncoveredBackplate':
        return `image plane "${g.id ?? ''}"`;
      case 'unsupportedShape':
        return `shape "${g.shape ?? ''}"`;
      case 'unsupportedLookPreset':
        return `look "${g.preset ?? ''}"`;
      case 'unsupportedLookFeature':
        return `style.${g.feature ?? ''}`;
      case 'unsupportedFormFeature':
        return `${g.entity ?? 'entity'}.${g.feature ?? ''}`;
      case 'unsupportedHoldFeature':
        return `hold.${g.feature ?? ''}`;
      case 'unsupportedSceneFeature':
        return `scene.${g.feature ?? ''}`;
      case 'unsupportedFlowOp':
        return `flow "${g.op ?? ''}"`;
      case 'missingPainting':
        return `painting "${g.painting ?? ''}"`;
      case 'unsupportedEntity':
        return `entity "${g.entity ?? ''}"`;
      default:
        return g.kind;
    }
  });
  const suffix = gaps.length > 3 ? ` (+${gaps.length - 3} more)` : '';
  return `brushwork-js fallback: ${labels.join(', ')}${suffix}`;
}

const NATIVE_PREVIEW_STYLE_KNOBS = new Set([
  'ground',
  'bg',
  'relief',
  'grain',
  'bristle',
  'bristles',
  'paper',
  'matte',
  'glow',
  'vivid',
  'saturation',
  'contrast',
  'lightX',
  'lightY',
  'lightHeight',
  'darker',
  'smaller',
  'darkFrom',
  'darkOver',
  'wideBy',
  'strength',
  'vary',
]);

function findHoldInScene(
  holds: Record<string, BookHold> | undefined,
  entityId: string,
  parentSize = 1,
  parentDepth: number | null = null,
): { hold: BookHold; parentSize: number; inheritedDepth: number } | null {
  if (!holds || typeof holds !== 'object') return null;
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    const inheritedDepth = parentDepth !== null ? parentDepth - 0.005 : 0;
    const resolvedDepth =
      typeof hold.depth === 'number' && Number.isFinite(hold.depth) ? hold.depth : inheritedDepth;
    if (id === entityId) return { hold, parentSize, inheritedDepth };
    const localSize =
      typeof hold.size === 'number' && Number.isFinite(hold.size) && hold.size > 0 ? hold.size : 1;
    const nested = findHoldInScene(
      hold.children as Record<string, BookHold> | undefined,
      entityId,
      parentSize * localSize,
      resolvedDepth,
    );
    if (nested) return nested;
  }
  return null;
}

/**
 * Pure translation from Studio inspector/drag `previewControl` into a transactional Rust
 * `BrushworkPreviewPatch` (delta relative to the active scene's authored hold).
 */
export function buildPreviewPatchForControl(
  book: BookDocument | null,
  sceneIndex: number,
  controlId: string,
  value: unknown,
  targetEntityId?: string,
  currentLookPreview?: Record<string, unknown>,
  currentEntityPreviews?: Record<string, BrushworkEntityPreviewPatch>,
  currentRolePreviews?: Record<string, string>,
): BrushworkPreviewPatch | null {
  if (controlId.startsWith('style.')) {
    const key = controlId.slice('style.'.length);
    if (!NATIVE_PREVIEW_STYLE_KNOBS.has(key)) return null;
    const nextLook = { ...(currentLookPreview ?? {}), [key]: value };
    return { look: nextLook, replace: false };
  }

  if (controlId.startsWith('role.')) {
    const role = controlId.slice('role.'.length).trim();
    if (!role) return null;
    const hex = typeof value === 'string' ? value.trim() : '';
    const nextRoles: Record<string, string | null> = { ...(currentRolePreviews ?? {}) };
    if (!hex) {
      delete nextRoles[role];
    } else {
      nextRoles[role] = hex;
    }
    return { roles: nextRoles, replace: false };
  }

  if (controlId.startsWith('entity.') && targetEntityId) {
    const field = controlId.slice('entity.'.length);
    const sc = book?.scenes?.[sceneIndex];
    const found = findHoldInScene(sc?.holds as Record<string, BookHold> | undefined, targetEntityId);
    const authored = found?.hold ?? null;
    const parentSize = found?.parentSize ?? 1;
    const prev: BrushworkEntityPreviewPatch = { ...(currentEntityPreviews?.[targetEntityId] ?? {}) };
    if (field === 'x' && typeof value === 'number' && Number.isFinite(value)) {
      const baseAt = Array.isArray(authored?.at) ? authored.at : [0, 0];
      prev.offsetX = (value - Number(baseAt[0] ?? 0)) * parentSize;
    } else if (field === 'y' && typeof value === 'number' && Number.isFinite(value)) {
      const baseAt = Array.isArray(authored?.at) ? authored.at : [0, 0];
      prev.offsetY = (value - Number(baseAt[1] ?? 0)) * parentSize;
    } else if (field === 'at' && Array.isArray(value) && value.length >= 2) {
      const [nx, ny] = value;
      if (typeof nx !== 'number' || typeof ny !== 'number' || !Number.isFinite(nx) || !Number.isFinite(ny)) {
        return null;
      }
      const baseAt = Array.isArray(authored?.at) ? authored.at : [0, 0];
      prev.offsetX = (nx - Number(baseAt[0] ?? 0)) * parentSize;
      prev.offsetY = (ny - Number(baseAt[1] ?? 0)) * parentSize;
    } else if (field === 'size' && typeof value === 'number' && Number.isFinite(value) && value > 0) {
      const baseSize = typeof authored?.size === 'number' && authored.size > 0 ? authored.size : 1;
      prev.scaleMul = value / baseSize;
    } else if (field === 'depth' && typeof value === 'number' && Number.isFinite(value)) {
      const baseDepth =
        typeof authored?.depth === 'number' && Number.isFinite(authored.depth)
          ? authored.depth
          : (found?.inheritedDepth ?? 0);
      prev.depthOffset = value - baseDepth;
    } else if (field === 'visible' && typeof value === 'boolean') {
      prev.visible = value;
    } else if (field === 'alpha' && typeof value === 'number' && Number.isFinite(value)) {
      const baseAlpha = typeof authored?.alpha === 'number' && authored.alpha > 0 ? authored.alpha : 1;
      prev.alphaMul = value / baseAlpha;
    } else if (field === 'brush' && typeof value === 'number' && Number.isFinite(value)) {
      prev.brush = value;
    } else if (field === 'dots' && typeof value === 'number' && Number.isFinite(value) && value >= 1) {
      prev.dots = Math.round(value);
    } else {
      return null;
    }
    return {
      entities: { ...(currentEntityPreviews ?? {}), [targetEntityId]: prev },
      replace: true,
    };
  }

  return null;
}

export interface PortableBrushworkDrawFrameArgs {
  timeSecs: number;
  dtSecs: number;
  widthCss: number;
  heightCss: number;
  dpr: number;
  sceneIndex: number;
  sceneName?: string;
  playing: boolean;
  calm: boolean;
  /** When true (initial build, scene snap while paused, or seek), settles directly onto `sceneIndex` via `stepBetween(i, i, 1)`. */
  snapToScene?: boolean;
  /** Optional continuous `[0..1]` storyboard timeline scrub position (forwarded natively to `engine.step`). */
  storyboardProgress?: number;
  /** Optional explicit scene-to-scene transition sample (forwarded natively to `engine.stepBetween`). */
  transitionBetween?: { from: number; to: number; progress: number };
}

export interface PortableBrushworkRenderer {
  isReady(): boolean;
  getBackend(): 'webgpu' | 'webgl2' | null;
  getCanvas(): HTMLCanvasElement | null;
  getDotCount(): number;
  transitionDuration(from: number, to: number): number;
  loadBook(book: BookDocument, sceneIndex: number): boolean;
  drawFrame(args: PortableBrushworkDrawFrameArgs): number;
  readNormRects(): Record<string, Box>;
  pickEntity(xCss: number, yCss: number, dpr: number): string | null;
  setBaseLookOverrides(look: Record<string, unknown> | null): boolean;
  setBaseRoleOverrides(roles: Record<string, string> | null): boolean;
  setHighlight(entityIds: readonly string[] | null, mode?: 'dim' | 'isolate'): void;
  setTransition(mode: string, strength: number, fade: number, seed: number): boolean;
  previewControl(book: BookDocument, sceneIndex: number, controlId: string, value: unknown, targetEntityId?: string): boolean;
  clearPreviewControl(controlId?: string, targetEntityId?: string): void;
  clearAllPreviews(): void;
  reparentTo(container: HTMLElement | null): void;
  capturePngDataUrl(args: PortableBrushworkDrawFrameArgs): string | null;
  dispose(): void;
}

export interface CreatePortableBrushworkRendererOptions {
  createFreshCanvas: () => HTMLCanvasElement;
  passes: readonly unknown[];
  runnerFactory: BrushworkPortableGpuRunnerFactory;
  maxInstances?: number;
  assets?: ReadonlyMap<string, Uint8Array> | Record<string, Uint8Array>;
  onReady?: () => void;
  onFatalError?: (message: string, permanent?: boolean) => void;
  onContextRestored?: () => void;
}

/**
 * Focused, single-purpose Rust WASM + PortableGpu (`WebGPU` / `WebGL2`) render backend.
 * Plugs directly into `createMainStageHost` so Studio keeps ONE `StageHost`, ONE state machine,
 * and ONE fact emitter across both native GPU and `brushwork-js` fallback books.
 */
export function createPortableBrushworkRenderer(
  options: CreatePortableBrushworkRendererOptions,
): PortableBrushworkRenderer {
  let disposed = false;
  let session: BrushworkPortableGpuSession | null = null;
  let engine: WasmBrushworkEngine | null = null;
  let entityIds: string[] = [];
  let pointerCleanup: (() => void) | null = null;
  let lastSceneIndex = 0;

  let baseLookOverrides: Record<string, unknown> = {};
  let previewLook: Record<string, unknown> = {};
  let baseRoleOverrides: Record<string, string> = {};
  let previewRoles: Record<string, string> = {};
  let previewEntities: Record<string, BrushworkEntityPreviewPatch> = {};
  let highlightIds: readonly string[] | null = null;
  let highlightMode: 'dim' | 'isolate' = 'dim';

  const frameUniformBytes = new Uint8Array(16);
  const frameUniformView = new Float32Array(frameUniformBytes.buffer);

  const wirePointerListeners = (canvas: HTMLCanvasElement) => {
    const toNorm = (ev: PointerEvent): [number, number] => {
      const rect = canvas.getBoundingClientRect?.();
      const w = rect?.width || canvas.clientWidth || canvas.width || 1;
      const h = rect?.height || canvas.clientHeight || canvas.height || 1;
      const x = ((ev.clientX - (rect?.left ?? 0)) / w);
      const y = ((ev.clientY - (rect?.top ?? 0)) / h);
      return [Math.max(0, Math.min(1, x)), Math.max(0, Math.min(1, y))];
    };
    const onMove = (ev: PointerEvent) => {
      const [x, y] = toNorm(ev);
      engine?.setPointer(x, y, true, ev.buttons !== 0);
    };
    const onDown = (ev: PointerEvent) => {
      const [x, y] = toNorm(ev);
      engine?.setPointer(x, y, true, true);
    };
    const onUp = (ev: PointerEvent) => {
      const [x, y] = toNorm(ev);
      engine?.setPointer(x, y, true, false);
    };
    const onLeave = () => {
      engine?.setPointer(0.5, 0.5, false, false);
    };
    canvas.addEventListener('pointermove', onMove as EventListener);
    canvas.addEventListener('pointerdown', onDown as EventListener);
    canvas.addEventListener('pointerup', onUp as EventListener);
    canvas.addEventListener('pointerleave', onLeave as EventListener);
    return () => {
      canvas.removeEventListener('pointermove', onMove as EventListener);
      canvas.removeEventListener('pointerdown', onDown as EventListener);
      canvas.removeEventListener('pointerup', onUp as EventListener);
      canvas.removeEventListener('pointerleave', onLeave as EventListener);
    };
  };

  const syncCompositePatch = (): boolean => {
    if (!engine) return false;
    const mergedLook: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(baseLookOverrides)) {
      if (NATIVE_PREVIEW_STYLE_KNOBS.has(k) && v !== undefined) mergedLook[k] = v;
    }
    for (const [k, v] of Object.entries(previewLook)) {
      if (NATIVE_PREVIEW_STYLE_KNOBS.has(k) && v !== undefined) mergedLook[k] = v;
    }

    const mergedEntities: Record<string, BrushworkEntityPreviewPatch> = {};
    for (const [id, patch] of Object.entries(previewEntities)) {
      mergedEntities[id] = { ...patch };
    }
    if (highlightIds && highlightIds.length > 0) {
      const hlSet = new Set(highlightIds.filter((id) => entityIds.includes(id)));
      if (hlSet.size > 0) {
        for (const id of entityIds) {
          const cur = mergedEntities[id] ?? {};
          if (hlSet.has(id)) {
            // Orthogonal highlight flags: `highlightKeep` exempts from `highlightHide`/`highlightDim`
            // without ever overriding user `visible: false`; `highlightHide` and `highlightDim` are
            // strictly entity-local so they never collide with user visibility or compound down chains!
            cur.highlightKeep = true;
          } else if (highlightMode === 'isolate') {
            cur.highlightHide = true;
          } else {
            cur.highlightDim = true;
          }
          mergedEntities[id] = cur;
        }
      }
    }

    const mergedRoles: Record<string, string> = {};
    for (const [k, v] of Object.entries(baseRoleOverrides)) {
      if (typeof v === 'string' && v.trim()) mergedRoles[k] = v.trim();
    }
    for (const [k, v] of Object.entries(previewRoles)) {
      if (typeof v === 'string' && v.trim()) mergedRoles[k] = v.trim();
    }

    const hasLook = Object.keys(mergedLook).length > 0;
    const hasRoles = Object.keys(mergedRoles).length > 0;
    const hasEntities = Object.keys(mergedEntities).length > 0;
    if (!hasLook && !hasRoles && !hasEntities) {
      clearBrushworkPreviewPatch(engine);
      return true;
    }
    try {
      applyBrushworkPreviewPatch(engine, {
        look: hasLook ? mergedLook : null,
        roles: hasRoles ? mergedRoles : null,
        entities: mergedEntities,
        replace: true,
      });
      return true;
    } catch {
      return false;
    }
  };

  // Async bootstrap: warm WASM and open WebGPU (or fresh-canvas WebGL2) session.
  void (async () => {
    try {
      await loadBrushworkWasm();
      if (disposed) return;
      const created = await options.runnerFactory(options.createFreshCanvas, options.passes, {
        onContextLost: () => {
          if (!disposed) options.onFatalError?.('GPU context lost on Brushwork PortableGpu surface', false);
        },
        onContextRestored: () => {
          if (!disposed) options.onContextRestored?.();
        },
      });
      if (disposed) {
        created?.dispose();
        created?.canvas.remove();
        return;
      }
      if (!created) {
        options.onFatalError?.(
          'Unable to open WebGPU or WebGL2 PortableGpu session for Brushwork.',
          true,
        );
        return;
      }
      session = created;
      pointerCleanup = wirePointerListeners(created.canvas);
      options.onReady?.();
    } catch (err) {
      if (!disposed) {
        options.onFatalError?.(err instanceof Error ? err.message : String(err));
      }
    }
  })();

  const drawFrame = (args: PortableBrushworkDrawFrameArgs): number => {
    if (disposed || !session || !engine) return 0;
    const canvas = session.canvas;
    const w = Math.max(1, Math.round(args.widthCss * args.dpr));
    const h = Math.max(1, Math.round(args.heightCss * args.dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const mustSnap =
      args.snapToScene === true ||
      (args.snapToScene !== false && (!args.playing || args.calm || args.dtSecs <= 0));
    const count = args.transitionBetween
      ? engine.stepBetween(
          args.timeSecs,
          0,
          w,
          h,
          args.transitionBetween.from,
          args.transitionBetween.to,
          Math.max(0, Math.min(1, args.transitionBetween.progress)),
          args.calm,
        )
      : typeof args.storyboardProgress === 'number' && Number.isFinite(args.storyboardProgress)
        ? engine.step(
            args.timeSecs,
            0,
            w,
            h,
            undefined,
            Math.max(0, Math.min(1, args.storyboardProgress)),
            args.calm,
          )
        : mustSnap
          ? engine.stepBetween(
              args.timeSecs,
              0,
              w,
              h,
              args.sceneIndex,
              args.sceneIndex,
              1.0,
              args.calm,
            )
          : engine.step(args.timeSecs, args.dtSecs, w, h, args.sceneName, undefined, false);
    lastSceneIndex = args.sceneIndex;
    frameUniformView[0] = w;
    frameUniformView[1] = h;
    frameUniformView[2] = args.timeSecs;
    frameUniformView[3] = mustSnap ? 0 : args.dtSecs;
    try {
      session.draw(w, h, {
        frameUniformBytes,
        paramsUniformBytes: viewBrushworkParams(engine),
        instanceBytes: viewBrushworkInstances(engine, count),
        instanceCount: count,
      });
      return count;
    } catch (err) {
      options.onFatalError?.(err instanceof Error ? err.message : String(err), false);
      return 0;
    }
  };

  return {
    isReady() {
      return !disposed && session !== null && engine !== null;
    },
    getBackend() {
      return session?.backend ?? null;
    },
    getCanvas() {
      return session?.canvas ?? null;
    },
    getDotCount() {
      return engine ? engine.totalDots() : 0;
    },
    transitionDuration(from, to) {
      return engine ? engine.transitionDuration(from, to) : 4.0;
    },
    loadBook(nextBook, sceneIndex) {
      if (disposed || !isBrushworkWasmReady()) return false;
      try {
        const nextEngine = createBrushworkWasmEngine(
          nextBook as unknown as Record<string, unknown>,
          options.assets,
          options.maxInstances ?? cachedMaxInstances,
        );
        engine?.free();
        engine = nextEngine;
        entityIds = JSON.parse(engine.entityIdsJson()) as string[];
        previewLook = {};
        previewRoles = {};
        previewEntities = {};
        lastSceneIndex = Math.max(0, sceneIndex);
        // Settle immediately onto `sceneIndex` so rebuilds in scene > 0 NEVER flash scene 0!
        const canvas = session?.canvas;
        const w = Math.max(1, canvas?.width || 640);
        const h = Math.max(1, canvas?.height || 480);
        engine.stepBetween(0, 0, w, h, lastSceneIndex, lastSceneIndex, 1.0, true);
        syncCompositePatch();
        return true;
      } catch (err) {
        options.onFatalError?.(err instanceof Error ? err.message : String(err));
        return false;
      }
    },
    drawFrame,
    readNormRects() {
      if (!engine || !session) return {};
      const w = Math.max(1, session.canvas.width || 640);
      const h = Math.max(1, session.canvas.height || 480);
      try {
        const raw = JSON.parse(engine.entityBoundsJson()) as Array<{
          id: string;
          visible: boolean;
          minX: number;
          minY: number;
          maxX: number;
          maxY: number;
        }>;
        const rects: Record<string, Box> = {};
        for (const b of raw) {
          if (!b.visible || !b.id) continue;
          const x0 = Math.max(0, Math.min(1, b.minX / w));
          const y0 = Math.max(0, Math.min(1, b.minY / h));
          const x1 = Math.max(x0, Math.min(1, b.maxX / w));
          const y1 = Math.max(y0, Math.min(1, b.maxY / h));
          rects[b.id] = {
            x: x0,
            y: y0,
            width: Math.max(0.01, x1 - x0),
            height: Math.max(0.01, y1 - y0),
          };
        }
        return rects;
      } catch {
        return {};
      }
    },
    pickEntity(xCss, yCss, dpr) {
      if (!engine) return null;
      return engine.pickEntity(xCss * dpr, yCss * dpr, 6 * dpr) ?? null;
    },
    setBaseLookOverrides(look) {
      const prev = baseLookOverrides;
      baseLookOverrides = look ? { ...look } : {};
      if (!syncCompositePatch()) {
        baseLookOverrides = prev;
        return false;
      }
      return true;
    },
    setBaseRoleOverrides(roles) {
      const prev = baseRoleOverrides;
      baseRoleOverrides = roles ? { ...roles } : {};
      if (!syncCompositePatch()) {
        baseRoleOverrides = prev;
        return false;
      }
      return true;
    },
    setHighlight(ids, mode = 'dim') {
      highlightIds = ids && ids.length > 0 ? [...ids] : null;
      highlightMode = mode;
      syncCompositePatch();
    },
    setTransition(mode, strength, fade, seed) {
      if (!engine) return false;
      return engine.setTransition(mode, strength, fade, seed);
    },
    reparentTo(container) {
      if (disposed || !session || !container) return;
      if (session.canvas.parentElement !== container) {
        container.appendChild(session.canvas);
      }
    },
    previewControl(book, sceneIndex, controlId, value, targetEntityId) {
      if (!engine) return false;
      const patch = buildPreviewPatchForControl(
        book,
        sceneIndex,
        controlId,
        value,
        targetEntityId,
        previewLook,
        previewEntities,
        previewRoles,
      );
      if (!patch) return false;
      const prevLook = previewLook;
      const prevRoles = previewRoles;
      const prevEntities = previewEntities;
      if (patch.look && typeof patch.look === 'object') {
        previewLook = { ...patch.look };
      }
      if (patch.roles && typeof patch.roles === 'object') {
        const next: Record<string, string> = {};
        for (const [k, v] of Object.entries(patch.roles)) {
          if (typeof v === 'string' && v.trim()) next[k] = v.trim();
        }
        previewRoles = next;
      }
      if (patch.entities && typeof patch.entities === 'object') {
        previewEntities = { ...(patch.entities as Record<string, BrushworkEntityPreviewPatch>) };
      }
      if (!syncCompositePatch()) {
        previewLook = prevLook;
        previewRoles = prevRoles;
        previewEntities = prevEntities;
        return false;
      }
      return true;
    },
    clearPreviewControl(controlId, targetEntityId) {
      if (!engine) return;
      if (!controlId) {
        previewLook = {};
        previewRoles = {};
        previewEntities = {};
        syncCompositePatch();
        return;
      }
      if (controlId.startsWith('style.')) {
        delete previewLook[controlId.slice('style.'.length)];
      } else if (controlId.startsWith('role.')) {
        delete previewRoles[controlId.slice('role.'.length)];
      } else if (controlId.startsWith('entity.') && targetEntityId) {
        const field = controlId.slice('entity.'.length);
        const cur = { ...(previewEntities[targetEntityId] ?? {}) };
        if (field === 'x') delete cur.offsetX;
        else if (field === 'y') delete cur.offsetY;
        else if (field === 'at') {
          delete cur.offsetX;
          delete cur.offsetY;
        } else if (field === 'size') delete cur.scaleMul;
        else if (field === 'depth') delete cur.depthOffset;
        else if (field === 'visible') delete cur.visible;
        else if (field === 'alpha') delete cur.alphaMul;
        else if (field === 'brush') delete cur.brush;
        else if (field === 'dots') delete cur.dots;
        else {
          delete previewEntities[targetEntityId];
          syncCompositePatch();
          return;
        }
        if (Object.keys(cur).length === 0) delete previewEntities[targetEntityId];
        else previewEntities[targetEntityId] = cur;
      }
      syncCompositePatch();
    },
    clearAllPreviews() {
      previewLook = {};
      previewRoles = {};
      previewEntities = {};
      syncCompositePatch();
    },
    capturePngDataUrl(args) {
      if (disposed || !session || !engine) return null;
      drawFrame(args);
      try {
        return session.canvas.toDataURL('image/png');
      } catch {
        return null;
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      pointerCleanup?.();
      pointerCleanup = null;
      const canvas = session?.canvas ?? null;
      session?.dispose();
      session = null;
      canvas?.remove();
      engine?.free();
      engine = null;
    },
  };
}
