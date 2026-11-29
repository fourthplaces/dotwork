// The page format, held once. The Reader, the Studio and the server all import it.

/** What the picture does when a line is reached. */
export interface Cue {
  /** How much of the field has been drawn, 0 to 1. */
  field: number;
  /** 0 nothing yet, 1 the sphere, 2 the land, 3 the living, 4 the same light in every thing. */
  stage: number;
  /** How close we are. 1 when left out. */
  zoom?: number;
  /** The field fades. 1 when left out. */
  dim?: number;
  /** The field breathes wider, 0 to 1. */
  energy?: number;
  /** The sphere shivers, 0 to 1. */
  tremor?: number;
  /** The animation that is on, by id. Left out when none is. Never stored: whoever plays the page works it out from the marks in the text. */
  picture?: string;
}

export interface Line {
  text: string;
  cue: Cue;
}

/** One page as readers see it. The first line is the title. */
export interface Page {
  id: string;
  title: string;
  lines: Line[];
  /** The page's recording, if it has one. */
  audioUrl?: string | null;
  /** When each line and each of its words is spoken in the recording, one entry per line (null for a line that is not read). Absent until the recording has been timed. */
  timings?: ({ start: number; end: number; words: number[] } | null)[] | null;
  /** The page's animations, each under the id the text's marks refer to it by. */
  markers?: { id: string; scene: unknown }[];
}

export interface Chapter {
  /** May be empty: a collection with no chapters yet just lists its pages. */
  title: string;
  pages: Page[];
}

export interface Collection {
  id: string;
  title: string;
  chapters: Chapter[];
}

/** What is visible to readers, in order. */
export interface Library {
  /** The first thing every visitor meets. */
  home: Page | null;
  /** Other pages outside any folder. They are reached by links. */
  pages: Page[];
  collections: Collection[];
}

/** Asks the GraphQL API a question. Used by the Reader and the Studio alike. */
export async function gql<T>(endpoint: string, query: string, variables?: Record<string, unknown>): Promise<T> {
  const res = await fetch(endpoint, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ query, variables }) });
  if (!res.ok) throw new Error('The server answered ' + res.status);
  const body = (await res.json()) as { data?: T; errors?: { message: string }[] };
  if (body.errors?.length) throw new Error(body.errors[0].message);
  return body.data as T;
}

const CUE = 'cue { field stage zoom dim energy tremor }';
const PAGE = `id title audioUrl timings { start end words } markers { id scene } lines { text ${CUE} }`;
const LIBRARY = `{ library {
  home { ${PAGE} }
  pages { ${PAGE} }
  collections { id title chapters { title pages { ${PAGE} } } }
} }`;

/** Loads everything readers can see, in one request. */
export async function loadLibrary(endpoint: string): Promise<Library> {
  const { library } = await gql<{ library: Library }>(endpoint, LIBRARY);
  // the API sends unset cue values as null; the picture expects them to be absent
  const tidy = (pg: Page) => { for (const ln of pg.lines) for (const k of Object.keys(ln.cue) as (keyof Cue)[]) if (ln.cue[k] == null) delete ln.cue[k]; };
  if (library.home) tidy(library.home);
  library.pages.forEach(tidy);
  for (const col of library.collections) for (const ch of col.chapters) ch.pages.forEach(tidy);
  return library;
}

// ---------- marks ----------
// A mark is written in a line round the words it is on: [words](targets). Targets are separated by
// spaces. One beginning ~ is an animation, by id. Any other is where a link leads: a web address, or a
// place in the Reader (/collection, /collection/page, /page for a page outside any folder, /collections).
// Two kinds of line are a mark and nothing else, and are not read aloud:
//   [rabbit](where)    the white rabbit: a picture that leads somewhere
//   [picture](~id)     an animation with a place of its own, as a sketch has
// Everything that reads a page's words goes through `plain`, so marking changes nothing about what is read.

export interface Piece { text: string; /** Where a link on these words leads. */ to?: string; /** The animation marked on these words, by id. */ anim?: string }
const MARK = /\[([^\]]+)\]\(([^)]*)\)/g;
const ID = /^[a-z0-9-]{4,40}$/;
const targets = (inside: string): { to?: string; anim?: string } => {
  const out: { to?: string; anim?: string } = {};
  for (const t of inside.trim().split(/\s+/).filter(Boolean)) { if (t[0] === '~') { if (ID.test(t.slice(1))) out.anim ??= t.slice(1); } else out.to ??= t; }
  return out;
};
const written = (p: Piece) => { const t = [p.to, p.anim ? '~' + p.anim : ''].filter(Boolean).join(' '); return t && p.text.trim() ? `[${p.text}](${t})` : p.text; };

/** A line as its words, in order, each run with what is marked on it. */
export function pieces(line: string): Piece[] {
  const out: Piece[] = [];
  let at = 0;
  for (const m of line.matchAll(MARK)) {
    if (m.index! > at) out.push({ text: line.slice(at, m.index) });
    out.push({ text: m[1], ...targets(m[2]) });
    at = m.index! + m[0].length;
  }
  if (at < line.length) out.push({ text: line.slice(at) });
  return out;
}
/** Pieces back as a line. Runs next to each other with the same marks become one. */
export function lineOf(parts: Piece[]): string {
  const merged: Piece[] = [];
  for (const p of parts) { if (!p.text) continue; const last = merged[merged.length - 1]; if (last && last.to === p.to && last.anim === p.anim) last.text += p.text; else merged.push({ ...p }); }
  return merged.map(written).join('');
}

/** The words of a line as they are read, without the marks. */
export function plain(line: string): string { return pieces(line).map((p) => p.text).join(''); }

/** Where the rabbit leads, when the whole line is a rabbit; otherwise null. */
export function rabbitOf(line: string): string | null {
  const m = /^\s*\[rabbit\]\(([^)\s]+)\)\s*$/i.exec(line);
  return m ? m[1] : null;
}
/** The animation, when the whole line is a picture with a place of its own; otherwise null. */
export function pictureOf(line: string): string | null {
  const m = /^\s*\[picture\]\(\s*~([a-z0-9-]{4,40})\s*\)\s*$/i.exec(line);
  return m ? m[1] : null;
}
/** A picture's line. */
export const pictureLine = (id: string) => `[picture](~${id})`;
/** Whether a line is read aloud: a rabbit and a picture are not. */
export const isRead = (line: string) => !rabbitOf(line) && !pictureOf(line);

/** Every animation a page's lines refer to, in the order they come. */
export function animsIn(lines: string[]): string[] {
  const out: string[] = [];
  for (const line of lines) { const own = pictureOf(line); for (const id of own ? [own] : rabbitOf(line) ? [] : pieces(line).map((p) => p.anim)) if (id && !out.includes(id)) out.push(id); }
  return out;
}
/** Where an animation is marked: on which line, and on which words (none for a picture with a line of its own). Null if no line refers to it. */
export function whereIs(lines: string[], id: string): { line: number; words: string | null } | null {
  for (let i = 0; i < lines.length; i++) {
    if (pictureOf(lines[i]) === id) return { line: i, words: null };
    if (rabbitOf(lines[i])) continue;
    const words = pieces(lines[i]).filter((p) => p.anim === id).map((p) => p.text).join('');
    if (words) return { line: i, words: words.replace(/\s+/g, ' ').trim() };
  }
  return null;
}

/**
 * Marks part of a line: the characters from `starts` to `ends` of the line as read. What else is marked
 * there (a link) stays. `anim` null takes any animation off those words.
 */
export function mark(line: string, starts: number, ends: number, anim: string | null): string {
  if (!isRead(line) || !(ends > starts)) return line;
  const out: Piece[] = [];
  let at = 0;
  for (const p of pieces(line)) {
    const a = Math.max(0, Math.min(p.text.length, starts - at)), b = Math.max(0, Math.min(p.text.length, ends - at));
    if (a > 0) out.push({ ...p, text: p.text.slice(0, a) });
    if (b > a) out.push({ ...p, text: p.text.slice(a, b), anim: anim ?? undefined });
    if (b < p.text.length) out.push({ ...p, text: p.text.slice(b) });
    at += p.text.length;
  }
  return lineOf(out);
}
/** Marks the first place these words come on a line. Null if they are not there. */
export function markWords(line: string, words: string, anim: string): string | null {
  const text = plain(line), find = words.replace(/\s+/g, ' ').trim();
  const at = find ? text.indexOf(find) : -1;
  return at < 0 || !isRead(line) ? null : mark(line, at, at + find.length, anim);
}
/** Takes an animation off a page: off the words it is on, and its own line if it has one. */
export function unmark(lines: string[], id: string): string[] {
  return lines.filter((l) => pictureOf(l) !== id).map((l) => (isRead(l) && l.includes('~' + id) ? lineOf(pieces(l).map((p) => (p.anim === id ? { ...p, anim: undefined } : p))) : l));
}
