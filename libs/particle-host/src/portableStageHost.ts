// Authoritative Rust WASM + PortableGpu (`WebGPU` / `WebGL2`) Brushwork `StageHost` for Studio.
//
// Runs the EXACT same `dotwork-brushwork` Rust simulation (`pkg-brushwork` WASM) and single-source
// 4-pass Naga-compiled WGSL/GLSL shaders that ship to exported Web, macOS/iOS Metal, and Android
// GLES3 players — with transactional `apply_preview_patch` for zero-rebuild 60/120fps drag, resize,
// depth, visibility, and live surface-knob preview.

import type {
  AuthoringHost,
  Box,
  CapturedFrameResult,
  RendererCommand,
  RendererFact,
  StageHost,
} from '@dotwork/stage-protocol';
import type { BookDocument, BookHold } from './bookTypes.ts';
import { extractEntitiesForScene } from './hostHelpers.ts';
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

export interface BrushworkPortableGpuRunner {
  backend: 'webgpu' | 'webgl2';
  draw(width: number, height: number, input: BrushworkPortableGpuDrawInput): void;
  dispose(): void;
}

export type BrushworkPortableGpuRunnerFactory = (
  canvas: HTMLCanvasElement,
  passes: readonly unknown[],
) => Promise<BrushworkPortableGpuRunner | null>;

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
 * Registers the host GPU runner factory (WebGPU preferred, WebGL2 fallback) once at Studio startup.
 * Keeps `@dotwork/particle-host` free of direct `@dotwork/render-host` package coupling and
 * 100% unit-testable in headless Node with mock runners.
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
): { hold: BookHold; parentSize: number } | null {
  if (!holds || typeof holds !== 'object') return null;
  for (const [id, hold] of Object.entries(holds)) {
    if (!hold || typeof hold !== 'object') continue;
    if (id === entityId) return { hold, parentSize };
    const localSize = typeof hold.size === 'number' && Number.isFinite(hold.size) && hold.size > 0 ? hold.size : 1;
    const nested = findHoldInScene(
      hold.children as Record<string, BookHold> | undefined,
      entityId,
      parentSize * localSize,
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
): BrushworkPreviewPatch | null {
  if (controlId.startsWith('style.')) {
    const key = controlId.slice('style.'.length);
    if (!NATIVE_PREVIEW_STYLE_KNOBS.has(key)) return null;
    const nextLook = { ...(currentLookPreview ?? {}), [key]: value };
    return { look: nextLook, replace: false };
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
      const baseDepth = typeof authored?.depth === 'number' && Number.isFinite(authored.depth) ? authored.depth : 0;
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

export interface PortableBrushworkStageHostOptions {
  passes: readonly unknown[];
  runnerFactory: BrushworkPortableGpuRunnerFactory;
  maxInstances?: number;
  assets?: ReadonlyMap<string, Uint8Array> | Record<string, Uint8Array>;
  onLiveRects?: (rects: Record<string, Box>) => void;
  shouldMeasureLiveRects?: () => boolean;
  onFatalError?: (message: string) => void;
}

/**
 * Authoritative Studio `StageHost` backed directly by `WasmBrushworkEngine` (`pkg-brushwork`) and
 * `PortableGpu` (`WebGPU` preferred, `WebGL2` fallback).
 */
export function createPortableBrushworkStageHost(
  canvas: HTMLCanvasElement,
  options: PortableBrushworkStageHostOptions,
): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const emit = (fact: RendererFact) => {
    for (const l of listeners) l(fact);
  };

  let disposed = false;
  let runner: BrushworkPortableGpuRunner | null = null;
  let engine: WasmBrushworkEngine | null = null;
  let book: BookDocument | null = null;
  let sceneIndex = 0;
  let widthCss = Math.max(1, canvas.clientWidth || 640);
  let heightCss = Math.max(1, canvas.clientHeight || 480);
  let dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
  let playing = true;
  let simTime = 0;
  let lastWallMs: number | null = null;
  let rafId: number | null = null;
  let pendingRender = false;

  const frameUniformBytes = new Uint8Array(16);
  const frameUniformView = new Float32Array(frameUniformBytes.buffer);

  let previewLook: Record<string, unknown> = {};
  let previewEntities: Record<string, BrushworkEntityPreviewPatch> = {};
  let initPromise: Promise<void> | null = null;

  const activeSceneName = (): string | undefined => {
    const sc = book?.scenes?.[sceneIndex];
    return typeof sc?.name === 'string' && sc.name.length > 0 ? sc.name : undefined;
  };

  const readEngineNormRects = (): Record<string, Box> => {
    if (!engine) return {};
    const w = Math.max(1, canvas.width || Math.round(widthCss * dpr));
    const h = Math.max(1, canvas.height || Math.round(heightCss * dpr));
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
  };

  const emitBookLoaded = () => {
    if (!book || !engine) return;
    const { entities, rects: authoredRects, palette } = extractEntitiesForScene(book, sceneIndex, () => null);
    const liveRects = readEngineNormRects();
    const mergedRects: Record<string, Box> = { ...authoredRects, ...liveRects };
    const entitiesWithRects = entities.map((e) => ({ ...e, normRect: mergedRects[e.id] ?? e.normRect }));
    emit({
      kind: 'bookLoaded',
      sceneIndex,
      entities: entitiesWithRects,
      rects: mergedRects,
      palette,
      dotCount: engine.totalDots(),
    });
  };

  const emitRectsUpdated = () => {
    if (!book || !engine) return;
    const { rects: authoredRects } = extractEntitiesForScene(book, sceneIndex, () => null);
    const mergedRects: Record<string, Box> = { ...authoredRects, ...readEngineNormRects() };
    emit({ kind: 'rectsUpdated', rects: mergedRects });
  };

  const publishLiveBounds = () => {
    if (!engine || !options.onLiveRects || !options.shouldMeasureLiveRects?.()) return;
    options.onLiveRects(readEngineNormRects());
  };

  const drawFrame = (dtSecs: number) => {
    if (disposed || !runner || !engine) return;
    const w = Math.max(1, Math.round(widthCss * dpr));
    const h = Math.max(1, Math.round(heightCss * dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const count = engine.step(simTime, dtSecs, w, h, activeSceneName(), undefined, !playing);
    frameUniformView[0] = w;
    frameUniformView[1] = h;
    frameUniformView[2] = simTime;
    frameUniformView[3] = dtSecs;
    runner.draw(w, h, {
      frameUniformBytes,
      paramsUniformBytes: viewBrushworkParams(engine),
      instanceBytes: viewBrushworkInstances(engine, count),
      instanceCount: count,
    });
    publishLiveBounds();
  };

  const scheduleFrame = () => {
    if (disposed || rafId !== null || typeof requestAnimationFrame === 'undefined') return;
    rafId = requestAnimationFrame((nowMs) => {
      rafId = null;
      if (disposed) return;
      const dt =
        lastWallMs === null
          ? 1 / 60
          : Math.min(0.1, Math.max(0, (nowMs - lastWallMs) / 1000));
      lastWallMs = nowMs;
      const stepDt = playing ? dt : 0;
      if (playing) {
        simTime += stepDt;
      }
      if (playing || pendingRender) {
        pendingRender = false;
        drawFrame(stepDt);
      }
      if (playing) {
        scheduleFrame();
      }
    });
  };

  const rebuildEngine = (nextBook: BookDocument) => {
    book = nextBook;
    const scenesLen = Array.isArray(nextBook.scenes) ? nextBook.scenes.length : 0;
    sceneIndex = scenesLen > 0 ? Math.max(0, Math.min(sceneIndex, scenesLen - 1)) : 0;
    previewLook = {};
    previewEntities = {};
    if (!isBrushworkWasmReady()) return;
    try {
      const nextEngine = createBrushworkWasmEngine(
        nextBook as unknown as Record<string, unknown>,
        options.assets,
        options.maxInstances ?? cachedMaxInstances,
      );
      engine?.free();
      engine = nextEngine;
      pendingRender = true;
      if (runner) {
        drawFrame(0);
        emitBookLoaded();
        scheduleFrame();
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      options.onFatalError?.(msg);
      emit({
        kind: 'loadFailed',
        message: msg,
      });
    }
  };

  const ensureInitialized = () => {
    if (initPromise || disposed) return;
    initPromise = (async () => {
      try {
        await loadBrushworkWasm();
        if (disposed) return;
        const created = await options.runnerFactory(canvas, options.passes);
        if (disposed) {
          created?.dispose();
          return;
        }
        if (!created) {
          const msg = 'Unable to open WebGPU or WebGL2 PortableGpu runner for Brushwork.';
          options.onFatalError?.(msg);
          emit({ kind: 'loadFailed', message: msg });
          return;
        }
        runner = created;
        if (book && !engine) {
          rebuildEngine(book);
        } else if (engine) {
          drawFrame(0);
          emitBookLoaded();
          scheduleFrame();
        }
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        options.onFatalError?.(msg);
        emit({ kind: 'loadFailed', message: msg });
      }
    })();
  };

  const applyCurrentPreview = (patch: BrushworkPreviewPatch): boolean => {
    if (!engine) return false;
    try {
      applyBrushworkPreviewPatch(engine, patch);
      if (patch.look && typeof patch.look === 'object') {
        previewLook = { ...patch.look };
      } else if (patch.look === null) {
        previewLook = {};
      }
      if (patch.entities && typeof patch.entities === 'object') {
        previewEntities = { ...(patch.entities as Record<string, BrushworkEntityPreviewPatch>) };
      } else if (patch.entities === null) {
        previewEntities = {};
      }
      pendingRender = true;
      drawFrame(0);
      emitRectsUpdated();
      return true;
    } catch {
      return false;
    }
  };

  const authoring: AuthoringHost = {
    setControl(controlId, value) {
      if (controlId === 'render.scene') {
        const scenes = book?.scenes ?? [];
        if (typeof value === 'number' && Number.isFinite(value)) {
          sceneIndex = Math.max(0, Math.min(Math.round(value), Math.max(0, scenes.length - 1)));
        } else if (typeof value === 'string') {
          const idx = scenes.findIndex((s) => s.name === value);
          if (idx >= 0) sceneIndex = idx;
        }
        pendingRender = true;
        drawFrame(0);
        emitRectsUpdated();
      }
    },
    previewControl(controlId, value, targetEntityId) {
      const patch = buildPreviewPatchForControl(
        book,
        sceneIndex,
        controlId,
        value,
        targetEntityId ?? undefined,
        previewLook,
        previewEntities,
      );
      if (!patch) return false;
      return applyCurrentPreview(patch);
    },
    clearPreviewControl(controlId, targetEntityId) {
      if (!engine) return;
      if (!controlId) {
        previewLook = {};
        previewEntities = {};
        clearBrushworkPreviewPatch(engine);
        pendingRender = true;
        drawFrame(0);
        emitRectsUpdated();
        return;
      }
      if (controlId.startsWith('style.')) {
        const key = controlId.slice('style.'.length);
        delete previewLook[key];
        applyCurrentPreview({
          look: Object.keys(previewLook).length > 0 ? previewLook : null,
          replace: false,
        });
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
          applyCurrentPreview({ entities: previewEntities, replace: true });
          return;
        }
        if (Object.keys(cur).length === 0) {
          delete previewEntities[targetEntityId];
        } else {
          previewEntities[targetEntityId] = cur;
        }
        applyCurrentPreview({
          entities: previewEntities,
          replace: true,
        });
      }
    },
    pickEntity(xCss: number, yCss: number) {
      if (!engine) return null;
      return engine.pickEntity(xCss * dpr, yCss * dpr, 6 * dpr) ?? null;
    },
    getBackend() {
      return runner?.backend ?? null;
    },
  } as AuthoringHost;

  ensureInitialized();

  return {
    send(command: RendererCommand) {
      if (disposed) return;
      switch (command.kind) {
        case 'mount':
        case 'resize':
          widthCss = Math.max(1, command.width);
          heightCss = Math.max(1, command.height);
          if (typeof command.dpr === 'number' && Number.isFinite(command.dpr) && command.dpr > 0) {
            dpr = command.dpr;
          }
          pendingRender = true;
          drawFrame(0);
          break;
        case 'setBook':
          if (command.book && typeof command.book === 'object') {
            if (typeof command.sceneIndex === 'number' && Number.isFinite(command.sceneIndex)) {
              sceneIndex = Math.max(0, Math.round(command.sceneIndex));
            }
            rebuildEngine(command.book as BookDocument);
          }
          break;
        case 'applyPayload':
          if (command.payload && typeof command.payload === 'object') {
            rebuildEngine(command.payload as BookDocument);
          }
          break;
        case 'setScene':
        case 'goToScene':
          sceneIndex = Math.max(0, Math.round(command.sceneIndex));
          pendingRender = true;
          drawFrame(0);
          emitRectsUpdated();
          break;
        case 'setPlaying':
          playing = command.playing;
          if (playing) {
            lastWallMs = null;
            scheduleFrame();
          } else {
            drawFrame(0);
          }
          break;
        case 'setCalm':
          playing = !command.calm;
          if (playing) {
            lastWallMs = null;
            scheduleFrame();
          } else {
            drawFrame(0);
          }
          break;
        case 'setMode':
          playing = command.mode === 'preview';
          if (playing) {
            lastWallMs = null;
            scheduleFrame();
          } else {
            drawFrame(0);
          }
          break;
        case 'setLookOverrides':
          if (command.overrides && typeof command.overrides === 'object') {
            applyCurrentPreview({ look: command.overrides, replace: false });
          } else {
            applyCurrentPreview({ look: null, replace: false });
          }
          break;
        case 'resetSim':
          simTime = 0;
          lastWallMs = null;
          if (book) rebuildEngine(book);
          break;
        case 'seek':
          if (typeof command.timeSeconds === 'number' && Number.isFinite(command.timeSeconds)) {
            simTime = Math.max(0, command.timeSeconds);
            pendingRender = true;
            drawFrame(0);
          }
          break;
        case 'applyControl':
          if (command.control.kind === 'scene') {
            const targetName = command.control.id;
            const idx = (book?.scenes ?? []).findIndex((s) => s.name === targetName);
            if (idx >= 0) {
              sceneIndex = idx;
              pendingRender = true;
              drawFrame(0);
              emitRectsUpdated();
            }
          }
          break;
        default:
          break;
      }
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    async captureFrame(opts): Promise<CapturedFrameResult | null> {
      if (typeof opts?.time === 'number' && Number.isFinite(opts.time)) {
        simTime = Math.max(0, opts.time);
      }
      drawFrame(0);
      if (canvas.width === 0 || canvas.height === 0) return null;
      try {
        return {
          dataUrl: canvas.toDataURL('image/png'),
          width: canvas.width,
          height: canvas.height,
          format: 'png',
        };
      } catch {
        return null;
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (rafId !== null && typeof cancelAnimationFrame !== 'undefined') {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      runner?.dispose();
      runner = null;
      engine?.free();
      engine = null;
      listeners.clear();
    },
    authoring,
  };
}
