// Board domain engine — single responsibility: the Dotwork Studio session over /api/dotwork.
//   POST /api/dotwork/call {command, params, origin: 'designer'} -> {ok: true, result, effects}
//   GET  /api/dotwork/snapshot?board=<abs> -> {board, path, rev, activity, canvases}
//   GET  /api/dotwork/events (SSE {type: 'changed', command?, path?, board?})
//   GET  /api/dotwork/file?path=<abs>
//   POST /api/dotwork/revert {board, id}
// Dispatches ONLY board/* facts. Every refusal becomes board/callFailed or board/openFailed, shown
// to the designer, never console noise. A server without these routes answers the one gallery probe
// and is then left alone: no polling, no event stream, no thumbnails.

import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { BoardContent } from './events.ts';
import type { BoardPrefs, DialSpec, DialValue, GalleryKind, OpenDoc } from './state.ts';
import {
  asArray,
  asRecord,
  emptyContent,
  fileStem,
  fileUrl,
  galleryKind,
  guessKind,
  lookContent,
  normalizeBoardContent,
  normalizeGallery,
} from './wire.ts';

/** Minimal SSE contract the engine writes and reads. Production code wraps the
 *  native EventSource through an adapter (see main.tsx) that forwards only
 *  `{ data: string }` payloads, so tests can implement these plain callbacks. */
export type BoardEventSource = {
  onmessage: ((e: { data: string }) => void) | null;
  onerror: ((e: unknown) => void) | null;
  close(): void;
};

export type BoardEngineDeps = {
  boardFetch?: typeof fetch;
  boardApiBase?: string;
  openBoardEvents?: (url: string) => BoardEventSource | null;
  /** The original Rust WASM `upgradeProjectJson` (dotwork.board -> render-project/v2). */
  upgradeProjectJson?: (raw: string) => string;
  readBoardPrefs?: (path: string) => BoardPrefs | null;
  writeBoardPrefs?: (path: string, prefs: BoardPrefs) => void;
  /** Delay for coalescing (ms). Tests pass 0. */
  boardDebounceMs?: number;
};

class CallError extends Error {}

const text = (v: unknown): string | null => (typeof v === 'string' && v.trim() ? v : null);
const said = (err: unknown, fallback: string) =>
  err instanceof Error && err.message ? err.message : typeof err === 'string' && err.trim() ? err : fallback;

function parseJson(raw: string): unknown {
  try {
    return JSON.parse(raw);
  } catch (err) {
    return { ok: false, error: `The server's reply did not read (${said(err, 'bad JSON')}).` };
  }
}

function samePath(a: string, b: string): boolean {
  if (a === b) return true;
  const norm = (p: string) => p.replace(/\\/g, '/').replace(/\/+$/, '');
  const x = norm(a);
  const y = norm(b);
  return x === y || x.endsWith(`/${y}`) || y.endsWith(`/${x}`) || fileStem(x) === y || fileStem(y) === x;
}

function folderOf(file: string): string {
  const i = file.replace(/\\/g, '/').lastIndexOf('/');
  return i > 0 ? file.slice(0, i) : file;
}

function rollValue(spec: DialSpec): DialValue | null {
  const r = Math.random();
  switch (spec.type) {
    case 'number': {
      const nums = spec.sweet.filter((v): v is number => typeof v === 'number');
      const lo = nums[0] ?? spec.min ?? 0;
      const hi = nums[1] ?? spec.max ?? 1;
      const raw = lo + r * (hi - lo);
      const step = spec.step ?? (hi - lo > 10 ? 1 : 0.01);
      return +(Math.round(raw / step) * step).toFixed(4);
    }
    case 'color': {
      const colors = spec.sweet.filter((v): v is string => typeof v === 'string');
      return colors.length > 0 ? colors[Math.floor(r * colors.length)] : null;
    }
    case 'choice':
      return spec.options.length > 0 ? spec.options[Math.floor(r * spec.options.length)] : null;
    case 'seed':
      return `${'abcdefghjkmnpqrstuvwxyz'[Math.floor(r * 23)]}${Math.floor(Math.random() * 10)}`;
    case 'bool':
    case 'toggle':
      return r < 0.5;
    default:
      return null;
  }
}

export const boardEngine: EngineCreator<DotworkState, DotworkEvent, BoardEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const http: typeof fetch | null =
    deps.boardFetch ?? (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : null);
  const base = deps.boardApiBase ?? '';
  const wait = deps.boardDebounceMs ?? 140;

  let openSeq = 0;
  let source: BoardEventSource | null = null;
  let streamFailures = 0;
  let streamRetry: ReturnType<typeof setTimeout> | null = null;
  let syncTimer: ReturnType<typeof setTimeout> | null = null;
  let syncExternal: string | null = null;
  let syncing = false;
  let syncAgain = false;
  let inflight = 0;
  let lastLocalAt = 0;
  let prefsTimer: ReturnType<typeof setTimeout> | null = null;
  const dialTimers = new Map<string, ReturnType<typeof setTimeout>>();
  const pendingDials = new Map<string, Record<string, DialValue>>();

  // MARK: - HTTP

  async function request(url: string, init?: RequestInit): Promise<Record<string, unknown>> {
    if (!http) throw new CallError('This page has no network access.');
    const res = await http(`${base}${url}`, init);
    const body = asRecord(parseJson(await res.text()));
    if (!res.ok || !body || body.ok === false) {
      throw new CallError(text(body?.error) ?? text(body?.message) ?? `The Dotwork server answered ${res.status}.`);
    }
    return body;
  }

  async function call(command: string, params: Record<string, unknown>): Promise<unknown> {
    inflight += 1;
    lastLocalAt = Date.now();
    try {
      const body = await request('/api/dotwork/call', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ command, params, origin: 'designer' }),
      });
      return body.result ?? null;
    } finally {
      inflight -= 1;
      lastLocalAt = Date.now();
    }
  }

  async function fetchFile(path: string): Promise<unknown> {
    if (!http) throw new CallError('This page has no network access.');
    const res = await http(`${base}${fileUrl(path)}`);
    if (!res.ok) throw new CallError(`Could not read ${fileStem(path)} (${res.status}).`);
    return parseJson(await res.text());
  }

  async function fetchSnapshot(path: string): Promise<{ content: BoardContent; rev: string | null; title: string | null }> {
    const body = await request(`/api/dotwork/snapshot?board=${encodeURIComponent(path)}`);
    const snap = asRecord(body.result) ?? body;
    const wire = typeof snap.board === 'string' ? parseJson(snap.board) : snap.board;
    let project: unknown = wire ?? null;
    if (wire && deps.upgradeProjectJson) {
      project = JSON.parse(deps.upgradeProjectJson(JSON.stringify(wire)));
    }
    const content = normalizeBoardContent({ project, canvases: snap.canvases, activity: snap.activity });
    const ownTitle = text(asRecord(wire)?.title);
    return { content, rev: text(snap.rev), title: ownTitle };
  }

  // MARK: - Gallery

  async function listGallery() {
    try {
      const result = await call('workspace.list', {});
      dispatch({ type: 'board/serviceChecked', available: true, gallery: normalizeGallery(result) });
    } catch (err) {
      // Quietly unavailable: the studio keeps its starters and Twin Orbs; nothing else is asked.
      void err;
      dispatch({ type: 'board/serviceChecked', available: false, gallery: [] });
    }
  }

  // MARK: - Opening

  async function openBoard(path: string, title: string, seq: number) {
    const snap = await fetchSnapshot(path);
    if (seq !== openSeq) return;
    const doc: OpenDoc = {
      path,
      kind: 'board',
      title: snap.title ?? title,
      rev: snap.rev,
      live: true,
      summary: null,
      problems: [],
    };
    dispatch({ type: 'board/opened', doc, content: snap.content, prefs: deps.readBoardPrefs?.(path) ?? null });
    startStream(path);
  }

  async function openDoc(path: string, kind: GalleryKind, title: string) {
    const seq = ++openSeq;
    stopStream();
    streamFailures = 0;
    try {
      if (kind === 'board') {
        await openBoard(path, title, seq);
        return;
      }
      const opened = asRecord(await call('workspace.open', { path }));
      if (seq !== openSeq) return;
      const realKind = galleryKind(opened?.kind) ?? kind;
      if (realKind === 'board') {
        await openBoard(path, title, seq);
        return;
      }
      const project = asRecord(opened?.project);
      const shownTitle = text(opened?.title) ?? text(project?.name) ?? title;
      const problems = asArray(project?.problems).filter((p): p is string => typeof p === 'string');
      let content = emptyContent();
      if (realKind === 'look') {
        const file = text(opened?.file) ?? `${(text(opened?.path) ?? path).replace(/\/+$/, '')}/look.json`;
        const look = await fetchFile(file);
        const graph = project?.graph === true ? await fetchFile(`${folderOf(file)}/graph.json`) : null;
        if (seq !== openSeq) return;
        content = lookContent({ title: shownTitle, path: folderOf(file), look, graph });
      }
      const doc: OpenDoc = {
        path,
        kind: realKind,
        title: shownTitle,
        rev: text(opened?.rev),
        live: false,
        summary: realKind === 'look' ? null : project,
        problems,
      };
      dispatch({ type: 'board/opened', doc, content, prefs: deps.readBoardPrefs?.(path) ?? null });
    } catch (err) {
      if (seq !== openSeq) return;
      dispatch({ type: 'board/openFailed', path, said: said(err, `Could not open ${fileStem(path)}.`) });
    }
  }

  // MARK: - Live updates

  function stopStream() {
    if (streamRetry) clearTimeout(streamRetry);
    streamRetry = null;
    if (source) {
      source.onmessage = null;
      source.onerror = null;
      source.close();
    }
    source = null;
  }

  function startStream(path: string) {
    stopStream();
    if (!deps.openBoardEvents || streamFailures >= 3) return;
    const src = deps.openBoardEvents(`${base}/api/dotwork/events`);
    if (!src) return;
    source = src;
    src.onmessage = (e) => {
      const msg = asRecord(parseJson(e.data));
      if (!msg || msg.type !== 'changed') return;
      const named = text(msg.board);
      if (named && !samePath(named, path)) return;
      const ours = inflight > 0 || Date.now() - lastLocalAt < 1500;
      scheduleSync(ours ? null : (text(msg.command) ?? 'file change'));
    };
    src.onerror = () => {
      // Close instead of letting the browser retry forever; try again a few times, slower each time.
      stopStream();
      streamFailures += 1;
      if (streamFailures < 3) {
        streamRetry = setTimeout(() => {
          streamRetry = null;
          if (getState().board.open?.path === path) startStream(path);
        }, 1500 * streamFailures);
      }
    };
  }

  function editsPending(): boolean {
    return inflight > 0 || dialTimers.size > 0;
  }

  function scheduleSync(external: string | null) {
    const open = getState().board.open;
    if (!open?.live) return;
    if (external) syncExternal = external;
    if (syncTimer) clearTimeout(syncTimer);
    syncTimer = setTimeout(() => {
      syncTimer = null;
      if (editsPending()) {
        scheduleSync(null);
        return;
      }
      void syncNow();
    }, Math.max(wait, 0));
  }

  async function syncNow() {
    const open = getState().board.open;
    if (!open?.live) return;
    if (syncing) {
      syncAgain = true;
      return;
    }
    syncing = true;
    const external = syncExternal;
    syncExternal = null;
    const path = open.path;
    try {
      const snap = await fetchSnapshot(path);
      if (getState().board.open?.path !== path) return;
      dispatch({ type: 'board/synced', path, rev: snap.rev, content: snap.content, external });
    } catch (err) {
      dispatch({ type: 'board/callFailed', command: 'snapshot', said: said(err, 'Could not refresh the board.') });
    } finally {
      syncing = false;
      if (syncAgain) {
        syncAgain = false;
        scheduleSync(null);
      }
    }
  }

  // MARK: - Commands

  function liveBoard(): string | null {
    const open = getState().board.open;
    return open?.live ? open.path : null;
  }

  function command(name: string, params: Record<string, unknown>, then?: (result: unknown) => void) {
    const board = liveBoard();
    if (!board) return;
    void call(name, { board, ...params })
      .then((result) => {
        then?.(result);
        scheduleSync(null);
      })
      .catch((err) => {
        dispatch({ type: 'board/callFailed', command: name, said: said(err, `${name} failed.`) });
        scheduleSync(null);
      });
  }

  function valuesOf(result: unknown): Record<string, DialValue> {
    const r = asRecord(result);
    const values = asRecord(r?.values) ?? {};
    const out: Record<string, DialValue> = {};
    for (const [k, v] of Object.entries(values)) {
      if (typeof v === 'number' || typeof v === 'string' || typeof v === 'boolean') out[k] = v;
    }
    return out;
  }

  function flushDials(canvasId: string) {
    dialTimers.delete(canvasId);
    const values = pendingDials.get(canvasId);
    pendingDials.delete(canvasId);
    if (!values || Object.keys(values).length === 0) return;
    command('dials.set', { canvas: canvasId, values }, (result) => {
      // Apply the session's clamped values only where the designer hasn't moved on since.
      const now = getState().board.canvases.find((c) => c.id === canvasId)?.values ?? {};
      const settled: Record<string, DialValue> = {};
      for (const [id, v] of Object.entries(valuesOf(result))) {
        const newer = pendingDials.get(canvasId)?.[id] !== undefined;
        if (id in values && now[id] === values[id] && !newer) settled[id] = v;
      }
      if (Object.keys(settled).length > 0) dispatch({ type: 'board/dialsApplied', canvasId, values: settled });
    });
  }

  function queueDial(canvasId: string, dialId: string, value: DialValue) {
    pendingDials.set(canvasId, { ...(pendingDials.get(canvasId) ?? {}), [dialId]: value });
    const t = dialTimers.get(canvasId);
    if (t) clearTimeout(t);
    dialTimers.set(canvasId, setTimeout(() => flushDials(canvasId), Math.max(wait, 0)));
  }

  function rollLocally(canvasId: string, only?: string[]) {
    const c = getState().board.canvases.find((x) => x.id === canvasId);
    if (!c) return;
    const values: Record<string, DialValue> = {};
    for (const d of c.dials) {
      if (only ? !only.includes(d.id) : d.hidden || c.locked.includes(d.id)) continue;
      const v = rollValue(d);
      if (v !== null) values[d.id] = v;
    }
    dispatch({ type: 'board/dialsApplied', canvasId, values });
  }

  // MARK: - Prefs

  function schedulePrefs(state: DotworkState) {
    const b = state.board;
    if (!b.open || !deps.writeBoardPrefs) return;
    const path = b.open.path;
    if (prefsTimer) clearTimeout(prefsTimer);
    prefsTimer = setTimeout(() => {
      prefsTimer = null;
      const now = getState().board;
      if (now.open?.path !== path) return;
      const transforms = { ...now.transforms };
      if (now.activePageId) transforms[now.activePageId] = now.transform;
      deps.writeBoardPrefs?.(path, {
        view: now.view,
        drawerOpen: now.drawer.open,
        drawerTab: now.drawer.tab,
        pageId: now.activePageId,
        canvasId: now.selectedCanvasId,
        transforms,
      });
    }, 300);
  }

  return {
    handleEvent(event, state, before) {
      switch (event.type) {
        case 'ui/appOpened': {
          void listGallery();
          if (event.boardPath) void openDoc(event.boardPath, guessKind(event.boardPath), fileStem(event.boardPath));
          break;
        }
        case 'ui/homePressed':
        case 'ui/projectOpened': {
          openSeq += 1;
          stopStream();
          if (event.type === 'ui/homePressed' && state.board.service === 'ready') void listGallery();
          break;
        }
        case 'ui/galleryCardOpened': {
          void openDoc(event.path, event.kind, event.title);
          break;
        }
        case 'ui/boardReloadPressed': {
          const open = state.board.open;
          if (open?.live) void syncNow();
          else if (open) void openDoc(open.path, open.kind, open.title);
          break;
        }
        case 'ui/boardSavePressed': {
          const board = liveBoard();
          if (!board || !state.board.saving) break;
          command('board.save', {}, (result) => {
            const r = asRecord(result);
            dispatch({ type: 'board/saved', path: board, rev: text(r?.rev) });
          });
          break;
        }
        case 'ui/boardPageSelected': {
          if (state.board.activePageId !== before.board.activePageId) command('page.show', { page: event.pageId });
          break;
        }
        case 'ui/boardCanvasSelected': {
          if (before.board.selectedCanvasId !== event.canvasId) command('canvas.select', { canvas: event.canvasId });
          break;
        }
        case 'ui/boardCanvasDragged': {
          if (!event.done) break;
          const c = state.board.canvases.find((x) => x.id === event.canvasId);
          if (c) command('canvas.move', { canvas: c.id, position: [c.x, c.y] });
          break;
        }
        case 'ui/boardCanvasReloaded': {
          command('canvas.reload', { canvas: event.canvasId });
          break;
        }
        case 'ui/boardDialChanged': {
          if (!liveBoard()) break;
          const value = state.board.canvases.find((c) => c.id === event.canvasId)?.values[event.dialId];
          if (value !== undefined) queueDial(event.canvasId, event.dialId, value);
          break;
        }
        case 'ui/boardDialLockToggled': {
          command('dials.lock', { canvas: event.canvasId, dials: [event.dialId], locked: event.locked }, (result) => {
            const locked = asArray(asRecord(result)?.locked).filter((x): x is string => typeof x === 'string');
            if (Array.isArray(asRecord(result)?.locked)) {
              dispatch({ type: 'board/dialsApplied', canvasId: event.canvasId, values: {}, locked });
            }
          });
          break;
        }
        case 'ui/boardDialsRolled': {
          if (!liveBoard()) {
            rollLocally(event.canvasId, event.dialIds);
            break;
          }
          const named = event.dialIds && event.dialIds.length > 0 ? { dials: event.dialIds } : {};
          command('dials.roll', { canvas: event.canvasId, ...named }, (result) => {
            dispatch({ type: 'board/dialsApplied', canvasId: event.canvasId, values: valuesOf(result) });
          });
          break;
        }
        case 'ui/boardDialsReset': {
          command('dials.reset', { canvas: event.canvasId }, (result) => {
            dispatch({ type: 'board/dialsApplied', canvasId: event.canvasId, values: valuesOf(result) });
          });
          break;
        }
        case 'ui/boardInputTriggered': {
          command('inputs.trigger', { canvas: event.canvasId, input: event.inputId });
          break;
        }
        case 'ui/activityReverted': {
          const board = liveBoard();
          if (!board) break;
          void request('/api/dotwork/revert', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ board, id: event.entryId }),
          })
            .then(() => {
              dispatch({ type: 'board/reverted', entryId: event.entryId });
              scheduleSync(null);
            })
            .catch((err) => {
              dispatch({ type: 'board/callFailed', command: 'revert', said: said(err, 'That change could not be reverted.') });
            });
          break;
        }
      }

      const b = state.board;
      const was = before.board;
      if (
        b.open &&
        (b.view !== was.view ||
          b.drawer !== was.drawer ||
          b.activePageId !== was.activePageId ||
          b.selectedCanvasId !== was.selectedCanvasId ||
          b.transform !== was.transform)
      ) {
        schedulePrefs(state);
      }
    },
    dispose() {
      openSeq += 1;
      stopStream();
      if (syncTimer) clearTimeout(syncTimer);
      if (prefsTimer) clearTimeout(prefsTimer);
      for (const t of dialTimers.values()) clearTimeout(t);
      dialTimers.clear();
    },
  };
};
