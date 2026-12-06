// Artwork domain engine — single responsibility: draw the open board's canvases with the existing
// render host (one RenderBoardHost per starter render module, portable WGSL / WebGL2 / poster
// plugin), keep each canvas's dials live on it, and capture small thumbnails.
// Dispatches ONLY artwork/* facts. It draws the showing page in the board view, and the selected
// canvas in the graph view; everything else is let go so the GPU holds only what's on screen.

import type { EngineCreator } from '@fourthplaces/machine';
import type { PersistedBoardSnapshot, RendererFact, StageHost } from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

type DialValue = number | string | boolean;
type Canvas = DotworkState['board']['canvases'][number];

/** A starter render module, ready to build canvases from a look's dial values. */
export type ArtworkModule = {
  moduleId: string;
  /** The module's params (what a look's dials may set) and their kinds. */
  params: Array<{ id: string; type: string }>;
  supportsCutout: boolean;
  /** Default text slots (a poster's headline), kept when a canvas is built. */
  slotTexts: Record<string, string>;
  /** A StudioDocument for one canvas: module defaults, these values over them, these locked. */
  studioDocJson: (values: Record<string, DialValue>, locked: string[]) => string;
};

export type ArtworkEngineDeps = {
  loadArtworkModule?: (moduleId: string) => Promise<ArtworkModule>;
  createArtworkHost?: (moduleId: string, snapshot: PersistedBoardSnapshot) => StageHost;
  watchArtworkElements?: (cb: (canvasId: string, el: HTMLCanvasElement | null) => void) => () => void;
  getArtworkElement?: (canvasId: string) => HTMLCanvasElement | null;
  captureThumbnail?: (canvasId: string) => string | null;
  /** Delay before a thumbnail is taken (ms). */
  thumbnailDelayMs?: number;
};

type Group = {
  moduleId: string;
  signature: string;
  canvasIds: string[];
  host: StageHost | null;
  mod: ArtworkModule | null;
  unsubscribe: (() => void) | null;
  values: Map<string, Record<string, DialValue>>;
  /** The host has booted its canvases; until then dial changes wait in state. */
  ready: boolean;
  disposed: boolean;
};

/** Look dial values the module takes, in the kinds its params want. */
export function paramValues(mod: ArtworkModule, values: Record<string, DialValue>): Record<string, DialValue> {
  const out: Record<string, DialValue> = {};
  for (const p of mod.params) {
    const v = values[p.id];
    if (v === undefined) continue;
    if (p.type === 'number') {
      const n = typeof v === 'number' ? v : Number(v);
      if (Number.isFinite(n)) out[p.id] = n;
    } else if (p.type === 'seed' || p.type === 'color' || p.type === 'choice' || p.type === 'text') {
      out[p.id] = String(v);
    } else if (p.type === 'bool' || p.type === 'toggle' || p.type === 'boolean') {
      out[p.id] = v === true || v === 'true';
    } else {
      out[p.id] = v;
    }
  }
  return out;
}

/** What should be drawn now, grouped by module, in board order. */
export function wantedCanvases(state: DotworkState): Canvas[] {
  const b = state.board;
  if (state.workspace.screen !== 'board' || !b.open) return [];
  if (b.view === 'graph') {
    const c = b.canvases.find((x) => x.id === b.selectedCanvasId);
    return c && c.moduleId ? [c] : [];
  }
  return b.canvases.filter((c) => c.page === b.activePageId && c.moduleId);
}

export const artworkEngine: EngineCreator<DotworkState, DotworkEvent, ArtworkEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const groups = new Map<string, Group>();
  const thumbTimers = new Map<string, ReturnType<typeof setTimeout>>();
  const thumbDelay = deps.thumbnailDelayMs ?? 900;

  function groupOf(canvasId: string): Group | null {
    for (const g of groups.values()) if (g.canvasIds.includes(canvasId)) return g;
    return null;
  }

  function scheduleThumbnail(canvasId: string, delay = thumbDelay) {
    if (!deps.captureThumbnail) return;
    const t = thumbTimers.get(canvasId);
    if (t) clearTimeout(t);
    thumbTimers.set(
      canvasId,
      setTimeout(() => {
        thumbTimers.delete(canvasId);
        const g = groupOf(canvasId);
        if (!g || g.disposed || !g.host) return;
        const url = deps.captureThumbnail?.(canvasId) ?? null;
        if (url) dispatch({ type: 'artwork/thumbnailCaptured', canvasId, url });
      }, delay),
    );
  }

  function disposeGroup(g: Group) {
    g.disposed = true;
    g.unsubscribe?.();
    g.unsubscribe = null;
    g.host?.dispose();
    g.host = null;
    groups.delete(g.moduleId);
  }

  function onFact(g: Group, fact: RendererFact) {
    if (g.disposed) return;
    if (fact.kind === 'bookLoaded') {
      g.ready = true;
      syncValues(g, getState());
      dispatch({ type: 'artwork/canvasDrawn', canvasIds: [...g.canvasIds] });
      for (const id of g.canvasIds) scheduleThumbnail(id);
    } else if (fact.kind === 'loadFailed') {
      dispatch({ type: 'artwork/canvasFailed', canvasIds: [...g.canvasIds], said: fact.message });
    }
  }

  async function build(g: Group, wanted: Canvas[]) {
    if (!deps.loadArtworkModule || !deps.createArtworkHost) return;
    try {
      const mod = await deps.loadArtworkModule(g.moduleId);
      if (g.disposed) return;
      g.mod = mod;
      // Build from the values as they are now; they may have moved while the module loaded.
      const latest = getState().board.canvases;
      const canvases = wanted.map((c) => latest.find((x) => x.id === c.id) ?? c);
      const snapshot: PersistedBoardSnapshot = {
        engineId: 'render',
        moduleId: g.moduleId,
        variantSeq: 1,
        variants: [],
        transitionDurationSecs: 0.55,
        transitionCurve: 'spring(0)',
        activeSurfaceId: canvases[0]?.id ?? '',
        surfaces: canvases.map((c) => ({
          id: c.id,
          title: c.title,
          x: c.x,
          y: c.y,
          width: c.width,
          height: c.height,
          studioDocJson: mod.studioDocJson(paramValues(mod, c.values), c.locked),
          slotTexts: { ...mod.slotTexts },
          pinnedLayerStates: {},
          activeSample: mod.supportsCutout ? 'portrait' : '',
          sourceDataUrl: null,
          maskDataUrl: null,
          activeSceneIndex: 0,
        })),
      };
      for (const c of canvases) g.values.set(c.id, c.values);
      const host = deps.createArtworkHost(g.moduleId, snapshot);
      g.host = host;
      g.unsubscribe = host.subscribe((fact) => onFact(g, fact));
      for (const id of g.canvasIds) {
        const el = deps.getArtworkElement?.(id) ?? null;
        if (el) host.authoring?.attachCanvasElement?.(id, el);
      }
      const size = getState().canvas.size;
      host.send({ kind: 'mount', width: size.width, height: size.height, dpr: 1 });
    } catch (err) {
      if (g.disposed) return;
      dispatch({
        type: 'artwork/canvasFailed',
        canvasIds: [...g.canvasIds],
        said: err instanceof Error ? err.message : `Could not load ${g.moduleId}.`,
      });
    }
  }

  function syncValues(g: Group, state: DotworkState) {
    const host = g.host;
    const mod = g.mod;
    if (!g.ready || !host?.authoring || !mod) return;
    for (const id of g.canvasIds) {
      const c = state.board.canvases.find((x) => x.id === id);
      if (!c) continue;
      const prev = g.values.get(id);
      if (prev === c.values) continue;
      const next = paramValues(mod, c.values);
      const old = prev ? paramValues(mod, prev) : {};
      g.values.set(id, c.values);
      const changed = Object.keys(next).filter((k) => next[k] !== old[k]);
      if (changed.length === 0) continue;
      host.authoring.selectCanvas?.(id);
      for (const k of changed) host.authoring.setParam?.(k, next[k]);
      scheduleThumbnail(id, thumbDelay + 300);
    }
  }

  function reconcile(state: DotworkState) {
    const wanted = wantedCanvases(state);
    const byModule = new Map<string, Canvas[]>();
    for (const c of wanted) {
      const id = c.moduleId as string;
      byModule.set(id, [...(byModule.get(id) ?? []), c]);
    }
    const path = state.board.open?.path ?? '';
    for (const g of [...groups.values()]) {
      if (!byModule.has(g.moduleId)) disposeGroup(g);
    }
    for (const [moduleId, canvases] of byModule) {
      const signature = `${path}|${canvases.map((c) => `${c.id}:${c.width}x${c.height}`).join(',')}`;
      const existing = groups.get(moduleId);
      if (existing && existing.signature === signature) {
        syncValues(existing, state);
        continue;
      }
      if (existing) disposeGroup(existing);
      const g: Group = {
        moduleId,
        signature,
        canvasIds: canvases.map((c) => c.id),
        host: null,
        mod: null,
        unsubscribe: null,
        values: new Map(),
        ready: false,
        disposed: false,
      };
      groups.set(moduleId, g);
      void build(g, canvases);
    }
  }

  const stopWatching = deps.watchArtworkElements?.((canvasId, el) => {
    const g = groupOf(canvasId);
    if (!g?.host?.authoring) return;
    g.host.authoring.attachCanvasElement?.(canvasId, el);
    if (el) scheduleThumbnail(canvasId);
  });

  return {
    handleEvent(event, state, before) {
      if (
        state.board !== before.board ||
        state.workspace.screen !== before.workspace.screen
      ) {
        reconcile(state);
      }
      if (event.type === 'ui/boardInputTriggered') {
        const g = groupOf(event.canvasId);
        if (g?.host?.authoring) {
          g.host.authoring.selectCanvas?.(event.canvasId);
          g.host.send({ kind: 'fireCue', cueId: event.inputId });
        }
      }
    },
    dispose() {
      stopWatching?.();
      for (const g of [...groups.values()]) disposeGroup(g);
      for (const t of thumbTimers.values()) clearTimeout(t);
      thumbTimers.clear();
    },
  };
};
