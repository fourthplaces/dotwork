// Session-backed Brushwork placement edits (move / resize / depth).
//
// When a Brushwork Book is compiled from a session `.pc` file, canvas and inspector placement
// edits are persisted through the canonical `brushwork.entity.transform` session command (one
// undoable Paperclip mutation per gesture) instead of the local `overridesByProject` op log.
// While a command is pending, the edit is shown as a transient preview patched over the base Book.
// The selected Book-level backplate's `size` rides the same path (`backplateId` params).

import type { BookBackplate, BookDocument, BookHold } from '@dotwork/stage-protocol';
import type { StudioSessionSnapshot } from './types.ts';

export const BRUSHWORK_TRANSFORM_COMMAND = 'brushwork.entity.transform';

/** Placement fields owned by `brushwork.entity.transform` (`at`, `size`, `depth`). */
export type HoldTransform = { at?: number[]; size?: number; depth?: number };

/**
 * What a pending transform edits: a scene hold's placement, or the `size` of a Book-level
 * backplate (`entityId` is then the backplate id; planes have no `at` / `depth`).
 */
export type TransformTarget =
  | { hold: HoldTransform; backplateSize?: never }
  | { backplateSize: number; hold?: never };

/** Transient, never-persisted preview of a routed transform for one hold (or backplate). */
export type PendingHoldTransform = {
  projectId: string;
  sceneIndex: number;
  entityId: string;
  seq: number;
} & TransformTarget;

export type BrushworkTransformParams =
  | {
      path: string;
      scene?: string;
      holdId: string;
      at?: number[];
      size?: number;
      depth?: number;
      backplateId?: never;
    }
  | {
      path: string;
      backplateId: string;
      size: number;
      scene?: never;
      holdId?: never;
      at?: never;
      depth?: never;
    };

export function holdTransformKey(sceneIndex: number, entityId: string): string {
  return `${sceneIndex}|${entityId}`;
}

const isFiniteNumber = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const isPositive = (v: unknown): v is number => isFiniteNumber(v) && v > 0;

/** Same rounding as the server (`sessions/brushwork_transforms.rs`), so previews match the source. */
const round6 = (x: number) => Math.round(x * 1e6) / 1e6;

/** A routed backplate `size` value (positive, finite), or `null`. */
export function asBackplateSize(value: unknown): number | null {
  return isPositive(value) ? round6(value) : null;
}

/** The single visible Book backplate with this id, or `null` when absent, hidden, or ambiguous. */
export function findUniqueVisibleBackplate(
  book: BookDocument | null | undefined,
  id: string,
): BookBackplate | null {
  const matches = (Array.isArray(book?.backplates) ? book.backplates : []).filter((bp) => bp?.id === id);
  return matches.length === 1 && matches[0]!.visible !== false ? matches[0]! : null;
}

/**
 * Explicit edit-group siblings of backplate `id`: `layeredManifest.layers` whose `editGroup` is
 * `id`, only when `id` names itself as the group root. Never guessed (mirrors the server).
 */
export function backplateGroupSiblings(book: BookDocument, id: string): string[] {
  const layers = (book.layeredManifest as { layers?: unknown } | undefined)?.layers;
  if (!Array.isArray(layers)) return [];
  const group = layers.filter(
    (l): l is { id?: unknown; editGroup?: unknown } =>
      !!l && typeof l === 'object' && (l as { editGroup?: unknown }).editGroup === id,
  );
  if (!group.some((l) => l.id === id)) return [];
  const ids = group.map((l) => l.id).filter((s): s is string => typeof s === 'string' && s !== id);
  return [...new Set(ids)].sort();
}

/**
 * Narrow an inspector-adapter hold patch to a pure placement transform. Returns `null` when the
 * patch touches anything other than `at` / `size` / `depth` (those edits keep their existing path).
 */
export function asHoldTransform(hold: Record<string, unknown>): HoldTransform | null {
  const keys = Object.keys(hold);
  if (keys.length === 0) return null;
  const out: HoldTransform = {};
  for (const key of keys) {
    const v = hold[key];
    if (key === 'at') {
      if (!Array.isArray(v) || v.length < 2 || !v.every(isFiniteNumber)) return null;
      out.at = [...v];
    } else if (key === 'size' || key === 'depth') {
      if (!isFiniteNumber(v)) return null;
      out[key] = v;
    } else {
      return null;
    }
  }
  return out;
}

/** Find a hold by its stable id inside a scene's holds (including nested `children`). */
export function findBookHold(
  holds: Record<string, BookHold> | undefined,
  id: string,
): BookHold | null {
  if (!holds) return null;
  if (Object.prototype.hasOwnProperty.call(holds, id)) return holds[id] ?? null;
  for (const h of Object.values(holds)) {
    if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
      const found = findBookHold(h.children, id);
      if (found) return found;
    }
  }
  return null;
}

/**
 * Fold a new placement patch into the pending transform. Moves only replace X/Y: any further
 * `at` components already on the hold (e.g. Z) are preserved.
 */
export function mergeHoldTransform(
  prev: HoldTransform | undefined,
  currentAt: unknown,
  patch: HoldTransform,
): HoldTransform {
  const next: HoldTransform = { ...prev };
  if (patch.at) {
    const tail = Array.isArray(currentAt) && currentAt.length > 2 ? currentAt.slice(2) : [];
    next.at = [patch.at[0]!, patch.at[1]!, ...(tail as number[])];
  }
  if (patch.size !== undefined) next.size = patch.size;
  if (patch.depth !== undefined) next.depth = patch.depth;
  return next;
}

function patchHolds(
  holds: Record<string, BookHold> | undefined,
  id: string,
  patch: HoldTransform,
): Record<string, BookHold> | null {
  if (!holds) return null;
  if (Object.prototype.hasOwnProperty.call(holds, id)) {
    return { ...holds, [id]: { ...holds[id], ...patch } as BookHold };
  }
  for (const [key, h] of Object.entries(holds)) {
    if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
      const children = patchHolds(h.children, id, patch);
      if (children) return { ...holds, [key]: { ...h, children } };
    }
  }
  return null;
}

const xy = (at: unknown): [number, number] =>
  Array.isArray(at) && isFiniteNumber(at[0]) && isFiniteNumber(at[1]) ? [at[0], at[1]] : [0, 0];

/**
 * Group preview for a top-level hold that is the explicit root of its `editGroup` (names itself):
 * members scale their `size` by the root's factor and keep their offset to the root (scaled),
 * following its move, as `hold_group_edits` writes them. Factors come from the current (possibly
 * recompiled) holds, so a preview that already landed in the Book projects as a no-op.
 */
function previewHoldGroup(
  holds: Record<string, BookHold>,
  rootId: string,
  patch: HoldTransform,
): Record<string, BookHold> {
  const root = Object.prototype.hasOwnProperty.call(holds, rootId) ? holds[rootId] : undefined;
  if (!root || root.editGroup !== rootId || (!patch.at && patch.size === undefined)) return holds;
  const rootAt = xy(root.at);
  const newAt = patch.at ? xy(patch.at) : rootAt;
  let k = 1;
  if (patch.size !== undefined) {
    const old = isFiniteNumber(root.size) ? root.size : 1;
    if (!isPositive(patch.size) || !isPositive(old)) return holds;
    k = patch.size / old;
  }
  let out: Record<string, BookHold> | null = null;
  for (const [id, member] of Object.entries(holds)) {
    if (id === rootId || member?.editGroup !== rootId) continue;
    const at = xy(member.at);
    const nextAt = [0, 1].map((i) => round6(newAt[i]! + (at[i]! - rootAt[i]!) * k));
    const next: BookHold = { ...member };
    if (nextAt[0] !== at[0] || nextAt[1] !== at[1]) {
      const tail = Array.isArray(member.at) ? (member.at as number[]).slice(2) : [];
      next.at = [...nextAt, ...tail] as BookHold['at'];
    }
    if (patch.size !== undefined) {
      next.size = round6((isFiniteNumber(member.size) ? member.size : 1) * k);
    }
    out = out ?? { ...holds };
    out[id] = next;
  }
  return out ?? holds;
}

/**
 * Resize preview for a unique backplate plus its explicit edit-group siblings, scaled by the
 * root's factor from the current sizes (as `backplate_resize` writes them).
 */
function previewBackplateResize(
  book: BookDocument,
  backplates: BookBackplate[],
  id: string,
  size: number,
): BookBackplate[] | null {
  const indexOf = (want: string) => {
    const hits = backplates.flatMap((bp, i) => (bp?.id === want ? [i] : []));
    return hits.length === 1 ? hits[0]! : -1;
  };
  const rootIndex = indexOf(id);
  if (rootIndex < 0) return null;
  const old = backplates[rootIndex]!.size;
  const next = [...backplates];
  next[rootIndex] = { ...backplates[rootIndex]!, size };
  if (isPositive(old)) {
    for (const sib of backplateGroupSiblings(book, id)) {
      const i = indexOf(sib);
      if (i < 0 || !isFiniteNumber(backplates[i]!.size)) continue;
      next[i] = { ...backplates[i]!, size: round6((backplates[i]!.size * size) / old) };
    }
  }
  return next;
}

/** Overlay pending previews onto a Book without mutating it (returns the same Book when none apply). */
export function applyHoldTransformPreviews(
  book: BookDocument,
  previews: Record<string, PendingHoldTransform>,
  projectId: string | null,
): BookDocument {
  let scenes: BookDocument['scenes'] | null = null;
  let backplates: BookBackplate[] | null = null;
  for (const entry of Object.values(previews)) {
    if (entry.projectId !== projectId) continue;
    if (!entry.hold) {
      const source: BookBackplate[] | undefined = backplates ?? book.backplates;
      if (!Array.isArray(source) || !isPositive(entry.backplateSize)) continue;
      backplates = previewBackplateResize(book, source, entry.entityId, entry.backplateSize) ?? backplates;
      continue;
    }
    const source = scenes ?? book.scenes;
    const scene = source?.[entry.sceneIndex];
    if (!scene?.holds) continue;
    const holds = patchHolds(
      previewHoldGroup(scene.holds, entry.entityId, entry.hold),
      entry.entityId,
      entry.hold,
    );
    if (!holds) continue;
    scenes = scenes ?? [...book.scenes];
    scenes[entry.sceneIndex] = { ...scene, holds };
  }
  if (!scenes && !backplates) return book;
  return { ...book, ...(scenes ? { scenes } : {}), ...(backplates ? { backplates } : {}) };
}

/**
 * Build `brushwork.entity.transform` params for a pending transform. `scene` is the Book scene
 * `name` (never an index); it is omitted when the scene is unnamed or its name is shared by
 * several scenes, so the server only resolves a hold id that is unique across the Book.
 * A backplate entry yields exactly `{ path, backplateId, size }` (no scene / hold fields).
 */
export function buildBrushworkTransformParams(
  path: string,
  book: BookDocument | null,
  entry: { sceneIndex: number; entityId: string } & TransformTarget,
): BrushworkTransformParams | null {
  if (!entry.hold) {
    const size = entry.backplateSize;
    if (!path || !isPositive(size) || !findUniqueVisibleBackplate(book, entry.entityId)) return null;
    return { path, backplateId: entry.entityId, size };
  }
  const scenes = Array.isArray(book?.scenes) ? book.scenes : [];
  const scene = scenes[entry.sceneIndex];
  if (!path || !scene || !findBookHold(scene.holds, entry.entityId)) return null;
  const name = typeof scene.name === 'string' ? scene.name.trim() : '';
  const unique = name.length > 0 && scenes.filter((s) => s?.name?.trim() === name).length === 1;
  const { at, size, depth } = entry.hold;
  if (!at && size === undefined && depth === undefined) return null;
  return {
    path,
    ...(unique ? { scene: name } : {}),
    holdId: entry.entityId,
    ...(at ? { at: [...at] } : {}),
    ...(size !== undefined ? { size } : {}),
    ...(depth !== undefined ? { depth } : {}),
  };
}

export type HoldTransformCommit = {
  key: string;
  seq: number;
  params: BrushworkTransformParams;
};

/**
 * Single-flight, per-hold coalescing committer. Mid-gesture submits only replace the latest
 * value; a final submit (gesture end / standalone edit) sends one command per hold. Edits that
 * arrive while a command is in flight are sent afterwards with their own captured path/scene.
 */
export function createHoldTransformCommitter(deps: {
  send: (params: BrushworkTransformParams) => Promise<StudioSessionSnapshot>;
  onCommitted: (commit: HoldTransformCommit, snapshot: StudioSessionSnapshot) => void | Promise<void>;
  onFailed: (commit: HoldTransformCommit, error: unknown) => void;
}) {
  const pending = new Map<string, HoldTransformCommit>();
  const ready = new Set<string>();
  let inFlight = false;
  let scheduled = false;
  let active: Promise<void> = Promise.resolve();

  const drain = async () => {
    inFlight = true;
    try {
      for (;;) {
        const key = ready.values().next().value as string | undefined;
        if (key === undefined) break;
        ready.delete(key);
        const commit = pending.get(key);
        pending.delete(key);
        if (!commit) continue;
        try {
          const snapshot = await deps.send(commit.params);
          await deps.onCommitted(commit, snapshot);
        } catch (err) {
          deps.onFailed(commit, err);
        }
      }
    } finally {
      inFlight = false;
    }
  };

  // Defer to a microtask so the X and Y updates of one plan collapse into a single command.
  // A drain already in flight picks up newly ready holds itself (single-flight).
  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    void Promise.resolve().then(() => {
      scheduled = false;
      if (!inFlight) active = drain();
    });
  };

  return {
    submit(commit: HoldTransformCommit, final: boolean) {
      pending.set(commit.key, commit);
      if (final) {
        ready.add(commit.key);
        schedule();
      }
    },
    cancel(key: string) {
      pending.delete(key);
      ready.delete(key);
    },
    flush() {
      if (pending.size === 0) return;
      for (const key of pending.keys()) ready.add(key);
      schedule();
    },
    /** Resolves once nothing is scheduled or in flight (tests / teardown). */
    async whenIdle(): Promise<void> {
      do {
        await Promise.resolve();
        await active;
      } while (scheduled || inFlight);
    },
  };
}
