// `engines/legacy-canvas`: lazy-loaded fallback for single-node skins without compiled WGSL/GLSL
// shaders (`poster`, `riso`, `pop`), evaluated through `ReaderPlayer` (`pkg-reader`).

import {
  loadReader,
  ReaderPlayer,
  resolveBlendedPass,
  seedToVec4,
  type CanvasEngine,
  type ReaderClock,
  type ReaderTransition,
  type RenderPlan,
} from '@dotwork/render-host/reader';
import { slotAssets, toPublished, type DotworkBundleJson, type SlotInputJson } from '../bundle.ts';
import { crossedCues, type Control } from '../clock.ts';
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
  img.src = URL.createObjectURL(blob);
  await img.decode();
  return img;
}

async function legacyCanvasEngine(b: DotworkBundleJson, canvas: HTMLCanvasElement): Promise<CanvasEngine> {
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

export const createLegacyCanvasEngine: CreateEngine = async (ctx: EngineContext) => {
  await loadReader(ctx.readerWasm);
  const b = ctx.bundle;
  const doc = b.skin.document;
  const readerJson = JSON.stringify(toPublished(b).bundle);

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

  return {
    kind: 'wgsl',
    stateful: false,
    async createSession({ offscreen }): Promise<EngineSession> {
      const reader = new ReaderPlayer(readerJson);
      const canvas = document.createElement('canvas');
      canvas.style.cssText = 'display:block;width:100%;height:100%';
      const legacyCanvas = document.createElement('canvas');
      let legacy: CanvasEngine;
      try {
        legacy = await legacyCanvasEngine(b, legacyCanvas);
      } catch (err) {
        reader.free();
        throw err;
      }
      const out = canvas.getContext('2d') as Ctx2D;
      const media = new Map<string, LiveMedia | null>(images);
      const drivers = new Map<string, number>();
      let lastPlan: RenderPlan | null = null;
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
        backend: 'canvas2d',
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
          const pass = resolveBlendedPass(plan);
          if (pass) {
            const source = media.get('source') as HTMLImageElement | HTMLCanvasElement | null | undefined;
            const mask = media.get('mask') as HTMLImageElement | HTMLCanvasElement | null | undefined;
            legacy.render({ plan, pass, width: size.width, height: size.height, source: source ?? null, mask: mask ?? null });
            if (canvas.width !== size.width || canvas.height !== size.height) {
              canvas.width = size.width;
              canvas.height = size.height;
            }
            out.clearRect(0, 0, size.width, size.height);
            out.drawImage(legacyCanvas, 0, 0, size.width, size.height);
          }
          if (!offscreen && plan.active_scene) ctx.emit({ type: 'scene', id: plan.active_scene });
          return { animate: plan.schedule?.schedule === 'animate', plan };
        },
        setMedia(slot: string, m: LiveMedia | null) {
          media.set(slot, m);
        },
        async capture(size, clock, type = 'image/png', quality) {
          session.frame(size, clock);
          return new Promise<Blob>((resolve, reject) =>
            canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new DotworkError('engine', 'The frame could not be encoded.'))), type, quality),
          );
        },
        dispose() {
          legacy.dispose?.();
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
    },
    dispose() {
      for (const m of images.values()) if (typeof ImageBitmap !== 'undefined' && m instanceof ImageBitmap) m.close();
      images.clear();
    },
  };
};
