// Board reducer: writes ONLY draft.board. Reads the stage size and panel layout to fit the view.

import type { Recipe } from '@fourthplaces/machine';
import { centerTransformZoom, type Transform } from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { initialBoardState, type BoardCanvas, type BoardState } from './state.ts';
import {
  clampBoardZoom,
  coerceDial,
  defaultsOf,
  fileStem,
  fitTransform,
  guessKind,
  pageBounds,
  type Insets,
} from './wire.ts';

const ZOOM_SENSITIVITY = 100;
const ZOOM_STEP = 1.25;
const PANEL_LEFT = 224 + 18 * 2;
const PANEL_RIGHT = 232 + 18 * 2;
const CHROME_TOP = 64;
const DRAWER_HEIGHT = 260;

function insetsOf(draft: DotworkState): Insets {
  return {
    left: draft.workspace.leftPanelOpen ? PANEL_LEFT : 0,
    right: draft.workspace.rightPanelOpen ? PANEL_RIGHT : 0,
    top: CHROME_TOP,
    bottom: draft.board.drawer.open ? DRAWER_HEIGHT : 24,
  };
}

function fitPage(draft: DotworkState, pageId: string | null): Transform {
  return fitTransform(pageBounds(draft.board.canvases, pageId), draft.canvas.size, insetsOf(draft));
}

function canvasOf(b: BoardState, canvasId: string): BoardCanvas | undefined {
  return b.canvases.find((c) => c.id === canvasId);
}

function firstOnPage(b: BoardState, pageId: string | null): string | null {
  return b.canvases.find((c) => c.page === pageId)?.id ?? null;
}

function showPage(draft: DotworkState, pageId: string) {
  const b = draft.board;
  if (!b.pages.some((p) => p.id === pageId)) return;
  if (b.activePageId) b.transforms[b.activePageId] = { ...b.transform };
  b.activePageId = pageId;
  const kept = b.transforms[pageId];
  b.transform = kept ? { ...kept } : fitPage(draft, pageId);
  const selected = b.selectedCanvasId ? canvasOf(b, b.selectedCanvasId) : undefined;
  if (!selected || selected.page !== pageId) b.selectedCanvasId = firstOnPage(b, pageId);
}

function resetOpen(b: BoardState) {
  b.open = null;
  b.pages = [];
  b.activePageId = null;
  b.canvases = [];
  b.selectedCanvasId = null;
  b.activity = [];
  b.thumbnails = {};
  b.transforms = {};
  b.transform = { ...initialBoardState.transform };
  b.fitPending = false;
  b.saving = false;
  b.dirty = false;
  b.syncCount = 0;
  b.lastExternal = null;
}

export const boardReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const b = draft.board;
  const onBoard = draft.workspace.screen === 'board';
  switch (event.type) {
    case 'ui/appOpened': {
      if (!event.boardPath) return;
      resetOpen(b);
      b.opening = { path: event.boardPath, kind: guessKind(event.boardPath), title: fileStem(event.boardPath) };
      return;
    }
    case 'board/serviceChecked': {
      b.service = event.available ? 'ready' : 'unavailable';
      b.gallery = event.gallery;
      return;
    }
    case 'ui/galleryCardOpened': {
      resetOpen(b);
      b.notice = null;
      b.opening = { path: event.path, kind: event.kind, title: event.title };
      return;
    }
    case 'ui/homePressed':
    case 'ui/projectOpened': {
      resetOpen(b);
      b.opening = null;
      return;
    }
    case 'board/opened': {
      const wanted = b.opening?.path ?? b.open?.path ?? null;
      if (wanted !== event.doc.path) return;
      const { content, prefs } = event;
      b.opening = null;
      b.open = event.doc;
      b.pages = content.pages;
      b.canvases = content.canvases;
      b.activity = content.activity;
      b.thumbnails = {};
      b.dirty = false;
      b.saving = false;
      b.syncCount = 0;
      b.lastExternal = null;
      const pageOk = (id: string | null | undefined): id is string =>
        Boolean(id) && content.pages.some((p) => p.id === id);
      const prefPage = prefs?.pageId ?? null;
      const prefCanvas = prefs?.canvasId ?? null;
      b.activePageId = pageOk(prefPage) ? prefPage : content.activePageId;
      const keptCanvas = prefCanvas ? content.canvases.find((c) => c.id === prefCanvas) : undefined;
      b.selectedCanvasId =
        keptCanvas && keptCanvas.page === b.activePageId ? keptCanvas.id : firstOnPage(b, b.activePageId);
      b.view = prefs?.view === 'graph' && content.canvases.length > 0 ? 'graph' : 'board';
      b.drawer = { open: prefs?.drawerOpen ?? false, tab: prefs?.drawerTab ?? 'activity' };
      b.transforms = {};
      for (const [pageId, t] of Object.entries(prefs?.transforms ?? {})) {
        if (pageOk(pageId) && Number.isFinite(t.x) && Number.isFinite(t.y) && t.z > 0) {
          b.transforms[pageId] = { x: t.x, y: t.y, z: clampBoardZoom(t.z) };
        }
      }
      const kept = b.activePageId ? b.transforms[b.activePageId] : undefined;
      b.transform = kept ? { ...kept } : fitPage(draft, b.activePageId);
      b.fitPending = !kept;
      return;
    }
    case 'board/openFailed': {
      if (b.opening?.path !== event.path && b.open?.path !== event.path) return;
      resetOpen(b);
      b.opening = null;
      b.notice = { kind: 'error', text: event.said };
      return;
    }
    case 'board/synced': {
      if (!b.open || b.open.path !== event.path) return;
      const prev = new Map(b.canvases.map((c) => [c.id, c]));
      b.pages = event.content.pages.length > 0 ? event.content.pages : b.pages;
      b.canvases = event.content.canvases.map((c) => {
        const before = prev.get(c.id);
        return before ? { ...c, artwork: before.artwork, artworkError: before.artworkError } : c;
      });
      if (event.content.activity.length > 0 || b.activity.length === 0) b.activity = event.content.activity;
      if (!b.activePageId || !b.pages.some((p) => p.id === b.activePageId)) {
        b.activePageId = event.content.activePageId ?? b.pages[0]?.id ?? null;
      }
      if (!b.selectedCanvasId || !b.canvases.some((c) => c.id === b.selectedCanvasId)) {
        b.selectedCanvasId = firstOnPage(b, b.activePageId);
      }
      b.open.rev = event.rev ?? b.open.rev;
      b.syncCount += 1;
      if (event.external) {
        b.lastExternal = event.external;
        b.dirty = true;
      }
      return;
    }
    case 'board/saved': {
      if (!b.open || b.open.path !== event.path) return;
      b.saving = false;
      b.dirty = false;
      b.open.rev = event.rev ?? b.open.rev;
      b.notice = { kind: 'info', text: `Saved ${b.open.title}.` };
      return;
    }
    case 'board/callFailed': {
      b.saving = false;
      b.notice = { kind: 'error', text: event.said };
      return;
    }
    case 'board/reverted': {
      const entry = b.activity.find((e) => e.id === event.entryId);
      if (entry) entry.reverted = true;
      b.dirty = true;
      return;
    }
    case 'board/dialsApplied': {
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      c.values = { ...c.values, ...event.values };
      if (event.locked) c.locked = event.locked;
      return;
    }
    case 'artwork/canvasDrawn': {
      for (const id of event.canvasIds) {
        const c = canvasOf(b, id);
        if (c) {
          c.artwork = 'ready';
          c.artworkError = null;
        }
      }
      return;
    }
    case 'artwork/canvasFailed': {
      for (const id of event.canvasIds) {
        const c = canvasOf(b, id);
        if (c) {
          c.artwork = 'failed';
          c.artworkError = event.said;
        }
      }
      return;
    }
    case 'artwork/thumbnailCaptured': {
      if (canvasOf(b, event.canvasId)) b.thumbnails[event.canvasId] = event.url;
      return;
    }
    case 'ui/boardPageSelected': {
      showPage(draft, event.pageId);
      return;
    }
    case 'ui/boardCanvasSelected': {
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      if (c.page && c.page !== b.activePageId) showPage(draft, c.page);
      b.selectedCanvasId = c.id;
      c.isNew = false;
      b.lastExternal = null;
      return;
    }
    case 'ui/boardCanvasDragged': {
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      c.x = Math.round(event.x);
      c.y = Math.round(event.y);
      if (event.done) b.dirty = true;
      return;
    }
    case 'ui/boardDialChanged': {
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      const spec = c.dials.find((d) => d.id === event.dialId);
      const value = coerceDial(spec, event.value);
      if (value === null) return;
      c.values[event.dialId] = value;
      b.dirty = true;
      b.lastExternal = null;
      return;
    }
    case 'ui/boardDialLockToggled': {
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      const rest = c.locked.filter((id) => id !== event.dialId);
      c.locked = event.locked ? [...rest, event.dialId] : rest;
      b.dirty = true;
      return;
    }
    case 'ui/boardDialsReset': {
      // A live board's session answers with the values (board/dialsApplied); a local look resets here.
      if (!b.open || b.open.live) return;
      const c = canvasOf(b, event.canvasId);
      if (!c) return;
      const defaults = defaultsOf(c.dials);
      for (const [id, value] of Object.entries(defaults)) {
        if (!c.locked.includes(id)) c.values[id] = value;
      }
      return;
    }
    case 'ui/boardViewToggled': {
      if (!onBoard || !b.open) return;
      b.view = event.view ?? (b.view === 'board' ? 'graph' : 'board');
      return;
    }
    case 'ui/boardDrawerToggled': {
      if (!onBoard) return;
      b.drawer.open = !b.drawer.open;
      return;
    }
    case 'ui/boardDrawerTabSelected': {
      if (!onBoard) return;
      if (event.fromKey && b.drawer.open && b.drawer.tab === event.tab) {
        b.drawer.open = false;
      } else {
        b.drawer = { open: true, tab: event.tab };
      }
      return;
    }
    case 'ui/boardSavePressed': {
      if (onBoard && b.open?.live) b.saving = true;
      return;
    }
    case 'ui/boardFitPressed': {
      b.transform = fitPage(draft, b.activePageId);
      b.fitPending = false;
      return;
    }
    case 'ui/boardDragPanned': {
      b.transform = { ...b.transform, x: b.transform.x + event.dx, y: b.transform.y + event.dy };
      b.fitPending = false;
      return;
    }
    case 'ui/canvasPanned': {
      if (!onBoard) return;
      if (event.metaKey || event.ctrlKey) {
        const next = clampBoardZoom(b.transform.z + (b.transform.z * -event.delta.y) / ZOOM_SENSITIVITY);
        b.transform = centerTransformZoom(b.transform, draft.canvas.size, next, event.mousePosition);
      } else {
        b.transform = { ...b.transform, x: b.transform.x - event.delta.x, y: b.transform.y - event.delta.y };
      }
      b.fitPending = false;
      return;
    }
    case 'ui/canvasZoomStepped': {
      if (!onBoard) return;
      const factor = event.direction === 'in' ? ZOOM_STEP : 1 / ZOOM_STEP;
      b.transform = centerTransformZoom(
        b.transform,
        draft.canvas.size,
        clampBoardZoom(+(b.transform.z * factor).toFixed(4)),
      );
      b.fitPending = false;
      return;
    }
    case 'ui/canvasZoomReset': {
      if (!onBoard) return;
      b.transform = fitPage(draft, b.activePageId);
      b.fitPending = false;
      return;
    }
    case 'ui/canvasResized': {
      if (onBoard && b.open && b.fitPending) {
        b.transform = fitPage(draft, b.activePageId);
        b.fitPending = false;
      }
      return;
    }
    case 'ui/noticeDismissed': {
      b.notice = null;
      return;
    }
    case 'ui/escapePressed': {
      if (!onBoard) return;
      if (b.drawer.open) b.drawer.open = false;
      else if (b.view === 'graph') b.view = 'board';
      return;
    }
  }
};
