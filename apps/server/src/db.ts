// The database. Postgres in normal use. A DATABASE_URL starting with "pglite:" runs
// Postgres inside this process instead, which needs no database server (used for tests
// and for running without Docker).
import { mkdir } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import pg from 'pg';
import { animsIn, mark, markWords, pictureLine, plain } from '@dotwork/content';
import { carryOver } from './scenes.ts';

export interface Db {
  query<T = any>(sql: string, params?: unknown[]): Promise<{ rows: T[] }>;
  /** Runs several changes as one: either all of them happen, or none do. */
  all<T>(work: (db: Pick<Db, 'query'>) => Promise<T>): Promise<T>;
}

const MIGRATIONS: (string | ((db: Pick<Db, 'query'>) => Promise<void>))[] = [
  `create table folder (
     id text primary key,
     title text not null,
     position integer not null default 0,
     visible boolean not null default false,
     created_at timestamptz not null default now()
   );
   create table page (
     id text primary key,
     folder_id text references folder(id) on delete cascade,
     title text not null,
     position integer not null default 0,
     visible boolean not null default false,
     is_home boolean not null default false,
     lines jsonb not null default '[]',
     created_at timestamptz not null default now(),
     updated_at timestamptz not null default now()
   );
   create index page_folder on page(folder_id, position);
   create table picture (
     id text primary key,
     page_id text not null references page(id) on delete cascade,
     position integer not null default 0,
     sketch_key text not null,
     width integer not null,
     height integer not null
   );
   create table import (
     id text primary key,
     folder_id text not null references folder(id) on delete cascade,
     filename text not null,
     file_key text not null,
     total integer not null default 0,
     done integer not null default 0,
     added integer not null default 0,
     state text not null default 'running',
     error text,
     created_at timestamptz not null default now()
   );`,
  // a page's recording; a page cannot be made visible without one
  `alter table page add column audio_key text`,
  // a picture's particle description, the one before it (for undo), and its conversation with the AI.
  // "position" is the reading line at which the picture appears.
  `alter table picture add column scene jsonb;
   alter table picture add column prev jsonb;
   alter table picture add column chat jsonb not null default '[]'`,
  // history: every state a page has been in, kept for good. The page row is the latest of these.
  `create table revision (
     id text primary key,
     page_id text not null references page(id) on delete cascade,
     seq integer not null,
     at timestamptz not null default now(),
     kind text not null,
     state jsonb not null
   );
   create index revision_page on revision(page_id, seq)`,
  // the Studio's settings, such as the author's standing instructions for the AI
  `create table setting (key text primary key, value text not null)`,
  // a folder may sit inside another: a book holding chapters
  `alter table folder add column parent_id text references folder(id) on delete cascade`,
  // publishing: the point in a page's history that readers see, and when each point was published
  `alter table page add column published_id text;
   alter table revision add column published_at timestamptz`,
  // a picture may have no sketch (the AI drew it), and may be taken off its page without being lost to history
  `alter table picture alter column sketch_key drop not null;
   alter table picture add column removed boolean not null default false`,
  // when each word of a page is spoken in its recording
  `alter table page add column timings jsonb`,
  // a PDF may be read into Documents itself, outside any folder
  `alter table import alter column folder_id drop not null`,
  // markers: a picture is pinned to a place in the text, on words or as a block of its own (docs/particles.md).
  // What a layer is made of moves into shape; a sketch becomes a source; conversations become messages.
  `alter table picture rename to marker;
   alter table marker rename column position to line;
   alter table marker add column kind text not null default 'block';
   alter table marker add column starts integer;
   alter table marker add column ends integer;
   alter table marker add column words text;
   update marker set scene = scene || jsonb_build_object('aspect', width::float / greatest(height, 1)) where scene is not null;
   create table shape (
     id text primary key,
     points jsonb not null,
     made text not null default 'trace',
     spec jsonb,
     created_at timestamptz not null default now()
   );
   create table source (
     id text primary key,
     marker_id text not null references marker(id) on delete cascade,
     file_key text not null,
     origin text not null,
     use text not null,
     width integer not null default 1,
     height integer not null default 1,
     position integer not null default 0,
     created_at timestamptz not null default now()
   );
   create index source_marker on source(marker_id, position);
   insert into source (id, marker_id, file_key, origin, use, width, height) select 'src-' || id, id, sketch_key, 'pdf', 'traced', width, height from marker where sketch_key is not null;
   create table message (
     id text primary key,
     page_id text not null references page(id) on delete cascade,
     marker_id text references marker(id) on delete cascade,
     who text not null,
     text text not null,
     files jsonb not null default '[]',
     revision_id text,
     at timestamptz not null default now()
   );
   create index message_thread on message(page_id, marker_id, at);
   insert into message (id, page_id, marker_id, who, text, at) select m.id || '-' || t.n, m.page_id, m.id, t.turn->>'who', t.turn->>'text', now() + t.n * interval '1 millisecond' from marker m, jsonb_array_elements(m.chat) with ordinality as t(turn, n);
   alter table marker drop column sketch_key;
   alter table marker drop column width;
   alter table marker drop column height;
   alter table marker drop column prev;
   alter table marker drop column chat`,
  // the web pages an answer drew on are kept with it
  `alter table message add column sources jsonb not null default '[]'`,
  // scenes and history from before markers are brought into their form (this ran at start-up before it was a change of its own)
  async (db) => { await carryOver(db); },
  // marks move into the text: an animation is referred to from the words it is on, or from a line of its own (docs/particles.md)
  marksIntoText,
  // so where a marker sits is no longer kept beside the text
  `alter table marker drop column kind;
   alter table marker drop column line;
   alter table marker drop column starts;
   alter table marker drop column ends;
   alter table marker drop column words`,
];

/**
 * Writes every marker's place into the text itself. A marker on words becomes a mark round those words;
 * one with a place of its own becomes a line of its own after the line it sat under. The same is done to
 * every point in history, so going back still shows what was there.
 */
async function marksIntoText(db: Pick<Db, 'query'>): Promise<void> {
  const parsed = <T>(v: unknown): T => (typeof v === 'string' ? JSON.parse(v) : v) as T;
  type Was = { id: string; kind: string; line: number; starts: number | null; ends: number | null; words: string | null };
  const into = (lines: { text: string; cue: unknown }[], markers: Was[]) => {
    const out = lines.map((l) => ({ ...l }));
    for (const m of markers.filter((x) => x.kind === 'words')) {
      const l = out[m.line]; if (!l || m.starts == null || m.ends == null) continue;
      l.text = plain(l.text).slice(m.starts, m.ends) === (m.words ?? '') ? mark(l.text, m.starts, m.ends, m.id) : (m.words && markWords(l.text, m.words, m.id)) || l.text;
    }
    // from the bottom up, so earlier places do not move; those under the same line keep their order
    const blocks = markers.filter((x) => x.kind !== 'words');
    for (let i = blocks.length - 1; i >= 0; i--) { const at = Math.max(0, Math.min(out.length - 1, blocks[i].line)); out.splice(at + 1, 0, { text: pictureLine(blocks[i].id), cue: out[at]?.cue ?? { field: 1, stage: 0 } }); }
    return out;
  };
  for (const page of (await db.query<{ id: string; lines: unknown }>('select id, lines from page')).rows) {
    const markers = (await db.query<Was>('select id, kind, line, starts, ends, words from marker where page_id = $1 and scene is not null and not removed order by line, starts nulls first, id', [page.id])).rows;
    if (markers.length) await db.query('update page set lines = $2 where id = $1', [page.id, JSON.stringify(into(parsed(page.lines), markers))]);
  }
  for (const rev of (await db.query<{ id: string; state: unknown }>(`select id, state from revision where state ? 'markers'`)).rows) {
    const state = parsed<any>(rev.state), markers = (state.markers || []) as (Was & { scene: unknown })[];
    if (!markers.some((m) => 'line' in m)) continue;
    // in the order the text now refers to them, which is the order every later point keeps them in
    const lines = into(state.lines || [], markers), order = animsIn(lines.map((l) => l.text));
    await db.query('update revision set state = $2 where id = $1', [rev.id, JSON.stringify({ ...state, lines, markers: order.map((id) => markers.find((m) => m.id === id)).filter(Boolean).map((m) => ({ id: m!.id, scene: m!.scene })) })]);
  }
}

async function open(url: string): Promise<Db> {
  if (url.startsWith('pglite:')) {
    const { PGlite } = await import('@electric-sql/pglite');
    const dir = url.slice('pglite:'.length).replace(/^\/\//, '');
    const onDisk = !!dir && dir !== 'memory';
    if (onDisk) await mkdir(dirname(resolve(dir)), { recursive: true });
    const lite = onDisk ? new PGlite(dir) : new PGlite();
    return { query: (sql, params) => lite.query(sql, params as any[]) as any, all: (work) => lite.transaction((tx) => work({ query: (sql, params) => tx.query(sql, params as any[]) as any })) as any };
  }
  const pool = new pg.Pool({ connectionString: url });
  // the database may still be starting when the server does
  for (let attempt = 1; ; attempt++) {
    try { await pool.query('select 1'); break; }
    catch (err) {
      if (attempt >= 30) throw err;
      await new Promise((r) => setTimeout(r, 1000));
    }
  }
  return {
    query: (sql, params) => pool.query(sql, params as any[]) as any,
    async all(work) {
      const one = await pool.connect();
      try { await one.query('begin'); const out = await work({ query: (sql, params) => one.query(sql, params as any[]) as any }); await one.query('commit'); return out; }
      catch (err) { await one.query('rollback'); throw err; }
      finally { one.release(); }
    },
  };
}

/** Brings the tables up to date. `upTo` stops early, for tests that need the tables as they once were. */
export async function upgrade(db: Db, upTo = MIGRATIONS.length): Promise<Db> {
  await db.query('create table if not exists migration (n integer primary key)');
  const { rows } = await db.query<{ n: number }>('select n from migration');
  const have = new Set(rows.map((r) => r.n));
  for (let i = 0; i < upTo; i++) {
    if (have.has(i)) continue;
    // all of a change or none of it: a change that stops halfway would leave the data in neither form
    await db.all(async (db) => {
      const step = MIGRATIONS[i];
      if (typeof step === 'function') await step(db);
      else for (const stmt of step.split(/;\s*\n/).map((s) => s.trim()).filter(Boolean)) await db.query(stmt);
      await db.query('insert into migration (n) values ($1)', [i]);
    });
  }
  return db;
}

export async function connect(url: string, upTo?: number): Promise<Db> {
  return upgrade(await open(url), upTo);
}

export function newId(title = ''): string {
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40);
  const rand = Math.random().toString(36).slice(2, 8);
  return slug ? slug + '-' + rand : rand;
}
