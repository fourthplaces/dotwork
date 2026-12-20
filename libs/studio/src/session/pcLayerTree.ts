import type {
  CompiledMountArtifact,
  LayerNode,
  RenderedNode,
  VariantItem,
} from '@dotwork/stage-protocol';
import type { LeftComponentDefinition, LeftEntityItem } from '@dotwork/ui/metal';
import type {
  PcComponentInterface,
  PcGraphInterface,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
} from './types.ts';

export type AvailableComponentOption = {
  name: string;
  label: string;
  propCount: number;
  slotCount?: number;
  sourceId?: string;
  isPublic?: boolean;
  file?: string;
  target?: string;
  /** Owning Paperclip package name (e.g. `"@mothership/kit"`), omitted for project-local components. */
  package?: string | null;
  /** True when the owning package is read-only (`node_modules`). */
  readOnly?: boolean;
  /** True when this component belongs to a different target engine and mounts via `<Mount>`. */
  isCrossTargetMount?: boolean;
};

function normalizePcTarget(target?: string | null): string {
  const lower = (target ?? '').trim().toLowerCase();
  if (!lower || lower === 'any' || lower === '*') return 'any';
  return lower;
}

function sameTargetId(a: string, b: string): boolean {
  if (a === b) return true;
  if (!a.includes('/') && b.endsWith(`/${a}`)) return true;
  if (!b.includes('/') && a.endsWith(`/${b}`)) return true;
  return false;
}

/**
 * Target compatibility guard mirroring Rust `paperclip::is_target_compatible`, extended with
 * directional `acceptsChildTargets` so cross-target mountable components (e.g. GPU Skins or
 * Brushwork Books) are discoverable inside engines that support child mounts.
 */
export function isTargetCompatible(
  activeTarget?: string | null,
  componentTarget?: string | null,
  acceptsChildTargets?: readonly string[],
): boolean {
  const a = normalizePcTarget(activeTarget);
  const c = normalizePcTarget(componentTarget);
  if (a === 'any' || c === 'any' || sameTargetId(a, c)) return true;
  if (acceptsChildTargets && acceptsChildTargets.length > 0) {
    return acceptsChildTargets.some((t) => {
      const norm = normalizePcTarget(t);
      return norm === 'any' || sameTargetId(norm, c);
    });
  }
  return false;
}

/**
 * Resolve a component from the workspace `PcGraphInterface` and build the minimal atomic batch
 * of `PcMutationOp`s needed to instantiate it — automatically prepending `ensureImport` and
 * attaching `namespace` when instantiating an unimported global component from another `.pc` file.
 */
export function resolveComponentInsertPlan(
  componentName: string,
  pcInterface: PcGraphInterface | null | undefined,
  activeEntry?: string | null,
  componentFile?: string | null,
): {
  tag: string;
  namespace: string | null;
  ensureImport: Extract<PcMutationOp, { op: 'ensureImport' }> | null;
  component: PcComponentInterface | null;
} {
  const comps = [
    ...(pcInterface?.components ?? []),
    ...(pcInterface?.mountableComponents ?? []),
  ];
  const entry = activeEntry ?? pcInterface?.entry ?? null;
  const matched =
    (componentFile
      ? comps.find((c) => c.name === componentName && c.file === componentFile)
      : null) ??
    (entry ? comps.find((c) => c.name === componentName && c.file === entry) : null) ??
    comps.find((c) => c.name === componentName) ??
    null;

  if (!matched || !entry || matched.file === entry) {
    return { tag: componentName, namespace: null, ensureImport: null, component: matched };
  }
  if (matched.importAlias) {
    return {
      tag: componentName,
      namespace: matched.importAlias,
      ensureImport: null,
      component: matched,
    };
  }
  if (matched.suggestedImportPath && matched.suggestedImportAlias) {
    return {
      tag: componentName,
      namespace: matched.suggestedImportAlias,
      ensureImport: {
        op: 'ensureImport',
        path: matched.suggestedImportPath,
        namespace: matched.suggestedImportAlias,
      },
      component: matched,
    };
  }
  return { tag: componentName, namespace: null, ensureImport: null, component: matched };
}

export type FlattenPcTreeOptions = {
  entities: LeftEntityItem[];
  selectedEntityId: string | null;
  focusedEntityId: string | null;
  activeSceneIndex: number;
  /** Precompiled cross-target child artifacts so `<Mount>` nodes expand their nested layers inline! */
  mountedArtifacts?: Record<string, CompiledMountArtifact>;
};

export type SplitPcLayerTreeResult = {
  /** Top-level Canvases (unwrapped from Book/Skin) and their nested Instances/Slots/Elements. */
  canvasLayers: LayerNode[];
  /** Reusable Component definitions for the Framer-style Components tab & drill-in view. */
  components: LeftComponentDefinition[];
  /** Node IDs that should start collapsed on initial load (inactive Canvases, empty-slot Instances). */
  defaultCollapsedIds: string[];
  /** Ordered list of Canvases (for Universal Interactive Preview stepper & canvas navigation). */
  canvases: Array<{ id: string; sourceId: string; label: string; sceneIndex: number }>;
};

function findMatchingEntity(
  node: PcLayerNode,
  byId: Map<string, LeftEntityItem>,
  byUniqueNameLower: Map<string, LeftEntityItem>,
  claimedEntityIds: Set<string>,
  allowNameMatch: boolean,
): LeftEntityItem | null {
  if (node.isFallbackPreview || node.kind === 'insert') return null;
  const direct =
    byId.get(node.virtId) ??
    (node.sourceId ? byId.get(node.sourceId) : undefined);
  if (direct && !claimedEntityIds.has(direct.id)) {
    claimedEntityIds.add(direct.id);
    return direct;
  }
  if (allowNameMatch) {
    const byName = byUniqueNameLower.get(node.label.toLowerCase());
    if (byName && !claimedEntityIds.has(byName.id)) {
      claimedEntityIds.add(byName.id);
      return byName;
    }
  }
  return null;
}

function buildUniqueNameMap(entities: LeftEntityItem[]): Map<string, LeftEntityItem> {
  const counts = new Map<string, number>();
  for (const ent of entities) {
    const key = ent.name.toLowerCase();
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const map = new Map<string, LeftEntityItem>();
  for (const ent of entities) {
    const key = ent.name.toLowerCase();
    if (counts.get(key) === 1) {
      map.set(key, ent);
    }
  }
  return map;
}

function isDocumentWrapper(node: PcLayerNode): boolean {
  return (
    node.kind === 'component' &&
    Boolean(node.isDocumentRoot) &&
    Boolean(node.children?.some((c) => c.kind === 'scene'))
  );
}

function collectSlotNames(node: PcLayerNode): string[] {
  const names: string[] = [];
  const walk = (n: PcLayerNode) => {
    if (n.kind === 'slot' && n.slotName) {
      if (!names.includes(n.slotName)) names.push(n.slotName);
    }
    for (const c of n.children ?? []) walk(c);
  };
  walk(node);
  return names;
}

function countComponentUsages(nodes: PcLayerNode[]): Map<string, number> {
  const counts = new Map<string, number>();
  const walk = (list: PcLayerNode[]) => {
    for (const n of list) {
      if ((n.kind === 'instance' || n.kind === 'component') && n.componentRef) {
        const key = bareComponentName(n.componentRef) ?? n.componentRef;
        counts.set(key, (counts.get(key) ?? 0) + 1);
      }
      if (n.children && n.children.length > 0) walk(n.children);
    }
  };
  walk(nodes);
  return counts;
}

/** Strip optional import namespace prefix (`aura.MothershipAura` -> `MothershipAura`). */
export function bareComponentName(raw?: string | null): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const dot = trimmed.lastIndexOf('.');
  return dot >= 0 ? trimmed.slice(dot + 1) : trimmed;
}

/**
 * Look up a precompiled cross-target mount artifact entry `[artifactKey, CompiledMountArtifact]`
 * by either exact or namespace-qualified component name (`aura.MothershipAura` -> `MothershipAura`).
 */
export function findMountedArtifactEntry(
  artifacts: Record<string, CompiledMountArtifact> | undefined,
  rawName?: string | null,
): [string, CompiledMountArtifact] | null {
  if (!artifacts || !rawName) return null;
  const bare = bareComponentName(rawName);
  if (!bare) return null;
  for (const [key, artifact] of Object.entries(artifacts)) {
    if (
      artifact.artifactKey.componentName === rawName ||
      artifact.artifactKey.componentName === bare
    ) {
      return [key, artifact];
    }
  }
  return null;
}

function findMountedArtifactForNode(
  node: PcLayerNode,
  artifacts: Record<string, CompiledMountArtifact> | undefined,
): CompiledMountArtifact | null {
  const compName = node.componentRef || node.tagType || node.label;
  return findMountedArtifactEntry(artifacts, compName)?.[1] ?? null;
}

/**
 * Parse a projected nested mounted-engine layer id (`<mountVirtId>::<renderedNodeId>`)
 * into its outer mount `virtId` and child engine `runtimeId` (stripping `scene:N:hold:` / `entity:`).
 */
export function parseMountedChildLayerId(
  rawId?: string | null,
): { mountVirtId: string; childRuntimeId: string; rawNodeId: string } | null {
  if (!rawId) return null;
  const sep = rawId.indexOf('::');
  if (sep <= 0) return null;
  const mountVirtId = rawId.slice(0, sep);
  const rawNodeId = rawId.slice(sep + 2);
  if (!mountVirtId || !rawNodeId) return null;
  const holdMatch = /^scene:\d+:hold:(.+)$/.exec(rawNodeId);
  const entMatch = /^entity:(.+)$/.exec(rawNodeId);
  const childRuntimeId = holdMatch?.[1] ?? entMatch?.[1] ?? rawNodeId;
  return { mountVirtId, childRuntimeId, rawNodeId };
}

/**
 * Mounted row match. A scoped row id (`<mount>::scene:N:hold:her`) only ever matches its exact
 * row, so the same runtime id held in several scenes (or under a second mount) never lights up
 * siblings. A legacy bare runtime key (`her`) only matches rows held by the active scene.
 */
function matchesMountedRow(
  id: string | null,
  childId: string,
  rn: RenderedNode,
  runtimeKey: string,
  activeSceneIndex: number | null | undefined,
): boolean {
  if (!id) return false;
  if (id === childId) return true;
  if (parseMountedChildLayerId(id)) return false;
  if (id !== rn.id && id !== runtimeKey && id !== rn.label) return false;
  const scene = /^scene:(\d+):hold:/.exec(rn.id);
  if (!scene || id === rn.id) return true;
  return typeof activeSceneIndex === 'number' && Number(scene[1]) === activeSceneIndex;
}

/** Keep exact mounted row ids verbatim instead of letting runtime fallbacks rewrite them. */
function canonicalSelectionId(
  tree: PcLayerTree,
  id: string | null,
  activeSceneIndex: number,
): string | null {
  const parsed = parseMountedChildLayerId(id);
  const mountNode = parsed ? resolvePcNodeByRuntimeId(tree, parsed.mountVirtId) : null;
  if (
    parsed &&
    mountNode &&
    mountNode.kind !== 'component' &&
    mountNode.virtId === parsed.mountVirtId &&
    !parsed.rawNodeId.includes('/')
  ) {
    return id;
  }
  return resolvePcNodeByRuntimeId(tree, id, activeSceneIndex)?.virtId ?? id;
}

function projectMountedRenderedNodes(
  nodes: readonly RenderedNode[],
  mountId: string,
  mountTargetLabel: string,
  startIndent: number,
  parentId: string,
  selectedEntityId: string | null,
  focusedEntityId: string | null,
  out: LayerNode[],
  activeSceneIndex?: number | null,
): void {
  for (const rn of nodes) {
    const childId = `${mountId}::${rn.id}`;
    const parsed = parseMountedChildLayerId(childId);
    const runtimeKey = parsed?.childRuntimeId ?? rn.id;
    const childList = rn.children ?? [];
    out.push({
      id: childId,
      virtId: childId,
      sourceId: rn.sourceId ?? rn.id,
      parentId,
      name: rn.label || rn.id,
      kind: 'entity',
      tagType: rn.kind || null,
      badge: mountTargetLabel,
      color: null,
      indent: startIndent,
      hasChildren: childList.length > 0,
      hidden: false,
      selected: matchesMountedRow(selectedEntityId, childId, rn, runtimeKey, activeSceneIndex),
      focused: matchesMountedRow(focusedEntityId, childId, rn, runtimeKey, activeSceneIndex),
      toggleable: false,
      focusable: true,
      deletable: false,
    });
    if (childList.length > 0) {
      projectMountedRenderedNodes(
        childList,
        mountId,
        mountTargetLabel,
        startIndent + 1,
        childId,
        selectedEntityId,
        focusedEntityId,
        out,
        activeSceneIndex,
      );
    }
  }
}

function projectNodes(
  nodes: PcLayerNode[],
  startIndent: number,
  startParentId: string | null,
  options: FlattenPcTreeOptions,
  byId: Map<string, LeftEntityItem>,
  byUniqueNameLower: Map<string, LeftEntityItem>,
  claimedEntityIds: Set<string>,
  allowNameMatch: boolean,
  out: LayerNode[],
  defaultCollapsedIds?: string[],
  inActiveScene = true,
) {
  for (const node of nodes) {
    const children = node.children ?? [];
    const matched =
      inActiveScene && (node.kind === 'element' || node.kind === 'instance')
        ? findMatchingEntity(
            node,
            byId,
            byUniqueNameLower,
            claimedEntityIds,
            allowNameMatch,
          )
        : null;

    const isActiveScene =
      node.kind === 'scene' &&
      typeof node.sceneIndex === 'number' &&
      node.sceneIndex === options.activeSceneIndex;
    const childInActiveScene = node.kind === 'scene' ? isActiveScene : inActiveScene;

    // Strict `virtId`-only selection (eliminates instance <-> slot & repeated-instance sourceId collisions!)
    const isSelected = Boolean(
      (options.selectedEntityId &&
        (options.selectedEntityId === node.virtId ||
          (matched && options.selectedEntityId === matched.id))) ||
        matched?.selected,
    );

    const isFocused = Boolean(
      (options.focusedEntityId &&
        (options.focusedEntityId === node.virtId ||
          (matched && options.focusedEntityId === matched.id))) ||
        matched?.focused,
    );

    const id = matched ? matched.id : node.virtId;

    const insertChildren = children.filter((c) => c.kind === 'insert');
    const hasOnlyUnfilledInserts =
      node.kind === 'instance' &&
      children.length > 0 &&
      insertChildren.length === children.length &&
      insertChildren.every(
        (ins) =>
          ins.slotState === 'empty' ||
          ins.slotState === 'fallback' ||
          ins.slotState === 'unrendered' ||
          (ins.slotState == null && (ins.children?.length ?? 0) === 0),
      );

    // Keep inactive canvases, instances with only unfilled slots, and fallback-preview slots collapsed initially
    if (defaultCollapsedIds && children.length > 0) {
      if (node.kind === 'scene' && !isActiveScene) {
        defaultCollapsedIds.push(id);
      } else if (hasOnlyUnfilledInserts) {
        defaultCollapsedIds.push(id);
      } else if (node.kind === 'insert' && node.slotState === 'fallback') {
        defaultCollapsedIds.push(id);
      }
    }

    // Avoid redundant tagType noise when icon already communicates Canvas/Component
    const displayTagType =
      node.kind === 'scene' || node.kind === 'component'
        ? null
        : (node.tagType ?? null);

    const slotBadge =
      node.kind === 'insert'
        ? node.slotState === 'fallback'
          ? 'Default'
          : node.slotState === 'empty'
            ? 'Empty'
            : node.slotState === 'unrendered'
              ? 'Unrendered'
              : children.length === 0
                ? 'Slot'
                : null
        : null;

    const mountedArtifact =
      node.kind === 'instance' || node.kind === 'element'
        ? findMountedArtifactForNode(node, options.mountedArtifacts)
        : null;
    const mountedChildNodes = mountedArtifact?.nodes ?? [];
    const mountCategoryBadge = mountedArtifact
      ? (mountedArtifact.capabilities.categoryLabel ?? mountedArtifact.targetId)
      : null;

    // Collapse single-child text wrapper elements (`Text { text label }`, `p { text "Hi" }`)
    // into one clean `text` row so Layers never displays redundant stacked `□ Text -> T {label}` pairs.
    const singleTextChild =
      node.kind === 'element' &&
      mountedChildNodes.length === 0 &&
      children.length === 1 &&
      children[0]!.kind === 'text' &&
      (children[0]!.children?.length ?? 0) === 0
        ? children[0]!
        : null;
    const effectiveChildren = singleTextChild ? [] : children;
    const isSelectedIncludingCollapsedText =
      isSelected ||
      Boolean(
        singleTextChild &&
          options.selectedEntityId &&
          (options.selectedEntityId === singleTextChild.virtId ||
            (singleTextChild.sourceId && options.selectedEntityId === singleTextChild.sourceId)),
      );
    const isFocusedIncludingCollapsedText =
      isFocused ||
      Boolean(
        singleTextChild &&
          options.focusedEntityId &&
          (options.focusedEntityId === singleTextChild.virtId ||
            (singleTextChild.sourceId && options.focusedEntityId === singleTextChild.sourceId)),
      );
    const lowerLabel = node.label.trim().toLowerCase();
    const isGenericTagLabel =
      (Boolean(node.tagType) && lowerLabel === node.tagType!.toLowerCase()) ||
      (!node.tagType &&
        (lowerLabel === 'text' ||
          lowerLabel === 'p' ||
          lowerLabel === 'span' ||
          lowerLabel === 'label' ||
          /^h[1-6]$/.test(lowerLabel)));
    const collapsedTextName = singleTextChild
      ? isGenericTagLabel
        ? singleTextChild.label
        : `${node.label} · ${singleTextChild.label}`
      : node.label;

    out.push({
      id,
      virtId: node.virtId,
      sourceId: node.sourceId ?? undefined,
      parentId: startParentId,
      name: collapsedTextName,
      kind: singleTextChild ? 'text' : node.kind,
      tagType: displayTagType,
      badge: isActiveScene
        ? 'Active'
        : mountCategoryBadge ??
          slotBadge ??
          (node.kind === 'component' && node.componentRef && effectiveChildren.length === 0
            ? (bareComponentName(node.componentRef) ?? node.componentRef)
            : insertChildren.length > 0 && node.kind === 'instance'
              ? `${insertChildren.length} slot${insertChildren.length === 1 ? '' : 's'}`
              : null),
      sceneIndex: node.sceneIndex ?? null,
      componentRef: node.componentRef ?? null,
      componentSourceId: node.componentSourceId ?? null,
      instanceId: node.instanceId ?? null,
      slotName: node.slotName ?? null,
      slotDefId: node.slotDefId ?? null,
      slotState: node.slotState ?? null,
      isFallbackPreview: Boolean(node.isFallbackPreview),
      isCycle: Boolean(node.isCycle),
      inComponent: Boolean(node.inComponent),
      hasScript: Boolean(node.hasScript),
      isExternal: Boolean(node.isExternal),
      isPublic: Boolean(node.isPublic),
      color: matched?.color ?? null,
      indent: startIndent,
      hasChildren: effectiveChildren.length > 0 || mountedChildNodes.length > 0,
      hidden: matched?.hidden ?? false,
      selected: isSelectedIncludingCollapsedText,
      focused: isFocusedIncludingCollapsedText,
      toggleable: Boolean(matched),
      focusable: Boolean(matched),
      deletable:
        !node.isFallbackPreview &&
        (node.kind !== 'insert' || (node.slotState === 'filled' && Boolean(node.sourceId))),
    });

    if (effectiveChildren.length > 0) {
      projectNodes(
        effectiveChildren,
        startIndent + 1,
        id,
        options,
        byId,
        byUniqueNameLower,
        claimedEntityIds,
        allowNameMatch,
        out,
        defaultCollapsedIds,
        childInActiveScene,
      );
    }
    if (mountedChildNodes.length > 0 && mountCategoryBadge) {
      projectMountedRenderedNodes(
        mountedChildNodes,
        id,
        mountCategoryBadge,
        startIndent + 1,
        id,
        options.selectedEntityId,
        options.focusedEntityId,
        out,
        options.activeSceneIndex,
      );
    }
  }
}

interface PcSceneNameLookup {
  readonly sceneIndex?: number | null;
  readonly byLowerPreferInstance: Map<string, PcLayerNode>;
}

interface PcTreeIndex {
  readonly byVirtId: Map<string, PcLayerNode>;
  readonly bySourceId: Map<string, PcLayerNode>;
  readonly scenes: PcSceneNameLookup[];
  readonly sceneByIndex: Map<number, PcSceneNameLookup>;
  readonly allScenesByLowerPreferInstance: Map<string, PcLayerNode>;
  readonly bookLevelByLower: Map<string, PcLayerNode>;
  readonly topComponentByLower: Map<string, PcLayerNode>;
}

const pcTreeIndexCache = new WeakMap<PcLayerTree, PcTreeIndex>();

function indexNamedPreferInstance(
  nodes: PcLayerNode[],
  out: Map<string, PcLayerNode>,
  preferInstance: boolean,
): void {
  const fallbackElements = new Map<string, PcLayerNode>();
  const walk = (list: PcLayerNode[]) => {
    for (const n of list) {
      if (!n.isFallbackPreview && n.kind !== 'insert') {
        const key = n.label.toLowerCase();
        if (!preferInstance) {
          if (!out.has(key)) out.set(key, n);
        } else if (n.kind === 'instance') {
          if (!out.has(key)) out.set(key, n);
        } else if (n.kind === 'element' && !fallbackElements.has(key)) {
          fallbackElements.set(key, n);
        }
      }
      if (n.children?.length) walk(n.children);
    }
  };
  walk(nodes);
  if (preferInstance) {
    for (const [k, el] of fallbackElements) {
      if (!out.has(k)) out.set(k, el);
    }
  }
}

function getPcTreeIndex(tree: PcLayerTree): PcTreeIndex {
  const cached = pcTreeIndexCache.get(tree);
  if (cached) return cached;

  const byVirtId = new Map<string, PcLayerNode>();
  const bySourceId = new Map<string, PcLayerNode>();
  const rawScenes: PcLayerNode[] = [];
  const bookLevelElements: PcLayerNode[] = [];
  const topComponentByLower = new Map<string, PcLayerNode>();

  const walkAll = (nodes: PcLayerNode[]) => {
    for (const n of nodes) {
      if (!byVirtId.has(n.virtId)) {
        byVirtId.set(n.virtId, n);
      }
      if (!n.isFallbackPreview && n.kind !== 'insert' && n.sourceId && !bySourceId.has(n.sourceId)) {
        bySourceId.set(n.sourceId, n);
      }
      if (n.children?.length) walkAll(n.children);
    }
  };
  walkAll(tree.nodes);

  for (const n of tree.nodes) {
    if (n.kind === 'component') {
      const lower = n.label.toLowerCase();
      if (!topComponentByLower.has(lower)) topComponentByLower.set(lower, n);
    }
    if (n.kind === 'scene') {
      rawScenes.push(n);
    } else if (n.kind === 'component' && n.isDocumentRoot && n.children?.length) {
      for (const ch of n.children) {
        if (ch.kind === 'scene') {
          rawScenes.push(ch);
        } else {
          bookLevelElements.push(ch);
        }
      }
    }
  }

  const scenes: PcSceneNameLookup[] = [];
  const sceneByIndex = new Map<number, PcSceneNameLookup>();
  const allScenesByLowerPreferInstance = new Map<string, PcLayerNode>();
  for (const sc of rawScenes) {
    const map = new Map<string, PcLayerNode>();
    if (sc.children?.length) {
      indexNamedPreferInstance(sc.children, map, true);
      for (const [k, hit] of map) {
        if (!allScenesByLowerPreferInstance.has(k)) {
          allScenesByLowerPreferInstance.set(k, hit);
        }
      }
    }
    const entry: PcSceneNameLookup = {
      sceneIndex: sc.sceneIndex,
      byLowerPreferInstance: map,
    };
    scenes.push(entry);
    if (typeof sc.sceneIndex === 'number' && !sceneByIndex.has(sc.sceneIndex)) {
      sceneByIndex.set(sc.sceneIndex, entry);
    }
  }

  const bookLevelByLower = new Map<string, PcLayerNode>();
  if (bookLevelElements.length > 0) {
    indexNamedPreferInstance(bookLevelElements, bookLevelByLower, false);
  }

  const index: PcTreeIndex = {
    byVirtId,
    bySourceId,
    scenes,
    sceneByIndex,
    allScenesByLowerPreferInstance,
    bookLevelByLower,
    topComponentByLower,
  };
  pcTreeIndexCache.set(tree, index);
  return index;
}

/**
 * Resolve a canvas/selection id (`virtId`, top-level `frame:N`, non-slot `sourceId`,
 * or runtime entity/instance name like `"boat"`) to its corresponding `PcLayerNode`.
 * Never walks by fragile child-index paths (`frame:0/1.2`).
 * Backed by an immutable `WeakMap<PcLayerTree, PcTreeIndex>` for O(1) lookups.
 */
export function resolvePcNodeByRuntimeId(
  tree: PcLayerTree | null | undefined,
  runtimeId: string | null | undefined,
  activeSceneIndex?: number | null,
): PcLayerNode | null {
  if (!tree || !runtimeId) return null;
  const idx = getPcTreeIndex(tree);

  // 1. Exact `virtId` lookup (primary canonical path for all Paperclip nodes, slots, and fallbacks)
  const exactVirt = idx.byVirtId.get(runtimeId);
  if (exactVirt) return exactVirt;

  // 2. Top-level artboard frame index (`frame:0`, `frame:1`, ...)
  const topFrame = /^frame:(\d+)$/.exec(runtimeId);
  if (topFrame) {
    return tree.nodes[Number(topFrame[1])] ?? null;
  }

  // 3. Fallback: exact non-slot, non-fallback `sourceId` (also stripping multi-screen `Frame::`
  //    prefix, hierarchical `instanceId/.../leafId` provenance paths, and `@N` suffixes)
  const directSource = idx.bySourceId.get(runtimeId);
  if (directSource) return directSource;

  const afterScope = runtimeId.includes('::')
    ? runtimeId.slice(runtimeId.indexOf('::') + 2)
    : runtimeId;
  const leafRuntimeId = afterScope.includes('/')
    ? afterScope.slice(afterScope.lastIndexOf('/') + 1)
    : afterScope;
  const strippedRuntimeId = leafRuntimeId.replace(/@\d+$/, '');
  if (strippedRuntimeId !== runtimeId) {
    const strippedSource = idx.bySourceId.get(strippedRuntimeId);
    if (strippedSource) return strippedSource;
  }

  // 4. Runtime entity-id fallback (e.g. Brushwork/scene-graph hosts report entity ids like `"boat"`
  //    or `"her"` which match the named instance/element inside the active `Scene` or top-level components).
  const needle = runtimeId.toLowerCase();
  if (idx.scenes.length > 0) {
    if (typeof activeSceneIndex === 'number') {
      const activeScene = idx.sceneByIndex.get(activeSceneIndex) ?? idx.scenes[activeSceneIndex];
      const hit = activeScene?.byLowerPreferInstance.get(needle);
      if (hit) return hit;
      const bookHit = idx.bookLevelByLower.get(needle);
      if (bookHit) return bookHit;
    } else {
      const hit = idx.allScenesByLowerPreferInstance.get(needle);
      if (hit) return hit;
      const bookHit = idx.bookLevelByLower.get(needle);
      if (bookHit) return bookHit;
    }
  }

  // 4b. Top-level component name match (or single non-scene tree fallback)
  return idx.topComponentByLower.get(needle) ?? null;
}

/**
 * Lightweight projection of top-level preview canvases/scenes from a `PcLayerTree`
 * without building full layer rows or component definition lists (used by `Stage.tsx`).
 */
export function projectPcPreviewCanvases(
  tree: PcLayerTree | null | undefined,
): Array<{ id: string; label: string; sceneIndex: number }> {
  if (!tree || tree.nodes.length === 0) return [];
  const out: Array<{ id: string; label: string; sceneIndex: number }> = [];
  for (const node of tree.nodes) {
    if (node.kind === 'scene') {
      out.push({ id: node.virtId, label: node.label, sceneIndex: node.sceneIndex ?? out.length });
    } else if (node.kind === 'component' && node.isDocumentRoot) {
      let hasChildScenes = false;
      for (const ch of node.children ?? []) {
        if (ch.kind === 'scene') {
          hasChildScenes = true;
          out.push({ id: ch.virtId, label: ch.label, sceneIndex: ch.sceneIndex ?? out.length });
        }
      }
      if (!hasChildScenes) {
        out.push({ id: node.virtId, label: node.label, sceneIndex: node.sceneIndex ?? out.length });
      }
    } else if (node.kind === 'component' && node.isPublic) {
      out.push({ id: node.virtId, label: node.label, sceneIndex: node.sceneIndex ?? out.length });
    }
  }
  return out;
}

/**
 * Normalize a runtime selection ID into the canonical Paperclip `virtId` expected by `/pc/inspect`.
 *
 * - Native multi-screen scoped shadow paths (`MobileBranchTree::instId/childId@0`) become dotted
 *   Paperclip shadow paths (`instId.childId`) so `/pc/inspect` returns `ownerInstanceSourceId`
 *   and caller-side `override` provenance.
 * - Mounted virtual sub-layers (`<mountVirtId>::<subLayerId>`) resolve to `<mountVirtId>` when
 *   the prefix matches a non-component mount/element node in `tree`.
 */
export function resolveScopedInspectVirtId(
  tree: PcLayerTree | null | undefined,
  rawId: string | null | undefined,
  activeSceneIndex?: number | null,
  mountPath?: readonly string[] | null,
): string | null {
  if (!rawId) return null;
  if (rawId.includes('::')) {
    const idx = rawId.indexOf('::');
    const prefix = rawId.slice(0, idx);
    const suffix = rawId.slice(idx + 2);
    const prefixNode = tree ? resolvePcNodeByRuntimeId(tree, prefix, activeSceneIndex) : null;
    const isMountVirtualLayer = Boolean(
      prefixNode &&
        prefixNode.kind !== 'component' &&
        (prefixNode.virtId === prefix || prefixNode.sourceId === prefix) &&
        !suffix.includes('/'),
    );
    if (isMountVirtualLayer) return prefix;
    const dotted = suffix
      .split('/')
      .filter(Boolean)
      .map((seg) => seg.replace(/@\d+$/, ''))
      .join('.');
    return dotted || suffix;
  }
  if (mountPath && mountPath.length > 0) {
    return mountPath[0]!;
  }
  if (rawId.includes('/')) {
    return rawId
      .split('/')
      .filter(Boolean)
      .map((seg) => seg.replace(/@\d+$/, ''))
      .join('.');
  }
  return rawId;
}

/**
 * Resolve a canonical `virtId` (used directly as the key in `stageRects` by `html-host`).
 */
export function findRuntimeIdForPcNode(
  tree: PcLayerTree | null | undefined,
  targetId: string | null | undefined,
  activeSceneIndex?: number | null,
): string | null {
  if (!tree || !targetId) return null;
  const resolved = resolvePcNodeByRuntimeId(tree, targetId, activeSceneIndex);
  return resolved?.virtId ?? targetId;
}

/**
 * Project a full `PcLayerTree` into a single flat list (used by tests and single-tree views).
 */
export function flattenPcLayerTree(
  tree: PcLayerTree,
  options: FlattenPcTreeOptions,
): LayerNode[] {
  const effectiveOpts: FlattenPcTreeOptions = {
    ...options,
    selectedEntityId: canonicalSelectionId(tree, options.selectedEntityId, options.activeSceneIndex),
    focusedEntityId: canonicalSelectionId(tree, options.focusedEntityId, options.activeSceneIndex),
  };
  const byId = new Map<string, LeftEntityItem>();
  for (const ent of effectiveOpts.entities) {
    byId.set(ent.id, ent);
  }
  const byUniqueNameLower = buildUniqueNameMap(effectiveOpts.entities);
  const allowNameMatch = byUniqueNameLower.size > 0;
  const claimedEntityIds = new Set<string>();
  const out: LayerNode[] = [];
  projectNodes(
    tree.nodes,
    0,
    null,
    effectiveOpts,
    byId,
    byUniqueNameLower,
    claimedEntityIds,
    allowNameMatch,
    out,
  );
  return out;
}

/**
 * Framer-style split projection:
 * - Unwraps `Book` / `Skin` document wrappers so Canvases sit cleanly at root level (`indent: 0`)
 *   in the `Layers` tab (only active Canvas expanded by default).
 * - Collects reusable `component` definitions into `components` for the `Components` tab and
 *   Framer-style Component Isolation drill-in view.
 */
export function splitPcLayerTree(
  tree: PcLayerTree,
  pcInterface: PcGraphInterface | null,
  rawOptions: FlattenPcTreeOptions,
): SplitPcLayerTreeResult {
  const options: FlattenPcTreeOptions = {
    ...rawOptions,
    selectedEntityId: canonicalSelectionId(tree, rawOptions.selectedEntityId, rawOptions.activeSceneIndex),
    focusedEntityId: canonicalSelectionId(tree, rawOptions.focusedEntityId, rawOptions.activeSceneIndex),
  };
  const byId = new Map<string, LeftEntityItem>();
  for (const ent of options.entities) {
    byId.set(ent.id, ent);
  }
  const byUniqueNameLower = buildUniqueNameMap(options.entities);
  const allowNameMatch = byUniqueNameLower.size > 0;
  const claimedEntityIds = new Set<string>();

  const ifaceByName = new Map(
    (pcInterface?.components ?? []).map((c) => [c.name, c]),
  );
  const usages = countComponentUsages(tree.nodes);

  const docWrappers = tree.nodes.filter(isDocumentWrapper);
  const reusableComponents = tree.nodes.filter(
    (n) => n.kind === 'component' && !isDocumentWrapper(n),
  );
  const nonComponentRoots = tree.nodes.filter((n) => n.kind !== 'component');

  const canvasLayers: LayerNode[] = [];
  const defaultCollapsedIds: string[] = [];
  const canvases: SplitPcLayerTreeResult['canvases'] = [];

  if (docWrappers.length > 0) {
    // Unwrap Book/Skin root so Canvases appear directly at indent 0
    for (const wrapper of docWrappers) {
      const children = wrapper.children ?? [];
      for (const ch of children) {
        if (ch.kind === 'scene' && typeof ch.sceneIndex === 'number') {
          canvases.push({
            id: ch.virtId,
            sourceId: ch.sourceId ?? ch.virtId,
            label: ch.label,
            sceneIndex: ch.sceneIndex,
          });
        }
      }
      projectNodes(
        children,
        0,
        null,
        options,
        byId,
        byUniqueNameLower,
        claimedEntityIds,
        allowNameMatch,
        canvasLayers,
        defaultCollapsedIds,
      );
    }
    if (nonComponentRoots.length > 0) {
      projectNodes(
        nonComponentRoots,
        0,
        null,
        options,
        byId,
        byUniqueNameLower,
        claimedEntityIds,
        allowNameMatch,
        canvasLayers,
        defaultCollapsedIds,
      );
    }
  } else {
    // HTML / component-first `.pc` files with no Book wrapper: show top-level nodes directly
    projectNodes(
      tree.nodes,
      0,
      null,
      options,
      byId,
      byUniqueNameLower,
      claimedEntityIds,
      allowNameMatch,
      canvasLayers,
      defaultCollapsedIds,
    );
  }

  const localNames = new Set(reusableComponents.map((c) => c.label));
  const components: LeftComponentDefinition[] = reusableComponents.map((comp) => {
    const iface = ifaceByName.get(comp.label);
    const slotNames = collectSlotNames(comp);
    const compLayers: LayerNode[] = [];
    projectNodes(
      [comp],
      0,
      null,
      options,
      byId,
      byUniqueNameLower,
      new Set<string>(),
      allowNameMatch,
      compLayers,
    );
    const graphUsages = pcInterface?.componentUsages?.[comp.label] ?? [];
    const localCount = usages.get(comp.label) ?? 0;
    return {
      id: comp.sourceId ?? comp.virtId,
      name: comp.label,
      tagType: comp.tagType ?? null,
      propCount: iface?.props?.length ?? 0,
      slotNames,
      usageCount: Math.max(localCount, graphUsages.length),
      hasScript: Boolean(comp.hasScript),
      isPublic: Boolean(comp.isPublic),
      scope: 'local',
      targetId: tree.target,
      docText: iface?.docText,
      file: iface?.file ?? tree.entry,
      usedIn: graphUsages.map((u) => ({
        file: u.file,
        inComponent: u.inComponent ?? null,
        line: u.line,
      })),
      layers: compLayers,
    };
  });

  // Also include ALL target-compatible public Global Components across the entire workspace AST!
  const seenGlobalKeys = new Set<string>();
  for (const ifaceComp of pcInterface?.components ?? []) {
    if (ifaceComp.file && ifaceComp.file === tree.entry) continue;
    if (ifaceComp.isPublic === false) continue;
    if (!isTargetCompatible(tree.target, ifaceComp.target)) continue;
    const globalKey = `${ifaceComp.file ?? 'lib'}::${ifaceComp.name}`;
    if (seenGlobalKeys.has(globalKey)) continue;
    seenGlobalKeys.add(globalKey);
    if (localNames.has(ifaceComp.name)) continue;
    const graphUsages = pcInterface?.componentUsages?.[ifaceComp.name] ?? [];
    components.push({
      id: `global:${ifaceComp.file ?? 'lib'}:${ifaceComp.name}`,
      name: ifaceComp.name,
      tagType: ifaceComp.rootTag ?? null,
      propCount: ifaceComp.props?.length ?? 0,
      slotNames: (ifaceComp.slots ?? []).map((s) => s.name),
      usageCount: graphUsages.length,
      isPublic: true,
      scope: 'global',
      targetId: ifaceComp.target ?? pcInterface?.target ?? tree.target,
      docText: ifaceComp.docText,
      file: ifaceComp.file,
      packageName: ifaceComp.package ?? undefined,
      readOnly: ifaceComp.readOnly ? true : undefined,
      usedIn: graphUsages.map((u) => ({
        file: u.file,
        inComponent: u.inComponent ?? null,
        line: u.line,
      })),
      layers: [],
    });
  }

  return {
    canvasLayers,
    components,
    defaultCollapsedIds,
    canvases,
  };
}

/**
 * For non-`.pc` engines (or offline mode) exposing multiple canvases/scenes, project each directly
 * as a top-level `scene` (Canvas) layer inside the unified Layers tree.
 */
export function buildFallbackSceneLayers(
  entities: LeftEntityItem[],
  scenes: VariantItem[],
  activeSceneIndex: number,
): LayerNode[] | null {
  if (scenes.length <= 1) return null;
  const out: LayerNode[] = [];
  scenes.forEach((scene, index) => {
    const isActive = Boolean(scene.active) || index === activeSceneIndex;
    const sceneLayerId = `scene:${scene.id}`;
    out.push({
      id: sceneLayerId,
      parentId: null,
      name: scene.label,
      kind: 'scene',
      tagType: null,
      badge: isActive ? 'Active' : null,
      sceneIndex: index,
      indent: 0,
      hasChildren: isActive && entities.length > 0,
      hidden: false,
      selected: false,
      focused: false,
      toggleable: false,
      focusable: false,
      deletable: false,
    });
    if (isActive) {
      for (const e of entities) {
        out.push({
          id: e.id,
          parentId: e.parentId ?? sceneLayerId,
          name: e.name,
          kind: e.kind ?? (e.renderMode === 'plane' ? 'plane' : 'entity'),
          badge: e.badge ?? (e.renderMode === 'plane' ? 'Plane' : null),
          color: e.color,
          indent: (e.indent ?? 0) + 1,
          hasChildren: e.hasChildren,
          hidden: e.hidden,
          selected: e.selected,
          focused: e.focused,
          toggleable: true,
          focusable: true,
          deletable: true,
        });
      }
    }
  });
  return out;
}

/** Returns true if `candidateDescendantId` equals `ancestorId` or has `ancestorId` in its parent chain. */
export function isDescendantLayer(
  layers: ReadonlyArray<Pick<LayerNode, 'id' | 'parentId'>>,
  candidateDescendantId: string,
  ancestorId: string,
): boolean {
  if (candidateDescendantId === ancestorId) return true;
  const byId = new Map<string, string | null>();
  for (const l of layers) {
    byId.set(l.id, l.parentId ?? null);
  }
  let cur: string | null = byId.get(candidateDescendantId) ?? null;
  const seen = new Set<string>();
  while (cur && !seen.has(cur)) {
    if (cur === ancestorId) return true;
    seen.add(cur);
    cur = byId.get(cur) ?? null;
  }
  return false;
}

/** Collect target-compatible (and mountable cross-target) reusable Paperclip components from the live AST tree and workspace interface. */
export function listAvailableComponents(
  tree: PcLayerTree | null,
  pcInterface: PcGraphInterface | null,
  acceptsChildTargets?: readonly string[],
): AvailableComponentOption[] {
  const activeTarget = tree?.target ?? pcInterface?.target ?? 'any';
  const byName = new Map<string, AvailableComponentOption>();

  for (const comp of [
    ...(pcInterface?.components ?? []),
    ...(pcInterface?.mountableComponents ?? []),
  ]) {
    const sameTarget = isTargetCompatible(activeTarget, comp.target);
    const mountableCrossTarget =
      !sameTarget &&
      Boolean(comp.isPublic) &&
      (Boolean(pcInterface?.mountableComponents?.includes(comp)) ||
        isTargetCompatible(activeTarget, comp.target, acceptsChildTargets));
    if (!sameTarget && !mountableCrossTarget) continue;
    if (sameTarget && comp.isDocumentRoot) continue;
    const isLocal = Boolean(tree?.entry && comp.file === tree.entry);
    const existing = byName.get(comp.name);
    if (existing && !isLocal) continue;
    byName.set(comp.name, {
      name: comp.name,
      label: comp.label ?? comp.name,
      propCount: comp.props?.length ?? 0,
      slotCount: comp.slots?.length ?? 0,
      sourceId: comp.rootSourceId ?? undefined,
      isPublic: comp.isPublic,
      file: comp.file,
      target: comp.target,
      package: comp.package ?? null,
      readOnly: Boolean(comp.readOnly),
      isCrossTargetMount: mountableCrossTarget,
    });
  }

  for (const node of tree?.nodes ?? []) {
    if (node.kind !== 'component') continue;
    if (node.isDocumentRoot) continue;
    const slotCount = collectSlotNames(node).length;
    const existing = byName.get(node.label);
    if (existing) {
      existing.sourceId = existing.sourceId ?? node.sourceId ?? undefined;
      existing.isPublic = existing.isPublic ?? node.isPublic;
      existing.slotCount = Math.max(existing.slotCount ?? 0, slotCount);
    } else {
      byName.set(node.label, {
        name: node.label,
        label: node.label,
        propCount: 0,
        slotCount,
        sourceId: node.sourceId ?? undefined,
        isPublic: node.isPublic,
      });
    }
  }

  return [...byName.values()].sort((a, b) => {
    if (Boolean(a.isPublic) !== Boolean(b.isPublic)) return a.isPublic ? -1 : 1;
    return a.label.localeCompare(b.label);
  });
}

/**
 * Merge dynamic engine-emitted virtual sub-layers (e.g. internal layers of an imported Lottie,
 * Rive, SVG, or 3D asset) beneath their owning `.pc` AST host layer in the Left Panel.
 */
export function mergeRuntimeVirtualLayers(
  astLayers: LayerNode[],
  runtimeLayers: LayerNode[],
  selectedEntityId?: string | null,
  hiddenLayerTags?: readonly string[],
): LayerNode[] {
  if (!runtimeLayers || runtimeLayers.length === 0) return astLayers;
  const hiddenTagSet =
    hiddenLayerTags && hiddenLayerTags.length > 0
      ? new Set(hiddenLayerTags.map((t) => t.trim().toLowerCase()).filter(Boolean))
      : null;
  const existingIds = new Set(astLayers.map((l) => l.id));
  const seenRuntimeIds = new Set<string>();
  const byParent = new Map<string, LayerNode[]>();
  const orphanVirtuals: LayerNode[] = [];

  for (const raw of runtimeLayers) {
    if (!raw || !raw.id || existingIds.has(raw.id) || seenRuntimeIds.has(raw.id)) continue;
    seenRuntimeIds.add(raw.id);
    const item: LayerNode = {
      ...raw,
      virtual: raw.virtual ?? true,
      selected: selectedEntityId ? raw.id === selectedEntityId : Boolean(raw.selected),
    };
    const pid = item.parentId ?? null;
    if (pid && pid !== item.id) {
      let bucket = byParent.get(pid);
      if (!bucket) {
        bucket = [];
        byParent.set(pid, bucket);
      }
      bucket.push(item);
    } else {
      orphanVirtuals.push(item);
    }
  }

  if (byParent.size === 0 && orphanVirtuals.length === 0) return astLayers;

  const matchedParents = new Set<string>();
  const emittedVirtualIds = new Set<string>();
  const out: LayerNode[] = [];

  const emitVirtualBranch = (
    items: LayerNode[],
    resolvedParentId: string | null,
    depth: number,
  ) => {
    for (const ch of items) {
      if (emittedVirtualIds.has(ch.id)) continue;
      emittedVirtualIds.add(ch.id);
      const nested = byParent.get(ch.id);
      const hasNested = Boolean(nested && nested.length > 0 && !matchedParents.has(ch.id));
      out.push({
        ...ch,
        parentId: resolvedParentId,
        indent: depth,
        ...(hasNested ? { hasChildren: true } : {}),
      });
      if (hasNested && nested) {
        matchedParents.add(ch.id);
        emitVirtualBranch(nested, ch.id, depth + 1);
      }
    }
  };

  for (const row of astLayers) {
    if (hiddenTagSet && !row.virtual && row.kind === 'element') {
      const rowTag = (row.tagType ?? row.name ?? '').trim().toLowerCase();
      const isRowSelected =
        Boolean(selectedEntityId) &&
        (row.id === selectedEntityId ||
          row.sourceId === selectedEntityId ||
          row.virtId === selectedEntityId);
      if (!isRowSelected && hiddenTagSet.has(rowTag)) {
        continue;
      }
    }
    const candidateKeys = [row.id, row.sourceId, row.virtId].filter(
      (k): k is string => Boolean(k),
    );
    let children: LayerNode[] | null = null;
    let matchedKey: string | null = null;
    for (const key of candidateKeys) {
      const bucket = byParent.get(key);
      if (bucket && bucket.length > 0 && !matchedParents.has(key)) {
        children = bucket;
        matchedKey = key;
        break;
      }
    }
    if (children && matchedKey) {
      matchedParents.add(matchedKey);
      out.push({ ...row, hasChildren: true });
      emitVirtualBranch(children, row.id, (row.indent ?? 0) + 1);
    } else {
      out.push(row);
    }
  }

  for (const [key, bucket] of byParent.entries()) {
    if (matchedParents.has(key)) continue;
    matchedParents.add(key);
    emitVirtualBranch(bucket, key, 0);
  }
  emitVirtualBranch(orphanVirtuals, null, 0);
  return out;
}

export interface HistoryElementTarget {
  file: string;
  elementId: string;
  rectKey: string;
  label: string;
}

/**
 * Resolve any selected `PcLayerNode` (including top-level `component` nodes like
 * `PulseIosHomeScreen` or literal `text` leaves) into a concrete render-element target for
 * Element-Scoped Time Machine so no selectable node in Layers or Stage ever reports empty history.
 */
export function resolveHistoryElementTarget(
  tree: PcLayerTree | null | undefined,
  selectedEntityId: string | null | undefined,
  fallbackFile?: string | null,
  activeSceneIndex?: number | null,
): HistoryElementTarget | null {
  if (!tree || !selectedEntityId) return null;
  const file = tree.entry ?? fallbackFile ?? null;
  if (!file) return null;

  // Deterministic hierarchical instance provenance (`instanceId/leafId`, `Frame::instanceId/leafId`,
  // or HTML deep-selected `instanceId.leafId`): when a deep-selected shadow child inside a component
  // instance enters History Mode, map concretely to the owning call-site instance in the active screen
  // — zero positional `@0/@1` guessing or template bleed across sibling instances!
  const scopeIdx = selectedEntityId.indexOf('::');
  const scopePrefix = scopeIdx >= 0 ? selectedEntityId.slice(0, scopeIdx + 2) : '';
  const unscopedId = scopeIdx >= 0 ? selectedEntityId.slice(scopeIdx + 2) : selectedEntityId;
  const shadowSepIdx = unscopedId.includes('/')
    ? unscopedId.indexOf('/')
    : unscopedId.includes('.')
      ? unscopedId.indexOf('.')
      : -1;
  if (shadowSepIdx > 0) {
    const owningInstanceId = unscopedId.slice(0, shadowSepIdx);
    const owningNode = resolvePcNodeByRuntimeId(tree, owningInstanceId, activeSceneIndex);
    if (
      owningNode &&
      owningNode.kind === 'instance' &&
      owningNode.sourceId &&
      !owningNode.sourceId.startsWith('comp:')
    ) {
      return {
        file,
        elementId: owningNode.sourceId,
        rectKey: `${scopePrefix}${owningInstanceId}`,
        label: owningNode.label || owningNode.componentRef || owningNode.tagType || 'Instance',
      };
    }
  }

  const resolved = resolvePcNodeByRuntimeId(tree, selectedEntityId, activeSceneIndex);
  if (!resolved) return null;

  const findPath = (
    nodes: PcLayerNode[],
    target: PcLayerNode,
    acc: PcLayerNode[],
  ): PcLayerNode[] | null => {
    for (const n of nodes) {
      const next = [...acc, n];
      if (n === target) return next;
      if (n.children?.length) {
        const hit = findPath(n.children, target, next);
        if (hit) return hit;
      }
    }
    return null;
  };

  let targetNode: PcLayerNode | null = resolved;
  const friendlyLabel =
    resolved.label || resolved.componentRef || resolved.tagType || 'Element';

  if (targetNode.kind === 'component' || targetNode.sourceId?.startsWith('comp:')) {
    // In `pc-tree`, a `component` node's `virtId` IS already the component's root render element ID
    // (e.g. `PulseIosHomeScreen` -> `VStack#c30b8413-0`), while `sourceId` is the `ComponentDecl` ID
    // and `children[0]` is its first inner child (e.g. the title bar). Always target `virtId` first!
    const rootElementId =
      targetNode.virtId && !targetNode.virtId.startsWith('comp:')
        ? targetNode.virtId
        : targetNode.sourceId;
    if (!rootElementId || rootElementId.startsWith('comp:')) return null;
    return {
      file,
      elementId: rootElementId,
      rectKey: rootElementId,
      label: friendlyLabel,
    };
  } else if (targetNode.kind !== 'element' && targetNode.kind !== 'instance') {
    const chain = findPath(tree.nodes, targetNode, []);
    const parentEl = chain
      ?.slice(0, -1)
      .reverse()
      .find((c) => (c.kind === 'element' || c.kind === 'instance') && Boolean(c.sourceId));
    if (parentEl) {
      targetNode = parentEl;
    }
  }

  if (!targetNode?.sourceId || targetNode.sourceId.startsWith('comp:')) return null;
  // Preserve any legacy `@N` disambiguator when walking up from a non-element leaf (e.g. text -> Text)
  const atSuffixMatch = /(@\d+)$/.exec(unscopedId);
  const atSuffix = atSuffixMatch ? atSuffixMatch[1] : '';
  const baseKey = targetNode.virtId ?? targetNode.sourceId;
  const rectKey =
    targetNode === resolved
      ? selectedEntityId ?? baseKey
      : `${scopePrefix}${baseKey}${atSuffix}`;
  return {
    file,
    elementId: targetNode.sourceId,
    rectKey,
    label: friendlyLabel,
  };
}
