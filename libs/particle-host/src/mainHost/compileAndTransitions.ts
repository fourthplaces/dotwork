import {
  bookOf,
  createShow,
  dotsAt,
  madeBefore,
  type ShowHandle,
} from '@dotwork/particle-shapes';
import type {
  BookDocument,
  InspectorControlValue,
  RenderStyle,
  SurfaceId,
} from '../protocol.ts';
import {
  applyParticleTransitionControlValue,
  buildParticleTransitionManner,
  cloneParticleTransition,
  compileBookEntityTransitions,
  getParticleTransitionStroke,
  type ParticleTransitionConfig,
} from '../inspector.ts';
import { measureCompiledRects } from '../rectMeasure.ts';
import {
  cloneJson,
  extractEntitiesForScene,
  type ParticleSurfaceSlot,
} from '../hostHelpers.ts';
import {
  applyShowDefaultsToSlot,
  sceneHasEntity,
} from '../mainHostLookAndTransitions.ts';
import { prepareBookForCompile } from '../mainHostSnapshots.ts';
import type { MainHostOps, MainHostState } from './context.ts';

export function createMainHostCompileAndTransitions(state: MainHostState, ops: MainHostOps) {
  function createSurfaceSlot(opts: {
    id?: SurfaceId;
    title: string;
    x: number;
    y: number;
    width: number;
    height: number;
    sceneIndex: number;
    style: RenderStyle;
    activeVariantId?: string | null;
    activeVariantIds?: string[];
    initialCanvas?: HTMLCanvasElement | null;
  }): ParticleSurfaceSlot {
    const id = opts.id ?? `canvas-${state.surfaceCounter++}`;
    const slot: ParticleSurfaceSlot = {
      id,
      title: opts.title,
      x: opts.x,
      y: opts.y,
      width: opts.width,
      height: opts.height,
      sceneIndex: opts.sceneIndex,
      style: cloneJson(opts.style),
      activeVariantId: opts.activeVariantId ?? String(opts.sceneIndex),
      activeVariantIds: opts.activeVariantIds ? [...opts.activeVariantIds] : [],
      canvas: null,
      painter: null,
      show: null,
    };
    state.surfaces.set(id, slot);
    const pendingKey = state.pendingElements.has(id)
      ? id
      : state.surfaces.size === 1 && state.pendingElements.has('main')
        ? 'main'
        : null;
    const el = (pendingKey ? state.pendingElements.get(pendingKey) : null) ?? opts.initialCanvas ?? null;
    if (el) {
      if (pendingKey) state.pendingElements.delete(pendingKey);
      slot.canvas = el;
      if (state.compiled) {
        ops.mountCompiledOntoSurface(slot);
        ops.paintSurface(slot);
      }
    }
    return slot;
  }

  async function compileAndSwap(
    nextBook: BookDocument,
    nextScene: number,
    nextStyle?: RenderStyle,
    preserveLivePreview = false,
    forceJsCompile = false,
  ): Promise<boolean> {
    const seq = ++state.compileSeq;
    const prevBook = state.book;
    state.book = nextBook;
    const prepared = prepareBookForCompile(nextBook, nextScene);
    if (!prepared) {
      state.emit({ kind: 'loadFailed', message: 'Book has no scenes to render.' });
      return false;
    }
    const { clampedScene, multiScene, compileBook, rawBackplates, compileSig: nextCompileSig } = prepared;
    if (!forceJsCompile && nextBook !== prevBook) {
      state.nativeTransientBlocked = false;
    }
    const activeBefore = state.getActiveSurface();
    if (
      !forceJsCompile &&
      (state.compiled || state.activeEngineMode === 'rust-wasm-gpu') &&
      state.surfaces.size > 0 &&
      nextCompileSig === state.lastCompileSig &&
      activeBefore &&
      activeBefore.sceneIndex === (multiScene ? clampedScene : 0)
    ) {
      if (state.activeEngineMode !== 'rust-wasm-gpu') {
        if (ops.tryRecoverNativeBackend()) {
          ops.emitActiveState();
        }
      }
      if (nextStyle) {
        state.canonicalStyle = cloneJson(nextStyle);
        state.ephemeralPreviewBaseline = null;
        state.previewCandidateId = null;
        for (const s of state.surfaces.values()) {
          s.style = state.composeStyleForSlot(s);
          ops.applyStyleToSurface(s);
          ops.paintSurface(s);
        }
        ops.emitActiveState();
      }
      return true;
    }

    // Fast path: 0-gap native Brushwork books execute directly on per-slot Rust WASM + PortableGpu
    // with ZERO JS `bookOf()` compilation and ZERO extra WebGL2 `strokePainter` context!
    const useNativeFastPath =
      !forceJsCompile && ops.canUseNativeForBook(nextBook, Math.max(1, state.surfaces.size));
    if (useNativeFastPath) {
      state.compiled = null;
      state.lastCompileSig = nextCompileSig;
      state.clearLivePreviewState();
      if (nextStyle) state.canonicalStyle = cloneJson(nextStyle);
      const resolvedInitialStyle: RenderStyle = cloneJson(state.canonicalStyle);
      if (state.surfaces.size === 0) {
        const heroW = Math.max(480, Math.min(820, Math.round(state.stageWidth - 520)));
        const heroH = Math.max(360, Math.min(580, Math.round(state.stageHeight - 170)));
        const initialSceneIdx = multiScene ? clampedScene : 0;
        const initialKey = state.sceneKeyFor(initialSceneIdx, nextBook);
        const firstTitle =
          nextBook.scenes?.[clampedScene]?.name ||
          (multiScene ? `Scene ${clampedScene + 1}` : nextBook.name || 'Canvas 1');
        const first = createSurfaceSlot({
          title: firstTitle,
          x: Math.round((state.stageWidth - heroW) / 2),
          y: Math.round((state.stageHeight - heroH) / 2) - 10,
          width: heroW,
          height: heroH,
          sceneIndex: initialSceneIdx,
          style: resolvedInitialStyle,
          activeVariantId: initialKey,
          initialCanvas: state.fallbackCanvas,
        });
        state.activeSurfaceId = first.id;
      } else {
        const maxSceneIdx = Math.max(0, (nextBook.scenes?.length ?? 1) - 1);
        for (const s of state.surfaces.values()) {
          if (s.id === state.activeSurfaceId) {
            const targetIdx = multiScene ? clampedScene : 0;
            const targetKey = state.sceneKeyFor(targetIdx, nextBook);
            s.sceneIndex = targetIdx;
            if (!state.savedVariants.some((sv) => sv.id === s.activeVariantId)) {
              s.activeVariantId = targetKey;
              s.title = nextBook.scenes?.[targetIdx]?.name || s.title;
            }
          } else {
            s.sceneIndex = multiScene ? Math.max(0, Math.min(s.sceneIndex, maxSceneIdx)) : 0;
          }
          if (nextStyle) {
            s.style = state.composeStyleForSlot(s);
          }
        }
      }
      const activeSlot = state.getActiveSurface();
      const activeIdx = activeSlot ? activeSlot.sceneIndex : 0;
      if (!ops.syncNativeBackend(nextBook, activeIdx)) {
        return false;
      }
      const dotCount = ops.paintAllSurfaces();
      const { entities, rects: authoredRects, palette } = extractEntitiesForScene(
        nextBook,
        activeIdx,
        state.paintingNamed,
      );
      const activeNative = state.getActiveNativeRenderer();
      const rects = activeNative?.isReady()
        ? { ...authoredRects, ...activeNative.readNormRects() }
        : authoredRects;
      const entitiesWithRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
      state.emit({
        kind: 'documentLoaded',
        sceneIndex: activeIdx,
        entities: entitiesWithRects,
        rects,
        palette,
        instanceCount: dotCount,
      });
      ops.emitBoard();
      ops.emitActiveState();
      if (state.playing && !state.calm) ops.scheduleFrame();
      return true;
    }

    // Decode any Paperclip `Backplate(imageUrl: ...)` planes whose RGBA8 pixels aren't in memory yet
    const hydratedBackplates = await Promise.all(
      rawBackplates.map(async (bp) => {
        if (!bp) return bp;
        if (bp.pixels && (bp.width ?? 0) > 0 && (bp.height ?? 0) > 0) return bp;
        const url = typeof bp.imageUrl === 'string' && bp.imageUrl.trim() ? bp.imageUrl.trim() : null;
        if (!url) return bp;
        const decoded = await state.decodeBackplateUrl(url);
        if (!decoded) return bp;
        return {
          ...bp,
          pixels: decoded.pixels,
          width: decoded.width,
          height: decoded.height,
        };
      }),
    );
    if (seq !== state.compileSeq || state.disposed) return false;
    if (state.book && hydratedBackplates.length > 0) {
      state.book = { ...state.book, backplates: hydratedBackplates };
    }

    state.gpuBackplates = hydratedBackplates
      .filter((bp) => bp && bp.pixels && (bp.width ?? 0) > 0 && (bp.height ?? 0) > 0)
      .map((bp) => ({
        id: bp.id,
        pixels: bp.pixels!,
        width: bp.width!,
        height: bp.height!,
        depth: bp.depth,
        size: bp.size,
        parallax: bp.parallax,
        parallaxDuration: bp.parallaxDuration,
        drift: bp.drift,
        sway: (bp as { sway?: [number, number, number] }).sway,
        pulse: (bp as { pulse?: [number, number, number] }).pulse,
        wrap: bp.wrap,
        opacity: bp.opacity,
        visible: bp.visible !== false,
      }));

    try {
      state.emit({ kind: 'loadProgress', detail: 'Compiling particle simulation…', value: 0.72 });
      const budget = Math.round(dotsAt(state.stageWidth, state.stageHeight) * 1.25);
      const built = bookOf(
        { book: compileBook, paintingNamed: state.paintingNamed },
        { rate: 60, budget },
      );

      let lastPct = -1;
      await madeBefore(built, (done: number, total: number) => {
        const frac = total > 0 ? done / total : 1;
        const pct = Math.round(frac * 20);
        if (pct !== lastPct) {
          lastPct = pct;
          state.emit({
            kind: 'loadProgress',
            detail: 'Preparing GPU particle sheets…',
            value: 0.76 + 0.18 * frac,
          });
        }
      });

      if (seq !== state.compileSeq || state.disposed) return false;
      state.emit({ kind: 'loadProgress', detail: 'Painting first frame…', value: 0.96 });

      // Drop old GPU textures from existing painters before swapping `compiled`
      if (state.compiled && state.compiled !== built && state.useGpuCard) {
        for (const s of state.surfaces.values()) {
          const card = s.painter?.card as { drop?: (pic: unknown) => void } | undefined;
          if (typeof card?.drop === 'function') {
            for (let i = 0; i < state.compiled.count; i++) card.drop(state.compiled.picture(i));
          }
        }
      }
      state.compiled = built;
      state.lastCompileSig = nextCompileSig;
      if (!preserveLivePreview) state.clearLivePreviewState();

      if (nextStyle) state.canonicalStyle = cloneJson(nextStyle);
      const resolvedInitialStyle: RenderStyle = cloneJson(state.canonicalStyle);

      if (state.surfaces.size === 0) {
        const heroW = Math.max(480, Math.min(820, Math.round(state.stageWidth - 520)));
        const heroH = Math.max(360, Math.min(580, Math.round(state.stageHeight - 170)));
        const initialSceneIdx = multiScene ? clampedScene : 0;
        const initialKey = state.sceneKeyFor(initialSceneIdx, nextBook);
        const firstTitle =
          nextBook.scenes?.[clampedScene]?.name ||
          (multiScene ? `Scene ${clampedScene + 1}` : nextBook.name || 'Canvas 1');
        const first = createSurfaceSlot({
          title: firstTitle,
          x: Math.round((state.stageWidth - heroW) / 2),
          y: Math.round((state.stageHeight - heroH) / 2) - 10,
          width: heroW,
          height: heroH,
          sceneIndex: initialSceneIdx,
          style: resolvedInitialStyle,
          activeVariantId: initialKey,
          initialCanvas: state.fallbackCanvas,
        });
        state.activeSurfaceId = first.id;
      } else {
        for (const s of state.surfaces.values()) {
          if (s.id === state.activeSurfaceId) {
            const targetIdx = multiScene ? clampedScene : 0;
            const targetKey = state.sceneKeyFor(targetIdx, nextBook);
            s.sceneIndex = targetIdx;
            if (!state.savedVariants.some((sv) => sv.id === s.activeVariantId)) {
              s.activeVariantId = targetKey;
              s.title = nextBook.scenes?.[targetIdx]?.name || s.title;
            }
          } else {
            if (!multiScene) s.sceneIndex = 0;
            else s.sceneIndex = Math.max(0, Math.min(s.sceneIndex, built.count - 1));
          }
          if (nextStyle) {
            s.style = state.composeStyleForSlot(s);
          }
          if (s.canvas) ops.mountCompiledOntoSurface(s);
        }
      }

      const activeSlot = state.getActiveSurface();
      const activeIdx = activeSlot ? activeSlot.sceneIndex : 0;
      if (!forceJsCompile) {
        ops.syncNativeBackend(nextBook, activeIdx);
      }
      if (preserveLivePreview && activeSlot && state.activeEngineMode !== 'rust-wasm-gpu') {
        if (state.previewRoleOverrides.size > 0 || state.roleOverrides.size > 0) {
          ops.syncRoleRemapsToSurfaces();
        }
        if (state.previewHoldTransforms.size > 0) {
          state.applyPreviewHoldTransformsToCompiled(activeSlot);
        }
        if (state.previewBackplateSizes.size > 0) {
          ops.applyHighlightToSurface(activeSlot);
        }
      }
      const dotCount = ops.paintAllSurfaces();
      const { entities, rects: authoredRects, palette } = extractEntitiesForScene(
        nextBook,
        activeIdx,
        state.paintingNamed,
      );
      const activeNative = state.getActiveNativeRenderer();
      const rects =
        state.activeEngineMode === 'rust-wasm-gpu' && activeNative?.isReady()
          ? { ...authoredRects, ...activeNative.readNormRects() }
          : measureCompiledRects(
              built,
              activeIdx,
              entities,
              activeSlot?.width ?? state.stageWidth,
              activeSlot?.height ?? state.stageHeight,
            );
      const entitiesWithRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
      state.emit({
        kind: 'documentLoaded',
        sceneIndex: activeIdx,
        entities: entitiesWithRects,
        rects,
        palette,
        instanceCount: dotCount,
      });
      ops.emitBoard();
      ops.emitActiveState();
      if (state.playing && !state.calm) ops.scheduleFrame();
      return true;
    } catch (err) {
      state.emit({ kind: 'loadFailed', message: err instanceof Error ? err.message : String(err) });
      return false;
    }
  }

  function playTransitionBetween(
    slot: ParticleSurfaceSlot,
    fromIdx: number,
    toIdx: number,
    cfg: ParticleTransitionConfig,
  ) {
    if (!state.compiled || state.compiled.count < 2 || !slot.painter) return;
    const byEntity = compileBookEntityTransitions(state.book, state.compiled, fromIdx, toIdx);
    const manner = {
      ...buildParticleTransitionManner(cfg),
      ...(byEntity ? { byEntity } : {}),
    };
    if (slot.show) {
      try {
        slot.show.letGo();
      } catch {
        // ignore
      }
    }
    slot.show = createShow(state.compiled, {
      page: fromIdx,
      ...(state.useGpuCard ? { strokes: slot.painter.strokes } : {}),
    }) as ShowHandle;
    applyShowDefaultsToSlot(slot.show, cfg);
    slot.show.tap?.(toIdx, state.tick, manner);
    if (state.activeEngineMode !== 'rust-wasm-gpu' && state.userEditedTransition) {
      ops.syncNativeTransitionConfigs();
    }
    ops.applyHighlightToSurface(slot);
    ops.paintSurface(slot);
    if (state.playing && !state.calm) ops.scheduleFrame();
  }

  function replayTransitionOnSlot(slot: ParticleSurfaceSlot) {
    const slotNative = state.getSlotNativeRenderer(slot.id);
    if (
      slot.id === state.activeSurfaceId &&
      state.activeEngineMode === 'rust-wasm-gpu' &&
      slotNative?.isReady() &&
      state.book
    ) {
      const count = state.book.scenes?.length ?? 0;
      if (count < 2) return;
      const targetIdx = Math.max(0, Math.min(slot.sceneIndex, count - 1));
      const fromIdx = targetIdx > 0 ? targetIdx - 1 : 1;
      if (state.userEditedTransition) {
        ops.syncNativeTransitionConfigs({ onlySlotId: slot.id });
        if (state.activeEngineMode !== 'rust-wasm-gpu' || !state.getSlotNativeRenderer(slot.id)?.isReady()) {
          return;
        }
      }
      const cfgDuration = state.userEditedTransition
        ? Number(state.resolveTransitionForScene(targetIdx).values?.duration)
        : NaN;
      const durationSecs =
        Number.isFinite(cfgDuration) && cfgDuration > 0
          ? cfgDuration
          : slotNative.transitionDuration(fromIdx, targetIdx);
      ops.stopNativeTransitionPreview();
      state.nativeTransitionWindow = null;
      if (state.playing && !state.calm) {
        // Snap to `fromIdx` and play smoothly into `targetIdx` on the active rAF loop!
        slotNative.drawFrame({
          timeSecs: state.tick / 60,
          dtSecs: 0,
          widthCss: slot.width,
          heightCss: slot.height,
          dpr: state.dpr,
          sceneIndex: fromIdx,
          sceneName: state.book.scenes[fromIdx]?.name,
          playing: false,
          calm: false,
          snapToScene: true,
        });
        state.slotSnapNextFrame.delete(slot.id);
        slotNative.drawFrame({
          timeSecs: state.tick / 60,
          dtSecs: 1 / 60,
          widthCss: slot.width,
          heightCss: slot.height,
          dpr: state.dpr,
          sceneIndex: targetIdx,
          sceneName: state.book.scenes[targetIdx]?.name,
          playing: true,
          calm: false,
          snapToScene: false,
        });
        ops.scheduleFrame();
        return;
      }
      // Paused / calm authoring preview: animate smoothly 0 -> 1 via `stepBetween` without altering global `playing`.
      const startMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const preview = { from: fromIdx, to: targetIdx, startMs, durationSecs, raf: null as number | null };
      state.nativeTransitionPreview = preview;
      const stepPreview = () => {
        if (
          state.disposed ||
          state.nativeTransitionPreview !== preview ||
          state.activeEngineMode !== 'rust-wasm-gpu' ||
          !state.getSlotNativeRenderer(slot.id)?.isReady()
        ) {
          return;
        }
        const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
        const elapsedMs = now - preview.startMs;
        const durMs = Math.max(50, preview.durationSecs * 1000);
        ops.paintSurface(slot);
        if (elapsedMs >= durMs) {
          state.nativeTransitionPreview = null;
          state.markSlotSnap(slot.id);
          ops.paintSurface(slot);
          ops.emitFreshActiveRects(slot);
          return;
        }
        preview.raf = globalThis.requestAnimationFrame?.(stepPreview) ?? null;
      };
      stepPreview();
      return;
    }
    if (!state.compiled || state.compiled.count < 2 || !slot.painter) return;
    const targetIdx = Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1));
    const fromIdx = targetIdx > 0 ? targetIdx - 1 : 1;
    const cfg = state.resolveTransitionForScene(targetIdx);
    playTransitionBetween(slot, fromIdx, targetIdx, cfg);
  }

  function previewEntityTransitionOnSlot(
    slot: ParticleSurfaceSlot,
    targetEntityId: string | null | undefined,
    phase: 'enter' | 'exit',
  ) {
    if (!state.compiled || state.compiled.count < 2 || !slot.painter || !state.book) return;
    const currentIdx = Math.max(0, Math.min(slot.sceneIndex, state.compiled.count - 1));
    if (!targetEntityId) {
      replayTransitionOnSlot(slot);
      return;
    }
    // Find a scene where targetEntityId is absent so Enter or Exit fires cleanly for that entity
    const scenes = state.book.scenes ?? [];
    const preferredOrder: number[] = [];
    if (phase === 'enter') {
      if (currentIdx > 0) preferredOrder.push(currentIdx - 1);
      if (currentIdx + 1 < scenes.length) preferredOrder.push(currentIdx + 1);
    } else {
      if (currentIdx + 1 < scenes.length) preferredOrder.push(currentIdx + 1);
      if (currentIdx > 0) preferredOrder.push(currentIdx - 1);
    }
    for (let i = 0; i < scenes.length; i++) {
      if (i !== currentIdx && !preferredOrder.includes(i)) preferredOrder.push(i);
    }
    const absentIdx = preferredOrder.find((idx) => !sceneHasEntity(scenes[idx]?.holds, targetEntityId));
    if (absentIdx === undefined) {
      replayTransitionOnSlot(slot);
      return;
    }
    const fromIdx = phase === 'enter' ? absentIdx : currentIdx;
    const toIdx = phase === 'enter' ? currentIdx : absentIdx;
    const cfg = state.resolveTransitionForScene(toIdx);
    playTransitionBetween(slot, fromIdx, toIdx, cfg);
  }

  function applyTransitionControl(
    controlId: string,
    value: InspectorControlValue,
    targetEntityId?: string | null,
  ): boolean {
    if (controlId === 'entity.transition.previewIn' || controlId === 'entity.transition.previewOut') {
      const slot = state.getActiveSurface();
      if (!slot) return false;
      const phase = controlId === 'entity.transition.previewIn' ? 'enter' : 'exit';
      previewEntityTransitionOnSlot(slot, targetEntityId, phase);
      state.emit({
        kind: 'cueFired',
        cueId: `preview:${phase}:${targetEntityId ?? slot.sceneIndex}`,
        source: 'manual',
      });
      return true;
    }
    if (!controlId.startsWith('particle.transition.')) return false;
    const slot = state.getActiveSurface();
    if (!slot) return false;
    const key = state.sceneKeyFor(slot.sceneIndex);

    if (controlId === 'particle.transition.preview') {
      replayTransitionOnSlot(slot);
      state.emit({ kind: 'cueFired', cueId: `preview:${slot.sceneIndex}`, source: 'manual' });
      return true;
    }

    if (controlId === 'particle.transition.scope') {
      if (value === 'state') {
        if (!state.transitionBySceneKey.has(key)) {
          state.transitionBySceneKey.set(key, cloneParticleTransition(state.defaultTransition));
        }
      } else if (value === 'all') {
        state.transitionBySceneKey.delete(key);
      } else {
        return false;
      }
      if (state.userEditedTransition) {
        ops.syncNativeTransitionConfigs({ onlySceneIndex: slot.sceneIndex });
      }
      ops.emitActiveState();
      return true;
    }

    const isStateScoped = state.transitionBySceneKey.has(key);
    const currentCfg = isStateScoped ? state.transitionBySceneKey.get(key)! : state.defaultTransition;
    const nextCfg = applyParticleTransitionControlValue(currentCfg, controlId, value);
    if (!nextCfg) return false;

    if (isStateScoped) {
      state.transitionBySceneKey.set(key, nextCfg);
    } else {
      state.defaultTransition = nextCfg;
      for (const s of state.surfaces.values()) {
        if (s.show) applyShowDefaultsToSlot(s.show, state.defaultTransition);
      }
    }
    state.userEditedTransition = true;
    ops.syncNativeTransitionConfigs(isStateScoped ? { onlySceneIndex: slot.sceneIndex } : undefined);
    ops.emitActiveState();
    return true;
  }

  function buildMannerForSlot(
    baseSceneIndex: number,
    targetSceneIndex: number,
    mannerName?: string,
    durationSecs?: number,
  ): Record<string, unknown> {
    const cfg = state.resolveTransitionForScene(targetSceneIndex);
    const baseManner = buildParticleTransitionManner(cfg, durationSecs);
    let named: Record<string, unknown> = {};
    if (mannerName && state.compiled && typeof state.compiled.manner === 'function') {
      try {
        named = state.compiled.manner(mannerName) ?? {};
      } catch {
        named = {};
      }
    }
    const byEntity = state.compiled
      ? compileBookEntityTransitions(state.book, state.compiled, baseSceneIndex, targetSceneIndex)
      : null;
    return {
      ...baseManner,
      ...named,
      ...(typeof durationSecs === 'number' && Number.isFinite(durationSecs)
        ? { duration: durationSecs }
        : {}),
      ...(byEntity ? { byEntity } : {}),
    };
  }

  function applyStatePatchOnSlot(
    slot: ParticleSurfaceSlot,
    statePatch: Record<string, unknown>,
    mannerName?: string,
    durationSecs?: number,
  ) {
    if (state.activeEngineMode === 'rust-wasm-gpu' && !state.compiled) {
      ops.fallBackToJs(false, () => {
        if (!state.compiled || state.activeEngineMode === 'rust-wasm-gpu') return;
        const refreshed = state.surfaces.get(slot.id) ?? state.getActiveSurface();
        if (refreshed) applyStatePatchOnSlot(refreshed, statePatch, mannerName, durationSecs);
      });
      return;
    }
    if (!state.compiled || !slot.show || typeof slot.show.tap !== 'function') return;
    const cfg = state.resolveTransitionForScene(slot.sceneIndex);
    slot.show.set('stroke', getParticleTransitionStroke(cfg));
    const manner = buildMannerForSlot(slot.sceneIndex, slot.sceneIndex, mannerName, durationSecs);
    slot.show.tap(statePatch, state.tick, manner);
    ops.paintSurface(slot);
    ops.emitActiveState();
  }

  function goToSceneOnSlot(
    slot: ParticleSurfaceSlot,
    targetIdx: number,
    durationSecs?: number,
    variantIdOverride?: string | null,
    mannerName?: string,
    variantIdsOverride?: string[],
  ) {
    const isNativeSlot = slot.id === state.activeSurfaceId && state.activeEngineMode === 'rust-wasm-gpu';
    if (!isNativeSlot && !state.compiled) return;
    state.restoreBaselineHoldFrames();
    const hadPreviewRoles = slot.id === state.activeSurfaceId && state.previewRoleOverrides.size > 0;
    state.previewStyleControls.clear();
    state.ephemeralPreviewBaseline = null;
    state.previewCandidateId = null;
    if (slot.id === state.activeSurfaceId) {
      state.previewRoleOverrides.clear();
    }
    state.previewHoldTransforms.clear();
    state.previewBackplateSizes.clear();
    if (hadPreviewRoles) {
      ops.syncRoleRemapsToSurfaces();
    }
    const nextVariantIds = variantIdsOverride ? [...variantIdsOverride] : [];
    slot.activeVariantIds = nextVariantIds;
    slot.style = state.composeStyleForSlot(slot);
    ops.applyStyleToSurface(slot);
    const totalScenes = state.compiled ? state.compiled.count : Math.max(1, state.book?.scenes?.length ?? 1);
    const clamped = Math.max(0, Math.min(targetIdx, totalScenes - 1));
    const prevIdx = slot.sceneIndex;
    if (slot.show && state.compiled) {
      const cfg = state.resolveTransitionForScene(clamped);
      slot.show.set('stroke', getParticleTransitionStroke(cfg));
      const manner = buildMannerForSlot(prevIdx, clamped, mannerName, durationSecs);
      if (typeof slot.show.tap === 'function' && clamped !== prevIdx) {
        slot.show.tap(clamped, state.tick, manner);
      }
    }
    state.cueLookOverrides = null;
    state.nativeStoryboardProgress = null;
    slot.sceneIndex = clamped;
    const nextKey = state.sceneKeyFor(clamped);
    slot.activeVariantId = variantIdOverride ?? nextVariantIds[0] ?? nextKey;
    const scName = state.book?.scenes?.[clamped]?.name;
    if (!variantIdOverride && scName) slot.title = scName;
    const slotNative = state.getSlotNativeRenderer(slot.id);
    if (state.activeEngineMode === 'rust-wasm-gpu' && slotNative?.isReady()) {
      if (slot.id === state.activeSurfaceId) ops.stopNativeTransitionPreview();
      slotNative.clearPreviewControl();
      slotNative.clearAllPreviews();
      if (state.userEditedTransition) {
        ops.syncNativeTransitionConfigs({ onlySlotId: slot.id });
      }
      const liveNative = state.getSlotNativeRenderer(slot.id);
      if (
        slot.id === state.activeSurfaceId &&
        state.activeEngineMode === 'rust-wasm-gpu' &&
        liveNative?.isReady()
      ) {
        if (clamped !== prevIdx && (!state.playing || state.calm)) {
          const cfgDur = state.userEditedTransition
            ? Number(state.resolveTransitionForScene(clamped).values?.duration)
            : NaN;
          const resolvedDur =
            typeof durationSecs === 'number' && Number.isFinite(durationSecs) && durationSecs > 0
              ? durationSecs
              : Number.isFinite(cfgDur) && cfgDur > 0
                ? cfgDur
                : liveNative.transitionDuration(prevIdx, clamped);
          // Interactive click shows settled target immediately; subsequent `seek(t)` or timed
          // filmstrip capture samples exact `stepBetween(prevIdx, clamped, t / resolvedDur)`!
          state.nativeTransitionWindow = {
            from: prevIdx,
            to: clamped,
            durationSecs: resolvedDur,
            sampling: false,
          };
          state.markSlotSnap(slot.id);
        } else {
          state.nativeTransitionWindow = null;
          if (!state.playing || state.calm) state.markSlotSnap(slot.id);
        }
      }
    }
    if (state.activeEngineMode !== 'rust-wasm-gpu' && state.userEditedTransition) {
      ops.syncNativeTransitionConfigs();
    }
    ops.applyHighlightToSurface(slot);
    ops.paintSurface(slot);
    if (state.book && slot.id === state.activeSurfaceId) {
      ops.emitFreshActiveRects(slot);
    }
    state.emit({ kind: 'cueFired', cueId: `scene:${clamped}`, source: 'manual' });
    ops.emitBoard();
    ops.emitActiveState();
  }

  return {
    createSurfaceSlot,
    compileAndSwap,
    playTransitionBetween,
    replayTransitionOnSlot,
    previewEntityTransitionOnSlot,
    applyTransitionControl,
    buildMannerForSlot,
    applyStatePatchOnSlot,
    goToSceneOnSlot,
  };
}
