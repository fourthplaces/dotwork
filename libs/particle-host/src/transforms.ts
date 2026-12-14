// Pure Brushwork Book placement transform helpers (move / resize / depth) and
// single-flight coalescing committer for `brushwork.entity.transform`.
//
// Owned by `@dotwork/particle-host` so Studio never implements Brushwork-specific
// Book/hold/backplate traversal or placement math.

import type { BookBackplate, BookDocument, BookHold } from './bookTypes.ts';

export const BRUSHWORK_TRANSFORM_COMMAND = 'brushwork.entity.transform';

/** Placement, appearance & lifecycle fields owned by `brushwork.entity.transform`. */
export type HoldTransform = {
  at?: number[];
  size?: number;
  depth?: number;
  dots?: number;
  brush?: number;
  as?: string;
  palette?: string | string[];
  visible?: boolean;
  delete?: true;
};

/** Backplate fields owned by `brushwork.entity.transform` (`size`, `depth`, `visible`, `delete`). */
export type BackplateTransform = {
  size?: number;
  depth?: number;
  visible?: boolean;
  delete?: true;
};

/** Scene-list operations owned by `brushwork.entity.transform` (`add`, `rename`, `remove`). */
export type SceneOpTransform =
  | { kind: 'add'; label: string; fromSceneIndex: number }
  | { kind: 'rename'; sceneIndex: number; label: string }
  | { kind: 'remove'; sceneIndex: number };

/**
 * What a pending transform edits:
 * - a scene hold (`at`, `size`, `depth`, `dots`, `brush`, `as`, `palette`, `visible`, `delete`),
 * - a Book-level backplate (`backplateSize` shorthand or `backplate` patch),
 * - the root `Book(look: ...)` preset and/or `Book { style { ... } }` look knobs, or
 * - a Book `Scene` list mutation (`sceneOp`).
 */
export type TransformTarget =
  | {
      hold: HoldTransform;
      backplateSize?: never;
      backplate?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
      sceneOp?: never;
    }
  | {
      backplateSize: number;
      hold?: never;
      backplate?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
      sceneOp?: never;
    }
  | {
      backplate: BackplateTransform;
      hold?: never;
      backplateSize?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
      sceneOp?: never;
    }
  | {
      bookLook?: string;
      bookStyle?: Record<string, unknown>;
      resetBookStyle?: boolean;
      hold?: never;
      backplateSize?: never;
      backplate?: never;
      sceneOp?: never;
    }
  | {
      sceneOp: SceneOpTransform;
      hold?: never;
      backplateSize?: never;
      backplate?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
    };

/** Transient, never-persisted preview of a routed transform for one hold, backplate, Book style, or scene op. */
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
      dots?: number;
      brush?: number;
      as?: string;
      palette?: string | string[];
      visible?: boolean;
      delete?: true;
      backplateId?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
      sceneOp?: never;
    }
  | {
      path: string;
      backplateId: string;
      size?: number;
      depth?: number;
      visible?: boolean;
      delete?: true;
      scene?: never;
      holdId?: never;
      at?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
      sceneOp?: never;
    }
  | {
      path: string;
      bookLook?: string;
      bookStyle?: Record<string, unknown>;
      resetBookStyle?: boolean;
      scene?: never;
      holdId?: never;
      backplateId?: never;
      at?: never;
      size?: never;
      depth?: never;
      visible?: never;
      delete?: never;
      sceneOp?: never;
    }
  | {
      path: string;
      sceneOp: SceneOpTransform;
      scene?: never;
      holdId?: never;
      backplateId?: never;
      at?: never;
      size?: never;
      depth?: never;
      visible?: never;
      delete?: never;
      bookLook?: never;
      bookStyle?: never;
      resetBookStyle?: never;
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

/** The single Book backplate with this id (including hidden ones when toggling visibility back on). */
export function findUniqueBackplate(
  book: BookDocument | null | undefined,
  id: string,
): BookBackplate | null {
  const matches = (Array.isArray(book?.backplates) ? book.backplates : []).filter((bp) => bp?.id === id);
  return matches.length === 1 ? matches[0]! : null;
}

/** The single visible Book backplate with this id, or `null` when absent, hidden, or ambiguous. */
export function findUniqueVisibleBackplate(
  book: BookDocument | null | undefined,
  id: string,
): BookBackplate | null {
  const bp = findUniqueBackplate(book, id);
  return bp && bp.visible !== false ? bp : null;
}

/** Descendant backplate ids whose `parent` chain leads to `id`. */
export function backplateChildIds(book: BookDocument, id: string): string[] {
  const plates = Array.isArray(book.backplates) ? book.backplates : [];
  const parentById = new Map<string, string>();
  for (const bp of plates) {
    const p = (bp as (BookBackplate & { parent?: unknown }) | undefined)?.parent;
    if (bp?.id && typeof p === 'string' && p.length > 0) {
      parentById.set(bp.id, p);
    }
  }
  const out: string[] = [];
  for (const bp of plates) {
    if (!bp?.id || bp.id === id) continue;
    let cur = parentById.get(bp.id);
    const seen = new Set<string>([bp.id]);
    while (cur && !seen.has(cur)) {
      if (cur === id) {
        out.push(bp.id);
        break;
      }
      seen.add(cur);
      cur = parentById.get(cur);
    }
  }
  return [...new Set(out)].sort();
}

/**
 * Narrow an inspector-adapter hold patch to fields supported by `brushwork.entity.transform`
 * (`at`, `size`, `depth`, `dots`, `brush`, `as`, `palette`). Returns `null` when the patch
 * touches complex sub-structures (flows/arrows/swing/turn) that don't map to flat hold args.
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
    } else if (key === 'size' || key === 'depth' || key === 'dots' || key === 'brush') {
      if (!isFiniteNumber(v)) return null;
      out[key] = v;
    } else if (key === 'as') {
      if (typeof v !== 'string' || !v.trim()) return null;
      out.as = v.trim();
    } else if (key === 'palette') {
      if (typeof v === 'string' && v.trim()) {
        out.palette = v.trim();
      } else if (Array.isArray(v) && v.length > 0 && v.every((c) => typeof c === 'string')) {
        out.palette = [...(v as string[])];
      } else {
        return null;
      }
    } else if (
      v === null &&
      out.as !== undefined &&
      (key === 'swing' ||
        key === 'still' ||
        key === 'arrows' ||
        key === 'flows' ||
        key === 'runs' ||
        key === 'follows' ||
        key === 'curve')
    ) {
      // `entity.form` clears legacy pose overrides alongside `as`; `.pc` form switching only needs `as`.
      continue;
    } else {
      return null;
    }
  }
  return Object.keys(out).length > 0 ? out : null;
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
  if (patch.dots !== undefined) next.dots = patch.dots;
  if (patch.brush !== undefined) next.brush = patch.brush;
  if (patch.as !== undefined) next.as = patch.as;
  if (patch.palette !== undefined) next.palette = patch.palette;
  if (patch.visible !== undefined) next.visible = patch.visible;
  if (patch.delete !== undefined) next.delete = patch.delete;
  return next;
}

function patchHolds(
  holds: Record<string, BookHold> | undefined,
  id: string,
  patch: HoldTransform,
): Record<string, BookHold> | null {
  if (!holds) return null;
  if (Object.prototype.hasOwnProperty.call(holds, id)) {
    if (patch.delete) {
      const next = { ...holds };
      delete next[id];
      return next;
    }
    const nextHold: Record<string, unknown> = { ...holds[id], ...patch };
    if (patch.visible === false) {
      nextHold.alpha = 0;
    } else if (patch.visible === true) {
      delete nextHold.visible;
      if (nextHold.alpha === 0) delete nextHold.alpha;
    }
    return { ...holds, [id]: nextHold as BookHold };
  }
  for (const [key, h] of Object.entries(holds)) {
    if (h?.children && typeof h.children === 'object' && !Array.isArray(h.children)) {
      const children = patchHolds(h.children, id, patch);
      if (children) return { ...holds, [key]: { ...h, children } };
    }
  }
  return null;
}

/**
 * Resize preview for a unique backplate plus any nested child Backplates whose `parent` chain
 * reaches `id`, scaled proportionally from the current effective sizes (matching `.pc` nesting).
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
    for (const childId of backplateChildIds(book, id)) {
      const i = indexOf(childId);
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
  let nextLook: unknown = undefined;
  for (const entry of Object.values(previews)) {
    if (entry.projectId !== projectId) continue;
    if (entry.sceneOp) {
      continue;
    }
    if (entry.bookLook !== undefined || entry.bookStyle !== undefined || entry.resetBookStyle) {
      const baseLook = nextLook !== undefined ? nextLook : (book as { look?: unknown }).look;
      if (entry.resetBookStyle && !entry.bookStyle) {
        nextLook = entry.bookLook ?? baseLook;
      } else {
        const merged: Record<string, unknown> =
          !entry.resetBookStyle && baseLook && typeof baseLook === 'object' && !Array.isArray(baseLook)
            ? { ...(baseLook as Record<string, unknown>) }
            : {};
        if (entry.bookLook) {
          merged.preset = entry.bookLook;
        } else if (typeof baseLook === 'string' && !merged.preset) {
          merged.preset = baseLook;
        }
        if (entry.bookStyle) {
          for (const [k, v] of Object.entries(entry.bookStyle)) {
            if (v === null) delete merged[k];
            else merged[k] = v;
          }
        }
        nextLook = Object.keys(merged).length > 0 ? merged : entry.bookLook;
      }
      continue;
    }
    if (entry.backplate) {
      const source: BookBackplate[] | undefined = backplates ?? book.backplates;
      if (!Array.isArray(source)) continue;
      const bpPatch = entry.backplate;
      if (bpPatch.delete) {
        backplates = source.filter((bp) => bp?.id !== entry.entityId);
      } else {
        let updated: BookBackplate[] | null =
          bpPatch.size !== undefined && isPositive(bpPatch.size)
            ? previewBackplateResize(book, source, entry.entityId, bpPatch.size)
            : [...source];
        if (updated) {
          const idx = updated.findIndex((bp) => bp?.id === entry.entityId);
          if (idx >= 0) {
            updated[idx] = {
              ...updated[idx]!,
              ...(bpPatch.depth !== undefined ? { depth: bpPatch.depth } : {}),
              ...(bpPatch.visible !== undefined ? { visible: bpPatch.visible } : {}),
            };
            backplates = updated;
          }
        }
      }
      continue;
    }
    if (!entry.hold) {
      const source: BookBackplate[] | undefined = backplates ?? book.backplates;
      if (!Array.isArray(source) || !isPositive(entry.backplateSize)) continue;
      backplates = previewBackplateResize(book, source, entry.entityId, entry.backplateSize) ?? backplates;
      continue;
    }
    const source = scenes ?? book.scenes;
    const scene = source?.[entry.sceneIndex];
    if (!scene?.holds) continue;
    const holds = patchHolds(scene.holds, entry.entityId, entry.hold);
    if (!holds) continue;
    scenes = scenes ?? [...book.scenes];
    scenes[entry.sceneIndex] = { ...scene, holds };
  }
  if (!scenes && !backplates && nextLook === undefined) return book;
  return {
    ...book,
    ...(scenes ? { scenes } : {}),
    ...(backplates ? { backplates } : {}),
    ...(nextLook !== undefined ? { look: nextLook } : {}),
  };
}

/**
 * Build `brushwork.entity.transform` params for a pending transform. `scene` is the Book scene
 * `name` (never an index); it is omitted when the scene is unnamed or its name is shared by
 * several scenes, so the server only resolves a hold id that is unique across the Book.
 */
export function buildBrushworkTransformParams(
  path: string,
  book: BookDocument | null,
  entry: { sceneIndex: number; entityId: string } & TransformTarget,
): BrushworkTransformParams | null {
  if (!path) return null;
  if (entry.sceneOp) {
    return { path, sceneOp: entry.sceneOp };
  }
  if (entry.bookLook !== undefined || entry.bookStyle !== undefined || entry.resetBookStyle) {
    const cleanLook = entry.bookLook?.trim();
    const hasStyle = Boolean(entry.bookStyle && Object.keys(entry.bookStyle).length > 0);
    if (!cleanLook && !hasStyle && !entry.resetBookStyle) return null;
    return {
      path,
      ...(cleanLook ? { bookLook: cleanLook } : {}),
      ...(hasStyle ? { bookStyle: entry.bookStyle } : {}),
      ...(entry.resetBookStyle ? { resetBookStyle: true } : {}),
    };
  }
  if (entry.backplate) {
    if (!findUniqueBackplate(book, entry.entityId)) return null;
    const { size, depth, visible, delete: del } = entry.backplate;
    if (del) return { path, backplateId: entry.entityId, delete: true };
    if (size === undefined && depth === undefined && visible === undefined) return null;
    if (size !== undefined && !isPositive(size)) return null;
    return {
      path,
      backplateId: entry.entityId,
      ...(size !== undefined ? { size } : {}),
      ...(depth !== undefined ? { depth } : {}),
      ...(visible !== undefined ? { visible } : {}),
    };
  }
  if (!entry.hold) {
    const size = entry.backplateSize;
    if (!isPositive(size) || !findUniqueVisibleBackplate(book, entry.entityId)) return null;
    return { path, backplateId: entry.entityId, size };
  }
  const scenes = Array.isArray(book?.scenes) ? book.scenes : [];
  const scene = scenes[entry.sceneIndex];
  if (!scene || !findBookHold(scene.holds, entry.entityId)) return null;
  const name = typeof scene.name === 'string' ? scene.name.trim() : '';
  const unique = name.length > 0 && scenes.filter((s) => s?.name?.trim() === name).length === 1;
  const { at, size, depth, dots, brush, as: asForm, palette, visible, delete: del } = entry.hold;
  if (del) {
    return {
      path,
      ...(unique ? { scene: name } : {}),
      holdId: entry.entityId,
      delete: true,
    };
  }
  if (
    !at &&
    size === undefined &&
    depth === undefined &&
    dots === undefined &&
    brush === undefined &&
    asForm === undefined &&
    palette === undefined &&
    visible === undefined
  ) {
    return null;
  }
  return {
    path,
    ...(unique ? { scene: name } : {}),
    holdId: entry.entityId,
    ...(at ? { at: [...at] } : {}),
    ...(size !== undefined ? { size } : {}),
    ...(depth !== undefined ? { depth } : {}),
    ...(dots !== undefined ? { dots } : {}),
    ...(brush !== undefined ? { brush } : {}),
    ...(asForm !== undefined ? { as: asForm } : {}),
    ...(palette !== undefined ? { palette } : {}),
    ...(visible !== undefined ? { visible } : {}),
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
export function createHoldTransformCommitter<TSnapshot = unknown>(deps: {
  send: (params: BrushworkTransformParams) => Promise<TSnapshot>;
  onCommitted: (commit: HoldTransformCommit, snapshot: TSnapshot) => void | Promise<void>;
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
    cancelAll() {
      pending.clear();
      ready.clear();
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
