/**
 * Pure planning helpers for inserting new elements into the active `.pc` document from Studio's
 * Layers `Add layer (+) → Add Element` menu and the stage `Container` / `Text` canvas tools (T72).
 *
 * Wire facts these helpers rely on (`libs/rust/paperclip/src/tree.rs` + `mutate.rs`):
 * - `insertChildElement.parentId` must resolve to an AST *element* (`find_element_mut`). Component
 *   declaration ids (`comp.id`), slot ids and text ids never match, and a single unmatched op
 *   rejects the whole `pc.mutate` batch.
 * - Component rows carry `virtId = render.id` (their render-root element) and `sourceId = comp.id`,
 *   so the element to insert into is the row's `virtId`, never its `sourceId`.
 * - Every `pc.mutate` batch re-parses the file and parser ids are deterministic hashes, so ids chosen
 *   client-side only live inside the batch. The element `name` survives serialization
 *   (`div <name> { ... }`) and is what post-refresh auto-select keys on.
 */
import type {
  Box,
  CanvasToolGesture,
  DropPlacement,
  RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import { resolvePcNodeByRuntimeId } from './pcLayerTree.ts';
import type { PcLayerNode, PcLayerTree, PcMutationOp } from './types.ts';

/** Identifies a freshly inserted node so it can be auto-selected once the layer tree refreshes. */
export type PcInsertSelection = {
  /** Unique element name assigned to the inserted node (survives serialize + reparse). */
  name: string;
  /** Client-side element id (only meaningful inside the mutation batch). */
  id?: string;
  /** `.pc` file that owns the inserted node. */
  file?: string | null;
};

export type PcInsertParent = {
  /** AST element id accepted by `insertChildElement.parentId`. */
  parentId: string;
  /** Layer-tree node that will own the inserted child. */
  container: PcLayerNode;
  /** Insert directly after the anchor when the anchor is a direct child of `container`. */
  index?: number;
};

export type PcInsertPlan = {
  ops: PcMutationOp[];
  label: string;
  select: PcInsertSelection | null;
};

export type ResolvePcInsertParentOptions = {
  sceneIndex?: number | null;
  /** `.pc` file the mutation targets; nodes owned by any other file are never chosen. */
  editableFile?: string | null;
  /** Active component scope root (`virtId`/`sourceId`); containers outside it are never chosen. */
  scopeRootId?: string | null;
  /** When no candidate resolves, fall back to scope root / active scene / first root. Default `true`. */
  fallback?: boolean;
};

type InsertElementOp = Extract<PcMutationOp, { op: 'insertChildElement' }>;

export function normalizePcFilePath(path: string): string {
  return path.replace(/^\/+/, '').replace(/^pc\//, '');
}

function walkPcNodes(nodes: readonly PcLayerNode[], visit: (node: PcLayerNode) => void) {
  for (const n of nodes) {
    visit(n);
    if (n.children?.length) walkPcNodes(n.children, visit);
  }
}

function indexPcParents(tree: PcLayerTree): Map<PcLayerNode, PcLayerNode | null> {
  const parents = new Map<PcLayerNode, PcLayerNode | null>();
  const walk = (nodes: readonly PcLayerNode[], parent: PcLayerNode | null) => {
    for (const n of nodes) {
      parents.set(n, parent);
      if (n.children?.length) walk(n.children, n);
    }
  };
  walk(tree.nodes, null);
  return parents;
}

/** Text wrappers (`p title { text "Hi" }`) render as a single Layers text row and act as leaves. */
function isTextLeafElement(node: PcLayerNode): boolean {
  const children = node.children ?? [];
  return (
    children.length === 1 &&
    children[0]!.kind === 'text' &&
    (children[0]!.children?.length ?? 0) === 0
  );
}

/**
 * Tags that can never host children: cross-target `Mount` hosts plus void/replaced elements
 * (children would be dropped or produce invalid markup).
 */
const NON_CONTAINER_TAGS = new Set([
  'mount', 'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta',
  'param', 'source', 'track', 'wbr', 'textarea', 'select', 'iframe', 'video', 'audio',
  'canvas', 'svg',
]);

/**
 * Strict (non-climbing) variant for explicit drop owners: the element id `id` itself accepts
 * children, or `null`. Component rows resolve to their render root, never `comp.id`.
 */
export function resolvePcOwnerElementId(
  tree: PcLayerTree | null | undefined,
  ids: ReadonlyArray<string | null | undefined>,
  options: { sceneIndex?: number | null; editableFile?: string | null } = {},
): string | null {
  if (!tree) return null;
  const file = options.editableFile ? normalizePcFilePath(options.editableFile) : null;
  for (const id of ids) {
    if (!id) continue;
    const node = resolvePcNodeByRuntimeId(tree, id, options.sceneIndex);
    if (!node) continue;
    if (file && node.sourceFile && normalizePcFilePath(node.sourceFile) !== file) return null;
    return pcInsertParentIdFor(node);
  }
  return null;
}

/**
 * AST element id a new child can be inserted into for `node`, or `null` when `node` is not a
 * container (text, slot, insert, instance, fallback preview, `Mount`, document root, ...).
 */
export function pcInsertParentIdFor(node: PcLayerNode): string | null {
  if (node.isFallbackPreview || node.isCycle) return null;
  if (node.kind === 'element' || node.kind === 'scene') {
    if (!node.sourceId || isTextLeafElement(node)) return null;
    if (node.kind === 'element' && NON_CONTAINER_TAGS.has((node.tagType ?? node.label).toLowerCase())) {
      return null;
    }
    return node.sourceId;
  }
  if (node.kind === 'component') {
    // Instance render roots expose slot rows instead of element children; document roots
    // (`Book`/`Skin`) delegate to their active scene.
    if (node.componentRef || node.isDocumentRoot) return null;
    if (!node.sourceId || node.virtId === node.sourceId) return null;
    return node.virtId;
  }
  return null;
}

function pickScene(nodes: readonly PcLayerNode[], sceneIndex?: number | null): PcLayerNode | null {
  const scenes: PcLayerNode[] = [];
  const collect = (list: readonly PcLayerNode[]) => {
    for (const n of list) {
      if (n.isFallbackPreview) continue;
      if (n.kind === 'scene') {
        scenes.push(n);
      } else if (n.kind === 'component' && n.isDocumentRoot && n.children?.length) {
        collect(n.children);
      }
    }
  };
  collect(nodes);
  if (scenes.length === 0) return null;
  return (
    (typeof sceneIndex === 'number' ? scenes.find((s) => s.sceneIndex === sceneIndex) : null) ??
    scenes[0]!
  );
}

/**
 * Resolve where a new element should be inserted for the first candidate id (selection, hit-test
 * path, ...) that maps into `tree`: the candidate itself when it is an editable container,
 * otherwise its nearest editable container ancestor (inserting right after the climbed-from child).
 */
export function resolvePcInsertParent(
  tree: PcLayerTree | null | undefined,
  candidateIds: ReadonlyArray<string | null | undefined>,
  options: ResolvePcInsertParentOptions = {},
): PcInsertParent | null {
  if (!tree || tree.nodes.length === 0) return null;
  const parents = indexPcParents(tree);
  const editableFile = options.editableFile ? normalizePcFilePath(options.editableFile) : null;
  const scopeRoot = options.scopeRootId
    ? resolvePcNodeByRuntimeId(tree, options.scopeRootId, options.sceneIndex)
    : null;
  // Never guess outside an active scope we cannot locate in this tree.
  if (options.scopeRootId && !scopeRoot) return null;

  const isEditable = (node: PcLayerNode) =>
    !node.isFallbackPreview &&
    (!editableFile || !node.sourceFile || normalizePcFilePath(node.sourceFile) === editableFile);
  const isWithinScope = (node: PcLayerNode) => {
    if (!scopeRoot) return true;
    for (let cur: PcLayerNode | null = node; cur; cur = parents.get(cur) ?? null) {
      if (cur === scopeRoot) return true;
    }
    return false;
  };
  const asContainer = (node: PcLayerNode, anchor: PcLayerNode | null): PcInsertParent | null => {
    if (!isEditable(node) || !isWithinScope(node)) return null;
    if (node.kind === 'component' && node.isDocumentRoot) {
      const scene = pickScene(node.children ?? [], options.sceneIndex);
      return scene ? asContainer(scene, null) : null;
    }
    const parentId = pcInsertParentIdFor(node);
    if (!parentId) return null;
    const idx = anchor ? (node.children ?? []).indexOf(anchor) : -1;
    return { parentId, container: node, ...(idx >= 0 ? { index: idx + 1 } : {}) };
  };

  for (const raw of candidateIds) {
    if (!raw) continue;
    const hit = resolvePcNodeByRuntimeId(tree, raw, options.sceneIndex);
    if (!hit) continue;
    let anchor: PcLayerNode | null = null;
    for (let cur: PcLayerNode | null = hit; cur; cur = parents.get(cur) ?? null) {
      const found = asContainer(cur, anchor);
      if (found) return found;
      if (scopeRoot && cur === scopeRoot) break;
      anchor = cur;
    }
  }

  if (options.fallback === false) return null;
  if (scopeRoot) return asContainer(scopeRoot, null);
  const scene = pickScene(tree.nodes, options.sceneIndex);
  const sceneParent = scene ? asContainer(scene, null) : null;
  if (sceneParent) return sceneParent;
  for (const n of tree.nodes) {
    const found = asContainer(n, null);
    if (found) return found;
  }
  return null;
}

function toIdentifierBase(raw: string, fallback: string): string {
  const clean = raw.replace(/[^A-Za-z0-9_]+/g, '');
  const base = clean && /^[A-Za-z]/.test(clean) ? clean : fallback;
  return base.charAt(0).toLowerCase() + base.slice(1);
}

/** Next free `<base><n>` element name (case-insensitive against every label in `tree`). */
export function uniquePcElementName(tree: PcLayerTree | null | undefined, base: string): string {
  const taken = new Set<string>();
  if (tree) walkPcNodes(tree.nodes, (n) => taken.add(n.label.toLowerCase()));
  const stem = toIdentifierBase(base, 'element');
  for (let i = 1; ; i += 1) {
    const candidate = `${stem}${i}`;
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
}

/** Next free `<Base><n>` top-level component name (mirrors Rust `unique_component_name`). */
export function uniquePcComponentName(tree: PcLayerTree | null | undefined, base: string): string {
  const taken = new Set<string>();
  for (const n of tree?.nodes ?? []) {
    if (n.kind === 'component') taken.add(n.label);
  }
  const clean = base.replace(/[^A-Za-z0-9]+/g, '');
  const stem = clean && /^[A-Za-z]/.test(clean) ? clean[0]!.toUpperCase() + clean.slice(1) : 'Frame';
  for (let i = 1; ; i += 1) {
    const candidate = `${stem}${i}`;
    if (!taken.has(candidate)) return candidate;
  }
}

/**
 * Layers `Add Element`: one `insertChildElement` into the selected container (or the nearest
 * container above a selected text/instance/slot leaf), named uniquely so it can be auto-selected.
 */
export function planLayerElementInsert(input: {
  tree: PcLayerTree | null | undefined;
  tag: string;
  candidateIds: ReadonlyArray<string | null | undefined>;
  sceneIndex?: number | null;
  editableFile?: string | null;
  scopeRootId?: string | null;
}): PcInsertPlan | null {
  const tag = input.tag.trim();
  if (!input.tree || !tag) return null;
  const parent = resolvePcInsertParent(input.tree, input.candidateIds, {
    sceneIndex: input.sceneIndex,
    editableFile: input.editableFile,
    scopeRootId: input.scopeRootId,
  });
  if (!parent) return null;
  const name = uniquePcElementName(input.tree, tag);
  const op: InsertElementOp = {
    op: 'insertChildElement',
    parentId: parent.parentId,
    ...(parent.index !== undefined ? { index: parent.index } : {}),
    element: { id: name, tag, name, args: [], styles: [], overrides: [], children: [] },
  };
  return {
    ops: [op],
    label: `Add ${tag}`,
    select: { name, id: name, file: input.editableFile ?? input.tree.entry },
  };
}

type InsertElement = InsertElementOp['element'];

export type ComponentDropInput = {
  tree: PcLayerTree | null | undefined;
  source: { name: string; target: string };
  /** Explicit drop placement, or `null` to insert relative to `candidateIds` (Layers menu). */
  placement: DropPlacement | null;
  crossMount: boolean;
  /** `resolveComponentInsertPlan` result for inline drops (`null` for cross-target mounts). */
  insertPlan: { tag: string; namespace?: string | null; ensureImport?: PcMutationOp | null } | null;
  /** Selection / panel ids used when the placement carries no usable owner. */
  candidateIds?: ReadonlyArray<string | null | undefined>;
  selectedId?: string | null;
  sceneIndex?: number | null;
  editableFile?: string | null;
  scopeRootId?: string | null;
};

/**
 * Component / `<Mount>` insertion (stage drops + Layers `Insert component`): resolves a real host
 * ELEMENT (component rows → render root, leaves/void tags → nearest container) and emits one
 * batch with a uniquely named node so it can be auto-selected and undone in one step.
 */
export function planComponentDropOps(input: ComponentDropInput): PcInsertPlan | null {
  const { tree, source, placement } = input;
  if (!tree) return null;
  const opts = {
    sceneIndex: input.sceneIndex,
    editableFile: input.editableFile,
    scopeRootId: input.scopeRootId,
  };
  const name = uniquePcElementName(tree, source.name);
  const element: InsertElement = input.crossMount
    ? {
        id: name,
        tag: 'Mount',
        name,
        args: [
          ['target', { kind: 'str', value: source.target }],
          ['component', { kind: 'str', value: source.name }],
        ],
        styles: [],
        overrides: [],
        children: [],
      }
    : {
        id: name,
        ...(input.insertPlan?.namespace ? { namespace: input.insertPlan.namespace } : {}),
        tag: input.insertPlan?.tag ?? source.name,
        name,
        args: [],
        styles: [],
        overrides: [],
        children: [],
      };
  const ownerIds = (ref: { virtId?: string; sourceId?: string; runtimeId: string }) => [
    ref.virtId,
    ref.sourceId,
    ref.runtimeId,
  ];

  const body: PcMutationOp[] = [];
  let label = `Drop ${source.name}`;
  if (placement?.kind === 'inside' && placement.slot) {
    const owner = ownerIds(placement.owner)
      .map((id) => (id ? resolvePcNodeByRuntimeId(tree, id, input.sceneIndex) : null))
      .find(Boolean);
    const file = opts.editableFile ? normalizePcFilePath(opts.editableFile) : null;
    if (
      !owner ||
      owner.kind !== 'instance' ||
      !owner.sourceId ||
      owner.isFallbackPreview ||
      (file && owner.sourceFile && normalizePcFilePath(owner.sourceFile) !== file)
    ) {
      return null;
    }
    body.push({ op: 'insertIntoSlot', instanceId: owner.sourceId, slotName: placement.slot, element });
    label = `Drop ${source.name} into slot "${placement.slot}"`;
  } else if (placement?.kind === 'before' || placement?.kind === 'after') {
    const strict = resolvePcOwnerElementId(tree, ownerIds(placement.owner), opts);
    if (strict) {
      body.push(
        { op: 'insertChildElement', parentId: strict, element },
        { op: 'moveNode', nodeId: name, targetId: placement.siblingSourceId, position: placement.kind },
      );
    } else {
      const host = resolvePcInsertParent(tree, ownerIds(placement.owner), { ...opts, fallback: false });
      if (!host) return null;
      body.push(insertOp(host, element));
    }
  } else {
    const ids =
      placement?.kind === 'inside'
        ? ownerIds(placement.owner)
        : (input.candidateIds ?? [input.selectedId]);
    const host = resolvePcInsertParent(tree, ids, {
      ...opts,
      fallback: placement?.kind !== 'inside',
    });
    if (!host) return null;
    body.push(insertOp(host, element));
  }

  const ops: PcMutationOp[] = [];
  if (input.insertPlan?.ensureImport) ops.push(input.insertPlan.ensureImport);
  ops.push(...body);
  if (input.crossMount) {
    ops.push(
      { op: 'setElementStyleDecl', elementId: name, property: 'width', value: px(320) },
      { op: 'setElementStyleDecl', elementId: name, property: 'height', value: px(180) },
    );
  }
  return { ops, label, select: { name, id: name, file: input.editableFile ?? tree.entry } };
}

function px(value: number) {
  return { kind: 'measurement' as const, value: { value, unit: 'px' } };
}

function insertOp(host: PcInsertParent, element: InsertElement): InsertElementOp {
  return {
    op: 'insertChildElement',
    parentId: host.parentId,
    ...(host.index !== undefined ? { index: host.index } : {}),
    element,
  };
}

export type CanvasToolInsertInput = {
  plugin: Pick<RenderEnginePlugin, 'buildToolGestureOps' | 'capabilities'>;
  targetId: string;
  gesture: CanvasToolGesture;
  tree: PcLayerTree | null | undefined;
  /** Hit-test candidates under the gesture start (deepest first), or the selection when untested. */
  candidateIds: ReadonlyArray<string | null | undefined>;
  sceneIndex?: number | null;
  editableFile?: string | null;
  scopeRootId?: string | null;
  scopeLabel?: string;
  /**
   * World-px rect of the drawn gesture. When set and no candidate resolves to an editable
   * container (blank canvas), a new top-level `@frame` component is created to hold the element.
   */
  newFrameBox?: Box | null;
};

/**
 * Stage `Container` / `Text` tools: resolve the hit container (or a new top-level frame on blank
 * canvas), then delegate element construction to the engine plugin's `buildToolGestureOps` so the
 * whole insertion commits as ONE `pc.mutate` batch (one history entry → one-step undo).
 */
export function planCanvasToolInsert(input: CanvasToolInsertInput): PcInsertPlan | null {
  const { plugin, tree } = input;
  if (!plugin.buildToolGestureOps || !tree) return null;
  const resolveOpts = {
    sceneIndex: input.sceneIndex,
    editableFile: input.editableFile,
    scopeRootId: input.scopeRootId,
  };
  const hit = resolvePcInsertParent(tree, input.candidateIds, { ...resolveOpts, fallback: false });
  let parentId = hit?.parentId ?? null;
  const index = hit?.index;
  const prefix: PcMutationOp[] = [];
  let frameName: string | null = null;

  if (!hit) {
    const box = input.newFrameBox;
    if (box && !input.scopeRootId) {
      frameName = uniquePcComponentName(tree, 'Frame');
      prefix.push(
        {
          op: 'createComponent',
          name: frameName,
          isPublic: true,
          rootTag: plugin.capabilities?.defaultElementTag ?? 'div',
        },
        {
          op: 'setFrameBounds',
          targetId: frameName,
          x: Math.round(box.x),
          y: Math.round(box.y),
          width: Math.max(80, Math.round(box.width)),
          height: Math.max(48, Math.round(box.height)),
        },
      );
      // Rust `CreateComponent` assigns this render-root id inside the same staged batch.
      parentId = `el:${frameName}:root`;
    } else {
      parentId = resolvePcInsertParent(tree, [], resolveOpts)?.parentId ?? null;
    }
  }
  if (!parentId) return null;

  const plan = plugin.buildToolGestureOps(input.gesture, {
    targetId: input.targetId,
    parentId,
    ...(typeof input.sceneIndex === 'number' ? { sceneIndex: input.sceneIndex } : {}),
    ...(input.scopeLabel ? { scopeLabel: input.scopeLabel } : {}),
  });
  if (!plan || plan.ops.length === 0) return null;

  let inserted: InsertElementOp | null = null;
  const ops = plan.ops.map((raw) => {
    const op = raw as unknown as PcMutationOp;
    if (!inserted && op.op === 'insertChildElement' && op.parentId === parentId) {
      inserted = index !== undefined && op.index === undefined ? { ...op, index } : op;
      return inserted;
    }
    return op;
  });
  const insertedEl = (inserted as InsertElementOp | null)?.element;
  return {
    ops: [...prefix, ...ops],
    label: frameName ? `${plan.label} in ${frameName}` : plan.label,
    select: insertedEl?.name
      ? { name: insertedEl.name, id: insertedEl.id, file: input.editableFile ?? tree.entry }
      : null,
  };
}

/** Find the inserted node in a refreshed tree by its (unique) name or batch id. */
export function findInsertedPcNode(
  tree: PcLayerTree | null | undefined,
  select: PcInsertSelection,
): PcLayerNode | null {
  if (!tree) return null;
  const file = select.file ? normalizePcFilePath(select.file) : null;
  const find = (nodes: readonly PcLayerNode[]): PcLayerNode | null => {
    for (const n of nodes) {
      if (
        !n.isFallbackPreview &&
        (n.kind === 'element' || n.kind === 'scene' || n.kind === 'instance') &&
        (!file || !n.sourceFile || normalizePcFilePath(n.sourceFile) === file) &&
        ((select.id && n.sourceId === select.id) || n.label === select.name)
      ) {
        return n;
      }
      if (n.children?.length) {
        const hit = find(n.children);
        if (hit) return hit;
      }
    }
    return null;
  };
  return find(tree.nodes);
}

export type WaitForPcNodeOptions = {
  timeoutMs?: number;
  intervalMs?: number;
  /** Injectable scheduler (tests); defaults to `setTimeout`. */
  schedule?: (cb: () => void, ms: number) => void;
};

/**
 * Resolve once the live layer tree (pushed asynchronously after `pc.mutate` commits) contains the
 * inserted node, or `null` after `timeoutMs`.
 */
export function waitForPcNode(
  readTree: () => PcLayerTree | null | undefined,
  select: PcInsertSelection,
  options: WaitForPcNodeOptions = {},
): Promise<PcLayerNode | null> {
  const intervalMs = Math.max(1, options.intervalMs ?? 50);
  const maxAttempts = Math.ceil((options.timeoutMs ?? 4000) / intervalMs);
  const schedule =
    options.schedule ??
    ((cb: () => void, ms: number) => {
      setTimeout(cb, ms);
    });
  return new Promise((resolve) => {
    let attempts = 0;
    let lastTree: PcLayerTree | null | undefined;
    const tick = () => {
      const tree = readTree();
      if (tree && tree !== lastTree) {
        lastTree = tree;
        const hit = findInsertedPcNode(tree, select);
        if (hit) {
          resolve(hit);
          return;
        }
      }
      if (attempts >= maxAttempts) {
        resolve(null);
        return;
      }
      attempts += 1;
      schedule(tick, intervalMs);
    };
    tick();
  });
}
