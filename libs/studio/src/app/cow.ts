// Zero-dependency Copy-on-Write structural-sharing `produceCow`.
// Preserves exact `===` references on every untouched plain object and array branch,
// passes opaque non-plain instances (`Uint8Array`, `Map`, `Set`, class instances) through untouched,
// and eliminates `immer` from the production bundle.

const DRAFT_STATE = Symbol('dotwork.cow.state');

interface DraftMeta {
  readonly base: Record<string | symbol, unknown> | unknown[];
  copy: Record<string | symbol, unknown> | unknown[] | null;
  readonly isArray: boolean;
  readonly children: Map<PropertyKey, DraftMeta>;
  finalized: boolean;
  proxy: unknown;
}

function isPlainRecord(v: unknown): v is Record<string, unknown> {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return false;
  const proto = Object.getPrototypeOf(v);
  return proto === Object.prototype || proto === null;
}

function isDraftable(v: unknown): v is Record<string, unknown> | unknown[] {
  return Array.isArray(v) || isPlainRecord(v);
}

function getDraftMeta(v: unknown): DraftMeta | undefined {
  if (typeof v !== 'object' || v === null) return undefined;
  return (v as Record<symbol, DraftMeta | undefined>)[DRAFT_STATE];
}

function shallowClone(base: Record<string | symbol, unknown> | unknown[], isArray: boolean) {
  if (isArray) return (base as unknown[]).slice();
  return { ...(base as Record<string, unknown>) };
}

function ensureCopy(meta: DraftMeta): Record<string | symbol, unknown> | unknown[] {
  if (!meta.copy) {
    meta.copy = shallowClone(meta.base, meta.isArray);
  }
  return meta.copy;
}

function unwrapDraft(v: unknown, seen?: Set<object>): unknown {
  const meta = getDraftMeta(v);
  if (meta) return finalizeMeta(meta);
  if (!isDraftable(v)) return v;
  const visited = seen ?? new Set<object>();
  if (visited.has(v)) return v;
  visited.add(v);
  if (Array.isArray(v)) {
    let changed = false;
    let out: unknown[] | null = null;
    for (let i = 0; i < v.length; i += 1) {
      const elem = v[i];
      const unwrapped = unwrapDraft(elem, visited);
      if (unwrapped !== elem) {
        if (!out) out = v.slice();
        out[i] = unwrapped;
        changed = true;
      }
    }
    return changed && out ? out : v;
  }
  let changed = false;
  let out: Record<string, unknown> | null = null;
  for (const k of Object.keys(v)) {
    const val = v[k];
    const unwrapped = unwrapDraft(val, visited);
    if (unwrapped !== val) {
      if (!out) out = { ...v };
      out[k] = unwrapped;
      changed = true;
    }
  }
  return changed && out ? out : v;
}

function finalizeMeta(meta: DraftMeta): unknown {
  if (meta.finalized) {
    return meta.copy ?? meta.base;
  }
  meta.finalized = true;

  let modified = meta.copy !== null;
  for (const [key, childMeta] of meta.children.entries()) {
    const childResult = finalizeMeta(childMeta);
    if (childResult !== childMeta.base) {
      const target = ensureCopy(meta);
      if (meta.isArray) {
        (target as unknown[])[key as unknown as number] = childResult;
      } else {
        (target as Record<PropertyKey, unknown>)[key] = childResult;
      }
      modified = true;
    }
  }

  if (!modified || !meta.copy) {
    return meta.base;
  }

  // Unwrap any draft proxy that was assigned directly or nested inside `copy`
  if (meta.isArray) {
    const arr = meta.copy as unknown[];
    for (let i = 0; i < arr.length; i += 1) {
      arr[i] = unwrapDraft(arr[i]);
    }
  } else {
    const rec = meta.copy as Record<string, unknown>;
    for (const k of Object.keys(rec)) {
      rec[k] = unwrapDraft(rec[k]);
    }
  }

  return meta.copy;
}

function createDraft<T>(base: T): { proxy: T; meta: DraftMeta } {
  const isArray = Array.isArray(base);
  const meta: DraftMeta = {
    base: base as Record<string | symbol, unknown> | unknown[],
    copy: null,
    isArray,
    children: new Map(),
    finalized: false,
    proxy: null,
  };

  const proxy = new Proxy(meta.base, {
    get(_target, prop, receiver) {
      if (prop === DRAFT_STATE) return meta;
      const source = meta.copy ?? meta.base;
      const existingChild = meta.children.get(prop);
      if (existingChild) return existingChild.proxy;
      const val = Reflect.get(source, prop, source);
      if (typeof val === 'function') {
        if (meta.isArray) {
          return (...args: unknown[]) =>
            (val as (...a: unknown[]) => unknown).apply(receiver, args);
        }
        return val;
      }
      if (
        isDraftable(val) &&
        !getDraftMeta(val) &&
        Object.prototype.hasOwnProperty.call(source, prop)
      ) {
        const child = createDraft(val);
        meta.children.set(prop, child.meta);
        return child.proxy;
      }
      return val;
    },
    set(_target, prop, value) {
      const source = meta.copy ?? meta.base;
      const current = Reflect.get(source, prop, source);
      const unwrapped = unwrapDraft(value);
      if (!meta.copy && Object.prototype.hasOwnProperty.call(source, prop) && Object.is(current, unwrapped)) {
        return true;
      }
      meta.children.delete(prop);
      const copy = ensureCopy(meta);
      return Reflect.set(copy, prop, unwrapped, copy);
    },
    deleteProperty(_target, prop) {
      const source = meta.copy ?? meta.base;
      if (!Object.prototype.hasOwnProperty.call(source, prop)) {
        return true;
      }
      meta.children.delete(prop);
      const copy = ensureCopy(meta);
      return Reflect.deleteProperty(copy, prop);
    },
    has(_target, prop) {
      const source = meta.copy ?? meta.base;
      return Reflect.has(source, prop);
    },
    ownKeys() {
      const source = meta.copy ?? meta.base;
      return Reflect.ownKeys(source);
    },
    getOwnPropertyDescriptor(_target, prop) {
      const source = meta.copy ?? meta.base;
      const desc = Reflect.getOwnPropertyDescriptor(source, prop);
      if (!desc) return undefined;
      return {
        ...desc,
        configurable: true,
        writable: true,
      };
    },
  });

  meta.proxy = proxy;
  return { proxy: proxy as T, meta };
}

/**
 * Pure structural-sharing Copy-on-Write producer.
 * Returns `base` by exact reference when the recipe performs no net mutations.
 */
export function produceCow<T>(base: T, recipe: (draft: T) => void): T {
  if (!isDraftable(base)) return base;
  const { proxy, meta } = createDraft(base);
  recipe(proxy);
  return finalizeMeta(meta) as T;
}
