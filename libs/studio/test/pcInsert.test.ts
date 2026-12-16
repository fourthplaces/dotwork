import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { htmlEnginePlugin } from '@dotwork/html-host';
import type { CanvasToolGesture, NodeRef } from '@dotwork/stage-protocol';
import type { StudioRuntime } from '../src/studio/studioRuntime.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createPcActions } from '../src/session/pcActions.ts';
import {
  findInsertedPcNode,
  planCanvasToolInsert,
  planComponentDropOps,
  planLayerElementInsert,
  resolvePcInsertParent,
  waitForPcNode,
} from '../src/session/pcInsert.ts';
import type {
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  StudioSessionSnapshot,
} from '../src/session/types.ts';

type InsertOp = Extract<PcMutationOp, { op: 'insertChildElement' }>;
type StyleOp = Extract<PcMutationOp, { op: 'setElementStyleDecl' }>;

const FILE = 'previews/landing-demo.pc';

/**
 * Mirrors `paperclip::tree::project_layer_tree` for:
 *
 * ```pc
 * public component LandingDemo {
 *   render div root {
 *     div title { text "Welcome" }
 *     div hero {
 *       div card { text "A" text "B" }
 *       Button cta
 *     }
 *   }
 * }
 * public component Button { render div { text "Go" } }
 * public component Wrapper { render Button }
 * ```
 *
 * Component rows: `virtId = render.id`, `sourceId = comp.id` (they intentionally differ).
 */
function landingTree(): PcLayerTree {
  const node = (n: Partial<PcLayerNode> & Pick<PcLayerNode, 'virtId' | 'kind' | 'label'>) =>
    ({ sourceId: n.virtId, sourceFile: FILE, children: [], ...n }) as PcLayerNode;
  return {
    entry: FILE,
    target: 'html',
    nodes: [
      node({
        virtId: 'el-root-01',
        sourceId: 'comp-landing',
        kind: 'component',
        label: 'LandingDemo',
        tagType: 'div',
        isPublic: true,
        children: [
          node({
            virtId: 'el-title-02',
            kind: 'element',
            label: 'title',
            tagType: 'div',
            inComponent: true,
            children: [node({ virtId: 'txt-title-03', kind: 'text', label: 'Welcome' })],
          }),
          node({
            virtId: 'el-hero-04',
            kind: 'element',
            label: 'hero',
            tagType: 'div',
            inComponent: true,
            children: [
              node({
                virtId: 'el-card-05',
                kind: 'element',
                label: 'card',
                tagType: 'div',
                inComponent: true,
                children: [
                  node({ virtId: 'txt-a-06', kind: 'text', label: 'A' }),
                  node({ virtId: 'txt-b-07', kind: 'text', label: 'B' }),
                ],
              }),
              node({
                virtId: 'el-cta-08',
                kind: 'instance',
                label: 'cta',
                tagType: 'Button',
                componentRef: 'Button',
                componentSourceId: 'comp-button',
                inComponent: true,
                children: [
                  node({
                    virtId: 'el-cta-08.slot-label',
                    sourceId: null,
                    kind: 'insert',
                    label: 'label',
                    slotName: 'label',
                    slotState: 'fallback',
                    children: [
                      node({
                        virtId: 'el-cta-08.el-fb-12',
                        sourceId: 'el-fb-12',
                        sourceFile: 'button.pc',
                        kind: 'element',
                        label: 'fallbackLabel',
                        isFallbackPreview: true,
                      }),
                    ],
                  }),
                ],
              }),
            ],
          }),
        ],
      }),
      node({
        virtId: 'el-btn-root-09',
        sourceId: 'comp-button',
        kind: 'component',
        label: 'Button',
        tagType: 'div',
        children: [node({ virtId: 'txt-go-10', kind: 'text', label: 'Go' })],
      }),
      node({
        virtId: 'el-wrap-11',
        sourceId: 'comp-wrapper',
        kind: 'component',
        label: 'Wrapper',
        tagType: 'Button',
        componentRef: 'Button',
        componentSourceId: 'comp-button',
      }),
    ],
  };
}

function gesture(toolId: string, start: [number, number], end = start): CanvasToolGesture {
  return { toolId, points: [start, end], start, end, surfaceSize: { width: 1000, height: 500 } };
}

const insertOf = (ops: readonly PcMutationOp[]) =>
  ops.find((o): o is InsertOp => o.op === 'insertChildElement')!;
const stylesOf = (ops: readonly PcMutationOp[]) =>
  ops.filter((o): o is StyleOp => o.op === 'setElementStyleDecl');

describe('T72 insert parent resolution (Rust tree.rs wire shapes)', () => {
  it("targets a component row's render-root virtId, never its comp sourceId", () => {
    const tree = landingTree();
    const byVirt = resolvePcInsertParent(tree, ['el-root-01']);
    assert.equal(byVirt?.parentId, 'el-root-01');
    assert.equal(byVirt?.index, undefined);
    // `LeftEntitiesPanel` hands `onInsertElement` the selected row's `sourceId` (`comp.id`).
    const bySource = resolvePcInsertParent(tree, ['comp-landing']);
    assert.equal(bySource?.parentId, 'el-root-01');
    assert.notEqual(bySource?.parentId, 'comp-landing');
  });

  it('climbs from a selected text row / text node / instance to its container, inserting after it', () => {
    const tree = landingTree();
    assert.deepEqual(
      pick(resolvePcInsertParent(tree, ['el-title-02'])),
      { parentId: 'el-root-01', index: 1 },
      'text wrapper `title` (Layers text row) → LandingDemo render root, right after title',
    );
    assert.deepEqual(pick(resolvePcInsertParent(tree, ['txt-a-06'])), {
      parentId: 'el-card-05',
      index: 1,
    });
    assert.deepEqual(pick(resolvePcInsertParent(tree, ['el-cta-08'])), {
      parentId: 'el-hero-04',
      index: 2,
    });
    // Read-only fallback preview inside an instance slot climbs out past the instance.
    assert.deepEqual(pick(resolvePcInsertParent(tree, ['el-cta-08.el-fb-12'])), {
      parentId: 'el-hero-04',
      index: 2,
    });
  });

  it('keeps a selected container and skips unresolvable hit ids', () => {
    const tree = landingTree();
    assert.deepEqual(pick(resolvePcInsertParent(tree, ['el-hero-04'])), {
      parentId: 'el-hero-04',
      index: undefined,
    });
    assert.deepEqual(
      pick(resolvePcInsertParent(tree, ['el-cta-08.shadow-chrome', 'el-card-05'])),
      { parentId: 'el-card-05', index: undefined },
    );
  });

  it('rejects instance-root components and other-file nodes, and honors component scope', () => {
    const tree = landingTree();
    assert.equal(resolvePcInsertParent(tree, ['el-wrap-11'], { fallback: false }), null);
    assert.equal(resolvePcInsertParent(tree, ['el-hero-04'], { editableFile: 'other.pc' }), null);
    assert.equal(
      resolvePcInsertParent(tree, ['el-hero-04'], { editableFile: `pc/${FILE}` })?.parentId,
      'el-hero-04',
    );
    // Drilled into `Button`: hits outside the scope never win; fall back to the scope root.
    const scoped = resolvePcInsertParent(tree, ['el-hero-04'], { scopeRootId: 'el-btn-root-09' });
    assert.equal(scoped?.parentId, 'el-btn-root-09');
    assert.equal(resolvePcInsertParent(tree, [], { scopeRootId: 'missing' }), null);
  });

  it('falls back to the first component root / active scene, or null when disabled', () => {
    assert.equal(resolvePcInsertParent(landingTree(), [])?.parentId, 'el-root-01');
    assert.equal(resolvePcInsertParent(landingTree(), [], { fallback: false }), null);

    const book: PcLayerTree = {
      entry: 'scene.pc',
      target: 'dotwork/brushwork',
      nodes: [
        {
          virtId: 'book-root',
          sourceId: 'comp-book',
          kind: 'component',
          label: 'Story',
          tagType: 'Book',
          isDocumentRoot: true,
          children: [
            { virtId: 'scene-a', sourceId: 'scene-a', kind: 'scene', label: 'Dawn', sceneIndex: 0, children: [] },
            { virtId: 'scene-b', sourceId: 'scene-b', kind: 'scene', label: 'Dusk', sceneIndex: 1, children: [] },
          ],
        },
      ],
    };
    assert.equal(resolvePcInsertParent(book, [], { sceneIndex: 1 })?.parentId, 'scene-b');
    assert.equal(resolvePcInsertParent(book, ['book-root'], { sceneIndex: 0 })?.parentId, 'scene-a');
  });
});

describe('T72 Layers Add Element plan', () => {
  it('emits ONE typed insertChildElement into the component render root with a unique name', () => {
    const plan = planLayerElementInsert({
      tree: landingTree(),
      tag: 'div',
      candidateIds: ['comp-landing', 'el-root-01'],
      editableFile: FILE,
    });
    assert.ok(plan);
    assert.equal(plan.ops.length, 1);
    assert.deepEqual(plan.ops[0], {
      op: 'insertChildElement',
      parentId: 'el-root-01',
      element: { id: 'div1', tag: 'div', name: 'div1', args: [], styles: [], overrides: [], children: [] },
    });
    assert.equal(plan.label, 'Add div');
    assert.deepEqual(plan.select, { name: 'div1', id: 'div1', file: FILE });
  });

  it('with the `title` text row selected inserts into the root right after it (no-op regression)', () => {
    const tree = landingTree();
    tree.nodes[0]!.children!.push({ virtId: 'el-x', sourceId: 'el-x', kind: 'element', label: 'div1', children: [] });
    const plan = planLayerElementInsert({
      tree,
      tag: 'div',
      candidateIds: [undefined, 'el-title-02'],
      editableFile: FILE,
    });
    const op = insertOf(plan!.ops);
    assert.equal(op.parentId, 'el-root-01');
    assert.equal(op.index, 1);
    assert.equal(op.element.name, 'div2', 'name stays unique against existing labels');
  });

  it('returns null (no mutation) when nothing editable resolves', () => {
    assert.equal(
      planLayerElementInsert({ tree: landingTree(), tag: 'div', candidateIds: ['el-hero-04'], editableFile: 'other.pc' }),
      null,
    );
    assert.equal(planLayerElementInsert({ tree: null, tag: 'div', candidateIds: [] }), null);
  });
});

describe('T72 HTML canvas Container / Text tools (htmlEnginePlugin)', () => {
  const base = { plugin: htmlEnginePlugin, targetId: 'html', editableFile: FILE } as const;

  it('Text drawn over the `title` row inserts a typed <p> after it inside the hit component', () => {
    const plan = planCanvasToolInsert({
      ...base,
      gesture: gesture('text', [0.2, 0.2]),
      tree: landingTree(),
      // Hit path deepest-first: title → LandingDemo frame root.
      candidateIds: ['el-title-02', 'el-root-01'],
    });
    assert.ok(plan);
    const op = insertOf(plan.ops);
    assert.equal(op.parentId, 'el-root-01');
    assert.equal(op.index, 1);
    assert.equal(op.element.tag, 'p');
    assert.deepEqual((op.element.children[0] as { kind: string; value: unknown }).value, {
      kind: 'str',
      value: 'New text',
    });
    const styles = stylesOf(plan.ops);
    assert.ok(styles.length > 0 && styles.every((s) => s.elementId === op.element.id));
    assert.ok(styles.every((s) => !s.property.includes('-')), 'camelCase declarations');
    assert.ok(styles.every((s) => s.value.kind !== 'str'), 'typed Expr style values');
    assert.deepEqual(styles.find((s) => s.property === 'fontSize')?.value, {
      kind: 'measurement',
      value: { value: 16, unit: 'px' },
    });
    assert.deepEqual(plan.select, { name: op.element.name, id: op.element.id, file: FILE });
  });

  it('Container drawn inside a hit container appends a sized box there', () => {
    const plan = planCanvasToolInsert({
      ...base,
      gesture: gesture('frame', [0.1, 0.1], [0.3, 0.2]),
      tree: landingTree(),
      candidateIds: ['el-hero-04', 'el-root-01'],
    });
    const op = insertOf(plan!.ops);
    assert.equal(op.parentId, 'el-hero-04');
    assert.equal(op.index, undefined);
    assert.equal(op.element.tag, 'div');
    const styles = stylesOf(plan!.ops);
    assert.deepEqual(styles.find((s) => s.property === 'width')?.value, {
      kind: 'measurement',
      value: { value: 200, unit: 'px' },
    });
    assert.deepEqual(styles.find((s) => s.property === 'height')?.value, {
      kind: 'measurement',
      value: { value: 50, unit: 'px' },
    });
  });

  it('blank canvas creates a new top-level @frame component holding the element in the same batch', () => {
    const tree = landingTree();
    tree.nodes.push({ virtId: 'f1', sourceId: 'comp-f1', kind: 'component', label: 'Frame1', children: [] });
    const plan = planCanvasToolInsert({
      ...base,
      gesture: gesture('frame', [0.5, 0.5], [0.8, 0.8]),
      tree,
      candidateIds: [],
      newFrameBox: { x: 1200.4, y: 80, width: 300, height: 10 },
    });
    assert.ok(plan);
    assert.deepEqual(plan.ops[0], { op: 'createComponent', name: 'Frame2', isPublic: true, rootTag: 'div' });
    assert.deepEqual(plan.ops[1], {
      op: 'setFrameBounds',
      targetId: 'Frame2',
      x: 1200,
      y: 80,
      width: 300,
      height: 48,
    });
    assert.equal(insertOf(plan.ops).parentId, 'el:Frame2:root');
    assert.match(plan.label, /Frame2/);
  });

  it('never creates frames inside a component scope and no-ops for other files', () => {
    const scoped = planCanvasToolInsert({
      ...base,
      gesture: gesture('frame', [0.5, 0.5]),
      tree: landingTree(),
      candidateIds: [],
      scopeRootId: 'el-btn-root-09',
      newFrameBox: { x: 0, y: 0, width: 100, height: 100 },
    });
    assert.ok(scoped && !scoped.ops.some((o) => o.op === 'createComponent'));
    assert.equal(insertOf(scoped.ops).parentId, 'el-btn-root-09');

    assert.equal(
      planCanvasToolInsert({
        ...base,
        editableFile: 'other.pc',
        gesture: gesture('text', [0.5, 0.5]),
        tree: landingTree(),
        candidateIds: ['el-hero-04'],
      }),
      null,
    );
  });
});

/**
 * Fake session server mirroring the Rust contract that matters here:
 * - `find_element_mut`: only ELEMENT nodes match (`sourceId`/name), component render roots match by
 *   `virtId`; any unmatched op rejects the whole batch atomically.
 * - one `pc.mutate` = one reconciled history entry; undo restores the pre-batch document.
 * - the batch is re-parsed after commit, so inserted nodes get fresh ids (only names survive), and
 *   the refreshed tree reaches Studio asynchronously (live view).
 */
function createFakeSession(initial: PcLayerTree, publish: (tree: PcLayerTree) => void) {
  let tree = structuredClone(initial);
  let reparseSeq = 0;
  const history: PcLayerTree[] = [];
  const calls: Array<{ path: string; ops: PcMutationOp[]; label?: string }> = [];

  const all = (nodes: PcLayerNode[], out: PcLayerNode[] = []) => {
    for (const n of nodes) {
      out.push(n);
      if (n.children) all(n.children, out);
    }
    return out;
  };
  const findElement = (doc: PcLayerTree, id: string, batchIds: Map<string, PcLayerNode>) =>
    batchIds.get(id) ??
    all(doc.nodes).find(
      (n) =>
        !n.isFallbackPreview &&
        (((n.kind === 'element' || n.kind === 'scene' || n.kind === 'instance') &&
          (n.sourceId === id || n.label === id)) ||
          (n.kind === 'component' && n.virtId === id && n.virtId !== n.sourceId)),
    ) ??
    null;

  const client = {
    async mutatePc(path: string, ops: PcMutationOp[], _origin?: string, label?: string) {
      calls.push({ path, ops: structuredClone(ops), label });
      const next = structuredClone(tree);
      const batchIds = new Map<string, PcLayerNode>();
      for (const op of ops) {
        if (op.op === 'insertChildElement') {
          const parent = findElement(next, op.parentId, batchIds);
          if (!parent) throw new Error(`Mutation op did not match any node: ${op.parentId}`);
          const child: PcLayerNode = {
            virtId: op.element.id,
            sourceId: op.element.id,
            sourceFile: path,
            kind: 'element',
            label: op.element.name ?? op.element.tag,
            children: [],
          };
          parent.children ??= [];
          parent.children.splice(op.index ?? parent.children.length, 0, child);
          batchIds.set(op.element.id, child);
        } else if (op.op === 'setElementStyleDecl') {
          if (!findElement(next, op.elementId, batchIds)) throw new Error('style target missing');
        } else {
          throw new Error(`unsupported op ${op.op}`);
        }
      }
      // Commit + reparse: in-batch ids are replaced by deterministic parser ids.
      for (const n of batchIds.values()) {
        n.virtId = n.sourceId = `parsed-${++reparseSeq}`;
      }
      history.push(tree);
      tree = next;
      setTimeout(() => publish(structuredClone(tree)), 5);
      return { rev: history.length } as unknown as StudioSessionSnapshot;
    },
    async undo() {
      const prev = history.pop();
      if (prev) tree = prev;
      publish(structuredClone(tree));
    },
    getPcInterface: async () => null,
    inspectPcNode: async () => null,
    inspectPcStyleMixin: async () => null,
  };
  return { client, calls, history, current: () => tree };
}

function setup(selectedId: string | null) {
  const original = landingTree();
  let state: DotworkState = {
    ...initialState,
    session: { ...initialState.session, pcTree: structuredClone(original), activePcPath: FILE },
    selection: { ...initialState.selection, entityId: selectedId },
  };
  const selectedIds: Array<string | null> = [];
  const fake = createFakeSession(original, (tree) => {
    state = { ...state, session: { ...state.session, pcTree: tree } };
  });
  const studio = {
    actions: {
      selectEntity: (entityId: string | null) => {
        selectedIds.push(entityId);
        state = { ...state, selection: { ...state.selection, entityId } };
      },
      remapScope: () => {},
      insertPcComponent: () => {},
    },
    contexts: {
      stage: {
        in: {
          pcInterfaceSynced: () => {},
          pcInspectedSynced: () => {},
          pcStyleMixinInspectedSynced: () => {},
        },
      },
    },
  } as unknown as StudioRuntime;
  const actions = createPcActions({
    sessionClient: fake.client as unknown as DotworkSessionClient,
    getState: () => state,
    studio,
    getProject: () => ({ id: 'mothership', title: 'Mothership', pcPath: FILE }) as unknown as ProjectSummary,
    getHost: () => null,
    getActiveEngineId: () => 'html',
    syncSnapshot: () => {},
    recordRecentEdit: () => {},
    clearDragAndFlush: () => {},
    waitForInsertedNode: { intervalMs: 2, timeoutMs: 1000 },
  });
  return {
    original,
    fake,
    actions,
    selectedIds,
    getState: () => state,
    setState: (next: DotworkState) => {
      state = next;
    },
  };
}

async function until(cond: () => boolean, ms = 1500) {
  const deadline = Date.now() + ms;
  while (!cond()) {
    if (Date.now() > deadline) throw new Error('timed out waiting for condition');
    await new Promise((r) => setTimeout(r, 2));
  }
}

describe('T72 single undoable pc.mutate batch + auto-select after refresh', () => {
  it('Layers Add Element (text row selected): 1 batch, auto-selects the reparsed node, 1-step undo', async () => {
    const t = setup('el-title-02');
    const plan = planLayerElementInsert({
      tree: t.getState().session.pcTree,
      tag: 'div',
      candidateIds: [undefined, 'el-title-02'],
      editableFile: FILE,
    })!;
    t.actions.handlePcLayerMutate(plan.ops, plan.label, { select: plan.select });
    await until(() => t.selectedIds.length > 0);

    assert.equal(t.fake.calls.length, 1, 'exactly one pc.mutate dispatch');
    assert.equal(t.fake.history.length, 1, 'exactly one history entry');
    const root = t.fake.current().nodes[0]!;
    assert.equal(root.children![1]!.label, 'div1', 'inserted right after `title`');
    const selectedId = t.selectedIds[0]!;
    assert.equal(selectedId, root.children![1]!.virtId);
    assert.match(selectedId ?? '', /^parsed-/, 'selected by name after reparse, not by stale id');

    await t.fake.client.undo();
    assert.equal(t.fake.history.length, 0);
    assert.deepEqual(t.fake.current(), t.original, 'one undo fully reverts the insertion');
    assert.equal(findInsertedPcNode(t.getState().session.pcTree, plan.select!), null);
  });

  it('Stage Text tool on a component: multi-op batch commits once, selects the <p>, 1-step undo', async () => {
    const t = setup('el-root-01');
    const plan = planCanvasToolInsert({
      plugin: htmlEnginePlugin,
      targetId: 'html',
      gesture: gesture('text', [0.4, 0.4]),
      tree: t.getState().session.pcTree,
      candidateIds: ['el-root-01'],
      editableFile: FILE,
    })!;
    assert.ok(plan.ops.length > 1);
    t.actions.handlePcLayerMutate(plan.ops, plan.label, { select: plan.select });
    await until(() => t.selectedIds.length > 0);

    assert.equal(t.fake.calls.length, 1);
    assert.deepEqual(t.fake.calls[0]!.ops, plan.ops);
    assert.equal(t.fake.calls[0]!.path, FILE);
    const inserted = findInsertedPcNode(t.getState().session.pcTree, plan.select!);
    assert.equal(t.selectedIds[0], inserted?.virtId);

    await t.fake.client.undo();
    assert.deepEqual(t.fake.current(), t.original);
  });

  it('the old component-sourceId parent is rejected atomically by the server contract', async () => {
    const t = setup('el-root-01');
    const legacyOp: PcMutationOp = {
      op: 'insertChildElement',
      parentId: 'comp-landing',
      element: { id: 'x', tag: 'div', name: null, args: [], styles: [], overrides: [], children: [] },
    };
    await assert.rejects(t.fake.client.mutatePc(FILE, [legacyOp]));
    assert.equal(t.fake.history.length, 0);
  });

  it('never hijacks a selection the user changed before the tree refreshed', async () => {
    const t = setup('el-hero-04');
    const plan = planLayerElementInsert({
      tree: t.getState().session.pcTree,
      tag: 'div',
      candidateIds: ['el-hero-04'],
      editableFile: FILE,
    })!;
    t.actions.handlePcLayerMutate(plan.ops, plan.label, { select: plan.select });
    const st = t.getState();
    t.setState({ ...st, selection: { ...st.selection, entityId: 'el-card-05' } });
    await until(() => findInsertedPcNode(t.getState().session.pcTree, plan.select!) !== null);
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(t.selectedIds.length, 0);
    assert.equal(t.getState().selection.entityId, 'el-card-05');
  });

  it('honors read-only scopes: blocked before any pc.mutate', () => {
    const t = setup('el-hero-04');
    const st = t.getState();
    t.setState({
      ...st,
      selection: {
        ...st.selection,
        scopeStack: [
          { instanceVirtId: null, artifactKey: null, targetId: 'html', label: 'Root', sourceFile: FILE, readOnly: false, usageCount: 0 },
          { instanceVirtId: 'm1', artifactKey: null, targetId: 'html', label: 'External', sourceFile: 'vendor.pc', readOnly: true, usageCount: 1 },
        ],
      },
    });
    const warn = console.warn;
    console.warn = () => {};
    try {
      t.actions.handlePcLayerMutate(
        planLayerElementInsert({ tree: st.session.pcTree, tag: 'div', candidateIds: ['el-hero-04'] })!.ops,
        'Add div',
      );
    } finally {
      console.warn = warn;
    }
    assert.equal(t.fake.calls.length, 0);
  });

  it('waitForPcNode resolves null after its timeout when the node never appears', async () => {
    const queue: Array<() => void> = [];
    const pending = waitForPcNode(() => landingTree(), { name: 'nope' }, {
      intervalMs: 10,
      timeoutMs: 30,
      schedule: (cb) => queue.push(cb),
    });
    while (queue.length > 0) queue.shift()!();
    assert.equal(await pending, null);
  });
});

describe('T72 follow-up: component insertion / drops target real host elements', () => {
  const ref = (id: string): NodeRef => ({ targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: id, virtId: id });
  const inline = { tag: 'Button' };
  const withImg = () => {
    const tree = landingTree();
    tree.nodes[0]!.children!.push({
      virtId: 'el-img-13', sourceId: 'el-img-13', sourceFile: FILE, kind: 'element', label: 'img', children: [],
    });
    return tree;
  };

  it('never accepts void / replaced html elements as hosts', () => {
    assert.deepEqual(pick(resolvePcInsertParent(withImg(), ['el-img-13'])), { parentId: 'el-root-01', index: 3 });
  });

  it('Layers Insert component on a selected component row → render root, never comp.id', () => {
    const plan = planComponentDropOps({
      tree: landingTree(), source: { name: 'Button', target: 'html' }, placement: null,
      crossMount: false, insertPlan: inline, candidateIds: ['comp-landing'], editableFile: FILE,
    })!;
    const op = insertOf(plan.ops);
    assert.equal(op.parentId, 'el-root-01');
    assert.equal(op.element.tag, 'Button');
    assert.equal(plan.select?.name, op.element.name);
  });

  it('drop inside a component owner / void owner routes to a valid element host', () => {
    const intoComp = planComponentDropOps({
      tree: landingTree(), source: { name: 'Button', target: 'html' },
      placement: { kind: 'inside', owner: { ...ref('el-root-01'), sourceId: 'comp-landing' } },
      crossMount: false, insertPlan: inline, editableFile: FILE,
    })!;
    assert.equal(insertOf(intoComp.ops).parentId, 'el-root-01');
    const intoImg = planComponentDropOps({
      tree: withImg(), source: { name: 'Button', target: 'html' },
      placement: { kind: 'inside', owner: ref('el-img-13') },
      crossMount: false, insertPlan: inline, editableFile: FILE,
    })!;
    assert.equal(insertOf(intoImg.ops).parentId, 'el-root-01');
  });

  it('before/after keeps the sibling move only under a valid parent; slot drops need an editable instance', () => {
    const after = planComponentDropOps({
      tree: landingTree(), source: { name: 'Button', target: 'html' },
      placement: { kind: 'after', owner: { ...ref('el-root-01'), sourceId: 'comp-landing' }, siblingSourceId: 'el-title-02' },
      crossMount: false, insertPlan: inline, editableFile: FILE,
    })!;
    assert.equal(insertOf(after.ops).parentId, 'el-root-01');
    assert.deepEqual(after.ops.find((o) => o.op === 'moveNode'), {
      op: 'moveNode', nodeId: insertOf(after.ops).element.id, targetId: 'el-title-02', position: 'after',
    });
    const slot = planComponentDropOps({
      tree: landingTree(), source: { name: 'Button', target: 'html' },
      placement: { kind: 'inside', slot: 'label', owner: ref('el-cta-08') },
      crossMount: false, insertPlan: inline, editableFile: FILE,
    })!;
    assert.equal(slot.ops[0]!.op, 'insertIntoSlot');
    assert.equal(
      planComponentDropOps({
        tree: landingTree(), source: { name: 'Button', target: 'html' },
        placement: { kind: 'inside', slot: 'label', owner: ref('el-hero-04') },
        crossMount: false, insertPlan: inline, editableFile: FILE,
      }),
      null,
    );
  });

  it('cross-target Mount drop: one batch with typed sizing (no raw StyleBlock), auto-select, 1-step undo', async () => {
    const t = setup('el-title-02');
    t.actions.handleDropTargetCommit(
      {
        acceptance: { status: 'accepted', composition: 'mount', commitToken: 'x' },
        placement: { kind: 'inside', owner: ref('el-hero-04') },
      } as unknown as Parameters<typeof t.actions.handleDropTargetCommit>[0],
      { name: 'Orb', target: 'dotwork/brushwork' } as unknown as Parameters<typeof t.actions.handleDropTargetCommit>[1],
    );
    await until(() => t.selectedIds.length > 0);
    assert.equal(t.fake.calls.length, 1);
    const op = insertOf(t.fake.calls[0]!.ops);
    assert.equal(op.parentId, 'el-hero-04');
    assert.equal(op.element.tag, 'Mount');
    assert.deepEqual(op.element.styles, []);
    assert.ok(stylesOf(t.fake.calls[0]!.ops).every((s) => s.value.kind === 'measurement'));
    await t.fake.client.undo();
    assert.deepEqual(t.fake.current(), t.original);
  });
});

function pick(p: ReturnType<typeof resolvePcInsertParent>) {
  return p ? { parentId: p.parentId, index: p.index } : null;
}
