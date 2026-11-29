import { gql } from '@dotwork/content';

/** A particle picture pinned to a place in the text. Its sources are the images it was made from. */
export interface Marker { id: string; sources: { url: string }[]; }
/** The author's sketch for a marker, if it has one. */
export const sketchOf = (m: Marker) => m.sources[0]?.url ?? null;
export interface Turn { who: string; text: string; }
/** An image kept with a marker. */
export interface MarkerSource { id: string; url: string; /** pdf, document or chat. */ origin: string; /** traced or reference. */ use: string }
export interface FullMarker extends Omit<Marker, 'sources'> { sources: MarkerSource[]; stillUrl: string; pageId: string; /** words: marked on words. block: on a line of its own. */ kind: string; /** The line it is marked on, or its own line. */ line: number; words: string | null; scene: unknown; }
export interface Page { id: string; title: string; visible: boolean; hasAudio: boolean; /** Published, and edited since. */ changed: boolean; markers: Marker[]; }
export interface Folder { id: string; parentId: string | null; title: string; visible: boolean; pages: Page[]; }
export interface Cue { field: number; stage: number; zoom?: number | null; dim?: number | null; energy?: number | null; tremor?: number | null; /** The animation that is on, by id. Worked out from the marks in the text, never stored. */ picture?: string | null; }
export interface Source { title: string; url: string; }
export interface Reply { reply: string; sources: Source[]; changedMarkers: string[]; page: FullPage; /** The companion changed a picture and wants to see it move before answering. */ look: { token: string; markerId: string } | null; }
export interface Point { id: string; at: string; kind: string; published: boolean; live: boolean; }
export interface Past { id: string; at: string; timings?: null; audioUrl: string | null; lines: { text: string; cue: Cue }[]; markers: FullMarker[]; }
export interface LineTiming { start: number; end: number; words: number[] }
export interface FullPage extends Omit<Page, 'markers'> { publishable: boolean; /** none, off, working, ready, stale or failed. */ timing: string; timingProblem: string | null; timings: (LineTiming | null)[] | null; folderId: string | null; audioUrl: string | null; lines: { text: string; cue: Cue }[]; markers: FullMarker[]; history: Point[]; }
export interface Import { id: string; folderId: string | null; filename: string; total: number; done: number; added: number; state: string; error: string | null; }

const API = '/graphql';
const CELL = 'id title visible hasAudio changed markers { id sources { url } }';
const FOLDERS = `folders { id parentId title visible pages { ${CELL} } } loose { ${CELL} }`;
/** The id the Studio gives the place that holds pages outside any folder. */
export const LOOSE = '';
const inFolder = (id: string) => (id === LOOSE ? null : id);
const IMPORT = 'id folderId filename total done added state error';
const MARK = 'id pageId kind line words stillUrl scene sources { id url origin use }';
const LINES = 'lines { text cue { field stage zoom dim energy tremor } }';
const FULL = `id title visible hasAudio changed publishable timing timingProblem timings { start end words } audioUrl folderId markers { ${MARK} } ${LINES} history { id at kind published live }`;

const REPLY = `reply sources { title url } changedMarkers look { token markerId } page { ${FULL} }`;

const ask = <T>(query: string, variables?: Record<string, unknown>) => gql<T>(API, query, variables);

/** Sends a file along with a request, in the form GraphQL servers expect. */
async function upload<T = unknown>(query: string, variables: Record<string, unknown>, file: File): Promise<T> {
  const form = new FormData();
  form.append('operations', JSON.stringify({ query, variables: { ...variables, file: null } }));
  form.append('map', JSON.stringify({ 0: ['variables.file'] }));
  form.append('0', file);
  const res = await fetch(API, { method: 'POST', body: form });
  const body = await res.json();
  if (body.errors?.length) throw new Error(body.errors[0].message);
  return body.data as T;
}

export const api = {
  load: () => ask<{ folders: Folder[]; loose: Page[]; imports: Import[]; homePage: { id: string } | null }>(`{ ${FOLDERS} imports { ${IMPORT} } homePage { id } }`),
  page: (id: string) => ask<{ page: FullPage | null }>(`query($id: ID!) { page(id: $id) { ${FULL} } }`, { id }),
  /** Saves the page's lines. Marks are in the text: the server makes or sets aside animations to match. */
  savePageText: (id: string, lines: string[]) => ask<{ savePageText: FullPage }>(`mutation($id: ID!, $lines: [String!]!) { savePageText(id: $id, lines: $lines) { ${FULL} } }`, { id, lines }),
  createFolder: (title: string, parentId: string | null = null) => ask<{ createFolder: { id: string } }>('mutation($title: String!, $parentId: ID) { createFolder(title: $title, parentId: $parentId) { id } }', { title, parentId }),
  renameFolder: (id: string, title: string) => ask('mutation($id: ID!, $title: String!) { renameFolder(id: $id, title: $title) { id } }', { id, title }),
  setFolderVisible: (id: string, visible: boolean) => ask('mutation($id: ID!, $visible: Boolean!) { setFolderVisible(id: $id, visible: $visible) { id } }', { id, visible }),
  deleteFolder: (id: string) => ask('mutation($id: ID!) { deleteFolder(id: $id) }', { id }),
  orderFolders: (ids: string[], parentId: string | null = null) => ask('mutation($ids: [ID!]!, $parentId: ID) { orderFolders(ids: $ids, parentId: $parentId) { id } }', { ids, parentId }),
  createPage: (folderId: string, title: string) => ask<{ createPage: { id: string } }>('mutation($folderId: ID, $title: String!) { createPage(folderId: $folderId, title: $title) { id } }', { folderId: inFolder(folderId), title }),
  renamePage: (id: string, title: string) => ask('mutation($id: ID!, $title: String!) { renamePage(id: $id, title: $title) { id } }', { id, title }),
  setPageVisible: (id: string, visible: boolean) => ask('mutation($id: ID!, $visible: Boolean!) { setPageVisible(id: $id, visible: $visible) { id } }', { id, visible }),
  publishPage: (id: string) => ask('mutation($id: ID!) { publishPage(id: $id) { id } }', { id }),
  unpublishPage: (id: string) => ask('mutation($id: ID!) { unpublishPage(id: $id) { id } }', { id }),
  discardChanges: (id: string) => ask('mutation($id: ID!) { discardChanges(id: $id) { id } }', { id }),
  deletePage: (id: string) => ask('mutation($id: ID!) { deletePage(id: $id) }', { id }),
  orderPages: (folderId: string, ids: string[]) => ask('mutation($folderId: ID, $ids: [ID!]!) { orderPages(folderId: $folderId, ids: $ids) }', { folderId: inFolder(folderId), ids }),

  past: (pageId: string, pointId: string) => ask<{ past: Past | null }>(`query($pageId: ID!, $pointId: ID!) { past(pageId: $pageId, pointId: $pointId) { id at audioUrl ${LINES} markers { ${MARK} } } }`, { pageId, pointId }),
  restorePoint: (pageId: string, pointId: string) => ask<{ restorePoint: FullPage }>(`mutation($pageId: ID!, $pointId: ID!) { restorePoint(pageId: $pageId, pointId: $pointId) { ${FULL} } }`, { pageId, pointId }),
  aiReady: () => ask<{ aiReady: boolean }>('{ aiReady }'),
  converse: (pageId: string, message: string, selection: string | null, line: number | null, markerId: string | null, images: string[] = [], frames: { label: string; image: string }[] = []) => ask<{ converse: Reply }>(`mutation($pageId: ID!, $message: String!, $selection: String, $line: Int, $markerId: ID, $images: [ID!], $frames: [FrameInput!]) { converse(pageId: $pageId, message: $message, selection: $selection, line: $line, markerId: $markerId, images: $images, frames: $frames, canLook: true) { ${REPLY} } }`, { pageId, message, selection, line, markerId, images, frames }),
  /** Shows the companion a picture in motion after its change. */
  look: (token: string, frames: { label: string; image: string }[], problems: string[] = []) => ask<{ look: Reply }>(`mutation($token: ID!, $frames: [FrameInput!]!, $problems: [String!]) { look(token: $token, frames: $frames, problems: $problems) { ${REPLY} } }`, { token, frames, problems }),
  /** Puts an image into the page after a line (0 is before the first line under the title). It becomes a marker of its own, traced into particles. */
  addImage: (pageId: string, line: number, file: File) => upload<{ addImage: { id: string } }>('mutation($pageId: ID!, $line: Int!, $file: File!) { addImage(pageId: $pageId, line: $line, file: $file) { id } }', { pageId, line }, file),
  /** Keeps an image with a marker, for the companion to look at. */
  addSource: (markerId: string, file: File) => upload<{ addSource: { sources: MarkerSource[] } }>('mutation($markerId: ID!, $file: File!) { addSource(markerId: $markerId, file: $file) { sources { id url origin use } } }', { markerId }, file),
  /** A kept conversation: the page's own, or one of its markers'. */
  thread: (pageId: string, markerId: string | null) => ask<{ thread: { who: string; text: string; sources: Source[]; images: string[] }[] }>(`query($pageId: ID!, $markerId: ID) { thread(pageId: $pageId, markerId: $markerId) { who text images sources { title url } } }`, { pageId, markerId }),
  settings: () => ask<{ settings: { instructions: string } }>('{ settings { instructions } }'),
  saveSettings: (instructions: string) => ask('mutation($instructions: String!) { saveSettings(instructions: $instructions) { instructions } }', { instructions }),
  removeRecording: (pageId: string) => ask('mutation($pageId: ID!) { removeRecording(pageId: $pageId) { id } }', { pageId }),
  importPdf: (folderId: string, file: File) => upload('mutation($folderId: ID, $file: File!) { importPdf(folderId: $folderId, file: $file) { id } }', { folderId: inFolder(folderId) }, file),
  setRecording: (pageId: string, file: File) => upload('mutation($pageId: ID!, $file: File!) { setRecording(pageId: $pageId, file: $file) { id } }', { pageId }, file),
};
