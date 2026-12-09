// `engines/brushwork`: a Brushwork book on the real particle host (`@dotwork/particle-host`
// `createMainStageHost`), with its defaults: the `brushed` look, `DEFAULT_STYLE_KNOBS` and the host's
// own default transition (Fluid Wind). The host's clock is the player's: it stays paused and each
// player frame seeks to the tick the session's controls and ambient time give (60 ticks a second;
// a scroll driver sets the tick to `u * 360`; a cue adds 8), so a frame at a time is a replay.

import { createMainStageHost, DEFAULT_STYLE_KNOBS, type BookDocument, type RendererFact, type StyleKnobs } from '@dotwork/particle-host';
import type { ReaderClock } from '@dotwork/render-host/player-wasm';
import { bookFromRecipe } from '../bundle.ts';
import type { Control } from '../clock.ts';
import { DotworkError } from '../types.ts';
import type { CreateEngine, EngineContext, EngineSession, FrameSize } from './types.ts';

type Box = { x?: number; y?: number; w?: number; h?: number; width?: number; height?: number };

async function resolveBook(ctx: EngineContext): Promise<BookDocument> {
  let book = bookFromRecipe(ctx.bundle);
  if (!book) {
    const key = Object.keys(ctx.loaded.assets).find((k) => ctx.loaded.assets[k]!.mimeType.startsWith('application/json'));
    if (key) book = JSON.parse(new TextDecoder().decode(await ctx.loaded.load(key, ctx.signal))) as Record<string, unknown>;
  }
  if (!book || typeof book.entities !== 'object') throw new DotworkError('invalid-bundle', 'This Brushwork bundle carries no book.');
  // Backplates and paintings that name a bundled asset get a blob: URL for it.
  const backplates = Array.isArray(book.backplates) ? (book.backplates as Array<Record<string, unknown>>) : [];
  const resolved = await Promise.all(
    backplates.map(async (plate) => {
      const ref = typeof plate.asset === 'string' ? plate.asset : typeof plate.imageUrl === 'string' ? plate.imageUrl : null;
      return ref && ctx.loaded.assets[ref] ? { ...plate, imageUrl: await ctx.assetUrl(ref) } : plate;
    }),
  );
  return { ...book, ...(backplates.length ? { backplates: resolved } : {}) } as BookDocument;
}

export const createEngine: CreateEngine = async (ctx) => {
  const book = await resolveBook(ctx);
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
      if (fact.kind === 'bookLoaded' || fact.kind === 'rectsUpdated') {
        rects = fact.rects as Record<string, Box>;
        if (!loaded && fact.kind === 'bookLoaded') {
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
          host.send({ kind: 'setBook', book, sceneIndex: first, style });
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
};

function normalized(rects: Record<string, Box>) {
  const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
  for (const [id, b] of Object.entries(rects)) {
    out[id] = { x: b.x ?? 0, y: b.y ?? 0, width: b.width ?? b.w ?? 0, height: b.height ?? b.h ?? 0 };
  }
  return out;
}

export default createEngine;
