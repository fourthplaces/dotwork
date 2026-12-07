// Multi-canvas Render Board Host implementing StageHost + AuthoringHost.
// Owns Map<canvasId, BoardCanvasSlot> sharing ONE Shared WebGL2 Context Pool and ONE RAF loop,
// with board-shared SavedVariantSpec[] takes, editable transition duration/curve,
// and full PersistedBoardSnapshot hydration/emission.

import type {
  AuthoringHost,
  BoardCanvasItem,
  BundleDestination,
  InspectorControlValue,
  PersistedBoardSnapshot,
  PlaybackSnapshot,
  RendererCommand,
  RendererFact,
  RollMode,
  SavedVariantSpec,
  StageHost,
  SurfaceId,
  SurfaceSpawnSource,
  VariantComboItem,
} from '@dotwork/stage-protocol';
import initStudio, {
  seedToVec4,
  upgradeLegacyModuleJson,
  upgradeProjectJson,
} from '../wasm/pkg-studio/runtime_wasm.js';

export { upgradeLegacyModuleJson, upgradeProjectJson };
import type { CanvasEngine, CompiledShaderBundle, ModuleManifest, RenderPlan } from './runtime/types.js';
import { resolveBlendedPass } from './runtime/utils.js';
import { createWgslCanvasEngine } from './runtime/wgsl-engine.js';
import { createRisoCanvasEngine } from './runtime/riso-engine.js';
import { createPopCanvasEngine } from './runtime/pop-engine.js';
import { createPosterCanvasEngine } from './runtime/poster-engine.js';
import { loadStarterRenderModule, type LoadedRenderModule } from './modules.js';
import { translateRenderControlChange } from './inspector.js';
import { RenderWasmSession, type EvalClockInput } from './wasmSession.js';

let wasmInitPromise: Promise<unknown> | null = null;

export function ensureStudioWasmReady(): Promise<unknown> {
  if (!wasmInitPromise) {
    const wasmUrl = new URL('../wasm/pkg-studio/runtime_wasm_bg.wasm', import.meta.url);
    wasmInitPromise = initStudio({ module_or_path: wasmUrl });
  }
  return wasmInitPromise;
}

async function createGpuEngineForModule(
  canvas: HTMLCanvasElement,
  manifest: ModuleManifest,
  compiledShader: CompiledShaderBundle | null,
  onTrigger: (inputId: string) => void,
  useSharedContext: boolean,
  transparent = false,
): Promise<CanvasEngine> {
  if (manifest.targets?.some((t) => t.backend === 'plugin' && t.runtime === 'poster-canvas/v1')) {
    return createPosterCanvasEngine(canvas, onTrigger);
  }
  const glsl = compiledShader?.targets?.glsl_es300;
  if (glsl) {
    return createWgslCanvasEngine(canvas, glsl, { useSharedContext, transparent });
  }
  if (manifest.stages?.includes('separation')) {
    return createRisoCanvasEngine(canvas, seedToVec4);
  }
  return createPopCanvasEngine(canvas, seedToVec4, onTrigger);
}

function loadImageFromDataUrl(dataUrl: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Failed to decode uploaded image'));
    img.src = dataUrl;
  });
}

interface BoardCanvasSlot {
  id: string;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  session: RenderWasmSession;
  lastPlan: RenderPlan | null;
  canvas: HTMLCanvasElement | null;
  engine: CanvasEngine | null;
  tapCleanup: (() => void) | null;
  attachSeq: number;
  activeVariantIds: string[];
  basePresetId: string | null;
  baseParams: Record<string, unknown>;
}

function canonicalComboKey(ids: string[]): string {
  return [...new Set(ids)].sort().join('+');
}

function diffParamRecord(
  base: Record<string, unknown>,
  next: Record<string, unknown>,
): Record<string, unknown> {
  const delta: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(next)) {
    if (JSON.stringify(base[k]) !== JSON.stringify(v)) {
      delta[k] = v;
    }
  }
  return delta;
}

export interface RenderBoardHostOptions {
  moduleId: string;
  /** Optional persisted board snapshot to hydrate canvases, takes, and transition settings. */
  initialSnapshot?: PersistedBoardSnapshot | null;
  /** Optional single fallback canvas (used when mounted outside a multi-canvas board). */
  fallbackCanvas?: HTMLCanvasElement | null;
  /** Optional WASM initializer override (used by headless/Node tests). */
  ensureWasm?: () => Promise<unknown>;
  /** Optional module loader override (used by headless/Node tests). */
  loadModule?: (moduleId: string) => Promise<LoadedRenderModule>;
  /** Force shared WebGL2 offscreen context pooling (default when mounted as a child inside HTML). */
  useSharedContext?: boolean;
  /** Enable alpha-premultiplied transparent canvas output for layered compositing. */
  transparent?: boolean;
}

export function createRenderBoardHost(options: RenderBoardHostOptions): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const emit = (fact: RendererFact) => {
    for (const l of listeners) l(fact);
  };

  let disposed = false;
  let stageWidth = 960;
  let stageHeight = 640;
  let dpr = 1;
  let playing = true;
  let calm = false;
  let ambientSecs = 0;
  let cueSecs = 0;
  let transitionSecs = 0;
  let lastFrameMs = 0;
  let fpsAvg = 60;
  let statsCounter = 0;
  let rafHandle: number | null = null;
  let loadSeq = 0;
  let canvasCounter = 1;

  let variantSeq = 1;
  let sharedVariants: SavedVariantSpec[] = [];
  let comboOverrides: Record<string, Record<string, unknown>> = {};
  let rollMode: RollMode = 'explore15';
  let transitionDurationSecs = 0.55;
  let transitionCurve = 'spring(0)';
  const transitionByStateId = new Map<string, { durationSecs: number; curve: string }>();

  function resolveTransitionForState(stateId: string | null | undefined): {
    durationSecs: number;
    curve: string;
    scoped: boolean;
  } {
    if (stateId && transitionByStateId.has(stateId)) {
      const ov = transitionByStateId.get(stateId)!;
      return { durationSecs: ov.durationSecs, curve: ov.curve, scoped: true };
    }
    return { durationSecs: transitionDurationSecs, curve: transitionCurve, scoped: false };
  }

  function hasActiveTransition(): boolean {
    for (const s of slots.values()) {
      if (s.lastPlan?.transition || s.lastPlan?.schedule?.schedule === 'animate') return true;
    }
    return false;
  }

  let loaded: LoadedRenderModule | null = null;
  let activeModuleId = options.moduleId;
  let activeCanvasId = '';
  const slots = new Map<string, BoardCanvasSlot>();
  const pendingElements = new Map<string, HTMLCanvasElement>();

  function makeClock(): EvalClockInput {
    return {
      transition_secs: Math.max(0, transitionSecs),
      cue_clock: {
        mode: playing && !calm ? 'free_running' : 'paused',
        secs: Math.max(0, cueSecs),
      },
      ambient_secs: Math.max(0, ambientSecs),
      since_last_input_secs: 0,
      calm,
    };
  }

  function getActiveSlot(): BoardCanvasSlot | null {
    return slots.get(activeCanvasId) ?? slots.values().next().value ?? null;
  }

  function drawSlot(slot: BoardCanvasSlot): RenderPlan | null {
    if (disposed) return null;
    const rw = Math.max(64, Math.round(slot.width * dpr));
    const rh = Math.max(64, Math.round(slot.height * dpr));
    const plan = slot.session.evaluate(rw, rh, dpr, makeClock());
    slot.lastPlan = plan;
    const pass = resolveBlendedPass(plan);
    if (slot.canvas && slot.engine && plan && pass) {
      if (slot.canvas.width !== rw || slot.canvas.height !== rh) {
        slot.canvas.width = rw;
        slot.canvas.height = rh;
      }
      slot.engine.render({
        plan,
        pass,
        width: rw,
        height: rh,
        source: slot.session.sourceEl,
        mask: slot.session.maskEl,
        text: slot.session.slotTexts.headline ?? slot.session.slotTexts.text ?? '',
      });
    }
    return plan;
  }

  function drawAllSlots(): RenderPlan | null {
    let activePlan: RenderPlan | null = null;
    for (const slot of slots.values()) {
      const plan = drawSlot(slot);
      if (slot.id === activeCanvasId) activePlan = plan;
    }
    return activePlan;
  }

  function emitBoard() {
    const canvases: BoardCanvasItem[] = [...slots.values()].map((s) => ({
      id: s.id,
      title: s.title,
      presetLabel: s.session.getPresetLabel(),
      variantId: s.session.getActiveVariantId(),
      x: Math.round(s.x),
      y: Math.round(s.y),
      width: Math.round(s.width),
      height: Math.round(s.height),
      layers: s.session.buildCanvasLayers(s.lastPlan),
    }));
    emit({ kind: 'boardSynced', canvases, activeCanvasId });
  }

  function getPresetDefaults(presetId: string | null): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    if (!loaded) return out;
    for (const p of loaded.manifest.params) {
      if (!p.hidden && p.default !== undefined) {
        out[p.id] = p.default;
      }
    }
    const presetVals = presetId ? loaded.manifest.presets?.[presetId]?.values : null;
    if (presetVals && typeof presetVals === 'object') {
      for (const [k, v] of Object.entries(presetVals)) {
        out[k] = v;
      }
    }
    return out;
  }

  function composeParamsForSlot(slot: BoardCanvasSlot): Record<string, unknown> {
    const presetDefaults = getPresetDefaults(slot.basePresetId);
    const composed: Record<string, unknown> = { ...presetDefaults, ...slot.baseParams };
    const activeSet = new Set(slot.activeVariantIds);
    // 1. Layer each checked variant's sparse delta in declaration order
    for (const v of sharedVariants) {
      if (!activeSet.has(v.id)) continue;
      const vDelta =
        v.delta && Object.keys(v.delta).length > 0
          ? v.delta
          : diffParamRecord(getPresetDefaults(v.presetId ?? slot.basePresetId), v.params);
      Object.assign(composed, vDelta);
    }
    // 2. Layer matching multi-variant combo overrides ordered by specificity (2-way, 3-way, ...)
    const matchingCombos = Object.entries(comboOverrides)
      .map(([key, ov]) => ({ key, ids: key.split('+').filter(Boolean), ov }))
      .filter((entry) => entry.ids.length >= 2 && entry.ids.every((id) => activeSet.has(id)))
      .sort((a, b) => a.ids.length - b.ids.length || a.key.localeCompare(b.key));
    for (const combo of matchingCombos) {
      Object.assign(composed, combo.ov);
    }
    return composed;
  }

  function applyComposedVariantsToSlot(slot: BoardCanvasSlot) {
    if (slot.activeVariantIds.length === 0) {
      slot.session.applyComposedParams(slot.basePresetId, slot.baseParams);
      slot.title = slot.session.getPresetLabel();
      return;
    }
    const composed = composeParamsForSlot(slot);
    slot.session.applyComposedParams(slot.basePresetId, composed);
    slot.title = slot.activeVariantIds
      .map((vid) => sharedVariants.find((v) => v.id === vid)?.label ?? vid)
      .join(' + ');
  }

  function buildVariantCombos(slot: BoardCanvasSlot): VariantComboItem[] {
    const labelById = new Map(sharedVariants.map((v) => [v.id, v.label]));
    const activeComboKey =
      slot.activeVariantIds.length >= 2 ? canonicalComboKey(slot.activeVariantIds) : '';
    const out: VariantComboItem[] = [];
    for (const [id, ov] of Object.entries(comboOverrides)) {
      const ids = id.split('+').filter((vid) => labelById.has(vid));
      const overrideCount = Object.keys(ov).length;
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

  function emitBoardSnapshot() {
    if (!loaded || slots.size === 0 || disposed) return;
    const snapshot: PersistedBoardSnapshot = {
      engineId: 'render',
      moduleId: loaded.spec.moduleId,
      variantSeq,
      variants: sharedVariants.map((v) => ({
        id: v.id,
        label: v.label,
        params: { ...v.params },
        ...(v.delta && Object.keys(v.delta).length > 0 ? { delta: { ...v.delta } } : {}),
        ...(v.layerStates && Object.keys(v.layerStates).length > 0
          ? { layerStates: { ...v.layerStates } }
          : {}),
        presetId: v.presetId,
      })),
      ...(Object.keys(comboOverrides).length > 0
        ? {
            comboOverrides: Object.fromEntries(
              Object.entries(comboOverrides).map(([k, v]) => [k, { ...v }]),
            ),
          }
        : {}),
      transitionDurationSecs,
      transitionCurve,
      ...(transitionByStateId.size > 0
        ? { transitionByStateId: Object.fromEntries(transitionByStateId.entries()) }
        : {}),
      activeSurfaceId: activeCanvasId,
      surfaces: [...slots.values()].map((s) => ({
        ...s.session.toPersistedSlot({
          id: s.id,
          title: s.title,
          x: s.x,
          y: s.y,
          width: s.width,
          height: s.height,
        }),
        ...(s.activeVariantIds.length > 0 ? { activeVariantIds: [...s.activeVariantIds] } : {}),
      })),
    };
    emit({ kind: 'boardStateSnapshotted', snapshot });
  }

  function emitActiveState(plan?: RenderPlan | null) {
    const slot = getActiveSlot();
    if (!slot) return;
    const activePlan = plan ?? drawSlot(slot);
    const activeStateId = slot.session.getActiveVariantId();
    const resolvedTr = resolveTransitionForState(activeStateId);
    const snap = slot.session.buildSnapshots(activePlan, calm, {
      surfaceId: slot.id,
      rollMode,
      transitionDurationSecs: resolvedTr.durationSecs,
      transitionCurve: resolvedTr.curve,
      transitionScopeMode: resolvedTr.scoped ? 'state' : 'all',
    });
    if (!snap) return;
    const activeSet = new Set(slot.activeVariantIds);
    const previewing = Boolean(snap.playtest.previewCandidateId);
    const enrichedVariants = (snap.playtest.variants ?? []).map((v) =>
      v.lifecycle === 'saved'
        ? {
            ...v,
            kind: 'flag' as const,
            active: !previewing && activeSet.has(v.id),
          }
        : v,
    );
    const variantCombos = buildVariantCombos(slot);
    const nextPlaytest = {
      ...snap.playtest,
      variants: enrichedVariants,
      variantCombos,
    };
    const nextAuthoring = {
      ...snap.authoring,
      variants: enrichedVariants,
      variantCombos,
    };
    const playback: PlaybackSnapshot = {
      calm,
      drivers: nextPlaytest.drivers,
      cues: nextPlaytest.cues,
      supportsResetSim: true,
    };
    emit({ kind: 'inspectorUpdated', sections: snap.sections });
    emit({ kind: 'playbackSynced', playback });
    emit({ kind: 'authoringSynced', authoring: nextAuthoring });
    emit({ kind: 'layersSynced', surfaceId: slot.id, layers: nextAuthoring.layers });
    emit({ kind: 'playtestSynced', playtest: nextPlaytest });
    emit({
      kind: 'historySynced',
      canUndo: slot.session.canUndo,
      canRedo: slot.session.canRedo,
    });
  }

  function syncVariantsAcrossBoard(
    activeSlotId: string | null,
    activateVariantId?: string | null,
    recordUndoOnActive = false,
  ) {
    for (const slot of slots.values()) {
      const isActive = slot.id === activeSlotId;
      slot.session.syncCustomVariants(sharedVariants, {
        activateVariantId: isActive ? activateVariantId : undefined,
        recordUndo: isActive && recordUndoOnActive,
      });
    }
  }

  function commitInPlaceIfSavedVariant(slot: BoardCanvasSlot, variantIdBefore: string | null) {
    if (slot.activeVariantIds.length >= 2) return;
    const targetId =
      slot.activeVariantIds.length === 1 ? slot.activeVariantIds[0] : variantIdBefore;
    if (!targetId || !targetId.startsWith('take-')) return;
    const idx = sharedVariants.findIndex((v) => v.id === targetId);
    if (idx < 0) return;
    const plan = drawSlot(slot);
    const params = slot.session.captureEditableParams(plan);
    const layerStates = slot.session.captureLayerStates(plan);
    const baseForDiff = getPresetDefaults(sharedVariants[idx].presetId ?? slot.basePresetId);
    const delta = diffParamRecord(baseForDiff, params);
    const updated: SavedVariantSpec = {
      ...sharedVariants[idx],
      params,
      delta,
      layerStates,
    };
    sharedVariants = sharedVariants.map((v, i) => (i === idx ? updated : v));
    syncVariantsAcrossBoard(slot.id, targetId, false);
  }

  function detachSlotEngine(slot: BoardCanvasSlot) {
    slot.tapCleanup?.();
    slot.tapCleanup = null;
    slot.engine?.dispose?.();
    slot.engine = null;
    slot.canvas = null;
  }

  function clearAllSlots() {
    for (const slot of slots.values()) {
      detachSlotEngine(slot);
      slot.session.dispose();
    }
    slots.clear();
    activeCanvasId = '';
  }

  async function bindSlotElement(slot: BoardCanvasSlot, el: HTMLCanvasElement) {
    const seq = ++slot.attachSeq;
    detachSlotEngine(slot);
    slot.canvas = el;
    if (!loaded || disposed) return;

    const triggerTap = (inputId: string) => {
      if (disposed) return;
      activeCanvasId = slot.id;
      slot.session.fireCue(inputId, makeClock());
      emit({ kind: 'cueFired', cueId: inputId, source: 'manual' });
      emitBoard();
      emitActiveState(drawSlot(slot));
    };

    try {
      const useSharedContext = Boolean(options.useSharedContext) || slots.size > 6;
      const engine = await createGpuEngineForModule(
        el,
        loaded.manifest,
        loaded.compiledShader,
        triggerTap,
        useSharedContext,
        Boolean(options.transparent),
      );
      if (seq !== slot.attachSeq || disposed || !slots.has(slot.id)) {
        engine.dispose?.();
        return;
      }
      slot.engine = engine;
      if (slot.session.sourceEl) engine.setSource?.(slot.session.sourceEl);
      if (slot.session.maskEl) engine.setMask?.(slot.session.maskEl);

      const hasTapTrigger = (loaded.manifest.inputs ?? []).some(
        (inp) => inp.id === 'tap' && inp.kind === 'trigger',
      );
      if (hasTapTrigger && engine.kind !== 'webgl2-pop' && engine.kind !== 'plugin:poster-canvas/v1') {
        const onClick = () => triggerTap('tap');
        el.addEventListener('click', onClick);
        slot.tapCleanup = () => el.removeEventListener('click', onClick);
      }

      drawSlot(slot);
    } catch (err) {
      emit({ kind: 'loadFailed', message: err instanceof Error ? err.message : String(err) });
    }
  }

  function createSlot(
    mod: LoadedRenderModule,
    opts: {
      id?: string;
      title: string;
      presetId?: string | null;
      x: number;
      y: number;
      width: number;
      height: number;
      cloneFrom?: RenderWasmSession;
    },
  ): BoardCanvasSlot {
    const id = opts.id ?? `canvas-${canvasCounter++}`;
    const match = /^canvas-(\d+)$/.exec(id);
    if (match) {
      const n = Number(match[1]);
      if (Number.isFinite(n) && n >= canvasCounter) canvasCounter = n + 1;
    }

    const session = opts.cloneFrom
      ? opts.cloneFrom.clone(opts.presetId)
      : new RenderWasmSession(mod, opts.presetId);

    if (!opts.cloneFrom && sharedVariants.length > 0) {
      session.syncCustomVariants(sharedVariants, {
        activateVariantId: opts.presetId && opts.presetId.startsWith('take-') ? opts.presetId : undefined,
      });
    }

    const initialDoc = session.getDocument();
    const slot: BoardCanvasSlot = {
      id,
      title: opts.title,
      x: opts.x,
      y: opts.y,
      width: opts.width,
      height: opts.height,
      session,
      lastPlan: null,
      canvas: null,
      engine: null,
      tapCleanup: null,
      attachSeq: 0,
      activeVariantIds: [],
      basePresetId:
        opts.presetId && opts.presetId in (mod.manifest.presets ?? {})
          ? opts.presetId
          : (initialDoc?.published.nodes[0]?.preset ?? null),
      baseParams: {},
    };
    slots.set(id, slot);
    const pending = pendingElements.get(id);
    if (pending) {
      pendingElements.delete(id);
      void bindSlotElement(slot, pending);
    }
    return slot;
  }

  function stopLoop() {
    if (rafHandle !== null) {
      globalThis.cancelAnimationFrame?.(rafHandle);
      rafHandle = null;
    }
  }

  function scheduleFrame() {
    if (disposed || slots.size === 0 || rafHandle !== null) return;
    if (!playing && !hasActiveTransition()) return;
    rafHandle = globalThis.requestAnimationFrame?.(onFrame) ?? null;
  }

  function onFrame(nowMs: number) {
    rafHandle = null;
    if (disposed || slots.size === 0) return;
    const animatingTransition = hasActiveTransition();
    if (!playing && !animatingTransition) return;
    const dtMs = lastFrameMs > 0 ? Math.min(100, Math.max(1, nowMs - lastFrameMs)) : 16.67;
    lastFrameMs = nowMs;
    fpsAvg = fpsAvg * 0.9 + (1000 / dtMs) * 0.1;
    const dtSec = dtMs / 1000;
    if (playing && !calm) {
      ambientSecs += dtSec;
      cueSecs += dtSec;
    }
    if (playing || animatingTransition) {
      transitionSecs += dtSec;
    }
    try {
      drawAllSlots();
      statsCounter += 1;
      if (statsCounter % 30 === 0) {
        emit({ kind: 'statsSampled', fps: Math.round(fpsAvg), dotCount: 0 });
      }
    } finally {
      scheduleFrame();
    }
  }

  async function bootModule(moduleId: string, snapshotOverride?: PersistedBoardSnapshot | null) {
    const seq = ++loadSeq;
    activeModuleId = moduleId;
    emit({ kind: 'loadProgress', detail: 'Initializing Rust Render Core…', value: 0.25 });
    try {
      await (options.ensureWasm ? options.ensureWasm() : ensureStudioWasmReady());
      if (seq !== loadSeq || disposed) return;

      emit({ kind: 'loadProgress', detail: `Loading ${moduleId} shader…`, value: 0.55 });
      const mod = await (options.loadModule
        ? options.loadModule(moduleId)
        : loadStarterRenderModule(moduleId, upgradeLegacyModuleJson));
      if (seq !== loadSeq || disposed) return;

      clearAllSlots();
      loaded = mod;
      ambientSecs = 0;
      cueSecs = 0;
      transitionSecs = 0;
      variantSeq = 1;
      sharedVariants = [];
      comboOverrides = {};
      transitionDurationSecs = 0.55;
      transitionCurve = 'spring(0)';
      transitionByStateId.clear();

      const snap =
        snapshotOverride !== undefined
          ? snapshotOverride
          : options.initialSnapshot && options.initialSnapshot.moduleId === mod.spec.moduleId
            ? options.initialSnapshot
            : null;

      if (snap && Array.isArray(snap.surfaces) && snap.surfaces.length > 0) {
        variantSeq = Math.max(1, Number(snap.variantSeq) || 1);
        sharedVariants = Array.isArray(snap.variants)
          ? snap.variants.map((v) => ({
              ...v,
              params: { ...v.params },
              ...(v.delta ? { delta: { ...v.delta } } : {}),
            }))
          : [];
        comboOverrides =
          snap.comboOverrides && typeof snap.comboOverrides === 'object'
            ? Object.fromEntries(
                Object.entries(snap.comboOverrides).map(([k, v]) => [k, { ...v }]),
              )
            : {};
        transitionDurationSecs =
          typeof snap.transitionDurationSecs === 'number' && Number.isFinite(snap.transitionDurationSecs)
            ? Math.max(0.1, Math.min(3, snap.transitionDurationSecs))
            : 0.55;
        transitionCurve = typeof snap.transitionCurve === 'string' && snap.transitionCurve ? snap.transitionCurve : 'spring(0)';
        transitionByStateId.clear();
        if (snap.transitionByStateId && typeof snap.transitionByStateId === 'object') {
          for (const [sid, cfg] of Object.entries(snap.transitionByStateId)) {
            if (cfg && typeof cfg.curve === 'string' && typeof cfg.durationSecs === 'number') {
              transitionByStateId.set(sid, {
                durationSecs: Math.max(0.1, Math.min(3, cfg.durationSecs)),
                curve: cfg.curve,
              });
            }
          }
        }

        for (const surf of snap.surfaces) {
          const slot = createSlot(mod, {
            id: surf.id,
            title: surf.title || mod.spec.title,
            x: surf.x,
            y: surf.y,
            width: Math.max(180, surf.width || 480),
            height: Math.max(180, surf.height || 420),
          });
          slot.session.hydrateFromPersistedSlot(surf);
          if (sharedVariants.length > 0) {
            slot.session.syncCustomVariants(sharedVariants);
          }
          if (Array.isArray(surf.activeVariantIds) && surf.activeVariantIds.length > 0) {
            slot.activeVariantIds = surf.activeVariantIds.filter((vid) =>
              sharedVariants.some((v) => v.id === vid),
            );
            if (slot.activeVariantIds.length >= 2) {
              applyComposedVariantsToSlot(slot);
            }
          } else {
            const hydratedActive = slot.session.getActiveVariantId();
            if (hydratedActive && sharedVariants.some((v) => v.id === hydratedActive)) {
              slot.activeVariantIds = [hydratedActive];
            }
          }
          if (surf.sourceDataUrl && typeof Image !== 'undefined') {
            void loadImageFromDataUrl(surf.sourceDataUrl).then((img) => {
              if (disposed || !slots.has(slot.id)) return;
              slot.session.setSlotImage('source', img, surf.sourceDataUrl!);
              slot.engine?.setSource?.(img);
              drawSlot(slot);
            }).catch(() => {});
          }
          if (surf.maskDataUrl && typeof Image !== 'undefined') {
            void loadImageFromDataUrl(surf.maskDataUrl).then((img) => {
              if (disposed || !slots.has(slot.id)) return;
              slot.session.setSlotImage('mask', img, surf.maskDataUrl!);
              slot.engine?.setMask?.(img);
              drawSlot(slot);
            }).catch(() => {});
          }
        }
        activeCanvasId = slots.has(snap.activeSurfaceId)
          ? snap.activeSurfaceId
          : (slots.keys().next().value ?? '');
      } else {
        const rawPresetIds =
          mod.rawManifestJson.presets && typeof mod.rawManifestJson.presets === 'object'
            ? Object.keys(mod.rawManifestJson.presets as Record<string, unknown>)
            : Object.keys(mod.manifest.presets ?? {});

        if (mod.spec.moduleId === 'omono-icon-wgsl' && rawPresetIds.length >= 3) {
          const picked = ['studio-mono', 'blueprint', 'night-glyph'].filter((p) => p in mod.manifest.presets);
          const initialPresets = picked.length >= 2 ? picked : rawPresetIds.slice(0, 3);
          const gap = 22;
          const clearW = Math.max(580, stageWidth - 560);
          const cardW = Math.max(210, Math.min(280, Math.floor((clearW - gap * (initialPresets.length - 1)) / initialPresets.length)));
          const cardH = cardW;
          const totalW = initialPresets.length * cardW + (initialPresets.length - 1) * gap;
          const startX = Math.round((stageWidth - totalW) / 2);
          const startY = Math.round((stageHeight - cardH) / 2) - 18;
          initialPresets.forEach((pid, i) => {
            const label = mod.manifest.presets[pid]?.label ?? pid;
            const slot = createSlot(mod, {
              title: label,
              presetId: pid,
              x: startX + i * (cardW + gap),
              y: startY,
              width: cardW,
              height: cardH,
            });
            if (i === 0) activeCanvasId = slot.id;
          });
        } else {
          const isMountedChild = Boolean(options.useSharedContext);
          const heroW = isMountedChild
            ? Math.max(64, Math.round(stageWidth))
            : Math.max(480, Math.min(820, Math.round(stageWidth - 520)));
          const heroH = isMountedChild
            ? Math.max(64, Math.round(stageHeight))
            : Math.max(360, Math.min(580, Math.round(stageHeight - 170)));
          const firstPid = rawPresetIds[0] ?? null;
          const label = (firstPid && mod.manifest.presets[firstPid]?.label) || mod.spec.title;
          const slot = createSlot(mod, {
            title: label,
            presetId: firstPid,
            x: isMountedChild ? 0 : Math.round((stageWidth - heroW) / 2),
            y: isMountedChild ? 0 : Math.round((stageHeight - heroH) / 2) - 10,
            width: heroW,
            height: heroH,
          });
          activeCanvasId = slot.id;
          if (options.fallbackCanvas) {
            void bindSlotElement(slot, options.fallbackCanvas);
          }
        }
      }

      const paletteColors = mod.manifest.params
        .filter((p) => p.type === 'color')
        .map((p) => ({
          hex: typeof p.default === 'string' ? p.default : '#ecebe6',
          name: p.label ?? p.id,
          entities: [activeCanvasId],
        }));

      emit({
        kind: 'bookLoaded',
        sceneIndex: 0,
        entities: [],
        rects: {},
        palette: paletteColors,
        dotCount: 0,
      });
      emitActiveState();
      emitBoard();

      if (playing) {
        lastFrameMs = 0;
        scheduleFrame();
      }
    } catch (err) {
      emit({ kind: 'loadFailed', message: err instanceof Error ? err.message : String(err) });
    }
  }

  function nextCanvasPosition(width: number, height: number): { x: number; y: number } {
    if (slots.size === 0) {
      return {
        x: Math.round((stageWidth - width) / 2),
        y: Math.round((stageHeight - height) / 2) - 10,
      };
    }
    let maxRight = -Infinity;
    let refY = Math.round((stageHeight - height) / 2) - 10;
    for (const s of slots.values()) {
      const right = s.x + s.width;
      if (right > maxRight) {
        maxRight = right;
        refY = s.y;
      }
    }
    return { x: Math.round(maxRight + 32), y: Math.round(refY) };
  }

  function applyControl(controlId: string, value: InspectorControlValue) {
    const action = translateRenderControlChange(controlId, value);
    if (!action) return;
    switch (action.kind) {
      case 'transition': {
        const slot = getActiveSlot();
        const activeStateId = slot?.session.getActiveVariantId() ?? null;
        if (action.field === 'scope') {
          if (action.value === 'state' && activeStateId) {
            if (!transitionByStateId.has(activeStateId)) {
              transitionByStateId.set(activeStateId, {
                durationSecs: transitionDurationSecs,
                curve: transitionCurve,
              });
            }
          } else if (action.value === 'all' && activeStateId) {
            transitionByStateId.delete(activeStateId);
          }
          emitActiveState();
          emitBoardSnapshot();
          return;
        }
        const isStateScoped = Boolean(activeStateId && transitionByStateId.has(activeStateId));
        if (isStateScoped && activeStateId) {
          const cur = transitionByStateId.get(activeStateId)!;
          const next = { ...cur };
          if (action.field === 'duration' && typeof action.value === 'number' && Number.isFinite(action.value)) {
            next.durationSecs = Math.max(0.1, Math.min(3, action.value));
          } else if (action.field === 'curve' && typeof action.value === 'string' && action.value) {
            next.curve = action.value;
          }
          transitionByStateId.set(activeStateId, next);
        } else {
          if (action.field === 'duration' && typeof action.value === 'number' && Number.isFinite(action.value)) {
            transitionDurationSecs = Math.max(0.1, Math.min(3, action.value));
          } else if (action.field === 'curve' && typeof action.value === 'string' && action.value) {
            transitionCurve = action.value;
          }
        }
        emitActiveState();
        emitBoardSnapshot();
        return;
      }
      case 'transitionPreview': {
        const slot = getActiveSlot();
        if (!slot) return;
        const activeStateId = slot.session.getActiveVariantId();
        const resolvedTr = resolveTransitionForState(activeStateId);
        const snap = slot.session.buildSnapshots(slot.lastPlan, calm, {
          surfaceId: slot.id,
          rollMode,
          transitionDurationSecs: resolvedTr.durationSecs,
          transitionCurve: resolvedTr.curve,
          transitionScopeMode: resolvedTr.scoped ? 'state' : 'all',
        });
        const total = snap?.playtest.scenes.length ?? 0;
        if (total < 2) return;
        const targetIdx = snap?.playtest.activeSceneIndex ?? 0;
        const fromIdx = targetIdx > 0 ? targetIdx - 1 : 1;
        slot.session.goToScene(fromIdx, 0, makeClock(), 'linear');
        drawSlot(slot);
        slot.session.goToScene(targetIdx, resolvedTr.durationSecs, makeClock(), resolvedTr.curve);
        lastFrameMs = 0;
        emitActiveState(drawSlot(slot));
        scheduleFrame();
        return;
      }
      case 'preset':
        authoring.applyPreset?.(action.presetId);
        return;
      case 'param':
        authoring.setParam?.(action.paramId, action.value);
        return;
      case 'state':
        authoring.setLayerState?.(action.layerId, action.stateId);
        return;
      case 'slotText':
        authoring.setSlotText?.(action.slot, action.text);
        return;
      case 'demoSample':
        authoring.setDemoSample?.(action.sampleId);
        return;
      case 'slotImage':
        authoring.setSlotAsset?.(action.slot, action.dataUrl);
        return;
    }
  }

  function spawnSurfaceInternal(requestedId: SurfaceId | undefined, source?: SurfaceSpawnSource) {
    if (!loaded) return;
    const ref = getActiveSlot();
    const w = ref ? Math.min(460, ref.width) : 420;
    const h = ref ? Math.min(420, ref.height) : 420;
    const pos = nextCanvasPosition(w, h);

    if (source?.kind === 'duplicate') {
      const src = slots.get(source.sourceSurfaceId) ?? ref;
      if (!src) return;
      const created = createSlot(loaded, {
        id: requestedId,
        title: `${src.title} Copy`,
        x: pos.x,
        y: pos.y,
        width: src.width,
        height: src.height,
        cloneFrom: src.session,
      });
      activeCanvasId = created.id;
      emitActiveState();
      emitBoard();
      emitBoardSnapshot();
      return;
    }

    if (source?.kind === 'variant') {
      const saved = sharedVariants.find((v) => v.id === source.variantId);
      const preset = loaded.manifest.presets[source.variantId];
      const title = saved?.label ?? preset?.label ?? source.variantId;
      const created = createSlot(loaded, {
        id: requestedId,
        title,
        presetId: source.variantId,
        x: pos.x,
        y: pos.y,
        width: w,
        height: h,
        cloneFrom: ref?.session,
      });
      activeCanvasId = created.id;
      emitActiveState();
      emitBoard();
      emitBoardSnapshot();
      return;
    }

    const rawPresetIds =
      loaded.rawManifestJson.presets && typeof loaded.rawManifestJson.presets === 'object'
        ? Object.keys(loaded.rawManifestJson.presets as Record<string, unknown>)
        : Object.keys(loaded.manifest.presets ?? {});
    const usedPresets = new Set<string>();
    for (const s of slots.values()) {
      const pid = s.session.getDocument()?.published.nodes[0]?.preset;
      if (pid) usedPresets.add(pid);
    }
    const chosenPreset =
      (source?.kind === 'preset' ? source.presetId : undefined) ??
      rawPresetIds.find((pid) => !usedPresets.has(pid)) ??
      rawPresetIds[slots.size % Math.max(1, rawPresetIds.length)] ??
      null;
    const label = (chosenPreset && loaded.manifest.presets[chosenPreset]?.label) || `Canvas ${slots.size + 1}`;
    const created = createSlot(loaded, {
      id: requestedId,
      title: label,
      presetId: chosenPreset,
      x: pos.x,
      y: pos.y,
      width: w,
      height: h,
    });
    activeCanvasId = created.id;
    emitActiveState();
    emitBoard();
    emitBoardSnapshot();
  }

  const authoring: AuthoringHost = {
    undo() {
      const slot = getActiveSlot();
      if (!slot) return;
      if (slot.session.undo()) {
        slot.title = slot.session.getPresetLabel();
        emitBoard();
        emitActiveState(drawSlot(slot));
        emitBoardSnapshot();
      }
    },
    redo() {
      const slot = getActiveSlot();
      if (!slot) return;
      if (slot.session.redo()) {
        slot.title = slot.session.getPresetLabel();
        emitBoard();
        emitActiveState(drawSlot(slot));
        emitBoardSnapshot();
      }
    },
    setControl(controlId, value) {
      applyControl(controlId, value);
    },
    previewControl(controlId, value) {
      const propName = controlId.startsWith('pc.prop:')
        ? controlId.slice('pc.prop:'.length)
        : controlId.startsWith('pc.arg:')
          ? controlId.slice('pc.arg:'.length)
          : null;
      if (!propName) return false;
      const slot = getActiveSlot();
      if (!slot) return false;
      const leaf = propName.includes('.') ? propName.split('.').pop()! : propName;
      slot.session.setParam(leaf, value);
      drawAllSlots();
      return true;
    },
    setParam(paramId, value) {
      const slot = getActiveSlot();
      if (!slot) return;
      const activeTakeId = slot.session.getActiveVariantId();
      slot.session.setParam(paramId, value);
      if (slot.activeVariantIds.length >= 2) {
        const comboKey = canonicalComboKey(slot.activeVariantIds);
        comboOverrides = {
          ...comboOverrides,
          [comboKey]: { ...(comboOverrides[comboKey] ?? {}), [paramId]: value },
        };
      } else if (slot.activeVariantIds.length === 1) {
        commitInPlaceIfSavedVariant(slot, slot.activeVariantIds[0]);
      } else {
        const plan = drawSlot(slot);
        const editable = slot.session.captureEditableParams(plan);
        slot.baseParams = diffParamRecord(getPresetDefaults(slot.basePresetId), editable);
        commitInPlaceIfSavedVariant(slot, activeTakeId);
      }
      const plan = drawAllSlots();
      if (paramId === 'useMask' || activeTakeId?.startsWith('take-')) emitBoard();
      emitActiveState(plan);
      emitBoardSnapshot();
    },
    applyPreset(presetId) {
      const slot = getActiveSlot();
      if (!slot) return;
      slot.basePresetId = presetId;
      slot.baseParams = {};
      if (slot.activeVariantIds.length > 0) {
        applyComposedVariantsToSlot(slot);
      } else {
        slot.session.applyPreset(presetId);
        slot.title = slot.session.getPresetLabel();
      }
      emitBoard();
      emitActiveState(drawSlot(slot));
      emitBoardSnapshot();
    },
    rollParams(mode, groupId) {
      const slot = getActiveSlot();
      if (!slot) return;
      if (mode) rollMode = mode;
      const activeTakeId = slot.session.getActiveVariantId();
      slot.session.rollParams(rollMode, groupId ?? null, slot.lastPlan);
      commitInPlaceIfSavedVariant(slot, activeTakeId);
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    toggleParamLock(paramId, locked) {
      const slot = getActiveSlot();
      if (!slot) return;
      const cleanId = paramId.startsWith('render.param.')
        ? paramId.slice('render.param.'.length)
        : paramId;
      slot.session.toggleParamLock(cleanId, locked);
      emitActiveState(drawSlot(slot));
      emitBoardSnapshot();
    },
    setLayerState(layerId, stateId) {
      const slot = getActiveSlot();
      if (!slot) return;
      const activeTakeId = slot.session.getActiveVariantId();
      const curPlan = drawSlot(slot);
      const curState = curPlan?.passes[0]?.layers?.[layerId]?.state ?? null;
      const { resetClock } = slot.session.setLayerState(layerId, stateId, makeClock(), curState);
      if (resetClock) transitionSecs = 0;
      commitInPlaceIfSavedVariant(slot, activeTakeId);
      emit({ kind: 'cueFired', cueId: stateId, source: 'manual' });
      const nextPlan = drawAllSlots();
      emitBoard();
      emitActiveState(nextPlan);
      emitBoardSnapshot();
    },
    setSlotText(slotName, text) {
      const slot = getActiveSlot();
      if (!slot) return;
      slot.session.setSlotText(slotName, text);
      emitActiveState(drawSlot(slot));
      emitBoardSnapshot();
    },
    setDemoSample(sampleId) {
      const slot = getActiveSlot();
      if (!slot) return;
      slot.session.setDemoSample(sampleId);
      slot.engine?.setSource?.(slot.session.sourceEl);
      slot.engine?.setMask?.(null);
      emitActiveState(drawSlot(slot));
      emitBoardSnapshot();
    },
    setSlotAsset(slotName, dataUrl) {
      const slot = getActiveSlot();
      if (!slot) return;
      void loadImageFromDataUrl(dataUrl)
        .then((img) => {
          if (disposed || !slots.has(slot.id)) return;
          slot.session.setSlotImage(slotName, img, dataUrl);
          if (slotName === 'mask') {
            slot.engine?.setMask?.(img);
          } else {
            slot.engine?.setSource?.(img);
            slot.engine?.setMask?.(null);
          }
          const nextPlan = drawSlot(slot);
          emitBoard();
          emitActiveState(nextPlan);
          emitBoardSnapshot();
        })
        .catch((err) => {
          emit({ kind: 'loadFailed', message: err instanceof Error ? err.message : String(err) });
        });
    },
    readSourceSlot(requestId) {
      const slot = getActiveSlot();
      if (!slot) {
        emit({ kind: 'exportFailed', requestId, message: 'No active canvas available.' });
        return;
      }
      if (slot.session.sourceDataUrl) {
        emit({ kind: 'sourceSlotRead', requestId, dataUrl: slot.session.sourceDataUrl });
        return;
      }
      if (slot.canvas) {
        try {
          drawSlot(slot);
          emit({ kind: 'sourceSlotRead', requestId, dataUrl: slot.canvas.toDataURL('image/png') });
          return;
        } catch (err) {
          emit({
            kind: 'exportFailed',
            requestId,
            message: err instanceof Error ? err.message : 'Unable to read canvas pixels.',
          });
          return;
        }
      }
      emit({ kind: 'exportFailed', requestId, message: 'No source image available for cutout.' });
    },
    sweepCandidates(count, explore, mode) {
      const slot = getActiveSlot();
      if (!slot) return;
      if (mode) rollMode = mode;
      slot.session.sweepCandidates(count, explore, mode ?? rollMode);
      emitActiveState(drawSlot(slot));
    },
    previewCandidate(candidateId) {
      const slot = getActiveSlot();
      if (!slot) return;
      slot.session.previewCandidate(candidateId);
      emitActiveState(drawSlot(slot));
    },
    morphCandidates(fromId, toId, t) {
      const slot = getActiveSlot();
      if (!slot) return;
      slot.session.morphCandidates(fromId, toId, t);
      drawSlot(slot);
    },
    applyCandidate(candidateId, subset) {
      const slot = getActiveSlot();
      if (!slot) return;
      const activeTakeId = slot.session.getActiveVariantId();
      slot.session.applyCandidate(candidateId, subset);
      commitInPlaceIfSavedVariant(slot, activeTakeId);
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    saveCurrentVariant(label) {
      const slot = getActiveSlot();
      if (!slot) return;
      const plan = drawSlot(slot);
      const params = slot.session.captureEditableParams(plan);
      const layerStates = slot.session.captureLayerStates(plan);
      const doc = slot.session.getDocument();
      const presetId = doc?.published.nodes[0]?.preset ?? slot.basePresetId ?? null;
      const delta = diffParamRecord(getPresetDefaults(presetId), params);
      const seq = variantSeq++;
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const spec: SavedVariantSpec = {
        id,
        label: cleanLabel,
        params,
        delta,
        layerStates,
        presetId,
      };
      sharedVariants = [...sharedVariants, spec];
      slot.activeVariantIds = [id];
      syncVariantsAcrossBoard(slot.id, id, true);
      slot.title = cleanLabel;
      emitBoard();
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    promoteCandidate(candidateId, label) {
      const slot = getActiveSlot();
      if (!slot) return;
      const plan = drawSlot(slot);
      const params = slot.session.captureCandidateParams(candidateId, plan);
      if (!params) return;
      const layerStates = slot.session.captureLayerStates(plan);
      const doc = slot.session.getDocument();
      const presetId = doc?.published.nodes[0]?.preset ?? slot.basePresetId ?? null;
      const delta = diffParamRecord(getPresetDefaults(presetId), params);
      const seq = variantSeq++;
      const id = `take-${seq}`;
      const cleanLabel = label?.trim() || `Variant ${seq}`;
      const spec: SavedVariantSpec = {
        id,
        label: cleanLabel,
        params,
        delta,
        layerStates,
        presetId,
      };
      sharedVariants = [...sharedVariants, spec];
      slot.activeVariantIds = [id];
      syncVariantsAcrossBoard(slot.id, id, true);
      slot.title = cleanLabel;
      emitBoard();
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    renameVariant(variantId, label) {
      const clean = label.trim();
      if (!clean) return;
      const idx = sharedVariants.findIndex((v) => v.id === variantId);
      if (idx < 0) return;
      sharedVariants = sharedVariants.map((v, i) => (i === idx ? { ...v, label: clean } : v));
      const active = getActiveSlot();
      syncVariantsAcrossBoard(active?.id ?? null, undefined, false);
      for (const s of slots.values()) {
        if (s.activeVariantIds.length >= 2 && s.activeVariantIds.includes(variantId)) {
          s.title = s.activeVariantIds
            .map((vid) => sharedVariants.find((v) => v.id === vid)?.label ?? vid)
            .join(' + ');
        } else if (s.session.getActiveVariantId() === variantId || s.activeVariantIds[0] === variantId) {
          s.title = clean;
        }
      }
      emitBoard();
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    removeVariant(variantId) {
      const slot = getActiveSlot();
      if (!slot) return;
      if (!sharedVariants.some((v) => v.id === variantId)) return;
      sharedVariants = sharedVariants.filter((v) => v.id !== variantId);
      const nextCombos: Record<string, Record<string, unknown>> = {};
      for (const [k, v] of Object.entries(comboOverrides)) {
        if (!k.split('+').includes(variantId)) nextCombos[k] = v;
      }
      comboOverrides = nextCombos;
      for (const s of slots.values()) {
        s.activeVariantIds = s.activeVariantIds.filter((id) => id !== variantId);
      }
      syncVariantsAcrossBoard(slot.id, slot.activeVariantIds[0] ?? null, true);
      if (slot.activeVariantIds.length >= 2) {
        applyComposedVariantsToSlot(slot);
      } else {
        slot.title = slot.session.getPresetLabel();
      }
      emitBoard();
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    removeVariantCombo(comboId) {
      const slot = getActiveSlot();
      if (!slot || !(comboId in comboOverrides)) return;
      const nextCombos = { ...comboOverrides };
      delete nextCombos[comboId];
      comboOverrides = nextCombos;
      for (const s of slots.values()) {
        if (s.activeVariantIds.length >= 2) {
          applyComposedVariantsToSlot(s);
        }
      }
      emitActiveState(drawAllSlots());
      emitBoardSnapshot();
    },
    exportBundle(requestId: string, destination: BundleDestination) {
      const slot = getActiveSlot();
      if (!slot) {
        emit({ kind: 'exportFailed', requestId, message: 'No active canvas to export.' });
        return;
      }
      const res = slot.session.exportBundle();
      if (!res.ok) {
        emit({ kind: 'exportFailed', requestId, message: res.message });
        return;
      }
      emit({ kind: 'bundleExported', requestId, destination, bundleJson: res.bundleJson });
    },
    spawnSurface(surfaceId, source) {
      spawnSurfaceInternal(surfaceId, source);
    },
    hydrateSnapshot(snapshot) {
      if (!snapshot || snapshot.moduleId !== activeModuleId) return;
      void bootModule(activeModuleId, snapshot);
    },
    addCanvas(presetId) {
      spawnSurfaceInternal(undefined, { kind: 'preset', presetId });
    },
    duplicateCanvas(canvasId) {
      spawnSurfaceInternal(undefined, { kind: 'duplicate', sourceSurfaceId: canvasId });
    },
    removeCanvas(canvasId) {
      if (slots.size <= 1) return;
      const target = slots.get(canvasId);
      if (!target) return;
      detachSlotEngine(target);
      target.session.dispose();
      slots.delete(canvasId);
      pendingElements.delete(canvasId);
      if (activeCanvasId === canvasId) {
        activeCanvasId = slots.keys().next().value ?? '';
      }
      emitActiveState();
      emitBoard();
      emitBoardSnapshot();
    },
    selectCanvas(canvasId) {
      if (!slots.has(canvasId) || activeCanvasId === canvasId) return;
      activeCanvasId = canvasId;
      emitActiveState();
      emitBoard();
      emitBoardSnapshot();
    },
    moveCanvas(canvasId, x, y) {
      const target = slots.get(canvasId);
      if (!target) return;
      target.x = Math.round(x);
      target.y = Math.round(y);
      emitBoard();
      emitBoardSnapshot();
    },
    toggleCanvasLayer(canvasId, layerId) {
      const target = slots.get(canvasId);
      if (!target) return;
      activeCanvasId = target.id;
      if (target.session.toggleLayerVisibility(layerId, target.lastPlan)) {
        const plan = drawSlot(target);
        emitBoard();
        emitActiveState(plan);
        emitBoardSnapshot();
      }
    },
    activateCanvasLayer(canvasId, layerId) {
      const target = slots.get(canvasId);
      if (!target) return;
      activeCanvasId = target.id;
      const { changed, resetClock } = target.session.activateLayer(
        layerId,
        makeClock(),
        target.lastPlan,
      );
      if (changed) {
        if (resetClock) cueSecs = 0;
        const plan = drawSlot(target);
        emitBoard();
        emitActiveState(plan);
        emitBoardSnapshot();
      } else {
        emitBoard();
        emitActiveState();
      }
    },
    attachCanvasElement(canvasId, el) {
      const slot = slots.get(canvasId);
      if (!el) {
        pendingElements.delete(canvasId);
        if (slot) detachSlotEngine(slot);
        return;
      }
      if (!slot) {
        pendingElements.set(canvasId, el);
        return;
      }
      if (slot.canvas === el) return;
      void bindSlotElement(slot, el);
    },
  };

  function send(cmd: RendererCommand) {
    if (disposed) return;
    switch (cmd.kind) {
      case 'mount':
      case 'resize':
        stageWidth = Math.max(64, Math.round(cmd.width));
        stageHeight = Math.max(64, Math.round(cmd.height));
        dpr = Math.max(1, Math.min(2, cmd.dpr || 1));
        if (!loaded && slots.size === 0) {
          void bootModule(activeModuleId);
        } else {
          if (options.useSharedContext) {
            for (const slot of slots.values()) {
              slot.width = stageWidth;
              slot.height = stageHeight;
            }
          }
          drawAllSlots();
        }
        return;
      case 'mountSurface':
      case 'resizeSurface': {
        const target = slots.get(cmd.surfaceId);
        if (target) {
          target.width = Math.max(64, Math.round(cmd.viewport.width));
          target.height = Math.max(64, Math.round(cmd.viewport.height));
          dpr = Math.max(1, Math.min(2, cmd.viewport.dpr || dpr));
          drawSlot(target);
        }
        return;
      }
      case 'unmountSurface':
        authoring.removeCanvas?.(cmd.surfaceId);
        return;
      case 'setActiveSurface':
        authoring.selectCanvas?.(cmd.surfaceId);
        return;
      case 'setBook': {
        const nextModuleId =
          typeof cmd.book.renderModuleId === 'string' && cmd.book.renderModuleId
            ? cmd.book.renderModuleId
            : activeModuleId;
        if (!loaded || nextModuleId !== activeModuleId) {
          void bootModule(nextModuleId, null);
        } else {
          emitBoard();
          emitActiveState(drawAllSlots());
        }
        return;
      }
      case 'setPlaying':
        playing = cmd.playing;
        if (playing) {
          lastFrameMs = 0;
          scheduleFrame();
        } else {
          stopLoop();
        }
        return;
      case 'goToScene': {
        const slot = getActiveSlot();
        if (!slot) return;
        const targetStateId = slot.session.getSceneIdAt(cmd.sceneIndex);
        if (targetStateId && sharedVariants.some((v) => v.id === targetStateId)) {
          slot.activeVariantIds = [targetStateId];
        } else {
          slot.activeVariantIds = [];
          if (targetStateId && loaded && targetStateId in (loaded.manifest.presets ?? {})) {
            slot.basePresetId = targetStateId;
          }
        }
        const resolvedTr = resolveTransitionForState(targetStateId);
        const sceneId = slot.session.goToScene(
          cmd.sceneIndex,
          cmd.durationSecs ?? resolvedTr.durationSecs,
          makeClock(),
          cmd.curve ?? resolvedTr.curve,
        );
        if (!sceneId) return;
        slot.title = slot.session.getPresetLabel();
        lastFrameMs = 0;
        emit({ kind: 'cueFired', cueId: sceneId, source: 'manual' });
        emitBoard();
        emitActiveState(drawSlot(slot));
        emitBoardSnapshot();
        scheduleFrame();
        return;
      }
      case 'setVariants': {
        const slot = cmd.surfaceId ? (slots.get(cmd.surfaceId) ?? getActiveSlot()) : getActiveSlot();
        if (!slot) return;
        activeCanvasId = slot.id;
        slot.activeVariantIds = sharedVariants
          .filter((v) => cmd.variants[v.id] === true)
          .map((v) => v.id);
        applyComposedVariantsToSlot(slot);
        lastFrameMs = 0;
        emitBoard();
        emitActiveState(drawSlot(slot));
        emitBoardSnapshot();
        scheduleFrame();
        return;
      }
      case 'goToVariant': {
        const slot = cmd.surfaceId ? (slots.get(cmd.surfaceId) ?? getActiveSlot()) : getActiveSlot();
        if (!slot) return;
        activeCanvasId = slot.id;
        if (sharedVariants.some((v) => v.id === cmd.variantId)) {
          slot.activeVariantIds = [cmd.variantId];
        } else {
          slot.activeVariantIds = [];
          if (loaded && cmd.variantId in (loaded.manifest.presets ?? {})) {
            slot.basePresetId = cmd.variantId;
          }
        }
        const resolvedTr = resolveTransitionForState(cmd.variantId);
        const sceneId = slot.session.goToVariant(
          cmd.variantId,
          cmd.durationSecs ?? resolvedTr.durationSecs,
          makeClock(),
          cmd.curve ?? resolvedTr.curve,
        );
        if (!sceneId) return;
        slot.title = slot.session.getPresetLabel();
        lastFrameMs = 0;
        emit({ kind: 'cueFired', cueId: sceneId, source: 'manual' });
        emitBoard();
        emitActiveState(drawSlot(slot));
        emitBoardSnapshot();
        scheduleFrame();
        return;
      }
      case 'setControl':
        applyControl(cmd.controlId, cmd.value);
        return;
      case 'applyControl': {
        const c = cmd.control;
        switch (c.kind) {
          case 'param':
            authoring.setParam?.(c.id, c.value);
            return;
          case 'clearParam': {
            const slot = getActiveSlot();
            if (!slot) return;
            const def = loaded?.manifest.params.find((p) => p.id === c.id)?.default;
            if (def !== undefined) authoring.setParam?.(c.id, def);
            return;
          }
          case 'role': {
            // Apply role colour onto every parameter matching the role name or role binding.
            authoring.setParam?.(c.role, c.colour);
            if (loaded?.manifest.params) {
              for (const p of loaded.manifest.params) {
                const roleTag = (p as unknown as Record<string, unknown>)['role'];
                if (roleTag === c.role || p.id === c.role) {
                  authoring.setParam?.(p.id, c.colour);
                }
              }
            }
            return;
          }
          case 'cue': {
            const slot = getActiveSlot();
            if (!slot) return;
            slot.session.fireCue(c.id, makeClock());
            slot.engine?.trigger?.(c.id);
            emit({ kind: 'cueFired', cueId: c.id, source: 'manual' });
            emitActiveState(drawSlot(slot));
            return;
          }
          case 'driver': {
            const slot = getActiveSlot();
            if (!slot) return;
            slot.session.setDriver(c.id, c.value, makeClock());
            emitActiveState(drawSlot(slot));
            return;
          }
          case 'playing':
            playing = c.playing;
            if (playing) scheduleFrame();
            return;
          case 'calm':
            calm = c.calm;
            emitActiveState(drawAllSlots());
            return;
          case 'surface':
            stageWidth = Math.max(1, Math.round(c.surface.width));
            stageHeight = Math.max(1, Math.round(c.surface.height));
            if (c.surface.backingScale) dpr = c.surface.backingScale;
            emitActiveState(drawAllSlots());
            return;
          default:
            return;
        }
      }
      case 'fireCue': {
        const slot = getActiveSlot();
        if (!slot) return;
        slot.session.fireCue(cmd.cueId, makeClock());
        slot.engine?.trigger?.(cmd.cueId);
        emit({ kind: 'cueFired', cueId: cmd.cueId, source: 'manual' });
        emitActiveState(drawSlot(slot));
        return;
      }
      case 'setDriver': {
        const slot = getActiveSlot();
        if (!slot) return;
        const { crossed } = slot.session.setDriver(cmd.driver, cmd.value, makeClock());
        if (crossed) {
          slot.engine?.trigger?.('tap');
          emit({ kind: 'cueFired', cueId: 'crossing', source: 'crossing' });
        }
        emitActiveState(drawSlot(slot));
        return;
      }
      case 'setCalm':
        calm = Boolean(cmd.calm);
        emitActiveState(drawAllSlots());
        return;
      case 'resetSim': {
        const slot = getActiveSlot();
        if (!slot) return;
        ambientSecs = 0;
        cueSecs = 0;
        transitionSecs = 0;
        slot.session.resetSim();
        emitActiveState(drawSlot(slot));
        return;
      }
      case 'captureOutput': {
        const slot = getActiveSlot();
        if (!slot?.canvas) {
          emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Canvas is not mounted.' });
          return;
        }
        try {
          drawSlot(slot);
          const dataUrl = slot.canvas.toDataURL('image/png');
          emit({ kind: 'outputCaptured', requestId: cmd.requestId, format: cmd.format, dataUrl });
        } catch (err) {
          emit({
            kind: 'exportFailed',
            requestId: cmd.requestId,
            message: err instanceof Error ? err.message : 'Failed to export PNG.',
          });
        }
        return;
      }
      case 'captureFrames': {
        const slot = getActiveSlot();
        if (!slot?.canvas) {
          emit({ kind: 'framesCaptured', requestId: cmd.requestId, frames: [] });
          return;
        }
        drawSlot(slot);
        emit({
          kind: 'framesCaptured',
          requestId: cmd.requestId,
          frames: [slot.canvas.toDataURL('image/jpeg', 0.85)],
        });
        return;
      }
      case 'dispose':
        dispose();
        return;
      case 'setScene':
      case 'setStyle':
      case 'setHighlight':
      case 'seek':
        return;
    }
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    stopLoop();
    clearAllSlots();
    pendingElements.clear();
    listeners.clear();
  }

  return {
    send,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    dispose,
    authoring,
  };
}

/** Backwards-compatible factory mounting a single canvas onto RenderBoardHost. */
export function createRenderStageHost(
  canvas: HTMLCanvasElement | null,
  options: { moduleId: string },
): StageHost {
  return createRenderBoardHost({ moduleId: options.moduleId, fallbackCanvas: canvas });
}
