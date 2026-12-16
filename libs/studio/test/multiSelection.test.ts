import test from 'node:test';
import assert from 'node:assert/strict';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { resolveEditableBatchPcTargets } from '../src/session/pcActions.ts';
import { buildStudioFocus } from '../src/session/focusAndPatch.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import type { PcLayerTree } from '../src/session/types.ts';

const SAMPLE_PC_TREE: PcLayerTree = {
  entry: 'crazy-motion.pc',
  target: 'html',
  revision: 1,
  nodes: [
    {
      virtId: 'comp:LiquidMorphBlob',
      sourceId: 'src-lmb',
      label: 'LiquidMorphBlob',
      kind: 'component',
      tagType: 'article',
      sourceFile: 'crazy-motion.pc',
      children: [
        {
          virtId: 'el:blob',
          sourceId: 'src-blob',
          label: 'blob',
          kind: 'element',
          tagType: 'div',
          sourceFile: 'crazy-motion.pc',
          children: [
            {
              virtId: 'el:blob-inner',
              sourceId: 'src-blob-inner',
              label: 'sheen',
              kind: 'element',
              tagType: 'div',
              sourceFile: 'crazy-motion.pc',
              children: [],
            },
          ],
        },
        {
          virtId: 'el:moonA',
          sourceId: 'src-moonA',
          label: 'moonA',
          kind: 'element',
          tagType: 'div',
          sourceFile: 'crazy-motion.pc',
          children: [],
        },
        {
          virtId: 'slot:extra',
          sourceId: 'src-slot',
          label: 'extra',
          kind: 'slot',
          tagType: 'slot',
          sourceFile: 'crazy-motion.pc',
          children: [],
        },
        {
          virtId: 'ro:shadow',
          sourceId: 'src-shadow',
          label: 'shadowLabel',
          kind: 'element',
          tagType: 'span',
          isFallbackPreview: true,
          sourceFile: 'crazy-motion.pc',
          children: [],
        },
      ],
    },
    {
      virtId: 'comp:SolarEclipse',
      sourceId: 'src-se',
      label: 'SolarEclipse',
      kind: 'component',
      tagType: 'article',
      sourceFile: 'crazy-motion.pc',
      children: [
        {
          virtId: 'el:moon',
          sourceId: 'src-moon',
          label: 'moon',
          kind: 'element',
          tagType: 'div',
          sourceFile: 'crazy-motion.pc',
          children: [],
        },
      ],
    },
  ],
};

async function createPcTreeRuntime(tree: PcLayerTree) {
  const sessionClient = {
    onLiveSignal: () => () => {},
    pcTreeLiveView: () => ({
      read: async () => ({ cursor: '1', value: tree }),
    }),
    getSnapshot: async () => ({ rev: 1, history: [], cursor: 0, canUndo: false, canRedo: false, sources: [] }),
    getPcInterface: async () => null,
    listPcFiles: async () => ({ entries: [], index: null }),
  } as unknown as DotworkSessionClient;
  const m = createStudioRuntime({
    sessionClient,
    autoStartHostEffects: true,
    standardsEndpoint: null,
  });
  await new Promise((r) => setImmediate(r));
  return m;
}

test('Shift-click toggle builds multi-selection, promotes primary on removal, preserves on bare bg, and clears on Esc', async () => {
  const m = await createPcTreeRuntime(SAMPLE_PC_TREE);

  // Normal select sets [blob]
  m.actions.selectEntity('el:blob');
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob']);
  assert.equal(m.getState().selection.entityId, 'el:blob');

  // Shift-click adds moonA & moon
  m.actions.selectEntity('el:moonA', { mode: 'toggle' });
  m.actions.selectEntity('el:moon', { mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob', 'el:moonA', 'el:moon']);
  assert.equal(m.getState().selection.entityId, 'el:blob');

  // Shift-clicking bare background (null) does NOT wipe multi-selection
  m.actions.selectEntity(null, { mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob', 'el:moonA', 'el:moon']);

  // Shift-clicking alias (`src-blob` -> `el:blob`) removes primary and promotes `el:moonA`!
  m.actions.selectEntity('src-blob', { mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:moonA', 'el:moon']);
  assert.equal(m.getState().selection.entityId, 'el:moonA');

  // Removing via chip × works cleanly
  m.actions.removeEntitySelection('el:moon');
  assert.deepEqual(m.getState().selection.entityIds, ['el:moonA']);
  assert.equal(m.getState().selection.entityId, 'el:moonA');

  // Multi-select + Esc clears cleanly in 1 press
  m.actions.selectEntity('el:blob', { mode: 'toggle' });
  assert.equal(m.getState().selection.entityIds.length, 2);
  m.actions.escapePressed();
  assert.deepEqual(m.getState().selection.entityIds, []);
  assert.equal(m.getState().selection.entityId, null);
  m.dispose();
});

test('Same-scope invariant exits Component Workshop when Shift-clicking outside and scopeRemapped updates all IDs', async () => {
  const m = await createPcTreeRuntime(SAMPLE_PC_TREE);
  m.contexts.selection.in.componentScopeEntered({
    root: null,
    scope: {
      kind: 'component',
      instanceVirtId: 'comp:LiquidMorphBlob',
      componentVirtId: 'comp:LiquidMorphBlob',
      componentSourceId: 'src-lmb',
      componentName: 'LiquidMorphBlob',
      artifactKey: null,
      targetId: 'html',
      label: 'LiquidMorphBlob',
      sourceFile: 'crazy-motion.pc',
      readOnly: false,
      usageCount: 1,
    },
  });
  // Shift-click inside workshop keeps workshop open
  m.actions.selectEntity('el:blob', { mode: 'toggle' });
  assert.equal(m.getState().selection.scopeStack.length, 1);
  assert.deepEqual(m.getState().selection.entityIds, ['comp:LiquidMorphBlob', 'el:blob']);

  // Shift-click outside workshop (`el:moon` in SolarEclipse) exits workshop cleanly without mixing scopes
  m.actions.selectEntity('el:moon', { mode: 'toggle' });
  assert.equal(m.getState().selection.scopeStack.length, 0);
  assert.deepEqual(m.getState().selection.entityIds, ['el:moon']);

  // `actions.remapScope` remaps all IDs and drops deleted ones
  m.actions.selectEntity('el:blob', { mode: 'toggle' });
  m.actions.remapScope({ 'el:moon': 'el:moon-v2', 'el:blob': 'el:blob-v2' }, ['el:moon-v2']);
  assert.deepEqual(m.getState().selection.entityIds, ['el:moon-v2']);
  assert.equal(m.getState().selection.entityId, 'el:moon-v2');
  m.dispose();
});

test('resolveEditableBatchPcTargets prunes nested descendants, deduplicates sourceIds, and skips read-only/slots', () => {
  const res = resolveEditableBatchPcTargets(SAMPLE_PC_TREE, [
    'el:blob',
    'el:blob-inner', // descendant of el:blob -> must be pruned!
    'el:moonA',
    'slot:extra', // slot -> skipped!
    'ro:shadow', // fallback read-only preview -> skipped!
  ]);
  assert.equal(res.skippedCount, 2);
  assert.deepEqual(
    res.targets.map((t) => t.sourceId),
    ['src-blob', 'src-moonA'],
  );
});

test('buildStudioFocus exports selectedEntityIds, selectedNodes, and human multi-selection summary for AI', async () => {
  const m = await createPcTreeRuntime(SAMPLE_PC_TREE);
  m.actions.selectEntity('el:blob');
  m.actions.selectEntity('el:moonA', { mode: 'toggle' });
  m.actions.selectEntity('el:moon', { mode: 'toggle' });

  const focus = buildStudioFocus(m.getState(), [], { activePcPath: 'crazy-motion.pc' });
  assert.deepEqual(focus.selectedEntityIds, ['el:blob', 'el:moonA', 'el:moon']);
  assert.equal(focus.selectedNodes?.length, 3);
  assert.equal(focus.selectedNodes?.[0]?.ownerComponentName, 'LiquidMorphBlob');
  assert.equal(focus.selectedNodes?.[0]?.sourceId, 'src-blob');
  assert.equal(focus.selectedNodes?.[2]?.ownerComponentName, 'SolarEclipse');
  assert.equal(focus.selectedLayerName, '3 items: blob, moonA, moon');
  m.dispose();
});
