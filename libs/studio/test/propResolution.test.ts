import test from 'node:test';
import assert from 'node:assert/strict';
import type { ComputedNodeState, PcInspectedNode } from '@dotwork/stage-protocol';
import {
  aggregateProps,
  dedupeWritableEditRoutes,
  pruneNestedTransformRoots,
  resolveEditRoute,
  resolveNodeProp,
} from '../src/domains/stage/propResolution.ts';

test('resolveNodeProp merges live computed fallbacks while preserving authored units, tokens, and slot isolation', () => {
  const computed: ComputedNodeState = {
    nodeId: 'title_1',
    sourceId: 'title_1',
    kind: 'element',
    properties: {
      'font-family': 'Inter, sans-serif',
      color: 'rgb(244, 238, 255)',
      width: '142px',
    },
  };

  // 1. Unauthored inherited property surfaces live computed truth
  const fontProp = resolveNodeProp({
    propKey: 'font-family',
    authored: null,
    computed,
    editable: true,
  });
  assert.equal(fontProp.authoredValue, null);
  assert.equal(fontProp.computedValue, 'Inter, sans-serif');
  assert.equal(fontProp.source.kind, 'computed');

  // 2. Authored token expression stays primary while live computed stays attached
  const colorProp = resolveNodeProp({
    propKey: 'color',
    authored: {
      value: '#f4eeff',
      tokenRef: 'var(midnight.ink)',
      origin: { kind: 'baseStyle', styleId: 's1' },
    },
    computed,
    editable: true,
  });
  assert.equal(colorProp.authoredValue, 'var(midnight.ink)');
  assert.equal(colorProp.computedValue, 'rgb(244, 238, 255)');
  assert.equal(colorProp.source.kind, 'local');

  // 3. Ephemeral slots NEVER borrow parent computed styles
  const slotComputed: ComputedNodeState = {
    nodeId: 'card.slot_header',
    sourceId: 'slot_header',
    kind: 'slot',
    slotState: 'empty',
    properties: { width: '120px', color: '#ff0000' },
  };
  const slotColor = resolveNodeProp({
    propKey: 'color',
    authored: null,
    computed: slotComputed,
    editable: false,
  });
  assert.equal(slotColor.computedValue, null);
});

test('aggregateProps monoid handles single-select, uniform inherited+authored match, and Mixed summaries', () => {
  const localWhite = resolveNodeProp({
    propKey: 'color',
    authored: { value: '#ffffff', origin: { kind: 'baseStyle', styleId: 's1' } },
    computed: { nodeId: 'a', sourceId: 'a', properties: { color: '#ffffff' } },
    editable: true,
  });
  const inheritedWhite = resolveNodeProp({
    propKey: 'color',
    authored: null,
    computed: { nodeId: 'b', sourceId: 'b', properties: { color: '#ffffff' } },
    editable: true,
  });
  const localGold = resolveNodeProp({
    propKey: 'color',
    authored: { value: '#ffab1f', origin: { kind: 'baseStyle', styleId: 's2' } },
    computed: { nodeId: 'c', sourceId: 'c', properties: { color: '#ffab1f' } },
    editable: false,
  });

  // Single-select passes through identical monoid path
  const single = aggregateProps([localWhite]);
  assert.equal(single?.state, 'uniform');
  assert.equal(single?.authoredState, 'all');

  // Inherited + locally authored same visual color = Uniform with authoredState: 'some' (no false Mixed!)
  const sameVisual = aggregateProps([localWhite, inheritedWhite]);
  assert.equal(sameVisual?.state, 'uniform');
  assert.equal(sameVisual?.authoredState, 'some');
  assert.equal(sameVisual?.editableCount, 2);

  // Distinct values = Mixed with accurate read-only/editable counts
  const mixed = aggregateProps([localWhite, localGold]);
  assert.equal(mixed?.state, 'mixed');
  if (mixed?.state === 'mixed') {
    assert.deepEqual(mixed.samples, ['#ffffff', '#ffab1f']);
    assert.equal(mixed.editableCount, 1);
    assert.equal(mixed.totalCount, 2);
  }
});

test('resolveEditRoute & dedupeWritableEditRoutes prevent double mutations and protect read-only nodes', () => {
  const baseNode = (overrides: Partial<PcInspectedNode>): PcInspectedNode => ({
    virtId: 'v1',
    sourceId: 'el1',
    sourceFile: 'app.pc',
    kind: 'element',
    tag: 'div',
    revision: 1,
    isReadOnly: false,
    isFallbackPreview: false,
    args: {},
    styles: {},
    activeVariants: [],
    resolvedTokens: {},
    warnings: [],
    diagnostics: [],
    ...overrides,
  });

  // Two virtual occurrences pointing to the same direct AST node deduplicate to 1 route
  const dupA = { editRoute: resolveEditRoute(baseNode({ virtId: 'instA.el1', sourceId: 'el1' })) };
  const dupB = { editRoute: resolveEditRoute(baseNode({ virtId: 'instB.el1', sourceId: 'el1' })) };
  assert.equal(dedupeWritableEditRoutes([dupA, dupB]).length, 1);

  // Distinct instance shadow overrides keep separate override routes
  const ovA = {
    editRoute: resolveEditRoute(
      baseNode({
        virtId: 'btnA.label',
        sourceId: 'label',
        name: 'label',
        isReadOnly: true,
        ownerInstanceSourceId: 'btnA',
      }),
    ),
  };
  const ovB = {
    editRoute: resolveEditRoute(
      baseNode({
        virtId: 'btnB.label',
        sourceId: 'label',
        name: 'label',
        isReadOnly: true,
        ownerInstanceSourceId: 'btnB',
      }),
    ),
  };
  assert.equal(ovA.editRoute.kind, 'override');
  assert.equal(dedupeWritableEditRoutes([ovA, ovB]).length, 2);

  // Pure imported read-only node & slots are filtered out
  const ro = { editRoute: resolveEditRoute(baseNode({ isReadOnly: true })) };
  const slot = { editRoute: resolveEditRoute(baseNode({ kind: 'slot' })) };
  assert.equal(dedupeWritableEditRoutes([ro, slot]).length, 0);
});

test('pruneNestedTransformRoots strips selected descendants covered by a selected ancestor', () => {
  const parents: Record<string, string | null> = {
    frame: null,
    header: 'frame',
    title: 'header',
    footer: 'frame',
    otherCard: null,
  };
  const roots = pruneNestedTransformRoots(
    ['frame', 'title', 'footer', 'otherCard'],
    (id) => parents[id] ?? null,
  );
  assert.deepEqual(roots, ['frame', 'otherCard']);
});
