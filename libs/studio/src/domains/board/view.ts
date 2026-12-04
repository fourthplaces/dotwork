// Pure view models for the board containers: dial sections, graph columns, activity and log rows,
// and project summaries. Shapes match the @dotwork/ui board views structurally.

import type { InspectorControlSpec, InspectorSection } from '@dotwork/stage-protocol';
import type { BoardCanvas, BoardState, DialSpec, DialValue, GalleryCard, OpenDoc } from './state.ts';
import { fileStem, fileUrl, graphColumns, lookKey } from './wire.ts';

function sliderStep(d: DialSpec, lo: number, hi: number): number {
  if (d.step && d.step > 0) return d.step;
  const span = hi - lo;
  return span > 20 ? 1 : span > 2 ? 0.1 : 0.01;
}

export function dialControl(d: DialSpec, value: DialValue | undefined, locked: boolean): InspectorControlSpec {
  const base = { id: d.id, label: d.label, locked, lockable: true };
  switch (d.type) {
    case 'number': {
      const n = typeof value === 'number' ? value : typeof d.default === 'number' ? d.default : 0;
      const lo = d.min ?? Math.min(0, n);
      const hi = d.max ?? Math.max(1, n);
      const sweet = d.sweet.filter((s): s is number => typeof s === 'number');
      return {
        kind: 'slider',
        ...base,
        value: n,
        min: lo,
        max: hi,
        step: sliderStep(d, lo, hi),
        sweetRange: sweet.length >= 2 ? [sweet[0], sweet[1]] : undefined,
        livePreview: true,
      };
    }
    case 'color':
      return {
        kind: 'color',
        ...base,
        value: typeof value === 'string' ? value : typeof d.default === 'string' ? d.default : '#000000',
        swatches: d.sweet.filter((s): s is string => typeof s === 'string'),
      };
    case 'choice': {
      const v = typeof value === 'string' ? value : String(d.default ?? d.options[0] ?? '');
      const options = d.options.includes(v) || !v ? d.options : [v, ...d.options];
      return { kind: 'select', ...base, value: v, options: options.map((o) => ({ value: o, label: o })) };
    }
    case 'seed':
      return { kind: 'seed', ...base, value: value === undefined ? String(d.default ?? '') : String(value) };
    case 'bool':
    case 'toggle':
      return { kind: 'toggle', ...base, value: value === true };
    default:
      return { kind: 'text', id: d.id, label: d.label, value: value === undefined ? '' : String(value) };
  }
}

/** The selected canvas's dials as inspector sections, one per dial group, in look order. */
export function dialSections(c: BoardCanvas | null): InspectorSection[] {
  if (!c) return [];
  const groups = new Map<string, InspectorControlSpec[]>();
  for (const d of c.dials) {
    if (d.hidden) continue;
    const g = d.group ?? 'Dials';
    groups.set(g, [...(groups.get(g) ?? []), dialControl(d, c.values[d.id], c.locked.includes(d.id))]);
  }
  return [...groups.entries()].map(([g, controls]): InspectorSection => ({
    id: `${c.id}:${g}`,
    title: g,
    scope: 'entity',
    role: 'dials',
    targetId: c.id,
    controls,
  }));
}

export type GraphNodeModel = {
  id: string;
  title: string;
  note: string | null;
  section: InspectorSection | null;
  isOutput: boolean;
};

/** The canvas's node view in columns by wire depth, each node carrying its own editable dials. */
export function graphModel(c: BoardCanvas | null): {
  columns: GraphNodeModel[][];
  wires: Array<{ from: string; to: string; label: string | null }>;
  source: 'graph.json' | 'fallback';
} {
  if (!c || !c.graph) return { columns: [], wires: [], source: 'fallback' };
  const graph = c.graph;
  const byId = new Map(c.dials.map((d) => [d.id, d]));
  const used = new Set<string>();
  const hasOut = new Set(graph.wires.map((w) => w.from));
  const sectionFor = (id: string, title: string, dialIds: string[]): InspectorSection | null => {
    const controls: InspectorControlSpec[] = [];
    for (const dialId of dialIds) {
      const d = byId.get(dialId);
      if (!d) continue;
      used.add(dialId);
      controls.push(dialControl(d, c.values[dialId], c.locked.includes(dialId)));
    }
    return controls.length > 0
      ? { id: `${c.id}:node:${id}`, title, scope: 'entity', role: 'dials', targetId: c.id, controls }
      : null;
  };
  const nodes = new Map(
    graph.nodes.map((n) => [
      n.id,
      {
        id: n.id,
        title: n.title,
        note: n.note,
        section: sectionFor(n.id, n.title, n.dialIds),
        isOutput: !hasOut.has(n.id) && (n.dialIds.length === 0 || n.id === 'canvas'),
      } as GraphNodeModel,
    ]),
  );
  const wires = [...graph.wires];
  const leftover = c.dials.filter((d) => !d.hidden && !used.has(d.id)).map((d) => d.id);
  const columns: GraphNodeModel[][] = graphColumns(graph).map((col) =>
    col.map((id) => nodes.get(id)).filter((n): n is GraphNodeModel => Boolean(n)),
  );
  if (leftover.length > 0) {
    const section = sectionFor('__other', 'Other dials', leftover);
    if (section) {
      (columns[0] ?? (columns[0] = [])).push({
        id: '__other',
        title: 'Other dials',
        note: 'Dials graph.json does not place on a node.',
        section,
        isOutput: false,
      });
    }
  }
  if (![...nodes.values()].some((n) => n.isOutput)) {
    const sinks = graph.nodes.filter((n) => !hasOut.has(n.id)).map((n) => n.id);
    columns.push([{ id: '__canvas', title: 'Canvas', note: null, section: null, isOutput: true }]);
    for (const s of sinks) wires.push({ from: s, to: '__canvas', label: null });
  }
  return { columns: columns.filter((col) => col.length > 0), wires, source: graph.source };
}

export function canvasSubtitle(c: BoardCanvas): string | null {
  const parts = [lookKey(c.look) ?? (c.url ? 'url' : null), c.output].filter(Boolean);
  return parts.length > 0 ? parts.join(' · ') : null;
}

export function activityRows(b: BoardState) {
  const titles = new Map(b.canvases.map((c) => [c.id, c.title]));
  return b.activity.map((e) => ({
    id: e.id,
    time: e.time,
    who: e.who,
    canvasTitle: e.canvas ? (titles.get(e.canvas) ?? e.canvas) : null,
    kind: e.kind,
    summary: e.summary,
    canRevert: e.canRevert,
    reverted: e.reverted,
  }));
}

/** The selected canvas's log, or every canvas's on the page when none is selected. */
export function logRows(b: BoardState) {
  const selected = b.canvases.find((c) => c.id === b.selectedCanvasId) ?? null;
  const scope = selected ? [selected] : b.canvases.filter((c) => c.page === b.activePageId);
  const rows: Array<{ key: string; time: string | null; level: string; text: string; canvasTitle: string | null }> = [];
  for (const c of scope) {
    if (c.error) rows.push({ key: `${c.id}:error`, time: null, level: 'error', text: c.error, canvasTitle: selected ? null : c.title });
    if (c.artworkError) {
      rows.push({ key: `${c.id}:art`, time: null, level: 'warn', text: `Web renderer: ${c.artworkError}`, canvasTitle: selected ? null : c.title });
    }
    c.logs.forEach((l, i) => {
      rows.push({ key: `${c.id}:${i}`, time: l.time, level: l.level, text: l.text, canvasTitle: selected ? null : c.title });
    });
  }
  return { rows, scope: selected ? selected.title : null };
}

const show = (v: unknown): string | null => {
  if (v === null || v === undefined || v === '') return null;
  if (Array.isArray(v)) {
    const items = v.map((x) => (typeof x === 'object' && x !== null ? String((x as { id?: unknown }).id ?? '') : String(x)));
    return items.filter(Boolean).join(', ') || null;
  }
  if (typeof v === 'object') {
    const entries = Object.entries(v as Record<string, unknown>).filter(([, x]) => x !== null && x !== undefined);
    return entries.length > 0 ? entries.map(([k, x]) => `${k} ${String(x)}`).join(' · ') : null;
  }
  if (typeof v === 'boolean') return v ? 'yes' : 'no';
  return String(v);
};

const LABELS: Record<string, string> = {
  container: 'Container',
  format: 'Format',
  version: 'Version',
  runtimeClass: 'Runtime',
  skinHash: 'Skin hash',
  document: 'Document',
  modules: 'Modules',
  params: 'Params',
  slots: 'Slots',
  scenes: 'Scenes',
  stages: 'Stages',
  platforms: 'Platforms',
  shaders: 'Shaders',
  assets: 'Assets',
  chunks: 'Chunks',
  poster: 'Poster',
  config: 'Config',
  receipt: 'Receipt',
  name: 'Name',
  about: 'About',
  passes: 'Passes',
  passKinds: 'Pass kinds',
  signals: 'Signals',
  output: 'Output',
  entities: 'Entities',
  backplates: 'Backplates',
};

/** What `workspace.open` said about a `.dotwork`, skin or Brushwork book, as label/value rows. */
export function summaryRows(doc: OpenDoc | null): Array<{ label: string; value: string }> {
  if (!doc?.summary) return [];
  const rows: Array<{ label: string; value: string }> = [{ label: 'File', value: doc.path }];
  for (const [key, label] of Object.entries(LABELS)) {
    const value = show(doc.summary[key]);
    if (value) rows.push({ label, value });
  }
  return rows;
}

export const KIND_LABEL: Record<OpenDoc['kind'], string> = {
  board: 'Board',
  look: 'Look',
  dotwork: 'Bundle',
  brushwork: 'Brushwork',
  skin: 'Skin',
};

/** Gallery cards for the home screen; thumbnails only where the server named one. */
export function workspaceCards(gallery: GalleryCard[]) {
  return gallery.map((g) => {
    const parts = g.path.replace(/\\/g, '/').split('/').filter(Boolean);
    return {
      path: g.path,
      title: g.title,
      kind: g.kind,
      subtitle: parts.length > 1 ? `${parts[parts.length - 2]}/${parts[parts.length - 1]}` : fileStem(g.path),
      tags: g.tags,
      previewUrl: g.thumbnailPath ? fileUrl(g.thumbnailPath) : null,
    };
  });
}
