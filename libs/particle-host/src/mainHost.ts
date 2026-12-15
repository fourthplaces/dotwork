// Multi-surface Main-Thread Particle StageHost + AuthoringHost.
// Shares ONE CompiledBook across N live sibling canvases (e.g. Scene 1 beside Scene 6 of The Gull,
// or Crafted beside a Rolled painterly take), with full 6-block DSL parity via sampler.ts:
//   Roll (Sweet | Explore | Wild), Sweep 4, Preview, Morph A↔B, Pick subset, Locks,
//   + Save Current / Remove Variant, Spawn Surface, Undo/Redo, and River/Apart Transitions.

import {
  createStageGeometryChannel,
  type NodeRect,
  type StageInteractionHost,
} from '@dotwork/stage-protocol';
import {
  bookOf,
  createShow,
  dotsAt,
  madeBefore,
  PLAIN,
  strokePainter,
  type CompiledBook,
  type PainterBackplate,
  type ShowHandle,
} from '@dotwork/particle-shapes';
import {
  exploreControls,
  interpolateControlMaps,
  type AuthoringHost,
  type AuthoringSnapshot,
  type BoardCanvasItem,
  type BookBackplate,
  type BookDocument,
  type BookHold,
  type Box,
  type InspectorControlValue,
  type InspectorSection,
  type LayerNode,
  type PlaybackSnapshot,
  type PlaytestCandidateItem,
  type RenderedEntity,
  type RendererCommand,
  type RendererFact,
  type RenderStyle,
  type RollMode,
  type StageHost,
  type SurfaceId,
  type SurfaceSpawnSource,
  type Swatch,
  type VariantComboItem,
  type VariantItem,
  type VariantPatchItem,
} from './protocol.ts';
import { DEFAULT_STYLE_KNOBS } from './protocol.ts';
import { DEFAULT_PALETTE } from './palette.ts';
import { resolveRenderStyle } from './style.ts';
import {
  DEFAULT_PARTICLE_TRANSITION,
  applyParticleTransitionControlValue,
  buildParticleTransitionManner,
  buildParticleTransitionSection,
  cloneParticleTransition,
  compileBookEntityTransitions,
  getParticleTransitionStroke,
  inspectSceneSections,
  particleInspectorAdapter,
  sanitizeEntitiesForCompile,
  sanitizeHoldsForCompile,
  type ParticleTransitionConfig,
} from './inspector.ts';
import {
  computeEntityNormRect,
  type PaintingResolver,
} from './rectMeasure.ts';
import {
  createParticleBehaviorBridge,
  type BridgeBehaviorInput,
  type BridgeBehaviorRunner,
} from './behaviorBridge.ts';
import {
  describeBookInterface,
  evaluateDriverBindings,
  mergeDriverSpecs,
  resolveCueTransition,
  type DriverBindingMap,
} from './affordances.ts';
import {
  buildStoryboardTimeline,
  storyboardTickForProgress,
} from './storyboard.ts';
import {
  measureCompiledRects,
  measureLiveParticleRects,
} from './rectMeasure.ts';
import { loadBrushworkWasm, type BrushworkNativeGap } from './brushworkWasm.ts';
import {
  createPortableBrushworkRenderer,
  evaluateBrushworkNativeEligibility,
  getBrushworkPortableGpuPasses,
  getBrushworkPortableGpuRunnerFactory,
  subscribeBrushworkPortableGpuConfig,
  type PortableBrushworkRenderer,
} from './portableStageHost.ts';

export type MainStageHostOptions = {
  resolvePainting?: PaintingResolver;
  useGpuCard?: boolean;
  transparent?: boolean;
  behaviorRunner?: BridgeBehaviorRunner;
  getBehaviorInput?: () => BridgeBehaviorInput;
  /** Optional 60fps out-of-band callback receiving live measured normalized particle rects on each painted tick. */
  onLiveRects?: (rects: Record<string, Box>) => void;
  /** Optional predicate to skip live per-frame measurement when no observer is subscribed (0 allocs when idle). */
  shouldMeasureLiveRects?: () => boolean;
  /** Factory creating a brand-new untouched `<canvas>` inside the host surface container (powers fresh-canvas WebGPU → WebGL2 PortableGpu sessions). */
  createFreshCanvas?: () => HTMLCanvasElement;
};

import {
  applyStyleDelta,
  applyStyleValuesMap,
  canonicalComboKey,
  cloneJson,
  computeStyleDelta,
  countStyleDeltaKeys,
  entitiesToLayerNodes,
  extractEntitiesForScene,
  formatPatchVal,
  hexToRgbUnit,
  mergeStyleDelta,
  prettyName,
  type ParticleEphemeralCandidate,
  type ParticleSavedVariant,
  type ParticleSurfaceSlot,
  type StyleDelta,
} from "./hostHelpers.ts";

export function createMainStageHost(
  fallbackCanvas: HTMLCanvasElement,
  options: MainStageHostOptions = {},
): StageHost {
  const { resolvePainting = () => null, useGpuCard = true } = options;
  const listeners = new Set<(fact: RendererFact) => void>();
  const emit = (fact: RendererFact) => {
    for (const listener of [...listeners]) listener(fact);
  };

  let stageWidth = 1280;
  let stageHeight = 800;
  let dpr = 1;
  let book: BookDocument | null = null;
  let compiled: CompiledBook | null = null;
  let gpuBackplates: PainterBackplate[] = [];
  const decodedBackplateCache = new Map<
    string,
    { pixels: Uint8Array; width: number; height: number }
  >();

  async function decodeBackplateUrl(
    url: string,
  ): Promise<{ pixels: Uint8Array; width: number; height: number } | null> {
    const cached = decodedBackplateCache.get(url);
    if (cached) return cached;
    if (typeof fetch !== 'function' || typeof document === 'undefined') return null;
    try {
      const resp = await fetch(url);
      if (!resp.ok) return null;
      const blob = await resp.blob();
      let width = 0;
      let height = 0;
      let pixels: Uint8Array | null = null;
      if (typeof createImageBitmap === 'function') {
        const bmp = await createImageBitmap(blob);
        width = bmp.width;
        height = bmp.height;
        const c = document.createElement('canvas');
        c.width = width;
        c.height = height;
        const ctx = c.getContext('2d', { willReadFrequently: true });
        if (ctx) {
          ctx.drawImage(bmp, 0, 0);
          const imgData = ctx.getImageData(0, 0, width, height);
          pixels = new Uint8Array(imgData.data.buffer, imgData.data.byteOffset, imgData.data.byteLength);
        }
        bmp.close?.();
      }
      if (!pixels || width <= 0 || height <= 0) return null;
      const entry = { pixels, width, height };
      if (decodedBackplateCache.size >= 48) {
        const firstKey = decodedBackplateCache.keys().next().value;
        if (firstKey !== undefined) decodedBackplateCache.delete(firstKey);
      }
      decodedBackplateCache.set(url, entry);
      return entry;
    } catch {
      return null;
    }
  }
  let playing = true;
  let calm = false;
  let driverValues: Record<string, number> = { scroll: 0 };
  let runtimeDrivers: DriverBindingMap = {};
  let driverLookOverrides: Record<string, number> = {};
  let hostLookOverrides: Record<string, unknown> | null = null;
  let cueLookOverrides: Record<string, unknown> | null = null;
  let highlightIds: string[] | null = null;
  let highlightMode: 'dim' | 'isolate' = 'dim';
  let nativeRenderer: PortableBrushworkRenderer | null = null;
  let activeEngineMode: 'rust-wasm-gpu' | 'js-fallback' = 'js-fallback';
  let latestNativeGaps: BrushworkNativeGap[] = [];
  let gpuPermanentlyUnavailable = false;
  let nativeForceJsForCurrentSession = false;
  let nativeSnapNextFrame = true;
  let nativeStoryboardProgress: number | null = null;
  let activeBoardContainer: HTMLElement | null = null;
  let tick = 0;
  let playbackSpeed = 1;
  let storyboardActive = false;
  let storyboardScrubTick = 0;
  let storyboardTotalTicks = 0;
  let storyboardBookRef: CompiledBook | null = null;
  let storyboardAmbientShow: ShowHandle | null = null;
  let storyboardAmbientPage = -1;
  let storyboardAmbientTick = 0;
  let compileSeq = 0;
  let lastCompileSig = '';
  let disposed = false;
  let rafHandle: number | null = null;
  let lastFrameMs = 0;
  let fpsAvg = 60;
  let statsCounter = 0;
  let surfaceCounter = 1;
  let rollSeq = 1;
  let sweepSeq = 1;
  let variantSeq = 1;

  let rollMode: RollMode = 'explore15';
  let defaultTransition: ParticleTransitionConfig = cloneParticleTransition(DEFAULT_PARTICLE_TRANSITION);
  const transitionBySceneKey = new Map<string, ParticleTransitionConfig>();
  const behaviorBridge = createParticleBehaviorBridge();
  const lockedControls = new Set<string>();
  let canonicalStyle: RenderStyle = { look: 'brushed', knobs: { ...DEFAULT_STYLE_KNOBS } };
  let savedVariants: ParticleSavedVariant[] = [];
  let comboOverrides: Record<string, StyleDelta> = {};
  let candidates: ParticleEphemeralCandidate[] = [];
  let previewCandidateId: string | null = null;
  /** Single transactional baseline for uncommitted style/Roll/Sweep previews (zero parallel undo stack). */
  let ephemeralPreviewBaseline: RenderStyle | null = null;
  /** Active `previewControl("style.*")` entries mirrored across native GPU and JS fallback. */
  const previewStyleControls = new Map<string, InspectorControlValue>();

  function commitSlotStyleEdit(
    slot: ParticleSurfaceSlot,
    beforeStyle: RenderStyle,
    afterStyle: RenderStyle,
  ) {
    const stepDelta = computeStyleDelta(beforeStyle, afterStyle);
    if (slot.activeVariantIds.length === 0) {
      canonicalStyle = cloneJson(afterStyle);
    } else if (slot.activeVariantIds.length === 1) {
      const vid = slot.activeVariantIds[0];
      savedVariants = savedVariants.map((sv) =>
        sv.id === vid
          ? { ...sv, delta: mergeStyleDelta(sv.delta, stepDelta), style: cloneJson(afterStyle) }
          : sv,
      );
    } else {
      const comboKey = canonicalComboKey(slot.activeVariantIds);
      comboOverrides = {
        ...comboOverrides,
        [comboKey]: mergeStyleDelta(comboOverrides[comboKey] ?? {}, stepDelta),
      };
    }
    for (const s of surfaces.values()) {
      s.style = composeStyleForSlot(s);
      applyStyleToSurface(s);
      paintSurface(s);
    }
    emitActiveState();
  }

  let activeSurfaceId: SurfaceId = '';
  const surfaces = new Map<SurfaceId, ParticleSurfaceSlot>();
  const pendingElements = new Map<SurfaceId, HTMLCanvasElement>();

  function sceneKeyFor(idx: number, sourceBook: BookDocument | null = book): string {
    const raw = sourceBook?.scenes?.[idx] as { id?: string } | undefined;
    return typeof raw?.id === 'string' && raw.id ? raw.id : String(idx);
  }

  function resolveTransitionForScene(idx: number): ParticleTransitionConfig {
    return transitionBySceneKey.get(sceneKeyFor(idx)) ?? defaultTransition;
  }

  function composeStyleForSlot(slot: ParticleSurfaceSlot): RenderStyle {
    let composed = cloneJson(canonicalStyle);
    const activeSet = new Set(slot.activeVariantIds);
    // 1. Apply individual checked variants in declaration order
    for (const sv of savedVariants) {
      if (activeSet.has(sv.id)) {
        composed = applyStyleDelta(composed, sv.delta);
      }
    }
    // 2. Apply matching multi-variant combo overrides ordered by specificity (2-way, 3-way, ...)
    const matchingCombos = Object.entries(comboOverrides)
      .map(([key, delta]) => ({ key, ids: key.split('+').filter(Boolean), delta }))
      .filter((entry) => entry.ids.length >= 2 && entry.ids.every((id) => activeSet.has(id)))
      .sort((a, b) => a.ids.length - b.ids.length || a.key.localeCompare(b.key));
    for (const combo of matchingCombos) {
      composed = applyStyleDelta(composed, combo.delta);
    }
    return composed;
  }

  function buildVariantCombos(slot: ParticleSurfaceSlot): VariantComboItem[] {
    const labelById = new Map(savedVariants.map((sv) => [sv.id, sv.label]));
    const activeComboKey =
      slot.activeVariantIds.length >= 2 ? canonicalComboKey(slot.activeVariantIds) : '';
    const out: VariantComboItem[] = [];
    for (const [id, delta] of Object.entries(comboOverrides)) {
      const ids = id.split('+').filter((vid) => labelById.has(vid));
      const overrideCount = countStyleDeltaKeys(delta);
      if (ids.length < 2 || overrideCount === 0) continue;
      out.push({
        id,
        variantIds: ids,
        label: ids.map((vid) => labelById.get(vid) ?? vid).join(' + '),
        overrideCount,
        active: activeComboKey === id,
      });
    }
    return out;
  }

  function paintingNamed(name: string): unknown {
    const inline = (book as { paintings?: Record<string, unknown> } | null)?.paintings?.[name];
    if (inline) return inline;
    const resolved = resolvePainting(name);
    if (resolved) return resolved;
    // Safe fallback dot painting so a missing/unresolved asset never crashes the stage.
    return {
      width: 100,
      height: 100,
      palette: ['#fbbf24', '#fde68a', '#ffffff'],
      x: [0, 0.18, -0.18, 0, 0, 0.12, -0.12, 0.12, -0.12],
      y: [0, 0, 0, 0.18, -0.18, 0.12, 0.12, -0.12, -0.12],
      c: [2, 1, 1, 1, 1, 0, 0, 0, 0],
    };
  }

  function getActiveSurface(): ParticleSurfaceSlot | null {
    return surfaces.get(activeSurfaceId) ?? surfaces.values().next().value ?? null;
  }

  function composeEffectiveBookLook(): unknown {
    const rawBookLook = (book as { look?: unknown } | null)?.look;
    const baseObj =
      rawBookLook && typeof rawBookLook === 'object'
        ? { ...(rawBookLook as Record<string, unknown>) }
        : typeof rawBookLook === 'string'
          ? { preset: rawBookLook }
          : {};
    const hasExtra =
      Boolean(hostLookOverrides && Object.keys(hostLookOverrides).length > 0) ||
      Boolean(cueLookOverrides && Object.keys(cueLookOverrides).length > 0) ||
      Object.keys(driverLookOverrides).length > 0;
    if (!hasExtra) return rawBookLook;
    return {
      ...baseObj,
      ...(hostLookOverrides ?? {}),
      ...(cueLookOverrides ?? {}),
      ...driverLookOverrides,
    };
  }

  function setJsCanvasVisible(visible: boolean) {
    const display = visible ? 'block' : 'none';
    if (fallbackCanvas?.style) {
      fallbackCanvas.style.display = display;
    }
    const activeSlot = getActiveSurface();
    if (activeSlot?.canvas && activeSlot.canvas !== fallbackCanvas && activeSlot.canvas.style) {
      activeSlot.canvas.style.display = display;
    }
  }

  function teardownNativeRenderer() {
    if (nativeRenderer) {
      nativeRenderer.dispose();
      nativeRenderer = null;
    }
    activeEngineMode = 'js-fallback';
    setJsCanvasVisible(true);
  }

  function composeNativeLookForSlot(slot?: ParticleSurfaceSlot | null): Record<string, unknown> | null {
    const out: Record<string, unknown> = {};
    if (hostLookOverrides) Object.assign(out, hostLookOverrides);
    if (cueLookOverrides) Object.assign(out, cueLookOverrides);
    for (const [k, v] of Object.entries(driverLookOverrides)) out[k] = v;
    const rawBookLook = (book as { look?: Record<string, unknown> } | null)?.look;
    // When transactional `previewStyleControls` are active on native GPU, `nativeRenderer.previewControl`
    // owns those style preview entries; base look overrides stay anchored to the durable baseline.
    const effectiveSlotStyle =
      previewStyleControls.size > 0 && ephemeralPreviewBaseline ? ephemeralPreviewBaseline : slot?.style;
    if (effectiveSlotStyle) {
      if (effectiveSlotStyle.overrides) {
        Object.assign(out, effectiveSlotStyle.overrides);
      }
      if (
        typeof effectiveSlotStyle.knobs?.vivid === 'number' &&
        Number.isFinite(effectiveSlotStyle.knobs.vivid) &&
        Math.abs(effectiveSlotStyle.knobs.vivid - DEFAULT_STYLE_KNOBS.vivid) > 1e-4
      ) {
        const authoredVivid =
          typeof out.vivid === 'number'
            ? out.vivid
            : typeof rawBookLook?.vivid === 'number'
              ? rawBookLook.vivid
              : 1.0;
        out.vivid = authoredVivid * effectiveSlotStyle.knobs.vivid;
      }
      if (
        typeof effectiveSlotStyle.knobs?.fat === 'number' &&
        Number.isFinite(effectiveSlotStyle.knobs.fat) &&
        Math.abs(effectiveSlotStyle.knobs.fat - DEFAULT_STYLE_KNOBS.fat) > 1e-4
      ) {
        const authoredWide =
          typeof out.wideBy === 'number'
            ? out.wideBy
            : typeof rawBookLook?.wideBy === 'number'
              ? rawBookLook.wideBy
              : 1.0;
        out.wideBy = authoredWide * effectiveSlotStyle.knobs.fat;
      }
    }
    return Object.keys(out).length > 0 ? out : null;
  }

  function replayLivePreviewsToNative(targetBook: BookDocument, sceneIdx: number) {
    if (!nativeRenderer?.isReady()) return;
    for (const [cid, val] of previewStyleControls.entries()) {
      nativeRenderer.previewControl(targetBook, sceneIdx, cid, val);
    }
    for (const [role, hex] of previewRoleOverrides.entries()) {
      nativeRenderer.previewControl(targetBook, sceneIdx, `role.${role}`, hex);
    }
    for (const [bpId, size] of previewBackplateSizes.entries()) {
      nativeRenderer.previewControl(targetBook, sceneIdx, 'entity.size', size, bpId);
    }
    for (const [eid, patch] of previewHoldTransforms.entries()) {
      if (patch.x !== undefined) nativeRenderer.previewControl(targetBook, sceneIdx, 'entity.x', patch.x, eid);
      if (patch.y !== undefined) nativeRenderer.previewControl(targetBook, sceneIdx, 'entity.y', patch.y, eid);
      if (patch.size !== undefined) nativeRenderer.previewControl(targetBook, sceneIdx, 'entity.size', patch.size, eid);
      if (patch.depth !== undefined) nativeRenderer.previewControl(targetBook, sceneIdx, 'entity.depth', patch.depth, eid);
    }
  }

  function syncNativeLookAndHighlight() {
    if (!nativeRenderer?.isReady()) return;
    nativeRenderer.setBaseLookOverrides(composeNativeLookForSlot(getActiveSurface()));
    nativeRenderer.setBaseRoleOverrides(
      roleOverrides.size > 0 ? Object.fromEntries(roleOverrides) : null,
    );
    nativeRenderer.setHighlight(highlightIds, highlightMode);
  }

  let userEditedTransition = false;
  let nativeFallbackReason: 'none' | 'transition' | 'other' = 'none';
  let fallbackInFlight: Promise<boolean> | null = null;
  let fallbackQueue: Array<() => void> = [];
  let nativeTransitionWindow: {
    from: number;
    to: number;
    durationSecs: number;
    sampling: boolean;
  } | null = null;
  let nativeTransitionPreview: {
    from: number;
    to: number;
    startMs: number;
    durationSecs: number;
    raf: number | null;
  } | null = null;

  function stopNativeTransitionPreview() {
    if (!nativeTransitionPreview) return;
    if (nativeTransitionPreview.raf !== null) {
      globalThis.cancelAnimationFrame?.(nativeTransitionPreview.raf);
    }
    nativeTransitionPreview = null;
  }

  function resolveNativeTransitionBetween(
    timeSecs: number,
  ): { from: number; to: number; progress: number } | undefined {
    if (nativeTransitionPreview) {
      const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const durMs = Math.max(50, nativeTransitionPreview.durationSecs * 1000);
      const progress = Math.max(0, Math.min(1, (now - nativeTransitionPreview.startMs) / durMs));
      return {
        from: nativeTransitionPreview.from,
        to: nativeTransitionPreview.to,
        progress,
      };
    }
    if (nativeTransitionWindow?.sampling && (!playing || calm)) {
      const progress = Math.max(
        0,
        Math.min(1, Math.max(0, timeSecs) / Math.max(0.05, nativeTransitionWindow.durationSecs)),
      );
      return {
        from: nativeTransitionWindow.from,
        to: nativeTransitionWindow.to,
        progress,
      };
    }
    return undefined;
  }

  const NATIVE_WIND_MODES = new Set(['starry', 'vortices', 'tide', 'trade', 'gather', 'still']);
  const NATIVE_RIVER_MODES = new Set(['wind', 'swirl', 'loops']);

  function resolveNativeTransitionArgs(
    cfg: ParticleTransitionConfig,
  ): { mode: string; strength: number; fade: number; seed: number; durationSecs?: number } | null {
    const vals = cfg.values ?? {};
    const rawDuration = Number(vals.duration);
    const durationSecs = Number.isFinite(rawDuration) && rawDuration > 0 ? rawDuration : undefined;
    const rawSeed = Number(vals.seed ?? 1);
    const seed = Number.isFinite(rawSeed) ? Math.max(0, Math.round(rawSeed)) : 1;
    if (cfg.kind === 'wind') {
      const windMode = String(vals.windMode ?? 'starry');
      if (!NATIVE_WIND_MODES.has(windMode)) return null;
      const rawStrength = Number(vals.wind ?? vals.strength ?? 1.0);
      return {
        mode: windMode,
        strength: Number.isFinite(rawStrength) ? rawStrength : 1.0,
        fade: 0.0,
        seed,
        durationSecs,
      };
    }
    if (cfg.kind === 'river') {
      const river = String(vals.river ?? 'wind');
      if (!NATIVE_RIVER_MODES.has(river)) return null;
      return { mode: river, strength: 1.0, fade: 0.0, seed, durationSecs };
    }
    if (cfg.kind === 'whirl') {
      const rawStrength = Number(vals.strength ?? 1.0);
      return {
        mode: 'swirl',
        strength: Number.isFinite(rawStrength) ? rawStrength : 1.0,
        fade: 0.0,
        seed,
        durationSecs,
      };
    }
    if (cfg.kind === 'morph') {
      // Direct positional morph: `original` with strength=0 glides directly without wind dispersion.
      return { mode: 'original', strength: 0.0, fade: 0.0, seed: 0, durationSecs };
    }
    // JS-only transition families (e.g. `burst`, non-native rivers) fall back honestly to JS.
    return null;
  }

  function syncNativeTransitionConfig(cfg: ParticleTransitionConfig) {
    const mapped = resolveNativeTransitionArgs(cfg);
    if (!mapped) {
      if (activeEngineMode === 'rust-wasm-gpu') {
        nativeFallbackReason = 'transition';
        fallBackToJs(false);
      }
      return;
    }
    if (
      activeEngineMode !== 'rust-wasm-gpu' &&
      nativeFallbackReason === 'transition' &&
      !gpuPermanentlyUnavailable &&
      book
    ) {
      nativeForceJsForCurrentSession = false;
      nativeFallbackReason = 'none';
      const activeSlot = getActiveSurface();
      syncNativeBackend(book, activeSlot ? activeSlot.sceneIndex : 0);
    }
    if (!nativeRenderer?.isReady()) return;
    nativeRenderer.setTransition(mapped.mode, mapped.strength, mapped.fade, mapped.seed);
  }

  function fallBackToJs(permanent = false, afterFallback?: () => void) {
    if (permanent) gpuPermanentlyUnavailable = true;
    else nativeForceJsForCurrentSession = true;
    if (nativeFallbackReason !== 'transition') {
      nativeFallbackReason = 'other';
    }
    stopNativeTransitionPreview();
    nativeTransitionWindow = null;
    teardownNativeRenderer();
    if (disposed || !book) {
      fallbackQueue = [];
      return;
    }
    const activeSlot = getActiveSurface();
    if (compiled) {
      // JS compile already exists (e.g. WASM became ready mid-compile): mount, remap, paint & resume immediately!
      for (const s of surfaces.values()) {
        if (s.canvas) mountCompiledOntoSurface(s);
      }
      syncRoleRemapsToSurfaces();
      if (activeSlot) {
        applyStyleToSurface(activeSlot);
        applyHighlightToSurface(activeSlot);
        if (previewHoldTransforms.size > 0) applyPreviewHoldTransformsToCompiled(activeSlot);
      }
      paintAllSurfaces();
      if (activeSlot) emitFreshActiveRects(activeSlot);
      emitActiveState();
      afterFallback?.();
      return;
    }
    if (afterFallback) fallbackQueue.push(afterFallback);
    if (fallbackInFlight) return;
    lastCompileSig = '';
    const targetBook = book;
    const targetScene = activeSlot ? activeSlot.sceneIndex : 0;
    const inFlight = compileAndSwap(targetBook, targetScene, undefined, true).then((ok) => {
      // Generation ownership guard: if `setBook` superseded this fallback, NEVER touch the new queue!
      if (fallbackInFlight !== inFlight) return false;
      fallbackInFlight = null;
      const pending = fallbackQueue;
      fallbackQueue = [];
      if (!ok || disposed || !compiled || activeEngineMode === 'rust-wasm-gpu') return false;
      for (const cb of pending) cb();
      return true;
    });
    fallbackInFlight = inFlight;
  }

  function emitFreshActiveRects(slot: ParticleSurfaceSlot) {
    if (!book || slot.id !== activeSurfaceId) return;
    const { entities, rects: authoredRects } = extractEntitiesForScene(book, slot.sceneIndex, paintingNamed);
    const rects =
      activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()
        ? { ...authoredRects, ...nativeRenderer.readNormRects() }
        : measureCompiledRects(compiled, slot.sceneIndex, entities, slot.width, slot.height);
    emit({ kind: 'rectsUpdated', rects });
  }

  function syncNativeBackend(targetBook: BookDocument | null, targetSceneIndex: number): boolean {
    const eligibility = evaluateBrushworkNativeEligibility(targetBook);
    latestNativeGaps = eligibility.gaps;
    const passes = getBrushworkPortableGpuPasses();
    const runnerFactory = getBrushworkPortableGpuRunnerFactory();
    const canUseNative = Boolean(
      !disposed &&
        !gpuPermanentlyUnavailable &&
        !nativeForceJsForCurrentSession &&
        surfaces.size <= 1 &&
        targetBook &&
        eligibility.eligible &&
        passes &&
        runnerFactory &&
        options.createFreshCanvas,
    );
    if (!canUseNative || !targetBook) {
      if (nativeRenderer) teardownNativeRenderer();
      return false;
    }

    if (!nativeRenderer) {
      nativeRenderer = createPortableBrushworkRenderer({
        createFreshCanvas: options.createFreshCanvas!,
        passes: passes!,
        runnerFactory: runnerFactory!,
        onReady: () => {
          if (disposed || !book || !nativeRenderer) return;
          const activeSlot = getActiveSurface();
          const idx = activeSlot ? activeSlot.sceneIndex : 0;
          if (activeBoardContainer) {
            nativeRenderer.reparentTo(activeBoardContainer);
          }
          if (nativeRenderer.loadBook(book, idx)) {
            activeEngineMode = 'rust-wasm-gpu';
            setJsCanvasVisible(false);
            nativeSnapNextFrame = true;
            syncNativeLookAndHighlight();
            replayLivePreviewsToNative(book, idx);
            if (userEditedTransition) syncNativeTransitionConfig(resolveTransitionForScene(idx));
            if (activeSlot) {
              paintSurface(activeSlot);
              emitFreshActiveRects(activeSlot);
            }
            if (playing && !calm) scheduleFrame();
          }
        },
        onContextRestored: () => {
          if (disposed || !book) return;
          nativeForceJsForCurrentSession = false;
          const activeSlot = getActiveSurface();
          syncNativeBackend(book, activeSlot ? activeSlot.sceneIndex : 0);
        },
        onFatalError: (_msg, permanent) => {
          if (disposed) return;
          fallBackToJs(Boolean(permanent));
        },
      });
    }

    activeEngineMode = 'rust-wasm-gpu';
    setJsCanvasVisible(false);
    if (nativeRenderer.getCanvas()) {
      if (activeBoardContainer) nativeRenderer.reparentTo(activeBoardContainer);
      nativeRenderer.loadBook(targetBook, targetSceneIndex);
      nativeSnapNextFrame = true;
      syncNativeLookAndHighlight();
      replayLivePreviewsToNative(targetBook, targetSceneIndex);
      if (userEditedTransition) syncNativeTransitionConfig(resolveTransitionForScene(targetSceneIndex));
    }
    return true;
  }

  const unsubPortableConfig = subscribeBrushworkPortableGpuConfig(() => {
    if (disposed || !book) return;
    const activeSlot = getActiveSurface();
    syncNativeBackend(book, activeSlot ? activeSlot.sceneIndex : 0);
  });

  void loadBrushworkWasm()
    .then(() => {
      if (disposed || !book) return;
      const activeSlot = getActiveSurface();
      syncNativeBackend(book, activeSlot ? activeSlot.sceneIndex : 0);
    })
    .catch(() => {
      // Headless/no-WASM test environments continue on js-fallback cleanly.
    });

  function applyStyleToSurface(slot: ParticleSurfaceSlot) {
    if (slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
      syncNativeLookAndHighlight();
    }
    if (!slot.painter) return;
    const resolved = resolveRenderStyle(slot.style, composeEffectiveBookLook());
    slot.painter.wear(resolved);
    slot.painter.set('darkFrom', -0.15);
    slot.painter.set('darkOver', 1.6);
    slot.painter.set('darker', 0.32);
    slot.painter.set('smaller', 0);
  }

  function syncDriverEvaluations(applyTimeScrub: boolean) {
    const specs = mergeDriverSpecs(book, runtimeDrivers);
    const evaluated = evaluateDriverBindings(driverValues, specs);
    driverLookOverrides = evaluated.lookOverrides;
    if (book) {
      const activeSlot = getActiveSurface();
      if (activeSlot) behaviorBridge.setScene(book, activeSlot.sceneIndex);
    }
    behaviorBridge.setDriverDeltas(evaluated.entityTransforms);
    for (const s of surfaces.values()) {
      applyStyleToSurface(s);
    }
    if (applyTimeScrub && evaluated.scrubTick !== null) {
      tick = evaluated.scrubTick;
    }
  }

  function applyShowDefaultsToSlot(targetShow: ShowHandle, cfg: ParticleTransitionConfig = defaultTransition) {
    const defaults: Record<string, unknown> = {
      ...PLAIN,
      ...buildParticleTransitionManner(cfg),
      stroke: getParticleTransitionStroke(cfg),
    };
    for (const k of Object.keys(defaults)) targetShow.set(k, defaults[k]);
  }

  type PreviewHoldPatch = { x?: number; y?: number; size?: number; depth?: number };
  const previewHoldTransforms = new Map<string, PreviewHoldPatch>();
  const previewBackplateSizes = new Map<string, number>();
  type SavedFrame = { x: number; y: number; z: number; size: number };
  type LiveHoldingRef = {
    id: number;
    entity: string;
    frame?: { x: number; y: number; z: number; size: number; held?: Array<{ x: number; y: number; z: number; size: number; entityName?: string }> };
    made?: { sum?: string; targetFrames?: Array<{ x: number; y: number; z: number; entityName?: string; offset?: [number, number, number] }> };
  };
  const baselineHoldFrames = new Map<object, SavedFrame>();
  const baselineThreadFrames = new Map<object, { x: number; y: number; z: number }>();

  type CompiledPictureLike = {
    touch?: () => void;
    made?: {
      top?: {
        holdings?: () => LiveHoldingRef[];
        who?: () => Array<{ id: number; entity: string }>;
      };
      things?: CompiledPictureLike[];
    };
  };

  function collectCompiledPictures(pic: unknown, out: CompiledPictureLike[] = []): CompiledPictureLike[] {
    if (!pic || typeof pic !== 'object') return out;
    const p = pic as CompiledPictureLike;
    if (typeof p.made?.top?.holdings === 'function') {
      out.push(p);
    }
    if (Array.isArray(p.made?.things)) {
      for (const child of p.made.things) {
        collectCompiledPictures(child, out);
      }
    }
    return out;
  }

  function touchCompiledScene(sceneIdx: number) {
    if (!compiled || compiled.count <= 0) return;
    const clampedIdx = Math.max(0, Math.min(sceneIdx, compiled.count - 1));
    const pic = compiled.picture(clampedIdx);
    const innerPics = collectCompiledPictures(pic);
    for (const inner of innerPics) {
      inner.touch?.();
    }
    if (!innerPics.includes(pic as CompiledPictureLike)) {
      (pic as CompiledPictureLike | null)?.touch?.();
    }
  }

  function restoreBaselineHoldFrames() {
    if (baselineHoldFrames.size === 0 && baselineThreadFrames.size === 0) return;
    for (const [frameObj, saved] of baselineHoldFrames.entries()) {
      const f = frameObj as SavedFrame;
      f.x = saved.x;
      f.y = saved.y;
      f.z = saved.z;
      f.size = saved.size;
    }
    for (const [tfObj, saved] of baselineThreadFrames.entries()) {
      const tf = tfObj as { x: number; y: number; z: number };
      tf.x = saved.x;
      tf.y = saved.y;
      tf.z = saved.z;
    }
    if (compiled && compiled.count > 0) {
      for (let i = 0; i < compiled.count; i++) {
        touchCompiledScene(i);
      }
    }
  }

  function clearLivePreviewState() {
    restoreBaselineHoldFrames();
    previewStyleControls.clear();
    if (ephemeralPreviewBaseline !== null) {
      ephemeralPreviewBaseline = null;
      previewCandidateId = null;
      for (const s of surfaces.values()) {
        s.style = composeStyleForSlot(s);
      }
    }
    previewRoleOverrides.clear();
    previewHoldTransforms.clear();
    previewBackplateSizes.clear();
    baselineHoldFrames.clear();
    baselineThreadFrames.clear();
  }

  function applyPreviewHoldTransformsToCompiled(slot: ParticleSurfaceSlot): boolean {
    if (!book || !compiled || compiled.count <= 0) return false;
    const clampedIdx = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
    const pic = compiled.picture(clampedIdx);
    const innerPics = collectCompiledPictures(pic);
    const holdings: Array<LiveHoldingRef & { entityName: string }> = [];
    for (const inner of innerPics) {
      const hs = inner.made?.top?.holdings?.();
      const who = inner.made?.top?.who?.();
      if (hs && hs.length > 0) {
        for (let i = 0; i < hs.length; i++) {
          const h = hs[i]!;
          const entityName =
            who?.[i]?.entity ??
            h.entity ??
            (h as { shapeId?: string }).shapeId ??
            '';
          if (entityName) holdings.push({ ...h, entity: entityName, entityName });
        }
      }
    }
    if (holdings.length === 0) return false;

    const sc = book.scenes?.[clampedIdx];
    const sceneWide = ((typeof (sc as { wide?: number } | undefined)?.wide === 'number'
      ? (sc as { wide?: number }).wide!
      : 1) || 1) * 2.4;

    // Snapshot baseline frames for all holdings and Thread targetFrames once per compiled scene.
    for (const h of holdings) {
      if (h.frame && !baselineHoldFrames.has(h.frame)) {
        baselineHoldFrames.set(h.frame, {
          x: h.frame.x,
          y: h.frame.y,
          z: h.frame.z,
          size: h.frame.size,
        });
      }
      if (h.frame?.held) {
        for (const anc of h.frame.held) {
          if (!baselineHoldFrames.has(anc)) {
            baselineHoldFrames.set(anc, { x: anc.x, y: anc.y, z: anc.z, size: anc.size });
          }
        }
      }
      if (h.made?.sum === 'thread' && Array.isArray(h.made.targetFrames)) {
        for (const tf of h.made.targetFrames) {
          if (!baselineThreadFrames.has(tf)) {
            baselineThreadFrames.set(tf, { x: tf.x, y: tf.y, z: tf.z });
          }
        }
      }
    }

    // Build parent -> child hold map for the active scene so dragging a parent moves its nested subtree.
    const parentOf = new Map<string, string>();
    const explicitDepthSet = new Set<string>();
    const walkHolds = (holds: Record<string, BookHold> | undefined, parentId: string | null) => {
      if (!holds) return;
      for (const [id, h] of Object.entries(holds)) {
        if (parentId) parentOf.set(id, parentId);
        if (h && typeof h.depth === 'number' && Number.isFinite(h.depth)) {
          explicitDepthSet.add(id);
        }
        if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
          walkHolds(h.children, id);
        }
      }
    };
    walkHolds(sc?.holds, null);

    // Compute effective world frame for every entity from baseline + active preview overrides.
    const baseByEntity = new Map<string, SavedFrame>();
    for (const h of holdings) {
      if (h.frame && !baseByEntity.has(h.entity)) {
        baseByEntity.set(h.entity, baselineHoldFrames.get(h.frame)!);
      }
    }
    const resolvedByEntity = new Map<string, SavedFrame>();
    const resolveEntityFrame = (eid: string): SavedFrame | null => {
      const cached = resolvedByEntity.get(eid);
      if (cached) return cached;
      const base = baseByEntity.get(eid);
      if (!base) return null;
      let x = base.x;
      let y = base.y;
      let z = base.z;
      let size = base.size;
      const pid = parentOf.get(eid);
      if (pid) {
        const pBase = baseByEntity.get(pid);
        const pNow = resolveEntityFrame(pid);
        if (pBase && pNow && pBase.size > 0) {
          const k = pNow.size / pBase.size;
          x = pNow.x + (base.x - pBase.x) * k;
          y = pNow.y + (base.y - pBase.y) * k;
          size = base.size * k;
          if (!explicitDepthSet.has(eid)) {
            z = pNow.z + (base.z - pBase.z) * k;
          }
        }
      }
      const ov = previewHoldTransforms.get(eid);
      if (ov) {
        if (ov.x !== undefined) x = ov.x * sceneWide;
        if (ov.y !== undefined) y = ov.y * sceneWide;
        if (ov.size !== undefined) size = ov.size;
        if (ov.depth !== undefined) z = ov.depth * sceneWide;
      }
      const out = { x, y, z, size };
      resolvedByEntity.set(eid, out);
      return out;
    };

    for (const h of holdings) {
      if (h.frame) {
        const next = resolveEntityFrame(h.entity);
        if (next) {
          h.frame.x = next.x;
          h.frame.y = next.y;
          h.frame.z = next.z;
          h.frame.size = next.size;
        }
        if (h.frame.held) {
          for (const anc of h.frame.held) {
            if (!anc.entityName) continue;
            const ancNext = resolveEntityFrame(anc.entityName);
            if (ancNext) {
              anc.x = ancNext.x;
              anc.y = ancNext.y;
              anc.z = ancNext.z;
              anc.size = ancNext.size;
            }
          }
        }
      }
      if (h.made?.sum === 'thread' && Array.isArray(h.made.targetFrames)) {
        for (const tf of h.made.targetFrames) {
          if (!tf.entityName) continue;
          const next = resolveEntityFrame(tf.entityName);
          const off = tf.offset ?? [0, 0, 0];
          if (next) {
            tf.x = next.x + off[0];
            tf.y = next.y + off[1];
            tf.z = next.z + off[2];
          }
        }
      }
    }

    touchCompiledScene(clampedIdx);
    return true;
  }

  function applyHighlightToSurface(slot: ParticleSurfaceSlot) {
    if (slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
      nativeRenderer.setHighlight(highlightIds, highlightMode);
    }
    if (!slot.painter) return;
    const activeBackplates: BookBackplate[] = Array.isArray(book?.backplates) ? book!.backplates! : [];
    const isActive = slot.id === activeSurfaceId;
    const hasHighlight = isActive && Boolean(highlightIds && highlightIds.length > 0);
    const hlSet = hasHighlight ? new Set(highlightIds!) : null;
    const hasBpSizePreview = isActive && previewBackplateSizes.size > 0;

    if (typeof slot.painter.setBackplateState === 'function') {
      if ((!hlSet && !hasBpSizePreview) || activeBackplates.length === 0) {
        slot.painter.setBackplateState(null);
      } else {
        // Cascade highlight and live size preview to nested child Backplates via their `parent` chain.
        const parentById = new Map<string, string>();
        const bpById = new Map<string, BookBackplate>();
        for (const bp of activeBackplates) {
          bpById.set(bp.id, bp);
          const parentId = (bp as BookBackplate & { parent?: string }).parent;
          if (typeof parentId === 'string' && parentId.length > 0) {
            parentById.set(bp.id, parentId);
          }
        }
        const isHighlightedBackplate = (bpId: string): boolean => {
          if (!hlSet) return true;
          let cur: string | undefined = bpId;
          const seen = new Set<string>();
          while (cur && !seen.has(cur)) {
            if (hlSet.has(cur)) return true;
            seen.add(cur);
            cur = parentById.get(cur);
          }
          return false;
        };
        const previewedBackplateSize = (bp: BookBackplate): number | undefined => {
          const direct = previewBackplateSizes.get(bp.id);
          if (direct !== undefined) return direct;
          let cur = parentById.get(bp.id);
          const seen = new Set<string>([bp.id]);
          let factor = 1;
          let changed = false;
          while (cur && !seen.has(cur)) {
            seen.add(cur);
            const pPreview = previewBackplateSizes.get(cur);
            const pBase = bpById.get(cur)?.size;
            if (pPreview !== undefined && typeof pBase === 'number' && pBase > 0) {
              factor *= pPreview / pBase;
              changed = true;
            }
            cur = parentById.get(cur);
          }
          return changed && typeof bp.size === 'number' && bp.size > 0 ? bp.size * factor : undefined;
        };
        const bpState: Record<string, { dim?: number; size?: number }> = {};
        for (const bp of activeBackplates) {
          const entry: { dim?: number; size?: number } = {};
          if (hlSet) entry.dim = isHighlightedBackplate(bp.id) ? 1 : 0.18;
          const sz = hasBpSizePreview ? previewedBackplateSize(bp) : undefined;
          if (sz !== undefined) entry.size = sz;
          bpState[bp.id] = entry;
        }
        slot.painter.setBackplateState(bpState);
      }
    }

    if (typeof slot.painter.focus !== 'function') return;
    if (!hlSet || !compiled || compiled.count <= 0) {
      slot.painter.focus(null);
      return;
    }
    const clampedIdx = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
    const pic = compiled.picture(clampedIdx);
    const entArr = pic?.entity;
    if (!pic || !entArr || pic.n <= 0) {
      slot.painter.focus(null);
      return;
    }
    const allowed = new Set<number>();
    for (const name of highlightIds!) {
      const idx = compiled.entityId(name);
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
    const pixelCapDpr = Math.sqrt(2_350_000 / Math.max(1, w * h * Math.max(1, surfaces.size)));
    const effDpr = Math.max(1, Math.min(2, dpr || 1, pixelCapDpr));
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
      if (compiled && useGpuCard) {
        const card = slot.painter.card as { drop?: (pic: unknown) => void } | undefined;
        if (typeof card?.drop === 'function') {
          for (let i = 0; i < compiled.count; i++) card.drop(compiled.picture(i));
        }
      }
      slot.painter.dispose?.();
      slot.painter = null;
    }
    slot.canvas = null;
  }

  const roleOverrides = new Map<string, string>();
  const previewRoleOverrides = new Map<string, string>();
  let transparentGround = Boolean(options?.transparent);
  let geomRevision = 0;
  const geometry = createStageGeometryChannel({
    targetId: 'dotwork/brushwork',
    space: 'normalized',
    emit: () => {
      // `mainHost` emits durable `rectsUpdated` on compile/pause/seek; this channel powers
      // 60fps out-of-band `observeSelection` & hit-testing directly on `createMainStageHost`.
    },
  });

  function commitLiveRectsToGeometry(
    liveRects: Record<string, Box>,
    entities: readonly RenderedEntity[],
    liveOnly: boolean,
  ) {
    const nodes: NodeRect[] = [];
    let z = 0;
    const seen = new Set<string>();
    for (const ent of entities) {
      const box = liveRects[ent.id] ?? ent.normRect;
      if (!box) continue;
      seen.add(ent.id);
      const isAmbient = Boolean(ent.isBackdrop || (typeof ent.depth === 'number' && ent.depth >= 0.85));
      nodes.push({
        nodeId: ent.id,
        sourceId: ent.id,
        label: ent.name,
        role: isAmbient ? 'surface' : 'object',
        bounds: box,
        zOrder: z++,
      });
    }
    for (const [id, box] of Object.entries(liveRects)) {
      if (seen.has(id)) continue;
      nodes.push({
        nodeId: id,
        sourceId: id,
        label: id,
        role: 'object',
        bounds: box,
        zOrder: z++,
      });
    }
    geometry.commit({
      revision: ++geomRevision,
      epoch: geometry.getEpoch(),
      nodes,
      liveOnly,
    });
  }

  const STRICT_HEX_RE = /^\s*#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})\s*$/;

  function parseStrictHexRgbUnit(hex: string): [number, number, number] | null {
    if (!STRICT_HEX_RE.test(hex)) return null;
    return hexToRgbUnit(hex.trim());
  }

  function colorValueToRgbUnit(val: unknown): [number, number, number] | null {
    if (typeof val === 'string') return parseStrictHexRgbUnit(val);
    if (Array.isArray(val) && val.length >= 3) {
      const [r, g, b] = val;
      if (
        typeof r === 'number' &&
        typeof g === 'number' &&
        typeof b === 'number' &&
        Number.isFinite(r) &&
        Number.isFinite(g) &&
        Number.isFinite(b)
      ) {
        return [
          Math.max(0, Math.min(1, r / 255)),
          Math.max(0, Math.min(1, g / 255)),
          Math.max(0, Math.min(1, b / 255)),
        ];
      }
    }
    return null;
  }

  // Unicode scalar value order (identical to Rust `str::cmp` UTF-8 byte order for all valid UTF-8,
  // avoiding UTF-16 surrogate-pair inversions between U+E000..U+FFFF and U+10000+).
  function compareUnicodeScalarOrder(a: string, b: string): number {
    let i = 0;
    let j = 0;
    while (i < a.length && j < b.length) {
      const ca = a.codePointAt(i)!;
      const cb = b.codePointAt(j)!;
      if (ca !== cb) return ca < cb ? -1 : 1;
      i += ca > 0xffff ? 2 : 1;
      j += cb > 0xffff ? 2 : 1;
    }
    return a.length - b.length;
  }

  function computeRoleRemapPairs(): Array<[[number, number, number], [number, number, number]]> {
    if ((roleOverrides.size === 0 && previewRoleOverrides.size === 0) || !book) return [];
    const raw = book as Record<string, unknown>;
    const roleDefaults =
      (raw['roleDefaults'] && typeof raw['roleDefaults'] === 'object'
        ? (raw['roleDefaults'] as Record<string, unknown>)
        : null) ??
      (book.palette && typeof book.palette === 'object'
        ? (book.palette as Record<string, unknown>)
        : null);
    if (!roleDefaults) return [];
    const merged = new Map<string, string>(roleOverrides);
    for (const [role, hex] of previewRoleOverrides.entries()) {
      merged.set(role, hex);
    }
    // Iterate in Unicode scalar (UTF-8) order matching Rust `serde_json::Map` / `BTreeMap` so the
    // 8-role cap always selects the exact same remaps in both Rust WASM and JS fallback.
    const sortedKeys = Object.keys(roleDefaults).sort(compareUnicodeScalarOrder);
    const pairs: Array<[[number, number, number], [number, number, number]]> = [];
    for (const role of sortedKeys) {
      if (pairs.length >= 8) break;
      const targetHex = merged.get(role);
      if (targetHex === undefined) continue;
      const fromRgb = colorValueToRgbUnit(roleDefaults[role]);
      const toRgb = parseStrictHexRgbUnit(targetHex);
      if (fromRgb && toRgb) pairs.push([fromRgb, toRgb]);
    }
    return pairs;
  }

  function syncRoleRemapsToSurfaces(): boolean {
    let nativeOk = true;
    if (nativeRenderer?.isReady()) {
      nativeOk = nativeRenderer.setBaseRoleOverrides(
        roleOverrides.size > 0 ? Object.fromEntries(roleOverrides) : null,
      );
    }
    if (!nativeOk) return false;
    const pairs = computeRoleRemapPairs();
    for (const s of surfaces.values()) {
      s.painter?.setRoleRemaps?.(pairs);
    }
    return true;
  }

  function mountCompiledOntoSurface(slot: ParticleSurfaceSlot) {
    if ((slot.id === activeSurfaceId || activeSurfaceId === '') && activeEngineMode === 'rust-wasm-gpu') {
      return;
    }
    if (!compiled || !slot.canvas || disposed) return;
    const isTransparent = transparentGround || Boolean((book as Record<string, unknown> | null)?.['transparent']);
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
    slot.painter.setRoleRemaps?.(computeRoleRemapPairs());
    slot.painter.setBackplates?.(gpuBackplates.length > 0 ? gpuBackplates : null);
    if (useGpuCard && slot.painter.card && typeof slot.painter.card.of === 'function') {
      for (let i = 0; i < compiled.count; i++) {
        slot.painter.card.of(compiled.picture(i));
      }
    }
    if (slot.show) {
      try {
        slot.show.letGo();
      } catch {
        // ignore
      }
    }
    const clampedPage = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
    slot.sceneIndex = clampedPage;
    slot.show = createShow(compiled, {
      page: clampedPage,
      ...(useGpuCard ? { strokes: slot.painter.strokes } : {}),
    }) as ShowHandle;
    applyStyleToSurface(slot);
    applyShowDefaultsToSlot(slot.show);
    applyHighlightToSurface(slot);
  }

  let cachedLiveSceneMeta: {
    book: BookDocument | null;
    sceneIndex: number;
    entities: RenderedEntity[];
  } = { book: null, sceneIndex: -1, entities: [] };
  let lastLiveFrameOut: {
    sceneIndex: number;
    width: number;
    height: number;
    x?: ArrayLike<number>;
    y?: ArrayLike<number>;
  } | null = null;

  const getCachedSceneEntities = (b: BookDocument, sceneIndex: number): RenderedEntity[] => {
    if (cachedLiveSceneMeta.book === b && cachedLiveSceneMeta.sceneIndex === sceneIndex) {
      return cachedLiveSceneMeta.entities;
    }
    const { entities } = extractEntitiesForScene(b, sceneIndex, resolvePainting);
    cachedLiveSceneMeta = { book: b, sceneIndex, entities };
    return entities;
  };

  const flushDurableLiveRects = () => {
    if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
      const slot = getActiveSurface();
      if (slot) emitFreshActiveRects(slot);
      return;
    }
    if (!compiled || !book || !lastLiveFrameOut?.x || !lastLiveFrameOut?.y) return;
    const pic = compiled.picture(
      Math.max(0, Math.min(lastLiveFrameOut.sceneIndex, compiled.count - 1)),
    );
    if (!pic?.entity) return;
    const entities = getCachedSceneEntities(book, lastLiveFrameOut.sceneIndex);
    const rects = measureLiveParticleRects(
      lastLiveFrameOut.x,
      lastLiveFrameOut.y,
      pic.entity,
      compiled,
      entities,
      lastLiveFrameOut.width,
      lastLiveFrameOut.height,
      8000,
    );
    emit({ kind: 'rectsUpdated', rects });
  };

  function paintSurface(slot: ParticleSurfaceSlot): number {
    if (disposed) return 0;
    if (
      surfaces.size <= 1 &&
      slot.id === activeSurfaceId &&
      activeEngineMode === 'rust-wasm-gpu' &&
      nativeRenderer?.isReady()
    ) {
      const snap = nativeSnapNextFrame || !playing || calm;
      nativeSnapNextFrame = false;
      const renderer = nativeRenderer;
      const timeSecs = tick / 60;
      const transitionBetween = resolveNativeTransitionBetween(timeSecs);
      renderer.drawFrame({
        timeSecs,
        dtSecs: playing && !calm ? (1 / 60) * playbackSpeed : 0,
        widthCss: slot.width,
        heightCss: slot.height,
        dpr,
        sceneIndex: slot.sceneIndex,
        sceneName: book?.scenes?.[slot.sceneIndex]?.name,
        playing,
        calm,
        snapToScene: snap,
        storyboardProgress: nativeStoryboardProgress ?? undefined,
        transitionBetween,
      });
      if (!nativeRenderer?.isReady()) return 0;
      const wantsOwnLiveRects = geometry.hasObservers();
      const wantsExternalLiveRects =
        Boolean(options.onLiveRects) &&
        (!options.shouldMeasureLiveRects || options.shouldMeasureLiveRects());
      if (book && (wantsOwnLiveRects || wantsExternalLiveRects)) {
        const rects = nativeRenderer.readNormRects();
        if (wantsOwnLiveRects) {
          commitLiveRectsToGeometry(rects, getCachedSceneEntities(book, slot.sceneIndex), true);
        }
        if (wantsExternalLiveRects) {
          options.onLiveRects?.(rects);
        }
      }
      return nativeRenderer.getDotCount();
    }
    if (!slot.show || !slot.painter) return 0;
    resizeSurfaceBacking(slot);
    if (options.behaviorRunner && book && slot.id === activeSurfaceId) {
      behaviorBridge.setScene(book, slot.sceneIndex);
      const input = options.getBehaviorInput?.() ?? { time: tick / 60 };
      behaviorBridge.step(options.behaviorRunner, 1 / 60, input, {
        onGoToScene: (sceneName) => {
          if (!compiled) return;
          const idx = compiled.names.indexOf(sceneName);
          if (idx >= 0) slot.show?.tap?.(idx, tick);
        },
      });
    }
    let activeShow: ShowHandle = slot.show;
    let renderTick = tick;
    if (storyboardActive && slot.id === activeSurfaceId && compiled) {
      const turning =
        typeof slot.show.turning === 'function' ? slot.show.turning(storyboardScrubTick) : null;
      if (turning) {
        // Mid-transition: scrub 1:1 forward/backward with scroll progress
        activeShow = slot.show;
        renderTick = storyboardScrubTick;
      } else {
        // Settled on a chapter: keep ambient ocean waves, clouds, boat sway & wingbeats alive at 60fps
        const settledPage =
          typeof slot.show.page === 'function' ? slot.show.page(storyboardScrubTick) : slot.sceneIndex;
        const clampedPage = Math.max(0, Math.min(settledPage, compiled.count - 1));
        if (!storyboardAmbientShow || storyboardAmbientPage !== clampedPage) {
          if (storyboardAmbientShow) {
            try {
              storyboardAmbientShow.letGo();
            } catch {
              // ignore
            }
          }
          storyboardAmbientShow = createShow(compiled, {
            page: clampedPage,
            ...(useGpuCard ? { strokes: slot.painter.strokes } : {}),
          }) as ShowHandle;
          applyShowDefaultsToSlot(storyboardAmbientShow);
          storyboardAmbientPage = clampedPage;
        }
        activeShow = storyboardAmbientShow;
        renderTick = storyboardAmbientTick;
      }
    }
    const rawOut = activeShow.at(renderTick);
    const shouldWarp = (Boolean(options.behaviorRunner) || behaviorBridge.hasActiveTransforms()) && Boolean(compiled);
    if (shouldWarp && book && !options.behaviorRunner) {
      behaviorBridge.setScene(book, slot.sceneIndex);
    }
    const out =
      shouldWarp && compiled
        ? behaviorBridge.applyToFrame(rawOut, compiled, compiled.picture(slot.sceneIndex)?.entity)
        : rawOut;
    slot.painter.setClock?.(renderTick / 60);
    slot.painter.paint(out);
    if (slot.id === activeSurfaceId && compiled && book) {
      const wantsOwnLiveRects = geometry.hasObservers();
      const wantsExternalLiveRects =
        Boolean(options.onLiveRects) &&
        (!options.shouldMeasureLiveRects || options.shouldMeasureLiveRects());
      const cpuOut =
        out?.x && out?.y
          ? out
          : wantsOwnLiveRects || wantsExternalLiveRects
            ? (activeShow as unknown as { shown?: (t: number) => { at?: (t: number) => typeof out } })
                .shown?.(renderTick)
                ?.at?.(renderTick)
            : null;
      if (cpuOut?.x && cpuOut?.y) {
        lastLiveFrameOut = {
          sceneIndex: slot.sceneIndex,
          width: slot.width,
          height: slot.height,
          x: cpuOut.x,
          y: cpuOut.y,
        };
        if (wantsOwnLiveRects || wantsExternalLiveRects) {
          const pic = compiled.picture(Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1)));
          if (pic?.entity) {
            const entities = getCachedSceneEntities(book, slot.sceneIndex);
            const liveRects = measureLiveParticleRects(
              cpuOut.x,
              cpuOut.y,
              pic.entity,
              compiled,
              entities,
              slot.width,
              slot.height,
              6000,
            );
            if (wantsOwnLiveRects) {
              commitLiveRectsToGeometry(liveRects, entities, true);
            }
            if (wantsExternalLiveRects) {
              options.onLiveRects?.(liveRects);
            }
          }
        }
      }
    }
    return Number(out?.n ?? out?.count ?? 0);
  }

  function paintAllSurfaces(): number {
    let activeDots = 0;
    for (const slot of surfaces.values()) {
      const dots = paintSurface(slot);
      if (slot.id === activeSurfaceId) activeDots = dots;
    }
    return activeDots;
  }

  function stopLoop() {
    if (rafHandle !== null) {
      globalThis.cancelAnimationFrame?.(rafHandle);
      rafHandle = null;
    }
  }

  function disposeStoryboardAmbientShow() {
    if (storyboardAmbientShow) {
      try {
        storyboardAmbientShow.letGo();
      } catch {
        // ignore
      }
      storyboardAmbientShow = null;
      storyboardAmbientPage = -1;
    }
  }

  function exitStoryboardMode(resumeLoop = false) {
    if (!storyboardActive) return;
    storyboardActive = false;
    storyboardScrubTick = 0;
    storyboardBookRef = null;
    storyboardTotalTicks = 0;
    disposeStoryboardAmbientShow();
    tick = storyboardAmbientTick;
    if (compiled) {
      for (const s of surfaces.values()) {
        if (s.canvas) mountCompiledOntoSurface(s);
      }
      paintAllSurfaces();
    }
    if (resumeLoop && playing && !calm) {
      lastFrameMs = 0;
      scheduleFrame();
    }
  }

  function isStoryboardMidTransition(): boolean {
    if (!storyboardActive) return false;
    const slot = getActiveSurface();
    if (!slot?.show || typeof slot.show.turning !== 'function') return false;
    return Boolean(slot.show.turning(storyboardScrubTick));
  }

  function scrubStoryboardProgress(progress: number) {
    const slot = getActiveSurface();
    if (!slot) return;
    if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady() && book) {
      const clamped = Math.max(0, Math.min(1, progress));
      nativeStoryboardProgress = clamped;
      storyboardActive = true;
      const count = Math.max(1, book.scenes?.length ?? 1);
      const nextPage = Math.max(0, Math.min(count - 1, Math.round(clamped * (count - 1))));
      slot.sceneIndex = nextPage;
      slot.activeVariantId = sceneKeyFor(nextPage);
      paintAllSurfaces();
      emitFreshActiveRects(slot);
      emitActiveState();
      return;
    }
    if (!compiled || !slot.painter) return;
    if (!storyboardActive || storyboardBookRef !== compiled) {
      disposeStoryboardAmbientShow();
      if (slot.show) {
        try {
          slot.show.letGo();
        } catch {
          // ignore
        }
      }
      const timeline = buildStoryboardTimeline({
        compiled,
        book,
        transitionConfig: defaultTransition,
        ...(useGpuCard ? { strokes: slot.painter.strokes } : {}),
        resolveTransitionForScene,
      });
      slot.show = timeline.show;
      storyboardTotalTicks = timeline.totalTicks;
      storyboardBookRef = compiled;
      storyboardActive = true;
      applyStyleToSurface(slot);
      applyHighlightToSurface(slot);
    }
    storyboardScrubTick = storyboardTickForProgress(progress, storyboardTotalTicks);
    const nextPage =
      typeof slot.show?.page === 'function' ? slot.show.page(storyboardScrubTick) : slot.sceneIndex;
    if (Number.isInteger(nextPage) && nextPage >= 0 && nextPage < compiled.count) {
      slot.sceneIndex = nextPage;
      slot.activeVariantId = sceneKeyFor(nextPage);
    }
    paintAllSurfaces();
    if (isStoryboardMidTransition()) {
      stopLoop();
    } else if (playing && !calm) {
      scheduleFrame();
    }
  }

  function scheduleFrame() {
    if (
      disposed ||
      !playing ||
      calm ||
      (storyboardActive && isStoryboardMidTransition()) ||
      (!compiled && !(activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady())) ||
      surfaces.size === 0 ||
      rafHandle !== null
    ) {
      return;
    }
    rafHandle = globalThis.requestAnimationFrame?.(onFrame) ?? null;
  }

  function onFrame(nowMs: number) {
    rafHandle = null;
    if (
      disposed ||
      !playing ||
      calm ||
      (!compiled && !(activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()))
    ) {
      return;
    }
    if (storyboardActive && isStoryboardMidTransition()) return;
    if (lastFrameMs > 0) {
      const dt = Math.max(1, nowMs - lastFrameMs);
      fpsAvg = fpsAvg * 0.9 + (1000 / dt) * 0.1;
    }
    lastFrameMs = nowMs;
    if (storyboardActive) {
      storyboardAmbientTick += playbackSpeed;
    } else {
      tick += playbackSpeed;
    }
    try {
      const instanceCount = paintAllSurfaces();
      statsCounter += 1;
      if (statsCounter % 30 === 0) {
        emit({ kind: 'statsSampled', fps: Math.round(fpsAvg), instanceCount });
      }
    } finally {
      scheduleFrame();
    }
  }

  function buildSurfaceLayers(slot: ParticleSurfaceSlot): LayerNode[] {
    if (!book) return [];
    const { entities } = extractEntitiesForScene(book, slot.sceneIndex, paintingNamed);
    const rects = measureCompiledRects(compiled, slot.sceneIndex, entities, slot.width, slot.height);
    const withRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
    return entitiesToLayerNodes(withRects);
  }

  function emitBoard() {
    if (surfaces.size === 0) return;
    const canvases: BoardCanvasItem[] = [...surfaces.values()].map((s) => {
      const sceneLabel = book?.scenes?.[s.sceneIndex]?.name;
      return {
        id: s.id,
        title: s.title,
        presetLabel: sceneLabel || s.style.look,
        variantId: s.activeVariantId ?? String(s.sceneIndex),
        x: Math.round(s.x),
        y: Math.round(s.y),
        width: Math.round(s.width),
        height: Math.round(s.height),
        layers: buildSurfaceLayers(s),
      };
    });
    emit({ kind: 'boardSynced', canvases, activeCanvasId: activeSurfaceId });
  }

  function buildAllSectionsForActive(slot: ParticleSurfaceSlot): InspectorSection[] {
    const sections = inspectSceneSections(slot.style, lockedControls, (book as { look?: unknown } | null)?.look);
    const totalScenes = compiled ? compiled.count : book?.scenes?.length ?? 0;
    if (totalScenes > 1) {
      const key = sceneKeyFor(slot.sceneIndex);
      const hasOverride = transitionBySceneKey.has(key);
      const activeConfig = hasOverride ? transitionBySceneKey.get(key)! : defaultTransition;
      const activeLabel = book?.scenes?.[slot.sceneIndex]?.name || `Scene ${slot.sceneIndex + 1}`;
      sections.push(
        buildParticleTransitionSection(activeConfig, {
          scopeMode: hasOverride ? 'state' : 'all',
          activeStateLabel: activeLabel,
          includePreviewAction: true,
        }),
      );
    }
    return sections;
  }

  function emitActiveState() {
    const slot = getActiveSurface();
    if (!slot) return;
    const sections = buildAllSectionsForActive(slot);
    const bookScenes = (book?.scenes ?? []).map((sc, idx) => {
      const raw = sc as { id?: string; name?: string; custom?: boolean } | undefined;
      return {
        id: typeof raw?.id === 'string' && raw.id ? raw.id : String(idx),
        label: raw?.name || `Scene ${idx + 1}`,
        custom: Boolean(raw?.custom),
        sceneIndex: idx,
      };
    });
    const savedSceneItems = savedVariants.map((v) => ({
      id: v.id,
      label: v.label,
      custom: true,
    }));
    const allScenes = [
      ...bookScenes.map(({ id, label, custom }) => ({ id, label, custom })),
      ...savedSceneItems,
    ];

    const activeVariantId = slot.activeVariantId ?? sceneKeyFor(slot.sceneIndex);
    const activeSceneIndex = Math.max(
      0,
      allScenes.findIndex((s) => s.id === activeVariantId),
    );

    const candidateItems: PlaytestCandidateItem[] = candidates.map((c) => ({
      id: c.id,
      label: c.exploredOutsideSweet ? `${c.label} ✦` : c.label,
      active: previewCandidateId === c.id,
      exploredOutsideSweet: c.exploredOutsideSweet,
      patches: c.patches,
    }));

    const variants: VariantItem[] = [
      ...bookScenes.map((sc): VariantItem => ({
        id: sc.id,
        label: sc.label,
        lifecycle: sc.custom ? 'saved' : 'builtIn',
        active: !previewCandidateId && slot.sceneIndex === sc.sceneIndex,
      })),
      ...savedVariants.map((sv): VariantItem => ({
        id: sv.id,
        label: sv.label,
        lifecycle: 'saved',
        kind: 'flag',
        active: !previewCandidateId && slot.activeVariantIds.includes(sv.id),
        modified: countStyleDeltaKeys(sv.delta) > 0,
      })),
      ...candidateItems.map((cand): VariantItem => ({
        id: cand.id,
        label: cand.label,
        lifecycle: 'ephemeral',
        active: Boolean(cand.active),
        exploredOutsideSweet: cand.exploredOutsideSweet,
        patches: cand.patches,
      })),
    ];
    const variantCombos = buildVariantCombos(slot);

    const iface = describeBookInterface(book, driverValues, runtimeDrivers, null);
    const cues = iface.cues.map((c) => ({ id: c.id, label: c.label }));
    const drivers = iface.drivers.map((d) => ({ id: d.id, label: d.label, value: d.value }));
    const playback: PlaybackSnapshot = {
      calm,
      drivers,
      cues,
      supportsResetSim: true,
    };
    const layers = buildSurfaceLayers(slot);
    const authoringSnap: AuthoringSnapshot = {
      surfaceId: slot.id,
      capabilities: {
        roll: true,
        sweep: true,
        cutout: false,
        exportBundle: false,
        saveVariant: true,
        multiSurface: true,
      },
      rollMode,
      variants,
      variantCombos,
      previewVariantId: previewCandidateId,
      layers,
      canUndo: ephemeralPreviewBaseline !== null,
      canRedo: false,
    };

    emit({ kind: 'inspectorUpdated', sections });
    emit({ kind: 'playbackSynced', playback });
    emit({ kind: 'authoringSynced', authoring: authoringSnap });
    emit({ kind: 'layersSynced', surfaceId: slot.id, layers });
    emit({
      kind: 'playtestSynced',
      playtest: {
        scenes: allScenes,
        activeSceneIndex,
        cues,
        drivers,
        calm,
        supportsCutout: false,
        supportsExportBundle: false,
        supportsRoll: true,
        supportsSweep: true,
        supportsSaveVariant: true,
        supportsMultiSurface: true,
        rollMode,
        variants,
        variantCombos,
        candidates: candidateItems,
        previewCandidateId,
      },
    });
    emit({
      kind: 'historySynced',
      canUndo: ephemeralPreviewBaseline !== null,
      canRedo: false,
    });
  }

  function clearPreview(restoreBaseline = true) {
    const slot = getActiveSurface();
    const hadNativeStylePreview = previewStyleControls.size > 0 || ephemeralPreviewBaseline !== null;
    previewStyleControls.clear();
    if (hadNativeStylePreview && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
      nativeRenderer.clearPreviewControl();
    }
    if (ephemeralPreviewBaseline && restoreBaseline && slot) {
      slot.style = cloneJson(ephemeralPreviewBaseline);
      ephemeralPreviewBaseline = null;
      previewCandidateId = null;
      applyStyleToSurface(slot);
      paintSurface(slot);
      return;
    }
    previewCandidateId = null;
    ephemeralPreviewBaseline = null;
  }

  function collectRollableControls(slot: ParticleSurfaceSlot, groupId?: string | null) {
    const sections = inspectSceneSections(slot.style, lockedControls, (book as { look?: unknown } | null)?.look).filter((s) =>
      groupId ? s.id === groupId : s.role === 'dials',
    );
    return sections.flatMap((s) => s.controls);
  }

  function nextCanvasPosition(width: number, height: number): { x: number; y: number } {
    if (surfaces.size === 0) {
      return {
        x: Math.round((stageWidth - width) / 2),
        y: Math.round((stageHeight - height) / 2) - 10,
      };
    }
    let maxRight = -Infinity;
    let refY = Math.round((stageHeight - height) / 2) - 10;
    for (const s of surfaces.values()) {
      const right = s.x + s.width;
      if (right > maxRight) {
        maxRight = right;
        refY = s.y;
      }
    }
    return { x: Math.round(maxRight + 32), y: Math.round(refY) };
  }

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
    const id = opts.id ?? `canvas-${surfaceCounter++}`;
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
    surfaces.set(id, slot);
    const pendingKey = pendingElements.has(id)
      ? id
      : surfaces.size === 1 && pendingElements.has('main')
        ? 'main'
        : null;
    const el = (pendingKey ? pendingElements.get(pendingKey) : null) ?? opts.initialCanvas ?? null;
    if (el) {
      if (pendingKey) pendingElements.delete(pendingKey);
      slot.canvas = el;
      if (compiled) {
        mountCompiledOntoSurface(slot);
        paintSurface(slot);
      }
    }
    return slot;
  }

  async function compileAndSwap(
    nextBook: BookDocument,
    nextScene: number,
    nextStyle?: RenderStyle,
    preserveLivePreview = false,
  ): Promise<boolean> {
    const seq = ++compileSeq;
    const prevBook = book;
    book = nextBook;
    const clampedScene = Math.max(0, Math.min(nextScene, Math.max(0, (nextBook.scenes?.length || 1) - 1)));
    const sc = nextBook.scenes?.[clampedScene];
    if (!sc) {
      emit({ kind: 'loadFailed', message: 'Book has no scenes to render.' });
      return false;
    }

    const multiScene = (nextBook.scenes?.length ?? 0) > 1;

    const sanitizeScene = (s: BookDocument['scenes'][number] | undefined, fallbackName: string) => {
      const raw = (s ?? {}) as Record<string, unknown>;
      const out: Record<string, unknown> = {
        name: (typeof s?.name === 'string' && s.name) || fallbackName,
        holds: sanitizeHoldsForCompile(s?.holds),
      };
      if (raw.wide !== undefined) out.wide = raw.wide;
      if (raw.brush !== undefined) out.brush = raw.brush;
      if (raw.after !== undefined) out.after = raw.after;
      return out;
    };

    const { change: _bookChange, name: bookName, ...bookRest } = nextBook as Record<string, unknown>;
    const compileBook: Record<string, unknown> = {
      ...bookRest,
      ...(typeof bookRest.title === 'string' && bookRest.title
        ? {}
        : typeof bookName === 'string' && bookName
          ? { title: bookName }
          : {}),
      entities: sanitizeEntitiesForCompile(nextBook.entities),
      evenDots: true,
      scenes: multiScene
        ? nextBook.scenes.map((s, i) => sanitizeScene(s, `scene-${i}`))
        : [sanitizeScene(sc, 'scene')],
    };
    delete compileBook.paintings;
    delete compileBook.backplates;
    delete compileBook.layeredManifest;
    delete compileBook.look;
    delete compileBook.cues;
    delete compileBook.drivers;
    delete compileBook.interface;
    delete compileBook.palette;
    delete compileBook.roleDefaults;
    delete compileBook.tokenBindings;
    delete compileBook.transparent;
    delete compileBook.assetBlobs;
    delete compileBook.width;
    delete compileBook.height;

    const rawBackplates = Array.isArray(nextBook.backplates) ? nextBook.backplates : [];
    const rawNext = nextBook as Record<string, unknown>;
    const nextCompileSig = JSON.stringify({
      compileBook,
      look: rawNext.look ?? null,
      paintings: rawNext.paintings ?? null,
      palette: rawNext.palette ?? null,
      roleDefaults: rawNext.roleDefaults ?? null,
      transparent: rawNext.transparent ?? null,
      backplates: rawBackplates.map(({ pixels: _p, ...rest }) => rest),
    });
    const activeBefore = getActiveSurface();
    if (
      (compiled || activeEngineMode === 'rust-wasm-gpu') &&
      surfaces.size > 0 &&
      nextCompileSig === lastCompileSig &&
      activeBefore &&
      activeBefore.sceneIndex === (multiScene ? clampedScene : 0)
    ) {
      if (activeEngineMode !== 'rust-wasm-gpu' && !nativeForceJsForCurrentSession) {
        if (syncNativeBackend(nextBook, activeBefore.sceneIndex)) {
          paintSurface(activeBefore);
          emitFreshActiveRects(activeBefore);
          emitActiveState();
        }
      }
      if (nextStyle) {
        canonicalStyle = cloneJson(nextStyle);
        ephemeralPreviewBaseline = null;
        previewCandidateId = null;
        for (const s of surfaces.values()) {
          s.style = composeStyleForSlot(s);
          applyStyleToSurface(s);
          paintSurface(s);
        }
        emitActiveState();
      }
      return true;
    }

    if (nextBook !== prevBook && surfaces.size <= 1) {
      nativeForceJsForCurrentSession = false;
    }
    // Fast path: 0-gap native Brushwork books execute directly on Rust WASM + PortableGpu with
    // ZERO JS `bookOf()` compilation and ZERO extra WebGL2 `strokePainter` context!
    const useNativeFastPath = syncNativeBackend(nextBook, multiScene ? clampedScene : 0);
    if (useNativeFastPath) {
      compiled = null;
      lastCompileSig = nextCompileSig;
      clearLivePreviewState();
      if (nextStyle) canonicalStyle = cloneJson(nextStyle);
      const resolvedInitialStyle: RenderStyle = cloneJson(canonicalStyle);
      if (surfaces.size === 0) {
        const heroW = Math.max(480, Math.min(820, Math.round(stageWidth - 520)));
        const heroH = Math.max(360, Math.min(580, Math.round(stageHeight - 170)));
        const initialSceneIdx = multiScene ? clampedScene : 0;
        const initialKey = sceneKeyFor(initialSceneIdx, nextBook);
        const firstTitle =
          nextBook.scenes?.[clampedScene]?.name ||
          (multiScene ? `Scene ${clampedScene + 1}` : nextBook.name || 'Canvas 1');
        const first = createSurfaceSlot({
          title: firstTitle,
          x: Math.round((stageWidth - heroW) / 2),
          y: Math.round((stageHeight - heroH) / 2) - 10,
          width: heroW,
          height: heroH,
          sceneIndex: initialSceneIdx,
          style: resolvedInitialStyle,
          activeVariantId: initialKey,
          initialCanvas: fallbackCanvas,
        });
        activeSurfaceId = first.id;
      } else {
        for (const s of surfaces.values()) {
          if (s.id === activeSurfaceId) {
            const targetIdx = multiScene ? clampedScene : 0;
            const targetKey = sceneKeyFor(targetIdx, nextBook);
            s.sceneIndex = targetIdx;
            if (!savedVariants.some((sv) => sv.id === s.activeVariantId)) {
              s.activeVariantId = targetKey;
              s.title = nextBook.scenes?.[targetIdx]?.name || s.title;
            }
          }
          if (nextStyle) {
            s.style = composeStyleForSlot(s);
          }
        }
      }
      const activeSlot = getActiveSurface();
      const activeIdx = activeSlot ? activeSlot.sceneIndex : 0;
      const dotCount = paintAllSurfaces();
      const { entities, rects: authoredRects, palette } = extractEntitiesForScene(
        nextBook,
        activeIdx,
        paintingNamed,
      );
      const rects = nativeRenderer?.isReady()
        ? { ...authoredRects, ...nativeRenderer.readNormRects() }
        : authoredRects;
      const entitiesWithRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
      emit({
        kind: 'documentLoaded',
        sceneIndex: activeIdx,
        entities: entitiesWithRects,
        rects,
        palette,
        instanceCount: dotCount,
      });
      emitBoard();
      emitActiveState();
      if (playing && !calm) scheduleFrame();
      return true;
    }

    // Decode any Paperclip `Backplate(imageUrl: ...)` planes whose RGBA8 pixels aren't in memory yet
    const hydratedBackplates = await Promise.all(
      rawBackplates.map(async (bp) => {
        if (!bp) return bp;
        if (bp.pixels && (bp.width ?? 0) > 0 && (bp.height ?? 0) > 0) return bp;
        const url = typeof bp.imageUrl === 'string' && bp.imageUrl.trim() ? bp.imageUrl.trim() : null;
        if (!url) return bp;
        const decoded = await decodeBackplateUrl(url);
        if (!decoded) return bp;
        return {
          ...bp,
          pixels: decoded.pixels,
          width: decoded.width,
          height: decoded.height,
        };
      }),
    );
    if (seq !== compileSeq || disposed) return false;
    if (book && hydratedBackplates.length > 0) {
      book = { ...book, backplates: hydratedBackplates };
    }

    gpuBackplates = hydratedBackplates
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
      emit({ kind: 'loadProgress', detail: 'Compiling particle simulation…', value: 0.72 });
      const budget = Math.round(dotsAt(stageWidth, stageHeight) * 1.25);
      const built = bookOf(
        { book: compileBook, paintingNamed },
        { rate: 60, budget },
      );

      let lastPct = -1;
      await madeBefore(built, (done: number, total: number) => {
        const frac = total > 0 ? done / total : 1;
        const pct = Math.round(frac * 20);
        if (pct !== lastPct) {
          lastPct = pct;
          emit({
            kind: 'loadProgress',
            detail: 'Preparing GPU particle sheets…',
            value: 0.76 + 0.18 * frac,
          });
        }
      });

      if (seq !== compileSeq || disposed) return false;
      emit({ kind: 'loadProgress', detail: 'Painting first frame…', value: 0.96 });

      // Drop old GPU textures from existing painters before swapping `compiled`
      if (compiled && compiled !== built && useGpuCard) {
        for (const s of surfaces.values()) {
          const card = s.painter?.card as { drop?: (pic: unknown) => void } | undefined;
          if (typeof card?.drop === 'function') {
            for (let i = 0; i < compiled.count; i++) card.drop(compiled.picture(i));
          }
        }
      }
      compiled = built;
      lastCompileSig = nextCompileSig;
      if (!preserveLivePreview) clearLivePreviewState();

      if (nextStyle) canonicalStyle = cloneJson(nextStyle);
      const resolvedInitialStyle: RenderStyle = cloneJson(canonicalStyle);

      if (surfaces.size === 0) {
        const heroW = Math.max(480, Math.min(820, Math.round(stageWidth - 520)));
        const heroH = Math.max(360, Math.min(580, Math.round(stageHeight - 170)));
        const initialSceneIdx = multiScene ? clampedScene : 0;
        const initialKey = sceneKeyFor(initialSceneIdx, nextBook);
        const firstTitle =
          nextBook.scenes?.[clampedScene]?.name ||
          (multiScene ? `Scene ${clampedScene + 1}` : nextBook.name || 'Canvas 1');
        const first = createSurfaceSlot({
          title: firstTitle,
          x: Math.round((stageWidth - heroW) / 2),
          y: Math.round((stageHeight - heroH) / 2) - 10,
          width: heroW,
          height: heroH,
          sceneIndex: initialSceneIdx,
          style: resolvedInitialStyle,
          activeVariantId: initialKey,
          initialCanvas: fallbackCanvas,
        });
        activeSurfaceId = first.id;
      } else {
        for (const s of surfaces.values()) {
          if (s.id === activeSurfaceId) {
            const targetIdx = multiScene ? clampedScene : 0;
            const targetKey = sceneKeyFor(targetIdx, nextBook);
            s.sceneIndex = targetIdx;
            if (!savedVariants.some((sv) => sv.id === s.activeVariantId)) {
              s.activeVariantId = targetKey;
              s.title = nextBook.scenes?.[targetIdx]?.name || s.title;
            }
          } else {
            if (!multiScene) s.sceneIndex = 0;
            else s.sceneIndex = Math.max(0, Math.min(s.sceneIndex, built.count - 1));
          }
          if (nextStyle) {
            s.style = composeStyleForSlot(s);
          }
          if (s.canvas) mountCompiledOntoSurface(s);
        }
      }

      const activeSlot = getActiveSurface();
      const activeIdx = activeSlot ? activeSlot.sceneIndex : 0;
      syncNativeBackend(nextBook, activeIdx);
      if (preserveLivePreview && activeSlot && activeEngineMode !== 'rust-wasm-gpu') {
        if (previewRoleOverrides.size > 0 || roleOverrides.size > 0) {
          syncRoleRemapsToSurfaces();
        }
        if (previewHoldTransforms.size > 0) {
          applyPreviewHoldTransformsToCompiled(activeSlot);
        }
        if (previewBackplateSizes.size > 0) {
          applyHighlightToSurface(activeSlot);
        }
      }
      const dotCount = paintAllSurfaces();
      const { entities, rects: authoredRects, palette } = extractEntitiesForScene(
        nextBook,
        activeIdx,
        paintingNamed,
      );
      const rects =
        activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()
          ? { ...authoredRects, ...nativeRenderer.readNormRects() }
          : measureCompiledRects(
              built,
              activeIdx,
              entities,
              activeSlot?.width ?? stageWidth,
              activeSlot?.height ?? stageHeight,
            );
      const entitiesWithRects = entities.map((e) => ({ ...e, normRect: rects[e.id] ?? e.normRect }));
      emit({
        kind: 'documentLoaded',
        sceneIndex: activeIdx,
        entities: entitiesWithRects,
        rects,
        palette,
        instanceCount: dotCount,
      });
      emitBoard();
      emitActiveState();
      if (playing && !calm) scheduleFrame();
      return true;
    } catch (err) {
      emit({ kind: 'loadFailed', message: err instanceof Error ? err.message : String(err) });
      return false;
    }
  }

  function sceneHasEntity(holds: Record<string, BookHold> | undefined, targetId: string): boolean {
    if (!holds || typeof holds !== 'object') return false;
    if (targetId in holds) return true;
    for (const hold of Object.values(holds)) {
      if (hold?.children && sceneHasEntity(hold.children, targetId)) return true;
    }
    return false;
  }

  function playTransitionBetween(
    slot: ParticleSurfaceSlot,
    fromIdx: number,
    toIdx: number,
    cfg: ParticleTransitionConfig,
  ) {
    if (!compiled || compiled.count < 2 || !slot.painter) return;
    const byEntity = compileBookEntityTransitions(book, compiled, fromIdx, toIdx);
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
    slot.show = createShow(compiled, {
      page: fromIdx,
      ...(useGpuCard ? { strokes: slot.painter.strokes } : {}),
    }) as ShowHandle;
    applyShowDefaultsToSlot(slot.show, cfg);
    slot.show.tap?.(toIdx, tick, manner);
    applyHighlightToSurface(slot);
    paintSurface(slot);
    if (playing && !calm) scheduleFrame();
  }

  function replayTransitionOnSlot(slot: ParticleSurfaceSlot) {
    if (slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady() && book) {
      const count = book.scenes?.length ?? 0;
      if (count < 2) return;
      const targetIdx = Math.max(0, Math.min(slot.sceneIndex, count - 1));
      const fromIdx = targetIdx > 0 ? targetIdx - 1 : 1;
      if (userEditedTransition) {
        const cfg = resolveTransitionForScene(targetIdx);
        syncNativeTransitionConfig(cfg);
        if (activeEngineMode !== 'rust-wasm-gpu' || !nativeRenderer?.isReady()) return;
      }
      const cfgDuration = userEditedTransition
        ? Number(resolveTransitionForScene(targetIdx).values?.duration)
        : NaN;
      const durationSecs =
        Number.isFinite(cfgDuration) && cfgDuration > 0
          ? cfgDuration
          : nativeRenderer.transitionDuration(fromIdx, targetIdx);
      stopNativeTransitionPreview();
      nativeTransitionWindow = null;
      if (playing && !calm) {
        // Snap to `fromIdx` and play smoothly into `targetIdx` on the active rAF loop!
        nativeRenderer.drawFrame({
          timeSecs: tick / 60,
          dtSecs: 0,
          widthCss: slot.width,
          heightCss: slot.height,
          dpr,
          sceneIndex: fromIdx,
          sceneName: book.scenes[fromIdx]?.name,
          playing: false,
          calm: false,
          snapToScene: true,
        });
        nativeSnapNextFrame = false;
        nativeRenderer.drawFrame({
          timeSecs: tick / 60,
          dtSecs: 1 / 60,
          widthCss: slot.width,
          heightCss: slot.height,
          dpr,
          sceneIndex: targetIdx,
          sceneName: book.scenes[targetIdx]?.name,
          playing: true,
          calm: false,
          snapToScene: false,
        });
        scheduleFrame();
        return;
      }
      // Paused / calm authoring preview: animate smoothly 0 -> 1 via `stepBetween` without altering global `playing`.
      const startMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const preview = { from: fromIdx, to: targetIdx, startMs, durationSecs, raf: null as number | null };
      nativeTransitionPreview = preview;
      const stepPreview = () => {
        if (disposed || nativeTransitionPreview !== preview || activeEngineMode !== 'rust-wasm-gpu' || !nativeRenderer?.isReady()) {
          return;
        }
        const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
        const elapsedMs = now - preview.startMs;
        const durMs = Math.max(50, preview.durationSecs * 1000);
        paintSurface(slot);
        if (elapsedMs >= durMs) {
          nativeTransitionPreview = null;
          nativeSnapNextFrame = true;
          paintSurface(slot);
          emitFreshActiveRects(slot);
          return;
        }
        preview.raf = globalThis.requestAnimationFrame?.(stepPreview) ?? null;
      };
      stepPreview();
      return;
    }
    if (!compiled || compiled.count < 2 || !slot.painter) return;
    const targetIdx = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
    const fromIdx = targetIdx > 0 ? targetIdx - 1 : 1;
    const cfg = resolveTransitionForScene(targetIdx);
    playTransitionBetween(slot, fromIdx, targetIdx, cfg);
  }

  function previewEntityTransitionOnSlot(
    slot: ParticleSurfaceSlot,
    targetEntityId: string | null | undefined,
    phase: 'enter' | 'exit',
  ) {
    if (!compiled || compiled.count < 2 || !slot.painter || !book) return;
    const currentIdx = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
    if (!targetEntityId) {
      replayTransitionOnSlot(slot);
      return;
    }
    // Find a scene where targetEntityId is absent so Enter or Exit fires cleanly for that entity
    const scenes = book.scenes ?? [];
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
    const cfg = resolveTransitionForScene(toIdx);
    playTransitionBetween(slot, fromIdx, toIdx, cfg);
  }

  function applyTransitionControl(
    controlId: string,
    value: InspectorControlValue,
    targetEntityId?: string | null,
  ): boolean {
    if (controlId === 'entity.transition.previewIn' || controlId === 'entity.transition.previewOut') {
      const slot = getActiveSurface();
      if (!slot) return false;
      const phase = controlId === 'entity.transition.previewIn' ? 'enter' : 'exit';
      previewEntityTransitionOnSlot(slot, targetEntityId, phase);
      emit({ kind: 'cueFired', cueId: `preview:${phase}:${targetEntityId ?? slot.sceneIndex}`, source: 'manual' });
      return true;
    }
    if (!controlId.startsWith('particle.transition.')) return false;
    const slot = getActiveSurface();
    if (!slot) return false;
    const key = sceneKeyFor(slot.sceneIndex);

    if (controlId === 'particle.transition.preview') {
      replayTransitionOnSlot(slot);
      emit({ kind: 'cueFired', cueId: `preview:${slot.sceneIndex}`, source: 'manual' });
      return true;
    }

    if (controlId === 'particle.transition.scope') {
      if (value === 'state') {
        if (!transitionBySceneKey.has(key)) {
          transitionBySceneKey.set(key, cloneParticleTransition(defaultTransition));
        }
      } else if (value === 'all') {
        transitionBySceneKey.delete(key);
      } else {
        return false;
      }
      if (userEditedTransition) {
        syncNativeTransitionConfig(resolveTransitionForScene(slot.sceneIndex));
      }
      emitActiveState();
      return true;
    }

    const isStateScoped = transitionBySceneKey.has(key);
    const currentCfg = isStateScoped ? transitionBySceneKey.get(key)! : defaultTransition;
    const nextCfg = applyParticleTransitionControlValue(currentCfg, controlId, value);
    if (!nextCfg) return false;

    if (isStateScoped) {
      transitionBySceneKey.set(key, nextCfg);
    } else {
      defaultTransition = nextCfg;
      for (const s of surfaces.values()) {
        if (s.show) applyShowDefaultsToSlot(s.show, defaultTransition);
      }
    }
    userEditedTransition = true;
    syncNativeTransitionConfig(nextCfg);
    emitActiveState();
    return true;
  }

  function buildMannerForSlot(
    baseSceneIndex: number,
    targetSceneIndex: number,
    mannerName?: string,
    durationSecs?: number,
  ): Record<string, unknown> {
    const cfg = resolveTransitionForScene(targetSceneIndex);
    const baseManner = buildParticleTransitionManner(cfg, durationSecs);
    let named: Record<string, unknown> = {};
    if (mannerName && compiled && typeof compiled.manner === 'function') {
      try {
        named = compiled.manner(mannerName) ?? {};
      } catch {
        named = {};
      }
    }
    const byEntity = compiled
      ? compileBookEntityTransitions(book, compiled, baseSceneIndex, targetSceneIndex)
      : null;
    return {
      ...baseManner,
      ...named,
      ...(typeof durationSecs === 'number' && Number.isFinite(durationSecs) ? { duration: durationSecs } : {}),
      ...(byEntity ? { byEntity } : {}),
    };
  }

  function applyStatePatchOnSlot(
    slot: ParticleSurfaceSlot,
    statePatch: Record<string, unknown>,
    mannerName?: string,
    durationSecs?: number,
  ) {
    if (activeEngineMode === 'rust-wasm-gpu' && !compiled) {
      fallBackToJs(false, () => {
        if (!compiled || activeEngineMode === 'rust-wasm-gpu') return;
        const refreshed = surfaces.get(slot.id) ?? getActiveSurface();
        if (refreshed) applyStatePatchOnSlot(refreshed, statePatch, mannerName, durationSecs);
      });
      return;
    }
    if (!compiled || !slot.show || typeof slot.show.tap !== 'function') return;
    const cfg = resolveTransitionForScene(slot.sceneIndex);
    slot.show.set('stroke', getParticleTransitionStroke(cfg));
    const manner = buildMannerForSlot(slot.sceneIndex, slot.sceneIndex, mannerName, durationSecs);
    slot.show.tap(statePatch, tick, manner);
    paintSurface(slot);
    emitActiveState();
  }

  function goToSceneOnSlot(
    slot: ParticleSurfaceSlot,
    targetIdx: number,
    durationSecs?: number,
    variantIdOverride?: string | null,
    mannerName?: string,
    variantIdsOverride?: string[],
  ) {
    const isNativeSlot = slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu';
    if (!isNativeSlot && !compiled) return;
    restoreBaselineHoldFrames();
    previewStyleControls.clear();
    ephemeralPreviewBaseline = null;
    previewCandidateId = null;
    previewHoldTransforms.clear();
    previewBackplateSizes.clear();
    const nextVariantIds = variantIdsOverride ? [...variantIdsOverride] : [];
    slot.activeVariantIds = nextVariantIds;
    slot.style = composeStyleForSlot(slot);
    applyStyleToSurface(slot);
    const totalScenes = compiled ? compiled.count : Math.max(1, book?.scenes?.length ?? 1);
    const clamped = Math.max(0, Math.min(targetIdx, totalScenes - 1));
    const prevIdx = slot.sceneIndex;
    if (slot.show && compiled) {
      const cfg = resolveTransitionForScene(clamped);
      slot.show.set('stroke', getParticleTransitionStroke(cfg));
      const manner = buildMannerForSlot(prevIdx, clamped, mannerName, durationSecs);
      if (typeof slot.show.tap === 'function' && clamped !== prevIdx) {
        slot.show.tap(clamped, tick, manner);
      }
    }
    cueLookOverrides = null;
    nativeStoryboardProgress = null;
    slot.sceneIndex = clamped;
    const nextKey = sceneKeyFor(clamped);
    slot.activeVariantId = variantIdOverride ?? nextVariantIds[0] ?? nextKey;
    const scName = book?.scenes?.[clamped]?.name;
    if (!variantIdOverride && scName) slot.title = scName;
    if (slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
      stopNativeTransitionPreview();
      nativeRenderer.clearPreviewControl();
      nativeRenderer.clearAllPreviews();
      if (userEditedTransition) {
        syncNativeTransitionConfig(resolveTransitionForScene(clamped));
      }
      if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
        if (clamped !== prevIdx && (!playing || calm)) {
          const cfgDur = userEditedTransition
            ? Number(resolveTransitionForScene(clamped).values?.duration)
            : NaN;
          const resolvedDur =
            typeof durationSecs === 'number' && Number.isFinite(durationSecs) && durationSecs > 0
              ? durationSecs
              : Number.isFinite(cfgDur) && cfgDur > 0
                ? cfgDur
                : nativeRenderer.transitionDuration(prevIdx, clamped);
          // Interactive click shows settled target immediately; subsequent `seek(t)` or timed
          // filmstrip capture samples exact `stepBetween(prevIdx, clamped, t / resolvedDur)`!
          nativeTransitionWindow = {
            from: prevIdx,
            to: clamped,
            durationSecs: resolvedDur,
            sampling: false,
          };
          nativeSnapNextFrame = true;
        } else {
          nativeTransitionWindow = null;
          if (!playing || calm) nativeSnapNextFrame = true;
        }
      }
    }
    applyHighlightToSurface(slot);
    paintSurface(slot);
    if (book && slot.id === activeSurfaceId) {
      emitFreshActiveRects(slot);
    }
    emit({ kind: 'cueFired', cueId: `scene:${clamped}`, source: 'manual' });
    emitBoard();
    emitActiveState();
  }

  function spawnSurfaceInternal(requestedId: SurfaceId | undefined, source?: SurfaceSpawnSource) {
    if (!book) return;
    if (activeEngineMode === 'rust-wasm-gpu' || !compiled) {
      fallBackToJs(false, () => {
        if (!compiled || activeEngineMode === 'rust-wasm-gpu') return;
        spawnSurfaceInternal(requestedId, source);
      });
      return;
    }
    const ref = getActiveSurface();
    const w = ref ? Math.min(480, ref.width) : 440;
    const h = ref ? Math.min(420, ref.height) : 400;
    const pos = nextCanvasPosition(w, h);

    if (source?.kind === 'duplicate') {
      const src = surfaces.get(source.sourceSurfaceId) ?? ref;
      if (!src) return;
      const dupVariantIds = [...src.activeVariantIds];
      const dupStyle = composeStyleForSlot({ ...src, activeVariantIds: dupVariantIds });
      const created = createSurfaceSlot({
        id: requestedId,
        title: `${src.title} Copy`,
        x: pos.x,
        y: pos.y,
        width: src.width,
        height: src.height,
        sceneIndex: src.sceneIndex,
        style: dupStyle,
        activeVariantId: src.activeVariantId,
        activeVariantIds: dupVariantIds,
      });
      activeSurfaceId = created.id;
      emitBoard();
      emitActiveState();
      return;
    }

    if (source?.kind === 'variant') {
      const saved = savedVariants.find((v) => v.id === source.variantId);
      if (saved) {
        const variantIds = [saved.id];
        const composed = composeStyleForSlot({
          ...(ref ?? {
            id: '',
            title: '',
            x: 0,
            y: 0,
            width: w,
            height: h,
            sceneIndex: saved.sceneIndex,
            style: canonicalStyle,
            activeVariantId: saved.id,
            activeVariantIds: variantIds,
            canvas: null,
            painter: null,
            show: null,
          }),
          activeVariantIds: variantIds,
        });
        const created = createSurfaceSlot({
          id: requestedId,
          title: saved.label,
          x: pos.x,
          y: pos.y,
          width: w,
          height: h,
          sceneIndex: saved.sceneIndex,
          style: composed,
          activeVariantId: saved.id,
          activeVariantIds: variantIds,
        });
        activeSurfaceId = created.id;
        emitBoard();
        emitActiveState();
        return;
      }
      const byIdIdx = (book.scenes ?? []).findIndex(
        (s) => (s as { id?: string } | undefined)?.id === source.variantId,
      );
      const parsedIdx = Number(source.variantId);
      const byNameIdx = (book.scenes ?? []).findIndex((s) => s?.name === source.variantId);
      const targetIdx =
        byIdIdx >= 0
          ? byIdIdx
          : Number.isInteger(parsedIdx) && parsedIdx >= 0 && parsedIdx < compiled.count
            ? parsedIdx
            : byNameIdx >= 0
              ? byNameIdx
              : 0;
      const scTitle = book.scenes?.[targetIdx]?.name || `Scene ${targetIdx + 1}`;
      const scKey = sceneKeyFor(targetIdx);
      const created = createSurfaceSlot({
        id: requestedId,
        title: scTitle,
        x: pos.x,
        y: pos.y,
        width: w,
        height: h,
        sceneIndex: targetIdx,
        style: cloneJson(canonicalStyle),
        activeVariantId: scKey,
        activeVariantIds: [],
      });
      activeSurfaceId = created.id;
      emitBoard();
      emitActiveState();
      return;
    }

    // Default addCanvas: pick next unused scene on multi-scene books, anchored to canonicalStyle
    const usedScenes = new Set([...surfaces.values()].map((s) => s.sceneIndex));
    let targetScene = ref?.sceneIndex ?? 0;
    if (compiled.count > 1) {
      for (let i = 0; i < compiled.count; i++) {
        if (!usedScenes.has(i)) {
          targetScene = i;
          break;
        }
      }
    }
    const label =
      compiled.count > 1
        ? book.scenes?.[targetScene]?.name || `Scene ${targetScene + 1}`
        : `Canvas ${surfaces.size + 1}`;
    const created = createSurfaceSlot({
      id: requestedId,
      title: label,
      x: pos.x,
      y: pos.y,
      width: w,
      height: h,
      sceneIndex: targetScene,
      style: cloneJson(canonicalStyle),
      activeVariantId: String(targetScene),
      activeVariantIds: [],
    });
    activeSurfaceId = created.id;
    emitBoard();
    emitActiveState();
  }

  const authoring: AuthoringHost = {
    undo() {
      // Ephemeral Roll/Sweep/style preview cancellation only — durable history lives in `.pc` session undo.
      const slot = getActiveSurface();
      if (!slot || ephemeralPreviewBaseline === null) return;
      clearPreview(true);
      emitActiveState();
    },
    redo() {
      // No parallel host-side history stack: durable redo lives in `.pc` session history.
    },
    setControl(controlId, value, targetEntityId) {
      if (controlId === 'render.scene') {
        const slot = getActiveSurface();
        if (!slot || !book) return;
        const scenes = book.scenes ?? [];
        const raw = typeof value === 'number' ? value : String(value ?? '');
        let targetIdx = -1;
        if (typeof raw === 'number' && Number.isInteger(raw) && raw >= 0 && raw < scenes.length) {
          targetIdx = raw;
        } else if (typeof raw === 'string' && raw.length > 0) {
          targetIdx = scenes.findIndex((s) => (s as { id?: string })?.id === raw || s?.name === raw);
          if (targetIdx < 0) {
            const parsed = Number(raw);
            if (Number.isInteger(parsed) && parsed >= 0 && parsed < scenes.length) targetIdx = parsed;
          }
        }
        if (targetIdx >= 0) goToSceneOnSlot(slot, targetIdx);
        return;
      }
      if (controlId.startsWith('role.')) {
        const role = controlId.slice('role.'.length);
        if (!role) return;
        const hex = typeof value === 'string' ? value.trim() : '';
        if (hex && !parseStrictHexRgbUnit(hex)) return;
        const prev = roleOverrides.get(role);
        if (!hex) {
          roleOverrides.delete(role);
        } else {
          roleOverrides.set(role, hex);
        }
        if (!syncRoleRemapsToSurfaces()) {
          if (prev === undefined) roleOverrides.delete(role);
          else roleOverrides.set(role, prev);
          return;
        }
        const activeSlot = getActiveSurface();
        if (activeSlot) {
          if (activeEngineMode === 'rust-wasm-gpu') nativeSnapNextFrame = !playing || calm;
          paintSurface(activeSlot);
        }
        return;
      }
      if (applyTransitionControl(controlId, value, targetEntityId)) return;
      const slot = getActiveSurface();
      if (!slot || !book || !controlId.startsWith('style.')) return;
      clearPreview(true);
      const beforeStyle = composeStyleForSlot(slot);
      const afterStyle = applyStyleValuesMap(beforeStyle, { [controlId]: value }, book, slot.sceneIndex);
      commitSlotStyleEdit(slot, beforeStyle, afterStyle);
    },
    previewControl(controlId, value, targetEntityId) {
      const slot = getActiveSurface();
      if (!slot || !book) return false;
      if (controlId.startsWith('role.')) {
        const role = controlId.slice('role.'.length);
        if (!role) return false;
        const hex = typeof value === 'string' ? value.trim() : '';
        if (hex && !parseStrictHexRgbUnit(hex)) return false;
        const prev = previewRoleOverrides.get(role);
        if (!hex) {
          previewRoleOverrides.delete(role);
        } else {
          previewRoleOverrides.set(role, hex);
        }
        if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
          if (!hex) {
            nativeRenderer.clearPreviewControl(controlId);
          } else if (!nativeRenderer.previewControl(book, slot.sceneIndex, controlId, hex)) {
            if (prev === undefined) previewRoleOverrides.delete(role);
            else previewRoleOverrides.set(role, prev);
            return false;
          }
          nativeSnapNextFrame = !playing || calm;
          paintSurface(slot);
          return true;
        }
        syncRoleRemapsToSurfaces();
        paintSurface(slot);
        return true;
      }
      if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
        const applied = nativeRenderer.previewControl(
          book,
          slot.sceneIndex,
          controlId,
          value,
          targetEntityId ?? undefined,
        );
        if (applied) {
          // Mirror active transactional preview in host state so native -> JS fallback (e.g. a
          // subsequent `role.*` preview) preserves style/entity previews regardless of call order.
          if (controlId.startsWith('style.')) {
            if (!ephemeralPreviewBaseline) ephemeralPreviewBaseline = composeStyleForSlot(slot);
            previewStyleControls.set(controlId, value);
            slot.style = applyStyleValuesMap(
              ephemeralPreviewBaseline,
              Object.fromEntries(previewStyleControls),
              book,
              slot.sceneIndex,
            );
          } else if (
            targetEntityId &&
            typeof value === 'number' &&
            Number.isFinite(value)
          ) {
            const bps = Array.isArray(book.backplates) ? book.backplates : [];
            if (controlId === 'entity.size' && value > 0 && bps.some((bp) => bp?.id === targetEntityId)) {
              previewBackplateSizes.set(targetEntityId, value);
            } else if (
              controlId === 'entity.x' ||
              controlId === 'entity.y' ||
              (controlId === 'entity.size' && value > 0) ||
              controlId === 'entity.depth'
            ) {
              const patch: PreviewHoldPatch = { ...(previewHoldTransforms.get(targetEntityId) ?? {}) };
              if (controlId === 'entity.x') patch.x = value;
              else if (controlId === 'entity.y') patch.y = value;
              else if (controlId === 'entity.size') patch.size = value;
              else if (controlId === 'entity.depth') patch.depth = value;
              previewHoldTransforms.set(targetEntityId, patch);
            }
          }
          nativeSnapNextFrame = !playing || calm;
          paintSurface(slot);
          emitFreshActiveRects(slot);
          return true;
        }
        return false;
      }
      if (controlId.startsWith('style.')) {
        if (!ephemeralPreviewBaseline) ephemeralPreviewBaseline = composeStyleForSlot(slot);
        previewStyleControls.set(controlId, value);
        slot.style = applyStyleValuesMap(
          ephemeralPreviewBaseline,
          Object.fromEntries(previewStyleControls),
          book,
          slot.sceneIndex,
        );
        applyStyleToSurface(slot);
        paintSurface(slot);
        return true;
      }
      if (
        !targetEntityId ||
        typeof value !== 'number' ||
        !Number.isFinite(value) ||
        (controlId !== 'entity.x' &&
          controlId !== 'entity.y' &&
          controlId !== 'entity.size' &&
          controlId !== 'entity.depth')
      ) {
        return false;
      }
      // 1. Book-level Backplate live resize (0ms uniform update, cascades via `parent` chain)
      const bps = Array.isArray(book.backplates) ? book.backplates : [];
      if (bps.some((bp) => bp?.id === targetEntityId)) {
        if (controlId !== 'entity.size' || value <= 0) return false;
        previewBackplateSizes.set(targetEntityId, value);
        applyHighlightToSurface(slot);
        paintSurface(slot);
        return true;
      }
      // 2. Scene hold live transform (0ms holding.frame + descendants + live Thread anchors + picture.touch())
      if (!compiled || compiled.count <= 0) return false;
      const clampedIdx = Math.max(0, Math.min(slot.sceneIndex, compiled.count - 1));
      const patch: PreviewHoldPatch = { ...(previewHoldTransforms.get(targetEntityId) ?? {}) };
      if (controlId === 'entity.x') patch.x = value;
      else if (controlId === 'entity.y') patch.y = value;
      else if (controlId === 'entity.size' && value > 0) patch.size = value;
      else if (controlId === 'entity.depth') patch.depth = value;
      else return false;
      previewHoldTransforms.set(targetEntityId, patch);
      if (!applyPreviewHoldTransformsToCompiled(slot)) return false;

      paintSurface(slot);
      const { entities } = extractEntitiesForScene(book, clampedIdx, paintingNamed);
      const rects = measureCompiledRects(compiled, clampedIdx, entities, slot.width, slot.height);
      emit({ kind: 'rectsUpdated', rects });
      return true;
    },
    clearPreviewControl(controlId, targetEntityId) {
      const slot = getActiveSurface();
      const hadPreviewRoles = previewRoleOverrides.size > 0;
      if (!controlId) {
        previewRoleOverrides.clear();
      } else if (controlId.startsWith('role.')) {
        previewRoleOverrides.delete(controlId.slice('role.'.length));
      }
      if (hadPreviewRoles) {
        // Always flush JS painters immediately so hidden/fallback painters never retain stale remaps.
        syncRoleRemapsToSurfaces();
      }
      let restoredStyle = false;
      if (!controlId) {
        if (ephemeralPreviewBaseline !== null || previewStyleControls.size > 0) {
          restoredStyle = true;
          previewStyleControls.clear();
          ephemeralPreviewBaseline = null;
          previewCandidateId = null;
          for (const s of surfaces.values()) {
            s.style = composeStyleForSlot(s);
            applyStyleToSurface(s);
          }
        }
      } else if (controlId.startsWith('style.')) {
        const hadKey = previewStyleControls.delete(controlId);
        if (hadKey || ephemeralPreviewBaseline !== null) {
          restoredStyle = true;
          if (previewStyleControls.size === 0 && previewCandidateId === null) {
            ephemeralPreviewBaseline = null;
            for (const s of surfaces.values()) {
              s.style = composeStyleForSlot(s);
              applyStyleToSurface(s);
            }
          } else if (slot && book && ephemeralPreviewBaseline) {
            slot.style = applyStyleValuesMap(
              ephemeralPreviewBaseline,
              Object.fromEntries(previewStyleControls),
              book,
              slot.sceneIndex,
            );
            applyStyleToSurface(slot);
          }
        }
      }
      if (targetEntityId) {
        if (!controlId || controlId === 'entity.size') previewBackplateSizes.delete(targetEntityId);
        if (!controlId) {
          previewHoldTransforms.delete(targetEntityId);
        } else {
          const cur = previewHoldTransforms.get(targetEntityId);
          if (cur) {
            if (controlId === 'entity.x') delete cur.x;
            else if (controlId === 'entity.y') delete cur.y;
            else if (controlId === 'entity.size') delete cur.size;
            else if (controlId === 'entity.depth') delete cur.depth;
            if (Object.keys(cur).length === 0) previewHoldTransforms.delete(targetEntityId);
          }
        }
      } else {
        previewHoldTransforms.clear();
        previewBackplateSizes.clear();
      }
      // Always restore compiled frames to baseline first; if partial entity previews remain,
      // re-apply ONLY the remaining fields so cleared axes never stay stale.
      restoreBaselineHoldFrames();
      if (previewHoldTransforms.size > 0 && slot && activeEngineMode !== 'rust-wasm-gpu') {
        applyPreviewHoldTransformsToCompiled(slot);
      }
      if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
        nativeRenderer.clearPreviewControl(controlId ?? undefined, targetEntityId ?? undefined);
        if (slot) {
          nativeSnapNextFrame = !playing || calm;
          paintSurface(slot);
          emitFreshActiveRects(slot);
          if (restoredStyle || hadPreviewRoles) emitActiveState();
        }
        return;
      }
      if (slot) {
        applyHighlightToSurface(slot);
        touchCompiledScene(slot.sceneIndex);
        paintAllSurfaces();
        emitFreshActiveRects(slot);
        if (restoredStyle || hadPreviewRoles) emitActiveState();
      }
    },
    setParam(paramId, value) {
      const cid = paramId.startsWith('style.') ? paramId : `style.${paramId}`;
      authoring.setControl?.(cid, value as InspectorControlValue);
    },
    rollParams(mode, groupId) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      if (mode) rollMode = mode;
      const sections = inspectSceneSections(slot.style, lockedControls, (book as { look?: unknown } | null)?.look);
      const sample = exploreControls(sections, lockedControls, {
        count: 1,
        mode: rollMode,
        seed: `particle-roll-${rollSeq++}-${tick}`,
        groupId: groupId ?? null,
      })[0];
      if (!sample) return;
      if (!ephemeralPreviewBaseline) ephemeralPreviewBaseline = cloneJson(slot.style);
      previewCandidateId = null;
      slot.style = applyStyleValuesMap(slot.style, sample.values, book, slot.sceneIndex);
      applyStyleToSurface(slot);
      paintSurface(slot);
      emitActiveState();
    },
    toggleParamLock(paramId, locked) {
      const cid = paramId.startsWith('style.') ? paramId : `style.${paramId}`;
      if (locked) lockedControls.add(cid);
      else lockedControls.delete(cid);
      emitActiveState();
    },
    setLayerState() {},
    setSlotText() {},
    setDemoSample() {},
    setSlotAsset() {},
    readSourceSlot(requestId) {
      emit({ kind: 'exportFailed', requestId, message: 'Cutout is not applicable to particle scenes.' });
    },
    sweepCandidates(count = 4, explore = true, mode) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      clearPreview(true);
      const resolvedMode: RollMode = mode ?? (explore ? rollMode : 'sweet_only');
      if (mode) rollMode = mode;
      const sections = inspectSceneSections(slot.style, lockedControls, (book as { look?: unknown } | null)?.look);
      const sampled = exploreControls(sections, lockedControls, {
        count,
        mode: resolvedMode,
        seed: `particle-sweep-${sweepSeq++}-${tick}`,
        labelPrefix: 'Candidate',
      });
      candidates = sampled.map((s) => ({
        id: s.id,
        label: s.label,
        exploredOutsideSweet: s.exploredOutsideSweet,
        values: s.values,
        patches: s.patches,
      }));
      emitActiveState();
    },
    previewCandidate(candidateId) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      if (!candidateId) {
        clearPreview(true);
        emitActiveState();
        return;
      }
      const cand = candidates.find((c) => c.id === candidateId);
      if (!cand) return;
      if (!ephemeralPreviewBaseline) ephemeralPreviewBaseline = cloneJson(slot.style);
      previewCandidateId = cand.id;
      slot.style = applyStyleValuesMap(ephemeralPreviewBaseline, cand.values, book, slot.sceneIndex);
      applyStyleToSurface(slot);
      paintSurface(slot);
      emitActiveState();
    },
    morphCandidates(fromId, toId, t) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      const from = candidates.find((c) => c.id === fromId);
      const to = candidates.find((c) => c.id === toId);
      if (!from || !to) return;
      if (!ephemeralPreviewBaseline) ephemeralPreviewBaseline = cloneJson(slot.style);
      previewCandidateId = to.id;
      const blended = interpolateControlMaps(from.values, to.values, t);
      slot.style = applyStyleValuesMap(ephemeralPreviewBaseline, blended, book, slot.sceneIndex);
      applyStyleToSurface(slot);
      paintSurface(slot);
    },
    applyCandidate(candidateId, subset) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      const cand = candidates.find((c) => c.id === candidateId);
      if (!cand) return;
      const beforeStyle = composeStyleForSlot(slot);
      clearPreview(false);
      const afterStyle = applyStyleValuesMap(beforeStyle, cand.values, book, slot.sceneIndex, subset);
      commitSlotStyleEdit(slot, beforeStyle, afterStyle);
    },
    saveCurrentVariant(label) {
      const slot = getActiveSurface();
      if (!slot) return;
      clearPreview(false);
      const seq = variantSeq++;
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const delta = computeStyleDelta(canonicalStyle, slot.style);
      savedVariants = [
        ...savedVariants,
        { id, label: cleanLabel, sceneIndex: slot.sceneIndex, style: cloneJson(slot.style), delta },
      ];
      slot.activeVariantIds = [id];
      slot.activeVariantId = id;
      slot.style = composeStyleForSlot(slot);
      slot.title = cleanLabel;
      applyStyleToSurface(slot);
      paintSurface(slot);
      emitBoard();
      emitActiveState();
    },
    promoteCandidate(candidateId, label) {
      const slot = getActiveSurface();
      if (!slot || !book) return;
      const cand = candidates.find((c) => c.id === candidateId);
      if (!cand) return;
      const base = ephemeralPreviewBaseline ? cloneJson(ephemeralPreviewBaseline) : cloneJson(slot.style);
      const promotedStyle = applyStyleValuesMap(base, cand.values, book, slot.sceneIndex);
      clearPreview(false);
      const seq = variantSeq++;
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const delta = computeStyleDelta(canonicalStyle, promotedStyle);
      savedVariants = [
        ...savedVariants,
        { id, label: cleanLabel, sceneIndex: slot.sceneIndex, style: promotedStyle, delta },
      ];
      slot.activeVariantIds = [id];
      slot.activeVariantId = id;
      slot.style = composeStyleForSlot(slot);
      slot.title = cleanLabel;
      applyStyleToSurface(slot);
      paintSurface(slot);
      emitBoard();
      emitActiveState();
    },
    renameVariant(variantId, label) {
      const clean = label.trim();
      if (!clean) return;
      const idx = savedVariants.findIndex((v) => v.id === variantId);
      if (idx < 0) return;
      savedVariants = savedVariants.map((v, i) => (i === idx ? { ...v, label: clean } : v));
      for (const s of surfaces.values()) {
        if (s.activeVariantIds.length === 1 && s.activeVariantIds[0] === variantId) {
          s.title = clean;
        } else if (s.activeVariantIds.includes(variantId)) {
          s.title = s.activeVariantIds
            .map((vid) => savedVariants.find((v) => v.id === vid)?.label ?? vid)
            .join(' + ');
        }
      }
      emitBoard();
      emitActiveState();
    },
    removeVariant(variantId) {
      const slot = getActiveSurface();
      if (!slot || !savedVariants.some((v) => v.id === variantId)) return;
      clearPreview(false);
      savedVariants = savedVariants.filter((v) => v.id !== variantId);
      const nextCombos: Record<string, StyleDelta> = {};
      for (const [k, v] of Object.entries(comboOverrides)) {
        if (!k.split('+').includes(variantId)) nextCombos[k] = v;
      }
      comboOverrides = nextCombos;
      for (const s of surfaces.values()) {
        if (s.activeVariantIds.includes(variantId)) {
          s.activeVariantIds = s.activeVariantIds.filter((id) => id !== variantId);
          s.activeVariantId = s.activeVariantIds[0] ?? sceneKeyFor(s.sceneIndex);
          s.style = composeStyleForSlot(s);
          s.title =
            s.activeVariantIds.length > 0
              ? s.activeVariantIds
                  .map((vid) => savedVariants.find((v) => v.id === vid)?.label ?? vid)
                  .join(' + ')
              : book?.scenes?.[s.sceneIndex]?.name || book?.name || 'Canvas 1';
          applyStyleToSurface(s);
          paintSurface(s);
        }
      }
      emitBoard();
      emitActiveState();
    },
    removeVariantCombo(comboId) {
      const slot = getActiveSurface();
      if (!slot || !(comboId in comboOverrides)) return;
      clearPreview(false);
      const nextCombos = { ...comboOverrides };
      delete nextCombos[comboId];
      comboOverrides = nextCombos;
      for (const s of surfaces.values()) {
        s.style = composeStyleForSlot(s);
        applyStyleToSurface(s);
        paintSurface(s);
      }
      emitActiveState();
    },
    exportBundle(requestId) {
      emit({ kind: 'exportFailed', requestId, message: 'Bundle export is available for Render Modules.' });
    },
    spawnSurface(surfaceId, source) {
      spawnSurfaceInternal(surfaceId, source);
    },
    addCanvas(presetId) {
      spawnSurfaceInternal(undefined, presetId ? { kind: 'variant', variantId: presetId } : undefined);
    },
    duplicateCanvas(canvasId) {
      spawnSurfaceInternal(undefined, { kind: 'duplicate', sourceSurfaceId: canvasId });
    },
    removeCanvas(canvasId) {
      if (surfaces.size <= 1) return;
      const target = surfaces.get(canvasId);
      if (!target) return;
      detachSurfacePainter(target);
      surfaces.delete(canvasId);
      pendingElements.delete(canvasId);
      if (activeSurfaceId === canvasId) {
        activeSurfaceId = surfaces.keys().next().value ?? '';
      }
      emitBoard();
      emitActiveState();
    },
    selectCanvas(canvasId) {
      if (!surfaces.has(canvasId) || activeSurfaceId === canvasId) return;
      clearPreview(true);
      activeSurfaceId = canvasId;
      for (const s of surfaces.values()) applyHighlightToSurface(s);
      const slot = getActiveSurface();
      if (slot && book) {
        const { entities } = extractEntitiesForScene(book, slot.sceneIndex, paintingNamed);
        const rects = measureCompiledRects(compiled, slot.sceneIndex, entities, slot.width, slot.height);
        emit({ kind: 'rectsUpdated', rects });
      }
      emitBoard();
      emitActiveState();
    },
    moveCanvas(canvasId, x, y) {
      const target = surfaces.get(canvasId);
      if (!target) return;
      target.x = Math.round(x);
      target.y = Math.round(y);
      emitBoard();
    },
    attachSurfaceElement(surfaceId, container) {
      if (surfaceId === 'main') return;
      if (surfaceId === activeSurfaceId || surfaces.size <= 1) {
        activeBoardContainer = container;
        if (container && activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
          nativeRenderer.reparentTo(container);
          setJsCanvasVisible(false);
          const slot = getActiveSurface();
          if (slot) paintSurface(slot);
        }
      }
    },
    attachCanvasElement(canvasId, el) {
      const slot =
        surfaces.get(canvasId) ??
        (canvasId === 'main' ? getActiveSurface() : undefined);
      if (!el) {
        pendingElements.delete(canvasId);
        if (slot) detachSurfacePainter(slot);
        return;
      }
      if (!slot) {
        pendingElements.set(canvasId, el);
        return;
      }
      if (slot.canvas === el) return;
      detachSurfacePainter(slot);
      slot.canvas = el;
      if (slot.id === activeSurfaceId && activeEngineMode === 'rust-wasm-gpu') {
        setJsCanvasVisible(false);
        return;
      }
      if (compiled) {
        mountCompiledOntoSurface(slot);
        paintSurface(slot);
      }
    },
    getActiveEngineMode() {
      return activeEngineMode;
    },
    getNativeGaps() {
      return latestNativeGaps;
    },
    pickEntity(xCss: number, yCss: number) {
      if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer?.isReady()) {
        return nativeRenderer.pickEntity(xCss, yCss, dpr);
      }
      return null;
    },
  } as AuthoringHost;

  function send(cmd: RendererCommand) {
    if (disposed) return;
    switch (cmd.kind) {
      case 'mount':
      case 'resize': {
        stageWidth = Math.max(320, Math.round(cmd.width));
        stageHeight = Math.max(240, Math.round(cmd.height));
        dpr = Math.max(1, Math.min(2, cmd.dpr || 1));
        for (const s of surfaces.values()) resizeSurfaceBacking(s);
        paintAllSurfaces();
        const active = getActiveSurface();
        if (book && active) {
          emitFreshActiveRects(active);
        }
        return;
      }
      case 'mountSurface':
      case 'resizeSurface': {
        const target = surfaces.get(cmd.surfaceId);
        if (target) {
          target.width = Math.max(120, Math.round(cmd.viewport.width));
          target.height = Math.max(120, Math.round(cmd.viewport.height));
          dpr = Math.max(1, Math.min(2, cmd.viewport.dpr || dpr));
          resizeSurfaceBacking(target);
          paintSurface(target);
        }
        return;
      }
      case 'unmountSurface':
        authoring.removeCanvas?.(cmd.surfaceId);
        return;
      case 'setActiveSurface':
        authoring.selectCanvas?.(cmd.surfaceId);
        return;
      case 'setDocument': {
        clearLivePreviewState();
        savedVariants = [];
        comboOverrides = {};
        candidates = [];
        previewCandidateId = null;
        canonicalStyle = cmd.style
          ? cloneJson(cmd.style as RenderStyle)
          : { look: 'brushed', knobs: { ...DEFAULT_STYLE_KNOBS } };
        const incomingBook = cmd.document as BookDocument;
        for (const s of surfaces.values()) {
          s.activeVariantIds = [];
          s.activeVariantId = sceneKeyFor(s.sceneIndex, incomingBook);
          s.style = composeStyleForSlot(s);
        }
        roleOverrides.clear();
        nativeForceJsForCurrentSession = false;
        nativeFallbackReason = 'none';
        lastCompileSig = '';
        userEditedTransition = false;
        stopNativeTransitionPreview();
        nativeTransitionWindow = null;
        fallbackQueue = [];
        fallbackInFlight = null;
        void compileAndSwap(incomingBook, cmd.sceneIndex ?? 0, cmd.style as RenderStyle | undefined);
        return;
      }
      case 'applyPayload': {
        authoring.clearPreviewControl?.();
        clearLivePreviewState();
        userEditedTransition = false;
        if (nativeFallbackReason === 'transition') {
          nativeForceJsForCurrentSession = false;
          nativeFallbackReason = 'none';
        }
        stopNativeTransitionPreview();
        nativeTransitionWindow = null;
        const nextBook = cmd.payload as BookDocument | null | undefined;
        if (nextBook && typeof nextBook === 'object' && Array.isArray(nextBook.scenes)) {
          const curIdx = getActiveSurface()?.sceneIndex ?? 0;
          const clampedIdx =
            nextBook.scenes.length > 0 ? Math.min(curIdx, nextBook.scenes.length - 1) : 0;
          void compileAndSwap(nextBook, clampedIdx);
        }
        return;
      }
      case 'setScene':
        if (book) void compileAndSwap(book, cmd.sceneIndex);
        return;
      case 'setStyle': {
        const slot = getActiveSurface();
        if (!slot) return;
        clearPreview(false);
        canonicalStyle = cloneJson(cmd.style as RenderStyle);
        for (const s of surfaces.values()) {
          s.style = composeStyleForSlot(s);
          applyStyleToSurface(s);
          paintSurface(s);
        }
        emitActiveState();
        return;
      }
      case 'setHighlight':
        highlightIds = cmd.entityIds && cmd.entityIds.length > 0 ? [...cmd.entityIds] : null;
        highlightMode = cmd.mode ?? 'dim';
        for (const s of surfaces.values()) applyHighlightToSurface(s);
        paintAllSurfaces();
        return;
      case 'setPlaying':
        playing = cmd.playing;
        if (playing) {
          stopNativeTransitionPreview();
          nativeTransitionWindow = null;
          nativeStoryboardProgress = null;
          exitStoryboardMode(false);
        }
        if (playing && !calm && !storyboardActive) {
          lastFrameMs = 0;
          scheduleFrame();
        } else {
          stopLoop();
          flushDurableLiveRects();
        }
        return;
      case 'seek':
        stopNativeTransitionPreview();
        if (storyboardActive) {
          storyboardAmbientTick = Math.max(0, Math.round(cmd.timeSeconds * 60));
        } else {
          tick = Math.max(0, Math.round(cmd.timeSeconds * 60));
          if (nativeTransitionWindow && (!playing || calm)) {
            nativeTransitionWindow.sampling = true;
          }
        }
        paintAllSurfaces();
        flushDurableLiveRects();
        return;
      case 'goToScene': {
        exitStoryboardMode(false);
        const slot = getActiveSurface();
        if (!slot) return;
        const builtInCount = book?.scenes?.length ?? 0;
        if (cmd.sceneIndex >= builtInCount) {
          const saved = savedVariants[cmd.sceneIndex - builtInCount];
          if (saved) {
            slot.title = saved.label;
            goToSceneOnSlot(slot, saved.sceneIndex, cmd.durationSecs, saved.id, cmd.manner, [saved.id]);
          }
          return;
        }
        goToSceneOnSlot(slot, cmd.sceneIndex, cmd.durationSecs, null, cmd.manner, []);
        return;
      }
      case 'setVariants': {
        const slot = cmd.surfaceId
          ? (surfaces.get(cmd.surfaceId) ?? getActiveSurface())
          : getActiveSurface();
        if (!slot) return;
        // Target-scoped component variant preview (e.g. Component Workshop):
        // smoothly morph the targeted entity between its compiled forms without touching canvas title/savedVariants.
        if (cmd.targetId) {
          const entities = (book?.entities ?? {}) as Record<string, Record<string, unknown>>;
          const targetEnt = entities[cmd.targetId];
          if (book && targetEnt) {
            const forms = (targetEnt.forms ?? {}) as Record<string, unknown>;
            const activeNames = Object.entries(cmd.variants)
              .filter(([, on]) => Boolean(on))
              .map(([name]) => name);
            const matchedForm = activeNames.find((n) => n in forms);
            const targetForm = matchedForm ?? ('main' in forms ? 'main' : Object.keys(forms)[0]);
            if (targetForm) {
              const resolved = resolveCueTransition(book, slot.sceneIndex, {
                holds: { [cmd.targetId]: { as: targetForm } },
              });
              if (resolved?.statePatch) {
                applyStatePatchOnSlot(
                  slot,
                  resolved.statePatch,
                  resolved.manner,
                  resolved.durationSecs,
                );
              }
            }
          }
          return;
        }
        clearPreview(false);
        const nextActive = savedVariants
          .filter((sv) => cmd.variants[sv.id] === true)
          .map((sv) => sv.id);
        slot.activeVariantIds = nextActive;
        slot.activeVariantId = nextActive[0] ?? sceneKeyFor(slot.sceneIndex);
        slot.style = composeStyleForSlot(slot);
        slot.title =
          nextActive.length > 0
            ? nextActive
                .map((vid) => savedVariants.find((v) => v.id === vid)?.label ?? vid)
                .join(' + ')
            : book?.scenes?.[slot.sceneIndex]?.name || book?.name || 'Canvas 1';
        applyStyleToSurface(slot);
        paintSurface(slot);
        emitBoard();
        emitActiveState();
        return;
      }
      case 'goToVariant': {
        const slot = cmd.surfaceId ? (surfaces.get(cmd.surfaceId) ?? getActiveSurface()) : getActiveSurface();
        if (!slot) return;
        activeSurfaceId = slot.id;
        const saved = savedVariants.find((v) => v.id === cmd.variantId);
        if (saved) {
          clearPreview(false);
          slot.title = saved.label;
          goToSceneOnSlot(slot, saved.sceneIndex, cmd.durationSecs, saved.id, undefined, [saved.id]);
          return;
        }
        const cand = candidates.find((c) => c.id === cmd.variantId);
        if (cand) {
          authoring.previewCandidate?.(cand.id);
          return;
        }
        const byId = (book?.scenes ?? []).findIndex(
          (s) => (s as { id?: string } | undefined)?.id === cmd.variantId,
        );
        const parsed = Number(cmd.variantId);
        const byName = (book?.scenes ?? []).findIndex((s) => s?.name === cmd.variantId);
        const targetIdx =
          byId >= 0
            ? byId
            : Number.isInteger(parsed) && parsed >= 0 && compiled && parsed < compiled.count
              ? parsed
              : byName >= 0
                ? byName
                : -1;
        if (targetIdx >= 0) {
          goToSceneOnSlot(slot, targetIdx, cmd.durationSecs);
        }
        return;
      }
      case 'applyControl': {
        const c = cmd.control;
        switch (c.kind) {
          case 'role': {
            authoring.setControl?.(`role.${c.role}`, c.colour);
            return;
          }
          case 'param': {
            if ((c.id === 'speed' || c.id === 'tempo') && typeof c.value === 'number' && Number.isFinite(c.value)) {
              playbackSpeed = Math.max(0.1, Math.min(3.0, c.value));
              return;
            }
            const slot = getActiveSurface();
            if (slot && c.id in slot.style.knobs && typeof c.value === 'number' && Number.isFinite(c.value)) {
              clearPreview(true);
              const beforeStyle = composeStyleForSlot(slot);
              const afterStyle: RenderStyle = {
                ...beforeStyle,
                knobs: { ...beforeStyle.knobs, [c.id]: c.value },
              };
              commitSlotStyleEdit(slot, beforeStyle, afterStyle);
              return;
            }
            const cid = c.id.startsWith('style.') ? c.id : `style.${c.id}`;
            authoring.setControl?.(cid, c.value as InspectorControlValue);
            return;
          }
          case 'scene': {
            exitStoryboardMode(true);
            const slot = getActiveSurface();
            if (!slot || !book?.scenes) return;
            const idx = book.scenes.findIndex(
              (s) => s?.name === c.id || (s as { id?: string } | undefined)?.id === c.id,
            );
            if (idx >= 0) {
              goToSceneOnSlot(slot, idx, c.request?.durationSecs);
            }
            return;
          }
          case 'cue':
            send({ kind: 'fireCue', cueId: c.id });
            return;
          case 'driver':
            send({ kind: 'setDriver', driver: c.id, value: c.value });
            return;
          case 'playing':
            send({ kind: 'setPlaying', playing: c.playing });
            return;
          case 'calm':
            send({ kind: 'setCalm', calm: c.calm });
            return;
          case 'surface':
            send({
              kind: 'resize',
              width: c.surface.width,
              height: c.surface.height,
              dpr: c.surface.backingScale ?? 1,
            });
            return;
          default:
            return;
        }
      }
      case 'setControl':
        authoring.setControl?.(cmd.controlId, cmd.value);
        return;
      case 'fireCue': {
        const slot = getActiveSurface();
        const resolved = slot ? resolveCueTransition(book, slot.sceneIndex, cmd.cueId) : null;
        if (slot && resolved) {
          if (resolved.look) {
            cueLookOverrides = { ...(cueLookOverrides ?? {}), ...resolved.look };
            applyStyleToSurface(slot);
          }
          if (resolved.statePatch) {
            applyStatePatchOnSlot(slot, resolved.statePatch, resolved.manner, resolved.durationSecs);
          } else if (typeof resolved.sceneIndex === 'number') {
            goToSceneOnSlot(slot, resolved.sceneIndex, resolved.durationSecs, null, resolved.manner);
          } else {
            paintAllSurfaces();
          }
        } else {
          tick += 8;
          paintAllSurfaces();
        }
        emit({ kind: 'cueFired', cueId: cmd.cueId, source: 'manual' });
        return;
      }
      case 'setDriver': {
        const numVal =
          typeof cmd.value === 'boolean'
            ? cmd.value
              ? 1
              : 0
            : typeof cmd.value === 'number' && Number.isFinite(cmd.value)
              ? cmd.value
              : null;
        if (numVal === null) return;
        const prev = driverValues[cmd.driver] ?? 0;
        driverValues = { ...driverValues, [cmd.driver]: numVal };
        if (cmd.driver === 'storyboard') {
          stopNativeTransitionPreview();
          nativeTransitionWindow = null;
          scrubStoryboardProgress(numVal);
          if ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5)) {
            emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
          }
          return;
        }
        syncDriverEvaluations(true);
        paintAllSurfaces();
        if (cmd.driver === 'scroll' && ((prev < 0.5 && numVal >= 0.5) || (prev >= 0.5 && numVal < 0.5))) {
          emit({ kind: 'cueFired', cueId: 'midpoint', source: 'crossing' });
        }
        emitActiveState();
        return;
      }
      case 'setStyleOverrides': {
        hostLookOverrides = cmd.overrides ? { ...cmd.overrides } : null;
        for (const s of surfaces.values()) {
          applyStyleToSurface(s);
        }
        paintAllSurfaces();
        emitActiveState();
        return;
      }
      case 'setCalm':
        calm = Boolean(cmd.calm);
        if (calm) {
          stopLoop();
          flushDurableLiveRects();
        } else if (playing) {
          lastFrameMs = 0;
          scheduleFrame();
        }
        emitActiveState();
        return;
      case 'resetSim': {
        stopNativeTransitionPreview();
        nativeTransitionWindow = null;
        storyboardActive = false;
        storyboardScrubTick = 0;
        storyboardBookRef = null;
        storyboardTotalTicks = 0;
        storyboardAmbientTick = 0;
        nativeStoryboardProgress = null;
        disposeStoryboardAmbientShow();
        tick = 0;
        driverValues = { scroll: 0 };
        cueLookOverrides = null;
        behaviorBridge.reset();
        syncDriverEvaluations(false);
        if (activeEngineMode === 'rust-wasm-gpu' && nativeRenderer && book) {
          const activeSlot = getActiveSurface();
          nativeRenderer.loadBook(book, activeSlot ? activeSlot.sceneIndex : 0);
          nativeSnapNextFrame = true;
          syncNativeLookAndHighlight();
          paintAllSurfaces();
          if (activeSlot) emitFreshActiveRects(activeSlot);
          emitActiveState();
          if (playing && !calm) {
            lastFrameMs = 0;
            scheduleFrame();
          }
          return;
        }
        if (!compiled) return;
        for (const s of surfaces.values()) {
          if (s.canvas) mountCompiledOntoSurface(s);
        }
        paintAllSurfaces();
        emitActiveState();
        if (playing && !calm) {
          lastFrameMs = 0;
          scheduleFrame();
        }
        return;
      }
      case 'captureOutput': {
        const slot = getActiveSurface();
        if (activeEngineMode === 'rust-wasm-gpu') {
          if (!slot || !nativeRenderer?.isReady()) {
            emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Native GPU renderer is not ready.' });
            return;
          }
          const timeSecs = tick / 60;
          const transitionBetween =
            nativeStoryboardProgress === null ? resolveNativeTransitionBetween(timeSecs) : undefined;
          const isLiveUnpaused =
            playing && !calm && nativeStoryboardProgress === null && !transitionBetween;
          const dataUrl = nativeRenderer.capturePngDataUrl({
            timeSecs,
            dtSecs: 0,
            widthCss: slot.width,
            heightCss: slot.height,
            dpr,
            sceneIndex: slot.sceneIndex,
            sceneName: book?.scenes?.[slot.sceneIndex]?.name,
            playing: isLiveUnpaused,
            calm,
            snapToScene: !isLiveUnpaused && !transitionBetween,
            storyboardProgress: nativeStoryboardProgress ?? undefined,
            transitionBetween,
          });
          if (dataUrl) {
            emit({ kind: 'outputCaptured', requestId: cmd.requestId, format: 'png', dataUrl });
          } else {
            emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Failed to capture native PNG.' });
          }
          return;
        }
        const targetCanvas = slot?.canvas ?? fallbackCanvas;
        if (
          fallbackInFlight ||
          !compiled ||
          !slot?.painter ||
          !slot?.show ||
          !targetCanvas ||
          targetCanvas.style?.display === 'none'
        ) {
          emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Canvas is not mounted.' });
          return;
        }
        try {
          if (slot) paintSurface(slot);
          emit({
            kind: 'outputCaptured',
            requestId: cmd.requestId,
            format: cmd.format,
            dataUrl: targetCanvas.toDataURL('image/png'),
          });
        } catch (err) {
          emit({
            kind: 'exportFailed',
            requestId: cmd.requestId,
            message: err instanceof Error ? err.message : 'Failed to capture PNG.',
          });
        }
        return;
      }
      case 'captureFrames': {
        const slot = getActiveSurface();
        if (activeEngineMode === 'rust-wasm-gpu') {
          if (!slot || !nativeRenderer?.isReady()) {
            emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Native GPU renderer is not ready.' });
            return;
          }
          const baseTime = tick / 60;
          const frames: string[] = [];
          for (const sec of cmd.times) {
            if (!nativeRenderer?.isReady()) {
              emit({
                kind: 'exportFailed',
                requestId: cmd.requestId,
                message: 'Native GPU renderer lost during frame capture.',
              });
              return;
            }
            const tSecs = baseTime + sec;
            const transitionBetween = nativeTransitionWindow?.sampling
              ? {
                  from: nativeTransitionWindow.from,
                  to: nativeTransitionWindow.to,
                  progress: Math.max(
                    0,
                    Math.min(1, Math.max(0, tSecs) / Math.max(0.05, nativeTransitionWindow.durationSecs)),
                  ),
                }
              : undefined;
            const url = nativeRenderer.capturePngDataUrl({
              timeSecs: tSecs,
              dtSecs: 0,
              widthCss: slot.width,
              heightCss: slot.height,
              dpr,
              sceneIndex: slot.sceneIndex,
              sceneName: book?.scenes?.[slot.sceneIndex]?.name,
              playing: false,
              calm: false,
              snapToScene: !transitionBetween,
              transitionBetween,
            });
            if (!nativeRenderer?.isReady() || !url) {
              if (nativeRenderer?.isReady()) {
                nativeSnapNextFrame = !playing || calm;
                paintSurface(slot);
              }
              emit({
                kind: 'exportFailed',
                requestId: cmd.requestId,
                message: 'Failed to capture native frame.',
              });
              return;
            }
            frames.push(url);
          }
          nativeSnapNextFrame = !playing || calm;
          paintSurface(slot);
          emit({ kind: 'framesCaptured', requestId: cmd.requestId, frames });
          return;
        }
        const targetCanvas = slot?.canvas ?? fallbackCanvas;
        if (
          fallbackInFlight ||
          !compiled ||
          !slot?.show ||
          !slot.painter ||
          !targetCanvas ||
          targetCanvas.style?.display === 'none'
        ) {
          emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Canvas is not ready for frame capture.' });
          return;
        }
        const baseTick = tick;
        const frames: string[] = [];
        const tmp = document.createElement('canvas');
        tmp.width = 640;
        tmp.height = 400;
        const ctx = tmp.getContext('2d');
        for (const sec of cmd.times) {
          const targetTick = baseTick + Math.round(sec * 60);
          slot.painter.setClock?.(targetTick / 60);
          slot.painter.paint(slot.show.at(targetTick));
          if (ctx) {
            ctx.drawImage(targetCanvas, 0, 0, 640, 400);
            frames.push(tmp.toDataURL('image/jpeg', 0.8));
          }
        }
        slot.painter.setClock?.(baseTick / 60);
        slot.painter.paint(slot.show.at(baseTick));
        emit({ kind: 'framesCaptured', requestId: cmd.requestId, frames });
        return;
      }
      case 'dispose':
        dispose();
        return;
    }
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    stopNativeTransitionPreview();
    nativeTransitionWindow = null;
    unsubPortableConfig();
    teardownNativeRenderer();
    stopLoop();
    disposeStoryboardAmbientShow();
    for (const s of surfaces.values()) detachSurfacePainter(s);
    surfaces.clear();
    pendingElements.clear();
    compiled = null;
    geometry.dispose();
    listeners.clear();
  }

  const interaction: StageInteractionHost = {
    async hitTest(req) {
      return geometry.hitTest(req, { filter: (node) => node.role !== 'surface' });
    },
    async hitTestBox(req) {
      return geometry.hitTestBox(req, { filter: (node) => node.role !== 'surface' });
    },
    observeSelection(refs, onChange) {
      return geometry.observeSelection(refs, onChange);
    },
  };

  const captureFrame = async (opts?: {
    width?: number;
    height?: number;
    format?: 'png' | 'webp' | 'svg';
    time?: number;
  }) => {
    if (fallbackInFlight) {
      await fallbackInFlight;
    }
    const slot = getActiveSurface();
    const hasExplicitTime = typeof opts?.time === 'number' && Number.isFinite(opts.time);
    const captureTimeSecs = hasExplicitTime ? Math.max(0, opts!.time!) : tick / 60;
    if (activeEngineMode === 'rust-wasm-gpu') {
      if (!slot || !nativeRenderer?.isReady()) {
        // Never fall through to the hidden, unpainted JS fallback canvas while native mode is active!
        return null;
      }
      const capW = opts?.width ?? slot.width;
      const capH = opts?.height ?? slot.height;
      const useStoryboard = !hasExplicitTime && nativeStoryboardProgress !== null;
      const transitionBetween =
        !useStoryboard
          ? hasExplicitTime && nativeTransitionWindow?.sampling
            ? {
                from: nativeTransitionWindow.from,
                to: nativeTransitionWindow.to,
                progress: Math.max(
                  0,
                  Math.min(1, Math.max(0, captureTimeSecs) / Math.max(0.05, nativeTransitionWindow.durationSecs)),
                ),
              }
            : resolveNativeTransitionBetween(captureTimeSecs)
          : undefined;
      const isLiveUnpaused = !hasExplicitTime && !useStoryboard && !transitionBetween && playing && !calm;
      const dataUrl = nativeRenderer.capturePngDataUrl({
        timeSecs: captureTimeSecs,
        dtSecs: 0,
        widthCss: capW,
        heightCss: capH,
        dpr,
        sceneIndex: slot.sceneIndex,
        sceneName: book?.scenes?.[slot.sceneIndex]?.name,
        playing: isLiveUnpaused,
        calm: hasExplicitTime ? false : calm,
        snapToScene: !isLiveUnpaused && !transitionBetween,
        storyboardProgress: useStoryboard ? nativeStoryboardProgress! : undefined,
        transitionBetween,
      });
      const nc = nativeRenderer?.getCanvas() ?? null;
      const outW = nc?.width ?? Math.round(capW * dpr);
      const outH = nc?.height ?? Math.round(capH * dpr);
      // Restore canvas size & playhead frame without mutating `tick`!
      if (nativeRenderer?.isReady() && (capW !== slot.width || capH !== slot.height || hasExplicitTime)) {
        nativeSnapNextFrame = !playing || calm;
        paintSurface(slot);
      }
      if (!dataUrl || !nc) return null;
      return {
        dataUrl,
        width: outW,
        height: outH,
        format: 'png' as const,
      };
    }
    const targetCanvas = slot?.canvas ?? fallbackCanvas;
    if (
      fallbackInFlight ||
      !compiled ||
      !slot?.painter ||
      !slot?.show ||
      !targetCanvas ||
      targetCanvas.style?.display === 'none' ||
      targetCanvas.width === 0 ||
      targetCanvas.height === 0
    ) {
      return null;
    }
    try {
      paintSurface(slot);
      return {
        dataUrl: targetCanvas.toDataURL('image/png'),
        width: targetCanvas.width,
        height: targetCanvas.height,
        format: 'png' as const,
      };
    } catch {
      return null;
    }
  };

  return {
    send,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    captureFrame,
    dispose,
    authoring,
    interaction,
  };
}
