/**
 * Reactive A2UI v1.0 surface & RFC 6901 JSON Pointer data store + plain-text fallback.
 */

import {
  type A2uiComponentNode,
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
  component: string;
  props: Record<string, unknown>;
  children: ResolvedA2uiNode[];
  fallbackText?: string;
}

function decodePointerSegment(seg: string): string {
  return seg.replace(/~1/g, '/').replace(/~0/g, '~');
}

export function splitJsonPointer(pointer: string): string[] {
  const trimmed = pointer.trim();
  if (trimmed === '' || trimmed === '/') return [];
  const normalized = trimmed.startsWith('/') ? trimmed.slice(1) : trimmed;
  return normalized.split('/').map(decodePointerSegment);
}

function isForbiddenPointerKey(seg: string): boolean {
  return seg === '__proto__' || seg === 'constructor' || seg === 'prototype';
}

/** Reads a value from `root` using an RFC 6901 JSON Pointer (e.g. `"/stories/0/title"`). */
export function resolvePointer(root: unknown, pointer: string, scopeData?: unknown): unknown {
  const trimmed = pointer.trim();
  if (trimmed === '' || trimmed === '/') return scopeData ?? root;
  // Relative pointers (no leading `/`) resolve against the active template item scope first.
  const start = !trimmed.startsWith('/') && scopeData !== undefined ? scopeData : root;
  const segments = splitJsonPointer(trimmed);
  let cur: unknown = start;
  for (const seg of segments) {
    if (isForbiddenPointerKey(seg)) return undefined;
    if (cur === null || cur === undefined || typeof cur !== 'object') return undefined;
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return undefined;
      cur = cur[idx];
    } else {
      if (!Object.prototype.hasOwnProperty.call(cur, seg)) return undefined;
      cur = (cur as Record<string, unknown>)[seg];
    }
  }
  return cur;
}

/** Immutably writes `value` at RFC 6901 `pointer` inside `root` (creating intermediate objects). */
export function setPointer(
  root: Record<string, unknown>,
  pointer: string,
  value: unknown,
): Record<string, unknown> {
  const segments = splitJsonPointer(pointer);
  if (segments.length === 0) {
    return typeof value === 'object' && value !== null && !Array.isArray(value)
      ? { ...(value as Record<string, unknown>) }
      : {};
  }
  const clone: Record<string, unknown> = structuredClone(root);
  let cur: Record<string, unknown> | unknown[] = clone;
  for (let i = 0; i < segments.length - 1; i += 1) {
    const seg = segments[i]!;
    if (seg === '__proto__' || seg === 'constructor' || seg === 'prototype') {
      return clone;
    }
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      const next = cur[idx];
      if (!next || typeof next !== 'object') {
        cur[idx] = {};
      }
      cur = cur[idx] as Record<string, unknown> | unknown[];
    } else {
      const next = cur[seg];
      if (!next || typeof next !== 'object') {
        cur[seg] = {};
      }
      cur = cur[seg] as Record<string, unknown> | unknown[];
    }
  }
  const leaf = segments[segments.length - 1]!;
  if (leaf === '__proto__' || leaf === 'constructor' || leaf === 'prototype') {
    return clone;
  }
  if (Array.isArray(cur)) {
    const idx = Number(leaf);
    if (Number.isInteger(idx) && idx >= 0) cur[idx] = value;
  } else {
    cur[leaf] = value;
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
  const clone: Record<string, unknown> = structuredClone(root);
  let cur: unknown = clone;
  for (let i = 0; i < segments.length - 1; i += 1) {
    const seg = segments[i]!;
    if (isForbiddenPointerKey(seg)) return clone;
    if (!cur || typeof cur !== 'object') return clone;
    cur = Array.isArray(cur)
      ? cur[Number(seg)]
      : Object.prototype.hasOwnProperty.call(cur, seg)
        ? (cur as Record<string, unknown>)[seg]
        : undefined;
  }
  if (!cur || typeof cur !== 'object') return clone;
  const leaf = segments[segments.length - 1]!;
  if (isForbiddenPointerKey(leaf)) return clone;
  if (Array.isArray(cur)) {
    const idx = Number(leaf);
    if (Number.isInteger(idx) && idx >= 0 && idx < cur.length) cur.splice(idx, 1);
  } else {
    delete (cur as Record<string, unknown>)[leaf];
  }
  return clone;
}

/** Resolves a literal, `@path` binding, or `@call` function against `dataModel`. */
export function resolveDynamicValue(
  raw: unknown,
  dataModel: Record<string, unknown>,
  functions?: Record<string, A2uiFunctionEvaluator>,
  scopeData?: unknown,
): unknown {
  if (isPathBinding(raw)) {
    return resolvePointer(dataModel, raw.path, scopeData);
  }
  if (isCallBinding(raw)) {
    const fn = functions?.[raw.call];
    if (!fn) return undefined;
    const resolvedArgs: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw.args ?? {})) {
      resolvedArgs[k] = resolveDynamicValue(v, dataModel, functions, scopeData);
    }
    return fn(resolvedArgs, dataModel);
  }
  if (Array.isArray(raw)) {
    return raw.map((item) => resolveDynamicValue(item, dataModel, functions, scopeData));
  }
  if (raw && typeof raw === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      out[k] = resolveDynamicValue(v, dataModel, functions, scopeData);
    }
    return out;
  }
  return raw;
}

/**
 * Reactive A2UI v1.0 store shared across host apps.
 * Compatible with React `useSyncExternalStore` via `subscribe` and `getRevision`.
 */
export class A2uiStore {
  private readonly surfaces = new Map<string, A2uiSurfaceState>();
  private readonly listeners = new Set<() => void>();
  private readonly functions: Record<string, A2uiFunctionEvaluator>;
  private revision = 0;

  constructor(functions: Record<string, A2uiFunctionEvaluator> = {}) {
    this.functions = { ...functions };
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getRevision = (): number => this.revision;

  getSurface(surfaceId: string): A2uiSurfaceState | undefined {
    return this.surfaces.get(surfaceId);
  }

  listSurfaceIds(): string[] {
    return Array.from(this.surfaces.keys());
  }

  private notify(): void {
    this.revision += 1;
    for (const listener of this.listeners) {
      listener();
    }
  }

  apply(message: A2uiServerMessage): void {
    switch (message.type) {
      case 'createSurface': {
        this.surfaces.set(message.surfaceId, {
          surfaceId: message.surfaceId,
          catalogId: message.catalogId,
          rootId: message.rootId ?? 'root',
          components: new Map(),
          dataModel: message.dataModel ? structuredClone(message.dataModel) : {},
          revision: 1,
        });
        this.notify();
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
          surface.components.set(node.id, node);
        }
        surface.revision += 1;
        this.notify();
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
        surface.revision += 1;
        this.notify();
        break;
      }
      case 'deleteSurface': {
        if (this.surfaces.delete(message.surfaceId)) {
          this.notify();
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

  /** Resolves the flat adjacency list for `surfaceId` into a cycle-safe tree with bound props. */
  resolveTree(surfaceId: string): ResolvedA2uiNode | null {
    const surface = this.surfaces.get(surfaceId);
    if (!surface) return null;
    return this.resolveNode(surface, surface.rootId, new Set(), undefined, '');
  }

  private resolveNode(
    surface: A2uiSurfaceState,
    nodeId: string,
    ancestors: Set<string>,
    scopeData: unknown,
    idSuffix: string,
  ): ResolvedA2uiNode | null {
    if (ancestors.has(nodeId)) return null;
    const raw = surface.components.get(nodeId);
    if (!raw) return null;

    const nextAncestors = new Set(ancestors);
    nextAncestors.add(nodeId);

    const resolvedProps: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(raw.props ?? {})) {
      resolvedProps[k] = resolveDynamicValue(v, surface.dataModel, this.functions, scopeData);
    }

    const children: ResolvedA2uiNode[] = [];
    const childList = raw.children ?? (raw.props?.children as unknown);
    if (Array.isArray(childList)) {
      for (const cid of childList) {
        if (typeof cid === 'string') {
          const child = this.resolveNode(surface, cid, nextAncestors, scopeData, idSuffix);
          if (child) children.push(child);
        }
      }
    } else if (isChildListTemplate(childList)) {
      const listVal = resolvePointer(surface.dataModel, childList.path, scopeData);
      if (Array.isArray(listVal)) {
        for (let i = 0; i < listVal.length; i += 1) {
          const child = this.resolveNode(
            surface,
            childList.componentId,
            nextAncestors,
            listVal[i],
            `${idSuffix}[${i}]`,
          );
          if (child) children.push(child);
        }
      }
    }

    return {
      id: idSuffix ? `${raw.id}${idSuffix}` : raw.id,
      component: raw.component,
      props: resolvedProps,
      children,
      fallbackText: raw.fallbackText,
    };
  }
}

/**
 * Automatic plain-text fallback renderer for headless / non-visual surfaces or unknown components.
 */
export function renderNodePlainText(node: ResolvedA2uiNode, depth = 0): string {
  const indent = '  '.repeat(depth);
  const lines: string[] = [];
  if (node.fallbackText) {
    lines.push(`${indent}${node.fallbackText}`);
  } else {
    const summaryParts: string[] = [];
    for (const key of ['eyebrow', 'title', 'heading', 'label', 'statusText', 'summary', 'prompt']) {
      const v = node.props[key];
      if (typeof v === 'string' && v.trim().length > 0) {
        summaryParts.push(v.trim());
      }
    }
    const detail = summaryParts.length > 0 ? `: ${summaryParts.join(' — ')}` : '';
    lines.push(`${indent}[${node.component}]${detail}`);
  }
  for (const child of node.children) {
    lines.push(renderNodePlainText(child, depth + 1));
  }
  return lines.join('\n');
}

export function renderSurfacePlainText(store: A2uiStore, surfaceId: string): string {
  const tree = store.resolveTree(surfaceId);
  return tree ? renderNodePlainText(tree) : '';
}
