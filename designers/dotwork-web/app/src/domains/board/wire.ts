// Pure normalizers from the Dotwork Studio wire into board state.
//
// The shapes are the public ones of dotwork-studio::Studio and WorkspaceHost:
// - `workspace.list` -> {projects: [{id, title, kind, path, updatedAt, thumbnailPath, tags}]}
// - a board as `upgradeProjectJson` (the original Rust WASM upgrade) turns it into render-project/v2:
//   canvases {id, title, position, size, output_profile, document{nodes[{id:'main', module:<look>}]},
//   dials?, locked?, page?, url?} plus the project's viewport, pages and page
// - snapshot canvases: `board.list` describes {id, title, size, position, page, look, status, error,
//   new, warnings} with `dials.get` ({dials, values, locked, driven}), `graph.get` ({source, nodes,
//   wires}) and `canvas.logs` ({lines}) folded in
// - `activity.list` -> {entries: [{id, time, canvas, kind, summary, who}], cursor}
// Anything missing or malformed is skipped, never thrown.

import type { Size, Transform } from '@dotwork/stage-protocol';
import type { BoardContent } from './events.ts';
import type {
  ActivityEntry,
  BoardCanvas,
  BoardGraph,
  BoardPage,
  CanvasStatus,
  DialSpec,
  DialValue,
  GalleryCard,
  GalleryKind,
  GraphNode,
  GraphWire,
  LogLine,
  TriggerInput,
} from './state.ts';

type Json = Record<string, unknown>;

export const asRecord = (v: unknown): Json | null =>
  v !== null && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : null;
export const asArray = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const asId = (v: unknown): string | null =>
  typeof v === 'string' && v.length > 0 ? v : typeof v === 'number' && Number.isFinite(v) ? String(v) : null;
const asText = (v: unknown): string | null => (typeof v === 'string' && v.trim().length > 0 ? v : null);
const asNumber = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const asPair = (v: unknown): [number, number] | null => {
  const a = asArray(v);
  const x = asNumber(a[0]);
  const y = asNumber(a[1]);
  return x !== null && y !== null ? [x, y] : null;
};
const isDialValue = (v: unknown): v is DialValue =>
  (typeof v === 'number' && Number.isFinite(v)) || typeof v === 'string' || typeof v === 'boolean';
const strings = (v: unknown): string[] => asArray(v).filter((s): s is string => typeof s === 'string');
const dialValues = (v: unknown): Record<string, DialValue> => {
  const out: Record<string, DialValue> = {};
  for (const [k, val] of Object.entries(asRecord(v) ?? {})) if (isDialValue(val)) out[k] = val;
  return out;
};

// MARK: - Looks -> web render modules

/**
 * The starter render module that draws a LayerThing look on the web. Only looks whose dials match a
 * module's params one for one are listed; any other look shows its status and dials over a
 * placeholder rather than the wrong art.
 */
const LOOK_MODULES: Record<string, string> = {
  pop: 'layerthing-pop',
  specks: 'specks-wgsl',
  tide: 'tide-wgsl',
  screen: 'screen-wgsl',
  poster: 'layerthing-poster',
};

const STARTER_MODULE_IDS = new Set([
  'currents-wgsl',
  'tide-wgsl',
  'screen-wgsl',
  'layerthing-poster',
  'omono-icon-wgsl',
  'specks-wgsl',
  'riso-print',
  'layerthing-pop',
]);

/** `pop`, `examples/pop`, `/abs/pop/look.json` and `pop/` all name the look `pop`. */
export function lookKey(look: string | null | undefined): string | null {
  if (!look) return null;
  const parts = look
    .replace(/\\/g, '/')
    .replace(/\/look\.json$/i, '')
    .split('/')
    .filter(Boolean);
  const last = parts[parts.length - 1];
  return last ? last.toLowerCase() : null;
}

export function lookModuleFor(look: string | null | undefined): string | null {
  const key = lookKey(look);
  if (!key) return null;
  if (STARTER_MODULE_IDS.has(key)) return key;
  return LOOK_MODULES[key] ?? null;
}

// MARK: - Gallery

const KINDS: GalleryKind[] = ['board', 'look', 'dotwork', 'brushwork', 'skin'];

export const galleryKind = (v: unknown): GalleryKind | null =>
  KINDS.find((k) => k === v) ?? null;

export function normalizeGallery(result: unknown): GalleryCard[] {
  const list = Array.isArray(result) ? result : asArray(asRecord(result)?.projects);
  const cards: GalleryCard[] = [];
  const seen = new Set<string>();
  for (const raw of list) {
    const r = asRecord(raw);
    const path = asText(r?.path) ?? asText(r?.id);
    const kind = galleryKind(r?.kind);
    if (!r || !path || !kind || seen.has(path)) continue;
    seen.add(path);
    cards.push({
      id: asText(r.id) ?? path,
      title: asText(r.title) ?? fileStem(path),
      kind,
      path,
      updatedAt: asNumber(r.updatedAt),
      thumbnailPath: asText(r.thumbnailPath),
      tags: strings(r.tags),
    });
  }
  return cards;
}

/** The kind a path most likely is, for a `?board=` link (the server's open says for sure). */
export function guessKind(path: string): GalleryKind {
  if (/\.(layerthing|zip)$/i.test(path)) return 'board';
  if (/\.dotwork(\.json)?$/i.test(path)) return 'dotwork';
  if (/(^|\/)skin\.json$/i.test(path)) return 'skin';
  if (/(^|\/)book\.json$/i.test(path)) return 'brushwork';
  return 'look';
}

export function fileStem(path: string): string {
  const base = path.replace(/\\/g, '/').replace(/\/+$/, '').split('/').pop() ?? path;
  return base.replace(/\.(layerthing|dotwork|json|zip)$/i, '') || base;
}

/** An authorized file through the server, for `<img src>` and fetch. */
export const fileUrl = (path: string): string => `/api/dotwork/file?path=${encodeURIComponent(path)}`;

// MARK: - Dials

export function normalizeDialSpec(raw: unknown): DialSpec | null {
  const r = asRecord(raw);
  const id = asText(r?.id);
  if (!r || !id) return null;
  const type = asText(r.type) ?? (typeof r.default === 'boolean' ? 'bool' : 'number');
  const sweet = asArray(r.sweet).filter(isDialValue);
  return {
    id,
    label: asText(r.label) ?? id,
    type,
    min: asNumber(r.min),
    max: asNumber(r.max),
    step: asNumber(r.step),
    options: asArray(r.options)
      .map((o) => (typeof o === 'string' ? o : asText(asRecord(o)?.id)))
      .filter((o): o is string => Boolean(o)),
    sweet,
    group: asText(r.group),
    help: asText(r.help),
    hidden: r.hidden === true,
    default: isDialValue(r.default) ? r.default : null,
  };
}

export type DialState = {
  dials: DialSpec[];
  values: Record<string, DialValue>;
  locked: string[] | null;
  driven: string[];
};

/** `dials.get` ({dials, values, locked, driven}), a look's dial list, or a plain values map. */
export function readDials(raw: unknown): DialState | null {
  if (Array.isArray(raw)) {
    const dials = raw.map(normalizeDialSpec).filter((d): d is DialSpec => d !== null);
    return { dials, values: defaultsOf(dials), locked: null, driven: [] };
  }
  const r = asRecord(raw);
  if (!r) return null;
  if (Array.isArray(r.dials)) {
    const dials = r.dials.map(normalizeDialSpec).filter((d): d is DialSpec => d !== null);
    const inline: Record<string, DialValue> = {};
    for (const d of r.dials) {
      const rec = asRecord(d);
      const id = asText(rec?.id);
      const value = rec?.value;
      if (id && isDialValue(value)) inline[id] = value;
    }
    const driven = Array.isArray(r.driven) ? strings(r.driven) : Object.keys(asRecord(r.driven) ?? {});
    return {
      dials,
      values: { ...defaultsOf(dials), ...inline, ...dialValues(r.values) },
      locked: Array.isArray(r.locked) ? strings(r.locked) : null,
      driven,
    };
  }
  return { dials: [], values: dialValues(r.values ?? r), locked: Array.isArray(r.locked) ? strings(r.locked) : null, driven: [] };
}

export function defaultsOf(dials: DialSpec[]): Record<string, DialValue> {
  const out: Record<string, DialValue> = {};
  for (const d of dials) if (d.default !== null) out[d.id] = d.default;
  return out;
}

const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

/** The value a dial takes for an edit, or null when it can't take it (as the session refuses). */
export function coerceDial(spec: DialSpec | undefined, value: DialValue): DialValue | null {
  if (!spec) return value;
  switch (spec.type) {
    case 'number': {
      const n = typeof value === 'number' ? value : Number(value);
      if (!Number.isFinite(n)) return null;
      const lo = spec.min ?? -Infinity;
      const hi = spec.max ?? Infinity;
      return Math.min(hi, Math.max(lo, n));
    }
    case 'color':
      return typeof value === 'string' && HEX.test(value) ? value.toLowerCase() : null;
    case 'choice':
      return typeof value === 'string' && (spec.options.length === 0 || spec.options.includes(value)) ? value : null;
    case 'bool':
    case 'toggle':
      return typeof value === 'boolean' ? value : value === 'true' ? true : value === 'false' ? false : null;
    case 'seed':
      return typeof value === 'number' ? String(Math.round(value)) : String(value);
    default:
      return value;
  }
}

// MARK: - Look & graph

export type LookInfo = { name: string | null; dials: DialSpec[]; triggers: TriggerInput[]; sizes: string[] };

export function readLook(raw: unknown): LookInfo | null {
  const r = asRecord(raw);
  if (!r) return null;
  const dials = asArray(r.dials).map(normalizeDialSpec).filter((d): d is DialSpec => d !== null);
  return { name: asText(r.name), dials, triggers: readTriggers(r.inputs), sizes: strings(r.sizes) };
}

function readTriggers(raw: unknown): TriggerInput[] {
  const out: TriggerInput[] = [];
  for (const item of asArray(raw)) {
    const r = asRecord(item);
    const id = asText(r?.id);
    const kind = asText(r?.type) ?? asText(r?.kind);
    if (r && id && kind === 'trigger') out.push({ id, label: asText(r.label) ?? id });
  }
  return out;
}

/** `graph.get` ({source, nodes[{id, title, note, position, dials[spec+value]}], wires}) or graph.json. */
export function readGraph(raw: unknown): BoardGraph | null {
  const r = asRecord(raw);
  if (!r || !Array.isArray(r.nodes)) return null;
  const nodes: GraphNode[] = [];
  for (const item of r.nodes) {
    const n = asRecord(item);
    const id = asText(n?.id);
    if (!n || !id) continue;
    const pos = asPair(n.position);
    nodes.push({
      id,
      title: asText(n.title) ?? id,
      note: asText(n.note),
      x: pos?.[0] ?? null,
      y: pos?.[1] ?? null,
      dialIds: asArray(n.dials)
        .map((d) => (typeof d === 'string' ? d : asText(asRecord(d)?.id)))
        .filter((d): d is string => Boolean(d)),
    });
  }
  const wires: GraphWire[] = [];
  for (const item of asArray(r.wires)) {
    const w = asRecord(item);
    const from = asText(w?.from);
    const to = asText(w?.to);
    if (w && from && to) wires.push({ from, to, label: asText(w.label) });
  }
  return { source: r.source === 'fallback' ? 'fallback' : 'graph.json', nodes, wires };
}

/** The node view a look without graph.json gets: one node per dial group, wired into the canvas. */
export function fallbackGraph(dials: DialSpec[]): BoardGraph {
  const groups = new Map<string, string[]>();
  for (const d of dials) {
    if (d.hidden) continue;
    const g = d.group ?? 'Dials';
    groups.set(g, [...(groups.get(g) ?? []), d.id]);
  }
  const nodes: GraphNode[] = [...groups.entries()].map(([g, ids]) => ({
    id: `group:${g}`,
    title: g,
    note: null,
    x: null,
    y: null,
    dialIds: ids,
  }));
  nodes.push({ id: 'canvas', title: 'Canvas', note: null, x: null, y: null, dialIds: [] });
  const wires = nodes.slice(0, -1).map((n) => ({ from: n.id, to: 'canvas', label: null }));
  return { source: 'fallback', nodes, wires };
}

/** Graph columns by wire depth, for laying nodes out left to right. */
export function graphColumns(graph: BoardGraph): string[][] {
  const depth = new Map<string, number>(graph.nodes.map((n) => [n.id, 0]));
  for (let pass = 0; pass < graph.nodes.length; pass += 1) {
    let changed = false;
    for (const w of graph.wires) {
      const from = depth.get(w.from);
      const to = depth.get(w.to);
      if (from === undefined || to === undefined) continue;
      if (to < from + 1) {
        depth.set(w.to, from + 1);
        changed = true;
      }
    }
    if (!changed) break;
  }
  const columns: string[][] = [];
  for (const n of graph.nodes) {
    const d = Math.min(depth.get(n.id) ?? 0, graph.nodes.length);
    while (columns.length <= d) columns.push([]);
    columns[d].push(n.id);
  }
  return columns.filter((c) => c.length > 0);
}

// MARK: - Logs & activity

export function readLogs(raw: unknown): LogLine[] {
  const list = Array.isArray(raw) ? raw : asArray(asRecord(raw)?.lines);
  const out: LogLine[] = [];
  for (const item of list) {
    const r = asRecord(item);
    if (typeof item === 'string') {
      out.push({ time: null, level: 'info', text: item, from: null });
      continue;
    }
    const text = asText(r?.text) ?? asText(r?.message);
    if (!r || !text) continue;
    out.push({ time: asId(r.time), level: asText(r.level) ?? 'info', text, from: asText(r.from) });
  }
  return out;
}

const REVERTIBLE = new Set(['dials', 'roll', 'reset', 'spawn', 'close', 'move', 'resize', 'lock', 'page']);

export function readActivity(raw: unknown): ActivityEntry[] {
  const list = Array.isArray(raw) ? raw : asArray(asRecord(raw)?.entries);
  const out: ActivityEntry[] = [];
  for (const item of list) {
    const r = asRecord(item);
    const id = asId(r?.id);
    if (!r || !id) continue;
    const kind = asText(r.kind) ?? 'change';
    const who = r.who === 'claude' || r.who === 'designer' ? r.who : null;
    out.push({
      id,
      time: asId(r.time),
      canvas: asText(r.canvas),
      kind,
      summary: asText(r.summary) ?? kind,
      who,
      canRevert: typeof r.canRevert === 'boolean' ? r.canRevert : REVERTIBLE.has(kind),
      reverted: r.reverted === true,
    });
  }
  return out;
}

// MARK: - Boards

function readStatus(v: unknown): CanvasStatus | null {
  return v === 'loading' || v === 'ready' || v === 'failed' ? v : null;
}

function readPages(project: Json | null): BoardPage[] {
  const pages: BoardPage[] = [];
  for (const item of asArray(project?.pages)) {
    const r = asRecord(item);
    const id = asText(r?.id);
    if (r && id && !pages.some((p) => p.id === id)) pages.push({ id, name: asText(r.name) ?? id });
  }
  return pages;
}

type CanvasDraft = Omit<BoardCanvas, 'artwork' | 'artworkError'>;

function canvasFromProject(raw: unknown): CanvasDraft | null {
  const r = asRecord(raw);
  const id = asId(r?.id);
  if (!r || !id) return null;
  const doc = asRecord(r['document']);
  const node = asRecord(asArray(doc?.nodes)[0]);
  const look = asText(r.look) ?? asText(node?.module);
  const [x, y] = asPair(r.position) ?? [0, 0];
  const [width, height] = asPair(r.size) ?? [1080, 1080];
  return {
    id,
    title: asText(r.title) ?? asText(r.name) ?? id,
    page: asText(r.page),
    x,
    y,
    width: Math.max(1, width),
    height: Math.max(1, height),
    look,
    moduleId: lookModuleFor(look),
    output: asText(r.output_profile) ?? asText(r.output),
    url: asText(r.url),
    status: 'ready',
    error: null,
    isNew: false,
    warnings: [],
    dials: [],
    values: { ...dialValues(node?.params), ...dialValues(r.dials) },
    locked: strings(r.locked),
    driven: [],
    graph: null,
    logs: [],
    triggers: [],
  };
}

/** Folds a snapshot canvas (board.list describe + dials/graph/logs/look) over the file's canvas. */
function mergeLive(base: CanvasDraft | null, raw: unknown): CanvasDraft | null {
  const e = asRecord(raw);
  const id = asId(e?.id) ?? base?.id ?? null;
  if (!id) return null;
  const c: CanvasDraft = base ?? {
    id,
    title: id,
    page: null,
    x: 0,
    y: 0,
    width: 1080,
    height: 1080,
    look: null,
    moduleId: null,
    output: null,
    url: null,
    status: 'ready',
    error: null,
    isNew: false,
    warnings: [],
    dials: [],
    values: {},
    locked: [],
    driven: [],
    graph: null,
    logs: [],
    triggers: [],
  };
  if (!e) return c;
  const lookJson = asRecord(e.look) ?? asRecord(e.lookJson);
  const lookInfo = readLook(lookJson);
  const look = asText(e.look) ?? c.look ?? asText(e.folder) ?? lookInfo?.name ?? null;
  const pos = asPair(e.position);
  const size = asPair(e.size);
  const fromLook = lookInfo ? { dials: lookInfo.dials, values: defaultsOf(lookInfo.dials) } : null;
  const live = readDials(e.dials);
  const dials = live && live.dials.length > 0 ? live.dials : (fromLook?.dials ?? c.dials);
  const values = {
    ...defaultsOf(dials),
    ...c.values,
    ...(live ? live.values : {}),
    ...dialValues(e.values),
  };
  const graph = readGraph(e.graph) ?? c.graph;
  return {
    ...c,
    title: asText(e.title) ?? asText(e.name) ?? c.title,
    page: asText(e.page) ?? c.page,
    x: pos ? pos[0] : c.x,
    y: pos ? pos[1] : c.y,
    width: size ? Math.max(1, size[0]) : c.width,
    height: size ? Math.max(1, size[1]) : c.height,
    look,
    moduleId: lookModuleFor(look) ?? lookModuleFor(asText(e.folder)) ?? c.moduleId,
    output: asText(e.output) ?? c.output,
    url: asText(e.url) ?? c.url,
    status: readStatus(e.status) ?? c.status,
    error: asText(e.error),
    isNew: e.new === true,
    warnings: strings(e.warnings),
    dials,
    values,
    locked: live?.locked ?? (Array.isArray(e.locked) ? strings(e.locked) : c.locked),
    driven: live?.driven ?? [],
    graph,
    logs: readLogs(e.logs),
    triggers: lookInfo?.triggers.length ? lookInfo.triggers : readTriggers(asRecord(e.states)?.inputs ?? e.inputs),
  };
}

/**
 * A board's content from its project (render-project/v2 from upgradeProjectJson, or the
 * layerthing.board itself when no upgrade is at hand) and the session's live canvases and activity.
 */
export function normalizeBoardContent(input: {
  project: unknown;
  canvases?: unknown;
  activity?: unknown;
}): BoardContent {
  const project = asRecord(input.project);
  let pages = readPages(project);
  const drafts: CanvasDraft[] = [];
  const order: string[] = [];
  const byId = new Map<string, CanvasDraft>();
  for (const raw of asArray(project?.canvases)) {
    const c = canvasFromProject(raw);
    if (c && !byId.has(c.id)) {
      byId.set(c.id, c);
      order.push(c.id);
    }
  }
  const liveList = Array.isArray(input.canvases) ? input.canvases : asArray(asRecord(input.canvases)?.canvases);
  for (const raw of liveList) {
    const id = asId(asRecord(raw)?.id);
    if (!id) continue;
    const merged = mergeLive(byId.get(id) ?? null, raw);
    if (!merged) continue;
    if (!byId.has(id)) order.push(id);
    byId.set(id, merged);
  }
  for (const id of order) {
    const c = byId.get(id);
    if (!c) continue;
    if (!c.graph && c.dials.length > 0) c.graph = fallbackGraph(c.dials);
    drafts.push(c);
  }
  if (pages.length === 0) {
    const named = [...new Set(drafts.map((c) => c.page).filter((p): p is string => Boolean(p)))];
    pages = named.length > 0 ? named.map((id) => ({ id, name: id })) : [{ id: 'p1', name: 'Page 1' }];
  }
  const firstPage = pages[0].id;
  const canvases: BoardCanvas[] = drafts.map((c) => ({
    ...c,
    page: c.page && pages.some((p) => p.id === c.page) ? c.page : firstPage,
    artwork: 'idle',
    artworkError: null,
  }));
  const named = asText(project?.page);
  const activePageId = named && pages.some((p) => p.id === named) ? named : firstPage;
  const vp = asRecord(project?.viewport);
  const center = asPair(vp?.center);
  const zoom = asNumber(vp?.zoom);
  return {
    pages,
    activePageId,
    canvases,
    activity: readActivity(input.activity),
    viewport: center && zoom && zoom > 0 ? { cx: center[0], cy: center[1], zoom } : null,
  };
}

/** A look folder opened without a board: one canvas showing it, on one page. */
export function lookContent(input: { title: string; path: string; look: unknown; graph: unknown }): BoardContent {
  const info = readLook(input.look);
  const dials = info?.dials ?? [];
  const [width, height] = sizeFor(info?.sizes[0] ?? null);
  const graph = readGraph(input.graph) ?? (dials.length > 0 ? fallbackGraph(dials) : null);
  const name = info?.name ?? input.title;
  const look = lookKey(input.path) ?? name;
  const canvas: BoardCanvas = {
    id: 'look',
    title: name,
    page: 'p1',
    x: 0,
    y: 0,
    width,
    height,
    look,
    moduleId: lookModuleFor(look),
    output: null,
    url: null,
    status: info ? 'ready' : 'failed',
    error: info ? null : 'look.json did not read.',
    isNew: false,
    warnings: [],
    dials,
    values: defaultsOf(dials),
    locked: [],
    driven: [],
    graph,
    logs: [],
    triggers: info?.triggers ?? [],
    artwork: 'idle',
    artworkError: null,
  };
  return {
    pages: [{ id: 'p1', name }],
    activePageId: 'p1',
    canvases: [canvas],
    activity: [],
    viewport: null,
  };
}

/** `1:1` -> 1080x1080, `4:5` -> 1080x1350, `a4` -> 1080x1527, else square. */
export function sizeFor(size: string | null): [number, number] {
  const m = size ? /^(\d+(?:\.\d+)?):(\d+(?:\.\d+)?)$/.exec(size) : null;
  if (m) {
    const w = Number(m[1]);
    const h = Number(m[2]);
    if (w > 0 && h > 0) return [1080, Math.round((1080 * h) / w)];
  }
  if (size && /^a\d$/i.test(size)) return [1080, Math.round(1080 * Math.SQRT2)];
  return [1080, 1080];
}

export const emptyContent = (): BoardContent => ({
  pages: [],
  activePageId: null,
  canvases: [],
  activity: [],
  viewport: null,
});

// MARK: - Viewport

export const BOARD_MIN_ZOOM = 0.02;
export const BOARD_MAX_ZOOM = 4;
export const clampBoardZoom = (z: number) => Math.min(BOARD_MAX_ZOOM, Math.max(BOARD_MIN_ZOOM, z));

export type Bounds = { minX: number; minY: number; maxX: number; maxY: number };

export function pageBounds(canvases: BoardCanvas[], pageId: string | null): Bounds | null {
  let b: Bounds | null = null;
  for (const c of canvases) {
    if (pageId && c.page !== pageId) continue;
    b = b
      ? {
          minX: Math.min(b.minX, c.x),
          minY: Math.min(b.minY, c.y),
          maxX: Math.max(b.maxX, c.x + c.width),
          maxY: Math.max(b.maxY, c.y + c.height),
        }
      : { minX: c.x, minY: c.y, maxX: c.x + c.width, maxY: c.y + c.height };
  }
  return b;
}

export type Insets = { left: number; right: number; top: number; bottom: number };

/** The transform that fits `bounds` into the stage between the panels. */
export function fitTransform(bounds: Bounds | null, size: Size, insets: Insets): Transform {
  const pad = 28;
  const availW = Math.max(120, size.width - insets.left - insets.right - pad * 2);
  const availH = Math.max(120, size.height - insets.top - insets.bottom - pad * 2);
  if (!bounds) return { x: insets.left + pad, y: insets.top + pad, z: 1 };
  const bw = Math.max(1, bounds.maxX - bounds.minX);
  const bh = Math.max(1, bounds.maxY - bounds.minY);
  const z = clampBoardZoom(Math.min(availW / bw, availH / bh, 1));
  const cx = (bounds.minX + bounds.maxX) / 2;
  const cy = (bounds.minY + bounds.maxY) / 2;
  return {
    x: Math.round(insets.left + pad + availW / 2 - cx * z),
    y: Math.round(insets.top + pad + availH / 2 - cy * z),
    z,
  };
}

/** The board file's own viewport: `center` in board units at the middle of the stage. */
export function viewportTransform(vp: { cx: number; cy: number; zoom: number }, size: Size): Transform {
  const z = clampBoardZoom(vp.zoom);
  return { x: Math.round(size.width / 2 - vp.cx * z), y: Math.round(size.height / 2 - vp.cy * z), z };
}
