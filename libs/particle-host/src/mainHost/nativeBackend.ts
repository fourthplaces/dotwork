import type { BookDocument, SurfaceId } from '../protocol.ts';
import { measureCompiledRects } from '../rectMeasure.ts';
import {
  createPortableBrushworkRenderer,
  evaluateBrushworkNativeEligibility,
  getBrushworkPortableGpuPasses,
  getBrushworkPortableGpuRunnerFactory,
  type PortableBrushworkRenderer,
} from '../portableStageHost.ts';
import {
  extractEntitiesForScene,
  type ParticleSurfaceSlot,
} from '../hostHelpers.ts';
import { resolveNativeTransitionArgs } from '../mainHostLookAndTransitions.ts';
import {
  MAX_NATIVE_MULTI_BOARDS,
  type MainHostOps,
  type MainHostState,
} from './context.ts';

export function createMainHostNativeBackend(state: MainHostState, ops: MainHostOps) {
  function teardownSlotNativeRenderer(slotId: SurfaceId) {
    state.slotSnapNextFrame.delete(slotId);
    const existing = state.nativeRenderers.get(slotId);
    if (existing) {
      existing.dispose();
      state.nativeRenderers.delete(slotId);
    }
  }

  function teardownNativeRenderer() {
    state.slotSnapNextFrame.clear();
    for (const r of state.nativeRenderers.values()) {
      r.dispose();
    }
    state.nativeRenderers.clear();
    state.activeEngineMode = 'js-fallback';
    state.setJsCanvasVisible(true);
  }

  function replayLivePreviewsToNative(
    renderer: PortableBrushworkRenderer | null,
    targetBook: BookDocument,
    sceneIdx: number,
  ) {
    if (!renderer?.isReady()) return;
    for (const [cid, val] of state.previewStyleControls.entries()) {
      renderer.previewControl(targetBook, sceneIdx, cid, val);
    }
    for (const [role, hex] of state.previewRoleOverrides.entries()) {
      renderer.previewControl(targetBook, sceneIdx, `role.${role}`, hex);
    }
    for (const [bpId, size] of state.previewBackplateSizes.entries()) {
      renderer.previewControl(targetBook, sceneIdx, 'entity.size', size, bpId);
    }
    for (const [eid, patch] of state.previewHoldTransforms.entries()) {
      if (patch.x !== undefined) renderer.previewControl(targetBook, sceneIdx, 'entity.x', patch.x, eid);
      if (patch.y !== undefined) renderer.previewControl(targetBook, sceneIdx, 'entity.y', patch.y, eid);
      if (patch.size !== undefined) renderer.previewControl(targetBook, sceneIdx, 'entity.size', patch.size, eid);
      if (patch.depth !== undefined) renderer.previewControl(targetBook, sceneIdx, 'entity.depth', patch.depth, eid);
    }
  }

  function syncNativeLookAndHighlightForSlot(slot: ParticleSurfaceSlot | null): boolean {
    if (!slot) return false;
    const renderer = state.getSlotNativeRenderer(slot.id);
    if (!renderer?.isReady()) return false;
    const lookOk = renderer.setBaseLookOverrides(state.composeNativeLookForSlot(slot));
    const roleOk = renderer.setBaseRoleOverrides(
      state.roleOverrides.size > 0 ? Object.fromEntries(state.roleOverrides) : null,
    );
    if (!lookOk || !roleOk) {
      fallBackToJs(false);
      return false;
    }
    const isActive = slot.id === state.activeSurfaceId;
    renderer.setHighlight(isActive ? state.highlightIds : null, state.highlightMode);
    return true;
  }

  function syncNativeLookAndHighlight() {
    for (const s of state.surfaces.values()) {
      if (!syncNativeLookAndHighlightForSlot(s) && state.activeEngineMode !== 'rust-wasm-gpu') {
        return;
      }
    }
  }

  function stopNativeTransitionPreview() {
    if (!state.nativeTransitionPreview) return;
    if (state.nativeTransitionPreview.raf !== null) {
      globalThis.cancelAnimationFrame?.(state.nativeTransitionPreview.raf);
    }
    state.nativeTransitionPreview = null;
  }

  function resolveNativeTransitionBetween(
    timeSecs: number,
  ): { from: number; to: number; progress: number } | undefined {
    if (state.nativeTransitionPreview) {
      const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const durMs = Math.max(50, state.nativeTransitionPreview.durationSecs * 1000);
      const progress = Math.max(
        0,
        Math.min(1, (now - state.nativeTransitionPreview.startMs) / durMs),
      );
      return {
        from: state.nativeTransitionPreview.from,
        to: state.nativeTransitionPreview.to,
        progress,
      };
    }
    if (state.nativeTransitionWindow?.sampling && (!state.playing || state.calm)) {
      const progress = Math.max(
        0,
        Math.min(
          1,
          Math.max(0, timeSecs) / Math.max(0.05, state.nativeTransitionWindow.durationSecs),
        ),
      );
      return {
        from: state.nativeTransitionWindow.from,
        to: state.nativeTransitionWindow.to,
        progress,
      };
    }
    return undefined;
  }

  function areAllSlotTransitionsNativeCompatible(): boolean {
    if (!state.userEditedTransition) return true;
    for (const s of state.surfaces.values()) {
      if (!resolveNativeTransitionArgs(state.resolveTransitionForScene(s.sceneIndex))) {
        return false;
      }
    }
    return true;
  }

  function tryRecoverNativeBackend(): boolean {
    if (state.activeEngineMode === 'rust-wasm-gpu' || !state.book || !canUseNativeForBook(state.book)) {
      return false;
    }
    const activeSlot = state.getActiveSurface();
    if (!syncNativeBackend(state.book, activeSlot ? activeSlot.sceneIndex : 0)) {
      return false;
    }
    state.compiled = null;
    ops.paintAllSurfaces();
    if (activeSlot) emitFreshActiveRects(activeSlot);
    return true;
  }

  function syncNativeTransitionConfigs(opts?: { onlySlotId?: SurfaceId; onlySceneIndex?: number }) {
    if (!areAllSlotTransitionsNativeCompatible()) {
      if (state.activeEngineMode === 'rust-wasm-gpu') {
        fallBackToJs(false, undefined, false);
      }
      return;
    }
    if (state.activeEngineMode !== 'rust-wasm-gpu') {
      tryRecoverNativeBackend();
    }
    if (state.activeEngineMode !== 'rust-wasm-gpu') return;
    for (const s of state.surfaces.values()) {
      if (opts?.onlySlotId !== undefined && s.id !== opts.onlySlotId) continue;
      if (opts?.onlySceneIndex !== undefined && s.sceneIndex !== opts.onlySceneIndex) continue;
      const r = state.getSlotNativeRenderer(s.id);
      if (!r?.isReady()) continue;
      const mapped = resolveNativeTransitionArgs(state.resolveTransitionForScene(s.sceneIndex));
      if (mapped) {
        r.setTransition(mapped.mode, mapped.strength, mapped.fade, mapped.seed);
      }
    }
  }

  function fallBackToJs(
    permanent = false,
    afterFallback?: () => void,
    markTransientBlocked = true,
  ) {
    if (permanent) state.gpuPermanentlyUnavailable = true;
    else if (markTransientBlocked) state.nativeTransientBlocked = true;
    stopNativeTransitionPreview();
    state.nativeTransitionWindow = null;
    teardownNativeRenderer();
    if (state.disposed || !state.book) {
      state.fallbackQueue = [];
      return;
    }
    const activeSlot = state.getActiveSurface();
    if (state.compiled) {
      // JS compile already exists (e.g. WASM became ready mid-compile): mount, remap, paint & resume immediately!
      for (const s of state.surfaces.values()) {
        if (s.canvas) ops.mountCompiledOntoSurface(s);
      }
      ops.syncRoleRemapsToSurfaces();
      if (activeSlot) {
        ops.applyStyleToSurface(activeSlot);
        ops.applyHighlightToSurface(activeSlot);
        if (state.previewHoldTransforms.size > 0) state.applyPreviewHoldTransformsToCompiled(activeSlot);
      }
      ops.paintAllSurfaces();
      if (activeSlot) emitFreshActiveRects(activeSlot);
      ops.emitActiveState();
      afterFallback?.();
      return;
    }
    if (afterFallback) state.fallbackQueue.push(afterFallback);
    if (state.fallbackInFlight) return;
    state.lastCompileSig = '';
    const targetBook = state.book;
    const targetScene = activeSlot ? activeSlot.sceneIndex : 0;
    const inFlight = ops.compileAndSwap(targetBook, targetScene, undefined, true, true).then((ok) => {
      // Generation ownership guard: if `setBook` superseded this fallback, NEVER touch the new queue!
      if (state.fallbackInFlight !== inFlight) return false;
      state.fallbackInFlight = null;
      const pending = state.fallbackQueue;
      state.fallbackQueue = [];
      if (!ok || state.disposed || !state.compiled || state.activeEngineMode === 'rust-wasm-gpu') {
        return false;
      }
      for (const cb of pending) cb();
      return true;
    });
    state.fallbackInFlight = inFlight;
  }

  function emitFreshActiveRects(slot: ParticleSurfaceSlot) {
    if (!state.book || slot.id !== state.activeSurfaceId) return;
    const { entities, rects: authoredRects } = extractEntitiesForScene(
      state.book,
      slot.sceneIndex,
      state.paintingNamed,
    );
    const activeNative = state.getSlotNativeRenderer(slot.id);
    const rects =
      state.activeEngineMode === 'rust-wasm-gpu' && activeNative?.isReady()
        ? { ...authoredRects, ...activeNative.readNormRects() }
        : measureCompiledRects(state.compiled, slot.sceneIndex, entities, slot.width, slot.height);
    state.emit({ kind: 'rectsUpdated', rects });
  }

  function canUseNativeForBook(
    targetBook: BookDocument | null,
    slotCount = state.surfaces.size,
  ): boolean {
    const eligibility = evaluateBrushworkNativeEligibility(targetBook);
    state.latestNativeGaps = eligibility.gaps;
    const passes = getBrushworkPortableGpuPasses();
    const runnerFactory = getBrushworkPortableGpuRunnerFactory();
    return Boolean(
      !state.disposed &&
        !state.gpuPermanentlyUnavailable &&
        !state.nativeTransientBlocked &&
        slotCount <= MAX_NATIVE_MULTI_BOARDS &&
        areAllSlotTransitionsNativeCompatible() &&
        targetBook &&
        eligibility.eligible &&
        passes &&
        runnerFactory &&
        state.options.createFreshCanvas,
    );
  }

  function ensureNativeRendererForSlot(
    slot: ParticleSurfaceSlot,
    targetBook: BookDocument,
  ): boolean {
    if (
      state.disposed ||
      state.gpuPermanentlyUnavailable ||
      state.nativeTransientBlocked ||
      state.activeEngineMode !== 'rust-wasm-gpu'
    ) {
      return false;
    }
    const passes = getBrushworkPortableGpuPasses();
    const runnerFactory = getBrushworkPortableGpuRunnerFactory();
    if (!passes || !runnerFactory || !state.options.createFreshCanvas) return false;
    let renderer = state.nativeRenderers.get(slot.id);
    if (!renderer) {
      const slotId = slot.id;
      const created = createPortableBrushworkRenderer({
        createFreshCanvas: state.options.createFreshCanvas,
        passes,
        runnerFactory,
        onReady: () => {
          if (
            state.disposed ||
            !state.book ||
            state.gpuPermanentlyUnavailable ||
            state.nativeTransientBlocked ||
            state.activeEngineMode !== 'rust-wasm-gpu' ||
            state.nativeRenderers.get(slotId) !== created
          ) {
            return;
          }
          const liveSlot = state.surfaces.get(slotId);
          if (!liveSlot) return;
          const container = state.boardContainers.get(slotId);
          if (container) {
            created.reparentTo(container);
            state.syncSurfacePixelRendering();
          }
          if (
            created.loadBook(state.book, liveSlot.sceneIndex) &&
            !state.disposed &&
            !state.gpuPermanentlyUnavailable &&
            !state.nativeTransientBlocked &&
            state.activeEngineMode === 'rust-wasm-gpu' &&
            state.nativeRenderers.get(slotId) === created
          ) {
            state.setJsCanvasVisible(false, liveSlot);
            state.markSlotSnap(slotId);
            if (!syncNativeLookAndHighlightForSlot(liveSlot)) return;
            if (slotId === state.activeSurfaceId) {
              replayLivePreviewsToNative(created, state.book, liveSlot.sceneIndex);
            }
            if (state.userEditedTransition) {
              const mapped = resolveNativeTransitionArgs(
                state.resolveTransitionForScene(liveSlot.sceneIndex),
              );
              if (mapped) {
                created.setTransition(mapped.mode, mapped.strength, mapped.fade, mapped.seed);
              }
            }
            ops.paintSurface(liveSlot);
            if (slotId === state.activeSurfaceId) {
              emitFreshActiveRects(liveSlot);
            }
            if (state.playing && !state.calm) ops.scheduleFrame();
          }
        },
        onContextRestored: () => {
          if (state.disposed || !state.book) return;
          state.nativeTransientBlocked = false;
          tryRecoverNativeBackend();
        },
        onFatalError: (_msg, permanent) => {
          if (state.disposed) return;
          fallBackToJs(Boolean(permanent));
        },
      });
      state.nativeRenderers.set(slotId, created);
      renderer = created;
    }

    if (renderer.getCanvas()) {
      const container = state.boardContainers.get(slot.id);
      if (container) renderer.reparentTo(container);
      const loaded = renderer.loadBook(targetBook, slot.sceneIndex);
      if (
        !loaded ||
        state.disposed ||
        state.gpuPermanentlyUnavailable ||
        state.nativeTransientBlocked ||
        state.activeEngineMode !== 'rust-wasm-gpu' ||
        state.nativeRenderers.get(slot.id) !== renderer
      ) {
        return false;
      }
      state.setJsCanvasVisible(false, slot);
      state.markSlotSnap(slot.id);
      if (!syncNativeLookAndHighlightForSlot(slot)) return false;
      if (slot.id === state.activeSurfaceId) {
        replayLivePreviewsToNative(renderer, targetBook, slot.sceneIndex);
      }
      if (state.userEditedTransition) {
        const mapped = resolveNativeTransitionArgs(state.resolveTransitionForScene(slot.sceneIndex));
        if (mapped) renderer.setTransition(mapped.mode, mapped.strength, mapped.fade, mapped.seed);
      }
    }
    return true;
  }

  function syncNativeBackend(targetBook: BookDocument | null, _targetSceneIndex: number): boolean {
    if (!canUseNativeForBook(targetBook) || !targetBook) {
      if (state.nativeRenderers.size > 0 || state.activeEngineMode === 'rust-wasm-gpu') {
        teardownNativeRenderer();
      }
      return false;
    }

    state.activeEngineMode = 'rust-wasm-gpu';
    state.setJsCanvasVisible(false);
    // Prune any orphaned native renderers whose surface slot was removed.
    for (const id of [...state.nativeRenderers.keys()]) {
      if (!state.surfaces.has(id)) teardownSlotNativeRenderer(id);
    }
    for (const s of state.surfaces.values()) {
      if (!ensureNativeRendererForSlot(s, targetBook)) {
        return false;
      }
      if (
        state.disposed ||
        state.gpuPermanentlyUnavailable ||
        state.nativeTransientBlocked ||
        state.activeEngineMode !== 'rust-wasm-gpu'
      ) {
        return false;
      }
    }
    return true;
  }

  return {
    teardownSlotNativeRenderer,
    teardownNativeRenderer,
    replayLivePreviewsToNative,
    syncNativeLookAndHighlightForSlot,
    syncNativeLookAndHighlight,
    stopNativeTransitionPreview,
    resolveNativeTransitionBetween,
    areAllSlotTransitionsNativeCompatible,
    tryRecoverNativeBackend,
    syncNativeTransitionConfigs,
    fallBackToJs,
    emitFreshActiveRects,
    canUseNativeForBook,
    ensureNativeRendererForSlot,
    syncNativeBackend,
  };
}
