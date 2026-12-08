// `engines/shader`: pure, zero-JSON binary `FrameArena` engine for compiled `.dotwork` shader skins.
//
// Backed by `@dotwork/render-host/player-wasm` (`pkg-player` WASM — `WasmDotworkPlayer` only):
//   1. Native WebGPU (`webgpu.ts`) when `navigator.gpu` is available and every pass ships WGSL.
//   2. Direct WebGL2 (`gl.ts` `renderArena` with `gl.bufferSubData`) fallback.
// Zero legacy `ReaderPlayer`, zero `particle-shapes`, zero `brushwork` overhead.

import {
  loadPlayerWasm,
  PlayerWasmArtwork,
  type ArtworkFramePlan,
  type ReaderClock,
  type ReaderTransition,
} from '@dotwork/render-host/player-wasm';
import {
  acquireWebGPU,
  buildGraph,
  GraphRenderer,
  WebGpuRenderer,
  type PassGraph,
} from '@dotwork/render-host/gpu';
import { slotAssets } from '../bundle.ts';
import type { Control } from '../clock.ts';
import { DotworkError } from '../types.ts';
import type { CreateEngine, EngineContext, EngineSession, FrameSize, LiveMedia } from './types.ts';

type Ctx2D = CanvasRenderingContext2D;

const NATIVE_TRANSITION: ReaderTransition = { duration_secs: 0.55, curve: 'spring(0)', mode: 'auto' };

async function decodeImage(bytes: Uint8Array, mime: string): Promise<LiveMedia> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const blob = new Blob([copy.buffer], { type: mime });
  if (typeof createImageBitmap === 'function') return createImageBitmap(blob);
  const img = new Image();
  const objUrl = URL.createObjectURL(blob);
  try {
    img.src = objUrl;
    await img.decode();
    return img;
  } finally {
    URL.revokeObjectURL(objUrl);
  }
}

function patchModulesMap(
  mods: Record<string, Record<string, unknown>> | undefined,
): Record<string, Record<string, unknown>> | null {
  if (!mods || typeof mods !== 'object') return null;
  let patched: Record<string, Record<string, unknown>> | null = null;
  for (const [modId, mod] of Object.entries(mods)) {
    const transitions = mod?.transitions;
    if (!Array.isArray(transitions)) continue;
    let changed = false;
    const nextTransitions = transitions.map((tr) => {
      if (!tr || typeof tr !== 'object') return tr;
      const obj = tr as Record<string, unknown>;
      const motion = obj.motion as Record<string, unknown> | undefined;
      if (motion && typeof motion === 'object' && motion.kind !== 'spring') {
        changed = true;
        const { motion: _drop, ...rest } = obj;
        if (motion.kind === 'curve') {
          if (rest.duration == null && typeof motion.duration === 'number') {
            rest.duration = motion.duration;
          }
          if (rest.curve == null && typeof motion.curve === 'string') {
            rest.curve = motion.curve;
          }
        } else if (motion.kind === 'cut') {
          if (rest.duration == null) rest.duration = 0;
        }
        return rest;
      }
      return tr;
    });
    if (changed) {
      patched ??= { ...mods };
      patched[modId] = { ...mod, transitions: nextTransitions };
    }
  }
  return patched;
}

/**
 * `dotwork-schema` preserves authored `motion: { kind: "curve" | "cut" }` alongside top-level
 * `(duration, curve)` on lowered transitions. Normalize both `bundle.skin.modules` (v3 bundles)
 * and `bundle.modules` so older WASM builds execute curve/cut transitions identically to native.
 */
function serializeBundleForWasmEvaluator(bundle: EngineContext['bundle']): string {
  const raw = bundle as unknown as Record<string, unknown>;
  const topMods = patchModulesMap(raw.modules as Record<string, Record<string, unknown>> | undefined);
  const skinObj = raw.skin as Record<string, unknown> | undefined;
  const skinMods = patchModulesMap(
    skinObj?.modules as Record<string, Record<string, unknown>> | undefined,
  );
  if (!topMods && !skinMods) return JSON.stringify(bundle);
  return JSON.stringify({
    ...raw,
    ...(topMods ? { modules: topMods } : {}),
    ...(skinMods && skinObj ? { skin: { ...skinObj, modules: skinMods } } : {}),
  });
}

export const createShaderEngine: CreateEngine = async (ctx: EngineContext) => {
  await loadPlayerWasm(ctx.readerWasm);
  const b = ctx.bundle;
  const bundleJson = serializeBundleForWasmEvaluator(b);
  const graph: PassGraph | null = buildGraph(b);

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

  return {
    kind: 'wgsl',
    stateful: graph?.stateful ?? false,
    async createSession({ offscreen }): Promise<EngineSession> {
      const artwork = new PlayerWasmArtwork(bundleJson, { capabilities: ['wgsl'], sweetGuard: true });
      const canvas = document.createElement('canvas');
      canvas.style.cssText = 'display:block;width:100%;height:100%';

      let wgpu: WebGpuRenderer | null = null;
      let glRenderer: GraphRenderer | null = null;
      let out: Ctx2D | null = null;
      let framePlan: ArtworkFramePlan;
      let backend: 'webgpu' | 'webgl2' = 'webgl2';

      try {
        if (!offscreen) {
          const gpu = await acquireWebGPU();
          if (gpu) {
            artwork.openFramePlan(-1, gpu.alignment);
            const candidatePlan = artwork.framePlan();
            wgpu = await WebGpuRenderer.create(b, candidatePlan, canvas, gpu, {
              transparent: Boolean(ctx.transparent),
            });
            if (wgpu) {
              framePlan = candidatePlan;
              backend = 'webgpu';
            }
          }
        }

        if (!wgpu) {
          if (!graph) {
            artwork.free();
            throw new DotworkError('engine', 'This skin has no compiled WGSL or GLSL ES 300 shader.');
          }
          artwork.openFramePlan(1, 256);
          framePlan = artwork.framePlan();
          glRenderer = new GraphRenderer(graph, offscreen ? null : canvas, Boolean(ctx.transparent));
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
      let sessionDisposed = false;
      const ownedSlotBitmaps = new Map<string, ImageBitmap>();
      const closeOwnedSlotBitmap = (slotId: string) => {
        const prev = ownedSlotBitmaps.get(slotId);
        if (prev) {
          prev.close();
          ownedSlotBitmaps.delete(slotId);
        }
      };

      const session: EngineSession = {
        element: canvas,
        backend,
        apply(control: Control) {
          if (sessionDisposed) return;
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
                      (img) => {
                        if (sessionDisposed) {
                          if (typeof ImageBitmap !== 'undefined' && img instanceof ImageBitmap) img.close();
                          return;
                        }
                        closeOwnedSlotBitmap(control.id);
                        if (typeof ImageBitmap !== 'undefined' && img instanceof ImageBitmap) {
                          ownedSlotBitmaps.set(control.id, img);
                        }
                        session.setMedia!(control.id, img);
                      },
                      (error) => {
                        if (!sessionDisposed) ctx.emit({ type: 'error', error });
                      },
                    );
                  break;
                }
                if (v.kind === 'clear') {
                  closeOwnedSlotBitmap(control.id);
                  session.setMedia!(control.id, null);
                }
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
          if (sessionDisposed) return;
          sessionDisposed = true;
          for (const bmp of ownedSlotBitmaps.values()) bmp.close();
          ownedSlotBitmaps.clear();
          wgpu?.dispose();
          glRenderer?.dispose();
          artwork.free();
        },
      };

      return session;
    },
    dispose() {
      for (const m of images.values()) if (typeof ImageBitmap !== 'undefined' && m instanceof ImageBitmap) m.close();
      images.clear();
    },
  };
};
