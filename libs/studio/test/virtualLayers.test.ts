import assert from 'node:assert/strict';
import test from 'node:test';
import type { LayerNode, PlaytestStateSnapshot } from '@dotwork/stage-protocol';
import { initialState } from '../src/app/state.ts';
import { createStudioCommandRegistry } from '../src/commands/registry.ts';
import { buildStagePlaytestPills, buildStudioFocus } from '../src/session/focusAndPatch.ts';
import { mergeRuntimeVirtualLayers } from '../src/session/pcLayerTree.ts';
import { peerNameColor } from '../src/session/peerSelection.ts';

test('mergeRuntimeVirtualLayers nests asset virtual sub-layers beneath their owning .pc host', () => {
  const astLayers: LayerNode[] = [
    {
      id: 'comp-root',
      sourceId: 'comp-root',
      name: 'LottieShowcase',
      kind: 'component',
      indent: 0,
      hasChildren: true,
    },
    {
      id: 'lottie-1',
      sourceId: 'lottie-1',
      parentId: 'comp-root',
      name: 'stage',
      kind: 'element',
      tagType: 'Lottie',
      indent: 1,
      hasChildren: false,
    },
  ];
  const virtualLayers: LayerNode[] = [
    {
      id: 'lottie-layer:0:Rocket Body',
      parentId: 'lottie-1',
      name: 'Rocket Body',
      kind: 'element',
      badge: 'Shape',
      color: '#ff5a93',
      toggleable: true,
      virtual: true,
      meta: { colors: ['#ff5a93'] },
    },
    {
      id: 'lottie-layer:1:Exhaust Flame',
      parentId: 'lottie-1',
      name: 'Exhaust Flame',
      kind: 'element',
      badge: 'Shape',
      color: '#ffab1f',
      toggleable: true,
      virtual: true,
    },
  ];

  const merged = mergeRuntimeVirtualLayers(
    astLayers,
    virtualLayers,
    'lottie-layer:0:Rocket Body',
  );
  assert.equal(merged.length, 4);
  assert.equal(merged[1]!.id, 'lottie-1');
  assert.equal(merged[1]!.hasChildren, true, 'owning .pc node must become expandable');
  assert.equal(merged[2]!.id, 'lottie-layer:0:Rocket Body');
  assert.equal(merged[2]!.indent, 2);
  assert.equal(merged[2]!.selected, true);
  assert.equal(merged[3]!.id, 'lottie-layer:1:Exhaust Flame');
  assert.equal(merged[3]!.selected, false);

  // Backing override plumbing nodes (`hiddenLayerTags`) are omitted when unselected, while
  // keeping virtual rows (with modified dot) clean — and still revealed if explicitly selected.
  const astWithOverride: LayerNode[] = [
    ...astLayers,
    {
      id: 'ov-1',
      sourceId: 'ov-1',
      parentId: 'lottie-1',
      name: 'Layer',
      kind: 'element',
      tagType: 'Layer',
      indent: 2,
    },
  ];
  const hiddenMerged = mergeRuntimeVirtualLayers(
    astWithOverride,
    virtualLayers.map((v, i) => (i === 0 ? { ...v, modified: true } : v)),
    'lottie-layer:0:Rocket Body',
    ['Layer'],
  );
  assert.equal(hiddenMerged.some((r) => r.id === 'ov-1'), false, 'unselected backing override row is hidden');
  assert.equal(hiddenMerged.find((r) => r.id === 'lottie-layer:0:Rocket Body')?.modified, true);

  const selectedOverrideMerged = mergeRuntimeVirtualLayers(
    astWithOverride,
    virtualLayers,
    'ov-1',
    ['Layer'],
  );
  assert.equal(selectedOverrideMerged.some((r) => r.id === 'ov-1'), true, 'explicitly selected backing row stays visible');
});

test('buildStudioFocus surfaces selected virtual sub-layer identity, bounds, and meta for AI directing', () => {
  const state = structuredClone(initialState);
  state.selection.entityId = 'lottie-layer:0:Rocket Body';
  state.stage.runtimeLayers = [
    {
      id: 'lottie-layer:0:Rocket Body',
      parentId: 'lottie-1',
      name: 'Rocket Body',
      kind: 'element',
      badge: 'Shape',
      color: '#ff5a93',
      hidden: false,
      virtual: true,
      normRect: { x: 0.3, y: 0.2, width: 0.4, height: 0.5 },
      meta: { layerName: 'Rocket Body', layerType: 'Shape', colors: ['#ff5a93', '#ffffff'] },
    },
  ];

  const focus = buildStudioFocus(state);
  assert.equal(focus.selectedLayerId, 'lottie-layer:0:Rocket Body');
  assert.equal(focus.selectedLayerName, 'Rocket Body');
  assert.deepEqual(focus.selectedLayerMeta, {
    layerName: 'Rocket Body',
    layerType: 'Shape',
    colors: ['#ff5a93', '#ffffff'],
  });
  assert.equal(focus.layers.length, 1);
  assert.equal(focus.layers[0]!.virtual, true);
});

test('buildStagePlaytestPills surfaces cues/variants when >= 2 exist and Mod+J command triggers direct prompt', () => {
  const withCues: PlaytestStateSnapshot = {
    scenes: [],
    activeSceneIndex: 0,
    cues: [
      { id: '__all__', label: 'All', active: false },
      { id: 'launch', label: 'launch', active: true },
      { id: 'orbit', label: 'orbit', active: false },
    ],
    drivers: [],
    calm: false,
    supportsCutout: false,
    supportsExportBundle: false,
    variants: [],
    candidates: [],
    previewCandidateId: null,
  };
  const cuePills = buildStagePlaytestPills(withCues, { cueId: 'launch' });
  assert.equal(cuePills.length, 3);
  assert.equal(cuePills[1]!.active, true);
  assert.equal(cuePills[1]!.flashing, true);

  // Fewer than 2 cues/variants returns empty array (zero clutter)
  assert.deepEqual(
    buildStagePlaytestPills({ ...withCues, cues: [{ id: 'only', label: 'Only' }] }),
    [],
  );

  // Mod+J command (`ai.direct_selection`) triggers focusDirectPrompt in canvas context
  const reg = createStudioCommandRegistry();
  const cmd = reg.get('ai.direct_selection');
  assert.ok(cmd);
  assert.equal(cmd.shortcut, 'Mod+J');
  let focused = 0;
  cmd.run({
    state: initialState,
    dispatch: () => {},
    focusDirectPrompt: () => {
      focused += 1;
    },
  });
  assert.equal(focused, 1);
});

test('peerNameColor derives deterministic, distinct hex colors from participant names', () => {
  const a1 = peerNameColor('Designer', 'peer-1');
  const a2 = peerNameColor('  designer  ', 'peer-99');
  assert.equal(a1.chipBg, a2.chipBg, 'same display name must produce identical color across sessions');
  assert.match(a1.chipBg, /^#[0-9a-f]{6}$/);

  const names = ['Designer', 'Designer (2)', 'Craig', 'Claude', 'Alex', 'Mina'];
  const colors = new Set(names.map((n) => peerNameColor(n).chipBg));
  assert.equal(colors.size, names.length, 'distinct collaborator names should map to distinct hues');
});

test('buildStudioFocus exports all active freehand doodle strokes (normalized + bbox) and hides them when dimmed', () => {
  const state = structuredClone(initialState);
  state.canvas.size = { width: 1000, height: 500 };
  state.session.activePcPath = 'examples/paperclip/engines/lottie/scene.pc';
  state.session.doodleStrokes = [
    {
      id: 'd1',
      kind: 'stroke',
      authorId: 'u1',
      authorName: 'Craig',
      color: '#6ee7b7',
      width: 3,
      document: 'examples/paperclip/engines/lottie/scene.pc',
      points: [
        [100, 100],
        [500, 250],
      ],
      createdAtMs: 1,
      updatedAtMs: 1,
    },
  ];
  const focus = buildStudioFocus(state);
  assert.equal(focus.doodles?.length, 1);
  assert.equal(focus.doodles?.[0]?.color, '#6ee7b7');
  assert.deepEqual(focus.doodles?.[0]?.bbox, { x: 0.1, y: 0.2, width: 0.4, height: 0.3 });
  assert.deepEqual(focus.gesturePath, [
    [0.1, 0.2],
    [0.5, 0.5],
  ]);

  // Once dimmed after an AI turn fulfills the sketch, doodles are omitted from active AI focus
  state.session.doodlesDimmed = true;
  const dimmedFocus = buildStudioFocus(state);
  assert.equal(dimmedFocus.doodles, undefined);
});
