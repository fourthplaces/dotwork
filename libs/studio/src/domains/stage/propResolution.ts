// Pure, target-agnostic Selection Provenance, EditRoute deduplication, Ancestor-Root pruning,
// and Multi-Select `Uniform | Mixed` Monoid for Dotwork Studio.
//
// Zero DOM, zero CSS, zero HTML assumptions — works identically across HTML/CSS, SwiftUI,
// Kotlin Compose, Brushwork, Lottie, and custom Web/GPU engines.

import type { ComputedNodeState, PcEvaluatedValue, PcInspectedNode } from '@dotwork/stage-protocol';

export type EditRoute =
  | { kind: 'direct'; sourceFile: string; elementId: string }
  | { kind: 'override'; sourceFile: string; instanceId: string; path: readonly string[] }
  | { kind: 'slotFallback'; sourceFile: string; instanceId: string; slotName: string }
  | { kind: 'readOnly'; reason: 'imported' | 'slot' | 'fallback' | 'runtime' };

export type PropSource =
  | { kind: 'local'; variant?: string; token?: string }
  | { kind: 'override'; instanceVirtId: string; token?: string }
  | { kind: 'mixin'; mixinName: string; token?: string }
  | { kind: 'inherited'; fromLabel?: string }
  | { kind: 'animated'; timelineId: string; timelineLabel: string; atSeconds: number; beatVariant?: string }
  | { kind: 'computed' };

export type ResolvedProp<T = string> = {
  /** Live rendered value reported by the active StageHost in its native schema units. */
  computedValue: T | null;
  /** Exact authored source expression (e.g. `50%`, `var(midnight.hot3)`), or `null` if unauthored. */
  authoredValue: T | null;
  /** Effective display token reference when bound to a design token. */
  tokenRef?: string;
  /** True provenance of the effective value. */
  source: PropSource;
  /** Legal editability for this node. */
  editable: boolean;
};

export type AuthoredCoverage = 'all' | 'some' | 'none';

export type AggregatedProp<T = string> =
  | {
      state: 'uniform';
      prop: ResolvedProp<T>;
      authoredState: AuthoredCoverage;
      editableCount: number;
      totalCount: number;
    }
  | {
      state: 'mixed';
      /** Distinct visual display samples (capped at 4 for tooltips). */
      samples: readonly T[];
      authoredState: AuthoredCoverage;
      editableCount: number;
      totalCount: number;
    };

/** Canonical deduplication key for an `EditRoute` so batch edits never double-mutate one AST node. */
export function editRouteKey(route: EditRoute): string | null {
  switch (route.kind) {
    case 'direct':
      return `direct:${route.sourceFile}:${route.elementId}`;
    case 'override':
      return `override:${route.sourceFile}:${route.instanceId}:${route.path.join('.')}`;
    case 'slotFallback':
      return `slotFallback:${route.sourceFile}:${route.instanceId}:${route.slotName}`;
    case 'readOnly':
      return null;
  }
}

/** Resolve the legal AST `EditRoute` for a single inspected Paperclip node. */
export function resolveEditRoute(node: PcInspectedNode | null | undefined): EditRoute {
  if (!node) return { kind: 'readOnly', reason: 'runtime' };
  if (node.slotInfo && node.isFallbackPreview) {
    return {
      kind: 'slotFallback',
      sourceFile: node.sourceFile,
      instanceId: node.slotInfo.ownerInstanceSourceId,
      slotName: node.slotInfo.slotName,
    };
  }
  if (node.kind === 'slot' || node.kind === 'insert') {
    return { kind: 'readOnly', reason: 'slot' };
  }
  if (node.isReadOnly) {
    if (node.ownerInstanceSourceId && !node.isFallbackPreview && node.name) {
      return {
        kind: 'override',
        sourceFile: node.sourceFile,
        instanceId: node.ownerInstanceSourceId,
        path: [node.name],
      };
    }
    return {
      kind: 'readOnly',
      reason: node.isFallbackPreview ? 'fallback' : 'imported',
    };
  }
  if (!node.sourceId) return { kind: 'readOnly', reason: 'runtime' };
  return {
    kind: 'direct',
    sourceFile: node.sourceFile,
    elementId: node.sourceId,
  };
}

/** Deduplicate writable `EditRoute`s so repeated virtual instances mapping to one AST node edit once. */
export function dedupeWritableEditRoutes<T extends { editRoute: EditRoute }>(
  targets: readonly T[],
): T[] {
  const seen = new Set<string>();
  const out: T[] = [];
  for (const target of targets) {
    const key = editRouteKey(target.editRoute);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(target);
  }
  return out;
}

/**
 * Prune any selected ID whose ancestor is also in `selectedIds` (Invariant 6: No Double-Transform).
 * `getParentId` returns the immediate parent ID in the active scope tree, or `null` at root.
 */
export function pruneNestedTransformRoots(
  selectedIds: readonly string[],
  getParentId: (id: string) => string | null | undefined,
): string[] {
  const selectedSet = new Set(selectedIds);
  const out: string[] = [];
  for (const id of selectedIds) {
    let cur = getParentId(id);
    let coveredByAncestor = false;
    let guard = 0;
    while (cur && guard < 64) {
      if (selectedSet.has(cur)) {
        coveredByAncestor = true;
        break;
      }
      cur = getParentId(cur);
      guard += 1;
    }
    if (!coveredByAncestor) out.push(id);
  }
  return out;
}

function formatScalarValue(v: unknown): string | null {
  if (v === null || v === undefined) return null;
  if (typeof v === 'string') return v.trim() || null;
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  return null;
}

/**
 * Resolve one schema property by joining Tier 2 AST provenance (`authored`) with live StageHost
 * computed state (`computed`) — preserving units/tokens while exposing live visual truth.
 */
export function resolveNodeProp(args: {
  propKey: string;
  authored?: PcEvaluatedValue | null;
  computed?: ComputedNodeState | null;
  editable: boolean;
  animatedInfo?: { timelineId: string; timelineLabel: string; atSeconds: number; beatVariant?: string } | null;
}): ResolvedProp<string> {
  const { propKey, authored, computed, editable, animatedInfo } = args;
  const computedRaw =
    computed && computed.kind !== 'slot' && computed.properties
      ? computed.properties[propKey]
      : undefined;
  const computedValue = formatScalarValue(computedRaw);

  if (authored) {
    const authoredValue = authored.tokenRef ?? formatScalarValue(authored.value);
    const token = authored.tokenRef;
    let source: PropSource;
    if (animatedInfo) {
      source = { kind: 'animated', ...animatedInfo };
    } else if (authored.origin.kind === 'override') {
      source = { kind: 'override', instanceVirtId: authored.origin.overrideId, token };
    } else if (authored.origin.kind === 'variantStyle') {
      source = {
        kind: 'local',
        variant: authored.origin.combo.join(' + ') || 'active',
        token,
      };
    } else if (authored.origin.kind === 'mixin') {
      source = { kind: 'mixin', mixinName: authored.origin.mixinPath, token };
    } else if (authored.origin.kind === 'inheritedComponentStyle') {
      source = { kind: 'inherited', fromLabel: authored.origin.component };
    } else if (authored.origin.kind === 'baseStyle') {
      source = { kind: 'local', token };
    } else {
      source = { kind: 'computed' };
    }
    return {
      computedValue,
      authoredValue,
      tokenRef: token,
      source,
      editable,
    };
  }

  return {
    computedValue,
    authoredValue: null,
    source: animatedInfo ? { kind: 'animated', ...animatedInfo } : { kind: 'computed' },
    editable,
  };
}

function normalizeVisualIdentity(prop: ResolvedProp<string>): string | null {
  if (prop.tokenRef) return `token:${prop.tokenRef}`;
  const effective = prop.authoredValue ?? prop.computedValue;
  return effective !== null ? effective.trim().toLowerCase() : null;
}

/**
 * Pure commutative multi-select monoid reducing `N` per-node `ResolvedProp`s into `Uniform | Mixed`.
 * Single-select (`N = 1`) passes through the exact same path, always yielding `state: 'uniform'`.
 */
export function aggregateProps(props: readonly ResolvedProp<string>[]): AggregatedProp<string> | null {
  if (props.length === 0) return null;
  const totalCount = props.length;
  const editableCount = props.filter((p) => p.editable).length;
  const authoredCount = props.filter((p) => p.authoredValue !== null).length;
  const authoredState: AuthoredCoverage =
    authoredCount === 0 ? 'none' : authoredCount === totalCount ? 'all' : 'some';

  const first = props[0]!;
  const firstKey = normalizeVisualIdentity(first);
  let allMatch = true;
  const sampleSet = new Set<string>();
  const samples: string[] = [];

  for (const p of props) {
    const key = normalizeVisualIdentity(p);
    if (key !== firstKey) allMatch = false;
    const display = p.authoredValue ?? p.computedValue;
    if (display !== null && !sampleSet.has(display) && samples.length < 4) {
      sampleSet.add(display);
      samples.push(display);
    }
  }

  if (allMatch) {
    const representative = props.find((p) => p.authoredValue !== null) ?? first;
    return {
      state: 'uniform',
      prop: representative,
      authoredState,
      editableCount,
      totalCount,
    };
  }

  return {
    state: 'mixed',
    samples,
    authoredState,
    editableCount,
    totalCount,
  };
}
