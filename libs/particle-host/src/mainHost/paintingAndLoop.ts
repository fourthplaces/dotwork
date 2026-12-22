import {
  createShow,
  strokePainter,
  type ShowHandle,
} from '@dotwork/particle-shapes';
import type {
  BookBackplate,
  LayerNode,
  RenderStyle,
  SurfaceId,
} from '../protocol.ts';
import { resolveRenderStyle } from '../style.ts';
import {
  evaluateDriverBindings,
  mergeDriverSpecs,
} from '../affordances.ts';
import {
  buildStoryboardTimeline,
  storyboardTickForProgress,
} from '../storyboard.ts';
import {
  measureCompiledRects,
  measureLiveParticleRects,
} from '../rectMeasure.ts';
import {
  canonicalComboKey,
  cloneJson,
  computeStyleDelta,
  entitiesToLayerNodes,
  extractEntitiesForScene,
  mergeStyleDelta,
  type ParticleSurfaceSlot,
} from '../hostHelpers.ts';
import {
  computeBackplateHighlightState,
  touchCompiledScene,
} from '../mainHostBackplates.ts';
import { applyShowDefaultsToSlot } from '../mainHostLookAndTransitions.ts';
import {
  buildActiveStateSnapshots,
  buildBoardCanvasItems,
} from '../mainHostSnapshots.ts';
import type { MainHostOps, MainHostState } from './context.ts';

export function createMainHostPaintingAndLoop(state: MainHostState, ops: MainHostOps) {
  function commitSlotStyleEdit(
    slot: ParticleSurfaceSlot,
    beforeStyle: RenderStyle,
    afterStyle: RenderStyle,
  ) {
    const stepDelta = computeStyleDelta(beforeStyle, afterStyle);
    if (slot.activeVariantIds.length === 0) {
      state.canonicalStyle = cloneJson(afterStyle);
    } else if (slot.activeVariantIds.length === 1) {
      const vid = slot.activeVariantIds[0];
      state.savedVariants = state.savedVariants.map((sv) =>
        sv.id === vid
          ? { ...sv, delta: mergeStyleDelta(sv.delta, stepDelta), style: cloneJson(afterStyle) }
          : sv,
      );
    } else {
      const comboKey = canonicalComboKey(slot.activeVariantIds);
      state.comboOverrides = {
        ...state.comboOverrides,
        [comboKey]: mergeStyleDelta(state.comboOverrides[comboKey] ?? {}, stepDelta),
      };
    }
    for (const s of state.surfaces.values()) {
      s.style = state.composeStyleForSlot(s);
      applyStyleToSurface(s);
      paintSurface(s);
    }
    emitActiveState();
  }

  function applyStyleToSurface(slot: ParticleSurfaceSlot) {
    if (state.activeEngineMode === 'rust-wasm-gpu' && state.getSlotNativeRenderer(slot.id)?.isReady()) {
      ops.syncNativeLookAndHighlightForSlot(slot);
    }
    if (!slot.painter) return;
    const resolved = resolveRenderStyle(slot.style, state.composeEffectiveBookLook());
    slot.painter.wear(resolved);
    slot.painter.set('darkFrom', -0.15);
    slot.painter.set('darkOver', 1.6);
    slot.painter.set('darker', 0.32);
    slot.painter.set('smaller', 0);
  }

  function syncDriverEvaluations(applyTimeScrub: boolean) {
    const specs = mergeDriverSpecs(state.book, state.runtimeDrivers);
    const evaluated = evaluateDriverBindings(state.driverValues, specs);
    state.driverLookOverrides = evaluated.lookOverrides;
    if (state.book) {
      const activeSlot = state.getActiveSurface();
      if (activeSlot) state.behaviorBridge.setScene(state.book, activeSlot.sceneIndex);
    }
    state.behaviorBridge.setDriverDeltas(evaluated.entityTransforms);
    for (const s of state.surfaces.values()) {
      applyStyleToSurface(s);
    }
    if (applyTimeScrub && evaluated.scrubTick !== null) {
      state.tick = evaluated.scrubTick;
    }
  }

  function applyHighlightToSurface(slot: ParticleSurfaceSlot) {
    if (state.activeEngineMode === 'rust-wasm-gpu') {
      const r = state.getSlotNativeRenderer(slot.id);
      if (r?.isReady()) {
        r.setHighlight(slot.id === state.activeSurfaceId ? state.highlightIds : null, state.highlightMode);
      }
    }
    if (!slot.painter) return;
    const activeBackplates: BookBackplate[] = Array.isArray(state.book?.backplates)
      ? state.book!.backplates!
      : [];
    const isActive = slot.id === state.activeSurfaceId;
    const hasHighlight = isActive && Boolean(state.highlightIds && state.highlightIds.length > 0);
    const hlSet = hasHighlight ? new Set(state.highlightIds!) : null;
    const hasBpSizePreview = isActive && state.previewBackplateSizes.size > 0;

    if (typeof slot.painter.setBackplateState === 'function') {
      slot.painter.setBackplateState(
        computeBackplateHighlightState(
          activeBackplates,
          hlSet,
          state.previewBackplateSizes,
          hasBpSizePreview,
        ),
      );
    }

    if (typeof slot.painter.focus !== 'function') return;
    if (!hlSet || !state.compiled || state.compiled.count <= 0) {
      slot.painter.focus(null);
      return;
    }
    const clampedIdx = Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1));
    const pic = state.compiled.picture(clampedIdx);
    const entArr = pic?.entity;
    if (!pic || !entArr || pic.n <= 0) {
      slot.painter.focus(null);
      return;
    }
    const allowed = new Set<number>();
    for (const name of state.highlightIds!) {
      const idx = state.compiled.entityId(name);
      if (idx >= 0) allowed.add(idx);
    }
    const highlightedIsBackplateOnly =
      allowed.size === 0 && activeBackplates.some((bp) => hlSet.has(bp.id));
    if (allowed.size === 0 && !highlightedIsBackplateOnly) {
      slot.painter.focus(null);
      return;
    }
    const mask = new Float32Array(pic.n);
    for (let i = 0; i < pic.n; i++) {
      mask[i] = allowed.has(entArr[i]) ? 1 : 0;
    }
    slot.painter.focus(mask);
  }

  function resizeSurfaceBacking(slot: ParticleSurfaceSlot) {
    if (!slot.canvas) return;
    const w = Math.max(120, Math.round(slot.width));
    const h = Math.max(120, Math.round(slot.height));
    const pixelCapDpr = Math.sqrt(2_350_000 / Math.max(1, w * h * Math.max(1, state.surfaces.size)));
    const effDpr = Math.max(1, Math.min(2, state.dpr || 1, pixelCapDpr));
    const rw = Math.round(w * effDpr);
    const rh = Math.round(h * effDpr);
    if (slot.canvas.width !== rw || slot.canvas.height !== rh) {
      slot.canvas.width = rw;
      slot.canvas.height = rh;
    }
  }

  function detachSurfacePainter(slot: ParticleSurfaceSlot) {
    if (slot.show) {
      try {
        slot.show.letGo();
      } catch {
        // ignore cleanup error
      }
      slot.show = null;
    }
    if (slot.painter) {
      if (state.compiled && state.useGpuCard) {
        const card = slot.painter.card as { drop?: (pic: unknown) => void } | undefined;
        if (typeof card?.drop === 'function') {
          for (let i = 0; i < state.compiled.count; i++) card.drop(state.compiled.picture(i));
        }
      }
      slot.painter.dispose?.();
      slot.painter = null;
    }
    slot.canvas = null;
  }

  function syncRoleRemapsToSurfaces(): boolean {
    const rolesObj = state.roleOverrides.size > 0 ? Object.fromEntries(state.roleOverrides) : null;
    for (const r of state.nativeRenderers.values()) {
      if (r.isReady() && !r.setBaseRoleOverrides(rolesObj)) {
        return false;
      }
    }
    const pairs = state.computeRoleRemapPairs();
    for (const s of state.surfaces.values()) {
      s.painter?.setRoleRemaps?.(pairs);
    }
    return true;
  }

  function mountCompiledOntoSurface(slot: ParticleSurfaceSlot) {
    if (state.activeEngineMode === 'rust-wasm-gpu') {
      return;
    }
    if (!state.compiled || !slot.canvas || state.disposed) return;
    const isTransparent =
      state.transparentGround || Boolean((state.book as Record<string, unknown> | null)?.['transparent']);
    if (!slot.painter) {
      resizeSurfaceBacking(slot);
      try {
        slot.painter = strokePainter(slot.canvas, { transparent: isTransparent });
      } catch {
        return;
      }
    } else {
      slot.painter.setTransparent?.(isTransparent);
    }
    slot.painter.setRoleRemaps?.(state.computeRoleRemapPairs());
    slot.painter.setBackplates?.(state.gpuBackplates.length > 0 ? state.gpuBackplates : null);
    if (state.useGpuCard && slot.painter.card && typeof slot.painter.card.of === 'function') {
      for (let i = 0; i < state.compiled.count; i++) {
        slot.painter.card.of(state.compiled.picture(i));
      }
    }
    if (slot.show) {
      try {
        slot.show.letGo();
      } catch {
        // ignore
      }
    }
    const clampedPage = Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1));
    slot.sceneIndex = clampedPage;
    slot.show = createShow(state.compiled, {
      page: clampedPage,
      ...(state.useGpuCard ? { strokes: slot.painter.strokes } : {}),
    }) as ShowHandle;
    applyStyleToSurface(slot);
    applyShowDefaultsToSlot(slot.show, state.defaultTransition);
    applyHighlightToSurface(slot);
  }

  function flushDurableLiveRects() {
    if (state.activeEngineMode === 'rust-wasm-gpu' && state.getActiveNativeRenderer()?.isReady()) {
      const slot = state.getActiveSurface();
      if (slot) ops.emitFreshActiveRects(slot);
      return;
    }
    if (!state.compiled || !state.book || !state.lastLiveFrameOut?.x || !state.lastLiveFrameOut?.y) {
      return;
    }
    const pic = state.compiled.picture(
      Math.max(0, Math.min(state.lastLiveFrameOut.sceneIndex, state.compiled.count - 1)),
    );
    if (!pic?.entity) return;
    const entities = state.getCachedSceneEntities(state.book, state.lastLiveFrameOut.sceneIndex);
    const rects = measureLiveParticleRects(
      state.lastLiveFrameOut.x,
      state.lastLiveFrameOut.y,
      pic.entity,
      state.compiled,
      entities,
      state.lastLiveFrameOut.width,
      state.lastLiveFrameOut.height,
      8000,
    );
    state.emit({ kind: 'rectsUpdated', rects });
  }

  function paintSurface(slot: ParticleSurfaceSlot): number {
    if (state.disposed) return 0;
    const slotNative = state.getSlotNativeRenderer(slot.id);
    if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
      const isActive = slot.id === state.activeSurfaceId;
      const snap = state.slotSnapNextFrame.delete(slot.id) || !state.playing || state.calm;
      const timeSecs = state.tick / 60;
      const transitionBetween = isActive ? ops.resolveNativeTransitionBetween(timeSecs) : undefined;
      slotNative.drawFrame({
        timeSecs,
        dtSecs: state.playing && !state.calm ? state.lastFrameDtSecs * state.playbackSpeed : 0,
        widthCss: slot.width,
        heightCss: slot.height,
        dpr: state.dpr,
        sceneIndex: slot.sceneIndex,
        sceneName: state.book?.scenes?.[slot.sceneIndex]?.name,
        playing: state.playing,
        calm: state.calm,
        snapToScene: snap,
        storyboardProgress: isActive ? (state.nativeStoryboardProgress ?? undefined) : undefined,
        transitionBetween,
      });
      if (!slotNative.isReady()) return 0;
      if (isActive) {
        const wantsOwnLiveRects = state.geometry.hasObservers();
        const wantsExternalLiveRects =
          Boolean(state.options.onLiveRects) &&
          (!state.options.shouldMeasureLiveRects || state.options.shouldMeasureLiveRects());
        if (state.book && (wantsOwnLiveRects || wantsExternalLiveRects)) {
          const rects = slotNative.readNormRects();
          if (wantsOwnLiveRects) {
            state.commitLiveRectsToGeometry(
              rects,
              state.getCachedSceneEntities(state.book, slot.sceneIndex),
              true,
            );
          }
          if (wantsExternalLiveRects) {
            state.options.onLiveRects?.(rects);
          }
        }
      }
      return slotNative.getDotCount();
    }
    if (!slot.show || !slot.painter) return 0;
    resizeSurfaceBacking(slot);
    if (state.options.behaviorRunner && state.book && slot.id === state.activeSurfaceId) {
      state.behaviorBridge.setScene(state.book, slot.sceneIndex);
      const input = state.options.getBehaviorInput?.() ?? { time: state.tick / 60 };
      state.behaviorBridge.step(state.options.behaviorRunner, state.lastFrameDtSecs, input, {
        onGoToScene: (sceneName) => {
          if (!state.compiled) return;
          const idx = state.compiled.names.indexOf(sceneName);
          if (idx >= 0) slot.show?.tap?.(idx, state.tick);
        },
      });
    }
    let activeShow: ShowHandle = slot.show;
    let renderTick = state.tick;
    if (state.storyboardActive && slot.id === state.activeSurfaceId && state.compiled) {
      const turning =
        typeof slot.show.turning === 'function' ? slot.show.turning(state.storyboardScrubTick) : null;
      if (turning) {
        // Mid-transition: scrub 1:1 forward/backward with scroll progress
        activeShow = slot.show;
        renderTick = state.storyboardScrubTick;
      } else {
        // Settled on a chapter: keep ambient ocean waves, clouds, boat sway & wingbeats alive at 60fps
        const settledPage =
          typeof slot.show.page === 'function'
            ? slot.show.page(state.storyboardScrubTick)
            : slot.sceneIndex;
        const clampedPage = Math.max(0, Math.min(settledPage, state.compiled.count - 1));
        if (!state.storyboardAmbientShow || state.storyboardAmbientPage !== clampedPage) {
          if (state.storyboardAmbientShow) {
            try {
              state.storyboardAmbientShow.letGo();
            } catch {
              // ignore
            }
          }
          state.storyboardAmbientShow = createShow(state.compiled, {
            page: clampedPage,
            ...(state.useGpuCard ? { strokes: slot.painter.strokes } : {}),
          }) as ShowHandle;
          applyShowDefaultsToSlot(state.storyboardAmbientShow, state.defaultTransition);
          state.storyboardAmbientPage = clampedPage;
        }
        activeShow = state.storyboardAmbientShow;
        renderTick = state.storyboardAmbientTick;
      }
    }
    const rawOut = activeShow.at(renderTick);
    const shouldWarp =
      (Boolean(state.options.behaviorRunner) || state.behaviorBridge.hasActiveTransforms()) &&
      Boolean(state.compiled);
    if (shouldWarp && state.book && !state.options.behaviorRunner) {
      state.behaviorBridge.setScene(state.book, slot.sceneIndex);
    }
    const out =
      shouldWarp && state.compiled
        ? state.behaviorBridge.applyToFrame(
            rawOut,
            state.compiled,
            state.compiled.picture(slot.sceneIndex)?.entity,
          )
        : rawOut;
    slot.painter.setClock?.(renderTick / 60);
    slot.painter.paint(out);
    if (slot.id === state.activeSurfaceId && state.compiled && state.book) {
      const wantsOwnLiveRects = state.geometry.hasObservers();
      const wantsExternalLiveRects =
        Boolean(state.options.onLiveRects) &&
        (!state.options.shouldMeasureLiveRects || state.options.shouldMeasureLiveRects());
      const cpuOut =
        out?.x && out?.y
          ? out
          : wantsOwnLiveRects || wantsExternalLiveRects
            ? (activeShow as unknown as { shown?: (t: number) => { at?: (t: number) => typeof out } })
                .shown?.(renderTick)
                ?.at?.(renderTick)
            : null;
      if (cpuOut?.x && cpuOut?.y) {
        state.lastLiveFrameOut = {
          sceneIndex: slot.sceneIndex,
          width: slot.width,
          height: slot.height,
          x: cpuOut.x,
          y: cpuOut.y,
        };
        if (wantsOwnLiveRects || wantsExternalLiveRects) {
          const pic = state.compiled.picture(
            Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1)),
          );
          if (pic?.entity) {
            const entities = state.getCachedSceneEntities(state.book, slot.sceneIndex);
            const liveRects = measureLiveParticleRects(
              cpuOut.x,
              cpuOut.y,
              pic.entity,
              state.compiled,
              entities,
              slot.width,
              slot.height,
              6000,
            );
            if (wantsOwnLiveRects) {
              state.commitLiveRectsToGeometry(liveRects, entities, true);
            }
            if (wantsExternalLiveRects) {
              state.options.onLiveRects?.(liveRects);
            }
          }
        }
      }
    }
    return Number(out?.n ?? out?.count ?? 0);
  }

  function paintAllSurfaces(): number {
    let activeDots = 0;
    for (const slot of state.surfaces.values()) {
      const dots = paintSurface(slot);
      if (slot.id === state.activeSurfaceId) activeDots = dots;
    }
    return activeDots;
  }

  function stopLoop() {
    if (state.rafHandle !== null) {
      globalThis.cancelAnimationFrame?.(state.rafHandle);
      state.rafHandle = null;
    }
  }

  function disposeStoryboardAmbientShow() {
    if (state.storyboardAmbientShow) {
      try {
        state.storyboardAmbientShow.letGo();
      } catch {
        // ignore
      }
      state.storyboardAmbientShow = null;
      state.storyboardAmbientPage = -1;
    }
  }

  function exitStoryboardMode(resumeLoop = false) {
    if (!state.storyboardActive) return;
    state.storyboardActive = false;
    state.storyboardScrubTick = 0;
    state.storyboardBookRef = null;
    state.storyboardTotalTicks = 0;
    disposeStoryboardAmbientShow();
    state.tick = state.storyboardAmbientTick;
    if (state.compiled) {
      for (const s of state.surfaces.values()) {
        if (s.canvas) mountCompiledOntoSurface(s);
      }
      paintAllSurfaces();
    }
    if (resumeLoop && state.playing && !state.calm) {
      state.lastFrameMs = 0;
      scheduleFrame();
    }
  }

  function isStoryboardMidTransition(): boolean {
    if (!state.storyboardActive) return false;
    const slot = state.getActiveSurface();
    if (!slot?.show || typeof slot.show.turning !== 'function') return false;
    return Boolean(slot.show.turning(state.storyboardScrubTick));
  }

  function scrubStoryboardProgress(progress: number) {
    const slot = state.getActiveSurface();
    if (!slot) return;
    if (
      state.activeEngineMode === 'rust-wasm-gpu' &&
      state.getSlotNativeRenderer(slot.id)?.isReady() &&
      state.book
    ) {
      const clamped = Math.max(0, Math.min(1, progress));
      state.nativeStoryboardProgress = clamped;
      state.storyboardActive = true;
      const count = Math.max(1, state.book.scenes?.length ?? 1);
      const nextPage = Math.max(0, Math.min(count - 1, Math.round(clamped * (count - 1))));
      slot.sceneIndex = nextPage;
      slot.activeVariantId = state.sceneKeyFor(nextPage);
      paintAllSurfaces();
      ops.emitFreshActiveRects(slot);
      emitActiveState();
      return;
    }
    if (!state.compiled || !slot.painter) return;
    if (!state.storyboardActive || state.storyboardBookRef !== state.compiled) {
      disposeStoryboardAmbientShow();
      if (slot.show) {
        try {
          slot.show.letGo();
        } catch {
          // ignore
        }
      }
      const timeline = buildStoryboardTimeline({
        compiled: state.compiled,
        book: state.book,
        transitionConfig: state.defaultTransition,
        ...(state.useGpuCard ? { strokes: slot.painter.strokes } : {}),
        resolveTransitionForScene: state.resolveTransitionForScene,
      });
      slot.show = timeline.show;
      state.storyboardTotalTicks = timeline.totalTicks;
      state.storyboardBookRef = state.compiled;
      state.storyboardActive = true;
      applyStyleToSurface(slot);
      applyHighlightToSurface(slot);
    }
    state.storyboardScrubTick = storyboardTickForProgress(progress, state.storyboardTotalTicks);
    const nextPage =
      typeof slot.show?.page === 'function'
        ? slot.show.page(state.storyboardScrubTick)
        : slot.sceneIndex;
    if (Number.isInteger(nextPage) && nextPage >= 0 && nextPage < state.compiled.count) {
      slot.sceneIndex = nextPage;
      slot.activeVariantId = state.sceneKeyFor(nextPage);
    }
    paintAllSurfaces();
    if (isStoryboardMidTransition()) {
      stopLoop();
    } else if (state.playing && !state.calm) {
      scheduleFrame();
    }
  }

  function scheduleFrame() {
    if (
      state.disposed ||
      !state.playing ||
      state.calm ||
      (state.storyboardActive && isStoryboardMidTransition()) ||
      (!state.compiled && !(state.activeEngineMode === 'rust-wasm-gpu' && state.hasAnyReadyNativeRenderer())) ||
      state.surfaces.size === 0 ||
      state.rafHandle !== null
    ) {
      return;
    }
    state.rafHandle = globalThis.requestAnimationFrame?.(onFrame) ?? null;
  }

  function onFrame(nowMs: number) {
    state.rafHandle = null;
    if (
      state.disposed ||
      !state.playing ||
      state.calm ||
      (!state.compiled && !(state.activeEngineMode === 'rust-wasm-gpu' && state.hasAnyReadyNativeRenderer()))
    ) {
      return;
    }
    if (state.storyboardActive && isStoryboardMidTransition()) return;
    let frameDtSecs = 1 / 60;
    if (state.lastFrameMs > 0) {
      const dtMs = Math.max(1, nowMs - state.lastFrameMs);
      state.fpsAvg = state.fpsAvg * 0.9 + (1000 / dtMs) * 0.1;
      frameDtSecs = Math.min(0.05, Math.max(0.001, dtMs / 1000));
    }
    state.lastFrameMs = nowMs;
    state.lastFrameDtSecs = frameDtSecs;
    const tickDelta = frameDtSecs * 60 * state.playbackSpeed;
    if (state.storyboardActive) {
      state.storyboardAmbientTick += tickDelta;
    } else {
      state.tick += tickDelta;
    }
    try {
      const instanceCount = paintAllSurfaces();
      state.statsCounter += 1;
      if (state.statsCounter % 30 === 0) {
        state.emit({ kind: 'statsSampled', fps: Math.round(state.fpsAvg), instanceCount });
      }
    } finally {
      scheduleFrame();
    }
  }

  function buildSurfaceLayers(slot: ParticleSurfaceSlot): LayerNode[] {
    if (!state.book) return [];
    const { entities, rects: authoredRects } = extractEntitiesForScene(
      state.book,
      slot.sceneIndex,
      state.paintingNamed,
    );
    const slotNative = state.getSlotNativeRenderer(slot.id);
    const rects =
      state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()
        ? { ...authoredRects, ...slotNative.readNormRects() }
        : measureCompiledRects(state.compiled, slot.sceneIndex, entities, slot.width, slot.height);
    const withRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
    return entitiesToLayerNodes(withRects);
  }

  function emitBoard() {
    if (state.surfaces.size === 0) return;
    const canvases = buildBoardCanvasItems(state.surfaces.values(), state.book, buildSurfaceLayers);
    state.emit({ kind: 'boardSynced', canvases, activeCanvasId: state.activeSurfaceId });
  }

  function emitActiveState() {
    const slot = state.getActiveSurface();
    if (!slot) return;
    const snap = buildActiveStateSnapshots({
      book: state.book,
      slot,
      compiledCount: state.compiled ? state.compiled.count : null,
      lockedControls: state.lockedControls,
      defaultTransition: state.defaultTransition,
      transitionBySceneKey: state.transitionBySceneKey,
      savedVariants: state.savedVariants,
      candidates: state.candidates,
      previewCandidateId: state.previewCandidateId,
      variantCombos: state.buildVariantCombos(slot),
      driverValues: state.driverValues,
      runtimeDrivers: state.runtimeDrivers,
      calm: state.calm,
      rollMode: state.rollMode,
      canUndo: state.ephemeralPreviewBaseline !== null,
      layers: buildSurfaceLayers(slot),
    });
    state.emit({ kind: 'inspectorUpdated', sections: snap.sections });
    state.emit({ kind: 'playbackSynced', playback: snap.playback });
    state.emit({ kind: 'authoringSynced', authoring: snap.authoring });
    state.emit({ kind: 'layersSynced', surfaceId: slot.id, layers: snap.layers });
    state.emit({ kind: 'playtestSynced', playtest: snap.playtest });
    state.emit({ kind: 'historySynced', canUndo: snap.canUndo, canRedo: snap.canRedo });
  }

  function clearAllActiveBoardPreviews(restoreBaseline = true) {
    const slot = state.getActiveSurface();
    const hadAnyPreview =
      state.previewStyleControls.size > 0 ||
      state.ephemeralPreviewBaseline !== null ||
      state.previewCandidateId !== null ||
      state.previewRoleOverrides.size > 0 ||
      state.previewHoldTransforms.size > 0 ||
      state.previewBackplateSizes.size > 0;
    if (!hadAnyPreview) return;

    const hadPreviewRoles = state.previewRoleOverrides.size > 0;
    const hadCompiledTransformPreview =
      state.previewHoldTransforms.size > 0 || state.previewBackplateSizes.size > 0;
    state.previewStyleControls.clear();
    state.previewRoleOverrides.clear();
    state.previewHoldTransforms.clear();
    state.previewBackplateSizes.clear();
    state.previewCandidateId = null;

    if (hadCompiledTransformPreview) {
      state.restoreBaselineHoldFrames();
      state.compiledFramePreviews.clearBaselines();
    }
    if (state.ephemeralPreviewBaseline !== null) {
      if (restoreBaseline && slot) {
        slot.style = cloneJson(state.ephemeralPreviewBaseline);
      }
      state.ephemeralPreviewBaseline = null;
      if (restoreBaseline && slot) {
        applyStyleToSurface(slot);
      }
    }
    if (hadPreviewRoles) {
      syncRoleRemapsToSurfaces();
    }
    if (slot) {
      const slotNative = state.getSlotNativeRenderer(slot.id);
      if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
        slotNative.clearPreviewControl();
        slotNative.clearAllPreviews();
        if (!state.playing || state.calm) state.markSlotSnap(slot.id);
      } else if (hadCompiledTransformPreview) {
        applyHighlightToSurface(slot);
        touchCompiledScene(state.compiled, slot.sceneIndex);
      }
      paintSurface(slot);
    }
  }

  function switchActiveSurface(nextId: SurfaceId, restoreBaseline = true) {
    if (state.activeSurfaceId === nextId) return;
    clearAllActiveBoardPreviews(restoreBaseline);
    state.activeSurfaceId = nextId;
  }

  function clearPreview(restoreBaseline = true) {
    const slot = state.getActiveSurface();
    const hadNativeStylePreview =
      state.previewStyleControls.size > 0 || state.ephemeralPreviewBaseline !== null;
    state.previewStyleControls.clear();
    const activeNative = state.getSlotNativeRenderer(slot?.id);
    if (hadNativeStylePreview && state.activeEngineMode === 'rust-wasm-gpu' && activeNative?.isReady()) {
      activeNative.clearPreviewControl();
    }
    if (state.ephemeralPreviewBaseline && restoreBaseline && slot) {
      slot.style = cloneJson(state.ephemeralPreviewBaseline);
      state.ephemeralPreviewBaseline = null;
      state.previewCandidateId = null;
      applyStyleToSurface(slot);
      paintSurface(slot);
      return;
    }
    state.previewCandidateId = null;
    state.ephemeralPreviewBaseline = null;
  }

  return {
    commitSlotStyleEdit,
    applyStyleToSurface,
    syncDriverEvaluations,
    applyHighlightToSurface,
    resizeSurfaceBacking,
    detachSurfacePainter,
    syncRoleRemapsToSurfaces,
    mountCompiledOntoSurface,
    flushDurableLiveRects,
    paintSurface,
    paintAllSurfaces,
    stopLoop,
    disposeStoryboardAmbientShow,
    exitStoryboardMode,
    isStoryboardMidTransition,
    scrubStoryboardProgress,
    scheduleFrame,
    buildSurfaceLayers,
    emitBoard,
    emitActiveState,
    clearAllActiveBoardPreviews,
    switchActiveSurface,
    clearPreview,
  };
}
