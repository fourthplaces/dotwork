import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildFallbackSceneLayers,
  flattenPcLayerTree,
  isDescendantLayer,
  listAvailableComponents,
  splitPcLayerTree,
} from '../src/session/pcLayerTree.ts';
import { selectHtmlCanvasCommand } from '../src/session/pcHtmlUpdate.ts';
import type { PcLayerTree } from '../src/session/types.ts';

describe('Paperclip Figma-style Layers AST projection', () => {
  it('flattens Components, Instances with virtual Insert slots, Scenes, and overlays live entities', () => {
    const tree: PcLayerTree = {
      entry: 'scene.pc',
      target: 'dotwork/brushwork',
      nodes: [
        {
          virtId: 'comp-orb',
          sourceId: 'comp-orb',
          kind: 'component',
          label: 'GlowOrb',
          tagType: 'Entity',
          isPublic: true,
          children: [
            {
              virtId: 'slot-children',
              sourceId: 'slot-children',
              kind: 'slot',
              label: 'children',
              slotName: 'children',
              inComponent: true,
              children: [],
            },
          ],
        },
        {
          virtId: 'comp-book',
          sourceId: 'comp-book',
          kind: 'component',
          label: 'FindingLight',
          tagType: 'Book',
          isPublic: true,
          children: [
            {
              virtId: 'scene-0',
              sourceId: 'scene-0',
              kind: 'scene',
              label: 'Dawn',
              tagType: 'Scene',
              sceneIndex: 0,
              inComponent: true,
              children: [
                {
                  virtId: 'inst-1',
                  sourceId: 'inst-1',
                  kind: 'instance',
                  label: 'centerOrb',
                  tagType: 'GlowOrb',
                  componentRef: 'GlowOrb',
                  componentSourceId: 'comp-orb',
                  inComponent: true,
                  children: [
                    {
                      virtId: 'inst-1.slot-children',
                      sourceId: 'slot-children',
                      kind: 'insert',
                      label: 'children',
                      instanceId: 'inst-1',
                      slotName: 'children',
                      inComponent: true,
                      children: [],
                    },
                  ],
                },
              ],
            },
            {
              virtId: 'scene-1',
              sourceId: 'scene-1',
              kind: 'scene',
              label: 'Dusk',
              tagType: 'Scene',
              sceneIndex: 1,
              inComponent: true,
              children: [],
            },
          ],
        },
      ],
    };

    const flat = flattenPcLayerTree(tree, {
      entities: [
        {
          id: 'ent-center-orb',
          name: 'centerOrb',
          color: '#f5b963',
          indent: 0,
          hidden: false,
          selected: true,
          focused: false,
        },
      ],
      selectedEntityId: 'ent-center-orb',
      focusedEntityId: null,
      activeSceneIndex: 0,
    });

    assert.equal(flat.length, 7);
    assert.deepEqual(
      flat.map((n) => [n.kind, n.name, n.indent]),
      [
        ['component', 'GlowOrb', 0],
        ['slot', 'children', 1],
        ['component', 'FindingLight', 0],
        ['scene', 'Dawn', 1],
        ['instance', 'centerOrb', 2],
        ['insert', 'children', 3],
        ['scene', 'Dusk', 1],
      ],
    );

    // Active scene gets Active badge; inactive scene does not
    assert.equal(flat[3]?.badge, 'Active');
    assert.equal(flat[3]?.sceneIndex, 0);
    assert.equal(flat[6]?.badge, null);
    assert.equal(flat[6]?.sceneIndex, 1);
    // Live entity overlay merges color, id, selected, toggleable onto instance
    assert.equal(flat[4]?.id, 'ent-center-orb');
    assert.equal(flat[4]?.color, '#f5b963');
    assert.equal(flat[4]?.selected, true);
    assert.equal(flat[4]?.toggleable, true);
    // Empty virtual insert row is non-deletable and carries instanceId + slotName
    assert.equal(flat[5]?.virtId, 'inst-1.slot-children');
    assert.equal(flat[5]?.instanceId, 'inst-1');
    assert.equal(flat[5]?.slotName, 'children');
    assert.equal(flat[5]?.badge, 'Slot');
    assert.equal(flat[5]?.deletable, false);

    // Cycle detection prevents dropping ancestor into its own descendant
    assert.equal(isDescendantLayer(flat, 'inst-1.slot-children', 'comp-book'), true);
    assert.equal(isDescendantLayer(flat, 'comp-orb', 'comp-book'), false);

    // Available reusable components excludes root Book wrapper
    const avail = listAvailableComponents(tree, null);
    assert.deepEqual(
      avail.map((c) => c.name),
      ['GlowOrb'],
    );

    // Framer-style split unwraps Book so Canvases sit at indent 0 and reusable Components go to Components tab
    const split = splitPcLayerTree(tree, null, {
      entities: [],
      selectedEntityId: null,
      focusedEntityId: null,
      activeSceneIndex: 0,
    });
    assert.deepEqual(
      split.canvasLayers.map((n) => [n.kind, n.name, n.indent]),
      [
        ['scene', 'Dawn', 0],
        ['instance', 'centerOrb', 1],
        ['insert', 'children', 2],
        ['scene', 'Dusk', 0],
      ],
    );
    // Inactive canvas and empty-slot instance are collapsed by default
    assert.ok(split.defaultCollapsedIds.includes('inst-1'));
    assert.equal(split.canvases.length, 2);
    assert.equal(split.components.length, 1);
    assert.equal(split.components[0]?.name, 'GlowOrb');
    assert.equal(split.components[0]?.usageCount, 1);
    assert.deepEqual(split.components[0]?.slotNames, ['children']);
  });

  it('projects multi-scene non-pc engines as scene layers inside Layers', () => {
    const layers = buildFallbackSceneLayers(
      [
        {
          id: 'orb-a',
          name: 'Orb A',
          color: '#e8c47a',
          indent: 0,
          hidden: false,
          selected: false,
          focused: false,
        },
      ],
      [
        { id: 's0', label: 'Opening', lifecycle: 'builtIn', active: true },
        { id: 's1', label: 'Climax', lifecycle: 'builtIn', active: false },
      ],
      0,
    );

    assert.ok(layers);
    assert.deepEqual(
      layers.map((l) => [l.kind, l.name, l.indent, l.badge]),
      [
        ['scene', 'Opening', 0, 'Active'],
        ['entity', 'Orb A', 1, null],
        ['scene', 'Climax', 0, null],
      ],
    );
  });

  it('routes pc_updated payloads cleanly to applyPatches (with fallbackPayload) or applyPayload', () => {
    const out = { components: [], rules: [], frames: [], keyframes: [], css: '' };
    const patch = { op: 'setText', frame: 0, path: [0], value: 'Hi' };

    // Preferred canvas match carries both patches and fallbackPayload for cold-hydration safety
    assert.deepEqual(
      selectHtmlCanvasCommand(
        {
          path: 'tokens.pc',
          htmlPatchesByCanvas: { 'studio-showcase.pc': [patch] },
          htmlOutputsByCanvas: { 'studio-showcase.pc': out },
        },
        'studio-showcase.pc',
      ),
      { kind: 'applyPatches', patches: [patch], fallbackPayload: out },
    );

    // Never clobber an active preferred canvas with an unrelated sibling canvas update
    assert.equal(
      selectHtmlCanvasCommand(
        {
          path: 'inspector-board.pc',
          htmlOutputsByCanvas: { 'inspector-board.pc': out },
        },
        'studio-showcase.pc',
      ),
      null,
    );

    // Fallback to first canvas only when no explicit preferred canvas is bound
    assert.deepEqual(
      selectHtmlCanvasCommand({
        path: 'studio-showcase.pc',
        htmlOutputsByCanvas: { 'studio-showcase.pc': out },
      }),
      { kind: 'applyPayload', payload: out },
    );
  });
});
