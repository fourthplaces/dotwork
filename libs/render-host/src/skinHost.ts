// Unified `dotwork/skin` StageHost backed exclusively by `@dotwork/render-host/gpu`
// (shared WebGPU / WebGL2 renderer) and `@dotwork/render-host/player-wasm` (`pkg-player` WASM).
// Zero `pkg-studio`, zero `pkg-reader`, zero `WasmRenderStudio`.

import type {
  AuthoringHost,
  BoardFrame,
  CapturedFrameResult,
  InspectorControlValue,
  PersistedBoardSnapshot,
  RendererCommand,
  RendererFact,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import {
  acquireWebGPU,
  buildGraph,
  createDemoSourceMedia,
  GraphRenderer,
  WebGpuRenderer,
  type DemoSourceSample,
  type GpuBundleLike,
  type PassGraph,
} from './gpu/index.ts';
import { buildRenderInspectorSections, translateRenderControlChange } from './inspector.ts';
import {
  buildDefaultRenderDocument,
  loadStarterRenderModule,
  type LoadedRenderModule,
  type StarterRenderModuleId,
} from './modules.ts';
import {
  loadPlayerWasm,
  PlayerWasmArtwork,
  type ArtworkFramePlan,
  type ModuleManifest,
} from './playerWasm.ts';
import { createPosterCanvasEngine } from './runtime/poster-engine.ts';
import type { CanvasEngine } from './runtime/types.ts';

export interface SkinStageHostOptions {
  moduleId: StarterRenderModuleId | string;
  initialSnapshot?: PersistedBoardSnapshot | null;
  initialBundle?: GpuBundleLike | null;
  useSharedContext?: boolean;
  transparent?: boolean;
  preserveDrawingBuffer?: boolean;
  playing?: boolean;
  ensureWasm?: () => Promise<void>;
  loadModule?: (moduleId: StarterRenderModuleId) => Promise<LoadedRenderModule>;
}

interface AttachedSurface {
  surfaceId: SurfaceId;
  canvas: HTMLCanvasElement;
  ctx2d: CanvasRenderingContext2D | null;
  ownedContainer: HTMLElement | null;
  glRenderer: GraphRenderer | null;
  wgpuRenderer: WebGpuRenderer | null;
  posterEngine: CanvasEngine | null;
  attachGen: number;
  width: number;
  height: number;
  dpr: number;
}

function defaultParamsFromManifest(manifest: ModuleManifest): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const p of manifest.params ?? []) {
    out[p.id] = p.default;
  }
  return out;
}

function buildInlineSkinBundle(mod: LoadedRenderModule): GpuBundleLike & Record<string, unknown> {
  const doc = buildDefaultRenderDocument(mod.manifest);
  const glsl = mod.compiledShader?.targets?.glsl_es300;
  const wgsl = mod.compiledShader?.targets?.wgsl;
  const msl = mod.compiledShader?.targets?.metal_msl;
  const shaders =
    glsl || wgsl || msl
      ? {
          [mod.manifest.id]: {
            targets: {
              ...(glsl ? { glsl_es300: glsl } : {}),
              ...(wgsl ? { wgsl } : {}),
              ...(msl ? { metal_msl: msl } : {}),
            },
          },
        }
      : {};

  return {
    format: 'dotwork.bundle',
    version: 1,
    runtimeClass: 'sandboxed-gpu',
    skinHash: `sha256:${mod.manifest.id}`,
    skin: {
      id: mod.manifest.id,
      title: mod.manifest.name,
      document: doc,
      modules: { [mod.manifest.id]: mod.manifest },
      slots: (doc.interface?.slots ?? []).map((s) => ({
        id: s.id,
        kind: s.kind,
        target: s.target,
      })),
    },
    baked: {
      shaders,
      assets: {},
    },
  };
}

export function createSkinStageHost(options: SkinStageHostOptions): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const surfaces = new Map<SurfaceId, AttachedSurface>();
  const lockedParams = new Set<string>();
  const frames: BoardFrame[] = [
    { id: 'surface-1', title: 'Main', x: 0, y: 0, width: 800, height: 600 },
  ];
  let activeSurfaceId: SurfaceId = 'surface-1';
  let disposed = false;
  let playing = options.playing ?? true;
  let viewportMode: 'design' | 'preview' = 'design';
  let viewportZoom = 1;
  const syncSurfacePixelRendering = () => {
    const rendering = viewportMode === 'design' && viewportZoom >= 1.5 ? 'pixelated' : '';
    for (const surf of surfaces.values()) {
      surf.canvas.style.imageRendering = rendering;
    }
  };
  let calm = false;
  let rafId: number | null = null;
  let lastTs = 0;
  let elapsedSecs = 0;
  let frameIndex = 0;
  let activeSample: DemoSourceSample = 'portrait';

  let loadedMod: LoadedRenderModule | null = null;
  let activeBundle: (GpuBundleLike & Record<string, unknown>) | null = options.initialBundle
    ? { ...options.initialBundle }
    : null;
  let passGraph: PassGraph | null = null;
  let artwork: PlayerWasmArtwork | null = null;
  let framePlan: ArtworkFramePlan | null = null;
  let paramValues: Record<string, unknown> = {};
  let pendingParams: Record<string, unknown> = {};
  let pendingDrivers: Record<string, number> = {};
  let activeSceneId: string | null = null;
  let initStarted = false;
  let initPromise: Promise<void> | null = null;

  const emit = (fact: RendererFact) => {
    if (disposed) return;
    for (const fn of listeners) {
      try {
        fn(fact);
      } catch {
        /* isolate subscriber errors */
      }
    }
  };

  const emitInspector = () => {
    if (!loadedMod) return;
    const sections = buildRenderInspectorSections(loadedMod.manifest, paramValues, activeSceneId, {
      lockedParams,
      activeSample,
    });
    emit({ kind: 'inspectorUpdated', sections });
  };

  const applyParamValue = (paramId: string, value: unknown) => {
    paramValues[paramId] = value;
    if (!artwork) {
      pendingParams[paramId] = value;
      return;
    }
    try {
      if (typeof value === 'number' && Number.isFinite(value)) {
        artwork.setParamNumber(paramId, value);
      } else {
        artwork.setParamJson(paramId, JSON.stringify(value));
      }
    } catch {
      /* ignore unknown param ids */
    }
  };

  const bindDemoMedia = (renderer: GraphRenderer | WebGpuRenderer | null) => {
    if (!renderer || !loadedMod) return;
    const needsImage = (loadedMod.manifest.inputs ?? []).some(
      (i) => i.kind === 'image' || i.kind === 'mask' || (i as { type?: string }).type === 'image',
    );
    if (!needsImage) return;
    const demo = createDemoSourceMedia(activeSample);
    if (!demo) return;
    renderer.setMedia('source', demo.source);
    renderer.setMedia('mask', demo.mask);
  };

  const attachGpuToSurface = async (surf: AttachedSurface) => {
    const gen = ++surf.attachGen;
    if (disposed || !activeBundle || !loadedMod) return;
    if (loadedMod.spec.moduleId === 'poster') {
      if (!surf.posterEngine) {
        try {
          surf.posterEngine = createPosterCanvasEngine(surf.canvas);
        } catch {
          surf.posterEngine = null;
        }
      }
      return;
    }
    if (!passGraph || !framePlan) return;

    if (!surf.wgpuRenderer && !options.preserveDrawingBuffer) {
      try {
        const gpu = await acquireWebGPU();
        if (gpu && !disposed && surfaces.get(surf.surfaceId) === surf && surf.attachGen === gen && !surf.wgpuRenderer) {
          const created = await WebGpuRenderer.create(activeBundle, framePlan, surf.canvas, gpu, {
            transparent: Boolean(options.transparent),
          });
          if (disposed || surfaces.get(surf.surfaceId) !== surf || surf.attachGen !== gen || surf.wgpuRenderer) {
            created?.dispose();
            return;
          }
          surf.wgpuRenderer = created;
          bindDemoMedia(surf.wgpuRenderer);
        }
      } catch {
        surf.wgpuRenderer = null;
      }
    }

    if (disposed || surfaces.get(surf.surfaceId) !== surf || surf.attachGen !== gen) return;
    if (!surf.wgpuRenderer && !surf.glRenderer) {
      try {
        surf.glRenderer = new GraphRenderer(passGraph, {
          directCanvas: options.useSharedContext ? null : surf.canvas,
          transparent: Boolean(options.transparent),
          preserveDrawingBuffer: options.preserveDrawingBuffer ?? true,
        });
        if (!surf.glRenderer.isDirect && !surf.ctx2d) {
          surf.ctx2d = surf.canvas.getContext('2d');
        }
        bindDemoMedia(surf.glRenderer);
      } catch {
        surf.glRenderer = null;
      }
    }
  };

  const renderOnce = (dtSecs: number) => {
    if (disposed) return;
    if (artwork && framePlan) {
      if (dtSecs > 0 && playing) {
        artwork.advance(Math.min(0.1, dtSecs));
        elapsedSecs += Math.min(0.1, dtSecs);
      }
      for (const surf of surfaces.values()) {
        const w = Math.max(1, Math.round(surf.width * surf.dpr));
        const h = Math.max(1, Math.round(surf.height * surf.dpr));
        artwork.setSurface(surf.width, surf.height, surf.dpr);
        artwork.evalFrame();
        const arena = artwork.arenaView();
        const status = artwork.statusView();
        const size = { width: w, height: h, dpr: surf.dpr, mmPerPx: null };
        if (surf.wgpuRenderer) {
          surf.wgpuRenderer.renderArena(arena, status, size);
        } else if (surf.glRenderer) {
          surf.glRenderer.renderArena(arena, status, framePlan, size, surf.glRenderer.isDirect ? null : surf.ctx2d);
        }
      }
    } else if (loadedMod?.spec.moduleId === 'poster') {
      for (const surf of surfaces.values()) {
        if (!surf.posterEngine) continue;
        const values: Record<string, import('./runtime/types.ts').ParamValue> = {};
        for (const [k, v] of Object.entries(paramValues)) {
          values[k] =
            typeof v === 'number'
              ? { kind: 'float', value: v }
              : typeof v === 'boolean'
                ? { kind: 'bool', value: v }
                : { kind: 'choice', value: String(v ?? '') };
        }
        const pass = {
          node_id: 'main',
          module_id: 'poster',
          values,
          packed: { floats: [], layout: [] },
          layers: {},
          resolved_slots: {},
          needs_prepare: false,
        };
        const rw = Math.max(1, Math.round(surf.width * surf.dpr));
        const rh = Math.max(1, Math.round(surf.height * surf.dpr));
        surf.posterEngine.render({
          plan: {
            document_revision: 1,
            active_scene: activeSceneId,
            frame_uniforms: {
              width: rw,
              height: rh,
              backing_scale: surf.dpr,
              mm_per_px: null,
              ambient_secs: elapsedSecs,
              cue_secs: elapsedSecs,
              cue_remaining_secs: null,
              transition_secs: elapsedSecs,
              since_last_input_secs: elapsedSecs,
              calm: false,
            },
            passes: [pass],
            dice_ledger: {},
            schedule: { schedule: 'idle' },
          },
          pass,
          width: rw,
          height: rh,
        });
      }
    }
    frameIndex += 1;
  };

  const isDocHidden = () => typeof document !== 'undefined' && Boolean(document.hidden);

  const scheduleLoop = () => {
    if (disposed || rafId !== null || isDocHidden() || typeof requestAnimationFrame !== 'function') {
      return;
    }
    lastTs = typeof performance !== 'undefined' ? performance.now() : 0;
    const tick = (now: number) => {
      rafId = null;
      if (disposed || isDocHidden()) return;
      const dt = lastTs > 0 ? Math.max(0, (now - lastTs) / 1000) : 1 / 60;
      lastTs = now;
      renderOnce(playing ? dt : 0);
      if (playing && surfaces.size > 0 && !isDocHidden()) {
        rafId = requestAnimationFrame(tick);
      }
    };
    rafId = requestAnimationFrame(tick);
  };

  const onVisibilityChange = () => {
    if (disposed) return;
    if (isDocHidden()) {
      if (rafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
    } else if (playing && surfaces.size > 0) {
      scheduleLoop();
    }
  };
  if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }

  const ensureInitialized = async (): Promise<void> => {
    if (initPromise) return initPromise;
    initStarted = true;
    initPromise = (async () => {
      try {
        if (options.ensureWasm) {
          await options.ensureWasm();
        } else {
          await loadPlayerWasm();
        }
      } catch {
        /* allow degraded headless mode if WASM cannot fetch in unit tests */
      }

      const loadMod = options.loadModule ?? loadStarterRenderModule;
      try {
        loadedMod = await loadMod(options.moduleId as StarterRenderModuleId);
      } catch {
        loadedMod = null;
      }

      if (disposed) return;

      if (loadedMod) {
        paramValues = {
          ...defaultParamsFromManifest(loadedMod.manifest),
          ...pendingParams,
        };
        if (!activeBundle) {
          activeBundle = buildInlineSkinBundle(loadedMod);
        }
      }

      if (activeBundle && Object.keys(activeBundle.baked?.shaders ?? {}).length > 0) {
        passGraph = buildGraph(activeBundle);
        artwork?.free();
        artwork = null;
        framePlan = null;
        try {
          const created = new PlayerWasmArtwork(JSON.stringify(activeBundle), {
            capabilities: ['wgsl'],
            sweetGuard: true,
          });
          if (disposed) {
            created.free();
            return;
          }
          artwork = created;
          artwork.openFramePlan(-1, 256);
          framePlan = artwork.framePlan();
          for (const [k, v] of Object.entries(paramValues)) {
            applyParamValue(k, v);
          }
          for (const [d, v] of Object.entries(pendingDrivers)) {
            artwork.setDriver(d, v);
          }
          pendingParams = {};
          pendingDrivers = {};
        } catch {
          artwork?.free();
          artwork = null;
          framePlan = null;
        }
      }

      for (const surf of surfaces.values()) {
        await attachGpuToSurface(surf);
      }

      emitInspector();
      emit({
        kind: 'ready',
        scenes: Object.entries(loadedMod?.manifest.presets ?? {}).map(([id, spec]) => ({
          id,
          label: spec.label ?? id,
        })),
        sceneIndex: 0,
      } as unknown as RendererFact);
      renderOnce(0);
      scheduleLoop();
    })();
    return initPromise;
  };

  const attachCanvas = (surfaceId: SurfaceId, canvas: HTMLCanvasElement | null, ownedContainer: HTMLElement | null) => {
    const prev = surfaces.get(surfaceId);
    if (prev) {
      prev.glRenderer?.dispose();
      prev.wgpuRenderer?.dispose();
      prev.posterEngine?.dispose?.();
      if (prev.ownedContainer && prev.canvas.parentElement === prev.ownedContainer) {
        prev.canvas.remove();
      }
      surfaces.delete(surfaceId);
    }
    if (!canvas) return;
    const localW = canvas.clientWidth || canvas.offsetWidth || 0;
    const localH = canvas.clientHeight || canvas.offsetHeight || 0;
    const rect = localW > 0 && localH > 0 ? null : canvas.getBoundingClientRect?.();
    const width = Math.max(64, Math.round((localW > 0 ? localW : rect?.width) || canvas.width || 320));
    const height = Math.max(64, Math.round((localH > 0 ? localH : rect?.height) || canvas.height || 180));
    const dpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;
    const surf: AttachedSurface = {
      surfaceId,
      canvas,
      ctx2d: null,
      ownedContainer,
      glRenderer: null,
      wgpuRenderer: null,
      posterEngine: null,
      attachGen: 0,
      width,
      height,
      dpr,
    };
    surfaces.set(surfaceId, surf);
    syncSurfacePixelRendering();
    activeSurfaceId = surfaceId;
    if (!initStarted) {
      void ensureInitialized();
    } else {
      void ensureInitialized().then(async () => {
        if (disposed || surfaces.get(surfaceId) !== surf) return;
        await attachGpuToSurface(surf);
        renderOnce(0);
        scheduleLoop();
      });
    }
  };

  const setControl: NonNullable<StageHost['setControl']> = (controlId, value) => {
    const translated = translateRenderControlChange(
      controlId,
      value as Parameters<typeof translateRenderControlChange>[1],
    );
    if (translated) {
      switch (translated.kind) {
        case 'param':
          applyParamValue(translated.paramId, translated.value);
          break;
        case 'preset':
          authoring.applyPreset?.(translated.presetId);
          return;
        case 'state':
          activeSceneId = translated.stateId;
          artwork?.goToScene(translated.stateId);
          break;
        case 'demoSample':
          authoring.setDemoSample?.(translated.sampleId);
          return;
        case 'transitionPreview':
          renderOnce(0);
          return;
        default:
          break;
      }
    } else if (controlId.startsWith('param.')) {
      applyParamValue(controlId.slice('param.'.length), value);
    } else if (controlId === 'source.sample' && typeof value === 'string') {
      activeSample = value as DemoSourceSample;
      for (const surf of surfaces.values()) {
        bindDemoMedia(surf.wgpuRenderer ?? surf.glRenderer);
      }
    } else {
      applyParamValue(controlId, value);
    }
    emitInspector();
    renderOnce(0);
  };

  const invokeAction: NonNullable<StageHost['invokeAction']> = (actionId, payload) => {
    if (actionId === 'roll') {
      const mode = typeof payload?.mode === 'string' ? payload.mode : 'sweet_only';
      const seed = typeof payload?.seed === 'string' ? payload.seed : String(Date.now());
      if (artwork) {
        const rolls = artwork.rollJson(seed, mode);
        for (const node of rolls) {
          for (const item of node.rolled) {
            paramValues[item.param] = item.value;
          }
        }
        emitInspector();
        renderOnce(0);
      }
      return;
    }
    if (actionId === 'fireCue' && typeof payload?.cue === 'string') {
      artwork?.fireCue(payload.cue);
      renderOnce(0);
      return;
    }
    if (actionId === 'goToScene' && typeof payload?.scene === 'string') {
      activeSceneId = payload.scene;
      artwork?.goToScene(payload.scene);
      renderOnce(0);
      return;
    }
    if (actionId === 'reset') {
      if (loadedMod) {
        paramValues = defaultParamsFromManifest(loadedMod.manifest);
        for (const [k, v] of Object.entries(paramValues)) {
          applyParamValue(k, v);
        }
        emitInspector();
        renderOnce(0);
      }
    }
  };

  const applyDocument: NonNullable<StageHost['applyDocument']> = (doc) => {
    if (!doc || typeof doc !== 'object') return;
    const maybe = doc as Record<string, unknown>;
    if (maybe.format === 'dotwork.bundle' && maybe.skin) {
      activeBundle = maybe as GpuBundleLike & Record<string, unknown>;
      passGraph = buildGraph(activeBundle);
      if (artwork) {
        artwork.free();
        artwork = null;
      }
      framePlan = null;
      let nextArtwork: PlayerWasmArtwork | null = null;
      try {
        nextArtwork = new PlayerWasmArtwork(JSON.stringify(activeBundle), {
          capabilities: ['wgsl'],
          sweetGuard: true,
        });
        nextArtwork.openFramePlan(-1, 256);
        framePlan = nextArtwork.framePlan();
        artwork = nextArtwork;
      } catch {
        nextArtwork?.free();
        artwork = null;
        framePlan = null;
      }
      for (const surf of surfaces.values()) {
        surf.glRenderer?.dispose();
        surf.glRenderer = null;
        surf.wgpuRenderer?.dispose();
        surf.wgpuRenderer = null;
        void attachGpuToSurface(surf).then(() => renderOnce(0));
      }
    }
  };

  const send: StageHost['send'] = (command: RendererCommand) => {
    if (disposed) return;
    switch (command.kind) {
      case 'mount': {
        for (const surf of surfaces.values()) {
          surf.width = Math.max(1, Math.round(command.width));
          surf.height = Math.max(1, Math.round(command.height));
          surf.dpr = Math.min(2, command.dpr || 1);
        }
        void ensureInitialized().then(() => {
          renderOnce(0);
          scheduleLoop();
        });
        break;
      }
      case 'resize': {
        for (const surf of surfaces.values()) {
          surf.width = Math.max(1, Math.round(command.width));
          surf.height = Math.max(1, Math.round(command.height));
          surf.dpr = Math.min(2, command.dpr || 1);
        }
        renderOnce(0);
        break;
      }
      case 'setMode': {
        viewportMode = command.mode;
        syncSurfacePixelRendering();
        break;
      }
      case 'setViewport': {
        if (typeof command.zoom === 'number' && Number.isFinite(command.zoom) && command.zoom > 0) {
          viewportZoom = command.zoom;
          syncSurfacePixelRendering();
        }
        break;
      }
      case 'setPlaying': {
        playing = command.playing;
        if (playing) {
          artwork?.play();
          scheduleLoop();
        } else {
          artwork?.pause();
        }
        break;
      }
      case 'seek': {
        const t =
          'timeSeconds' in command && typeof command.timeSeconds === 'number'
            ? command.timeSeconds
            : 'tick' in command && typeof command.tick === 'number'
              ? command.tick / 60
              : 0;
        elapsedSecs = Math.max(0, t);
        artwork?.setTime(elapsedSecs);
        renderOnce(0);
        break;
      }
      case 'setDriver': {
        const val = typeof command.value === 'boolean' ? (command.value ? 1 : 0) : Number(command.value);
        if (Number.isFinite(val)) {
          if (artwork) artwork.setDriver(command.driver, val);
          else pendingDrivers[command.driver] = val;
          renderOnce(0);
        }
        break;
      }
      case 'fireCue': {
        const cueId =
          typeof command.cueId === 'string'
            ? command.cueId
            : 'cue' in command && typeof (command as { cue?: unknown }).cue === 'string'
              ? (command as { cue: string }).cue
              : null;
        if (cueId) {
          artwork?.fireCue(cueId);
          renderOnce(0);
        }
        break;
      }
      case 'setControl': {
        setControl(command.controlId, command.value);
        break;
      }
      case 'goToScene': {
        let targetSceneId: string | null = null;
        if ('scene' in command && typeof (command as { scene?: unknown }).scene === 'string') {
          targetSceneId = (command as { scene: string }).scene;
        } else if (typeof command.sceneIndex === 'number' && loadedMod?.manifest.presets) {
          const presetIds = Object.keys(loadedMod.manifest.presets);
          targetSceneId = presetIds[command.sceneIndex] ?? null;
        }
        if (targetSceneId) {
          activeSceneId = targetSceneId;
          artwork?.goToScene(targetSceneId);
          renderOnce(0);
        }
        break;
      }
      default:
        break;
    }
  };

  const captureFrame: NonNullable<StageHost['captureFrame']> = async (opts) => {
    await ensureInitialized();
    if (typeof opts?.time === 'number' && Number.isFinite(opts.time)) {
      elapsedSecs = Math.max(0, opts.time);
      artwork?.setTime(elapsedSecs);
    }
    renderOnce(0);
    const surf = surfaces.get(activeSurfaceId) ?? surfaces.values().next().value;
    if (!surf) return null;
    const fmt = opts?.format === 'webp' ? 'webp' : 'png';
    const dataUrl =
      surf.glRenderer?.captureDataUrl(fmt) ??
      (surf.canvas.width > 0 && surf.canvas.height > 0
        ? (() => {
            try {
              return surf.canvas.toDataURL(fmt === 'webp' ? 'image/webp' : 'image/png');
            } catch {
              return null;
            }
          })()
        : null);
    if (!dataUrl) return null;
    return {
      dataUrl,
      width: surf.canvas.width || surf.width,
      height: surf.canvas.height || surf.height,
      format: fmt,
    };
  };

  const authoring: AuthoringHost = {
    setParam: (paramId, value) => {
      applyParamValue(paramId, value);
      emitInspector();
      renderOnce(0);
    },
    toggleParamLock: (paramId) => {
      if (lockedParams.has(paramId)) lockedParams.delete(paramId);
      else lockedParams.add(paramId);
      emitInspector();
    },
    rollParams: (mode = 'sweet_only') => {
      invokeAction('roll', { mode });
    },
    applyPreset: (presetId) => {
      const preset = loadedMod?.manifest.presets?.[presetId];
      if (!preset?.values) return;
      for (const [k, v] of Object.entries(preset.values)) {
        applyParamValue(k, v);
      }
      emitInspector();
      renderOnce(0);
    },
    setDemoSample: (sample) => {
      activeSample = sample as DemoSourceSample;
      for (const surf of surfaces.values()) {
        bindDemoMedia(surf.wgpuRenderer ?? surf.glRenderer);
      }
      renderOnce(0);
    },
    exportBundle: () => {
      const bundleJson = JSON.stringify(
        activeBundle ?? (loadedMod ? buildInlineSkinBundle(loadedMod) : { format: 'dotwork.bundle', version: 3 }),
      );
      emit({
        kind: 'bundleExported',
        ok: true,
        bundleJson,
        filename: `${options.moduleId}.dotwork`,
      } as unknown as RendererFact);
    },
    attachCanvasElement: (canvasId, canvas) => {
      attachCanvas(canvasId, canvas, null);
    },
    attachSurfaceElement: (surfaceId, container) => {
      if (!container) {
        attachCanvas(surfaceId, null, null);
        return;
      }
      const doc = container.ownerDocument;
      const canvas = doc.createElement('canvas');
      canvas.style.width = '100%';
      canvas.style.height = '100%';
      canvas.style.display = 'block';
      canvas.style.borderRadius = 'inherit';
      container.appendChild(canvas);
      attachCanvas(surfaceId, canvas, container);
    },
  };

  void calm;
  void activeSceneId;
  void frames;
  void frameIndex;

  return {
    send,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    applyDocument,
    setControl,
    invokeAction,
    captureFrame,
    authoring,
    dispose() {
      if (disposed) return;
      disposed = true;
      if (typeof document !== 'undefined' && typeof document.removeEventListener === 'function') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
      if (rafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      for (const surf of surfaces.values()) {
        surf.glRenderer?.dispose();
        surf.wgpuRenderer?.dispose();
        surf.posterEngine?.dispose?.();
        if (surf.ownedContainer && surf.canvas.parentElement === surf.ownedContainer) {
          surf.canvas.remove();
        }
      }
      surfaces.clear();
      artwork?.free();
      artwork = null;
      listeners.clear();
    },
  };
}
