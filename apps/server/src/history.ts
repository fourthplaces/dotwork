// History. Each point is the whole page as it was: its lines (with the marks in them, which say where
// each animation sits), which recording it had, and the scene of every animation the lines refer to.
// Points are only ever added. What a layer is made of lives in a shape, which never changes, so a
// scene is small enough to copy each time.
import { animsIn } from '@dotwork/content';
import { newId, type Db } from './db.ts';

export interface MarkerState { id: string; scene: unknown; }
export interface PageState { lines: { text: string; cue: unknown }[]; audioKey: string | null; markers: MarkerState[]; /** When each word is spoken, if the recording has been timed. */ timings?: unknown }

const parsed = <T>(v: unknown): T => (typeof v === 'string' ? JSON.parse(v) : v) as T;

/**
 * A state written out the same way every time, whatever order its parts were put together in.
 * The database hands stored states back with their parts in its own order, so two equal states
 * can differ as plain text; compared this way they do not.
 */
export function same(a: unknown, b: unknown): boolean {
  const canon = (v: unknown): unknown => (Array.isArray(v) ? v.map(canon) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v as object).sort().map((k) => [k, canon((v as any)[k])])) : v);
  return JSON.stringify(canon(a)) === JSON.stringify(canon(b));
}

export async function stateOf(db: Db, pageId: string): Promise<PageState | null> {
  const page = (await db.query<{ lines: unknown; audio_key: string | null; timings: unknown }>('select lines, audio_key, timings from page where id = $1', [pageId])).rows[0];
  if (!page) return null;
  const lines = parsed<{ text: string; cue: unknown }[]>(page.lines);
  // the animations on the page are those its lines refer to, in the order they come
  const have = new Map((await db.query<MarkerState>('select id, scene from marker where page_id = $1 and scene is not null', [pageId])).rows.map((m) => [m.id, parsed(m.scene)]));
  const state: PageState = { lines, audioKey: page.audio_key, markers: animsIn(lines.map((l) => l.text)).filter((id) => have.has(id)).map((id) => ({ id, scene: have.get(id) })) };
  if (page.timings && page.audio_key) state.timings = parsed(page.timings);          // left out when there are none, so older points still compare equal
  return state;
}

/** Adds a history point for the page as it now stands, unless nothing has changed since the last one. */
export async function record(db: Db, pageId: string, kind: string): Promise<void> {
  const state = await stateOf(db, pageId);
  if (!state) return;
  const last = (await db.query<{ seq: number; state: unknown }>('select seq, state from revision where page_id = $1 order by seq desc limit 1', [pageId])).rows[0];
  const now = JSON.stringify(state);
  if (last && same(parsed(last.state), state)) return;
  await db.query('insert into revision (id, page_id, seq, kind, state) values ($1, $2, $3, $4, $5)', [newId(), pageId, (last?.seq ?? -1) + 1, kind, now]);
}

/** Gives every page that has no history yet its first point. */
export async function recordMissing(db: Db): Promise<void> {
  const { rows } = await db.query<{ id: string }>('select id from page where id not in (select page_id from revision)');
  for (const r of rows) await record(db, r.id, 'start');
}

/** Makes a past point the page's present, then records that as a new point. Nothing is removed. */
export async function restore(db: Db, pageId: string, revisionId: string): Promise<void> {
  const rev = (await db.query<{ state: unknown }>('select state from revision where id = $1 and page_id = $2', [revisionId, pageId])).rows[0];
  if (!rev) throw new Error('That point in history is no longer here.');
  const state = parsed<PageState>(rev.state);
  // only the draft changes: what readers see stays as it was published
  await db.query('update page set lines = $2, title = $3, audio_key = $4, timings = $5, updated_at = now() where id = $1',
    [pageId, JSON.stringify(state.lines), state.lines[0]?.text ?? 'Untitled', state.audioKey, state.timings ? JSON.stringify(state.timings) : null]);
  // the animations on the page are those it referred to then, as they were then: later ones come off it, earlier ones come back
  await db.query('update marker set removed = true where page_id = $1 and scene is not null', [pageId]);
  for (const m of state.markers) await db.query('update marker set scene = $3, removed = false where id = $1 and page_id = $2', [m.id, pageId, JSON.stringify(m.scene)]);
  await record(db, pageId, 'restore');
}

// ---------- publishing ----------
// Readers see one point in a page's history: the one that was last published. Editing the page adds
// points after it and changes nothing for readers until the page is published again.

/** The page as readers see it, or null if it is not published. */
export async function publishedState(db: Db, pageId: string): Promise<PageState | null> {
  const rev = (await db.query<{ state: unknown }>('select r.state from revision r join page p on p.published_id = r.id where p.id = $1', [pageId])).rows[0];
  return rev ? parsed<PageState>(rev.state) : null;
}

/** Whether the page has been edited since it was published. */
export async function changedSince(db: Db, pageId: string): Promise<boolean> {
  const live = await publishedState(db, pageId);
  return !!live && !same(live, await stateOf(db, pageId));
}

/** Makes the page as it now stands the one readers see. */
export async function publish(db: Db, pageId: string): Promise<void> {
  await record(db, pageId, 'publish');
  const last = (await db.query<{ id: string }>('select id from revision where page_id = $1 order by seq desc limit 1', [pageId])).rows[0];
  if (!last) return;
  await db.query('update revision set published_at = now() where id = $1', [last.id]);
  await db.query('update page set published_id = $2, visible = true where id = $1', [pageId, last.id]);
}

export async function unpublish(db: Db, pageId: string): Promise<void> {
  await db.query('update page set published_id = null, visible = false where id = $1', [pageId]);
}

/** Pages made visible before publishing kept versions: what readers see is the page as it stands. */
export async function publishMissing(db: Db): Promise<void> {
  const { rows } = await db.query<{ id: string }>('select id from page where visible and published_id is null');
  for (const r of rows) await publish(db, r.id);
}
