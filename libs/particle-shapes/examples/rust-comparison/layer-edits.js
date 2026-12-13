// HOST-SIDE LAYER EDITS for a Brushwork book of one or more named scenes. Pure: no DOM, no engine, no I/O.
//
// A book is never mutated. Every edit is an op applied to a book, returning a new book that shares
// everything it did not change (paintings above all). History is the source plus a list of ops, so
// it stays small enough for localStorage however large the paintings are.
//
// Scenes: `scene.holds` is keyed by stable instance id. A hold names its shared definition with
// `hold.of` (a key of `book.entities`), otherwise its own key is the definition; `hold.as` picks a form.
// The same key held in several scenes is one actor's appearances. Edits touch the current scene only,
// unless a selection is widened on purpose to all appearances (each about its own pivot and size).
//
// Groups: holds whose `editGroup` names another hold's key in the same scene belong to that root
// hold's group. A group scales about its root's `at`, so attached parts stay registered.
//
// Ops (a missing scene is scene 0, so histories saved before scenes still restore):
//   { kind: 'place', scene, edits: [[id, fromAt, fromSize, toAt, toSize, scene?], ...] }  (from: stale check)
//   { kind: 'duplicate', scene, pairs: [[fromId, toId], ...], group: toRoot | null, by: [dx, dy] }

export class StaleEdit extends Error {}

const finite = (...values) => values.every(Number.isFinite);
const pair = (v) => Array.isArray(v) && v.length === 2 && finite(...v);
const has = (object, key) => typeof key === 'string' && object != null && Object.hasOwn(object, key);
const isObject = (v) => v != null && typeof v === 'object' && !Array.isArray(v);

const holdsOf = (book, s = 0) => book.scenes[s]?.holds ?? {};

/** The shared definition a hold paints: `hold.of`, else its own key. */
export function defOf(holds, id) {
  const of = holds[id]?.of;
  return typeof of === 'string' ? of : id;
}

/** Why this editor cannot edit `book`, or null. */
export function unsupported(book) {
  if (!isObject(book)) return 'The book is not a JSON object.';
  if (!Array.isArray(book.scenes) || !book.scenes.length) return 'This book has no scenes.';
  if (!book.scenes.every((s) => isObject(s) && isObject(s.holds) && Object.values(s.holds).every(isObject)))
    return 'A scene of this book has no readable holds.';
  if (book.scenes.length > 1) {
    const names = book.scenes.map((s) => s.name);
    if (!names.every((n) => typeof n === 'string' && n)) return 'Every scene of a multi-scene book needs a name.';
    if (new Set(names).size !== names.length) return 'Scene names must be distinct.';
  }
  if (!book.scenes.some((s) => Object.keys(s.holds).length)) return 'This book holds no layers.';
  for (const scene of book.scenes)
    for (const [id, hold] of Object.entries(scene.holds))
      if (has(hold, 'of') && !(typeof hold.of === 'string' && has(book.entities, hold.of)))
        return `${id} names a definition this book does not have.`;
  return null;
}

export const sceneNames = (book) => book.scenes.map((s, i) => (typeof s.name === 'string' && s.name) || `Scene ${i + 1}`);

/** The scene indices that hold `id`. */
export const appearances = (book, id) => book.scenes.flatMap((s, i) => (has(s.holds, id) ? [i] : []));

/** The root key of `id`'s group in scene `s`, or null when it stands alone. */
export function rootOf(book, id, s = 0) {
  const holds = holdsOf(book, s);
  const g = holds[id]?.editGroup;
  return typeof g === 'string' && Object.hasOwn(holds, g) ? g : null;
}

export function membersOf(book, root, s = 0) {
  const holds = holdsOf(book, s);
  return Object.keys(holds).filter((id) => id === root || rootOf(book, id, s) === root);
}

/** Every id held in scene `s`, front first (the engine paints depth descending, order ascending, size descending). */
export function layersOf(book, s = 0) {
  const holds = holdsOf(book, s);
  const keys = Object.keys(book.entities ?? {});
  const rank = (id) => keys.indexOf(defOf(holds, id));
  return Object.keys(holds)
    .sort((a, b) => {
      const [ha, hb] = [holds[a], holds[b]];
      const [da, db] = [ha.depth ?? 0, hb.depth ?? 0];
      if (Math.abs(da - db) > 1e-4) return da - db;
      if ((ha.order ?? 0) !== (hb.order ?? 0)) return (hb.order ?? 0) - (ha.order ?? 0);
      if (Math.abs((ha.size ?? 1) - (hb.size ?? 1)) > 1e-4) return (ha.size ?? 1) - (hb.size ?? 1);
      return rank(b) - rank(a);
    })
    .map((id) => {
      const root = rootOf(book, id, s);
      return { id, of: defOf(holds, id), depth: holds[id].depth ?? 0, group: root, root: root === id || (!root && membersOf(book, id, s).length > 1) };
    });
}

function partOf(book, id, scope, s) {
  const holds = holdsOf(book, s);
  if (!has(holds, id)) return null;
  const root = rootOf(book, id, s) ?? (membersOf(book, id, s).length > 1 ? id : null);
  if (scope === 'group' && root) return { scene: s, scope: 'group', pivot: root, ids: membersOf(book, root, s) };
  return { scene: s, scope: 'layer', pivot: id, ids: [id] };
}

/**
 * A selection in scene `s`: `scope` 'group' takes the whole group of `id`, 'layer' only `id`.
 * `all` widens it to every scene holding `id`, each part with its own pivot. Null when `id` is not held in `s`.
 */
export function selectionOf(book, id, scope = 'group', s = 0, all = false) {
  const here = partOf(book, id, scope, s);
  if (!here) return null;
  const parts = [here];
  if (all) for (const i of appearances(book, id)) if (i !== s) parts.push(partOf(book, id, here.scope, i));
  return { id, scope: here.scope, scene: s, all: parts.length > 1, pivot: here.pivot, ids: here.ids, parts };
}

const shape = (sel) => sel.parts.map((p) => `${p.scene}:${[...p.ids].sort().join(',')}`).sort().join('|');

/** The same selection in another book, or null if its identity no longer holds. */
export function resolveSelection(book, selection) {
  if (!selection) return null;
  const next = selectionOf(book, selection.id, selection.scope, selection.scene ?? 0, selection.all);
  if (!next || next.scope !== selection.scope || next.all !== Boolean(selection.all)) return null;
  return shape(next) === shape(selection) ? next : null;
}

/**
 * The selection carried to scene `s`: the same id if held there. A group is never silently widened
 * or swapped: if that scene's group has other members it narrows to the layer. { selection, narrowed }.
 */
export function carrySelection(book, selection, s) {
  if (!selection) return { selection: null, narrowed: false };
  const next = selectionOf(book, selection.id, selection.scope, s, selection.all);
  if (!next) return { selection: null, narrowed: false };
  if (selection.scope === 'group') {
    const same = next.scope === 'group' && next.ids.length === selection.ids.length && next.ids.every((id) => selection.ids.includes(id));
    if (!same) return { selection: selectionOf(book, selection.id, 'layer', s, selection.all), narrowed: true };
  }
  return { selection: next, narrowed: false };
}

const atOf = (hold) => [hold.at?.[0] ?? 0, hold.at?.[1] ?? 0];

/** Where one hold goes when its part is scaled by `scale` about `pivot` and moved by dx, dy. */
function placed(hold, pivot, { scale = 1, dx = 0, dy = 0 }) {
  const [x, y] = atOf(hold);
  return { at: [pivot[0] + (x - pivot[0]) * scale + dx, pivot[1] + (y - pivot[1]) * scale + dy], size: (hold.size ?? 1) * scale };
}

export const isIdentity = ({ scale = 1, dx = 0, dy = 0 }) => scale === 1 && dx === 0 && dy === 0;

const currentPart = (selection) => selection.parts?.find((p) => p.scene === selection.scene) ??
  { scene: selection.scene ?? 0, pivot: selection.pivot, ids: selection.ids };

/** Engine overrides previewing exactly what placeOp commits in the shown scene: [{ id, scale, alpha, dx, dy }]. */
export function previewOverrides(book, selection, draft) {
  const part = currentPart(selection);
  const holds = holdsOf(book, part.scene);
  const pivot = atOf(holds[part.pivot]);
  return part.ids.map((id) => {
    const to = placed(holds[id], pivot, draft);
    const [x, y] = atOf(holds[id]);
    return { id, scale: draft.scale ?? 1, alpha: 1, dx: to.at[0] - x, dy: to.at[1] - y };
  });
}

export function placeOp(book, selection, draft) {
  const parts = selection.parts ?? [currentPart(selection)];
  const edits = [];
  for (const part of parts) {
    const holds = holdsOf(book, part.scene);
    const pivot = atOf(holds[part.pivot]);
    for (const id of part.ids) {
      const to = placed(holds[id], pivot, draft);
      edits.push([id, atOf(holds[id]), holds[id].size ?? 1, to.at, to.size, part.scene]);
    }
  }
  return { kind: 'place', scene: selection.scene ?? 0, edits };
}

function ids(book) {
  return new Set([
    ...Object.keys(book.entities ?? {}),
    ...book.scenes.flatMap((s) => Object.keys(s.holds ?? {})),
    ...(book.backplates ?? []).map((p) => p?.id),
  ]);
}

function freshId(taken, base) {
  const stem = base.replace(/-\d+$/, '');
  for (let n = 2; ; n++) if (!taken.has(`${stem}-${n}`)) return `${stem}-${n}`;
}

/** Copies the selection in its scene only, under new ids, moved by `by`: a group stays a group. */
export function duplicateOp(book, selection, by = [0.03, 0.02]) {
  const part = currentPart(selection);
  const taken = ids(book);
  const pairs = part.ids.map((id) => {
    const to = freshId(taken, id);
    taken.add(to);
    return [id, to];
  });
  const group = selection.scope === 'group' ? pairs.find(([from]) => from === part.pivot)[1] : null;
  return { kind: 'duplicate', scene: part.scene, pairs, group, by: [...by] };
}

const same = (a, b) => Math.abs(a - b) <= 1e-9;
const sceneIndex = (v) => v === undefined || (Number.isInteger(v) && v >= 0);

function withHolds(book, changed, extra = {}) {
  const scenes = book.scenes.map((scene, i) => (changed.has(i) ? { ...scene, holds: changed.get(i) } : scene));
  return { ...book, ...extra, scenes };
}

function malformed(op) {
  if (!isObject(op) || !sceneIndex(op.scene)) return true;
  if (op.kind === 'place')
    return !Array.isArray(op.edits) || !op.edits.length || !op.edits.every((e) => Array.isArray(e) &&
      (e.length === 5 || (e.length === 6 && sceneIndex(e[5]))) &&
      typeof e[0] === 'string' && pair(e[1]) && pair(e[3]) && finite(e[2], e[4]) && e[4] > 0);
  if (op.kind === 'duplicate')
    return !Array.isArray(op.pairs) || !op.pairs.length || !pair(op.by) ||
      !(op.group === null || typeof op.group === 'string') ||
      !op.pairs.every((p) => Array.isArray(p) && p.length === 2 && p.every((id) => typeof id === 'string' && id));
  return true;
}

function sceneAt(book, s) {
  if (s >= book.scenes.length) throw new StaleEdit(`This book has no scene ${s + 1}`);
  return holdsOf(book, s);
}

/** A new book with `op` applied. Throws StaleEdit if the op does not fit this book. */
export function applyOp(book, op) {
  if (malformed(op)) throw new StaleEdit('An edit is malformed');
  if (op.kind === 'place') {
    const changed = new Map();
    for (const [id, fromAt, fromSize, toAt, toSize, s = op.scene ?? 0] of op.edits) {
      const holds = sceneAt(book, s);
      if (!has(holds, id)) throw new StaleEdit(`No layer is called ${id}`);
      const next = changed.get(s) ?? { ...holds };
      changed.set(s, next);
      const hold = next[id];
      const at = atOf(hold);
      if (!same(at[0], fromAt[0]) || !same(at[1], fromAt[1]) || !same(hold.size ?? 1, fromSize))
        throw new StaleEdit(`${id} is not where this edit expects it`);
      next[id] = { ...hold, at: [...toAt], size: toSize };
    }
    return withHolds(book, changed);
  }
  // duplicate
  const s = op.scene ?? 0;
  const holds = sceneAt(book, s);
  if (op.group && !op.pairs.some(([, to]) => to === op.group)) throw new StaleEdit('A copied group has no root');
  const taken = ids(book);
  const next = { ...holds };
  const entities = { ...book.entities };
  const copies = [];
  const shared = book.scenes.length > 1;
  for (const [from, to] of op.pairs) {
    if (!has(holds, from)) throw new StaleEdit(`No layer is called ${from}`);
    const def = defOf(holds, from);
    if (!has(book.entities, def)) throw new StaleEdit(`No definition is called ${def}`);
    if (taken.has(to)) throw new StaleEdit(`${to} already exists`);
    taken.add(to);
    const hold = structuredClone(holds[from]);
    const [x, y] = atOf(hold);
    hold.at = [x + op.by[0], y + op.by[1]];
    if (op.group) hold.editGroup = op.group;
    else delete hold.editGroup;
    if (has(hold, 'id')) hold.id = to;
    if (has(hold, 'of') || shared) {
      hold.of = def; // an alias (or any copy in a multi-scene book) keeps sharing its definition
    } else {
      const entity = structuredClone(book.entities[from]); // its forms still name the same painting
      if (has(entity, 'id')) entity.id = to;
      entities[to] = entity;
    }
    next[to] = hold;
    for (const plate of book.backplates ?? []) if (plate?.id === from) copies.push({ ...structuredClone(plate), id: to });
  }
  const copied = Object.keys(entities).length !== Object.keys(book.entities ?? {}).length;
  const extra = copied ? { entities } : {};
  if (book.backplates || copies.length) extra.backplates = [...(book.backplates ?? []), ...copies];
  return withHolds(book, new Map([[s, next]]), extra);
}

/** The source with ops applied in turn, stopping at the first that does not fit. */
export function replay(source, ops) {
  let book = source;
  for (let i = 0; i < ops.length; i++) {
    try {
      book = applyOp(book, ops[i]);
    } catch (error) {
      if (!(error instanceof StaleEdit)) throw error;
      return { book, applied: i, error: error.message };
    }
  }
  return { book, applied: ops.length, error: null };
}

/* History: { ops, cursor } — ops past the cursor are redo. */

export const emptyHistory = () => ({ ops: [], cursor: 0 });
export const commit = (h, op) => ({ ops: [...h.ops.slice(0, h.cursor), op], cursor: h.cursor + 1 });
export const undo = (h) => ({ ...h, cursor: Math.max(0, h.cursor - 1) });
export const redo = (h) => ({ ...h, cursor: Math.min(h.ops.length, h.cursor + 1) });
export const bookAt = (source, h) => replay(source, h.ops.slice(0, h.cursor));

export const storageKey = (version) => `brushwork-layers:v1:${version}`;
export const serialize = (h) => JSON.stringify({ v: 1, ops: h.ops, cursor: h.cursor });

/** A saved history checked against `source`: { history, error }. Unfit ops are dropped. */
export function restore(source, text) {
  if (!text) return { history: emptyHistory(), error: null };
  let saved;
  try {
    saved = JSON.parse(text);
  } catch {
    return { history: emptyHistory(), error: 'Saved edits were unreadable and were not applied.' };
  }
  if (saved?.v !== 1 || !Array.isArray(saved.ops)) return { history: emptyHistory(), error: 'Saved edits were in an unknown form.' };
  const { applied, error } = replay(source, saved.ops);
  const ops = saved.ops.slice(0, applied);
  const cursor = Math.min(Number.isInteger(saved.cursor) ? Math.max(0, saved.cursor) : ops.length, ops.length);
  return { history: { ops, cursor }, error: error && `Some saved edits no longer fit: ${error}.` };
}

/** How many marks scene `s` draws: each hold draws its definition's form's whole painting, so copies count. */
export function markCount(book, s = 0) {
  let total = 0;
  const holds = holdsOf(book, s);
  for (const [id, hold] of Object.entries(holds)) {
    const forms = book.entities?.[defOf(holds, id)]?.forms ?? {};
    const form = forms[hold.as ?? 'main'] ?? forms.main ?? Object.values(forms)[0];
    total += book.paintings?.[form?.painting]?.x?.length ?? 0;
  }
  return total;
}

/** Instances the engine must hold for the whole book: the two largest scenes, since any pair can turn directly. */
export function drawCapacity(book) {
  const counts = book.scenes.map((_, i) => markCount(book, i)).sort((a, b) => b - a);
  return counts[0] + (counts[1] ?? 0);
}

/* Storyboard: a scene position (fractional mid-transition) glides ~2 s per scene at a constant rate,
   never jumps. The host sends linear time only: the Rust step already smoothsteps each scene and then
   applies the wind curves, so easing here too would double-ease (the centre ran 50% faster). */

export const SECONDS_PER_SCENE = 2;

/** The normalized storyboard (0..1) the engine takes for scene position `at`, or undefined for one scene. */
export const storyboardOf = (at, count) => (count > 1 ? Math.min(1, Math.max(0, at / (count - 1))) : undefined);

/**
 * Position `elapsed` seconds into a glide from `from` to `to`: { at, done }. Linear (one scene per
 * `perScene` seconds, either direction, from any fractional start); negative time holds at `from`.
 */
export function glide(from, to, elapsed, perScene = SECONDS_PER_SCENE) {
  const span = Math.abs(to - from) * perScene;
  if (span <= 0 || elapsed >= span) return { at: to, done: true };
  const t = Math.max(0, elapsed) / span;
  const at = from + (to - from) * t; // no easing: Rust eases per scene
  // rounding can land on (or past) the destination just before the span ends: that is arrival
  if (to > from ? at >= to : at <= to) return { at: to, done: true };
  return { at, done: false };
}

/** Seconds to brake from cruise to zero on a reversal (and as long to regain cruise): ~0.3 s turn. */
export const TURN_SECONDS = 0.15;

/**
 * One frame of storyboard travel from `at` with signed velocity `v` (scenes/s) toward `to`: { at, v, done }.
 * Cruise is one scene per `perScene` s. Heading the same way keeps v (ramping back up after a turn), so an
 * ordinary change is linear; heading against v brakes through zero into reverse, never past the waypoint
 * ahead in the old direction. A fresh departure is the caller's: start it with v = ±cruise.
 */
export function travel(at, v, to, dt, perScene = SECONDS_PER_SCENE) {
  const cruise = 1 / perScene, accel = cruise / TURN_SECONDS;
  const dir = Math.sign(to - at);
  if (dir === 0) return { at: to, v: 0, done: true };
  v = Math.max(-cruise, Math.min(cruise, v)); // a longer duration slows at once
  let rest = Math.max(0, dt);
  if (v * dir < 0) { // braking: hard enough not to cross the next whole scene behind the new heading
    const gap = v > 0 ? Math.ceil(at) - at : at - Math.floor(at);
    const a = gap > 1e-9 ? Math.max(accel, (v * v) / (2 * gap)) : Infinity;
    const stop = Math.abs(v) / a;
    if (rest < stop) return { at: at + v * rest - Math.sign(v) * 0.5 * a * rest * rest, v: v - Math.sign(v) * a * rest, done: false };
    at = a === Infinity ? at : at + (v * stop) / 2;
    rest -= stop;
    v = 0;
  }
  const s = Math.abs(v), up = (cruise - s) / accel;
  const dist = rest <= up ? s * rest + 0.5 * accel * rest * rest : (cruise * cruise - s * s) / (2 * accel) + cruise * (rest - up);
  const speed = Math.min(cruise, s + accel * rest);
  const next = at + dir * dist;
  if (dir > 0 ? next >= to : next <= to) return { at: to, v: 0, done: true };
  return { at: next, v: dir * speed, done: false };
}

/**
 * A direct turn, a straight change between any two scenes: { from, to, at, v, aim, next }. `at` is progress
 * 0..1 from `from` to `to` (the engine's `stepBetween` progress), `v` signed progress/s, `aim` the end it
 * heads for (0 = from, 1 = to), `next` a scene to turn on to once that end is reached (or null).
 */
export const startTurn = (from, to, seconds) => ({ from, to, at: 0, v: 1 / seconds, aim: 1, next: null });

/**
 * A request for scene `k`, from rest on `settled` or mid-turn: { turn, fresh }. Fresh only from rest (a new
 * gust); a request along the same route runs the progress either way (`travel` brakes a reversal); any other
 * scene steers to the nearer end first, then turns straight there: never a snap, never an unrelated scene.
 */
export function steer(turn, settled, k, seconds) {
  if (!turn) return k === settled ? { turn: null, fresh: false } : { turn: startTurn(settled, k, seconds(settled, k)), fresh: true };
  if (k === turn.to) return { turn: { ...turn, aim: 1, next: null }, fresh: false };
  if (k === turn.from) return { turn: { ...turn, aim: 0, next: null }, fresh: false };
  const aim = turn.at < 0.5 ? 0 : turn.at > 0.5 ? 1 : turn.aim;
  return { turn: { ...turn, aim, next: k }, fresh: false };
}

/**
 * One frame of a turn: { turn, leg, settled }. On reaching its end a queued `next` begins a new leg from
 * there (`leg`: same gust, cruise from the end); otherwise the turn is over (null) and `settled` names the scene.
 */
export function advance(turn, dt, seconds) {
  const g = travel(turn.at, turn.v, turn.aim, dt, seconds(turn.from, turn.to));
  if (!g.done) return { turn: { ...turn, at: g.at, v: g.v }, leg: false, settled: null };
  const end = turn.aim ? turn.to : turn.from;
  if (turn.next !== null && turn.next !== end) return { turn: startTurn(end, turn.next, seconds(end, turn.next)), leg: true, settled: null };
  return { turn: null, leg: false, settled: end };
}

/** Where the leg into the requested scene departs: what a replay (or a `from` link) starts from. */
export const originOf = (turn) => (turn.next !== null ? (turn.aim ? turn.to : turn.from) : (turn.aim ? turn.from : turn.to));

/** The storyboard position of a turn, for an engine without `stepBetween` (it passes the scenes between). */
export const boardOf = (turn) => turn.from + (turn.to - turn.from) * turn.at;

/**
 * Seconds for the whole turn `from` -> `to`. Paperclip mode reads the authored duration (`authored(from, to)`,
 * the engine's `transitionDuration`) when it gives a positive number; otherwise the manual duration, once for
 * any pair, or per scene passed when the engine cannot turn directly (`direct` false: the old glide).
 */
export function turnSeconds(config, from, to, { authored = null, direct = true } = {}) {
  const a = config.mode === 'paperclip' && authored ? Number(authored(from, to)) : NaN;
  const base = Number.isFinite(a) && a > 0 ? a : config.duration;
  return direct ? base : base * Math.max(1, Math.abs(to - from));
}

/** Whether a compiled book carries Paperclip change metadata (`changes` presets or a book or scene `change`). */
export function authoredChanges(book) {
  if (isObject(book?.changes) && Object.keys(book.changes).length) return true;
  return typeof book?.change === 'string' || Boolean(book?.scenes?.some((s) => typeof s?.change === 'string'));
}

/** The opening style: an explicit `?transition` wins; else Paperclip for an authored book an engine can follow. */
export const initialMode = (asked, book, canFollow) =>
  !asked.explicit && canFollow && authoredChanges(book) ? 'paperclip' : asked.config.mode;

/** `?work=voyage&scene=0&from=2` read leniently: unknown work is the default, a bad scene is 0, a bad from null. */
export function parseLocation(search, works, fallback) {
  const q = new URLSearchParams(search);
  const work = Object.hasOwn(works, q.get('work') ?? '') ? q.get('work') : fallback;
  const n = Number(q.get('scene'));
  const f = (q.get('from') ?? '').trim() === '' ? NaN : Number(q.get('from'));
  return { work, scene: Number.isInteger(n) && n >= 0 ? n : 0, from: Number.isInteger(f) && f >= 0 ? f : null };
}

/** A `from` that names another scene of this book, else null. */
export const validFrom = (from, scene, count) => (Number.isInteger(from) && from >= 0 && from < count && from !== scene ? from : null);

/* Transitions: how one scene becomes the next. Config lives in the query, never in the book. */

const style = (id, label) => Object.freeze({ id, label });
const styles = (label, ...modes) => Object.freeze({ label, modes: Object.freeze(modes) });

/** The one list of styles: the selector is built from it and the query is checked against it. */
export const TRANSITION_GROUPS = Object.freeze([
  // the book's own Paperclip changes (style and duration per scene pair, set in the engine)
  styles('Book', style('paperclip', 'Paperclip')),
  // the historical wind modes, ported to the engine
  styles('Fluid wind',
    style('starry', 'Starry Wind'), style('vortices', 'Vortices'), style('tide', 'Tide & Mist'),
    style('trade', 'Trade Winds'), style('gather', 'Gust & Gather'), style('still', 'Still Wind')),
  styles('Other styles',
    style('wind', 'Wind'), style('swirl', 'Swirl'), style('loops', 'Loops'),
    style('dissolve', 'Dissolve'), style('original', 'Original')),
]);
export const TRANSITIONS = Object.freeze(TRANSITION_GROUPS.flatMap((g) => g.modes.map((m) => m.id)));
/** A style's display name (an unknown id is shown as itself). */
export const transitionLabel = (mode) => TRANSITION_GROUPS.flatMap((g) => g.modes).find((m) => m.id === mode)?.label ?? mode;
export const TRANSITION_DEFAULTS = Object.freeze({ mode: 'wind', duration: 4, strength: 1, fade: 0.45 });
export const TRANSITION_RANGES = Object.freeze({ duration: [1, 10], strength: [0, 2], fade: [0, 1] });

const clampTo = (value, [lo, hi], fallback) => {
  const n = typeof value === 'string' && value.trim() === '' ? NaN : Number(value ?? NaN);
  return Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : fallback;
};

/** A transition config with every field valid: unknown modes and numbers fall back, ranges clamp. */
export function normalizeTransition(c = {}) {
  const d = TRANSITION_DEFAULTS;
  const mode = typeof c.mode === 'string' && TRANSITIONS.includes(c.mode.toLowerCase()) ? c.mode.toLowerCase() : d.mode;
  return {
    mode,
    duration: clampTo(c.duration, TRANSITION_RANGES.duration, d.duration),
    strength: clampTo(c.strength, TRANSITION_RANGES.strength, d.strength),
    fade: clampTo(c.fade, TRANSITION_RANGES.fade, d.fade),
  };
}

/** `?transition=wind&duration=4&strength=1&fade=0.45&preview=1`, read leniently; `explicit` if a style was asked. */
export function parseTransition(search) {
  const q = new URLSearchParams(search);
  const config = normalizeTransition({ mode: q.get('transition') ?? undefined, duration: q.get('duration'), strength: q.get('strength'), fade: q.get('fade') });
  return { config, preview: q.get('preview') === '1', explicit: q.has('transition') };
}

/** The editor link for a place and transition; other params (such as `preview`) are kept. A null `from` is dropped. */
export function locationFor(href, { work, scene, transition, from = null }) {
  const url = new URL(href);
  const c = normalizeTransition(transition);
  url.searchParams.set('work', work);
  url.searchParams.set('scene', String(scene));
  if (Number.isInteger(from) && from >= 0 && from !== scene) url.searchParams.set('from', String(from));
  else url.searchParams.delete('from');
  url.searchParams.set('transition', c.mode);
  url.searchParams.set('duration', String(c.duration));
  url.searchParams.set('strength', String(c.strength));
  url.searchParams.set('fade', String(c.fade));
  return url.toString();
}

/** Where a replay departs: the last departure, else the scene before (scene 0 from scene 1). */
export function replayOrigin(scene, count, departure = null) {
  if (count < 2) return null;
  if (Number.isInteger(departure) && departure !== scene && departure >= 0 && departure < count) return departure;
  return scene > 0 ? scene - 1 : 1;
}

/** Elapsed glide time kept at the same progress when the per-scene duration changes. */
export const rescaleElapsed = (elapsed, from, to) => (from > 0 ? (elapsed * to) / from : elapsed);

/** A fresh u32 seed for a new gust. */
export const newSeed = (random = Math.random) => Math.floor(random() * 0x1_0000_0000) >>> 0;

/** Which transition controls mean something for a mode (Original and Dissolve take none; Paperclip follows the book). */
export const transitionControls = (mode) => {
  const shaped = mode !== 'original' && mode !== 'dissolve' && mode !== 'paperclip';
  return { duration: mode !== 'paperclip', strength: shaped, fade: shaped, seed: shaped || mode === 'paperclip' };
};

/** The exact `setTransition` arguments: a disabled control sends its neutral value, never the slider's. */
export function engineTransition(config, seed) {
  const { mode, strength, fade } = normalizeTransition(config);
  const on = transitionControls(mode);
  return [mode, on.strength ? strength : 1, on.fade ? fade : 0, on.seed ? seed >>> 0 : 0];
}

/** The link without a one-shot `preview`, so a reload does not replay unasked. */
export function withoutPreview(href) {
  const url = new URL(href);
  url.searchParams.delete('preview');
  return url.toString();
}

/* Swirl preview controls */

export const SWIRL_SPEED = { min: -0.03, max: 0.03, step: 0.0005 };
export const SWIRL_WIDTH = { min: 0.2, max: 1.5, step: 0.01 };

/**
 * A page point [x, y] (centre 0, y down) in words: 'centre', 'left', 'upper right'...
 * The dead zone is small so the Boat sky's lower-right swirl (y = 0.0225) reads as 'lower right'.
 */
export function placeName([x, y] = [0, 0], dead = 0.01) {
  const v = y < -dead ? 'upper' : y > dead ? 'lower' : '';
  const h = x < -dead ? 'left' : x > dead ? 'right' : '';
  return [v, h].filter(Boolean).join(' ') || 'centre';
}

/**
 * The swirls of scene `s` that can be previewed live, front first: one per swirl arrow (not a path)
 * with a finite numeric speed and a dab width on the OUTER arrow: `arrow.size` must be a one-item
 * array holding a positive finite multiplier (Paperclip `Arrow(size: [w])`), the only width the
 * live runtime reads. The nested `swirl.size` is the swirl's radius, never a width, so an arrow
 * without an outer size (an unsized Galaxy swirl) gets no control. Read from
 * holds -> entities[hold.of ?? id].forms[hold.as ?? 'main'].arrows; `index` is the arrow's place
 * in that full list, `width` its source width (what the slider starts at and resets to).
 */
export function swirlControls(book, s = 0) {
  const holds = holdsOf(book, s);
  return layersOf(book, s).flatMap(({ id }) => {
    const hold = holds[id];
    const form = hold.as ?? 'main';
    const arrows = book.entities?.[defOf(holds, id)]?.forms?.[form]?.arrows;
    if (!Array.isArray(arrows)) return [];
    return arrows.flatMap((arrow, index) => {
      const swirl = arrow?.swirl, size = arrow?.size;
      const sized = Array.isArray(size) && size.length === 1 && Number.isFinite(size[0]) && size[0] > 0;
      if (!isObject(swirl) || arrow.path || !sized || typeof arrow.speed !== 'number' || !Number.isFinite(arrow.speed)) return [];
      return [{ id, form, index, speed: arrow.speed, width: size[0], at: swirl.at ?? [0, 0], place: placeName(swirl.at) }];
    });
  });
}

/**
 * The key a swirl preview is kept under: [hold id, definition, form, arrow index]. Holds sharing a
 * definition are separate runtime instances, so each keeps its own preview; the same hold id in
 * several scenes is one actor and shares it.
 */
export const swirlKey = (book, s, c) => JSON.stringify([c.id, defOf(holdsOf(book, s), c.id), c.form, c.index]);
