import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildFallbackSceneLayers,
  flattenPcLayerTree,
  isDescendantLayer,
  isTargetCompatible,
  listAvailableComponents,
  resolveComponentInsertPlan,
  resolveHistoryElementTarget,
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
  parseMountedChildLayerId,
  splitPcLayerTree,
} from '../src/session/pcLayerTree.ts';
import { createMachine } from '../src/app/machineTypes.ts';
import type { CompiledMountArtifact, LayerNode } from '@dotwork/stage-protocol';
import { rootReducer } from '../src/app/reducer.ts';
import { evaluatedValueToPcExpr } from '../src/session/pcExpr.ts';
import { selectNodeDisplayLabel } from '../src/app/selectors.ts';
import { initialState } from '../src/app/state.ts';
import { isHtmlCanvasNoOpUpdate, selectHtmlCanvasCommand } from '../src/session/pcHtmlUpdate.ts';
import type { PcGraphInterface, PcLayerTree } from '../src/session/types.ts';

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
          isDocumentRoot: true,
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

    // Explicit empty htmlPatchesByCanvas[preferredPc] is a verified no-op (e.g. final commit matched
    // last streamed preview) and must NOT trigger a redundant/racy full compilePcFile re-render.
    assert.equal(
      isHtmlCanvasNoOpUpdate(
        { path: 'canvas.pc', htmlPatchesByCanvas: { 'canvas.pc': [] } },
        'canvas.pc',
      ),
      true,
    );
    assert.equal(
      isHtmlCanvasNoOpUpdate(
        { path: 'canvas.pc', htmlPatchesByCanvas: { 'other.pc': [] } },
        'canvas.pc',
      ),
      false,
    );
  });

  it('enforces strict virtId-only selection, read-only fallback previews, and zero name/child-index collisions', () => {
    const htmlTree: PcLayerTree = {
      entry: 'inspector-panes.pc',
      target: 'html',
      revision: 4,
      nodes: [
        {
          virtId: 'pane-root',
          sourceId: 'comp-pane',
          kind: 'component',
          label: 'BrushworkPropertiesCanvas',
          tagType: 'div',
          children: [
            {
              virtId: 'sec-0',
              sourceId: 'sec-0',
              kind: 'instance',
              label: 'InspectorSection',
              componentRef: 'InspectorSection',
              children: [
                {
                  virtId: 'sec-0.slot-chev',
                  sourceId: null,
                  kind: 'insert',
                  label: 'chevron',
                  instanceId: 'sec-0',
                  slotName: 'chevron',
                  slotState: 'fallback',
                  children: [
                    {
                      virtId: 'sec-0.txt-chev',
                      sourceId: 'txt-chev',
                      kind: 'text',
                      label: '▾',
                      isFallbackPreview: true,
                    },
                  ],
                },
                {
                  virtId: 'sec-0.slot-title',
                  sourceId: 'ins-title-0',
                  kind: 'insert',
                  label: 'title',
                  instanceId: 'sec-0',
                  slotName: 'title',
                  slotState: 'filled',
                  children: [
                    {
                      virtId: 'caller-title-0',
                      sourceId: 'caller-title-0',
                      kind: 'text',
                      label: 'Look',
                    },
                  ],
                },
              ],
            },
            {
              virtId: 'sec-1',
              sourceId: 'sec-1',
              kind: 'instance',
              label: 'InspectorSection',
              componentRef: 'InspectorSection',
              children: [
                {
                  virtId: 'sec-1.slot-chev',
                  sourceId: null,
                  kind: 'insert',
                  label: 'chevron',
                  instanceId: 'sec-1',
                  slotName: 'chevron',
                  slotState: 'fallback',
                  children: [
                    {
                      virtId: 'sec-1.txt-chev',
                      sourceId: 'txt-chev',
                      kind: 'text',
                      label: '▾',
                      isFallbackPreview: true,
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    };

    // Selecting sec-0 highlights ONLY sec-0 (NOT its slots, NOT sec-1 with identical label!)
    const flatInst = flattenPcLayerTree(htmlTree, {
      entities: [],
      selectedEntityId: 'sec-0',
      focusedEntityId: null,
      activeSceneIndex: 0,
    });
    assert.deepEqual(
      flatInst.filter((l) => l.selected).map((l) => l.id),
      ['sec-0'],
    );

    // Selecting sec-0's chevron slot highlights ONLY sec-0.slot-chev (NOT sec-0, NOT sec-1.slot-chev!)
    const flatSlot = flattenPcLayerTree(htmlTree, {
      entities: [],
      selectedEntityId: 'sec-0.slot-chev',
      focusedEntityId: null,
      activeSceneIndex: 0,
    });
    assert.deepEqual(
      flatSlot.filter((l) => l.selected).map((l) => l.id),
      ['sec-0.slot-chev'],
    );

    // Verify slot badges & read-only fallback preview protection
    const chevSlotRow = flatSlot.find((l) => l.id === 'sec-0.slot-chev')!;
    const chevFallbackRow = flatSlot.find((l) => l.id === 'sec-0.txt-chev')!;
    const titleSlotRow = flatSlot.find((l) => l.id === 'sec-0.slot-title')!;
    assert.equal(chevSlotRow.badge, 'Default');
    assert.equal(chevSlotRow.deletable, false);
    assert.equal(chevFallbackRow.isFallbackPreview, true);
    assert.equal(chevFallbackRow.deletable, false);
    assert.equal(titleSlotRow.deletable, true);

    // Child-index paths (`frame:0/0.1`) MUST NOT mis-map to a wrong node
    assert.equal(resolvePcNodeByRuntimeId(htmlTree, 'frame:0/0.1'), null);
    // Top-level frame (`frame:0`) and direct `virtId` resolve cleanly
    assert.equal(resolvePcNodeByRuntimeId(htmlTree, 'frame:0')?.virtId, 'pane-root');
    assert.equal(resolvePcNodeByRuntimeId(htmlTree, 'sec-1.txt-chev')?.virtId, 'sec-1.txt-chev');
  });

  it('filters global workspace components by target compatibility and plans auto-imports cleanly', () => {
    assert.equal(isTargetCompatible('html', 'html'), true);
    assert.equal(isTargetCompatible('html', 'any'), true);
    assert.equal(isTargetCompatible('dotwork/brushwork', 'brushwork'), true);
    assert.equal(isTargetCompatible('html', 'dotwork/brushwork'), false);

    const htmlTree: PcLayerTree = {
      entry: 'page.pc',
      target: 'html',
      nodes: [
        {
          virtId: 'page-root',
          sourceId: 'page-root',
          kind: 'component',
          label: 'Page',
          tagType: 'div',
          isPublic: true,
          children: [],
        },
      ],
    };

    const iface: PcGraphInterface = {
      entry: 'page.pc',
      target: 'html',
      components: [
        { file: 'page.pc', name: 'Page', isPublic: true, target: 'html', rootSourceId: 'page-root' },
        {
          file: 'primitives.pc',
          name: 'BadgePill',
          isPublic: true,
          target: 'html',
          importAlias: 'prim',
          suggestedImportPath: './primitives.pc',
          suggestedImportAlias: 'prim',
        },
        {
          file: 'ui/buttons.pc',
          name: 'PrimaryButton',
          isPublic: true,
          target: 'html',
          importAlias: null,
          suggestedImportPath: './ui/buttons.pc',
          suggestedImportAlias: 'buttons',
        },
        {
          file: 'shared.pc',
          name: 'SharedNote',
          isPublic: true,
          target: 'any',
          importAlias: null,
          suggestedImportPath: './shared.pc',
          suggestedImportAlias: 'shared',
        },
        {
          file: 'scene.pc',
          name: 'Fireflies',
          isPublic: true,
          target: 'dotwork/brushwork',
          importAlias: null,
          suggestedImportPath: './scene.pc',
          suggestedImportAlias: 'scene',
        },
      ],
    };

    const split = splitPcLayerTree(htmlTree, iface, {
      entities: [],
      selectedEntityId: null,
      focusedEntityId: null,
      activeSceneIndex: 0,
    });
    const compNames = split.components.map((c) => c.name);
    assert.deepEqual(compNames, ['Page', 'BadgePill', 'PrimaryButton', 'SharedNote']);
    assert.ok(!compNames.includes('Fireflies'), 'incompatible brushwork component excluded');

    const availNames = listAvailableComponents(htmlTree, iface).map((c) => c.name);
    assert.ok(availNames.includes('PrimaryButton'));
    assert.ok(!availNames.includes('Fireflies'));

    // 1. Local component: no namespace, no ensureImport
    assert.deepEqual(resolveComponentInsertPlan('Page', iface, 'page.pc'), {
      tag: 'Page',
      namespace: null,
      ensureImport: null,
      component: iface.components![0],
    });

    // 2. Already-imported global component: uses existing importAlias, no ensureImport
    const importedPlan = resolveComponentInsertPlan('BadgePill', iface, 'page.pc', 'primitives.pc');
    assert.equal(importedPlan.namespace, 'prim');
    assert.equal(importedPlan.ensureImport, null);

    // 3. Unimported global component: emits ensureImport + collision-free namespace alias!
    const unimportedPlan = resolveComponentInsertPlan(
      'PrimaryButton',
      iface,
      'page.pc',
      'ui/buttons.pc',
    );
    assert.equal(unimportedPlan.namespace, 'buttons');
    assert.deepEqual(unimportedPlan.ensureImport, {
      op: 'ensureImport',
      path: './ui/buttons.pc',
      namespace: 'buttons',
    });
  });

  it('resolves runtime entity IDs like "boat" to the matching scene instance for Go-to-Component and AST inspection', () => {
    const brushworkTree: PcLayerTree = {
      entry: 'brushwork.pc',
      target: 'dotwork/brushwork',
      revision: 1,
      nodes: [
        {
          virtId: 'comp-boat',
          sourceId: 'comp-boat',
          kind: 'component',
          label: 'TheBoat',
          tagType: 'Entity',
          children: [
            {
              virtId: 'boat-entity',
              sourceId: 'boat-entity',
              kind: 'element',
              label: 'the boat',
              tagType: 'Entity',
            },
          ],
        },
        {
          virtId: 'book-root',
          sourceId: 'book-root',
          kind: 'component',
          label: 'TheBoatAndTheGull',
          tagType: 'Book',
          isDocumentRoot: true,
          children: [
            {
              virtId: 'scene-0',
              sourceId: 'scene-0',
              kind: 'scene',
              label: 'boat',
              sceneIndex: 0,
              children: [
                {
                  virtId: 'inst-boat-0',
                  sourceId: 'src-boat-0',
                  kind: 'instance',
                  label: 'boat',
                  componentRef: 'TheBoat',
                  componentSourceId: 'comp-boat',
                },
              ],
            },
            {
              virtId: 'scene-1',
              sourceId: 'scene-1',
              kind: 'scene',
              label: 'boat, near',
              sceneIndex: 1,
              children: [
                {
                  virtId: 'inst-boat-1',
                  sourceId: 'src-boat-1',
                  kind: 'instance',
                  label: 'boat',
                  componentRef: 'TheBoat',
                  componentSourceId: 'comp-boat',
                },
              ],
            },
          ],
        },
      ],
    };

    const resolvedScene0 = resolvePcNodeByRuntimeId(brushworkTree, 'boat', 0);
    assert.equal(resolvedScene0?.virtId, 'inst-boat-0');
    assert.equal(resolvedScene0?.componentRef, 'TheBoat');

    const resolvedScene1 = resolvePcNodeByRuntimeId(brushworkTree, 'boat', 1);
    assert.equal(resolvedScene1?.virtId, 'inst-boat-1');

    const resolvedComp = resolvePcNodeByRuntimeId(brushworkTree, 'TheBoat', 0);
    assert.equal(resolvedComp?.virtId, 'comp-boat');
  });

  it('resolveHistoryElementTarget maps both native `/` and HTML `.` deep-selected instance leaves to their owning instance', () => {
    const iosTree: PcLayerTree = {
      entry: 'app.pc',
      target: 'swiftui',
      nodes: [
        {
          virtId: 'c30b8413-0',
          sourceId: 'comp:PulseIosHomeScreen',
          kind: 'component',
          label: 'PulseIosHomeScreen',
          tagType: 'VStack',
          isPublic: true,
          children: [
            {
              virtId: '61c99246-0',
              sourceId: '61c99246-0',
              kind: 'instance',
              label: 'PulseActivityRow',
              componentRef: 'PulseActivityRow',
            },
            {
              virtId: '61c99246-1',
              sourceId: '61c99246-1',
              kind: 'instance',
              label: 'PulseActivityRow',
              componentRef: 'PulseActivityRow',
            },
          ],
        },
      ],
    };

    assert.deepEqual(resolveHistoryElementTarget(iosTree, '61c99246-1/2fa824ee-1'), {
      file: 'app.pc',
      elementId: '61c99246-1',
      rectKey: '61c99246-1',
      label: 'PulseActivityRow',
    });
    assert.deepEqual(resolveHistoryElementTarget(iosTree, '61c99246-1.2fa824ee-1'), {
      file: 'app.pc',
      elementId: '61c99246-1',
      rectKey: '61c99246-1',
      label: 'PulseActivityRow',
    });
    assert.deepEqual(resolveHistoryElementTarget(iosTree, 'PulseIosHomeScreen'), {
      file: 'app.pc',
      elementId: 'c30b8413-0',
      rectKey: 'c30b8413-0',
      label: 'PulseIosHomeScreen',
    });
  });

  it('normalizes native multi-screen scoped shadow paths for /pc/inspect, preserves mount virtual layers, and resolves shadow display labels', () => {
    const iosTree: PcLayerTree = {
      entry: 'ios.pc',
      target: 'swiftui',
      nodes: [
        {
          virtId: 'MobileBranchTree',
          sourceId: 'MobileBranchTree',
          kind: 'component',
          label: 'MobileBranchTree',
          tagType: 'VStack',
          children: [
            {
              virtId: 'e54bd036-0',
              sourceId: 'e54bd036-0',
              kind: 'instance',
              label: 'mDusk',
              componentRef: 'art.NativeStyleCard',
            },
            {
              virtId: 'mount-canvas-0',
              sourceId: 'mount-canvas-0',
              kind: 'element',
              label: 'BrushworkMount',
              tagType: 'Mount',
            },
          ],
        },
      ],
    };

    // Native multi-screen shadow child -> dotted Paperclip virtId (NOT hijacked to component name)
    assert.equal(
      resolveScopedInspectVirtId(iosTree, 'MobileBranchTree::e54bd036-0/537af52a-0@0'),
      'e54bd036-0.537af52a-0',
    );
    assert.equal(
      resolveScopedInspectVirtId(iosTree, 'MobileBranchTree::e54bd036-0'),
      'e54bd036-0',
    );
    // Mounted virtual sub-layer -> preserves owning mount virtId
    assert.equal(
      resolveScopedInspectVirtId(iosTree, 'mount-canvas-0::boat-layer'),
      'mount-canvas-0',
    );
    // Slash-separated shadow path without screen prefix
    assert.equal(
      resolveScopedInspectVirtId(iosTree, 'e54bd036-0/537af52a-0'),
      'e54bd036-0.537af52a-0',
    );

    // Shadow child display label uses pcInspectedNode.name instead of raw hex ID
    const st = {
      ...initialState,
      session: { ...initialState.session, pcTree: iosTree },
      stage: {
        ...initialState.stage,
        pcInspectedNode: {
          virtId: 'e54bd036-0.537af52a-0',
          sourceId: '537af52a-0',
          sourceFile: 'ios.pc',
          kind: 'element' as const,
          tag: 'Text',
          name: 'btnLabel',
          revision: 0,
          isReadOnly: true,
          isFallbackPreview: false,
          ownerInstanceSourceId: 'e54bd036-0',
          ownerInstanceVirtId: 'e54bd036-0',
          args: {},
          styles: {},
        },
      },
    };
    assert.equal(
      selectNodeDisplayLabel(st, 'MobileBranchTree::e54bd036-0/537af52a-0'),
      'btnLabel',
    );

    // evaluatedValueToPcExpr preserves tokens, numbers, and raw expressions for Push Overrides to Main
    assert.deepEqual(
      evaluatedValueToPcExpr({
        value: '#f6f3ec',
        tokenRef: 't.inkPrimary',
        origin: { kind: 'override', path: ['btnLabel'], overrideId: 'override-0' },
      }),
      { kind: 'var', value: { segments: ['t', 'inkPrimary'] } },
    );
    assert.deepEqual(
      evaluatedValueToPcExpr({
        value: 13,
        origin: { kind: 'override', path: ['btnLabel'], overrideId: 'override-0' },
      }),
      { kind: 'number', value: 13 },
    );
  });

  describe('mounted Brushwork rows with the same runtime id in several scenes', () => {
    const artifact: CompiledMountArtifact = {
      artifactKey: { sourceFile: 'book.pc', componentName: 'StoryBook', contentHash: 'h1' },
      targetId: 'dotwork/brushwork',
      capabilities: {
        targetId: 'dotwork/brushwork',
        label: 'Dotwork Brushwork',
        categoryLabel: 'Brushwork',
        surfaceKind: 'canvas',
        supportsNodeRects: true,
        supportsComputedProps: true,
        supportsVariants: true,
        supportsTimeline: true,
        supportsScenes: true,
        supportsDrivers: true,
        supportsCues: true,
        supportsRollSweep: false,
        supportsCutout: true,
        supportsMultiSurface: false,
        supportsChildMounts: false,
        supportsBundleExport: true,
      },
      nodes: [
        { id: 'scene:0:hold:her', sourceId: 'her', label: 'her', kind: 'Entity' },
        { id: 'scene:0:hold:fox', sourceId: 'fox', label: 'fox', kind: 'Entity' },
        { id: 'scene:1:hold:her', sourceId: 'her', label: 'her', kind: 'Entity' },
        { id: 'scene:2:hold:her', sourceId: 'her', label: 'her', kind: 'Entity' },
      ],
      payload: {},
      interface: { targetId: 'dotwork/brushwork', componentName: 'StoryBook', params: [] },
      readOnly: false,
    };
    const tree: PcLayerTree = {
      entry: 'page.pc',
      target: 'html',
      nodes: [
        {
          virtId: 'Page',
          sourceId: 'Page',
          kind: 'component',
          label: 'Page',
          children: [
            { virtId: 'mA', sourceId: 'mA', kind: 'instance', label: 'StoryBook', componentRef: 'StoryBook' },
            { virtId: 'mB', sourceId: 'mB', kind: 'instance', label: 'StoryBook', componentRef: 'StoryBook' },
          ],
        },
      ],
    };
    const mountedArtifacts = { 'book.pc::StoryBook': artifact };
    const project = (selectedEntityId: string | null, activeSceneIndex = 0, focusedEntityId: string | null = null) => {
      const opts = { entities: [], selectedEntityId, focusedEntityId, activeSceneIndex, mountedArtifacts };
      const pick = (rows: LayerNode[], flag: 'selected' | 'focused') =>
        rows.filter((r) => r[flag] && r.id.includes('::')).map((r) => r.id).sort();
      const flat = flattenPcLayerTree(tree, opts);
      const split = splitPcLayerTree(tree, null, opts).canvasLayers;
      return {
        flat: pick(flat, 'selected'),
        split: pick(split, 'selected'),
        flatFocus: pick(flat, 'focused'),
        splitFocus: pick(split, 'focused'),
      };
    };

    it('exact scoped row id selects only that row, even off the active scene', () => {
      const r = project('mA::scene:1:hold:her', 0, 'mA::scene:2:hold:her');
      assert.deepEqual(r.flat, ['mA::scene:1:hold:her']);
      assert.deepEqual(r.split, ['mA::scene:1:hold:her']);
      assert.deepEqual(r.flatFocus, ['mA::scene:2:hold:her']);
      assert.deepEqual(r.splitFocus, ['mA::scene:2:hold:her']);
    });

    it('companion and second-mount rows select exactly', () => {
      assert.deepEqual(project('mA::scene:0:hold:fox').split, ['mA::scene:0:hold:fox']);
      const second = project('mB::scene:2:hold:her', 0);
      assert.deepEqual(second.flat, ['mB::scene:2:hold:her']);
      assert.deepEqual(second.split, ['mB::scene:2:hold:her']);
    });

    it('legacy bare runtime key only lights the active scene rows', () => {
      const r = project('her', 1, 'her');
      assert.deepEqual(r.split, ['mA::scene:1:hold:her', 'mB::scene:1:hold:her']);
      assert.deepEqual(r.flat, ['mA::scene:1:hold:her', 'mB::scene:1:hold:her']);
      assert.deepEqual(r.splitFocus, ['mA::scene:1:hold:her', 'mB::scene:1:hold:her']);
    });

    it('round-trips a LeftPanel mounted-row click through the selection reducer', () => {
      const m = createMachine({ initialState, reducer: rootReducer });
      const rowId = 'mB::scene:1:hold:her';
      const parsed = parseMountedChildLayerId(rowId)!;
      // Mirrors LeftPanel `onSelectEntity` for mounted rows.
      m.dispatch({
        type: 'ui/entitySelected',
        entityId: rowId,
        ref: {
          targetId: 'dotwork/brushwork',
          surfaceId: 'main',
          mountPath: [parsed.mountVirtId],
          runtimeId: parsed.childRuntimeId,
          virtId: rowId,
          sourceId: 'her',
        },
        mode: 'replace',
      });
      const sel = m.getState().selection;
      assert.equal(sel.entityId, rowId);
      assert.equal(sel.selectedRef?.runtimeId, 'her');
      assert.equal(sel.selectedRef?.virtId, rowId);
      assert.deepEqual(sel.selectedRef?.mountPath, ['mB']);
      assert.deepEqual(project(sel.entityId, 0).split, [rowId]);
    });
  });
});
