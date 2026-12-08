// `engines/web-frame`: a bundle that runs its own code, isolated in `<iframe sandbox="allow-scripts">`
// (an opaque origin: no cookies, storage, parent DOM or same-origin requests). Its page is the
// bundle's `text/html` asset (the web-frame pass's `entry`, else the first page). Everything else
// reaches it as messages, never as URLs into the host's origin:
//   host -> frame  { dotwork: 'init', bundle, assets: { key: ArrayBuffer } }
//                  { dotwork: 'control', control, clock } | { dotwork: 'frame', size, clock }
//   frame -> host  { dotwork: 'cue', id } | { dotwork: 'scene', id } | { dotwork: 'error', message }

import type { ReaderClock } from '@dotwork/render-host/player-wasm';
import { essence } from '../bundle.ts';
import type { Control } from '../clock.ts';
import { DotworkError } from '../types.ts';
import type { CreateEngine, EngineSession, FrameSize } from './types.ts';

export const createEngine: CreateEngine = async (ctx) => {
  const assets = ctx.loaded.assets;
  const entry = ctx.bundle.skin.recipe?.passes?.find((p) => p.kind === 'web-frame')?.entry;
  const pageKey =
    (typeof entry === 'string' && assets[entry] ? entry : null) ??
    Object.keys(assets).sort().find((k) => essence(assets[k]!.mimeType) === 'text/html');
  if (!pageKey) throw new DotworkError('invalid-bundle', 'This web-frame bundle has no page (a text/html asset).');
  const page = new TextDecoder().decode(await ctx.loaded.load(pageKey, ctx.signal));
  const all = await ctx.loaded.loadKeys(ctx.loaded.plan.initial.concat(ctx.loaded.plan.eager), ctx.signal);
  const manifest = structuredClone(ctx.bundle);
  for (const a of Object.values(manifest.baked?.assets ?? {})) delete a.dataBase64;

  const createSession = async ({ offscreen }: { offscreen: boolean }): Promise<EngineSession> => {
    const frame = document.createElement('iframe');
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.setAttribute('referrerpolicy', 'no-referrer');
    frame.setAttribute('loading', 'eager');
    frame.title = 'Dotwork artwork';
    frame.style.cssText = 'display:block;width:100%;height:100%;border:0;background:transparent';
    frame.srcdoc = page;
    let ready = false;
    const queue: unknown[] = [];
    const post = (message: unknown) => (ready ? frame.contentWindow?.postMessage(message, '*') : queue.push(message));
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.contentWindow || typeof event.data !== 'object' || !event.data) return;
      const data = event.data as { dotwork?: string; id?: unknown; message?: unknown };
      if (offscreen) return;
      if (data.dotwork === 'cue' && typeof data.id === 'string') ctx.emit({ type: 'cue', id: data.id, source: 'host' });
      else if (data.dotwork === 'scene' && typeof data.id === 'string') ctx.emit({ type: 'scene', id: data.id });
      else if (data.dotwork === 'error') ctx.emit({ type: 'error', error: new DotworkError('engine', String(data.message)) });
    };
    window.addEventListener('message', onMessage);
    frame.addEventListener('load', () => {
      const copies: Record<string, ArrayBuffer> = {};
      for (const [k, bytes] of all) copies[k] = bytes.slice().buffer as ArrayBuffer;
      frame.contentWindow?.postMessage({ dotwork: 'init', bundle: manifest, assets: copies }, '*', Object.values(copies));
      ready = true;
      for (const m of queue.splice(0)) frame.contentWindow?.postMessage(m, '*');
    });
    return {
      element: frame,
      apply(control: Control, clock: ReaderClock) {
        post({ dotwork: 'control', control, clock });
      },
      frame(size: FrameSize, clock: ReaderClock) {
        post({ dotwork: 'frame', size, clock });
        return { animate: !clock.calm };
      },
      dispose() {
        window.removeEventListener('message', onMessage);
        frame.remove();
      },
    };
  };

  return { kind: 'web-frame', stateful: true, createSession, dispose() {} };
};

export default createEngine;
