import assert from 'node:assert/strict';
import test from 'node:test';
import type { LayerNode, PlaytestStateSnapshot } from '@dotwork/stage-protocol';
import { initialState } from '../src/app/state.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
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

  // Mod+J command (`ai.direct_selection`) dispatches ui/focusDirectPromptRequested in canvas context
  const reg = createStudioCommandRegistry();
  const cmd = reg.get('ai.direct_selection');
  assert.ok(cmd);
  assert.equal(cmd.shortcut, 'Mod+J');
  const dispatched: string[] = [];
  cmd.run({
    state: initialState,
    dispatch: (ev) => {
      dispatched.push(ev.type);
    },
  });
  assert.deepEqual(dispatched, ['ui/focusDirectPromptRequested']);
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

test('T45: nested virtual layers deduplicate IDs, exclusive compVariants toggle cleanly, Escape unwinds Doodle without deselecting, and page/scene switch clears runtimeLayers', () => {
  // 1. Recursive nested virtual descendants + duplicate ID dedup
  const ast: LayerNode[] = [
    { id: 'host-1', sourceId: 'host-1', name: 'Canvas', kind: 'element', indent: 0 },
  ];
  const nestedVirtuals: LayerNode[] = [
    { id: 'v:group', parentId: 'host-1', name: 'Group', kind: 'element', virtual: true },
    { id: 'v:group', parentId: 'host-1', name: 'Group Dup', kind: 'element', virtual: true },
    { id: 'v:child', parentId: 'v:group', name: 'Child', kind: 'element', virtual: true },
    { id: 'v:leaf', parentId: 'v:child', name: 'Leaf', kind: 'element', virtual: true },
  ];
  const merged = mergeRuntimeVirtualLayers(ast, nestedVirtuals, 'v:leaf');
  assert.deepEqual(
    merged.map((l) => [l.id, l.indent, Boolean(l.hasChildren)]),
    [
      ['host-1', 0, true],
      ['v:group', 1, true],
      ['v:child', 2, true],
      ['v:leaf', 3, false],
    ],
  );
  assert.equal(merged[3]!.selected, true);

  // 2. Exclusive compVariant toggling swaps sibling states atomically
  const st = createStudioRuntime({ autoStartHostEffects: false });
  st.dispatch({ type: 'ui/docVariantToggled', name: 'sm', exclusivePeers: ['md', 'lg'] });
  assert.deepEqual(st.getState().stage.activeDocVariants, ['sm']);
  st.dispatch({ type: 'ui/docVariantToggled', name: 'lg', exclusivePeers: ['sm', 'md'] });
  assert.deepEqual(st.getState().stage.activeDocVariants, ['lg']);
  // Toggling an already-active exclusive variant turns it off cleanly
  st.dispatch({ type: 'ui/docVariantToggled', name: 'lg', exclusivePeers: ['sm', 'md'] });
  assert.deepEqual(st.getState().stage.activeDocVariants, []);
  st.dispose();

  // 3. Escape while doodleMode !== 'off' exits Doodle without deselecting the active layer
  const escM = createStudioRuntime({ autoStartHostEffects: false });
  escM.dispatch({ type: 'ui/entitySelected', entityId: 'lottie-layer:0:Rocket Body' });
  escM.dispatch({ type: 'ui/doodleModeChanged', mode: 'stroke' });
  escM.dispatch({ type: 'ui/escapePressed' });
  assert.equal(escM.getState().selection.entityId, 'lottie-layer:0:Rocket Body', 'active layer stays selected on Escape while exiting Doodle');
  assert.equal(escM.getState().session.doodleMode, 'off', 'Doodle mode exits cleanly on first Escape');
  escM.dispatch({ type: 'ui/escapePressed' });
  assert.equal(escM.getState().selection.entityId, null, 'second Escape deselects the active layer');
  escM.dispose();

  // 4. Draft comment pin resolves virtual layer display name cleanly
  const pinM = createStudioRuntime({ autoStartHostEffects: false });
  pinM.dispatch({ type: 'ui/canvasResized', size: { width: 800, height: 600 } });
  pinM.dispatch({ type: 'ui/commentModeToggled' });
  pinM.dispatch({ type: 'ui/entitySelected', entityId: 'lottie-layer:0:Rocket Body' });
  pinM.dispatch({
    type: 'stage/layersSynced',
    surfaceId: 'main',
    layers: [{ id: 'lottie-layer:0:Rocket Body', name: 'Rocket Body', kind: 'element', virtual: true }],
  });
  pinM.dispatch({ type: 'ui/canvasClicked', point: { x: 200, y: 200 }, altKey: false });
  assert.equal(pinM.getState().selection.draftPin?.entityName, 'Rocket Body');
  pinM.dispose();

  // 5. Page switch & scene switch clear stale runtimeLayers
  const switchM = createStudioRuntime({ autoStartHostEffects: false });
  switchM.dispatch({
    type: 'stage/layersSynced',
    surfaceId: 'main',
    layers: [{ id: 'v:old', name: 'Old Virtual', kind: 'element', virtual: true }],
  });
  switchM.dispatch({ type: 'session/activePcPathChanged', path: 'other.pc' });
  assert.deepEqual(switchM.getState().stage.runtimeLayers, []);
  switchM.dispatch({
    type: 'stage/layersSynced',
    surfaceId: 'main',
    layers: [{ id: 'v:old2', name: 'Old Virtual 2', kind: 'element', virtual: true }],
  });
  switchM.dispatch({ type: 'ui/sceneTapped', sceneIndex: 1 });
  assert.deepEqual(switchM.getState().stage.runtimeLayers, []);
  switchM.dispose();
});

test('buildStudioFocus resolves Paperclip pcTree selection with component, element name, sourceId, and file for AI turns', () => {
  const state = structuredClone(initialState);
  state.selection.entityId = 'bbbeaf95';
  state.session.pcTree = {
    entry: 'examples/paperclip/crazy-motion.pc',
    target: 'html',
    revision: 1,
    nodes: [
      {
        virtId: '59952500',
        sourceId: 'comp_blob',
        kind: 'component',
        label: 'LiquidMorphBlob',
        tagType: 'article',
        children: [
          {
            virtId: 'bbbeaf95',
            sourceId: 'bbbeaf95',
            kind: 'element',
            label: 'blob',
            tagType: 'div',
            children: [],
          },
        ],
      },
    ],
  } as never;

  const focus = buildStudioFocus(state, [], {
    activePcPath: 'examples/paperclip/crazy-motion.pc',
  });
  assert.equal(focus.selectedEntityId, 'bbbeaf95');
  assert.equal(focus.selectedLayerId, 'bbbeaf95');
  assert.equal(focus.selectedLayerName, 'LiquidMorphBlob · blob');
  assert.deepEqual(focus.selectedLayerMeta, {
    virtId: 'bbbeaf95',
    sourceId: 'bbbeaf95',
    name: 'blob',
    tag: 'div',
    kind: 'element',
    ownerComponentName: 'LiquidMorphBlob',
    sourceFile: 'examples/paperclip/crazy-motion.pc',
  });
});

test('ui/scopeRemapped preserves scoped Frame::id@N selection across setElementTag re-hashing', () => {
  const m = createStudioRuntime({ autoStartHostEffects: false });
  m.dispatch({
    type: 'ui/entitySelected',
    entityId: 'Screen2::5a3999b1-0@1',
    ref: {
      targetId: 'swiftui',
      surfaceId: 'main',
      mountPath: [],
      runtimeId: 'Screen2::5a3999b1-0@1',
      virtId: '5a3999b1-0',
      sourceId: '5a3999b1-0',
    },
  });
  m.dispatch({
    type: 'ui/entityFocusToggled',
    entityId: 'Screen2::5a3999b1-0@1',
    preserveSelection: true,
  });
  m.dispatch({
    type: 'stage/rectsCaptured',
    rects: { 'Screen2::5a3999b1-0@1': { x: 10, y: 20, width: 120, height: 80 } },
  });
  m.dispatch({
    type: 'stage/nodeRectsCaptured',
    nodeRects: {
      'Screen2::5a3999b1-0@1': {
        nodeId: 'Screen2::5a3999b1-0@1',
        sourceId: '5a3999b1-0',
        bounds: { x: 10, y: 20, width: 120, height: 80 },
      },
    },
  });
  m.dispatch({
    type: 'ui/scopeRemapped',
    idRemap: { '5a3999b1-0': '9f8e7d6c-0' },
  });
  const st = m.getState();
  assert.equal(st.selection.entityId, 'Screen2::9f8e7d6c-0@1');
  assert.equal(st.selection.focusedEntityId, 'Screen2::9f8e7d6c-0@1');
  assert.equal(st.selection.selectedRef?.runtimeId, 'Screen2::9f8e7d6c-0@1');
  assert.equal(st.selection.selectedRef?.virtId, '9f8e7d6c-0');
  assert.equal(st.selection.selectedRef?.sourceId, '9f8e7d6c-0');
  assert.deepEqual(st.stage.rects['Screen2::9f8e7d6c-0@1'], { x: 10, y: 20, width: 120, height: 80 });
  assert.equal(st.stage.nodeRects['Screen2::9f8e7d6c-0@1']?.sourceId, '9f8e7d6c-0');
  m.dispose();
});
