import type {
  ActivityEntry,
  BoardCanvas,
  BoardPage,
  BoardPrefs,
  DialValue,
  GalleryCard,
  GalleryKind,
  OpenDoc,
} from './state.ts';

/** What a board snapshot carries once normalized (see wire.ts). */
export type BoardContent = {
  pages: BoardPage[];
  activePageId: string | null;
  canvases: BoardCanvas[];
  activity: ActivityEntry[];
  viewport: { cx: number; cy: number; zoom: number } | null;
};

export type BoardEvent =
  // Designer acts (containers and the window engine's keyboard shortcuts)
  | { type: 'ui/galleryCardOpened'; path: string; kind: GalleryKind; title: string }
  | { type: 'ui/boardPageSelected'; pageId: string }
  | { type: 'ui/boardCanvasSelected'; canvasId: string }
  | { type: 'ui/boardCanvasDragged'; canvasId: string; x: number; y: number; done: boolean }
  | { type: 'ui/boardCanvasReloaded'; canvasId: string }
  | { type: 'ui/boardDialChanged'; canvasId: string; dialId: string; value: DialValue }
  | { type: 'ui/boardDialLockToggled'; canvasId: string; dialId: string; locked: boolean }
  | { type: 'ui/boardDialsRolled'; canvasId: string; dialIds?: string[] }
  | { type: 'ui/boardDialsReset'; canvasId: string }
  | { type: 'ui/boardInputTriggered'; canvasId: string; inputId: string }
  | { type: 'ui/boardViewToggled'; view?: 'board' | 'graph' }
  | { type: 'ui/boardDrawerToggled' }
  | { type: 'ui/boardDrawerTabSelected'; tab: 'activity' | 'log'; fromKey?: boolean }
  | { type: 'ui/activityReverted'; entryId: string }
  | { type: 'ui/boardSavePressed' }
  | { type: 'ui/boardReloadPressed' }
  | { type: 'ui/boardFitPressed' }
  | { type: 'ui/boardDragPanned'; dx: number; dy: number }
  // Facts from the board engine (the Dotwork Studio session over /api/dotwork)
  | { type: 'board/serviceChecked'; available: boolean; gallery: GalleryCard[] }
  | {
      type: 'board/opened';
      doc: OpenDoc;
      content: BoardContent;
      prefs: BoardPrefs | null;
    }
  | { type: 'board/openFailed'; path: string; said: string }
  | { type: 'board/synced'; path: string; rev: string | null; content: BoardContent; external: string | null }
  | { type: 'board/saved'; path: string; rev: string | null }
  | { type: 'board/dialsApplied'; canvasId: string; values: Record<string, DialValue>; locked?: string[] }
  | { type: 'board/callFailed'; command: string; said: string }
  | { type: 'board/reverted'; entryId: string };
