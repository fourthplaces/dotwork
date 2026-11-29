// Scenes and shapes. A scene is what a marker's picture is: layers, how each looks and moves,
// and how the picture changes over time. A shape is what a layer is made of: a set of points,
// stored once and never changed. A stored scene names its shapes; a full scene carries their points.
// See docs/particles.md.
import { createHash } from 'node:crypto';
import type { Db } from './db.ts';

/** Today's named motions, as the knobs they stand for. */
export const PRESETS: Record<string, Record<string, number>> = { still: {}, drift: { drift: 1 }, shimmer: { shimmer: 1 }, orbit: { turn: 1 }, rise: { rise: 1 } };
export const MOTIONS = Object.keys(PRESETS);

const parsed = <T>(v: unknown): T => (typeof v === 'string' ? JSON.parse(v) : v) as T;
const shapeId = (points: number[]) => 'shp_' + createHash('sha1').update(JSON.stringify(points)).digest('hex').slice(0, 16);

/** A layer in version 2: knobs in place of a motion name. What it is made of is left as it was given. */
function layerV2(l: any): any {
  const { motion, ...rest } = l;
  return { ...rest, knobs: rest.knobs ?? { ...(PRESETS[motion] ?? PRESETS.shimmer) }, speed: rest.speed ?? 1 };
}
function sceneV2(s: any, layers: any[]): any {
  const out: any = { v: 2, scale: s.scale ?? 1, mist: s.mist ?? 0.55, aspect: s.aspect ?? 1, layers, holes: s.holes ?? [], steps: s.steps ?? [] };
  if (s.told) out.told = s.told;                                   // how it moves, in plain words
  return out;
}

/**
 * Makes a full scene ready to store: each layer's points are kept as a shape (once, however often
 * the same points come by) and the layer keeps the shape's id. Accepts version 1 scenes.
 */
export async function keep(db: Pick<Db, 'query'>, full: any): Promise<any> {
  const layers = [];
  for (const raw of full.layers || []) {
    const { points, made, ...layer } = layerV2(raw);
    if (points) {
      layer.shape = shapeId(points);
      await db.query('insert into shape (id, points, made, spec) values ($1, $2, $3, $4) on conflict (id) do nothing',
        [layer.shape, JSON.stringify(points), made?.how ?? (layer.drawn ? 'paths' : 'trace'), made?.from == null ? null : JSON.stringify(made.from)]);
    }
    layers.push(layer);
  }
  return sceneV2(full, layers);
}

// shapes never change, so each is read from the database once
const held = new Map<string, number[]>();
async function pointsOf(db: Pick<Db, 'query'>, id: string): Promise<number[]> {
  let pts = held.get(id);
  if (!pts) {
    const row = (await db.query<{ points: unknown }>('select points from shape where id = $1', [id])).rows[0];
    pts = row ? parsed<number[]>(row.points) : [];
    if (row) { held.set(id, pts); if (held.size > 400) held.delete(held.keys().next().value!); }
  }
  return pts;
}

/** A stored scene with every layer's points put back, ready to draw or to change. */
export async function load(db: Pick<Db, 'query'>, stored: unknown): Promise<any> {
  const s = parsed<any>(stored);
  if (!s) return null;
  const layers = [];
  for (const l of s.layers || []) layers.push({ ...l, points: l.points ?? (await pointsOf(db, l.shape)) });
  return { ...s, layers };
}

/** Leaves out the points that fall in the parts of the sketch that were erased. Takes a full scene. */
export function withoutHoles(scene: any): any {
  const holes: number[][] = scene?.holes || [];
  if (!holes.length) return scene;
  // points sit in -1..1 on the sketch's longer side, y up; the boxes are fractions of the sketch from its top left
  const aspect = scene.aspect || 1, width = aspect >= 1 ? 1 : aspect, height = aspect >= 1 ? 1 / aspect : 1, half = Math.max(width, height) / 2, pad = 0.012;
  const boxes = holes.map(([l, t, r, b]) => [((l - pad) * width - width / 2) / half, ((r + pad) * width - width / 2) / half, -((b + pad) * height - height / 2) / half, -((t - pad) * height - height / 2) / half]);
  return { ...scene, layers: scene.layers.map((layer: any) => {
    if (layer.drawn) return layer;                          // erasing is about the sketch; what the AI drew is left alone
    const kept: number[] = [];
    for (let i = 0; i < layer.points.length; i += 2) { const x = layer.points[i], y = layer.points[i + 1]; if (!boxes.some(([x0, x1, y0, y1]) => x >= x0 && x <= x1 && y >= y0 && y <= y1)) kept.push(x, y); }
    return { ...layer, points: kept };
  }) };
}

/** A stored scene as it is drawn: points in place, erased parts left out. */
export async function drawn(db: Pick<Db, 'query'>, stored: unknown): Promise<any> {
  const full = await load(db, stored);
  return full ? withoutHoles(full) : null;
}

/**
 * Brings data from before markers into their form. It is one of the database's own changes (see db.ts),
 * so it happens once, whole or not at all; it does nothing when there is nothing old.
 *  - a scene still in version 1 has its points moved into shapes and its motion names turned into knobs
 *  - a history point that speaks of pictures and their settings is rewritten to hold markers and whole scenes
 */
export async function carryOver(db: Pick<Db, 'query'>): Promise<number> {
  {
    let n = 0;
    const old = (await db.query<{ id: string; scene: unknown }>(`select id, scene from marker where scene is not null and coalesce((scene->>'v')::int, 1) < 2`)).rows;
    for (const m of old) { await db.query('update marker set scene = $2 where id = $1', [m.id, JSON.stringify(await keep(db, parsed(m.scene)))]); n++; }

    const revs = (await db.query<{ id: string; page_id: string; state: unknown }>(`select id, page_id, state from revision where state ? 'pictures'`)).rows;
    if (!revs.length) return n;
    const now = new Map<string, any>();
    for (const m of (await db.query<{ id: string; scene: unknown }>('select id, scene from marker where scene is not null')).rows) now.set(m.id, parsed(m.scene));
    for (const r of revs) {
      const { pictures, ...rest } = parsed<any>(r.state);
      const markers = [];
      for (const p of pictures || []) {
        const cur = now.get(p.id);
        if (!cur) continue;
        // what a layer is made of did not change then; how it looked and moved is what the old point recorded
        const shapes = new Map<string, string>(cur.layers.map((l: any) => [l.id, l.shape]));
        const layers = (p.settings?.layers || []).filter((l: any) => shapes.has(l.id)).map((l: any) => ({ ...layerV2(l), shape: shapes.get(l.id) }));
        markers.push({ id: p.id, kind: 'block', line: p.fromLine, starts: null, ends: null, words: null, scene: sceneV2({ ...p.settings, aspect: cur.aspect }, layers) });
      }
      await db.query('update revision set state = $2 where id = $1', [r.id, JSON.stringify({ ...rest, markers })]);
      n++;
    }
    return n;
  }
}
