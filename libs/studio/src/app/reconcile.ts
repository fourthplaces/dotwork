// Pure, library-agnostic bottom-up structural sharing.
//
// Diffs incoming host/server snapshots (`next`) against the plain immutable previous
// state (`prev`) with zero private Immer internals and zero child Immer Proxy overhead:
// - Structurally identical subtrees return the exact `prev` reference (`Object.is`) with
//   zero allocations and zero draft writes.
// - Sparse edits construct a minimal spine sharing exact `===` references for every
//   untouched branch, keeping WeakMap memoization (`memo.ts`) and `React.memo` O(1).

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (!value || typeof value !== 'object') return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

/**
 * Pure bottom-up structural sharing over plain immutable values (`prev` -> `next`).
 *
 * - Returns `prev` verbatim (`Object.is(res, prev) === true`) when structurally identical,
 *   performing **zero** object/array allocations.
 * - When a nested leaf changes, constructs a minimal new spine whose untouched branches
 *   keep their exact `prev` references (`===`).
 */
export function reconcileValue<T>(prev: T, next: T): T {
  if (Object.is(prev, next)) return prev;
  if (prev === null || next === null || typeof prev !== 'object' || typeof next !== 'object') {
    return next;
  }

  if (Array.isArray(prev) && Array.isArray(next)) {
    const prevLen = prev.length;
    const nextLen = next.length;
    if (prevLen === nextLen) {
      let out: unknown[] | null = null;
      for (let i = 0; i < prevLen; i += 1) {
        const reconciled = reconcileValue(prev[i], next[i]);
        if (out !== null) {
          out[i] = reconciled;
        } else if (!Object.is(reconciled, prev[i])) {
          out = prev.slice();
          out[i] = reconciled;
        }
      }
      return (out ?? prev) as unknown as T;
    }
    const out: unknown[] = new Array(nextLen);
    const minLen = Math.min(prevLen, nextLen);
    for (let i = 0; i < minLen; i += 1) {
      out[i] = reconcileValue(prev[i], next[i]);
    }
    for (let i = minLen; i < nextLen; i += 1) {
      out[i] = next[i];
    }
    return out as unknown as T;
  }

  if (isPlainObject(prev) && isPlainObject(next)) {
    const prevKeys = Object.keys(prev);
    const nextKeys = Object.keys(next);
    let changed = prevKeys.length !== nextKeys.length;

    if (!changed) {
      for (let i = 0; i < nextKeys.length; i += 1) {
        const key = nextKeys[i]!;
        if (!Object.prototype.hasOwnProperty.call(prev, key)) {
          changed = true;
          break;
        }
      }
    }

    let out: Record<string, unknown> | null = changed ? {} : null;
    for (let i = 0; i < nextKeys.length; i += 1) {
      const key = nextKeys[i]!;
      const nextVal = next[key];
      const reconciled = Object.prototype.hasOwnProperty.call(prev, key)
        ? reconcileValue(prev[key], nextVal)
        : nextVal;

      if (out !== null) {
        out[key] = reconciled;
      } else if (!Object.is(reconciled, prev[key])) {
        out = {};
        for (let j = 0; j < i; j += 1) {
          const prevKey = nextKeys[j]!;
          out[prevKey] = prev[prevKey];
        }
        out[key] = reconciled;
      }
    }
    return (out ?? prev) as T;
  }

  return next;
}

/**
 * Pure bottom-up structural sharing for ordered arrays of keyed entities (`id`, `path`, etc.).
 * Preserves exact `===` identity on every unchanged element even across reorderings,
 * insertions, and removals; returns `prev` verbatim when order and all elements match.
 */
export function reconcileKeyedValue<T>(
  prev: readonly T[],
  next: readonly T[],
  keyOf: (item: T) => string,
): T[] {
  const prevLen = prev.length;
  const nextLen = next.length;

  // Fast path: identical keys in identical positions
  if (prevLen === nextLen) {
    let sameOrder = true;
    for (let i = 0; i < prevLen; i += 1) {
      if (keyOf(prev[i]!) !== keyOf(next[i]!)) {
        sameOrder = false;
        break;
      }
    }
    if (sameOrder) {
      let out: T[] | null = null;
      for (let i = 0; i < prevLen; i += 1) {
        const reconciled = reconcileValue(prev[i]!, next[i]!);
        if (out !== null) {
          out[i] = reconciled;
        } else if (!Object.is(reconciled, prev[i])) {
          out = prev.slice();
          out[i] = reconciled;
        }
      }
      return (out ?? prev) as T[];
    }
  }

  const existingByKey = new Map<string, T>();
  for (let i = 0; i < prevLen; i += 1) {
    const item = prev[i]!;
    const k = keyOf(item);
    if (!existingByKey.has(k)) {
      existingByKey.set(k, item);
    }
  }

  const out: T[] = new Array(nextLen);
  for (let i = 0; i < nextLen; i += 1) {
    const nextItem = next[i]!;
    const k = keyOf(nextItem);
    const existing = existingByKey.get(k);
    if (existing !== undefined) {
      existingByKey.delete(k);
      out[i] = reconcileValue(existing, nextItem);
    } else {
      out[i] = nextItem;
    }
  }
  return out;
}

/**
 * Reconcile `next` against `prevSlice[key]` (plain immutable state) and assign onto
 * `draftSlice[key]` only when structurally different — zero Immer child Proxy traversal
 * and zero draft writes on no-op syncs.
 */
export function assignReconciled<Obj extends Record<string, unknown>, K extends keyof Obj>(
  draftSlice: Obj,
  prevSlice: Obj,
  key: K,
  next: Obj[K],
): void {
  const prevVal = prevSlice[key];
  const reconciled = reconcileValue(prevVal, next);
  if (!Object.is(reconciled, prevVal)) {
    draftSlice[key] = reconciled;
  }
}

/**
 * Keyed-array counterpart to `assignReconciled`: reconciles `next` against `prevSlice[key]`
 * by stable `keyOf` and assigns onto `draftSlice[key]` only when order or any item changed.
 */
export function assignReconciledKeyed<
  Obj extends Record<string, unknown>,
  K extends keyof Obj,
  Item,
>(
  draftSlice: Obj,
  prevSlice: Obj,
  key: K,
  next: readonly Item[],
  keyOf: (item: Item) => string,
): void {
  const prevArr = prevSlice[key] as readonly Item[];
  const reconciled = reconcileKeyedValue(prevArr, next, keyOf);
  if (!Object.is(reconciled, prevArr)) {
    draftSlice[key] = reconciled as Obj[K];
  }
}
