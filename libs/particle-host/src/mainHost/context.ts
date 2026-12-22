import {
  createStageGeometryChannel,
  type NodeRect,
  type StageGeometryChannel,
} from '@dotwork/stage-protocol';
import type {
  CompiledBook,
  PainterBackplate,
  ShowHandle,
} from '@dotwork/particle-shapes';
import {
  DEFAULT_STYLE_KNOBS,
  type AuthoringHost,
  type BookDocument,
  type Box,
  type InspectorControlValue,
  type LayerNode,
  type RenderedEntity,
  type RendererCommand,
  type RendererFact,
  type RenderStyle,
  type RollMode,
  type SurfaceId,
  type SurfaceSpawnSource,
  type VariantComboItem,
} from '../protocol.ts';
import {
  DEFAULT_PARTICLE_TRANSITION,
  cloneParticleTransition,
  type ParticleTransitionConfig,
} from '../inspector.ts';
import type { PaintingResolver } from '../rectMeasure.ts';
import {
  createParticleBehaviorBridge,
  type BridgeBehaviorInput,
  type BridgeBehaviorRunner,
  type ParticleBehaviorBridge,
} from '../behaviorBridge.ts';
import type { DriverBindingMap } from '../affordances.ts';
import type { BrushworkNativeGap } from '../brushworkWasm.ts';
import type { PortableBrushworkRenderer } from '../portableStageHost.ts';
import {
  extractEntitiesForScene,
  type ParticleEphemeralCandidate,
  type ParticleSavedVariant,
  type ParticleSurfaceSlot,
  type StyleDelta,
} from '../hostHelpers.ts';
import {
  computeRoleRemapPairsFromBook,
  createBackplateDecoder,
  createCompiledFramePreviewManager,
  type PreviewHoldPatch,
} from '../mainHostBackplates.ts';
import {
  buildVariantCombosForSlot,
  composeEffectiveBookLook as composeEffectiveBookLookPure,
  composeNativeLookForSlot as composeNativeLookForSlotPure,
  composeStyleForSlot as composeStyleForSlotPure,
  sceneKeyForBook,
} from '../mainHostLookAndTransitions.ts';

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

export const MAX_NATIVE_MULTI_BOARDS = 6;

export type NativeTransitionWindow = {
  from: number;
  to: number;
  durationSecs: number;
  sampling: boolean;
};

export type NativeTransitionPreview = {
  from: number;
  to: number;
  startMs: number;
  durationSecs: number;
  raf: number | null;
};

export interface MainHostState {
  readonly fallbackCanvas: HTMLCanvasElement;
  readonly options: MainStageHostOptions;
  readonly resolvePainting: PaintingResolver;
  readonly useGpuCard: boolean;
  readonly listeners: Set<(fact: RendererFact) => void>;
  readonly decodeBackplateUrl: ReturnType<typeof createBackplateDecoder>;
  readonly nativeRenderers: Map<SurfaceId, PortableBrushworkRenderer>;
  readonly boardContainers: Map<SurfaceId, HTMLElement>;
  readonly slotSnapNextFrame: Set<SurfaceId>;
  readonly transitionBySceneKey: Map<string, ParticleTransitionConfig>;
  readonly behaviorBridge: ParticleBehaviorBridge;
  readonly lockedControls: Set<string>;
  readonly previewStyleControls: Map<string, InspectorControlValue>;
  readonly surfaces: Map<SurfaceId, ParticleSurfaceSlot>;
  readonly pendingElements: Map<SurfaceId, HTMLCanvasElement>;
  readonly previewHoldTransforms: Map<string, PreviewHoldPatch>;
  readonly previewBackplateSizes: Map<string, number>;
  readonly compiledFramePreviews: ReturnType<typeof createCompiledFramePreviewManager>;
  readonly roleOverrides: Map<string, string>;
  readonly previewRoleOverrides: Map<string, string>;
  readonly geometry: StageGeometryChannel;

  stageWidth: number;
  stageHeight: number;
  dpr: number;
  book: BookDocument | null;
  compiled: CompiledBook | null;
  gpuBackplates: PainterBackplate[];
  playing: boolean;
  viewportMode: 'design' | 'preview';
  viewportZoom: number;
  calm: boolean;
  driverValues: Record<string, number>;
  runtimeDrivers: DriverBindingMap;
  driverLookOverrides: Record<string, number>;
  hostLookOverrides: Record<string, unknown> | null;
  cueLookOverrides: Record<string, unknown> | null;
  highlightIds: string[] | null;
  highlightMode: 'dim' | 'isolate';
  activeEngineMode: 'rust-wasm-gpu' | 'js-fallback';
  latestNativeGaps: BrushworkNativeGap[];
  gpuPermanentlyUnavailable: boolean;
  nativeTransientBlocked: boolean;
  nativeStoryboardProgress: number | null;
  tick: number;
  playbackSpeed: number;
  storyboardActive: boolean;
  storyboardScrubTick: number;
  storyboardTotalTicks: number;
  storyboardBookRef: CompiledBook | null;
  storyboardAmbientShow: ShowHandle | null;
  storyboardAmbientPage: number;
  storyboardAmbientTick: number;
  compileSeq: number;
  lastCompileSig: string;
  disposed: boolean;
  rafHandle: number | null;
  lastFrameMs: number;
  lastFrameDtSecs: number;
  fpsAvg: number;
  statsCounter: number;
  surfaceCounter: number;
  rollSeq: number;
  sweepSeq: number;
  variantSeq: number;
  rollMode: RollMode;
  defaultTransition: ParticleTransitionConfig;
  canonicalStyle: RenderStyle;
  savedVariants: ParticleSavedVariant[];
  comboOverrides: Record<string, StyleDelta>;
  candidates: ParticleEphemeralCandidate[];
  previewCandidateId: string | null;
  ephemeralPreviewBaseline: RenderStyle | null;
  activeSurfaceId: SurfaceId;
  userEditedTransition: boolean;
  fallbackInFlight: Promise<boolean> | null;
  fallbackQueue: Array<() => void>;
  nativeTransitionWindow: NativeTransitionWindow | null;
  nativeTransitionPreview: NativeTransitionPreview | null;
  transparentGround: boolean;
  geomRevision: number;
  cachedLiveSceneMeta: {
    book: BookDocument | null;
    sceneIndex: number;
    entities: RenderedEntity[];
  };
  lastLiveFrameOut: {
    sceneIndex: number;
    width: number;
    height: number;
    x?: ArrayLike<number>;
    y?: ArrayLike<number>;
  } | null;
  unsubPortableConfig: () => void;

  emit(fact: RendererFact): void;
  markSlotSnap(slotId: SurfaceId | null | undefined): void;
  markAllSlotsSnap(): void;
  sceneKeyFor(idx: number, sourceBook?: BookDocument | null): string;
  resolveTransitionForScene(idx: number): ParticleTransitionConfig;
  composeStyleForSlot(slot: ParticleSurfaceSlot): RenderStyle;
  buildVariantCombos(slot: ParticleSurfaceSlot): VariantComboItem[];
  paintingNamed(name: string): unknown;
  getActiveSurface(): ParticleSurfaceSlot | null;
  getSlotNativeRenderer(slotId: SurfaceId | null | undefined): PortableBrushworkRenderer | null;
  getActiveNativeRenderer(): PortableBrushworkRenderer | null;
  hasAnyReadyNativeRenderer(): boolean;
  composeEffectiveBookLook(): unknown;
  setJsCanvasVisible(visible: boolean, onlySlot?: ParticleSurfaceSlot | null): void;
  composeNativeLookForSlot(slot?: ParticleSurfaceSlot | null): Record<string, unknown> | null;
  syncSurfacePixelRendering(): void;
  restoreBaselineHoldFrames(): void;
  clearLivePreviewState(): void;
  applyPreviewHoldTransformsToCompiled(slot: ParticleSurfaceSlot): boolean;
  commitLiveRectsToGeometry(
    liveRects: Record<string, Box>,
    entities: readonly RenderedEntity[],
    liveOnly: boolean,
  ): void;
  computeRoleRemapPairs(): Array<[[number, number, number], [number, number, number]]>;
  getCachedSceneEntities(b: BookDocument, sceneIndex: number): RenderedEntity[];
  nextCanvasPosition(width: number, height: number): { x: number; y: number };
}

/** Late-bound cross-controller operations shared across mainHost submodules. */
export interface MainHostOps {
  // Native backend
  teardownSlotNativeRenderer(slotId: SurfaceId): void;
  teardownNativeRenderer(): void;
  replayLivePreviewsToNative(
    renderer: PortableBrushworkRenderer | null,
    targetBook: BookDocument,
    sceneIdx: number,
  ): void;
  syncNativeLookAndHighlightForSlot(slot: ParticleSurfaceSlot | null): boolean;
  syncNativeLookAndHighlight(): void;
  stopNativeTransitionPreview(): void;
  resolveNativeTransitionBetween(
    timeSecs: number,
  ): { from: number; to: number; progress: number } | undefined;
  areAllSlotTransitionsNativeCompatible(): boolean;
  tryRecoverNativeBackend(): boolean;
  syncNativeTransitionConfigs(opts?: { onlySlotId?: SurfaceId; onlySceneIndex?: number }): void;
  fallBackToJs(
    permanent?: boolean,
    afterFallback?: () => void,
    markTransientBlocked?: boolean,
  ): void;
  emitFreshActiveRects(slot: ParticleSurfaceSlot): void;
  canUseNativeForBook(targetBook: BookDocument | null, slotCount?: number): boolean;
  ensureNativeRendererForSlot(slot: ParticleSurfaceSlot, targetBook: BookDocument): boolean;
  syncNativeBackend(targetBook: BookDocument | null, targetSceneIndex: number): boolean;

  // Painting, loop, storyboard & state emission
  commitSlotStyleEdit(
    slot: ParticleSurfaceSlot,
    beforeStyle: RenderStyle,
    afterStyle: RenderStyle,
  ): void;
  applyStyleToSurface(slot: ParticleSurfaceSlot): void;
  syncDriverEvaluations(applyTimeScrub: boolean): void;
  applyHighlightToSurface(slot: ParticleSurfaceSlot): void;
  resizeSurfaceBacking(slot: ParticleSurfaceSlot): void;
  detachSurfacePainter(slot: ParticleSurfaceSlot): void;
  syncRoleRemapsToSurfaces(): boolean;
  mountCompiledOntoSurface(slot: ParticleSurfaceSlot): void;
  flushDurableLiveRects(): void;
  paintSurface(slot: ParticleSurfaceSlot): number;
  paintAllSurfaces(): number;
  stopLoop(): void;
  disposeStoryboardAmbientShow(): void;
  exitStoryboardMode(resumeLoop?: boolean): void;
  isStoryboardMidTransition(): boolean;
  scrubStoryboardProgress(progress: number): void;
  scheduleFrame(): void;
  buildSurfaceLayers(slot: ParticleSurfaceSlot): LayerNode[];
  emitBoard(): void;
  emitActiveState(): void;
  clearAllActiveBoardPreviews(restoreBaseline?: boolean): void;
  switchActiveSurface(nextId: SurfaceId, restoreBaseline?: boolean): void;
  clearPreview(restoreBaseline?: boolean): void;

  // Compile & transitions
  createSurfaceSlot(opts: {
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
  }): ParticleSurfaceSlot;
  compileAndSwap(
    nextBook: BookDocument,
    nextScene: number,
    nextStyle?: RenderStyle,
    preserveLivePreview?: boolean,
    forceJsCompile?: boolean,
  ): Promise<boolean>;
  playTransitionBetween(
    slot: ParticleSurfaceSlot,
    fromIdx: number,
    toIdx: number,
    cfg: ParticleTransitionConfig,
  ): void;
  replayTransitionOnSlot(slot: ParticleSurfaceSlot): void;
  previewEntityTransitionOnSlot(
    slot: ParticleSurfaceSlot,
    targetEntityId: string | null | undefined,
    phase: 'enter' | 'exit',
  ): void;
  applyTransitionControl(
    controlId: string,
    value: InspectorControlValue,
    targetEntityId?: string | null,
  ): boolean;
  buildMannerForSlot(
    baseSceneIndex: number,
    targetSceneIndex: number,
    mannerName?: string,
    durationSecs?: number,
  ): Record<string, unknown>;
  applyStatePatchOnSlot(
    slot: ParticleSurfaceSlot,
    statePatch: Record<string, unknown>,
    mannerName?: string,
    durationSecs?: number,
  ): void;
  goToSceneOnSlot(
    slot: ParticleSurfaceSlot,
    targetIdx: number,
    durationSecs?: number,
    variantIdOverride?: string | null,
    mannerName?: string,
    variantIdsOverride?: string[],
  ): void;

  // Authoring & commands
  spawnSurfaceInternal(requestedId: SurfaceId | undefined, source?: SurfaceSpawnSource): void;
  getAuthoring(): AuthoringHost;
  send(cmd: RendererCommand): void;
  dispose(): void;
}

export function createMainHostState(
  fallbackCanvas: HTMLCanvasElement,
  options: MainStageHostOptions,
): MainHostState {
  const { resolvePainting = () => null, useGpuCard = true } = options;
  const listeners = new Set<(fact: RendererFact) => void>();
  const emit = (fact: RendererFact) => {
    for (const listener of [...listeners]) listener(fact);
  };

  const geometry = createStageGeometryChannel({
    targetId: 'dotwork/brushwork',
    space: 'normalized',
    emit: () => {
      // `mainHost` emits durable `rectsUpdated` on compile/pause/seek; this channel powers
      // 60fps out-of-band `observeSelection` & hit-testing directly on `createMainStageHost`.
    },
  });

  const state: MainHostState = {
    fallbackCanvas,
    options,
    resolvePainting,
    useGpuCard,
    listeners,
    decodeBackplateUrl: createBackplateDecoder(48),
    nativeRenderers: new Map<SurfaceId, PortableBrushworkRenderer>(),
    boardContainers: new Map<SurfaceId, HTMLElement>(),
    slotSnapNextFrame: new Set<SurfaceId>(),
    transitionBySceneKey: new Map<string, ParticleTransitionConfig>(),
    behaviorBridge: createParticleBehaviorBridge(),
    lockedControls: new Set<string>(),
    previewStyleControls: new Map<string, InspectorControlValue>(),
    surfaces: new Map<SurfaceId, ParticleSurfaceSlot>(),
    pendingElements: new Map<SurfaceId, HTMLCanvasElement>(),
    previewHoldTransforms: new Map<string, PreviewHoldPatch>(),
    previewBackplateSizes: new Map<string, number>(),
    compiledFramePreviews: createCompiledFramePreviewManager(),
    roleOverrides: new Map<string, string>(),
    previewRoleOverrides: new Map<string, string>(),
    geometry,

    stageWidth: 1280,
    stageHeight: 800,
    dpr: 1,
    book: null,
    compiled: null,
    gpuBackplates: [],
    playing: true,
    viewportMode: 'design',
    viewportZoom: 1,
    calm: false,
    driverValues: { scroll: 0 },
    runtimeDrivers: {},
    driverLookOverrides: {},
    hostLookOverrides: null,
    cueLookOverrides: null,
    highlightIds: null,
    highlightMode: 'dim',
    activeEngineMode: 'js-fallback',
    latestNativeGaps: [],
    gpuPermanentlyUnavailable: false,
    nativeTransientBlocked: false,
    nativeStoryboardProgress: null,
    tick: 0,
    playbackSpeed: 1,
    storyboardActive: false,
    storyboardScrubTick: 0,
    storyboardTotalTicks: 0,
    storyboardBookRef: null,
    storyboardAmbientShow: null,
    storyboardAmbientPage: -1,
    storyboardAmbientTick: 0,
    compileSeq: 0,
    lastCompileSig: '',
    disposed: false,
    rafHandle: null,
    lastFrameMs: 0,
    lastFrameDtSecs: 1 / 60,
    fpsAvg: 60,
    statsCounter: 0,
    surfaceCounter: 1,
    rollSeq: 1,
    sweepSeq: 1,
    variantSeq: 1,
    rollMode: 'explore15',
    defaultTransition: cloneParticleTransition(DEFAULT_PARTICLE_TRANSITION),
    canonicalStyle: { look: 'brushed', knobs: { ...DEFAULT_STYLE_KNOBS } },
    savedVariants: [],
    comboOverrides: {},
    candidates: [],
    previewCandidateId: null,
    ephemeralPreviewBaseline: null,
    activeSurfaceId: '',
    userEditedTransition: false,
    fallbackInFlight: null,
    fallbackQueue: [],
    nativeTransitionWindow: null,
    nativeTransitionPreview: null,
    transparentGround: Boolean(options?.transparent),
    geomRevision: 0,
    cachedLiveSceneMeta: { book: null, sceneIndex: -1, entities: [] },
    lastLiveFrameOut: null,
    unsubPortableConfig: () => {},

    emit,

    markSlotSnap(slotId) {
      if (slotId) state.slotSnapNextFrame.add(slotId);
    },

    markAllSlotsSnap() {
      for (const id of state.surfaces.keys()) state.slotSnapNextFrame.add(id);
    },

    sceneKeyFor(idx, sourceBook = state.book) {
      return sceneKeyForBook(idx, sourceBook);
    },

    resolveTransitionForScene(idx) {
      return state.transitionBySceneKey.get(state.sceneKeyFor(idx)) ?? state.defaultTransition;
    },

    composeStyleForSlot(slot) {
      return composeStyleForSlotPure(
        state.canonicalStyle,
        state.savedVariants,
        state.comboOverrides,
        slot,
      );
    },

    buildVariantCombos(slot) {
      return buildVariantCombosForSlot(state.savedVariants, state.comboOverrides, slot);
    },

    paintingNamed(name) {
      const inline = (state.book as { paintings?: Record<string, unknown> } | null)?.paintings?.[name];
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
    },

    getActiveSurface() {
      return state.surfaces.get(state.activeSurfaceId) ?? state.surfaces.values().next().value ?? null;
    },

    getSlotNativeRenderer(slotId) {
      if (!slotId) return null;
      return state.nativeRenderers.get(slotId) ?? null;
    },

    getActiveNativeRenderer() {
      const slot = state.getActiveSurface();
      return slot ? state.getSlotNativeRenderer(slot.id) : null;
    },

    hasAnyReadyNativeRenderer() {
      for (const r of state.nativeRenderers.values()) {
        if (r.isReady()) return true;
      }
      return false;
    },

    composeEffectiveBookLook() {
      return composeEffectiveBookLookPure(
        state.book,
        state.hostLookOverrides,
        state.cueLookOverrides,
        state.driverLookOverrides,
      );
    },

    setJsCanvasVisible(visible, onlySlot) {
      const display = visible ? 'block' : 'none';
      if (!onlySlot) {
        if (fallbackCanvas?.style) {
          fallbackCanvas.style.display = display;
        }
        for (const s of state.surfaces.values()) {
          if (s.canvas && s.canvas !== fallbackCanvas && s.canvas.style) {
            s.canvas.style.display = display;
          }
        }
        return;
      }
      if (onlySlot.canvas && onlySlot.canvas.style) {
        onlySlot.canvas.style.display = display;
      }
      if (onlySlot.id === state.activeSurfaceId && fallbackCanvas?.style) {
        fallbackCanvas.style.display = display;
      }
    },

    composeNativeLookForSlot(slot) {
      return composeNativeLookForSlotPure({
        book: state.book,
        slot,
        isActiveSlot: Boolean(slot && slot.id === state.activeSurfaceId),
        hostLookOverrides: state.hostLookOverrides,
        cueLookOverrides: state.cueLookOverrides,
        driverLookOverrides: state.driverLookOverrides,
        hasPreviewStyleControls: state.previewStyleControls.size > 0,
        ephemeralPreviewBaseline: state.ephemeralPreviewBaseline,
      });
    },

    syncSurfacePixelRendering() {
      const rendering = state.viewportMode === 'design' && state.viewportZoom >= 1.5 ? 'pixelated' : '';
      for (const s of state.surfaces.values()) {
        if (s.canvas) s.canvas.style.imageRendering = rendering;
        const nativeCanvas = state.getSlotNativeRenderer(s.id)?.getCanvas();
        if (nativeCanvas) nativeCanvas.style.imageRendering = rendering;
      }
    },

    restoreBaselineHoldFrames() {
      state.compiledFramePreviews.restoreBaseline(state.compiled);
    },

    clearLivePreviewState() {
      state.restoreBaselineHoldFrames();
      state.previewStyleControls.clear();
      if (state.ephemeralPreviewBaseline !== null) {
        state.ephemeralPreviewBaseline = null;
        state.previewCandidateId = null;
        for (const s of state.surfaces.values()) {
          s.style = state.composeStyleForSlot(s);
        }
      }
      state.previewRoleOverrides.clear();
      state.previewHoldTransforms.clear();
      state.previewBackplateSizes.clear();
      state.compiledFramePreviews.clearBaselines();
    },

    applyPreviewHoldTransformsToCompiled(slot) {
      return state.compiledFramePreviews.applyTransforms(
        state.book,
        state.compiled,
        slot.sceneIndex,
        state.previewHoldTransforms,
      );
    },

    commitLiveRectsToGeometry(liveRects, entities, liveOnly) {
      const nodes: NodeRect[] = [];
      let z = 0;
      const seen = new Set<string>();
      for (const ent of entities) {
        const box = liveRects[ent.id] ?? ent.normRect;
        if (!box) continue;
        seen.add(ent.id);
        const isAmbient = Boolean(
          ent.isBackdrop || (typeof ent.depth === 'number' && ent.depth >= 0.85),
        );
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
        revision: ++state.geomRevision,
        epoch: geometry.getEpoch(),
        nodes,
        liveOnly,
      });
    },

    computeRoleRemapPairs() {
      return computeRoleRemapPairsFromBook(
        state.book,
        state.roleOverrides,
        state.previewRoleOverrides,
      );
    },

    getCachedSceneEntities(b, sceneIndex) {
      if (state.cachedLiveSceneMeta.book === b && state.cachedLiveSceneMeta.sceneIndex === sceneIndex) {
        return state.cachedLiveSceneMeta.entities;
      }
      const { entities } = extractEntitiesForScene(b, sceneIndex, resolvePainting);
      state.cachedLiveSceneMeta = { book: b, sceneIndex, entities };
      return entities;
    },

    nextCanvasPosition(width, height) {
      if (state.surfaces.size === 0) {
        return {
          x: Math.round((state.stageWidth - width) / 2),
          y: Math.round((state.stageHeight - height) / 2) - 10,
        };
      }
      let maxRight = -Infinity;
      let refY = Math.round((state.stageHeight - height) / 2) - 10;
      for (const s of state.surfaces.values()) {
        const right = s.x + s.width;
        if (right > maxRight) {
          maxRight = right;
          refY = s.y;
        }
      }
      return { x: Math.round(maxRight + 32), y: Math.round(refY) };
    },
  };

  return state;
}
