/**
 * Reactive, React-free A2UI v1.0 surface & RFC 6901 JSON Pointer data store + plain-text fallback.
 *
 * Security & protocol guarantees:
 * - Zero prototype-chain lookups or `__proto__`/`constructor`/`prototype` key injection.
 * - Strict RFC 6901 array index grammar (`/^(0|[1-9][0-9]*)$/` + `"-"` append) with automatic
 *   array creation when writing indexed paths (e.g. `"/items/0/title"`).
 * - Resolves BOTH `children` (`Child` | `string[]` | `ChildList` template) AND named `Child` /
 *   `ChildList` slot props into cycle-safe subtrees with collision-free instance keys.
 * - Enforces `A2uiFunctionSpec` (`allowedCallers`, `requiresUserActivation`) and isolates
 *   throwing evaluators.
 * - Per-surface reactive subscriptions (`subscribeSurface`) prevent cross-surface re-render storms.
 */

import {
  type A2uiComponentNode,
  type A2uiFunctionSpec,
  type A2uiServerMessage,
  isCallBinding,
  isChildListTemplate,
  isPathBinding,
  parseA2uiJsonl,
} from './protocol.ts';

export type A2uiFunctionEvaluator = (
  args: Record<string, unknown>,
  dataModel: Record<string, unknown>,
) => unknown;

export interface A2uiRegisteredFunction {
  evaluate: A2uiFunctionEvaluator;
  spec?: Pick<A2uiFunctionSpec, 'allowedCallers' | 'requiresUserActivation'>;
}

export type A2uiFunctionMap = Record<string, A2uiFunctionEvaluator | A2uiRegisteredFunction>;

export interface A2uiStoreOptions {
  /** Optional catalog functions callable from `@call` dynamic bindings. */
  functions?: A2uiFunctionMap;
  /** Optional declared named slot props per component (e.g. `{ Card: ['header', 'footer'] }`). */
  slotPropsByComponent?: Record<string, string[]>;
  /** Maximum resolved nodes emitted per `resolveTree` call (defeats diamond DAG amplification). */
  maxResolvedNodes?: number;
  /** Maximum tree nesting depth per `resolveTree` call. */
  maxTreeDepth?: number;
}

export interface A2uiSurfaceState {
  surfaceId: string;
  catalogId: string;
  rootId: string;
  components: Map<string, A2uiComponentNode>;
  dataModel: Record<string, unknown>;
  revision: number;
}

export interface ResolvedA2uiNode {
  id: string;
  /** Unique deterministic React key even when an adjacency list references one ID twice. */
  instanceKey: string;
  component: string;
  props: Record<string, unknown>;
  children: ResolvedA2uiNode[];
  /** Named `Child` / `ChildList` slot subtrees resolved from component props. */
  slots: Record<string, ResolvedA2uiNode[]>;
  fallbackText?: string;
}

const CANONICAL_ARRAY_INDEX_RE = /^(?:0|[1-9][0-9]*)$/;
const MAX_ARRAY_INDEX = 10_000;
const MAX_SPARSE_GAP = 64;
const DEFAULT_MAX_RESOLVED_NODES = 10_000;
const DEFAULT_MAX_TREE_DEPTH = 64;

export function isForbiddenObjectKey(seg: string): boolean {
  return seg === '__proto__' || seg === 'constructor' || seg === 'prototype';
}

function hasOwn(obj: object, key: string): boolean {
  return !isForbiddenObjectKey(key) && Object.prototype.hasOwnProperty.call(obj, key);
}

/** Defines an own data property on a plain `{}` without invoking prototype setters or losing `Object.prototype` primitive coercion. */
function defineSafeProp(obj: Record<string, unknown>, key: string, value: unknown): void {
  if (isForbiddenObjectKey(key)) return;
  Object.defineProperty(obj, key, {
    value,
    enumerable: true,
    writable: true,
    configurable: true,
  });
}

function safeCopyObject(src: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(src)) {
    if (isForbiddenObjectKey(k)) continue;
    defineSafeProp(out, k, safeDeepSanitize(v));
  }
  return out;
}

function safeDeepSanitize(value: unknown): unknown {
  if (Array.isArray(value)) {
    const limit = Math.min(value.length, MAX_ARRAY_INDEX);
    const out: unknown[] = [];
    for (let i = 0; i < limit; i += 1) {
      out.push(safeDeepSanitize(value[i]));
    }
    return out;
  }
  if (value !== null && typeof value === 'object') {
    return safeCopyObject(value as Record<string, unknown>);
  }
  return value;
}

function decodePointerSegment(seg: string): string {
  return seg.replace(/~1/g, '/').replace(/~0/g, '~');
}

function parseArrayIndex(seg: string): number | null {
  if (!CANONICAL_ARRAY_INDEX_RE.test(seg)) return null;
  const n = Number(seg);
  return Number.isSafeInteger(n) ? n : null;
}

function isBoundedArrayWriteIndex(idx: number, currentLen: number): boolean {
  return idx >= 0 && idx < MAX_ARRAY_INDEX && idx <= currentLen + MAX_SPARSE_GAP;
}

export function splitJsonPointer(pointer: string): string[] {
  if (pointer === '' || pointer === '/') return [];
  const normalized = pointer.startsWith('/') ? pointer.slice(1) : pointer;
  return normalized.split('/').map(decodePointerSegment);
}

/**
 * Reads a value from `root` using an RFC 6901 JSON Pointer (e.g. `"/stories/0/title"`).
 * Leading `"/"` ALWAYS addresses the root `dataModel`; relative pointers (no leading `"/"`)
 * resolve against the active `ChildList` template item `scopeData`.
 */
export function resolvePointer(root: unknown, pointer: string, scopeData?: unknown): unknown {
  if (pointer === '/') return root;
  if (pointer === '') return scopeData !== undefined ? scopeData : root;
  const start = !pointer.startsWith('/') && scopeData !== undefined ? scopeData : root;
  const segments = splitJsonPointer(pointer);
  let cur: unknown = start;
  for (const seg of segments) {
    if (isForbiddenObjectKey(seg)) return undefined;
    if (cur === null || cur === undefined || typeof cur !== 'object') return undefined;
    if (Array.isArray(cur)) {
      const idx = parseArrayIndex(seg);
      if (idx === null || idx >= cur.length) return undefined;
      cur = cur[idx];
    } else {
      if (!hasOwn(cur, seg)) return undefined;
      cur = (cur as Record<string, unknown>)[seg];
    }
  }
  return cur;
}

/**
 * Immutably writes `value` at RFC 6901 `pointer` inside `root`.
 * Automatically creates `[]` when the next segment is a canonical array index (`0`, `1`, ...)
 * or `"-"` append token, and `{}` for object keys.
 */
export function setPointer(
  root: Record<string, unknown>,
  pointer: string,
  value: unknown,
): Record<string, unknown> {
  const safeVal = safeDeepSanitize(value);
  const segments = splitJsonPointer(pointer);
  if (segments.length === 0) {
    return safeVal !== null && typeof safeVal === 'object' && !Array.isArray(safeVal)
      ? (safeVal as Record<string, unknown>)
      : {};
  }
  const clone = safeCopyObject(root);
  if (segments.some(isForbiddenObjectKey)) {
    return clone;
  }
  let cur: Record<string, unknown> | unknown[] = clone;
  for (let i = 0; i < segments.length - 1; i += 1) {
    const seg = segments[i]!;
    const nextSeg = segments[i + 1]!;
    const nextIdx = nextSeg === '-' ? 0 : parseArrayIndex(nextSeg);
    const nextIsBoundedArray = nextIdx !== null && isBoundedArrayWriteIndex(nextIdx, 0);
    if (Array.isArray(cur)) {
      const idx = seg === '-' ? cur.length : parseArrayIndex(seg);
      if (idx === null || !isBoundedArrayWriteIndex(idx, cur.length)) return clone;
      const existing = cur[idx];
      if (existing === null || existing === undefined || typeof existing !== 'object') {
        cur[idx] = nextIsBoundedArray ? [] : {};
      }
      cur = cur[idx] as Record<string, unknown> | unknown[];
    } else {
      const existing = hasOwn(cur, seg) ? cur[seg] : undefined;
      if (existing === null || existing === undefined || typeof existing !== 'object') {
        defineSafeProp(cur, seg, nextIsBoundedArray ? [] : {});
      }
      cur = cur[seg] as Record<string, unknown> | unknown[];
    }
  }
  const leaf = segments[segments.length - 1]!;
  if (Array.isArray(cur)) {
    const idx = leaf === '-' ? cur.length : parseArrayIndex(leaf);
    if (idx !== null && isBoundedArrayWriteIndex(idx, cur.length)) {
      cur[idx] = safeVal;
    }
  } else {
    defineSafeProp(cur, leaf, safeVal);
  }
  return clone;
}

/** Immutably deletes the property/element at RFC 6901 `pointer`. */
export function deletePointer(
  root: Record<string, unknown>,
  pointer: string,
): Record<string, unknown> {
  const segments = splitJsonPointer(pointer);
  if (segments.length === 0) return {};
  const clone = safeCopyObject(root);
  let cur: unknown = clone;
  for (let i = 0; i < segments.length - 1; i += 1) {
    const seg = segments[i]!;
    if (isForbiddenObjectKey(seg)) return clone;
    if (cur === null || cur === undefined || typeof cur !== 'object') return clone;
    if (Array.isArray(cur)) {
      const idx = parseArrayIndex(seg);
      if (idx === null || idx >= cur.length) return clone;
      cur = cur[idx];
    } else {
      if (!hasOwn(cur, seg)) return clone;
      cur = (cur as Record<string, unknown>)[seg];
    }
  }
  if (cur === null || cur === undefined || typeof cur !== 'object') return clone;
  const leaf = segments[segments.length - 1]!;
  if (isForbiddenObjectKey(leaf)) return clone;
  if (Array.isArray(cur)) {
    const idx = parseArrayIndex(leaf);
    if (idx !== null && idx < cur.length) cur.splice(idx, 1);
  } else if (hasOwn(cur, leaf)) {
    delete (cur as Record<string, unknown>)[leaf];
  }
  return clone;
}

function normalizeFunctionsMap(
  input?: A2uiFunctionMap,
): Map<string, A2uiRegisteredFunction> {
  const out = new Map<string, A2uiRegisteredFunction>();
  if (!input) return out;
  for (const [name, entry] of Object.entries(input)) {
    if (isForbiddenObjectKey(name)) continue;
    if (typeof entry === 'function') {
      out.set(name, { evaluate: entry });
    } else if (entry && typeof entry.evaluate === 'function') {
      out.set(name, entry);
    }
  }
  return out;
}

/** Resolves a literal, `@path` binding, or model-callable `@call` function against `dataModel`. */
export function resolveDynamicValue(
  raw: unknown,
  dataModel: Record<string, unknown>,
  functions?: Map<string, A2uiRegisteredFunction> | A2uiFunctionMap,
  scopeData?: unknown,
): unknown {
  if (isPathBinding(raw)) {
    return resolvePointer(dataModel, raw.path, scopeData);
  }
  if (isCallBinding(raw)) {
    const fnMap =
      functions instanceof Map ? functions : normalizeFunctionsMap(functions);
    const entry = fnMap.get(raw.call);
    if (!entry) return undefined;
    // Enforce A2UI v1.0 `allowedCallers` (fail-closed) & `requiresUserActivation` for model-driven `@call` props.
    if (entry.spec) {
      if (entry.spec.requiresUserActivation) return undefined;
      if (!entry.spec.allowedCallers.includes('model')) {
        return undefined;
      }
    }
    const resolvedArgs: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw.args ?? {})) {
      if (isForbiddenObjectKey(k)) continue;
      defineSafeProp(resolvedArgs, k, resolveDynamicValue(v, dataModel, fnMap, scopeData));
    }
    try {
      return entry.evaluate(resolvedArgs, dataModel);
    } catch {
      return undefined;
    }
  }
  if (Array.isArray(raw)) {
    return raw.map((item) => resolveDynamicValue(item, dataModel, functions, scopeData));
  }
  if (raw !== null && typeof raw === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (isForbiddenObjectKey(k)) continue;
      defineSafeProp(out, k, resolveDynamicValue(v, dataModel, functions, scopeData));
    }
    return out;
  }
  return raw;
}

function isRegisteredFunctionEntry(value: unknown): boolean {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    typeof (value as Record<string, unknown>).evaluate === 'function'
  );
}

function isStoreOptionsObject(input: A2uiStoreOptions | A2uiFunctionMap): input is A2uiStoreOptions {
  const rec = input as Record<string, unknown>;
  const fnField = hasOwn(rec, 'functions') ? rec.functions : undefined;
  const slotField = hasOwn(rec, 'slotPropsByComponent') ? rec.slotPropsByComponent : undefined;
  const maxNodesField = hasOwn(rec, 'maxResolvedNodes') ? rec.maxResolvedNodes : undefined;
  const maxDepthField = hasOwn(rec, 'maxTreeDepth') ? rec.maxTreeDepth : undefined;
  const hasFunctionsOpt =
    fnField !== undefined && typeof fnField !== 'function' && !isRegisteredFunctionEntry(fnField);
  const hasSlotsOpt =
    slotField !== undefined &&
    typeof slotField !== 'function' &&
    !isRegisteredFunctionEntry(slotField);
  const hasLimitOpt = typeof maxNodesField === 'number' || typeof maxDepthField === 'number';
  return hasFunctionsOpt || hasSlotsOpt || hasLimitOpt;
}

/**
 * Reactive A2UI v1.0 store shared across host apps.
 * Compatible with React `useSyncExternalStore` via both global `subscribe` and
 * per-surface `subscribeSurface(surfaceId, listener)`.
 */
export class A2uiStore {
  private readonly surfaces = new Map<string, A2uiSurfaceState>();
  private readonly listeners = new Set<() => void>();
  private readonly surfaceListeners = new Map<string, Set<() => void>>();
  private readonly functions: Map<string, A2uiRegisteredFunction>;
  private readonly slotPropsByComponent: Map<string, Set<string>>;
  private readonly maxResolvedNodes: number;
  private readonly maxTreeDepth: number;
  private revision = 0;
  private surfaceRevisionSeq = 0;

  constructor(optionsOrFunctions: A2uiStoreOptions | A2uiFunctionMap = {}) {
    const opts: A2uiStoreOptions = isStoreOptionsObject(optionsOrFunctions)
      ? optionsOrFunctions
      : { functions: optionsOrFunctions as A2uiFunctionMap };
    this.functions = normalizeFunctionsMap(opts.functions);
    this.slotPropsByComponent = new Map();
    for (const [comp, slots] of Object.entries(opts.slotPropsByComponent ?? {})) {
      if (!isForbiddenObjectKey(comp)) {
        this.slotPropsByComponent.set(comp, new Set(slots));
      }
    }
    this.maxResolvedNodes = Math.max(
      1,
      Math.floor(opts.maxResolvedNodes ?? DEFAULT_MAX_RESOLVED_NODES),
    );
    this.maxTreeDepth = Math.max(1, Math.floor(opts.maxTreeDepth ?? DEFAULT_MAX_TREE_DEPTH));
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  subscribeSurface(surfaceId: string, listener: () => void): () => void {
    let set = this.surfaceListeners.get(surfaceId);
    if (!set) {
      set = new Set();
      this.surfaceListeners.set(surfaceId, set);
    }
    set.add(listener);
    return () => {
      const cur = this.surfaceListeners.get(surfaceId);
      if (!cur) return;
      cur.delete(listener);
      if (cur.size === 0) this.surfaceListeners.delete(surfaceId);
    };
  }

  getRevision = (): number => this.revision;

  getSurfaceRevision(surfaceId: string): number {
    return this.surfaces.get(surfaceId)?.revision ?? 0;
  }

  getSurface(surfaceId: string): A2uiSurfaceState | undefined {
    return this.surfaces.get(surfaceId);
  }

  listSurfaceIds(): string[] {
    return Array.from(this.surfaces.keys());
  }

  private notify(surfaceId: string): void {
    this.revision += 1;
    const scoped = this.surfaceListeners.get(surfaceId);
    if (scoped) {
      for (const listener of scoped) {
        listener();
      }
    }
    for (const listener of this.listeners) {
      listener();
    }
  }

  apply(message: A2uiServerMessage): void {
    switch (message.type) {
      case 'createSurface': {
        this.surfaceRevisionSeq += 1;
        this.surfaces.set(message.surfaceId, {
          surfaceId: message.surfaceId,
          catalogId: message.catalogId,
          rootId: message.rootId ?? 'root',
          components: new Map(),
          dataModel: message.dataModel ? safeCopyObject(message.dataModel) : {},
          revision: this.surfaceRevisionSeq,
        });
        this.notify(message.surfaceId);
        break;
      }
      case 'updateComponents': {
        const surface = this.surfaces.get(message.surfaceId);
        if (!surface) {
          throw new Error(`Cannot updateComponents on unknown surface "${message.surfaceId}".`);
        }
        if (message.rootId) {
          surface.rootId = message.rootId;
        }
        for (const node of message.components) {
          // Deep-clone stored nodes so external caller mutations cannot corrupt store state.
          surface.components.set(node.id, structuredClone(node));
        }
        this.surfaceRevisionSeq += 1;
        surface.revision = this.surfaceRevisionSeq;
        this.notify(message.surfaceId);
        break;
      }
      case 'updateDataModel': {
        const surface = this.surfaces.get(message.surfaceId);
        if (!surface) {
          throw new Error(`Cannot updateDataModel on unknown surface "${message.surfaceId}".`);
        }
        surface.dataModel = message.delete
          ? deletePointer(surface.dataModel, message.path)
          : setPointer(surface.dataModel, message.path, message.value);
        this.surfaceRevisionSeq += 1;
        surface.revision = this.surfaceRevisionSeq;
        this.notify(message.surfaceId);
        break;
      }
      case 'deleteSurface': {
        if (this.surfaces.delete(message.surfaceId)) {
          this.notify(message.surfaceId);
        }
        break;
      }
    }
  }

  applyJsonl(jsonl: string): number {
    const msgs = parseA2uiJsonl(jsonl);
    for (const msg of msgs) {
      this.apply(msg);
    }
    return msgs.length;
  }

  /** Resolves the flat adjacency list for `surfaceId` into a cycle-safe, budget-bounded tree with bound props & slots. */
  resolveTree(surfaceId: string): ResolvedA2uiNode | null {
    const surface = this.surfaces.get(surfaceId);
    if (!surface) return null;
    const budget = { remaining: this.maxResolvedNodes };
    return this.resolveNode(surface, surface.rootId, new Set(), undefined, 'root', 0, budget);
  }

  private resolveChildListValue(
    surface: A2uiSurfaceState,
    childSpec: unknown,
    ancestors: Set<string>,
    scopeData: unknown,
    pathPrefix: string,
    depth: number,
    budget: { remaining: number },
  ): ResolvedA2uiNode[] {
    const out: ResolvedA2uiNode[] = [];
    if (budget.remaining <= 0 || depth > this.maxTreeDepth) return out;
    if (typeof childSpec === 'string') {
      const child = this.resolveNode(
        surface,
        childSpec,
        ancestors,
        scopeData,
        `${pathPrefix}/${childSpec}#0`,
        depth,
        budget,
      );
      if (child) out.push(child);
    } else if (Array.isArray(childSpec)) {
      for (let i = 0; i < childSpec.length && budget.remaining > 0; i += 1) {
        const cid = childSpec[i];
        if (typeof cid === 'string') {
          const child = this.resolveNode(
            surface,
            cid,
            ancestors,
            scopeData,
            `${pathPrefix}/${cid}#${i}`,
            depth,
            budget,
          );
          if (child) out.push(child);
        }
      }
    } else if (isChildListTemplate(childSpec)) {
      const listVal = resolvePointer(surface.dataModel, childSpec.path, scopeData);
      if (Array.isArray(listVal)) {
        const limit = Math.min(listVal.length, MAX_ARRAY_INDEX);
        for (let i = 0; i < limit && budget.remaining > 0; i += 1) {
          if (!(i in listVal)) continue;
          const child = this.resolveNode(
            surface,
            childSpec.componentId,
            ancestors,
            listVal[i],
            `${pathPrefix}/${childSpec.componentId}[${i}]`,
            depth,
            budget,
          );
          if (child) out.push(child);
        }
      }
    }
    return out;
  }

  private resolveNode(
    surface: A2uiSurfaceState,
    nodeId: string,
    ancestors: Set<string>,
    scopeData: unknown,
    instanceKey: string,
    depth: number,
    budget: { remaining: number },
  ): ResolvedA2uiNode | null {
    if (budget.remaining <= 0 || depth > this.maxTreeDepth) return null;
    if (ancestors.has(nodeId)) return null;
    const raw = surface.components.get(nodeId);
    if (!raw) return null;
    budget.remaining -= 1;

    const nextAncestors = new Set(ancestors);
    nextAncestors.add(nodeId);

    const declaredSlots = this.slotPropsByComponent.get(raw.component);
    const resolvedProps: Record<string, unknown> = {};
    const slots: Record<string, ResolvedA2uiNode[]> = {};

    for (const [k, v] of Object.entries(raw.props ?? {})) {
      if (isForbiddenObjectKey(k) || k === 'children') continue;
      // Resolve named `Child` / `ChildList` slot props into `slots[k]` instead of leaving raw IDs.
      const isDeclaredSlot = declaredSlots?.has(k) ?? false;
      const isImplicitTemplateSlot = isChildListTemplate(v);
      const isImplicitRefSlot =
        isDeclaredSlot &&
        (typeof v === 'string' ||
          (Array.isArray(v) && v.every((item) => typeof item === 'string')) ||
          isChildListTemplate(v));
      if (isImplicitRefSlot || isImplicitTemplateSlot) {
        defineSafeProp(
          slots,
          k,
          this.resolveChildListValue(
            surface,
            v,
            nextAncestors,
            scopeData,
            `${instanceKey}:slot(${k})`,
            depth + 1,
            budget,
          ),
        );
        continue;
      }
      defineSafeProp(
        resolvedProps,
        k,
        resolveDynamicValue(v, surface.dataModel, this.functions, scopeData),
      );
    }

    const childSpec = raw.children ?? raw.props?.children;
    const children = this.resolveChildListValue(
      surface,
      childSpec,
      nextAncestors,
      scopeData,
      instanceKey,
      depth + 1,
      budget,
    );

    return {
      id: raw.id,
      instanceKey,
      component: raw.component,
      props: resolvedProps,
      children,
      slots,
      fallbackText: raw.fallbackText,
    };
  }
}

const GENERIC_TEXT_KEYS = [
  'title',
  'heading',
  'label',
  'text',
  'summary',
  'description',
  'message',
  'body',
] as const;

/**
 * Automatic, host-agnostic plain-text fallback renderer for headless / non-visual surfaces
 * or unregistered / disallowed components.
 */
export function renderNodePlainText(
  node: ResolvedA2uiNode,
  depth = 0,
  propSanitizer?: (component: string, raw: Record<string, unknown>) => Record<string, unknown>,
): string {
  const indent = '  '.repeat(depth);
  const lines: string[] = [];
  const visibleProps = propSanitizer ? propSanitizer(node.component, node.props) : node.props;

  if (node.fallbackText) {
    lines.push(`${indent}${node.fallbackText}`);
  } else {
    const summaryParts: string[] = [];
    for (const key of GENERIC_TEXT_KEYS) {
      const v = hasOwn(visibleProps, key) ? visibleProps[key] : undefined;
      if (typeof v === 'string' && v.trim().length > 0) {
        summaryParts.push(v.trim());
      }
    }
    // If none of the canonical keys matched, fall back to the first non-empty string prop.
    if (summaryParts.length === 0) {
      for (const v of Object.values(visibleProps)) {
        if (typeof v === 'string' && v.trim().length > 0) {
          summaryParts.push(v.trim());
          break;
        }
      }
    }
    const detail = summaryParts.length > 0 ? `: ${summaryParts.join(' — ')}` : '';
    lines.push(`${indent}[${node.component}]${detail}`);
  }
  for (const [slotName, slotNodes] of Object.entries(node.slots)) {
    for (const sNode of slotNodes) {
      lines.push(`${indent}  (${slotName})`);
      lines.push(renderNodePlainText(sNode, depth + 2, propSanitizer));
    }
  }
  for (const child of node.children) {
    lines.push(renderNodePlainText(child, depth + 1, propSanitizer));
  }
  return lines.join('\n');
}

export function renderSurfacePlainText(
  store: A2uiStore,
  surfaceId: string,
  propSanitizer?: (component: string, raw: Record<string, unknown>) => Record<string, unknown>,
): string {
  const tree = store.resolveTree(surfaceId);
  return tree ? renderNodePlainText(tree, 0, propSanitizer) : '';
}
