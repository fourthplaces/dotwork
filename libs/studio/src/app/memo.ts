// Pure WeakMap-chained memoization (Paperclip-style, CSP-safe, zero memory leaks).
// Object arguments are keyed in nested WeakMaps so old Immer state branches are
// garbage-collected automatically; primitive/nullable arguments are stored in a small
// bounded Map per trie node so high-cardinality primitives can never leak memory.

const DEFAULT_MAX_PRIMITIVES = 128;

type TrieNode<R> = {
  objects?: WeakMap<object, TrieNode<R>>;
  primitives?: Map<unknown, TrieNode<R>>;
  hasResult?: boolean;
  result?: R;
};

function isWeakKey(value: unknown): value is object {
  return (typeof value === 'object' && value !== null) || typeof value === 'function';
}

function stepTrie<R>(
  node: TrieNode<R>,
  arg: unknown,
  maxPrimitives: number,
): TrieNode<R> {
  if (isWeakKey(arg)) {
    let map = node.objects;
    if (!map) {
      map = new WeakMap();
      node.objects = map;
    }
    let next = map.get(arg);
    if (!next) {
      next = {};
      map.set(arg, next);
    }
    return next;
  }

  let map = node.primitives;
  if (!map) {
    map = new Map();
    node.primitives = map;
  }
  let next = map.get(arg);
  if (next !== undefined) {
    // Refresh insertion order for lightweight LRU behavior
    if (map.size > 1) {
      map.delete(arg);
      map.set(arg, next);
    }
    return next;
  }
  if (map.size >= maxPrimitives) {
    const oldest = map.keys().next().value;
    map.delete(oldest);
  }
  next = {};
  map.set(arg, next);
  return next;
}

/**
 * Memoize a pure function by exact argument identity (`Object.is`), using WeakMap chains
 * for object/function arguments and bounded LRU Maps for primitive/nullable arguments.
 *
 * Pair with pure structural sharing (`reconcileValue` / `assignReconciled`) by passing
 * only the minimal sub-slices a derivation depends on — never the root state object.
 */
export function memoize<Args extends readonly unknown[], R>(
  fn: (...args: Args) => R,
  options?: { maxPrimitives?: number },
): (...args: Args) => R {
  const maxPrimitives = Math.max(4, options?.maxPrimitives ?? DEFAULT_MAX_PRIMITIVES);
  const root: TrieNode<R> = {};

  return (...args: Args): R => {
    let node = root;
    for (let i = 0; i < args.length; i += 1) {
      node = stepTrie(node, args[i], maxPrimitives);
    }
    if (node.hasResult) {
      return node.result as R;
    }
    const result = fn(...args);
    node.result = result;
    node.hasResult = true;
    return result;
  };
}
