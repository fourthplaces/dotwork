import test from 'node:test';
import assert from 'node:assert/strict';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { resolveEditableBatchPcTargets } from '../src/session/pcActions.ts';
import { buildStudioFocus } from '../src/session/focusAndPatch.ts';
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

test('Shift-click toggle builds multi-selection, promotes primary on removal, preserves on bare bg, and clears on Esc', () => {
  const m = createStudioRuntime({ autoStartHostEffects: false });
  m.dispatch({ type: 'session/pcTreeUpdated', tree: SAMPLE_PC_TREE });

  // Normal select sets [blob]
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:blob' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob']);
  assert.equal(m.getState().selection.entityId, 'el:blob');

  // Shift-click adds moonA & moon
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:moonA', mode: 'toggle' });
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:moon', mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob', 'el:moonA', 'el:moon']);
  assert.equal(m.getState().selection.entityId, 'el:blob');

  // Shift-clicking bare background (null) does NOT wipe multi-selection
  m.dispatch({ type: 'ui/entitySelected', entityId: null, mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:blob', 'el:moonA', 'el:moon']);

  // Shift-clicking alias (`src-blob` -> `el:blob`) removes primary and promotes `el:moonA`!
  m.dispatch({ type: 'ui/entitySelected', entityId: 'src-blob', mode: 'toggle' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:moonA', 'el:moon']);
  assert.equal(m.getState().selection.entityId, 'el:moonA');

  // Removing via chip × works cleanly
  m.dispatch({ type: 'ui/entitySelectionRemoved', entityId: 'el:moon' });
  assert.deepEqual(m.getState().selection.entityIds, ['el:moonA']);
  assert.equal(m.getState().selection.entityId, 'el:moonA');

  // Multi-select + Esc clears cleanly in 1 press
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:blob', mode: 'toggle' });
  assert.equal(m.getState().selection.entityIds.length, 2);
  m.dispatch({ type: 'ui/escapePressed' });
  assert.deepEqual(m.getState().selection.entityIds, []);
  assert.equal(m.getState().selection.entityId, null);
  m.dispose();
});

test('Same-scope invariant exits Component Workshop when Shift-clicking outside and scopeRemapped updates all IDs', () => {
  const m = createStudioRuntime({ autoStartHostEffects: false });
  m.dispatch({ type: 'session/pcTreeUpdated', tree: SAMPLE_PC_TREE });
  m.dispatch({
    type: 'ui/componentScopeEntered',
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
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:blob', mode: 'toggle' });
  assert.equal(m.getState().selection.scopeStack.length, 1);
  assert.deepEqual(m.getState().selection.entityIds, ['comp:LiquidMorphBlob', 'el:blob']);

  // Shift-click outside workshop (`el:moon` in SolarEclipse) exits workshop cleanly without mixing scopes
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:moon', mode: 'toggle' });
  assert.equal(m.getState().selection.scopeStack.length, 0);
  assert.deepEqual(m.getState().selection.entityIds, ['el:moon']);

  // `ui/scopeRemapped` remaps all IDs and drops deleted ones
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:blob', mode: 'toggle' });
  m.dispatch({
    type: 'ui/scopeRemapped',
    idRemap: { 'el:moon': 'el:moon-v2', 'el:blob': 'el:blob-v2' },
    validVirtIds: ['el:moon-v2'],
  });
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

test('buildStudioFocus exports selectedEntityIds, selectedNodes, and human multi-selection summary for AI', () => {
  const m = createStudioRuntime({ autoStartHostEffects: false });
  m.dispatch({ type: 'session/pcTreeUpdated', tree: SAMPLE_PC_TREE });
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:blob' });
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:moonA', mode: 'toggle' });
  m.dispatch({ type: 'ui/entitySelected', entityId: 'el:moon', mode: 'toggle' });

  const focus = buildStudioFocus(m.getState(), [], { activePcPath: 'crazy-motion.pc' });
  assert.deepEqual(focus.selectedEntityIds, ['el:blob', 'el:moonA', 'el:moon']);
  assert.equal(focus.selectedNodes?.length, 3);
  assert.equal(focus.selectedNodes?.[0]?.ownerComponentName, 'LiquidMorphBlob');
  assert.equal(focus.selectedNodes?.[0]?.sourceId, 'src-blob');
  assert.equal(focus.selectedNodes?.[2]?.ownerComponentName, 'SolarEclipse');
  assert.equal(focus.selectedLayerName, '3 items: blob, moonA, moon');
  m.dispose();
});
