// The GraphQL API. The Reader asks for `library`; the Studio uses everything else.
// There is no login yet: this is safe only while it runs on the author's own machine.
import { GraphQLError } from 'graphql';
import { createSchema } from 'graphql-yoga';
import { GraphQLScalarType } from 'graphql';
import { importPdf, readImage, renderScene, traceSketch } from '@dotwork/importer';
import { aiReady, converse, type Conversation, type Frame, type Turn } from './ai.ts';
import { align, canAlign, fits, layOnto, type Timings } from './align.ts';
import { animsIn, markWords, pictureLine, unmark, whereIs } from '@dotwork/content';
import { newId, type Db } from './db.ts';
import { changedSince, publish, publishedState, record, restore, type PageState, unpublish } from './history.ts';
import { drawn, keep, load, withoutHoles } from './scenes.ts';
import type { Storage } from './storage.ts';

export interface Ctx { db: Db; storage: Storage; /** False when the Studio is locked and this request has not signed in. */ authed?: boolean; }

const typeDefs = /* GraphQL */ `
  scalar File
  scalar JSON

  type Cue { field: Float!, stage: Int!, zoom: Float, dim: Float, energy: Float, tremor: Float }
  type Line { text: String!, cue: Cue! }
  "One line of a conversation with the companion."
  type Message { id: ID!, who: String!, text: String!, at: String!, sources: [Source!]!, "Images sent with it." images: [String!]! }
  type Source { title: String!, url: String! }
  "What the companion said, the web pages it drew on, and the page as it now stands."
  type Reply { reply: String!, sources: [Source!]!, page: Page!, changedMarkers: [ID!]!, "Set when the companion changed a picture and has not answered yet: it wants to see that picture move. Play that marker and send the frames with look." look: Look }
  type Look { token: ID!, markerId: ID! }
  "A frame of a picture from the engine: a label saying which moment it shows, and the image as a data URL."
  input FrameInput { label: String!, image: String! }
  type Settings { "The author's standing instructions for the AI." instructions: String! }
  "An image kept with a marker: a sketch from a PDF, an image placed in the document, or one attached in its conversation."
  type MarkerSource { id: ID!, url: String!, "pdf, document or chat" origin: String!, "traced (turned into particles), reference (only looked at) or ignored (put aside at the author's word)" use: String! }
  "An animation: a particle picture the page's text refers to, from the words it is marked on or from a line of its own."
  type Marker {
    id: ID!
    pageId: ID!
    "words: marked on words in a line. block: it has a line of its own."
    kind: String!
    "The line it is marked on, or its own line."
    line: Int!
    "The words it is marked on, for one on words."
    words: String
    sources: [MarkerSource!]!
    "A still of the picture as it now stands."
    stillUrl: String!
    "The particle description: layers of points with how each looks and moves."
    scene: JSON
  }

  type Page {
    id: ID!
    title: String!
    visible: Boolean!
    position: Int!
    folderId: ID
    lines: [Line!]!
    markers: [Marker!]!
    "Whether the page has a recording. A page cannot be made visible without one."
    hasAudio: Boolean!
    audioUrl: String
    "Every point in the page's history, oldest first."
    history: [Point!]!
    "True when the page is published and has been edited since: readers still see the earlier version."
    changed: Boolean!
    "Whether the page as it stands may be published."
    publishable: Boolean!
    "When each line and word is spoken in the recording, one entry per line (null for a line that is not read). Null until the recording has been timed, or when the words have changed since."
    timings: [LineTiming]
    "Where timing the words stands: none (no recording), off (no speech service connected), working, ready, stale (the words changed since), failed."
    timing: String!
    "Why timing failed, when it did."
    timingProblem: String
  }
  type LineTiming { start: Float!, end: Float!, "When each word begins, in seconds." words: [Float!]! }

  "A moment in a page's history."
  type Point { id: ID!, at: String!, kind: String!, "This point was published at some time." published: Boolean!, "This is the point readers see now." live: Boolean! }
  "The page as it was at one point."
  type Past { id: ID!, at: String!, lines: [Line!]!, audioUrl: String, markers: [Marker!]! }

  type Folder {
    id: ID!
    "The folder this one sits inside, if any. Folders nest one level: a book and its chapters."
    parentId: ID
    title: String!
    visible: Boolean!
    position: Int!
    "Every page, drafts included."
    pages: [Page!]!
  }

  "What readers can see."
  type Library { home: Page, "Other pages outside any folder, reached by links." pages: [Page!]!, collections: [Collection!]! }
  type Collection { id: ID!, title: String!, chapters: [Chapter!]! }
  type Chapter { title: String!, pages: [Page!]! }

  type Import { id: ID!, folderId: ID, filename: String!, total: Int!, done: Int!, added: Int!, state: String!, error: String }

  type Query {
    library: Library!
    folders: [Folder!]!
    page(id: ID!): Page
    "The first page outside any folder: what readers meet first."
    homePage: Page
    "Pages outside any folder, in order."
    loose: [Page!]!
    "The page as it was at a point in its history."
    past(pageId: ID!, pointId: ID!): Past
    "A conversation with the companion, oldest first: the page's own, or with a marker one of its markers'."
    thread(pageId: ID!, markerId: ID): [Message!]!
    "Whether an AI is connected."
    aiReady: Boolean!
    settings: Settings!
    "Imports that are running, or finished in the last few seconds."
    imports: [Import!]!
  }

  type Mutation {
    createFolder(title: String!, parentId: ID): Folder!
    renameFolder(id: ID!, title: String!): Folder!
    setFolderVisible(id: ID!, visible: Boolean!): Folder!
    deleteFolder(id: ID!): Boolean!
    "Puts these folders, in this order, at the top level or inside a folder. A folder from elsewhere is moved."
    orderFolders(ids: [ID!]!, parentId: ID): [Folder!]!

    "Without a folder, the page sits outside any folder."
    createPage(folderId: ID, title: String!): Page!
    renamePage(id: ID!, title: String!): Page!
    setPageVisible(id: ID!, visible: Boolean!): Page!
    "Times the words of the page's recording again, against the text as it now stands."
    timeRecording(pageId: ID!): Page!
    "Makes the page as it now stands the one readers see."
    publishPage(id: ID!): Page!
    "Takes the page out of the Reader. The draft is kept."
    unpublishPage(id: ID!): Page!
    "Puts the draft back to what readers see."
    discardChanges(id: ID!): Page!
    deletePage(id: ID!): Boolean!
    "Saves a page's text, one line per entry. The first line is the title. Marks are in the text: [words](~id) puts an animation on words, and a line that is only [picture](~id) gives one a place of its own. An animation the text newly refers to is made, with nothing drawn yet; one it no longer refers to comes off the page and is kept."
    savePageText(id: ID!, lines: [String!]!): Page!
    "Attaches a recording to a page, replacing any it had."
    setRecording(pageId: ID!, file: File!): Page!
    "Removes a page's recording. The page is hidden, since it can no longer be visible."
    removeRecording(pageId: ID!): Page!
    "Puts these pages, in this order, in a folder, or outside any folder. A page from elsewhere is moved."
    orderPages(folderId: ID, ids: [ID!]!): Boolean!

    "Says something to the companion: about the page, or with a marker about that marker's picture alone. What is said, and the answer, are kept in that conversation."
    converse(pageId: ID!, message: String!, selection: String, "The reading line the author's cursor is on." line: Int, "The marker the author is talking about, if one is open." markerId: ID, "Images of the marker (ids of its sources) that this message is sent with." images: [ID!], "Frames of the open marker as it moves now." frames: [FrameInput!], "True when this browser can play a picture and send frames back with look." canLook: Boolean): Reply!
    "Shows the companion a picture in motion after its change, so it can check its work and then answer."
    look(token: ID!, frames: [FrameInput!]!, "Written behaviours that did not compile in this browser: the layer, and what the compiler said." problems: [String!]): Reply!
    saveSettings(instructions: String!): Settings!

    "Puts an image into the page on a line of its own after the line at this index. It is traced into particles straight away."
    addImage(pageId: ID!, line: Int!, file: File!): Marker!
    "Keeps an image with a marker, for the companion to look at. It is not traced until asked."
    addSource(markerId: ID!, file: File!): Marker!

    "Makes a past point the page's present. Nothing is removed from history."
    restorePoint(pageId: ID!, pointId: ID!): Page!

    "Reads a PDF into a folder, or with no folder into Documents itself."
    importPdf(folderId: ID, file: File!): Import!
  }
`;

const PAGE = `id, title, visible, position, folder_id as "folderId", lines, audio_key as "audioKey", published_id as "publishedId", timings`;
const FOLDER = `id, title, visible, position, parent_id as "parentId"`;
const IMAGES = ['png', 'jpg', 'jpeg', 'webp', 'gif'];
const AUDIO = ['mp3', 'm4a', 'mp4', 'wav', 'aac', 'ogg', 'webm'];
/** Pages whose recording is being timed right now. */
const timing = new Map<string, 'working' | 'failed'>();
const timingProblem = new Map<string, string>();
const MARKER = `id, page_id as "pageId", scene`;
const parsed = <T>(v: unknown): T => (typeof v === 'string' ? JSON.parse(v) : v) as T;

/** An animation, and where the page's text refers to it from. */
interface MarkerRow { id: string; pageId: string; scene: unknown; at?: { line: number; words: string | null } | null }
/** Something that changes whenever the text it is given does, short enough for an address. */
const stamp = (text: string) => { let h = 5381; for (let i = 0; i < text.length; i++) h = ((h << 5) + h + text.charCodeAt(i)) >>> 0; return h.toString(36); };
/** The animations a page's lines refer to, in the order they come, each with where it is. */
async function markersOn(db: Db, pageId: string, lines: string[]): Promise<MarkerRow[]> {
  const have = new Map((await db.query<MarkerRow>(`select ${MARKER} from marker where page_id = $1 and scene is not null`, [pageId])).rows.map((m) => [m.id, m]));
  return animsIn(lines).filter((id) => have.has(id)).map((id) => ({ ...have.get(id)!, at: whereIs(lines, id) }));
}
const textOf = (lines: unknown) => parsed<{ text: string }[]>(lines).map((l) => l.text);
/** The animations of a page as it was at a point in its history. */
const markersThen = (state: PageState, pageId: string): MarkerRow[] => { const lines = state.lines.map((l) => l.text); return state.markers.map((m) => ({ ...m, pageId, at: whereIs(lines, m.id) })); };
/**
 * Brings the page's animations into step with its text: one the text newly refers to is made, with nothing
 * drawn yet; one it no longer refers to comes off the page (and is kept: history, or the mark typed back, returns it).
 */
async function inStep(db: Db, pageId: string, lines: string[]): Promise<void> {
  const refs = animsIn(lines).slice(0, 80);
  const known = new Set((await db.query<{ id: string }>('select id from marker where page_id = $1', [pageId])).rows.map((r) => r.id));
  for (const id of refs) if (!known.has(id)) await db.query('insert into marker (id, page_id, scene) values ($1, $2, $3) on conflict (id) do nothing', [id, pageId, JSON.stringify(EMPTY_SCENE)]);
  await db.query('update marker set removed = not (id = any($2::text[])) where page_id = $1', [pageId, refs]);
}
/** Puts a picture's own line after the line at `after`. */
const withLine = <T extends { text: string; cue: unknown }>(lines: T[], after: number, id: string): T[] => { const at = Math.max(0, Math.min(lines.length - 1, Math.round(after))); return [...lines.slice(0, at + 1), { ...lines[at], text: pictureLine(id) }, ...lines.slice(at + 1)]; };

/** Conversations in which the AI has changed a picture and is waiting to be shown it in motion. */
const looking = new Map<string, { about: Said; resume: (frames: Frame[], problems?: string[]) => Promise<Conversation>; at: number }>();
interface Said { pageId: string; about: string | null; message: string; sentWith: string[] }
/**
 * Keeps what the companion did. Its changes to pictures are saved at once, so the author sees them.
 * If it is waiting to see a picture move, that is all for now; otherwise what was said and the answer are kept too.
 */
async function settle(db: Db, said: Said, out: Conversation) {
  const { pageId, about } = said;
  let lines = parsed<{ text: string; cue: unknown }[]>((await one<{ lines: unknown }>(db, 'select lines from page where id = $1', [pageId])).lines), moved = false;
  for (const ch of out.changes) {
    const scene = JSON.stringify(await keep(db, ch.scene));
    await db.query('insert into marker (id, page_id, scene) values ($1, $2, $3) on conflict (id) do update set scene = excluded.scene', [ch.id, pageId, scene]);
    const at = whereIs(lines.map((l) => l.text), ch.id);
    if (!at) {
      // a new animation goes into the text: on the words it was asked for, or else on a line of its own after the line named
      const on = Math.max(0, Math.min(lines.length - 1, ch.fromLine)), marked = ch.words ? markWords(lines[on].text, ch.words, ch.id) : null;
      lines = marked ? lines.map((l, i) => (i === on ? { ...l, text: marked } : l)) : withLine(lines, on, ch.id);
      moved = true;
    } else if (at.words == null && ch.fromLine !== at.line && ch.fromLine !== at.line - 1) {
      // a picture with a line of its own, asked to sit after another line: its line moves
      const without = lines.filter((l) => l.text !== pictureLine(ch.id)), target = lines[Math.max(0, Math.min(lines.length - 1, ch.fromLine))];
      lines = withLine(without, Math.max(0, without.indexOf(target)), ch.id);
      moved = true;
    }
  }
  if (moved) { await db.query('update page set lines = $2, updated_at = now() where id = $1', [pageId, JSON.stringify(lines)]); await inStep(db, pageId, lines.map((l) => l.text)); }
  if (out.changes.length) await record(db, pageId, 'companion');
  const page = await one(db, `select ${PAGE} from page where id = $1`, [pageId]);
  const changedMarkers = out.changes.map((c) => c.id);
  if (out.look) {
    const token = newId();
    for (const [k, v] of looking) if (Date.now() - v.at > 5 * 60_000) looking.delete(k);
    looking.set(token, { about: said, resume: out.look.resume, at: Date.now() });
    return { reply: '', sources: [], changedMarkers, page, look: { token, markerId: out.look.id } };
  }
  const point = out.changes.length ? (await db.query<{ id: string }>('select id from revision where page_id = $1 order by seq desc limit 1', [pageId])).rows[0]?.id ?? null : null;
  // both sides are kept once there is an answer: a message the AI never answered is not left hanging in the conversation
  await db.query(`insert into message (id, page_id, marker_id, who, text, files, at) values ($1, $2, $3, 'author', $4, $5, now() - interval '1 millisecond')`, [newId(), pageId, about, said.message, JSON.stringify(said.sentWith)]);
  await db.query(`insert into message (id, page_id, marker_id, who, text, sources, revision_id) values ($1, $2, $3, 'ai', $4, $5, $6)`, [newId(), pageId, about, out.reply, JSON.stringify(out.sources), point]);
  return { reply: out.reply, sources: out.sources, changedMarkers, page, look: null };
}

/** Keeps an uploaded image as a source of a marker. Refuses what is not an image. */
async function keepImage({ db, storage }: Ctx, markerId: string, file: File, origin: string, use: string): Promise<{ id: string; bytes: Uint8Array; width: number; height: number }> {
  const ext = (file.name.split('.').pop() || '').toLowerCase();
  if (!IMAGES.includes(ext)) throw new GraphQLError('That file is not an image this can use. Try a PNG or a JPEG.');
  if (file.size > 12 * 1024 * 1024) throw new GraphQLError('That image is too large. Use one under 12 MB.');
  const bytes = new Uint8Array(await file.arrayBuffer());
  let size;
  try { size = await readImage(bytes, 64); } catch { throw new GraphQLError('That image could not be read.'); }
  const id = newId(), key = `sources/${markerId}-${id}.${ext}`;
  await storage.put(key, bytes);
  const { rows } = await db.query<{ n: number | null }>('select max(position) as n from source where marker_id = $1', [markerId]);
  await db.query('insert into source (id, marker_id, file_key, origin, use, width, height, position) values ($1, $2, $3, $4, $5, $6, $7, $8)', [id, markerId, key, origin, use, size.width, size.height, (rows[0]?.n ?? -1) + 1]);
  return { id, bytes, width: size.width, height: size.height };
}

/** A scene with nothing in it yet: what a marker has before anything is drawn for it. */
const EMPTY_SCENE = { v: 2, scale: 1.1, mist: 0.55, aspect: 1, layers: [], holes: [], steps: [] };
/** Gives every marker that has a sketch but no picture yet its particle description, traced from the sketch. */
export async function traceMissing({ db, storage }: Ctx): Promise<number> {
  const { rows } = await db.query<{ id: string; file_key: string; width: number; height: number }>(`select m.id, s.file_key, s.width, s.height from marker m join source s on s.marker_id = m.id and s.use = 'traced' where m.scene is null`);
  for (const r of rows) {
    const png = await storage.get(r.file_key);
    if (png) await db.query('update marker set scene = $2 where id = $1', [r.id, JSON.stringify(await keep(db, { ...(await traceSketch(png)), aspect: r.width / Math.max(1, r.height) }))]);
  }
  return rows.length;
}

/** A new page's picture cues: the field draws itself in over the first lines, then stays. */
export function linesWithCues(lines: string[]) {
  const steps = [0.1, 0.35];
  return lines.map((text, i) => ({ text, cue: { field: steps[i] ?? 1, stage: 0 } }));
}

/**
 * Carries picture cues across an edit. A line that is still there keeps its cue. A new or
 * reworded line takes the cue of the line before it, so the picture does not jump.
 */
export function keepCues(old: { text: string; cue: unknown }[], text: string[]) {
  const known = new Map(old.map((l) => [l.text, l.cue]));
  let last: unknown = old[0]?.cue ?? { field: 0.1, stage: 0 };
  return text.map((t) => {
    const cue = known.get(t) ?? last;
    last = cue;
    return { text: t, cue };
  });
}

/** Folders nest one level only. Refuses a move that would go deeper, or put a folder inside itself. */
async function mayHold(db: Db, parentId: string, childId: string | null): Promise<void> {
  const parent = (await db.query<{ parent_id: string | null }>('select parent_id from folder where id = $1', [parentId])).rows[0];
  if (!parent) throw new GraphQLError('That folder is no longer here.');
  if (parent.parent_id) throw new GraphQLError('A folder inside a folder cannot hold more folders.');
  if (!childId) return;
  if (childId === parentId) throw new GraphQLError('A folder cannot go inside itself.');
  const kids = (await db.query<{ n: string }>('select count(*) as n from folder where parent_id = $1', [childId])).rows[0];
  if (Number(kids.n) > 0) throw new GraphQLError('A folder that holds folders cannot go inside another.');
}

async function one<T>(db: Db, sql: string, params: unknown[]): Promise<T> {
  const { rows } = await db.query<T>(sql, params);
  if (!rows[0]) throw new Error('Not found');
  return rows[0];
}

async function runImport(ctx: Ctx, importId: string, folderId: string | null, bytes: Uint8Array) {
  const { db, storage } = ctx;
  try {
    const { rows: existing } = await db.query<{ title: string }>('select title from page where folder_id is not distinct from $1::text', [folderId]);
    const have = new Set(existing.map((r) => r.title.trim().toLowerCase()));
    const { rows: top } = await db.query<{ max: number | null }>('select max(position) as max from page where folder_id is not distinct from $1::text', [folderId]);
    let position = (top[0]?.max ?? -1) + 1;
    await importPdf(bytes, async (page, total) => {
      let added = 0;
      const title = /[a-z0-9]/i.test(page.title) ? page.title : 'Untitled';
      const lines = page.lines.length ? [title, ...page.lines.slice(1)] : [title];
      // a page already in this folder, by title, is left alone
      if (!page.blank && !(have.has(title.toLowerCase()) && title !== 'Untitled')) {
        const id = newId(title);
        // each sketch gets a line of its own under the line it was drawn under; from the bottom up, so earlier places do not move
        const marks = page.sketches.map(() => newId());
        let withSketches = linesWithCues(lines);
        for (let i = page.sketches.length - 1; i >= 0; i--) withSketches = withLine(withSketches, page.sketches[i].afterLine, marks[i]);
        await db.query('insert into page (id, folder_id, title, position, visible, lines) values ($1, $2, $3, $4, false, $5)', [id, folderId, title, position++, JSON.stringify(withSketches)]);
        for (let i = 0; i < page.sketches.length; i++) {
          const sk = page.sketches[i], key = `sketches/${id}-${i}.png`;
          await storage.put(key, sk.png);
          await db.query('insert into marker (id, page_id, scene) values ($1, $2, $3)', [marks[i], id, JSON.stringify(await keep(db, { ...(await traceSketch(sk.png)), aspect: sk.width / Math.max(1, sk.height) }))]);
          await db.query(`insert into source (id, marker_id, file_key, origin, use, width, height) values ($1, $2, $3, 'pdf', 'traced', $4, $5)`, [newId(), marks[i], key, sk.width, sk.height]);
        }
        have.add(title.toLowerCase());
        await record(db, id, 'import');
        added = 1;
      }
      await db.query('update import set total = $2, done = done + 1, added = added + $3 where id = $1', [importId, total, added]);
    });
    await db.query(`update import set state = 'done' where id = $1`, [importId]);
  } catch (err) {
    await db.query(`update import set state = 'failed', error = $2 where id = $1`, [importId, String((err as Error).message || err)]);
  }
}

/** A page may be published when it has a recording. A page that readers already see without one (the first pages) may be published again without one. */
async function mayPublish(db: Db, p: { id: string; audioKey: string | null; publishedId: string | null }): Promise<boolean> {
  if (p.audioKey) return true;
  const live = p.publishedId ? await publishedState(db, p.id) : null;
  return !!live && !live.audioKey;
}
/** Times the words of a page's recording and keeps the result with the page. A failure is remembered, not thrown: the page still plays without it. */
async function timeWords(db: Db, storage: Storage, pageId: string): Promise<void> {
  if (!canAlign() || timing.get(pageId) === 'working') return;
  const page = (await db.query<{ lines: unknown; audio_key: string | null }>('select lines, audio_key from page where id = $1', [pageId])).rows[0];
  if (!page?.audio_key) return;
  timing.set(pageId, 'working'); timingProblem.delete(pageId);
  try {
    const audio = await storage.get(page.audio_key);
    if (!audio) throw new Error('The recording could not be read.');
    const timings = await align(audio, page.audio_key.split('/').pop()!, parsed<{ text: string }[]>(page.lines).map((l) => l.text));
    // only if it is still the same recording: another may have been attached meanwhile
    await db.query('update page set timings = $3 where id = $1 and audio_key = $2', [pageId, page.audio_key, JSON.stringify(timings)]);
    timing.delete(pageId);
    await record(db, pageId, 'timing');
  } catch (err) { timing.set(pageId, 'failed'); timingProblem.set(pageId, String((err as Error).message || err)); }
}
async function publishPage(db: Db, id: string, storage?: Storage) {
  const page = await one<{ id: string; audioKey: string | null; publishedId: string | null }>(db, `select ${PAGE} from page where id = $1`, [id]);
  if (!(await mayPublish(db, page))) throw new GraphQLError('This page needs a recording before it can be published.');
  // readers should get words that land on the voice: if the text changed since it was timed, time it again first
  const now = await one<{ lines: unknown; timings: unknown; audioKey: string | null }>(db, `select ${PAGE} from page where id = $1`, [id]);
  if (storage && now.audioKey && canAlign() && !fits(parsed<Timings | null>(now.timings), parsed<{ text: string }[]>(now.lines).map((l) => l.text))) await timeWords(db, storage, id);
  await publish(db, id);
  return one(db, `select ${PAGE} from page where id = $1`, [id]);
}
async function unpublishPage(db: Db, id: string) {
  await unpublish(db, id);
  return one(db, `select ${PAGE} from page where id = $1`, [id]);
}
/** Pages as readers see them: each as it was when last published, not as it is being edited. */
async function asPublished(db: Db, rows: any[]): Promise<any[]> {
  const out = [];
  for (const row of rows) {
    const state = await publishedState(db, row.id);
    if (!state) { out.push(row); continue; }
    const markers = markersThen(state, row.id), lines = state.lines;
    out.push({ ...row, title: state.lines[0]?.text ?? row.title, audioKey: state.audioKey, timings: state.timings ?? null, frozen: { lines, markers } });
  }
  return out;
}

const resolvers = {
  Query: {
    async library(_: unknown, __: unknown, { db }: Ctx) {
      // pages outside any folder: the first visible one is home, the rest are reached by links
      const loose = await asPublished(db, (await db.query(`select ${PAGE} from page where folder_id is null and visible order by position, created_at`)).rows);
      const home = loose[0] || null;
      // a top-level folder is a book; a folder inside it is a chapter; pages directly in the book come first, under no heading
      const visiblePages = async (folderId: string) => asPublished(db, (await db.query(`select ${PAGE} from page where folder_id = $1 and visible order by position, created_at`, [folderId])).rows);
      const books = (await db.query(`select ${FOLDER} from folder where visible and parent_id is null order by position, created_at`)).rows;
      const collections = [];
      for (const book of books) {
        const chapters = [];
        const own = await visiblePages(book.id);
        if (own.length) chapters.push({ title: '', pages: own });
        for (const ch of (await db.query(`select ${FOLDER} from folder where visible and parent_id = $1 order by position, created_at`, [book.id])).rows) {
          const pages = await visiblePages(ch.id);
          if (pages.length) chapters.push({ title: ch.title, pages });
        }
        collections.push({ id: book.id, title: book.title, chapters });
      }
      return { home, pages: loose.slice(1), collections };
    },
    async folders(_: unknown, __: unknown, { db }: Ctx) { return (await db.query(`select ${FOLDER} from folder order by position, created_at`)).rows; },
    async page(_: unknown, { id }: { id: string }, { db }: Ctx) { return (await db.query(`select ${PAGE} from page where id = $1`, [id])).rows[0] || null; },
    aiReady: () => aiReady(),
    async thread(_: unknown, { pageId, markerId = null }: { pageId: string; markerId?: string | null }, { db }: Ctx) {
      const { rows } = await db.query<{ id: string; who: string; text: string; at: Date | string; sources: unknown; files: unknown }>('select id, who, text, at, sources, files from message where page_id = $1 and marker_id is not distinct from $2::text order by at, id', [pageId, markerId]);
      const keys = new Map((await db.query<{ id: string; file_key: string }>('select s.id, s.file_key from source s join marker m on m.id = s.marker_id where m.page_id = $1', [pageId])).rows.map((r) => [r.id, '/files/' + r.file_key]));
      return rows.map((r) => ({ ...r, at: new Date(r.at).toISOString(), sources: parsed(r.sources) || [], images: (parsed<string[]>(r.files) || []).map((i) => keys.get(i)).filter(Boolean) }));
    },
    async settings(_: unknown, __: unknown, { db }: Ctx) { return { instructions: (await db.query<{ value: string }>(`select value from setting where key = 'instructions'`)).rows[0]?.value ?? '' }; },
    async past(_: unknown, { pageId, pointId }: { pageId: string; pointId: string }, { db }: Ctx) {
      const rev = (await db.query<{ id: string; at: Date | string; state: unknown }>('select id, at, state from revision where id = $1 and page_id = $2', [pointId, pageId])).rows[0];
      if (!rev) return null;
      const state = parsed<PageState>(rev.state);
      const markers = markersThen(state, pageId), lines = state.lines;
      return { id: rev.id, at: new Date(rev.at).toISOString(), lines, audioUrl: state.audioKey ? '/files/' + state.audioKey : null, markers };
    },
    async homePage(_: unknown, __: unknown, { db }: Ctx) { return (await db.query(`select ${PAGE} from page where folder_id is null order by position, created_at limit 1`)).rows[0] || null; },
    async loose(_: unknown, __: unknown, { db }: Ctx) { return (await db.query(`select ${PAGE} from page where folder_id is null order by position, created_at`)).rows; },
    async imports(_: unknown, __: unknown, { db }: Ctx) {
      return (await db.query(`select id, folder_id as "folderId", filename, total, done, added, state, error from import where state = 'running' or created_at > now() - interval '20 seconds' order by created_at`)).rows;
    },
  },
  Folder: {
    async pages(f: { id: string }, _: unknown, { db }: Ctx) { return (await db.query(`select ${PAGE} from page where folder_id = $1 order by position, created_at`, [f.id])).rows; },
  },
  Page: {
    lines: (p: { lines: unknown; frozen?: { lines: unknown } }) => p.frozen?.lines ?? parsed(p.lines),
    hasAudio: (p: { audioKey: string | null }) => !!p.audioKey,
    async history(p: { id: string; publishedId: string | null }, _: unknown, { db }: Ctx) {
      return (await db.query<{ id: string; at: Date | string; kind: string; published_at: unknown }>('select id, at, kind, published_at from revision where page_id = $1 order by seq', [p.id])).rows.map((r) => ({ id: r.id, kind: r.kind, at: new Date(r.at).toISOString(), published: r.published_at != null, live: r.id === p.publishedId }));
    },
    changed: (p: { id: string }, _: unknown, { db }: Ctx) => changedSince(db, p.id),
    timings: (p: { lines: unknown; timings: unknown; frozen?: { lines: { text: string }[] } }) => { const lines = (p.frozen?.lines ?? parsed<{ text: string }[]>(p.lines)).map((l) => l.text); return layOnto(parsed<Timings | null>(p.timings), lines); },
    timing: (p: { id: string; lines: unknown; audioKey: string | null; timings: unknown }) => (!p.audioKey ? 'none' : timing.get(p.id) === 'working' ? 'working' : fits(parsed<Timings | null>(p.timings), parsed<{ text: string }[]>(p.lines).map((l) => l.text)) ? 'ready' : timing.get(p.id) === 'failed' ? 'failed' : !canAlign() ? 'off' : p.timings ? 'stale' : 'none'),
    timingProblem: (p: { id: string }) => timingProblem.get(p.id) ?? null,
    publishable: (p: { id: string; audioKey: string | null; publishedId: string | null }, _: unknown, { db }: Ctx) => mayPublish(db, p),
    audioUrl: (p: { audioKey: string | null }) => (p.audioKey ? '/files/' + p.audioKey : null),
    async markers(p: { id: string; lines: unknown; frozen?: { markers: unknown[] } }, _: unknown, { db }: Ctx) {
      return p.frozen ? p.frozen.markers : markersOn(db, p.id, textOf(p.lines));
    },
  },
  JSON: new GraphQLScalarType({ name: 'JSON', serialize: (v) => v, parseValue: (v) => v }),
  Marker: {
    kind: (m: MarkerRow) => (m.at && m.at.words != null ? 'words' : 'block'),
    line: (m: MarkerRow) => m.at?.line ?? 0,
    words: (m: MarkerRow) => m.at?.words ?? null,
    async sources(m: MarkerRow, _: unknown, { db }: Ctx) {
      return (await db.query<{ id: string; file_key: string; origin: string; use: string }>('select id, file_key, origin, use from source where marker_id = $1 order by position, created_at', [m.id])).rows.map((r) => ({ id: r.id, url: '/files/' + r.file_key, origin: r.origin, use: r.use }));
    },
    stillUrl: (m: MarkerRow) => `/still/${m.id}.png?v=${stamp(JSON.stringify(m.scene))}`,
    scene: (m: MarkerRow, _: unknown, { db }: Ctx) => drawn(db, m.scene),
  },
  Mutation: {
    async createFolder(_: unknown, { title, parentId }: { title: string; parentId?: string | null }, { db }: Ctx) {
      if (parentId) await mayHold(db, parentId, null);
      const { rows } = await db.query<{ max: number | null }>('select max(position) as max from folder where parent_id is not distinct from $1', [parentId ?? null]);
      return one(db, `insert into folder (id, title, position, parent_id) values ($1, $2, $3, $4) returning ${FOLDER}`, [newId(title), title.trim() || 'Untitled', (rows[0]?.max ?? -1) + 1, parentId ?? null]);
    },
    renameFolder: (_: unknown, { id, title }: { id: string; title: string }, { db }: Ctx) => one(db, `update folder set title = $2 where id = $1 returning ${FOLDER}`, [id, title.trim() || 'Untitled']),
    setFolderVisible: (_: unknown, { id, visible }: { id: string; visible: boolean }, { db }: Ctx) => one(db, `update folder set visible = $2 where id = $1 returning ${FOLDER}`, [id, visible]),
    async deleteFolder(_: unknown, { id }: { id: string }, { db }: Ctx) { await db.query('delete from folder where id = $1', [id]); return true; },
    async orderFolders(_: unknown, { ids, parentId }: { ids: string[]; parentId?: string | null }, { db }: Ctx) {
      if (parentId) for (const id of ids) await mayHold(db, parentId, id);
      for (let i = 0; i < ids.length; i++) await db.query('update folder set position = $2, parent_id = $3 where id = $1', [ids[i], i, parentId ?? null]);
      return (await db.query(`select ${FOLDER} from folder order by position, created_at`)).rows;
    },
    async createPage(_: unknown, { folderId = null, title }: { folderId?: string | null; title: string }, { db }: Ctx) {
      const t = title.trim() || 'Untitled';
      const { rows } = await db.query<{ max: number | null }>('select max(position) as max from page where folder_id is not distinct from $1::text', [folderId]);
      return one(db, `insert into page (id, folder_id, title, position, lines) values ($1, $2, $3, $4, $5) returning ${PAGE}`, [newId(t), folderId, t, (rows[0]?.max ?? -1) + 1, JSON.stringify(linesWithCues([t]))]);
    },
    async renamePage(_: unknown, { id, title }: { id: string; title: string }, { db }: Ctx) {
      const t = title.trim() || 'Untitled';
      const page = await one<{ lines: any }>(db, 'select lines from page where id = $1', [id]);
      const lines = typeof page.lines === 'string' ? JSON.parse(page.lines) : page.lines;
      if (lines[0]) lines[0].text = t;                      // a page's first line is its title
      return one(db, `update page set title = $2, lines = $3, updated_at = now() where id = $1 returning ${PAGE}`, [id, t, JSON.stringify(lines)]);
    },
    // the older name for publishing and unpublishing
    setPageVisible: (_: unknown, { id, visible }: { id: string; visible: boolean }, { db, storage }: Ctx) => (visible ? publishPage(db, id, storage) : unpublishPage(db, id)),
    publishPage: (_: unknown, { id }: { id: string }, { db, storage }: Ctx) => publishPage(db, id, storage),
    unpublishPage: (_: unknown, { id }: { id: string }, { db }: Ctx) => unpublishPage(db, id),
    async discardChanges(_: unknown, { id }: { id: string }, { db }: Ctx) {
      const page = await one<{ publishedId: string | null }>(db, `select ${PAGE} from page where id = $1`, [id]);
      if (!page.publishedId) throw new GraphQLError('This page is not published, so there is nothing to go back to.');
      await restore(db, id, page.publishedId);
      return one(db, `select ${PAGE} from page where id = $1`, [id]);
    },
    async addImage(_: unknown, { pageId, line, file }: { pageId: string; line: number; file: File }, ctx: Ctx) {
      const { db } = ctx;
      await one(db, 'select id from page where id = $1', [pageId]);
      const id = newId();
      await db.query('insert into marker (id, page_id) values ($1, $2)', [id, pageId]);
      try {
        const kept = await keepImage(ctx, id, file, 'document', 'traced');
        const scene = await keep(db, { ...(await traceSketch(kept.bytes)), aspect: kept.width / Math.max(1, kept.height) });
        const mark = await one<MarkerRow>(db, `update marker set scene = $2 where id = $1 returning ${MARKER}`, [id, JSON.stringify(scene)]);
        // its line goes into the text as it stands now, after the line asked for
        const lines = withLine(parsed<{ text: string; cue: unknown }[]>((await one<{ lines: unknown }>(db, 'select lines from page where id = $1', [pageId])).lines), line, id);
        await db.query('update page set lines = $2, updated_at = now() where id = $1', [pageId, JSON.stringify(lines)]);
        return { ...mark, at: whereIs(lines.map((l) => l.text), id) };
      } catch (err) { await db.query('delete from marker where id = $1', [id]); throw err; }
    },
    async addSource(_: unknown, { markerId, file }: { markerId: string; file: File }, ctx: Ctx) {
      const mark = await one<MarkerRow>(ctx.db, `select ${MARKER} from marker where id = $1`, [markerId]).catch(() => { throw new GraphQLError('That marker is no longer here. Save the page and try again.'); });
      await keepImage(ctx, markerId, file, 'chat', 'reference');
      return { ...mark, at: whereIs(textOf((await one<{ lines: unknown }>(ctx.db, 'select lines from page where id = $1', [mark.pageId])).lines), markerId) };
    },
    async setRecording(_: unknown, { pageId, file }: { pageId: string; file: File }, { db, storage }: Ctx) {
      await one(db, 'select id from page where id = $1', [pageId]);
      const ext = (file.name.split('.').pop() || '').toLowerCase();
      if (!AUDIO.includes(ext)) throw new GraphQLError('That file is not a recording this can use. Try mp3, m4a or wav.');
      const key = `audio/${pageId}-${Date.now().toString(36)}.${ext}`;
      await storage.put(key, new Uint8Array(await file.arrayBuffer()));
      const page = await one(db, `update page set audio_key = $2, timings = null, updated_at = now() where id = $1 returning ${PAGE}`, [pageId, key]);
      void timeWords(db, storage, pageId);                     // carries on after this answer is sent
      return page;
    },
    async timeRecording(_: unknown, { pageId }: { pageId: string }, { db, storage }: Ctx) {
      if (!canAlign()) throw new GraphQLError('No speech service is connected. Set ELEVENLABS_API_KEY on the server to time the words.');
      await timeWords(db, storage, pageId);
      return one(db, `select ${PAGE} from page where id = $1`, [pageId]);
    },
    // only the draft loses its recording; a published page keeps the one it was published with
    removeRecording: (_: unknown, { pageId }: { pageId: string }, { db }: Ctx) => one(db, `update page set audio_key = null, timings = null, updated_at = now() where id = $1 returning ${PAGE}`, [pageId]),
    async savePageText(_: unknown, { id, lines }: { id: string; lines: string[] }, { db }: Ctx) {
      const page = await one<{ lines: any }>(db, 'select lines from page where id = $1', [id]);
      const old: { text: string; cue: unknown }[] = typeof page.lines === 'string' ? JSON.parse(page.lines) : page.lines;
      const text = lines.map((t) => t.replace(/\s+/g, ' ').trim()).filter(Boolean);
      if (!text.length) text.push('Untitled');
      await inStep(db, id, text);
      return one(db, `update page set title = $2, lines = $3, updated_at = now() where id = $1 returning ${PAGE}`, [id, text[0], JSON.stringify(keepCues(old, text))]);
    },
    async deletePage(_: unknown, { id }: { id: string }, { db }: Ctx) { await db.query('delete from page where id = $1', [id]); return true; },
    async orderPages(_: unknown, { folderId = null, ids }: { folderId?: string | null; ids: string[] }, { db }: Ctx) {
      for (let i = 0; i < ids.length; i++) await db.query('update page set folder_id = $2::text, position = $3 where id = $1', [ids[i], folderId, i]);
      return true;
    },
    async saveSettings(_: unknown, { instructions }: { instructions: string }, { db }: Ctx) {
      await db.query(`insert into setting (key, value) values ('instructions', $1) on conflict (key) do update set value = excluded.value`, [instructions]);
      return { instructions };
    },
    async converse(_: unknown, { pageId, message, selection, line, markerId, images, frames, canLook }: { pageId: string; message: string; selection?: string | null; line?: number | null; markerId?: string | null; images?: string[] | null; frames?: Frame[] | null; canLook?: boolean | null }, { db, storage }: Ctx) {
      const page = await one<{ lines: unknown }>(db, 'select lines from page where id = $1', [pageId]);
      const marks = await markersOn(db, pageId, textOf(page.lines));
      const sketchOf = async (id: string) => { const src = (await db.query<{ file_key: string }>(`select file_key from source where marker_id = $1 and use = 'traced' order by position, created_at limit 1`, [id])).rows[0]; return src ? storage.get(src.file_key) : null; };
      const instructions = (await db.query<{ value: string }>(`select value from setting where key = 'instructions'`)).rows[0]?.value ?? '';
      const about = marks.some((m) => m.id === markerId) ? markerId! : null;
      // the conversation so far is the one kept for this page, or for this marker
      const history = (await db.query<Turn>('select who, text from (select who, text, at, id from message where page_id = $1 and marker_id is not distinct from $2::text order by at desc, id desc limit 16) t order by at, id', [pageId, about])).rows;
      // every image kept with the open marker is shown to the AI, small enough to send
      const kept = about ? (await db.query<{ id: string; file_key: string; origin: string; use: string }>(`select id, file_key, origin, use from source where marker_id = $1 and use <> 'ignored' order by position, created_at`, [about])).rows.slice(-8) : [];
      const shown: { id: string; origin: string; use: string; png: Uint8Array; bytes: Uint8Array; aspect: number }[] = [];
      for (const src of kept) { const bytes = await storage.get(src.file_key); if (!bytes) continue; try { const im = await readImage(bytes); shown.push({ id: src.id, origin: src.origin, use: src.use, png: im.png, bytes, aspect: im.width / Math.max(1, im.height) }); } catch { /* an image that cannot be read is left out */ } }
      const sentWith = (images || []).filter((i) => kept.some((k) => k.id === i));
      let out;
      try {
        out = await converse({
          images: shown, sentWith,
          forget: async (sourceId) => { if (!shown.some((x) => x.id === sourceId)) return false; await db.query(`update source set use = 'ignored' where id = $1`, [sourceId]); return true; },
          trace: async (sourceId) => { const src = shown.find((x) => x.id === sourceId); if (!src) return null; await db.query(`update source set use = 'traced' where id = $1`, [sourceId]); return { ...(await traceSketch(src.bytes)), aspect: src.aspect }; },
          lines: parsed<{ text: string }[]>(page.lines).map((l) => l.text), selection: selection?.trim() || null, history, message, instructions,
          pictures: await Promise.all(marks.map(async (m) => ({ id: m.id, sketch: await sketchOf(m.id), fromLine: m.at?.line ?? 0, words: m.at?.words ?? null, scene: await load(db, m.scene) }))),
          about, frames: frames ?? undefined, canLook: !!canLook,
          line: line ?? null,
          still: (p) => renderScene(withoutHoles(p.scene)),
        });
      } catch (err) { throw new GraphQLError((err as Error).message); }
      return settle(db, { pageId, about, message, sentWith }, out);
    },
    async look(_: unknown, { token, frames, problems }: { token: string; frames: Frame[]; problems?: string[] | null }, { db }: Ctx) {
      const held = looking.get(token);
      if (!held) throw new GraphQLError('That took too long, so the companion stopped waiting. Say it again.');
      looking.delete(token);
      let out;
      try { out = await held.resume(frames, problems ?? []); } catch (err) { throw new GraphQLError((err as Error).message); }
      return settle(db, held.about, out);
    },
    async restorePoint(_: unknown, { pageId, pointId }: { pageId: string; pointId: string }, { db }: Ctx) {
      try { await restore(db, pageId, pointId); } catch (err) { throw new GraphQLError((err as Error).message); }
      return one(db, `select ${PAGE} from page where id = $1`, [pageId]);
    },
    async importPdf(_: unknown, { folderId = null, file }: { folderId?: string | null; file: File }, ctx: Ctx) {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const id = newId(), key = `imports/${id}.pdf`;
      if (folderId) await one(ctx.db, 'select id from folder where id = $1', [folderId]);
      await ctx.storage.put(key, bytes);
      const row = await one(ctx.db, `insert into import (id, folder_id, filename, file_key) values ($1, $2, $3, $4) returning id, folder_id as "folderId", filename, total, done, added, state, error`, [id, folderId, file.name || 'import.pdf', key]);
      void runImport(ctx, id, folderId, bytes);            // carries on after this answer is sent
      return row;
    },
  },
};

// every change to a page's text, recording or pictures adds a point to its history
const RECORDED: Record<string, (args: any, result: any) => string | undefined> = {
  createPage: (_a, r) => r?.id, renamePage: (a) => a.id, savePageText: (a) => a.id,
  setRecording: (a) => a.pageId, removeRecording: (a) => a.pageId, addImage: (a) => a.pageId,
};
for (const [name, pageOf] of Object.entries(RECORDED)) {
  const fn = (resolvers.Mutation as any)[name];
  (resolvers.Mutation as any)[name] = async (root: unknown, args: any, ctx: Ctx, info: unknown) => {
    const out = await fn(root, args, ctx, info);
    const pageId = pageOf(args, out);
    if (pageId) await record(ctx.db, pageId, name);
    return out;
  };
}

// Readers may ask for the library and nothing else. Everything the Studio does needs a signed-in author.
const OPEN = ['library'];
for (const kind of ['Query', 'Mutation'] as const) {
  const fields = (resolvers as any)[kind] as Record<string, (...args: any[]) => unknown>;
  for (const name of Object.keys(fields)) {
    if (kind === 'Query' && OPEN.includes(name)) continue;
    const inner = fields[name];
    fields[name] = (parent: unknown, args: unknown, ctx: Ctx, info: unknown) => {
      if (ctx.authed === false) throw new GraphQLError('Sign in to the Studio first.', { extensions: { code: 'UNAUTHENTICATED' } });
      return inner(parent, args, ctx, info);
    };
  }
}

export const schema = createSchema<Ctx>({ typeDefs, resolvers: resolvers as any });
