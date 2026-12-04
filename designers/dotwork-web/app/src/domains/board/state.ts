// Board domain state: the workspace gallery (`workspace.list`) and the one open LayerThing board,
// look, `.dotwork` or other project, as the Dotwork Studio session (dotwork-studio::Studio /
// WorkspaceHost) describes it. Written ONLY by the board reducer.

import { DEFAULT_TRANSFORM, type Transform } from '@dotwork/stage-protocol';

export type GalleryKind = 'board' | 'look' | 'dotwork' | 'brushwork' | 'skin';

/** One `workspace.list` card: `{id, title, kind, path, updatedAt, thumbnailPath, tags}`. */
export type GalleryCard = {
  id: string;
  title: string;
  kind: GalleryKind;
  path: string;
  updatedAt: number | null;
  thumbnailPath: string | null;
  tags: string[];
};

export type DialValue = number | string | boolean;

/** A look dial as `dials.get` / look.json describe it. */
export type DialSpec = {
  id: string;
  label: string;
  type: string;
  min: number | null;
  max: number | null;
  step: number | null;
  options: string[];
  sweet: DialValue[];
  group: string | null;
  help: string | null;
  hidden: boolean;
  default: DialValue | null;
};

export type GraphNode = {
  id: string;
  title: string;
  note: string | null;
  x: number | null;
  y: number | null;
  dialIds: string[];
};

export type GraphWire = { from: string; to: string; label: string | null };

export type BoardGraph = {
  source: 'graph.json' | 'fallback';
  nodes: GraphNode[];
  wires: GraphWire[];
};

export type LogLine = { time: string | null; level: string; text: string; from: string | null };

export type TriggerInput = { id: string; label: string };

export type CanvasStatus = 'loading' | 'ready' | 'failed';

export type BoardCanvas = {
  id: string;
  title: string;
  page: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  /** The look as the board names it (a folder name or path), or null for a url canvas. */
  look: string | null;
  /** The starter render module that draws this look on the web, or null (placeholder). */
  moduleId: string | null;
  output: string | null;
  url: string | null;
  /** The session's status for the canvas (`board.list`). */
  status: CanvasStatus;
  error: string | null;
  /** Spawned by Claude and not yet looked at. */
  isNew: boolean;
  warnings: string[];
  dials: DialSpec[];
  values: Record<string, DialValue>;
  locked: string[];
  driven: string[];
  graph: BoardGraph | null;
  logs: LogLine[];
  triggers: TriggerInput[];
  /** What the web artwork host says about drawing it. */
  artwork: 'idle' | 'ready' | 'failed';
  artworkError: string | null;
};

export type ActivityEntry = {
  id: string;
  time: string | null;
  canvas: string | null;
  kind: string;
  summary: string;
  who: 'designer' | 'claude' | null;
  canRevert: boolean;
  reverted: boolean;
};

export type BoardPage = { id: string; name: string };

/** What is open, and how it can be changed. */
export type OpenDoc = {
  path: string;
  kind: GalleryKind;
  title: string;
  rev: string | null;
  /** True for a board the server session owns (calls, SSE, save). False for a local look view. */
  live: boolean;
  /** A `.dotwork`, skin or Brushwork summary as `workspace.open` returned it. */
  summary: Record<string, unknown> | null;
  problems: string[];
};

/** UI state kept per board in local storage so a reload comes back where the designer was. */
export type BoardPrefs = {
  view?: 'board' | 'graph';
  drawerOpen?: boolean;
  drawerTab?: 'activity' | 'log';
  pageId?: string | null;
  canvasId?: string | null;
  transforms?: Record<string, Transform>;
};

export type BoardNotice = { kind: 'info' | 'error'; text: string };

export type BoardState = {
  service: 'unknown' | 'ready' | 'unavailable';
  gallery: GalleryCard[];
  open: OpenDoc | null;
  opening: { path: string; kind: GalleryKind; title: string } | null;
  pages: BoardPage[];
  activePageId: string | null;
  canvases: BoardCanvas[];
  selectedCanvasId: string | null;
  view: 'board' | 'graph';
  drawer: { open: boolean; tab: 'activity' | 'log' };
  activity: ActivityEntry[];
  thumbnails: Record<string, string>;
  /** Board viewport (pan & zoom) per page, so switching pages keeps each page's view. */
  transform: Transform;
  transforms: Record<string, Transform>;
  /** A fit is owed once the stage has its real size. */
  fitPending: boolean;
  saving: boolean;
  dirty: boolean;
  syncCount: number;
  lastExternal: string | null;
  notice: BoardNotice | null;
};

export const initialBoardState: BoardState = {
  service: 'unknown',
  gallery: [],
  open: null,
  opening: null,
  pages: [],
  activePageId: null,
  canvases: [],
  selectedCanvasId: null,
  view: 'board',
  drawer: { open: false, tab: 'activity' },
  activity: [],
  thumbnails: {},
  transform: DEFAULT_TRANSFORM,
  transforms: {},
  fitPending: false,
  saving: false,
  dirty: false,
  syncCount: 0,
  lastExternal: null,
  notice: null,
};
