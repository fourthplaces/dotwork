// `engines/brushwork`: a Brushwork book on the real particle host (`@dotwork/particle-host`
// `createMainStageHost`), with its defaults: the `brushed` look, `DEFAULT_STYLE_KNOBS` and the host's
// own default transition (Fluid Wind). The host's clock is the player's: it stays paused and each
// player frame seeks to the tick the session's controls and ambient time give (60 ticks a second;
// a scroll driver sets the tick to `u * 360`; a cue adds 8), so a frame at a time is a replay.
//
// A bundle with compiled `portableGpu` passes plays on the Rust engine (`pkg-brushwork`) instead,
// but only when every visible book-level plane has a painted stand-in there (the portable renderer
// draws no plane images; see `brushworkPlayback.ts`). Without any GPU, or when its WebAssembly cannot
// load, it falls back to the JS host.

import { createMainStageHost, DEFAULT_STYLE_KNOBS, type BookDocument, type RendererFact, type StyleKnobs } from '@dotwork/particle-host';
import {
  applyBrushworkPreviewPatch,
  clearBrushworkPreviewPatch,
  createBrushworkWasmEngine,
  loadBrushworkWasm,
  viewBrushworkInstances,
  viewBrushworkParams,
  type BrushworkEntityPreviewPatch,
  type WasmBrushworkEngine,
} from '@dotwork/particle-host/brushwork-wasm';
import {
  PortableGpuWebGL2Runner,
  PortableGpuWebGPURunner,
  type PortableGpuPassSpec,
} from '@dotwork/render-host/gpu';
import type { ReaderClock } from '@dotwork/render-host/player-wasm';
import { bookFromRecipe } from '../bundle.ts';
import type { Control } from '../clock.ts';
import { decodeDwptPainting, isDwptRef } from '../dwpt.ts';
import { DotworkError } from '../types.ts';
import {
  authoredPassages,
  createTransitionControl,
  hasInlinePlaneImagery,
  loadPortableRenderer,
  openPortableSession,
  PortableClockStepper,
  portablePlaneCoverage,
  shouldUsePortableBrushwork,
  withoutPaintedPlaneDuplicates,
} from './brushworkPlayback.ts';
import type { CreateEngine, Engine, EngineContext, EngineSession, FrameSize } from './types.ts';

type Box = { x?: number; y?: number; w?: number; h?: number; width?: number; height?: number };

/** The book for the JS host, and the plates whose image came from the bundle's own assets. */
async function resolveBook(ctx: EngineContext): Promise<{ book: BookDocument; bundledPlates: ReadonlySet<unknown> }> {
  let book = bookFromRecipe(ctx.bundle);
  if (!book) {
    const key = Object.keys(ctx.loaded.assets).find((k) => ctx.loaded.assets[k]!.mimeType.startsWith('application/json'));
    if (key) book = JSON.parse(new TextDecoder().decode(await ctx.loaded.load(key, ctx.signal))) as Record<string, unknown>;
  }
  if (!book || typeof book.entities !== 'object') throw new DotworkError('invalid-bundle', 'This Brushwork bundle carries no book.');
  // Backplates and paintings that name a bundled asset get a blob: URL for it.
  const backplates = Array.isArray(book.backplates) ? (book.backplates as Array<Record<string, unknown>>) : [];
  const bundledPlates = new Set<unknown>();
  const resolved = await Promise.all(
    backplates.map(async (plate) => {
      const ref = typeof plate.asset === 'string' ? plate.asset : typeof plate.imageUrl === 'string' ? plate.imageUrl : null;
      if (!ref || !ctx.loaded.assets[ref]) return plate;
      const out = { ...plate, imageUrl: await ctx.assetUrl(ref) };
      bundledPlates.add(out);
      return out;
    }),
  );
  // Decode any binary `.dwpt` v1 painting references directly into TypedArray paintings.
  let paintingsOut: Record<string, unknown> | undefined;
  const rawPaintings = book.paintings;
  if (rawPaintings && typeof rawPaintings === 'object' && !Array.isArray(rawPaintings)) {
    const entries = Object.entries(rawPaintings as Record<string, unknown>);
    if (entries.some(([, v]) => isDwptRef(v))) {
      paintingsOut = {};
      await Promise.all(
        entries.map(async ([key, val]) => {
          if (isDwptRef(val) && ctx.loaded.assets[val.asset]) {
            const bytes = await ctx.loaded.load(val.asset, ctx.signal);
            paintingsOut![key] = decodeDwptPainting(bytes);
          } else {
            paintingsOut![key] = val;
          }
        }),
      );
    }
  }
  const out = {
    ...book,
    ...(backplates.length ? { backplates: resolved } : {}),
    ...(paintingsOut ? { paintings: paintingsOut } : {}),
  } as BookDocument;
  return { book: out, bundledPlates };
}

interface PortableGpuPayload {
  maxInstances?: number;
  strideBytes?: number;
  passes?: PortableGpuPassSpec[];
}

function portableGpuOf(bundle: unknown): PortableGpuPayload | null {
  if (!bundle || typeof bundle !== 'object') return null;
  const pg = (bundle as { portableGpu?: unknown }).portableGpu;
  if (!pg || typeof pg !== 'object') return null;
  const passes = (pg as { passes?: unknown }).passes;
  if (!Array.isArray(passes) || passes.length === 0) return null;
  return pg as PortableGpuPayload;
}

async function loadDwptAssetMap(ctx: EngineContext, book: Record<string, unknown>): Promise<Map<string, Uint8Array>> {
  const out = new Map<string, Uint8Array>();
  const rawPaintings = book.paintings;
  if (!rawPaintings || typeof rawPaintings !== 'object' || Array.isArray(rawPaintings)) return out;
  await Promise.all(
    Object.values(rawPaintings as Record<string, unknown>).map(async (val) => {
      if (isDwptRef(val) && ctx.loaded.assets[val.asset] && !out.has(val.asset)) {
        out.set(val.asset, await ctx.loaded.load(val.asset, ctx.signal));
      }
    }),
  );
  return out;
}

export const createEngine: CreateEngine = async (ctx) => {
  const rawBook = bookFromRecipe(ctx.bundle);
  const pg = portableGpuOf(ctx.bundle);
  if (
    pg &&
    rawBook &&
    typeof WebAssembly !== 'undefined' &&
    shouldUsePortableBrushwork(ctx.bundle, rawBook, (key) => Boolean(ctx.loaded.assets[key]))
  ) {
    // A renderer that cannot load leaves the book on the JS host (warned), as before it existed.
    if (await loadPortableRenderer(() => loadBrushworkWasm(), ctx.signal)) {
      return createPortableEngine(ctx, rawBook, pg);
    }
  }
  return createJsEngine(ctx);
};

async function createPortableEngine(ctx: EngineContext, rawBook: Record<string, unknown>, pg: PortableGpuPayload): Promise<Engine> {
  const dwptAssets = await loadDwptAssetMap(ctx, rawBook);
  const effectiveBook =
    ctx.transparent && !rawBook['transparent'] ? { ...rawBook, transparent: true } : rawBook;
  const bookJson = JSON.stringify(effectiveBook);
  const maxInstances = pg.maxInstances ?? 65_536;
  const passes = pg.passes!;
  const config = ctx.bundle.config ?? {};
  const sceneIds = (ctx.bundle.skin.recipe?.scenes ?? []).map((s) => s.id);
  const docScenes = (ctx.bundle.skin.document.scenes ?? []).map((s) => String((s as { id: unknown }).id));
  const allSceneIds = sceneIds.length ? sceneIds : docScenes;
  const authored = authoredPassages(rawBook);
  const initialLookParams: Record<string, unknown> = {};
  for (const values of Object.values(config.params ?? {})) {
    for (const [k, v] of Object.entries(values)) {
      if (typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string') {
        initialLookParams[k] = v;
      }
    }
  }
  const rawCues =
    rawBook.cues && typeof rawBook.cues === 'object' && !Array.isArray(rawBook.cues)
      ? (rawBook.cues as Record<string, Record<string, unknown>>)
      : {};

  // No GPU at all: the JS host plays the book instead of a blank canvas.
  let jsEngine: Promise<Engine> | null = null;
  const jsFallback = () => (jsEngine ??= createJsEngine(ctx));

  const createSession = async ({ offscreen }: { offscreen: boolean }): Promise<EngineSession> => {
    const opened = await openPortableSession<
      HTMLCanvasElement,
      PortableGpuWebGPURunner | PortableGpuWebGL2Runner,
      WasmBrushworkEngine
    >({
      makeCanvas: () => {
        const canvas = document.createElement('canvas');
        canvas.style.cssText = 'display:block;width:100%;height:100%';
        return canvas;
      },
      createWebGpu: (canvas) => PortableGpuWebGPURunner.create(canvas, passes),
      createWebGl2: (canvas) => {
        const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, preserveDrawingBuffer: offscreen });
        if (!gl) return null;
        try {
          return new PortableGpuWebGL2Runner(gl, passes);
        } catch (err) {
          gl.getExtension('WEBGL_lose_context')?.loseContext();
          throw err;
        }
      },
      createEngine: () => createBrushworkWasmEngine(bookJson, dwptAssets, maxInstances),
    });
    if (!opened) return (await jsFallback()).createSession({ offscreen });
    if (opened.failures.length) {
      console.warn(`[dotwork/player] Brushwork is using ${opened.backend} after: ${opened.failures.join('; ')}`);
    }
    const { canvas, runner, engine, backend } = opened;
    const entityIds: string[] = (() => {
      try {
        const parsed = JSON.parse(engine.entityIdsJson());
        return Array.isArray(parsed) ? parsed.map(String) : [];
      } catch {
        return [];
      }
    })();
    const activeLookOverrides: Record<string, unknown> = {};
    const applyLookKey = (id: string, value: unknown) => {
      try {
        applyBrushworkPreviewPatch(engine, {
          replace: false,
          look: { ...activeLookOverrides, [id]: value },
        });
        activeLookOverrides[id] = value;
      } catch {
        // Ignore non-native/JS-only look keys on the portable GPU path.
      }
    };
    for (const [k, v] of Object.entries(initialLookParams)) {
      applyLookKey(k, v);
    }

    const frameUniformBuf = new ArrayBuffer(16);
    const frameUniformView = new Float32Array(frameUniformBuf);
    const frameUniformBytes = new Uint8Array(frameUniformBuf);
    let targetSceneId: string | undefined = config.scene ?? allSceneIds[0];
    let storyboardProgress: number | null = null;
    const stepper = new PortableClockStepper();
    const transitions = createTransitionControl(engine, authored);
    let instanceCount = 0;
    let stepTime = 0;
    let stepDt = 0;
    let lastPartsSig = '';
    let disposed = false;

    const onPointer = (ev: PointerEvent) => {
      const rect = canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const nx = (ev.clientX - rect.left) / rect.width;
      const ny = (ev.clientY - rect.top) / rect.height;
      engine.setPointer(nx, ny, ev.type !== 'pointerleave', (ev.buttons & 1) !== 0);
      stepper.invalidate();
    };
    if (!offscreen) {
      canvas.addEventListener('pointermove', onPointer);
      canvas.addEventListener('pointerdown', onPointer);
      canvas.addEventListener('pointerup', onPointer);
      canvas.addEventListener('pointerleave', onPointer);
    }

    const session: EngineSession = {
      element: canvas,
      backend,
      apply(control: Control, clock: ReaderClock) {
        switch (control.kind) {
          case 'scene':
            storyboardProgress = null;
            targetSceneId = control.id;
            transitions.scene(control.brushwork);
            // The passage runs on the transition clock from the moment it was asked for.
            stepper.anchor(clock);
            break;
          case 'role':
            try {
              engine.setRoleOverride(control.role, control.color ?? undefined);
              stepper.invalidate();
            } catch {
              // Ignore malformed role color on portable path.
            }
            break;
          case 'param':
            applyLookKey(control.id, control.value);
            stepper.invalidate();
            break;
          case 'highlight': {
            const keepSet = new Set(control.ids ?? []);
            const entities: Record<string, BrushworkEntityPreviewPatch> = {};
            for (const eid of entityIds) {
              if (keepSet.size === 0) {
                entities[eid] = { highlightKeep: false, highlightDim: false, highlightHide: false };
              } else if (keepSet.has(eid)) {
                entities[eid] = { highlightKeep: true, highlightDim: false, highlightHide: false };
              } else {
                entities[eid] = { highlightKeep: false, highlightDim: true, highlightHide: false };
              }
            }
            if (entityIds.length > 0) {
              try {
                applyBrushworkPreviewPatch(engine, { replace: false, entities });
                stepper.invalidate();
              } catch {
                // Ignore if entity list changed.
              }
            }
            break;
          }
          case 'cue': {
            const cueDef = rawCues[control.id];
            if (cueDef) {
              const target =
                typeof cueDef.scene === 'number'
                  ? allSceneIds[cueDef.scene]
                  : typeof cueDef.scene === 'string'
                    ? cueDef.scene
                    : undefined;
              if (target) {
                storyboardProgress = null;
                targetSceneId = target;
                transitions.scene(undefined);
                stepper.anchor(clock);
              }
            }
            if (!offscreen) {
              ctx.emit({ type: 'cue', id: control.id, source: 'host' });
            }
            break;
          }
          case 'driver':
            if (
              (control.id === 'storyboard' || control.id === 'scroll') &&
              typeof control.value === 'number'
            ) {
              storyboardProgress = Math.max(0, Math.min(1, control.value));
              stepper.invalidate();
            }
            break;
          case 'reset':
            storyboardProgress = null;
            for (const k of Object.keys(activeLookOverrides)) delete activeLookOverrides[k];
            engine.clearAllEntityOverrides();
            engine.clearRoleOverrides();
            clearBrushworkPreviewPatch(engine);
            transitions.reset();
            stepper.anchor(clock);
            break;
          default:
            break;
        }
      },
      frame(size: FrameSize, clock: ReaderClock) {
        const w = Math.max(1, Math.round(size.width));
        const h = Math.max(1, Math.round(size.height));
        if (canvas.width !== w || canvas.height !== h) {
          canvas.width = w;
          canvas.height = h;
        }
        const tick = stepper.next(clock, w, h);
        if (tick.step) {
          instanceCount = engine.step(
            tick.time,
            tick.dt,
            w,
            h,
            storyboardProgress === null ? targetSceneId : undefined,
            storyboardProgress ?? undefined,
            clock.calm,
          );
          stepTime = tick.time;
          stepDt = tick.dt;
          if (!offscreen) {
            try {
              const rawBounds = JSON.parse(engine.entityBoundsJson()) as Array<{
                id?: string;
                visible?: boolean;
                minX?: number;
                minY?: number;
                maxX?: number;
                maxY?: number;
              }>;
              const nextRects: Record<string, { x: number; y: number; width: number; height: number }> = {};
              const sigParts: string[] = [];
              for (const b of rawBounds) {
                if (!b?.id || !b.visible) continue;
                const x = (b.minX ?? 0) / w;
                const y = (b.minY ?? 0) / h;
                const width = Math.max(0, ((b.maxX ?? 0) - (b.minX ?? 0)) / w);
                const height = Math.max(0, ((b.maxY ?? 0) - (b.minY ?? 0)) / h);
                nextRects[b.id] = { x, y, width, height };
                sigParts.push(`${b.id}:${Math.round(x * 1000)},${Math.round(y * 1000)},${Math.round(width * 1000)},${Math.round(height * 1000)}`);
              }
              const sig = sigParts.join('|');
              if (sig !== lastPartsSig) {
                lastPartsSig = sig;
                ctx.emit({ type: 'parts', rects: nextRects });
              }
            } catch {
              // Ignore bounds parse errors on non-standard engines.
            }
          }
        }
        frameUniformView[0] = w;
        frameUniformView[1] = h;
        frameUniformView[2] = stepTime;
        frameUniformView[3] = stepDt;
        runner.draw(w, h, {
          frameUniformBytes,
          paramsUniformBytes: viewBrushworkParams(engine),
          instanceBytes: viewBrushworkInstances(engine, instanceCount),
          instanceCount,
        });
        return { animate: !clock.calm };
      },
      async capture(size, clock) {
        session.frame(size, clock);
        return await new Promise<Blob>((resolve, reject) => {
          canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('Failed to capture Brushwork canvas.'))), 'image/png');
        });
      },
      partAt(x: number, y: number) {
        const rect = canvas.getBoundingClientRect();
        const scaleX = rect.width > 0 ? canvas.width / rect.width : 1;
        const scaleY = rect.height > 0 ? canvas.height / rect.height : 1;
        return engine.pickEntity(x * scaleX, y * scaleY, 4) ?? null;
      },
      dispose() {
        if (disposed) return;
        disposed = true;
        if (!offscreen) {
          canvas.removeEventListener('pointermove', onPointer);
          canvas.removeEventListener('pointerdown', onPointer);
          canvas.removeEventListener('pointerup', onPointer);
          canvas.removeEventListener('pointerleave', onPointer);
        }
        runner.dispose();
        engine.free();
      },
    };
    return session;
  };

  return {
    kind: 'brushwork',
    stateful: false,
    createSession,
    dispose() {
      void jsEngine?.then((e) => e.dispose(), () => {});
    },
  };
}

async function createJsEngine(ctx: EngineContext): Promise<Engine> {
  const resolved = await resolveBook(ctx);
  // A packed book can hold a plane both as its image and as a painted stand-in of the same id: show
  // the image only, and only where it is really there (bundled or inline).
  const book = withoutPaintedPlaneDuplicates(
    resolved.book as unknown as Record<string, unknown>,
    (plate) => resolved.bundledPlates.has(plate) || hasInlinePlaneImagery(plate),
  ).book as unknown as BookDocument;
  const sceneIds = (ctx.bundle.skin.recipe?.scenes ?? []).map((s) => s.id);
  const docScenes = (ctx.bundle.skin.document.scenes ?? []).map((s) => String((s as { id: unknown }).id));
  const sceneIndex = (id: string) => {
    const i = sceneIds.indexOf(id);
    const j = i >= 0 ? i : docScenes.indexOf(id);
    if (j < 0) throw new DotworkError('unknown-id', `This book has no scene "${id}".`);
    return j;
  };
  const config = ctx.bundle.config ?? {};
  const knobs: StyleKnobs = { ...DEFAULT_STYLE_KNOBS };
  for (const values of Object.values(config.params ?? {})) {
    for (const [k, v] of Object.entries(values)) if (k in knobs && typeof v === 'number') knobs[k as keyof StyleKnobs] = v;
  }
  const look = typeof (book as Record<string, unknown>).look === 'string' ? String((book as Record<string, unknown>).look) : 'brushed';

  const isTransparent = Boolean(ctx.transparent || (book as Record<string, unknown>)['transparent']);

  const createSession = async ({ offscreen }: { offscreen: boolean }): Promise<EngineSession> => {
    const canvas = document.createElement('canvas');
    canvas.style.cssText = 'display:block;width:100%;height:100%';
    const host = createMainStageHost(canvas, { useGpuCard: true, transparent: isTransparent });
    const style = { look, knobs: { ...knobs } };
    let rects: Record<string, Box> = {};
    const captures = new Map<string, (url: string) => void>();
    let mounted: FrameSize | null = null;
    let base = 0;
    let ambientAtBase = 0;
    let storyboardProgress: number | null = null;
    let loaded = false;
    let pending: Array<() => void> = [];

    const unsubscribe = host.subscribe((fact: RendererFact) => {
      if (fact.kind === 'documentLoaded' || fact.kind === 'rectsUpdated') {
        rects = fact.rects as Record<string, Box>;
        if (!loaded && fact.kind === 'documentLoaded') {
          loaded = true;
          for (const run of pending) run();
          pending = [];
        }
        if (!offscreen) ctx.emit({ type: 'parts', rects: normalized(rects) });
      } else if (fact.kind === 'cueFired' && !offscreen) {
        ctx.emit({ type: 'cue', id: fact.cueId, source: fact.source === 'crossing' ? 'crossing' : 'host' });
      } else if (fact.kind === 'loadFailed') {
        ctx.emit({ type: 'error', error: new DotworkError('engine', fact.message) });
      } else if (fact.kind === 'loadProgress' && !offscreen) {
        ctx.emit({ type: 'progress', loaded: fact.value, total: 1 });
      } else if (fact.kind === 'outputCaptured') {
        captures.get(fact.requestId)?.(fact.dataUrl);
        captures.delete(fact.requestId);
      }
    });

    const whenLoaded = (run: () => void) => (loaded ? run() : pending.push(run));
    const first = config.scene ? sceneIndex(config.scene) : 0;

    const session: EngineSession = {
      element: canvas,
      apply(control: Control, clock: ReaderClock) {
        const tickNow = base + (clock.ambient_secs - ambientAtBase) * 60;
        switch (control.kind) {
          case 'param':
            if (control.id in style.knobs && typeof control.value === 'number') {
              style.knobs[control.id as keyof StyleKnobs] = control.value;
              host.send({ kind: 'setStyle', style: { ...style, knobs: { ...style.knobs } } });
            }
            break;
          case 'role':
            host.send({
              kind: 'applyControl',
              control: { kind: 'role', role: control.role, colour: control.color },
            });
            break;
          case 'scene': {
            storyboardProgress = null;
            const index = sceneIndex(control.id);
            const t = control.brushwork ?? {};
            whenLoaded(() => {
              if (typeof t.kind === 'string' && t.kind !== 'cut') host.authoring?.setControl?.('particle.transition.kind', t.kind);
              for (const [field, value] of Object.entries(t)) {
                if (field !== 'kind' && field !== 'duration' && field !== 'curve' && (typeof value === 'number' || typeof value === 'string' || typeof value === 'boolean')) {
                  host.authoring?.setControl?.(`particle.transition.${field}`, value);
                }
              }
              host.send({
                kind: 'goToScene',
                sceneIndex: index,
                durationSecs: t.kind === 'cut' ? 0 : control.transition?.duration_secs,
                curve: control.transition?.curve,
              });
            });
            break;
          }
          case 'cue':
            host.send({ kind: 'fireCue', cueId: control.id });
            base = tickNow + 8;
            ambientAtBase = clock.ambient_secs;
            break;
          case 'driver':
            if (control.id === 'storyboard' && typeof control.value === 'number') {
              storyboardProgress = Math.max(0, Math.min(1, control.value));
              whenLoaded(() => host.send({ kind: 'setDriver', driver: 'storyboard', value: storyboardProgress! }));
              break;
            }
            host.send({ kind: 'setDriver', driver: control.id, value: control.value });
            if (control.id === 'scroll' && typeof control.value === 'number') {
              base = control.value * 360;
              ambientAtBase = clock.ambient_secs;
            }
            break;
          case 'highlight':
            whenLoaded(() => host.send({ kind: 'setHighlight', entityIds: control.ids }));
            for (const id of control.ids ?? []) host.authoring?.setControl?.('entity.transition.previewIn', true, id);
            break;
          case 'calm':
            host.send({ kind: 'setCalm', calm: control.value });
            break;
          case 'reset':
            storyboardProgress = null;
            host.send({ kind: 'resetSim' });
            break;
          default:
            break;
        }
      },
      frame(size: FrameSize, clock: ReaderClock) {
        if (!mounted) {
          host.send({ kind: 'mount', width: size.width / size.dpr, height: size.height / size.dpr, dpr: size.dpr });
          host.send({ kind: 'setDocument', document: book, sceneIndex: first, style });
          host.send({ kind: 'setPlaying', playing: false });
        } else if (mounted.width !== size.width || mounted.height !== size.height || mounted.dpr !== size.dpr) {
          host.send({ kind: 'resize', width: size.width / size.dpr, height: size.height / size.dpr, dpr: size.dpr });
        }
        mounted = size;
        if (storyboardProgress !== null) {
          if (loaded) {
            host.send({ kind: 'setDriver', driver: 'storyboard', value: storyboardProgress });
            host.send({ kind: 'seek', timeSeconds: clock.ambient_secs });
          }
          return { animate: !clock.calm };
        }
        const tick = Math.round(base + (clock.ambient_secs - ambientAtBase) * 60);
        host.send({ kind: 'seek', timeSeconds: tick / 60 });
        return { animate: !clock.calm };
      },
      async capture(size, clock) {
        await new Promise<void>((resolve) => whenLoaded(resolve));
        session.frame(size, clock);
        const requestId = `capture-${Math.random().toString(36).slice(2)}`;
        const url = await new Promise<string>((resolve) => {
          captures.set(requestId, resolve);
          host.send({ kind: 'captureOutput', requestId, format: 'png' });
        });
        return (await fetch(url)).blob();
      },
      partAt(x: number, y: number) {
        const r = canvas.getBoundingClientRect();
        const nx = r.width ? x / r.width : 0;
        const ny = r.height ? y / r.height : 0;
        let hit: string | null = null;
        let area = Infinity;
        for (const [id, box] of Object.entries(normalized(rects))) {
          if (nx >= box.x && ny >= box.y && nx <= box.x + box.width && ny <= box.y + box.height && box.width * box.height < area) {
            hit = id;
            area = box.width * box.height;
          }
        }
        return hit;
      },
      dispose() {
        unsubscribe();
        host.send({ kind: 'dispose' });
        host.dispose();
      },
    };
    return session;
  };

  return { kind: 'brushwork', stateful: false, createSession, dispose() {} };
}

function normalized(rects: Record<string, Box>) {
  const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
  for (const [id, b] of Object.entries(rects)) {
    out[id] = { x: b.x ?? 0, y: b.y ?? 0, width: b.width ?? b.w ?? 0, height: b.height ?? b.h ?? 0 };
  }
  return out;
}

export default createEngine;
