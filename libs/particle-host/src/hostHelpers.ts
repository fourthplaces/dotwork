// Pure stateless style-delta, entity-extraction, and layer-node helpers for `mainHost.ts`.

import type { ShowHandle, strokePainter } from "@dotwork/particle-shapes";
import {
  DEFAULT_STYLE_KNOBS,
  type BookBackplate,
  type BookDocument,
  type BookHold,
  type Box,
  type InspectorControlValue,
  type LayerNode,
  type RenderedEntity,
  type RenderStyle,
  type SurfaceId,
  type Swatch,
  type VariantPatchItem,
} from "./protocol.ts";
import { DEFAULT_PALETTE } from "./palette.ts";
import { particleInspectorAdapter } from "./inspector.ts";
import { computeEntityNormRect, type PaintingResolver } from "./rendererCore.ts";

export function hexToRgbUnit(hex: string): [number, number, number] | null {
  const s = hex.trim().replace(/^#/, '');
  if (s.length === 3) {
    return [
      parseInt(s[0]! + s[0]!, 16) / 255,
      parseInt(s[1]! + s[1]!, 16) / 255,
      parseInt(s[2]! + s[2]!, 16) / 255,
    ];
  }
  if (s.length === 6 || s.length === 8) {
    const r = parseInt(s.slice(0, 2), 16);
    const g = parseInt(s.slice(2, 4), 16);
    const b = parseInt(s.slice(4, 6), 16);
    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return null;
    return [r / 255, g / 255, b / 255];
  }
  return null;
}

export interface StyleDelta {
  look?: string;
  knobs?: Partial<RenderStyle['knobs']>;
  overrides?: Record<string, unknown>;
}

export interface ParticleSavedVariant {
  id: string;
  label: string;
  sceneIndex: number;
  style: RenderStyle;
  delta: StyleDelta;
}

export interface ParticleEphemeralCandidate {
  id: string;
  label: string;
  exploredOutsideSweet: boolean;
  values: Record<string, InspectorControlValue>;
  patches: VariantPatchItem[];
}

export interface SurfaceCheckpoint {
  style: RenderStyle;
  baseStyle: RenderStyle;
  sceneIndex: number;
  activeVariantIds: string[];
  savedVariants: ParticleSavedVariant[];
  comboOverrides: Record<string, StyleDelta>;
}

export interface ParticleSurfaceSlot {
  id: SurfaceId;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  sceneIndex: number;
  style: RenderStyle;
  baseStyle: RenderStyle;
  activeVariantId: string | null;
  activeVariantIds: string[];
  canvas: HTMLCanvasElement | null;
  painter: ReturnType<typeof strokePainter> | null;
  show: ShowHandle | null;
  undoStack: SurfaceCheckpoint[];
  redoStack: SurfaceCheckpoint[];
}

export function canonicalComboKey(ids: string[]): string {
  return [...new Set(ids)].sort().join('+');
}

export function computeStyleDelta(base: RenderStyle, next: RenderStyle): StyleDelta {
  const delta: StyleDelta = {};
  if (next.look !== base.look) {
    delta.look = next.look;
  }
  const baseKnobs = base.knobs ?? DEFAULT_STYLE_KNOBS;
  const nextKnobs = next.knobs ?? DEFAULT_STYLE_KNOBS;
  for (const key of ['fat', 'vivid'] as const) {
    if (nextKnobs[key] !== baseKnobs[key]) {
      delta.knobs = delta.knobs ?? {};
      delta.knobs[key] = nextKnobs[key];
    }
  }
  const baseOv = base.overrides ?? {};
  const nextOv = next.overrides ?? {};
  for (const [k, v] of Object.entries(nextOv)) {
    if (JSON.stringify(baseOv[k]) !== JSON.stringify(v)) {
      delta.overrides = delta.overrides ?? {};
      delta.overrides[k] = cloneJson(v);
    }
  }
  return delta;
}

export function mergeStyleDelta(target: StyleDelta, patch: StyleDelta): StyleDelta {
  const out: StyleDelta = cloneJson(target);
  if (patch.look !== undefined) out.look = patch.look;
  if (patch.knobs) {
    out.knobs = { ...(out.knobs ?? {}), ...patch.knobs };
  }
  if (patch.overrides) {
    out.overrides = { ...(out.overrides ?? {}), ...cloneJson(patch.overrides) };
  }
  return out;
}

export function applyStyleDelta(base: RenderStyle, delta: StyleDelta): RenderStyle {
  const out: RenderStyle = cloneJson(base);
  if (delta.look !== undefined) out.look = delta.look;
  if (delta.knobs) {
    out.knobs = { ...out.knobs, ...delta.knobs };
  }
  if (delta.overrides && Object.keys(delta.overrides).length > 0) {
    out.overrides = { ...(out.overrides ?? {}), ...cloneJson(delta.overrides) };
  }
  return out;
}

export function countStyleDeltaKeys(delta: StyleDelta): number {
  let count = 0;
  if (delta.look !== undefined) count += 1;
  if (delta.knobs) count += Object.keys(delta.knobs).length;
  if (delta.overrides) count += Object.keys(delta.overrides).length;
  return count;
}

export function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function prettyName(id: string): string {
  return String(id || '')
    .replace(/^sk_/, '')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

export function formatPatchVal(v: InspectorControlValue): string {
  if (typeof v === 'number') {
    return Math.abs(v) >= 10
      ? String(Math.round(v * 10) / 10)
      : String(Math.round(v * 100) / 100);
  }
  if (typeof v === 'boolean') return v ? 'On' : 'Off';
  return String(v);
}

export function primaryColorOf(
  entityId: string,
  hold: BookHold,
  book: BookDocument,
  paintingNamed: PaintingResolver,
): string {
  const ent = (book.entities?.[entityId] ?? {}) as Record<string, unknown>;
  if (Array.isArray(hold.palette) && hold.palette.length > 0) {
    return String(hold.palette[Math.floor(hold.palette.length * 0.65)]);
  }
  if (Array.isArray(ent.palette) && ent.palette.length > 0) {
    return String(ent.palette[Math.floor(ent.palette.length * 0.65)]);
  }
  const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
  const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
  if (form) {
    if (Array.isArray(form.palette) && form.palette.length > 0) {
      return String(form.palette[Math.floor(form.palette.length * 0.65)]);
    }
    const thread = form.thread as { palette?: string[] } | undefined;
    if (thread?.palette?.length) {
      return String(thread.palette[Math.floor(thread.palette.length * 0.65)]);
    }
    const pObj = form.painting as { colours?: string[]; palette?: string[] } | string | undefined;
    if (typeof pObj === 'string') {
      const resolved = paintingNamed(pObj) as { palette?: string[] } | null;
      if (resolved?.palette?.length) {
        return String(resolved.palette[Math.floor(resolved.palette.length * 0.65)]);
      }
    } else if (pObj && Array.isArray(pObj.colours) && pObj.colours.length > 0) {
      return String(pObj.colours[Math.floor(pObj.colours.length * 0.65)]);
    } else if (pObj && Array.isArray(pObj.palette) && pObj.palette.length > 0) {
      return String(pObj.palette[Math.floor(pObj.palette.length * 0.65)]);
    }
  }
  return '#e8c47a';
}

export function extractEntitiesForScene(
  book: BookDocument,
  sceneIndex: number,
  paintingNamed: PaintingResolver,
): { entities: RenderedEntity[]; rects: Record<string, Box>; palette: Swatch[] } {
  const sc = book.scenes?.[Math.max(0, Math.min(sceneIndex, (book.scenes?.length || 1) - 1))];
  if (!sc?.holds) {
    return {
      entities: [],
      rects: {},
      palette: DEFAULT_PALETTE.map((c) => ({ hex: c.hex, name: c.name, entities: [] })),
    };
  }

  type RawNode = { id: string; parentId: string | null; entity: RenderedEntity };
  const raw: RawNode[] = [];

  const collectHolds = (
    holdsMap: Record<string, BookHold>,
    treeParentId: string | null,
    parentAt: [number, number],
    parentSize: number,
  ) => {
    for (const [id, hold] of Object.entries(holdsMap)) {
      if (!hold || typeof hold !== 'object') continue;
      const entityKey = typeof hold.of === 'string' ? hold.of : id;
      const ent = (book.entities?.[entityKey] ?? {}) as Record<string, unknown>;
      const forms = (ent.forms ?? {}) as Record<string, Record<string, unknown>>;
      const form = typeof hold.as === 'string' ? forms[hold.as] : forms.main ?? Object.values(forms)[0];
      const localAt: [number, number] =
        Array.isArray(hold.at) && hold.at.length >= 2
          ? [Number(hold.at[0]) || 0, Number(hold.at[1]) || 0]
          : [0, 0];
      const localSize = typeof hold.size === 'number' && Number.isFinite(hold.size) ? hold.size : 1.0;
      const worldAt: [number, number] = treeParentId
        ? [parentAt[0] + localAt[0] * parentSize, parentAt[1] + localAt[1] * parentSize]
        : localAt;
      const worldSize = treeParentId ? localSize * parentSize : localSize;
      const isBackdrop = /sky|backdrop|background|night/i.test(id);
      const normRect = computeEntityNormRect(id, { ...hold, at: worldAt, size: worldSize });
      const body = form?.body as { shape?: string } | undefined;
      const parentId = treeParentId ?? (typeof hold.on === 'string' ? hold.on : null);
      const isPrimitive = Boolean(
        form?.thread ||
          (form?.painting && typeof form.painting === 'object') ||
          body?.shape === 'ball' ||
          /ripple|orb|sphere|thread/i.test(id),
      );

      raw.push({
        id,
        parentId,
        entity: {
          id,
          name: typeof ent.label === 'string' && ent.label.trim() ? ent.label.trim() : prettyName(id),
          color: primaryColorOf(entityKey, hold, book, paintingNamed),
          dots: typeof hold.dots === 'number' ? hold.dots : typeof ent.dots === 'number' ? ent.dots : 0,
          indent: 0,
          parentId,
          hasChildren: false,
          bodyShape: body?.shape ?? null,
          at: worldAt,
          size: worldSize,
          isBackdrop,
          renderMode: isPrimitive ? 'primitive' : 'particles',
          role: typeof ent.role === 'string' ? ent.role : undefined,
          depth: typeof hold.depth === 'number' ? hold.depth : 0,
          normRect,
        },
      });

      if (hold.children && typeof hold.children === 'object' && !Array.isArray(hold.children)) {
        collectHolds(hold.children, id, worldAt, worldSize);
      }
    }
  };

  collectHolds(sc.holds, null, [0, 0], 1);

  const byId = new Map(raw.map((r) => [r.id, r]));
  const childrenByParent = new Map<string, RawNode[]>();
  const roots: RawNode[] = [];
  for (const r of raw) {
    if (r.parentId && r.parentId !== r.id && byId.has(r.parentId)) {
      const list = childrenByParent.get(r.parentId) ?? [];
      list.push(r);
      childrenByParent.set(r.parentId, list);
    } else {
      roots.push(r);
    }
  }

  const entities: RenderedEntity[] = [];
  const visited = new Set<string>();
  const visit = (node: RawNode, depth: number) => {
    if (visited.has(node.id)) return;
    visited.add(node.id);
    const kids = childrenByParent.get(node.id) ?? [];
    entities.push({
      ...node.entity,
      indent: depth,
      parentId: depth > 0 ? node.parentId : null,
      hasChildren: kids.length > 0,
    });
    for (const child of kids) visit(child, depth + 1);
  };
  for (const r of roots) visit(r, 0);
  for (const r of raw) visit(r, 0);

  const backplateEntities: RenderedEntity[] = [];
  if (Array.isArray(book.backplates)) {
    const sortedBp = [...book.backplates].sort((a, b) => (b.depth ?? 0) - (a.depth ?? 0));
    for (const bp of sortedBp) {
      if (!bp || !bp.id || bp.visible === false || visited.has(bp.id)) continue;
      visited.add(bp.id);
      const b = Array.isArray(bp.bbox) && bp.bbox.length >= 4 ? bp.bbox : [0.02, 0.02, 0.98, 0.98];
      const normRect: Box = {
        x: Math.max(0.01, Math.min(0.95, b[0])),
        y: Math.max(0.01, Math.min(0.95, b[1])),
        width: Math.max(0.04, Math.min(0.98, b[2] - b[0])),
        height: Math.max(0.04, Math.min(0.98, b[3] - b[1])),
      };
      backplateEntities.push({
        id: bp.id,
        name: bp.label || prettyName(bp.id),
        color: bp.color || '#8ec5e8',
        dots: 0,
        indent: 0,
        parentId: null,
        hasChildren: false,
        bodyShape: null,
        at: [0, 0],
        size: bp.size || 1.12,
        isBackdrop: bp.role === 'sky' || bp.role === 'background' || /sky|backdrop|background/i.test(bp.id),
        renderMode: 'plane',
        role: bp.role || 'sky',
        depth: typeof bp.depth === 'number' ? bp.depth : 0.4,
        normRect,
      });
    }
  }
  const allEntities = [...backplateEntities, ...entities];
  const rects: Record<string, Box> = {};
  for (const e of allEntities) rects[e.id] = e.normRect;
  const palette: Swatch[] = DEFAULT_PALETTE.map((c) => ({
    hex: c.hex,
    name: c.name,
    entities: allEntities.filter((e) => e.color.toLowerCase() === c.hex.toLowerCase()).map((e) => e.id),
  }));
  return { entities: allEntities, rects, palette };
}

export function applyStyleValuesMap(
  baseStyle: RenderStyle,
  values: Record<string, InspectorControlValue>,
  book: BookDocument,
  sceneIndex: number,
  subset?: string[],
): RenderStyle {
  const allow = subset && subset.length > 0 ? new Set(subset) : null;
  let next: RenderStyle = {
    look: baseStyle.look,
    knobs: { ...baseStyle.knobs },
    overrides: baseStyle.overrides ? cloneJson(baseStyle.overrides) : {},
  };
  for (const [controlId, val] of Object.entries(values)) {
    if (allow && !allow.has(controlId)) continue;
    const patch = particleInspectorAdapter.translateChange(book, sceneIndex, next, null, controlId, val);
    if (!patch || patch.kind !== 'style') continue;
    if (patch.look) next.look = patch.look;
    if (patch.resetOverrides) next.overrides = {};
    if (patch.overrides) {
      next.overrides = { ...(next.overrides ?? {}), ...patch.overrides };
    }
  }
  return next;
}

export function entitiesToLayerNodes(entities: RenderedEntity[]): LayerNode[] {
  return entities.map((e) => ({
    id: e.id,
    parentId: e.parentId ?? null,
    name: e.name,
    kind: e.renderMode === 'plane' ? 'plane' : 'entity',
    badge: e.renderMode === 'plane' ? 'Plane' : e.dots > 0 ? `${Math.round(e.dots / 100) / 10}k` : null,
    color: e.color,
    indent: e.indent,
    hasChildren: e.hasChildren,
    toggleable: true,
    focusable: true,
    normRect: e.normRect,
  }));
}

