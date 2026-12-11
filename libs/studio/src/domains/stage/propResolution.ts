// Pure, target-agnostic Selection Provenance, EditRoute deduplication, Ancestor-Root pruning,
// and Multi-Select `Uniform | Mixed` Monoid for Dotwork Studio.
//
// Zero DOM, zero CSS, zero HTML assumptions — works identically across HTML/CSS, SwiftUI,
// Kotlin Compose, Brushwork, Lottie, and custom Web/GPU engines.

import type {
  ComputedFidelity,
  ComputedNodeState,
  InspectorControlProvenance,
  InspectorProvenanceInactiveSummary,
  InspectorProvenanceLayerSummary,
  InspectorSection,
  PcEvaluatedValue,
  PcInactiveAssignment,
  PcIneffectiveHint,
  PcInspectedNode,
  PcLayerOrigin,
  PcOriginCause,
  PcPropertyLayer,
  PcPropertyStack,
} from '@dotwork/stage-protocol';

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

// ── Universal PropertyStack + Live Runtime Reconciliation (Primitive 4) ──────

export type SurgicalResetTarget =
  | { kind: 'localStyle'; file: string; styleId: string; propName: string }
  | { kind: 'variantStyle'; file: string; styleId: string; combo: readonly string[]; propName: string }
  | {
      kind: 'overrideStyle';
      authorFile: string;
      authorInstanceSourceId: string;
      overrideId: string;
      originalPath: readonly string[];
      propName: string;
    };

export type ReconciledLayerOrigin =
  | PcLayerOrigin
  | {
      kind: 'runtimeAnimated';
      timelineId: string;
      timelineLabel: string;
      atSeconds: number;
      beatVariant?: string;
    }
  | {
      kind: 'runtimeHostOverride';
      fidelity: ComputedFidelity;
    };

export interface ReconciledLayer {
  value: string;
  rawExpr?: string | null;
  tokenRef?: string | null;
  tokenMode?: string | null;
  propRef?: string | null;
  origin: ReconciledLayerOrigin;
  status: 'active' | 'shadowed' | 'partiallyShadowed' | 'bridgedInherit';
  shadowedBy?: number;
  partiallyShadowedChannels?: readonly string[];
  channel?: string | null;
  layerMode: 'replace' | 'wrap';
  important: boolean;
  causedBy?: PcPropertyLayer['causedBy'];
  fidelity: ComputedFidelity | 'authored';
  resetTarget: SurgicalResetTarget | null;
}

export interface ClampedInfo {
  authored: string;
  rendered: string;
  byProp: string;
}

export interface ReconciledPropertyStack {
  propKey: string;
  /** Effective displayed value (authored intent or live visual value). */
  effectiveValue: string | null;
  /** Exact authored expression when set in `.pc`, or `null` when unauthored. */
  authoredValue: string | null;
  /** Live rendered value reported by the connected StageHost (when fresh & available). */
  renderedValue: string | null;
  /** Fidelity of the displayed truth (`'live-dom'`, `'live-simulator'`, `'baseline'`, etc.). */
  fidelity: ComputedFidelity | 'authored';
  /** Complete ordered stack lowest-precedence → highest-precedence (including runtime top layers). */
  layers: readonly ReconciledLayer[];
  /** Index of the winning layer inside `layers`, or `-1` when empty. */
  winningLayerIndex: number;
  /** Dormant assignments defined on this node or its override chain (inactive variants/modes/select). */
  inactive: readonly PcInactiveAssignment[];
  /** Sub-channel winning layer indices when shorthand ↔ longhand partially diverge. */
  partialChannels: Record<string, number>;
  /** Pure static layout no-op hint (e.g. `gap` on `display: block`). */
  ineffective: PcIneffectiveHint | null;
  /** Present when a sibling constraint (`max-width`, `min-height`, etc.) clamps the authored value. */
  clamped: ClampedInfo | null;
  /** Exact value that will take over if the top resettable layer is reset (for hover-Reset peek!). */
  resetPreviewValue: string | null;
  /** Surgical reset handle for the winning layer (if resettable). */
  resetTarget: SurgicalResetTarget | null;
  editable: boolean;
}

function buildResetTarget(propKey: string, origin: PcLayerOrigin): SurgicalResetTarget | null {
  switch (origin.kind) {
    case 'baseStyle':
      return { kind: 'localStyle', file: origin.file, styleId: origin.styleId, propName: propKey };
    case 'variantStyle':
      return {
        kind: 'variantStyle',
        file: origin.file,
        styleId: origin.styleId,
        combo: origin.combo,
        propName: propKey,
      };
    case 'override':
      return {
        kind: 'overrideStyle',
        authorFile: origin.authorFile,
        authorInstanceSourceId: origin.authorInstanceSourceId,
        overrideId: origin.overrideId,
        originalPath: origin.originalPath,
        propName: propKey,
      };
    default:
      return null;
  }
}

function parseSimplePxNumber(raw: string | null | undefined): number | null {
  if (!raw) return null;
  const m = raw.trim().match(/^(-?\d+(?:\.\d+)?)\s*(px|pt|dp|sp)?$/i);
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) ? n : null;
}

function isRelativeOrIndirectExpr(raw: string | null | undefined): boolean {
  if (!raw) return false;
  const s = raw.trim().toLowerCase();
  return (
    s.endsWith('%') ||
    s.endsWith('rem') ||
    s.endsWith('em') ||
    s.endsWith('vw') ||
    s.endsWith('vh') ||
    s.includes('calc(') ||
    s.includes('clamp(') ||
    s.includes('min(') ||
    s.includes('max(') ||
    s.includes('var(') ||
    s.includes('tint(') ||
    s.includes('mix(') ||
    s.includes('darken(') ||
    s.includes('shade(') ||
    s === 'auto' ||
    s === 'fit-content' ||
    s === 'inherit'
  );
}

function normalizeComparableValue(raw: string): string {
  const s = raw.trim().toLowerCase().replace(/\s+/g, ' ');
  // Normalize bare hex 3-digit `#fff` -> `#ffffff`
  const hex3 = s.match(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/);
  if (hex3) {
    return `#${hex3[1]}${hex3[1]}${hex3[2]}${hex3[2]}${hex3[3]}${hex3[3]}`;
  }
  // Normalize `rgb(r, g, b)` -> `#rrggbb` so static `#ff0000` matches live `rgb(255, 0, 0)`!
  const rgb = s.match(/^rgb\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\)$/);
  if (rgb) {
    const hex = (n: string) => Math.max(0, Math.min(255, Number(n))).toString(16).padStart(2, '0');
    return `#${hex(rgb[1]!)}${hex(rgb[2]!)}${hex(rgb[3]!)}`;
  }
  return s;
}

function isMeaninglessRuntimeZero(propKey: string, raw: string, tag?: string | null): boolean {
  const s = raw.trim().toLowerCase();
  const t = (tag ?? '').toLowerCase();
  if (propKey === 'background-color' || propKey === 'background') {
    const isTransparent = s === 'transparent' || s === 'rgba(0, 0, 0, 0)' || s === 'rgba(0,0,0,0)';
    return isTransparent && t !== 'button' && t !== 'input' && t !== 'select' && t !== 'textarea';
  }
  if (propKey === 'border-width' || propKey === 'border-radius') {
    return s === '0px' || s === '0';
  }
  if (propKey === 'opacity') return s === '1';
  if (propKey === 'box-shadow' || propKey === 'transform' || propKey === 'background-image') {
    return s === 'none';
  }
  return false;
}

/**
 * Pure, target-agnostic join of Channel A (Rust `PropertyStack`) + Channel B (live `ComputedNodeState`)
 * + active animation state — strictly fenced by `(nodeId, revision, selectionRev)`.
 */
export function reconcileProperty(args: {
  propKey: string;
  tag?: string | null;
  stack?: PcPropertyStack | null;
  allStacks?: Record<string, PcPropertyStack> | null;
  authored?: PcEvaluatedValue | null;
  computed?: ComputedNodeState | null;
  expectedNodeId?: string;
  expectedRevision?: number;
  expectedSelectionRev?: number;
  editable: boolean;
  animatedInfo?: {
    timelineId: string;
    timelineLabel: string;
    atSeconds: number;
    beatVariant?: string;
  } | null;
}): ReconciledPropertyStack {
  const {
    propKey,
    tag,
    stack,
    allStacks,
    authored,
    computed,
    expectedNodeId,
    expectedRevision,
    expectedSelectionRev,
    editable,
    animatedInfo,
  } = args;

  // 1. Strict staleness fencing for async native/worker StageHosts (Invariant 7)
  const isFreshComputed = Boolean(
    computed &&
      computed.kind !== 'slot' &&
      (!expectedNodeId || computed.nodeId === expectedNodeId) &&
      (expectedRevision === undefined ||
        computed.revision === undefined ||
        computed.revision === expectedRevision) &&
      (expectedSelectionRev === undefined ||
        computed.selectionRev === undefined ||
        computed.selectionRev === expectedSelectionRev),
  );
  const liveComputed = isFreshComputed ? computed! : null;
  const liveRaw = liveComputed?.properties?.[propKey];
  const liveStr = formatScalarValue(liveRaw);
  const liveFidelity: ComputedFidelity = liveComputed?.fidelity ?? 'live-dom';

  // 2. Materialize ordered static layers from `PcPropertyStack`
  const layers: ReconciledLayer[] = [];
  if (stack?.layers && stack.layers.length > 0) {
    for (const l of stack.layers) {
      const valStr = formatScalarValue(l.value) ?? l.rawExpr ?? '';
      layers.push({
        value: valStr,
        rawExpr: l.rawExpr,
        tokenRef: l.tokenRef,
        tokenMode: l.tokenMode,
        propRef: l.propRef,
        origin: l.origin,
        status: l.status.kind,
        shadowedBy: l.status.kind === 'shadowed' ? l.status.by : undefined,
        partiallyShadowedChannels:
          l.status.kind === 'partiallyShadowed' ? l.status.byChannels : undefined,
        channel: l.channel,
        layerMode: l.layerMode ?? 'replace',
        important: Boolean(l.important),
        causedBy: l.causedBy,
        fidelity: l.fidelity === 'baseline' ? 'baseline' : 'authored',
        resetTarget: buildResetTarget(propKey, l.origin),
      });
    }
  } else if (authored) {
    // Graceful compatibility fallback when inspecting legacy payloads without `propertyStacks`
    const valStr = formatScalarValue(authored.value) ?? authored.tokenRef ?? '';
    const origin: PcLayerOrigin =
      authored.origin.kind === 'override'
        ? {
            kind: 'override',
            authorFile: '',
            authorInstanceVirtId: '',
            authorInstanceSourceId: '',
            originalPath: authored.origin.path,
            overrideId: authored.origin.overrideId,
            callerDepth: 0,
          }
        : authored.origin.kind === 'variantStyle'
          ? {
              kind: 'variantStyle',
              file: '',
              combo: authored.origin.combo,
              styleId: authored.origin.styleId,
            }
          : authored.origin.kind === 'mixin'
            ? { kind: 'mixin', mixinPath: authored.origin.mixinPath, file: '', styleId: '' }
            : authored.origin.kind === 'inheritedComponentStyle'
              ? {
                  kind: 'inheritedComponentStyle',
                  component: authored.origin.component,
                  file: '',
                  styleId: authored.origin.styleId,
                }
              : { kind: 'baseStyle', file: '', styleId: authored.origin.kind === 'baseStyle' ? authored.origin.styleId : '' };
    layers.push({
      value: valStr,
      rawExpr: authored.tokenRef ?? valStr,
      tokenRef: authored.tokenRef,
      propRef: authored.propRef,
      origin,
      status: 'active',
      layerMode: 'replace',
      important: false,
      fidelity: 'authored',
      resetTarget: buildResetTarget(propKey, origin),
    });
  }

  let winningIdx = -1;
  for (let i = layers.length - 1; i >= 0; i--) {
    const st = layers[i]!.status;
    if (st === 'active' || st === 'partiallyShadowed' || st === 'bridgedInherit') {
      winningIdx = i;
      break;
    }
  }
  const staticWinner = winningIdx >= 0 ? layers[winningIdx]! : null;
  const hasAuthoredLayer = layers.some((l) => l.fidelity === 'authored');
  const authoredValue =
    staticWinner && staticWinner.fidelity === 'authored'
      ? (staticWinner.tokenRef ?? staticWinner.rawExpr ?? staticWinner.value)
      : null;

  let clamped: ClampedInfo | null = null;
  let renderedValue: string | null = liveStr;
  let effectiveFidelity: ComputedFidelity | 'authored' = staticWinner?.fidelity ?? 'baseline';

  // 3. Reconcile active animation / clamp / external host runtime override / baseline live upgrade
  if (animatedInfo) {
    const animIdx = layers.length;
    if (winningIdx >= 0) {
      layers[winningIdx] = { ...layers[winningIdx]!, status: 'shadowed', shadowedBy: animIdx };
    }
    layers.push({
      value: liveStr ?? staticWinner?.value ?? '',
      origin: { kind: 'runtimeAnimated', ...animatedInfo },
      status: 'active',
      layerMode: 'replace',
      important: false,
      fidelity: liveComputed ? liveFidelity : 'live-gpu',
      resetTarget: null,
    });
    winningIdx = animIdx;
    effectiveFidelity = liveComputed ? liveFidelity : 'live-gpu';
  } else if (liveStr && !liveComputed?.layoutHidden) {
    if (staticWinner && staticWinner.fidelity === 'authored') {
      const staticNum = parseSimplePxNumber(staticWinner.value);
      const liveNum = parseSimplePxNumber(liveStr);
      const sameValue =
        normalizeComparableValue(staticWinner.value) === normalizeComparableValue(liveStr) ||
        (staticNum !== null && liveNum !== null && Math.abs(staticNum - liveNum) < 0.5);

      if (!sameValue) {
        // Check for sibling min/max constraint clamping (width vs max-width/min-width, height vs max-height/min-height)
        const clampProp = detectClampConstraint(propKey, staticNum, liveNum, liveComputed, allStacks);
        if (clampProp) {
          clamped = {
            authored: staticWinner.value,
            rendered: liveStr,
            byProp: clampProp,
          };
          effectiveFidelity = liveFidelity;
        } else if (!isRelativeOrIndirectExpr(staticWinner.rawExpr ?? staticWinner.value)) {
          // External host CSS / SwiftUI environment override won at runtime (Invariant 1: Never Lie!)
          const hostIdx = layers.length;
          layers[winningIdx] = { ...layers[winningIdx]!, status: 'shadowed', shadowedBy: hostIdx };
          layers.push({
            value: liveStr,
            origin: { kind: 'runtimeHostOverride', fidelity: liveFidelity },
            status: 'active',
            layerMode: 'replace',
            important: false,
            fidelity: liveFidelity,
            resetTarget: null,
          });
          winningIdx = hostIdx;
          effectiveFidelity = liveFidelity;
        } else {
          effectiveFidelity = liveFidelity;
        }
      } else {
        effectiveFidelity = liveFidelity;
      }
    } else if (!hasAuthoredLayer && !isMeaninglessRuntimeZero(propKey, liveStr, tag)) {
      // Upgrade offline Platform Baseline (or add live default) to live runtime fidelity!
      if (winningIdx >= 0) {
        layers[winningIdx] = {
          ...layers[winningIdx]!,
          value: liveStr,
          fidelity: liveFidelity,
        };
      } else {
        layers.push({
          value: liveStr,
          origin: {
            kind: 'platformDefault',
            platform: liveFidelity,
            label: 'Runtime Default',
            tag,
          },
          status: 'active',
          layerMode: 'replace',
          important: false,
          fidelity: liveFidelity,
          resetTarget: null,
        });
        winningIdx = layers.length - 1;
      }
      effectiveFidelity = liveFidelity;
    } else if (!hasAuthoredLayer && isMeaninglessRuntimeZero(propKey, liveStr, tag)) {
      renderedValue = null;
    }
  }

  const finalWinner = winningIdx >= 0 ? layers[winningIdx]! : null;
  const resetTarget = finalWinner?.resetTarget ?? null;

  // 4. Compute exact fallback value for 1-click hover-Reset peek!
  let resetPreviewValue: string | null = null;
  if (resetTarget && winningIdx > 0) {
    for (let i = winningIdx - 1; i >= 0; i--) {
      const candidate = layers[i]!;
      if (candidate.channel && candidate.channel !== finalWinner?.channel) continue;
      if (candidate.value) {
        resetPreviewValue = candidate.tokenRef ?? candidate.value;
        break;
      }
    }
  }

  return {
    propKey,
    effectiveValue: finalWinner ? (finalWinner.tokenRef ?? finalWinner.value) : renderedValue,
    authoredValue,
    renderedValue,
    fidelity: effectiveFidelity,
    layers,
    winningLayerIndex: winningIdx,
    inactive: stack?.inactive ?? [],
    partialChannels: stack?.partialChannels ?? {},
    ineffective: stack?.ineffective ?? null,
    clamped,
    resetPreviewValue,
    resetTarget,
    editable,
  };
}

function detectClampConstraint(
  propKey: string,
  staticNum: number | null,
  liveNum: number | null,
  liveComputed: ComputedNodeState | null,
  allStacks?: Record<string, PcPropertyStack> | null,
): string | null {
  if (staticNum === null || liveNum === null) return null;
  const pair: [string, string] | null =
    propKey === 'width'
      ? ['max-width', 'min-width']
      : propKey === 'height'
        ? ['max-height', 'min-height']
        : null;
  if (!pair) return null;
  const [maxKey, minKey] = pair;
  const readNum = (k: string): number | null => {
    const liveVal = formatScalarValue(liveComputed?.properties?.[k]);
    const fromLive = parseSimplePxNumber(liveVal);
    if (fromLive !== null) return fromLive;
    const st = allStacks?.[k];
    const last = st?.layers?.[st.layers.length - 1];
    return parseSimplePxNumber(formatScalarValue(last?.value));
  };
  const maxVal = readNum(maxKey);
  if (maxVal !== null && staticNum > maxVal && Math.abs(liveNum - maxVal) <= 1.0) {
    return maxKey;
  }
  const minVal = readNum(minKey);
  if (minVal !== null && staticNum < minVal && Math.abs(liveNum - minVal) <= 1.0) {
    return minKey;
  }
  return null;
}

// ── Human-Readable Provenance Projection for Inspector UI ────────────────────

function formatOriginLabel(origin: ReconciledLayerOrigin): string {
  switch (origin.kind) {
    case 'platformDefault':
      return origin.label;
    case 'ancestorInherited': {
      const who = origin.ancestorName ? `${origin.ancestorTag}.${origin.ancestorName}` : origin.ancestorTag;
      return `Inherited · ${who} (${origin.channel})`;
    }
    case 'slotAmbient':
      return `Slot · ${origin.slotName}`;
    case 'mixin':
      return origin.variantCombo && origin.variantCombo.length > 0
        ? `Style · ${origin.mixinPath} (${origin.variantCombo.join(' + ')})`
        : `Style · ${origin.mixinPath}`;
    case 'inheritedComponentStyle':
      return origin.variantCombo && origin.variantCombo.length > 0
        ? `${origin.component} (${origin.variantCombo.join(' + ')})`
        : `${origin.component} (Component)`;
    case 'baseStyle':
      return 'Local Base Style';
    case 'variantStyle':
      return `Variant · ${origin.combo.join(' + ') || 'active'}`;
    case 'override': {
      const prefix = origin.authorComponent ? `${origin.authorComponent} › ` : '';
      const varSuffix =
        origin.variantCombo && origin.variantCombo.length > 0
          ? ` (${origin.variantCombo.join(' + ')})`
          : '';
      return `${prefix}override ${origin.originalPath.join('.')}${varSuffix}`;
    }
    case 'runtimeAnimated':
      return `Animated · ${origin.timelineLabel} @ ${origin.atSeconds.toFixed(2)}s`;
    case 'runtimeHostOverride':
      return 'Host Runtime Override';
    case 'elementArg':
      return `Arg · ${origin.argName}`;
    case 'instanceArg':
      return `Instance Prop · ${origin.argName}`;
    case 'propDefault':
      return `Prop Default · ${origin.propName}`;
  }
}

function formatOriginCauseLabel(cause: PcOriginCause | null | undefined): string | null {
  if (!cause) return null;
  switch (cause.kind) {
    case 'overrideVariant': {
      const who = cause.authorComponent ? `${cause.authorComponent} › ` : '';
      return `Enabled by ${who}override ${cause.originalPath.join('.')} (variant ${cause.variant})`;
    }
    case 'propChain': {
      const trail = cause.hops
        .map((h) => (h.component ? `${h.component}.${h.argName}` : h.argName))
        .join(' → ');
      return trail ? `Via prop ${cause.propName} (${trail})` : `Via prop ${cause.propName}`;
    }
    case 'explicitInherit':
      return 'Bridged via explicit `inherit`';
    case 'modeScope':
      return `Token remapped by mode ${cause.mode}`;
  }
}

function formatInactiveCondition(item: PcInactiveAssignment): {
  conditionLabel: string;
  variantNames?: string[];
} {
  switch (item.reason.kind) {
    case 'variantOff': {
      const combo = item.reason.combos[0] ?? [];
      return {
        conditionLabel: combo.length > 0 ? `variant ${combo.join(' + ')}` : 'variant',
        variantNames: combo,
      };
    }
    case 'platformBranch':
      return { conditionLabel: `select(${item.reason.platform})` };
    case 'pseudo':
      return { conditionLabel: item.reason.pseudo };
    case 'modeOff':
      return { conditionLabel: `mode ${item.reason.mode}`, variantNames: [item.reason.mode] };
  }
}

function mapWinnerKind(
  winner: ReconciledLayer | null,
): InspectorControlProvenance['kind'] {
  if (!winner) return 'computed';
  if (winner.origin.kind === 'runtimeAnimated') return 'animated';
  if (winner.origin.kind === 'runtimeHostOverride') return 'computed';
  if (winner.origin.kind === 'override') return 'override';
  if (winner.tokenRef) return 'token';
  switch (winner.origin.kind) {
    case 'variantStyle':
      return 'variant';
    case 'mixin':
      return 'mixin';
    case 'inheritedComponentStyle':
    case 'ancestorInherited':
    case 'slotAmbient':
      return 'inherited';
    case 'platformDefault':
      return 'default';
    case 'baseStyle':
      return 'override';
    default:
      return 'computed';
  }
}

/**
 * Convert a [`ReconciledPropertyStack`] into the universal `InspectorControlProvenance` payload
 * consumed by `InspectorView` labels, the `ProvenancePopover`, and `PcPropertiesPanel`.
 */
export function buildControlProvenanceFromReconciled(
  reconciled: ReconciledPropertyStack,
  existing?: InspectorControlProvenance,
): InspectorControlProvenance {
  const winner =
    reconciled.winningLayerIndex >= 0
      ? reconciled.layers[reconciled.winningLayerIndex] ?? null
      : null;

  const layers: InspectorProvenanceLayerSummary[] = reconciled.layers.map((layer) => {
    const originKind: InspectorProvenanceLayerSummary['originKind'] =
      layer.origin.kind === 'elementArg' ||
      layer.origin.kind === 'instanceArg' ||
      layer.origin.kind === 'propDefault'
        ? 'other'
        : layer.origin.kind;
    const rawSourcePath =
      'authorFile' in layer.origin
        ? layer.origin.authorFile
        : 'ancestorFile' in layer.origin
          ? layer.origin.ancestorFile
          : 'slotFile' in layer.origin
            ? layer.origin.slotFile
            : 'file' in layer.origin
              ? layer.origin.file
              : null;
    const sourcePath = rawSourcePath && rawSourcePath.trim().length > 0 ? rawSourcePath : null;
    const sourceFile = sourcePath ? sourcePath.split('/').pop() ?? sourcePath : null;
    const sourceComponent =
      'authorComponent' in layer.origin
        ? layer.origin.authorComponent ?? null
        : layer.origin.kind === 'inheritedComponentStyle'
          ? layer.origin.component
          : null;
    const overridePath =
      layer.origin.kind === 'override' ? [...layer.origin.originalPath] : null;
    const shadowTarget =
      layer.status === 'shadowed' &&
      layer.shadowedBy !== undefined &&
      reconciled.layers[layer.shadowedBy]
        ? reconciled.layers[layer.shadowedBy]!
        : null;
    const shadowedReason = shadowTarget
      ? `Overridden by ${formatOriginLabel(shadowTarget.origin)}`
      : layer.status === 'partiallyShadowed' && layer.partiallyShadowedChannels?.length
        ? `Partially overridden (${layer.partiallyShadowedChannels.join(', ')})`
        : null;

    return {
      value: layer.value,
      rawExpr: layer.rawExpr,
      tokenRef: layer.tokenRef,
      tokenMode: layer.tokenMode,
      originKind,
      originLabel: formatOriginLabel(layer.origin),
      sourceFile,
      sourcePath,
      sourceComponent,
      overridePath,
      status: layer.status,
      shadowedReason,
      causedByLabel: formatOriginCauseLabel(layer.causedBy),
      layerMode: layer.layerMode,
      important: layer.important,
      fidelity: layer.fidelity,
      resettable: Boolean(layer.resetTarget),
    };
  });

  const inactive: InspectorProvenanceInactiveSummary[] = reconciled.inactive.map((item) => {
    const { conditionLabel, variantNames } = formatInactiveCondition(item);
    return {
      conditionLabel,
      value: formatScalarValue(item.value) ?? item.rawExpr ?? '',
      tokenRef: item.tokenRef,
      variantNames,
    };
  });

  const fallbackLabel = winner
    ? winner.tokenRef
      ? winner.origin.kind === 'override'
        ? `Override · ${winner.tokenRef}`
        : winner.tokenRef
      : formatOriginLabel(winner.origin)
    : existing?.label ?? 'Default';

  return {
    label: existing?.label || fallbackLabel,
    kind: existing?.kind ?? mapWinnerKind(winner),
    resettable: existing?.resettable ?? Boolean(reconciled.resetTarget && reconciled.editable),
    propKey: reconciled.propKey,
    renderedValue: reconciled.renderedValue,
    fidelity: reconciled.fidelity,
    layers,
    inactive: inactive.length > 0 ? inactive : undefined,
    clamped: reconciled.clamped,
    ineffective: reconciled.ineffective,
    resetPreviewValue: reconciled.resetPreviewValue,
  };
}

function camelToKebabKey(raw: string): string {
  if (raw.startsWith('--')) return raw;
  return raw.replace(/[A-Z]/g, (m) => `-${m.toLowerCase()}`).toLowerCase();
}

const FIELD_TO_PROP_ALIAS: Record<string, string[]> = {
  background: ['background-color', 'background'],
  bg: ['background-color', 'background'],
  fill: ['background-color', 'background'],
  radius: ['border-radius'],
  'border-radius': ['border-radius'],
  'align-matrix': ['align-items', 'justify-content'],
  'border-hairline': ['border-width', 'border'],
  'border-width': ['border-width', 'border'],
  'border-style': ['border-style', 'border'],
  'border-color': ['border-color', 'border'],
  'transform-rotate': ['transform'],
  'line-clamp': ['-webkit-line-clamp', 'line-clamp'],
  'text-color': ['color'],
  font: ['font-family'],
};

function controlIdToStylePropCandidates(controlId: string): string[] {
  if (controlId.startsWith('schemaArg.')) {
    const arg = controlId.slice('schemaArg.'.length);
    const kebab = camelToKebabKey(arg);
    return arg === kebab ? [arg] : [arg, kebab];
  }

  let raw: string | null = null;
  // Target-agnostic extraction: `pc.<namespace>.<field>` (e.g. `pc.style.*`, `pc.<target>.*`)
  const pcDotted = /^pc\.[a-z0-9_-]+\.(.+)$/i.exec(controlId);
  if (pcDotted) {
    raw = pcDotted[1]!.replace(/\./g, '-');
  } else {
    // Target-agnostic colon form: `<namespace>:<field>` (e.g. `pc:style:*`, `computed:*`, `<target>:*`)
    const colon = /^(?:pc:style|[a-z0-9_-]+):(.+)$/i.exec(controlId);
    if (colon) {
      raw = colon[1]!.replace(/\./g, '-');
    }
  }
  if (!raw) return [];

  const kebab = camelToKebabKey(raw);
  if (FIELD_TO_PROP_ALIAS[kebab]) return FIELD_TO_PROP_ALIAS[kebab]!;

  const candidates = [kebab];
  if (kebab === 'background-color') candidates.push('background');
  else if (kebab === 'padding') {
    candidates.push('padding-top', 'padding-right', 'padding-bottom', 'padding-left');
  } else if (kebab === 'margin') {
    candidates.push('margin-top', 'margin-right', 'margin-bottom', 'margin-left');
  }
  return candidates;
}

/**
 * Universally enrich every `InspectorSection` control with reconciled `PropertyStack` provenance
 * (full multi-hop override chains, platform baselines, dormant states, clamped & no-op hints)
 * across HTML (`pc.html.*`), SwiftUI/Compose/custom engines (`schemaArg.*`), and `pc.style.*`
 * in one pure pass, with strict `(nodeId, revision, selectionRev)` staleness fencing.
 */
export function enrichSectionsWithPropertyStacks(
  sections: readonly InspectorSection[],
  node: PcInspectedNode | null | undefined,
  computed: ComputedNodeState | null | undefined,
  options?: { expectedSelectionRev?: number },
): InspectorSection[] {
  const stacks = node?.propertyStacks;
  if (!node || !stacks || Object.keys(stacks).length === 0) {
    return sections as InspectorSection[];
  }
  const editable = !node.isReadOnly || Boolean(node.ownerInstanceSourceId && !node.isFallbackPreview);
  const expectedSelectionRev =
    options?.expectedSelectionRev && options.expectedSelectionRev > 0
      ? options.expectedSelectionRev
      : undefined;

  return sections.map((sec) => {
    let changed = false;
    const nextControls = sec.controls.map((ctrl) => {
      if (!('provenance' in ctrl) && ctrl.kind === 'action') return ctrl;
      const candidates = controlIdToStylePropCandidates(ctrl.id);
      if (candidates.length === 0) return ctrl;
      const propKey = candidates.find((k) => Boolean(stacks[k])) ?? null;
      if (!propKey) return ctrl;
      const stack = stacks[propKey]!;
      const authored =
        node.styles?.[propKey] ??
        candidates.map((k) => node.styles?.[k]).find(Boolean) ??
        null;
      const reconciled = reconcileProperty({
        propKey,
        tag: node.tag,
        stack,
        allStacks: stacks,
        authored,
        computed,
        expectedNodeId: node.virtId,
        expectedRevision: node.revision,
        expectedSelectionRev,
        editable,
      });
      const existingProv = 'provenance' in ctrl ? ctrl.provenance : undefined;
      const provenance = buildControlProvenanceFromReconciled(reconciled, existingProv);
      changed = true;
      return { ...ctrl, provenance };
    });
    return changed ? { ...sec, controls: nextControls } : sec;
  });
}
