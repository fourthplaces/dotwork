// `engines/wgsl`: compiled shader skins (`sandboxed-gpu`).
//
// Hot path uses `ArtworkPlayer` (Rust WASM binary `FrameArena` — zero JSON serialization per frame,
// exact same byte layout as native Metal iOS/macOS):
//   1. Native WebGPU (`webgpu.ts`) when `navigator.gpu` is available and every pass ships WGSL
//      (async non-blocking pipeline compilation, zero ANGLE, single `queue.writeBuffer` DMA).
//   2. Direct WebGL2 (`gl.ts` `renderArena`) fallback with `gl.bufferSubData` directly from WASM memory.
//   3. Legacy single-node skins without compiled shaders (`poster`, `riso`, `pop`) fall back cleanly
//      to `ReaderPlayer` + dynamic canvas engine imports.

import {
  ArtworkPlayer,
  loadReader,
  ReaderPlayer,
  resolveBlendedPass,
  seedToVec4,
  type ArtworkFramePlan,
  type CanvasEngine,
  type ReaderClock,
  type ReaderTransition,
  type RenderPlan,
} from '@dotwork/render-host/reader';
import { slotAssets, toPublished, type DotworkBundleJson, type SlotInputJson } from '../bundle.ts';
import { crossedCues, type Control } from '../clock.ts';
import { DotworkError } from '../types.ts';
import { buildGraph, GraphRenderer, type PassGraph } from './gl.ts';
import { acquireWebGPU, WebGpuRenderer } from './webgpu.ts';
import type { CreateEngine, EngineContext, EngineSession, FrameSize, LiveMedia } from './types.ts';

type Ctx2D = CanvasRenderingContext2D;

const NATIVE_TRANSITION: ReaderTransition = { duration_secs: 0.55, curve: 'spring(0)', mode: 'auto' };

async function decodeImage(bytes: Uint8Array, mime: string): Promise<LiveMedia> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const blob = new Blob([copy.buffer], { type: mime });
  if (typeof createImageBitmap === 'function') return createImageBitmap(blob);
  const img = new Image();
  img.src = URL.createObjectURL(blob);
  await img.decode();
  return img;
}

async function legacyEngine(b: DotworkBundleJson, canvas: HTMLCanvasElement): Promise<CanvasEngine> {
  const doc = b.skin.document;
  const node = doc.nodes.find((n) => n.id === doc.output.node) ?? doc.nodes[0];
  const manifest = node ? b.skin.modules?.[node.module] : undefined;
  if (!manifest || doc.nodes.length !== 1) {
    throw new DotworkError('engine', 'This skin has passes without a compiled shader, which the web player needs.');
  }
  if (manifest.targets?.some((t) => t.backend === 'plugin' && t.runtime === 'poster-canvas/v1')) {
    return (await import('@dotwork/render-host/engines/poster')).createPosterCanvasEngine(canvas);
  }
  if (manifest.stages?.includes('separation')) {
    return (await import('@dotwork/render-host/engines/riso')).createRisoCanvasEngine(canvas, seedToVec4);
  }
  return (await import('@dotwork/render-host/engines/pop')).createPopCanvasEngine(canvas, seedToVec4);
}

export const createEngine: CreateEngine = async (ctx: EngineContext) => {
  await loadReader(ctx.readerWasm);
  const b = ctx.bundle;
  const doc = b.skin.document;
  const bundleJson = JSON.stringify(b);
  const readerJson = JSON.stringify(toPublished(b).bundle);
  const graph: PassGraph | null = buildGraph(b);

  // Media slots' bundled images (the config's fill, else the slot's fallback), decoded once.
  const images = new Map<string, LiveMedia>();
  await Promise.all(
    Object.entries(slotAssets(b)).map(async ([slot, key]) => {
      const asset = ctx.loaded.assets[key]!;
      images.set(slot, await decodeImage(await ctx.loaded.load(key, ctx.signal), asset.mimeType));
    }),
  );

  const config = b.config ?? {};
  const transition: ReaderTransition = {
    ...NATIVE_TRANSITION,
    ...(typeof config.transition?.duration === 'number' ? { duration_secs: config.transition.duration } : {}),
    ...(typeof config.transition?.curve === 'string' ? { curve: config.transition.curve } : {}),
  };
  const cues = (doc.cues ?? []) as Array<{ id: string; at_progress?: number | null; crossing?: string | null; action?: { node?: string; input?: string } }>;
  const scenes = new Set((doc.scenes ?? []).map((s) => String((s as { id: unknown }).id)));

  // Fast binary FrameArena path for compiled GPU shader bundles (WebGPU primary -> WebGL2 fallback).
  const createArenaSession = async (offscreen: boolean): Promise<EngineSession | null> => {
    let artwork: ArtworkPlayer;
    try {
      artwork = new ArtworkPlayer(bundleJson, { capabilities: ['wgsl'], sweetGuard: true });
    } catch {
      return null;
    }

    const canvas = document.createElement('canvas');
    canvas.style.cssText = 'display:block;width:100%;height:100%';

    let wgpu: WebGpuRenderer | null = null;
    let glRenderer: GraphRenderer | null = null;
    let out: Ctx2D | null = null;
    let framePlan: ArtworkFramePlan;
    let backend: 'webgpu' | 'webgl2' = 'webgl2';

    try {
      // 1) Try native WebGPU first on live canvases (async non-blocking pipeline compilation, zero ANGLE).
      if (!offscreen) {
        const gpu = await acquireWebGPU();
        if (gpu) {
          artwork.openFramePlan(-1, gpu.alignment);
          const candidatePlan = artwork.framePlan();
          wgpu = await WebGpuRenderer.create(b, candidatePlan, canvas, gpu);
          if (wgpu) {
            framePlan = candidatePlan;
            backend = 'webgpu';
          }
        }
      }

      // 2) Fall back cleanly to direct WebGL2 reading the same binary FrameArena.
      if (!wgpu) {
        if (!graph) {
          artwork.free();
          return null;
        }
        artwork.openFramePlan(1, 256);
        framePlan = artwork.framePlan();
        glRenderer = new GraphRenderer(graph, offscreen ? null : canvas);
        out = glRenderer.isDirect ? null : (canvas.getContext('2d') as Ctx2D);
        backend = 'webgl2';
      }
    } catch (err) {
      artwork.free();
      throw err;
    }

    for (const [slot, m] of images) {
      wgpu?.setMedia(slot, m);
      glRenderer?.setMedia(slot, m);
    }

    let stopAtPass: string | null = null;
    let lastW = -1;
    let lastH = -1;
    let lastDpr = -1;
    let eventsPending = true;

    const session: EngineSession = {
      element: canvas,
      backend,
      apply(control: Control) {
        eventsPending = true;
        try {
          switch (control.kind) {
            case 'param':
              if (typeof control.value === 'number') artwork.setParamNumber(control.id, control.value);
              else artwork.setParamJson(control.id, JSON.stringify(control.value));
              break;
            case 'role':
              artwork.setRole(control.role, control.color);
              break;
            case 'slot': {
              const v = control.value;
              if (v.kind === 'asset' && ctx.loaded.assets[v.hash]) {
                ctx.loaded
                  .load(v.hash, ctx.signal)
                  .then((bytes) => decodeImage(bytes, ctx.loaded.assets[v.hash]!.mimeType))
                  .then(
                    (img) => session.setMedia!(control.id, img),
                    (error) => ctx.emit({ type: 'error', error }),
                  );
                break;
              }
              if (v.kind === 'clear') session.setMedia!(control.id, null);
              artwork.setSlotJson(control.id, JSON.stringify(v));
              break;
            }
            case 'scene': {
              const merged = control.transition ? { ...transition, ...control.transition } : transition;
              artwork.goToScene(control.id, JSON.stringify(merged));
              break;
            }
            case 'state':
              artwork.setStatesJson(JSON.stringify({ [control.layer]: control.state }));
              break;
            case 'cue':
              artwork.fireCue(control.id);
              break;
            case 'driver':
              artwork.setDriver(control.id, typeof control.value === 'boolean' ? (control.value ? 1 : 0) : control.value);
              break;
            case 'roll':
              artwork.rollJson(control.seed, control.mode);
              break;
            case 'playing':
              if (control.value) artwork.play();
              else artwork.pause();
              break;
            case 'calm':
              artwork.setCalm(control.value);
              break;
            default:
              break;
          }
        } catch (error) {
          ctx.emit({ type: 'error', error });
        }
      },
      frame(size: FrameSize, clock: ReaderClock) {
        const wPts = size.width / size.dpr;
        const hPts = size.height / size.dpr;
        if (wPts !== lastW || hPts !== lastH || size.dpr !== lastDpr) {
          artwork.setSurface(wPts, hPts, size.dpr, size.mmPerPx ?? undefined);
          lastW = wPts;
          lastH = hPts;
          lastDpr = size.dpr;
        }
        artwork.setTime(clock.transition_secs);
        // Zero-JSON binary evaluation directly into WASM linear memory!
        artwork.evalFrame();
        const arena = artwork.arenaView();
        const status = artwork.statusView();

        if (wgpu) {
          wgpu.renderArena(arena, status, size, stopAtPass);
        } else if (glRenderer) {
          glRenderer.renderArena(arena, status, framePlan!, size, out, stopAtPass);
        }

        if (!offscreen && eventsPending) {
          const evs = artwork.takeEvents();
          for (const ev of evs) {
            if (ev.kind === 'cue') ctx.emit({ type: 'cue', id: ev.id, source: ev.source });
            else if (ev.kind === 'scene') ctx.emit({ type: 'scene', id: ev.id });
          }
          eventsPending = false;
        }

        const hz = artwork.frameRate();
        return {
          animate: hz > 0 || !!wgpu?.hasLiveMedia || !!glRenderer?.hasLiveMedia,
          plan: null,
        };
      },
      setMedia(slot: string, m: LiveMedia | null) {
        wgpu?.setMedia(slot, m);
        glRenderer?.setMedia(slot, m);
      },
      setStopAtPass(passId: string | null) {
        stopAtPass = passId;
      },
      async capture(size, clock, type = 'image/png', quality) {
        session.frame(size, clock);
        return new Promise<Blob>((resolve, reject) =>
          canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new DotworkError('engine', 'The frame could not be encoded.'))), type, quality),
        );
      },
      dispose() {
        wgpu?.dispose();
        glRenderer?.dispose();
        artwork.free();
      },
    };

    return session;
  };

  // Legacy path (`ReaderPlayer` + canvas engines) for single-node skins without compiled shaders.
  const createLegacySession = async (offscreen: boolean): Promise<EngineSession> => {
    const reader = new ReaderPlayer(readerJson);
    const canvas = document.createElement('canvas');
    canvas.style.cssText = 'display:block;width:100%;height:100%';
    let renderer: GraphRenderer | null = null;
    let legacy: CanvasEngine | null = null;
    let legacyCanvas: HTMLCanvasElement | null = null;
    try {
      if (graph) renderer = new GraphRenderer(graph, offscreen ? null : canvas);
      else {
        legacyCanvas = document.createElement('canvas');
        legacy = await legacyEngine(b, legacyCanvas);
      }
    } catch (err) {
      reader.free();
      throw err;
    }
    const out = renderer?.isDirect ? null : (canvas.getContext('2d') as Ctx2D);
    const media = new Map<string, LiveMedia | null>(images);
    for (const [slot, m] of images) renderer?.setMedia(slot, m);
    const drivers = new Map<string, number>();
    let lastPlan: RenderPlan | null = null;
    let stopAtPass: string | null = null;
    let frameIndex = 0;
    let lastSize: FrameSize = { width: 64, height: 64, dpr: 1, mmPerPx: null };
    const viewport = (s: FrameSize) => ({ width: s.width, height: s.height, backing_scale: s.dpr, mm_per_px: s.mmPerPx });

    const setSlot = (id: string, value: SlotInputJson) => {
      if (value.kind === 'asset' || value.kind === 'clear') {
        const key = value.kind === 'asset' ? value.hash : null;
        if (key && ctx.loaded.assets[key]) {
          ctx.loaded.load(key, ctx.signal).then((bytes) => decodeImage(bytes, ctx.loaded.assets[key]!.mimeType)).then(
            (img) => session.setMedia!(id, img),
            (error) => ctx.emit({ type: 'error', error }),
          );
          return;
        }
        if (value.kind === 'clear') session.setMedia!(id, null);
      }
      reader.setInput(id, value);
    };

    const goToState = (node: string, layer: string, state: string, clock: ReaderClock) => {
      const scene = `state-${layer}-${state}`;
      if (scenes.has(scene)) {
        reader.goToScene(scene, transition, clock);
        return;
      }
      const current = (lastPlan ?? reader.tick(viewport(lastSize), clock)).passes.find((p) => p.node_id === node)?.layers?.[layer]?.state;
      if (current === state) return;
      const module = b.skin.modules?.[doc.nodes.find((n) => n.id === node)?.module ?? ''];
      const when = module?.transitions?.find((t) => t.to === state && (t.layer ?? layer) === layer && (!current || t.from === current))?.when;
      const cue = when ? cues.find((c) => c.action?.input === when && (c.action.node ?? node) === node) : undefined;
      if (!cue) throw new DotworkError('unknown-id', `Layer "${layer}" has no way to state "${state}".`);
      reader.fireCue(cue.id, clock);
    };

    const session: EngineSession = {
      element: canvas,
      backend: renderer ? 'webgl2' : 'canvas2d',
      apply(control: Control, clock: ReaderClock) {
        switch (control.kind) {
          case 'param': reader.setPublicParam(control.id, control.value); break;
          case 'role': reader.setRoleColor(control.role, control.color); break;
          case 'slot': setSlot(control.id, control.value); break;
          case 'scene': reader.goToScene(control.id, control.transition ? { ...transition, ...control.transition } : transition, clock); break;
          case 'state': goToState(control.node, control.layer, control.state, clock); break;
          case 'cue': reader.fireCue(control.id, clock); break;
          case 'driver': {
            reader.setDriver(control.id, control.value, clock);
            if (typeof control.value === 'number' && control.id !== 'aspect') {
              const prev = drivers.get(control.id) ?? 0;
              drivers.set(control.id, control.value);
              for (const id of crossedCues(cues, prev, control.value)) {
                reader.fireCue(id, clock);
                if (!offscreen) ctx.emit({ type: 'cue', id, source: 'crossing' });
              }
            }
            break;
          }
          case 'roll': reader.roll(control.seed, control.mode, 'respect_locks', config.locks ?? []); break;
          case 'reset': reader.resetSim(); break;
          default: break;
        }
        lastPlan = null;
      },
      frame(size: FrameSize, clock: ReaderClock) {
        lastSize = size;
        const plan = reader.tick(viewport(size), clock);
        lastPlan = plan;
        if (renderer) renderer.render(plan, size, frameIndex++, out, stopAtPass);
        else if (legacy && legacyCanvas) {
          const pass = resolveBlendedPass(plan);
          if (pass) {
            const source = media.get('source') as HTMLImageElement | HTMLCanvasElement | null | undefined;
            const mask = media.get('mask') as HTMLImageElement | HTMLCanvasElement | null | undefined;
            legacy.render({ plan, pass, width: size.width, height: size.height, source: source ?? null, mask: mask ?? null });
            if (canvas.width !== size.width || canvas.height !== size.height) {
              canvas.width = size.width;
              canvas.height = size.height;
            }
            if (out) {
              out.clearRect(0, 0, size.width, size.height);
              out.drawImage(legacyCanvas, 0, 0, size.width, size.height);
            }
          }
        }
        if (!offscreen && plan.active_scene) ctx.emit({ type: 'scene', id: plan.active_scene });
        return { animate: plan.schedule?.schedule === 'animate' || !!renderer?.hasLiveMedia, plan };
      },
      setMedia(slot: string, m: LiveMedia | null) {
        media.set(slot, m);
        renderer?.setMedia(slot, m);
      },
      setStopAtPass(passId: string | null) {
        stopAtPass = passId;
      },
      async capture(size, clock, type = 'image/png', quality) {
        session.frame(size, clock);
        return new Promise<Blob>((resolve, reject) =>
          canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new DotworkError('engine', 'The frame could not be encoded.'))), type, quality),
        );
      },
      dispose() {
        renderer?.dispose();
        legacy?.dispose?.();
        reader.free();
      },
    };

    const zero: ReaderClock = { transition_secs: 0, cue_clock: { mode: 'paused', secs: 0 }, ambient_secs: 0, since_last_input_secs: 0, calm: false };
    for (const [id, input] of Object.entries(config.slots ?? {})) setSlot(id, input);
    if (config.scene) reader.goToScene(config.scene, { mode: 'cut' }, zero);
    for (const [node, layers] of Object.entries(config.states ?? {})) {
      for (const [layer, state] of Object.entries(layers)) goToState(node, layer, state, zero);
    }
    return session;
  };

  const hasCompiledShaders = Object.keys(b.baked?.shaders ?? {}).length > 0;

  return {
    kind: 'wgsl',
    stateful: graph?.stateful ?? false,
    async createSession({ offscreen }) {
      if (hasCompiledShaders) {
        const arenaSession = await createArenaSession(offscreen);
        if (arenaSession) return arenaSession;
      }
      return createLegacySession(offscreen);
    },
    dispose() {
      for (const m of images.values()) if (typeof ImageBitmap !== 'undefined' && m instanceof ImageBitmap) m.close();
      images.clear();
    },
  };
};
